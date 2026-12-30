//! Workspaces, zones, and what always happens to the windows of an app.
use crate::app::{file, App, Tick};
use crate::views::topic;
use smooth_core::i18n::tr;
use smooth_core::layout::places_again;
use smooth_core::rect;
use smooth_core::spaces::{part, zone_at, Rule, Seat, Space};
use smooth_platform::{apps, guide, util, wins};
use std::collections::HashSet;
use std::time::{Duration, Instant};

/// A workspace that is being opened: which of its windows have come, and until when the others are waited for.
pub struct Arriving {
    space: Space,
    taken: Vec<bool>,
    known: HashSet<isize>,
    until: Instant,
}
#[derive(Default)]
pub struct Spaces {
    arriving: Option<Arriving>,
    /// Windows that have been seen to; before the first look there are none.
    seen: Option<HashSet<isize>>,
    /// Many programs put a new window where it was last time, a moment after it has opened. So it is told twice.
    again: Vec<(isize, Seat)>,
    ruled: Vec<(isize, Rule)>,
    /// The screen and the zone under a carried window.
    over: Option<(isize, usize)>,
}

fn place(h: isize, s: &Seat) -> bool {
    wins::set_placement(h, s.at, s.large)
}

impl App {
    fn open_now(&self) -> Vec<(isize, String)> {
        self.st.wins.iter().filter_map(|w| Some((w.hwnd, self.st.owner.get(&w.hwnd)?.clone()))).collect()
    }
    fn spaces_changed(&mut self) {
        if smooth_core::store::save(&file("spaces.json"), &self.st.spaces).is_err() {
            self.say(tr("That did not work"), "");
        }
        self.dirty |= topic::VIEW;
    }
    /// Keep what is open now under a name, with where it is.
    pub fn save_space(&mut self, name: &str) {
        self.windows();
        let windows: Vec<Seat> = self
            .st
            .wins
            .iter()
            .filter(|w| !w.minimized)
            .filter_map(|w| Some((self.st.owner.get(&w.hwnd)?.clone(), wins::placement(w.hwnd)?)))
            .map(|(app, (at, large))| Seat { app, at, large })
            .collect();
        let said = tr("{} windows remembered").replace("{}", &windows.len().to_string());
        match self.st.spaces.iter_mut().find(|s| s.name.eq_ignore_ascii_case(name)) {
            Some(s) => s.windows = windows,
            None => self.st.spaces.push(Space { name: name.into(), windows, links: vec![] }),
        }
        self.spaces_changed();
        self.say(name, &said);
    }
    /// A file, a folder, a program or a site that belongs to a workspace: `Work = https://…`.
    pub fn space_link(&mut self, line: &str) -> bool {
        let Some((name, link)) = line.split_once('=').map(|(a, b)| (a.trim(), b.trim().trim_matches('"'))) else { return false };
        if name.is_empty() || link.is_empty() {
            return false;
        }
        match self.st.spaces.iter_mut().find(|s| s.name.eq_ignore_ascii_case(name)) {
            Some(s) => s.links.push(link.into()),
            None => self.st.spaces.push(Space { name: name.into(), windows: vec![], links: vec![link.into()] }),
        }
        self.spaces_changed();
        true
    }
    pub fn change_space(&mut self, n: usize, f: impl FnOnce(&mut Vec<Space>)) {
        if n < self.st.spaces.len() {
            f(&mut self.st.spaces);
            self.spaces_changed();
        }
    }
    pub fn space_named(&mut self, name: &str) {
        match self.st.spaces.iter().position(|s| s.name.eq_ignore_ascii_case(name.trim())) {
            Some(n) => self.open_space(n, false),
            None => self.say(tr("There is no such workspace"), name),
        }
    }
    /// Open a workspace: what is open goes to its place, the rest is started and put there as it comes.
    pub fn open_space(&mut self, n: usize, alone: bool) {
        let Some(space) = self.st.spaces.get(n).cloned() else { return };
        self.close(false);
        self.windows();
        let open = self.open_now();
        let apps: Vec<String> = space.windows.iter().map(|s| s.app.clone()).collect();
        let mut taken = vec![false; apps.len()];
        let plan = places_again(&apps, &open);
        for (h, k) in &plan {
            taken[*k] = true;
            if self.st.wins.iter().any(|w| w.hwnd == *h && w.minimized) {
                wins::activate(*h);
            }
            place(*h, &space.windows[*k]);
        }
        if alone {
            for w in self.st.wins.iter().filter(|w| !w.minimized && !plan.iter().any(|p| p.0 == w.hwnd)) {
                wins::minimize(w.hwnd);
            }
        }
        let start: Vec<String> = space.missing(&taken).into_iter().map(String::from).collect();
        start.iter().for_each(|a| self.starts(a));
        let links = space.links.clone();
        self.say(&space.name, "");
        if !start.is_empty() || !links.is_empty() {
            util::thread("workspace", move || {
                for a in start {
                    apps::launch(&a, false);
                }
                for l in links {
                    let (program, given) = smooth_core::binds::command(&l, |p| std::path::Path::new(p).exists());
                    util::run(&program, &given, false);
                }
            });
        }
        if taken.contains(&false) {
            let known = open.iter().map(|o| o.0).collect();
            self.spaces.arriving = Some(Arriving { space, taken, known, until: Instant::now() + Duration::from_secs(60) });
        }
        self.after(Tick::Windows, 200);
    }
    /// The list of windows is new: see to those that were not in it before.
    pub fn new_windows(&mut self) {
        let now: HashSet<isize> = self.st.wins.iter().map(|w| w.hwnd).collect();
        let Some(seen) = self.spaces.seen.replace(now) else { return };
        let fresh: Vec<(isize, String)> = self.open_now().into_iter().filter(|w| !seen.contains(&w.0)).collect();
        if fresh.is_empty() || self.run.hands_off {
            return;
        }
        for (h, app) in &fresh {
            if let Some(r) = self.st.cfg.spaces.rules.iter().find(|r| r.app == *app).cloned() {
                self.obey(*h, &r);
                self.spaces.ruled.push((*h, r));
            }
        }
        if let Some(a) = self.spaces.arriving.take_if(|a| a.until < Instant::now() || !a.taken.contains(&false)) {
            drop(a);
        }
        if let Some(a) = &mut self.spaces.arriving {
            for (h, app) in fresh.iter().filter(|w| !a.known.contains(&w.0)) {
                let Some(k) = (0..a.taken.len()).find(|k| !a.taken[*k] && a.space.windows[*k].app == *app) else { continue };
                a.taken[k] = true;
                place(*h, &a.space.windows[k]);
                self.spaces.again.push((*h, a.space.windows[k].clone()));
            }
        }
        if !self.spaces.again.is_empty() || !self.spaces.ruled.is_empty() {
            self.later(Tick::Settle, 600);
        }
    }
    /// The second time, see `again`.
    pub fn settle_windows(&mut self) {
        for (h, r) in std::mem::take(&mut self.spaces.ruled) {
            self.obey(h, &r);
        }
        for (h, s) in std::mem::take(&mut self.spaces.again) {
            place(h, &s);
        }
    }
    fn obey(&self, h: isize, r: &Rule) {
        if !wins::exists(h) {
            return;
        }
        let screen = r.screen.checked_sub(1).and_then(|n| util::monitors().into_iter().nth(n));
        let on = screen.as_ref().map(|m| m.id);
        if let Some(z) = self.st.cfg.spaces.named(&r.zone) {
            wins::put_in(h, z.part, on);
        } else if r.large {
            wins::maximise_on(h, on);
        } else if let Some(m) = screen {
            if wins::screen_of(h) != m.id {
                if let Some(l) = wins::landing(h, m.x + m.w / 2, m.y + m.h / 2) {
                    wins::move_to(h, &l);
                }
            }
        }
        if r.top && !wins::topmost(h) {
            wins::set_topmost(h, true);
        }
    }
    /// Change what always happens to an app, and do it to its open windows too.
    pub fn rule(&mut self, app: &str, f: impl FnOnce(&mut Rule)) {
        self.set(|c| c.spaces.change(app, f));
        let of_app: Vec<isize> = self.open_now().into_iter().filter(|w| w.1 == app).map(|w| w.0).collect();
        match self.st.cfg.spaces.rules.iter().find(|r| r.app == app).cloned() {
            Some(r) => of_app.iter().for_each(|h| self.obey(*h, &r)),
            None => of_app.iter().filter(|h| wins::topmost(**h)).for_each(|h| wins::set_topmost(*h, false)),
        }
    }

    /// Put a window in a zone with that name.
    pub fn place_in_zone(&mut self, h: isize, name: &str) {
        match self.st.cfg.spaces.named(name) {
            Some(z) if h != 0 && wins::exists(h) && !wins::shell_overlay(h) => {
                if wins::put_in(h, z.part, None) {
                    wins::activate(h);
                }
                self.after(Tick::Windows, 200);
            }
            Some(_) => {}
            None => self.say(tr("There is no such zone"), name),
        }
    }
    /// A window is carried over the screens with Shift held, or no longer.
    pub fn over_zones(&mut self, at: Option<(i32, i32)>) {
        let Some((x, y)) = at else {
            self.spaces.over = None;
            return guide::hide();
        };
        let zones = self.st.cfg.spaces.zones();
        let monitor = util::monitor_at(x, y);
        let Some((wx, wy, ww, wh)) = wins::work_area(monitor).filter(|_| !zones.is_empty()) else { return };
        let work = rect(wx as f32, wy as f32, ww as f32, wh as f32);
        let lit = zone_at(&zones, work, (x as f32, y as f32));
        self.spaces.over = lit.map(|n| (monitor, n));
        let c = self.st.pal.accent;
        let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
        guide::show(zones.iter().enumerate().map(|(n, z)| guide::Mark { at: part(work, z.part), name: z.name.clone(), lit: lit == Some(n) }).collect(), byte(c.r) << 16 | byte(c.g) << 8 | byte(c.b));
    }
    /// It was let go of. `true` if that was over a zone.
    pub fn drop_in_zone(&mut self, h: isize) -> bool {
        let over = self.spaces.over.take();
        guide::hide();
        let Some((monitor, n)) = over else { return false };
        self.st.cfg.spaces.zones().get(n).is_some_and(|z| wins::put_in(h, z.part, Some(monitor)))
    }
}

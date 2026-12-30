//! What lies on the desktop: small, and read at a glance. A click opens the panel that has the rest.
use super::bar::{degrees, load_color, load_track, percent, sky_glyph, speed};
use super::topic;
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_core::config::{Gadget, Island};
use smooth_core::date::minutes;
use smooth_core::i18n::{long_date, span, tr};
use smooth_core::{rect, Rect};

const PAD: f32 = 18.0;
const W: f32 = 264.0;
const HEAD: f32 = 30.0;
const TIME: f32 = 46.0;
/// How many lines of a list there are at most: it is a glance, and the panel has them all.
const MOST: usize = 4;

pub fn name(g: Gadget) -> &'static str {
    match g {
        Gadget::Clock => tr("Clock"),
        Gadget::Weather => tr("Weather"),
        Gadget::Agenda => tr("Agenda"),
        Gadget::Notes => tr("Quick notes"),
        Gadget::System => tr("System"),
        Gadget::Battery => tr("Battery"),
        Gadget::ScreenTime => tr("Screen time"),
        Gadget::Media => tr("Now playing"),
        Gadget::Todo => tr("To do"),
        Gadget::Calendar => tr("Calendar"),
        Gadget::Timer => tr("Timer"),
    }
}

pub fn topics(g: Gadget) -> u32 {
    match g {
        Gadget::Clock => topic::CLOCK,
        Gadget::Weather => topic::WEATHER,
        Gadget::Agenda => topic::AGENDA | topic::CLOCK,
        Gadget::Notes => topic::LISTS,
        Gadget::System => topic::STATS,
        Gadget::Battery => topic::POWER,
        Gadget::ScreenTime => topic::SCREEN | topic::CLOCK,
        Gadget::Media => topic::MEDIA,
        Gadget::Todo => topic::LISTS,
        Gadget::Calendar => topic::CLOCK,
        Gadget::Timer => topic::TIMER,
    }
}

/// What a click on it opens.
fn opens(st: &State, g: Gadget) -> What {
    match g {
        Gadget::Clock => What::Home,
        Gadget::Weather if st.weather.is_some() => What::Weather,
        Gadget::Weather => What::Settings(Page::Feeds),
        Gadget::Agenda => What::Widget(Island::Agenda),
        Gadget::Notes => What::Widget(Island::Jots),
        Gadget::System => What::Widget(Island::Cpu),
        Gadget::Battery => What::Widget(Island::Battery),
        Gadget::ScreenTime => What::Widget(Island::ScreenTime),
        Gadget::Media | Gadget::Todo | Gadget::Calendar | Gadget::Timer => What::Home,
    }
}

fn now(st: &State) -> String {
    st.clock(minutes(st.now))
}
fn apps(st: &State) -> Vec<(String, i64)> {
    st.screen.top(st.today(), 3)
}

/// What is still to do, with its number in the list.
fn open(st: &State) -> Vec<(usize, &str)> {
    st.todos.iter().enumerate().filter(|t| !t.1.done).map(|(n, t)| (n, t.text.as_str())).collect()
}

pub fn size(st: &State, sh: &Shared, g: Gadget) -> (f32, f32) {
    let list = |n: usize, row: f32| 14.0 + HEAD + n.clamp(1, MOST) as f32 * row + 12.0;
    match g {
        // Some languages write the time of day long.
        Gadget::Clock => (W.max(sh.measure(&now(st), TIME, 600, None).0.ceil() + 2.0 * PAD), 122.0),
        Gadget::Weather => (W, 122.0),
        Gadget::Agenda => (300.0, list(st.upcoming().len(), 40.0)),
        Gadget::Notes => (W, list(st.jots.len(), 26.0)),
        Gadget::System => (W, 2.0 * PAD + 2.0 * 38.0 + 20.0),
        Gadget::Battery => (W, 84.0),
        Gadget::ScreenTime => (W, 14.0 + HEAD + 40.0 + apps(st).len() as f32 * 24.0 + 12.0),
        Gadget::Media => (300.0, 112.0),
        Gadget::Todo => (W, list(open(st).len(), 28.0)),
        Gadget::Calendar => (W, 14.0 + HEAD + 7.0 * 26.0 + 10.0),
        Gadget::Timer => (W, 112.0),
    }
}

/// As much of a line as there is room for.
fn fit(ui: &Ui, s: &str, size: f32, weight: u16, w: f32) -> String {
    let line = s.lines().next().unwrap_or("").trim();
    if ui.p.measure(line, size, weight) <= w {
        return line.to_string();
    }
    let mut v: Vec<char> = line.chars().collect();
    while v.pop().is_some() {
        let t: String = v.iter().collect::<String>().trim_end().to_string() + "…";
        if ui.p.measure(&t, size, weight) <= w {
            return t;
        }
    }
    String::new()
}

fn head(ui: &mut Ui, a: &mut Rect, s: &str, right: &str) {
    let mut h = a.cut_top(HEAD - 8.0);
    a.cut_top(8.0);
    let w = ui.p.measure(right, 12.0, 400) + 6.0;
    ui.right(right, h.cut_right(w), 12.0, 400, ui.c.faint);
    ui.text(s, h, 13.0, 600, ui.c.dim);
}

pub fn draw(ui: &mut Ui, g: Gadget) {
    let (st, c) = (ui.st, ui.c);
    let all = ui.p.area();
    ui.spot(all, name(g), 22.0, Act::Open(opens(st, g)));
    let mut a = rect(all.x + PAD, all.y + 14.0, all.w - 2.0 * PAD, all.h - 26.0);
    match g {
        Gadget::Clock => {
            ui.text(&now(st), rect(a.x, all.y + 14.0, a.w, 60.0), TIME, 600, c.text);
            ui.text(&fit(ui, &long_date(st.today()), 14.0, 400, a.w), rect(a.x, all.y + 78.0, a.w, 24.0), 14.0, 400, c.dim);
        }
        Gadget::Weather => {
            let town = st.cfg.weather.town.as_ref().map_or("", |t| t.name.as_str());
            let Some(w) = &st.weather else {
                // Nothing to show before somebody says where.
                let sub = if town.is_empty() { tr("Choose a town in the settings") } else { town };
                let sub = fit(ui, sub, 12.0, 400, all.w - 56.0);
                return ui.empty(all.inset(8.0, 8.0), g::GLOBE, tr("Weather"), &sub);
            };
            let mut top = rect(a.x, all.y + 14.0, a.w, 58.0);
            ui.p.text(sky_glyph(w.sky, w.day), top.cut_left(54.0), Ui::style(38.0, 400, c.text, smooth_compose::Align::Left));
            top.cut_left(6.0);
            let temp = degrees(st, w.temp);
            let tw = ui.p.measure(&temp, 36.0, 600) + 8.0;
            ui.text(&temp, top.cut_left(tw), 36.0, 600, c.text);
            // The coldest and the warmest of today, where the forecast has them.
            if let Some((_, low, high, _)) = w.days.first() {
                ui.right(&degrees(st, *high), rect(top.x, top.cy() - 19.0, top.w, 18.0), 13.0, 600, c.text);
                ui.right(&degrees(st, *low), rect(top.x, top.cy() + 1.0, top.w, 18.0), 13.0, 400, c.dim);
            }
            ui.text(&fit(ui, town, 14.0, 400, a.w), rect(a.x, all.y + 78.0, a.w, 24.0), 14.0, 400, c.dim);
        }
        Gadget::Agenda => {
            head(ui, &mut a, tr("Agenda"), &long_date(st.today()));
            let list = st.upcoming();
            if list.is_empty() {
                ui.text(tr("Nothing planned"), a.cut_top(40.0), 13.0, 400, c.dim);
            }
            for (later, at, whole, what, _) in list.iter().take(MOST) {
                let r = a.cut_top(40.0);
                ui.p.fill(rect(r.x, r.y + 5.0, 3.0, 28.0), 1.5, if *later { c.track } else { c.accent });
                let q = rect(r.x + 12.0, r.y, r.w - 12.0, r.h);
                let time = if *whole { tr("All day").to_string() } else { st.clock(minutes(*at)) };
                let when = format!("{} · {time}", if *later { tr("Tomorrow") } else { tr("Today") });
                ui.text(&fit(ui, what, 13.0, 600, q.w), rect(q.x, q.y + 2.0, q.w, 18.0), 13.0, 600, c.text);
                ui.text(&fit(ui, &when, 11.5, 400, q.w), rect(q.x, q.y + 20.0, q.w, 16.0), 11.5, 400, c.dim);
            }
        }
        Gadget::Notes => {
            let more = st.jots.len().saturating_sub(MOST);
            head(ui, &mut a, tr("Quick notes"), &if more > 0 { format!("+{more}") } else { String::new() });
            if st.jots.is_empty() {
                ui.text(tr("Nothing here yet"), a.cut_top(26.0), 13.0, 400, c.dim);
            }
            for s in st.jots.iter().take(MOST) {
                let r = a.cut_top(26.0);
                ui.p.circle(r.x + 3.0, r.cy(), 2.5, c.accent);
                ui.text(&fit(ui, s, 13.0, 400, r.w - 14.0), rect(r.x + 14.0, r.y, r.w - 14.0, r.h), 13.0, 400, c.text);
            }
        }
        Gadget::System => {
            let mut a = rect(all.x + PAD, all.y + PAD, all.w - 2.0 * PAD, all.h - 2.0 * PAD);
            let memory = st.stats.mem_used as f32 / st.stats.mem_total.max(1) as f32;
            for (label, v) in [(tr("Processor"), st.stats.cpu), (tr("Memory"), memory)] {
                let r = a.cut_top(38.0);
                let v = v.clamp(0.0, 1.0);
                ui.text(label, rect(r.x, r.y, r.w, 18.0), 12.5, 400, c.dim);
                ui.right(&percent(v), rect(r.x, r.y, r.w, 18.0), 12.5, 600, c.text);
                let b = rect(r.x, r.y + 23.0, r.w, 5.0);
                ui.p.fill(b, 2.5, load_track(&c, v));
                ui.p.fill(rect(b.x, b.y, (b.w * v).max(5.0), b.h), 2.5, load_color(&c, v));
            }
            let mut r = a.cut_top(20.0);
            for (glyph, v) in [(g::UP, st.stats.up), (g::DOWN, st.stats.down)] {
                let s = speed(v);
                let w = ui.p.measure(&s, 12.5, 600) + 2.0;
                ui.right(&s, r.cut_right(w), 12.5, 600, c.text);
                ui.p.icon(glyph, r.cut_right(18.0), 11.0, c.dim);
                r.cut_right(8.0);
            }
            ui.text(&fit(ui, tr("Network"), 12.5, 400, r.w), r, 12.5, 400, c.dim);
        }
        Gadget::Battery => {
            let Some(b) = &st.battery else {
                let r = all.inset(PAD, 0.0);
                let h = ui.p.shared().measure(tr("This computer has no battery"), 13.0, 400, Some(r.w)).1;
                ui.para(tr("This computer has no battery"), rect(r.x, r.cy() - h / 2.0, r.w, h), 13.0, c.dim);
                return;
            };
            let mut r = rect(all.x + PAD, all.y, all.w - 2.0 * PAD, all.h);
            let ring = r.cut_left(44.0);
            let col = if b.percent <= 15 && !b.plugged { c.bad } else { c.good };
            ui.p.ring(ring.cx(), ring.cy(), 18.0, 4.5, b.percent as f32 / 100.0, col, c.track);
            r.cut_left(14.0);
            ui.text(&smooth_core::i18n::percent(b.percent), rect(r.x, r.cy() - 23.0, r.w, 24.0), 19.0, 600, c.text);
            let sub = if b.charging {
                tr("Charging").to_string()
            } else if b.plugged {
                tr("Plugged in").to_string()
            } else {
                b.minutes.map_or(tr("On battery").to_string(), |m| tr("{} left").replace("{}", &span(m as i64 * 60)))
            };
            ui.text(&fit(ui, &sub, 12.5, 400, r.w), rect(r.x, r.cy() + 3.0, r.w, 18.0), 12.5, 400, c.dim);
        }
        Gadget::Media => {
            use smooth_platform::media::Cmd;
            let Some(t) = &st.track else {
                return ui.empty(all.inset(8.0, 8.0), g::PLAY, tr("Nothing is playing"), "");
            };
            ui.text(&fit(ui, &t.title, 14.0, 600, a.w), rect(a.x, all.y + 14.0, a.w, 20.0), 14.0, 600, c.text);
            ui.text(&fit(ui, &t.artist, 12.5, 400, a.w), rect(a.x, all.y + 35.0, a.w, 18.0), 12.5, 400, c.dim);
            let row = rect(all.cx() - 66.0, all.y + 62.0, 132.0, 36.0);
            let keys = [
                (g::PREV, tr("Previous"), Cmd::Prev, t.can_prev),
                (if t.playing { g::PAUSE } else { g::PLAY }, if t.playing { tr("Pause") } else { tr("Play") }, Cmd::Toggle, true),
                (g::NEXT, tr("Next"), Cmd::Next, t.can_next),
            ];
            for (r, (glyph, label, cmd, can)) in row.columns(3, 12.0).into_iter().zip(keys) {
                if can {
                    ui.icon_button(r, glyph, label, Act::Media(cmd));
                } else {
                    ui.p.icon(glyph, r, 16.0, c.faint);
                }
            }
        }
        Gadget::Todo => {
            let list = open(st);
            let more = list.len().saturating_sub(MOST);
            head(ui, &mut a, tr("To do"), &if more > 0 { format!("+{more}") } else { String::new() });
            if list.is_empty() {
                ui.text(tr("Nothing here yet"), a.cut_top(28.0), 13.0, 400, c.dim);
            }
            for (n, text) in list.into_iter().take(MOST) {
                let r = a.cut_top(28.0);
                // A click on the line ticks it off; next to the lines it opens the list.
                ui.p.ring(r.x + 8.0, r.cy(), 7.0, 1.6, 0.0, c.accent, c.faint);
                let s = fit(ui, text, 13.0, 400, r.w - 26.0);
                ui.text(&s, rect(r.x + 26.0, r.y, r.w - 26.0, r.h), 13.0, 400, c.text);
                ui.spot(rect(r.x - 6.0, r.y, r.w + 12.0, r.h), text, 10.0, Act::TodoDone(n));
            }
        }
        Gadget::Calendar => {
            use smooth_core::date::Date;
            let today = st.today();
            let monday = st.cfg.general.week_starts_monday;
            head(ui, &mut a, &format!("{} {}", smooth_core::i18n::month(today.m), today.y), "");
            let first = Date::new(today.y, today.m, 1).week_start(monday);
            for (k, r) in a.cut_top(26.0).columns(7, 0.0).into_iter().enumerate() {
                let name: String = smooth_core::i18n::weekday_short(first.add(k as i64).weekday()).chars().take(2).collect();
                ui.center(&name, r, 11.0, 600, c.faint);
            }
            for week in 0..6 {
                for (k, r) in a.cut_top(26.0).columns(7, 0.0).into_iter().enumerate() {
                    let d = first.add(week * 7 + k as i64);
                    if d == today {
                        ui.p.circle(r.cx(), r.cy(), 12.0, c.accent);
                    }
                    let col = if d == today {
                        c.on_accent
                    } else if d.m == today.m {
                        c.text
                    } else {
                        c.faint
                    };
                    ui.center(&d.d.to_string(), r, 12.0, if d == today { 600 } else { 400 }, col);
                }
            }
        }
        Gadget::Timer => {
            let Some(t) = &st.timer else {
                let minutes = smooth_core::i18n::exact(st.cfg.home.focus_minutes * 60);
                ui.text(tr("Timer"), rect(a.x, all.y + 14.0, a.w, 20.0), 13.0, 600, c.dim);
                ui.button(rect(a.x, all.y + 52.0, a.w, 38.0), Some(g::FOCUS), &format!("{} · {minutes}", tr("Focus")), Kind::Normal, Act::Focus);
                return;
            };
            let left = t.left().as_secs() as i64;
            ui.text(if t.focus { tr("Focus") } else { tr("Timer") }, rect(a.x, all.y + 14.0, a.w, 20.0), 13.0, 600, c.dim);
            ui.text(&smooth_core::date::countdown(left), rect(a.x, all.y + 38.0, a.w - 96.0, 52.0), 38.0, 600, c.text);
            let mut keys = rect(a.right() - 88.0, all.y + 46.0, 88.0, 38.0);
            ui.icon_button(keys.cut_right(38.0), g::STOP, tr("End"), Act::TimerStop);
            keys.cut_right(8.0);
            let paused = t.paused.is_some();
            ui.icon_button(keys.cut_right(38.0), if paused { g::PLAY } else { g::PAUSE }, if paused { tr("Resume") } else { tr("Pause") }, Act::TimerPause);
        }
        Gadget::ScreenTime => {
            head(ui, &mut a, tr("Screen time"), tr("Today"));
            ui.text(&span(st.screen.total(st.today())), a.cut_top(34.0), 24.0, 600, c.text);
            a.cut_top(6.0);
            for (id, secs) in apps(st) {
                let mut r = a.cut_top(24.0);
                let t = span(secs);
                let w = ui.p.measure(&t, 12.5, 600) + 8.0;
                ui.right(&t, r.cut_right(w), 12.5, 600, c.text);
                ui.text(&fit(ui, &st.app_name(&id), 12.5, 400, r.w), r, 12.5, 400, c.dim);
            }
        }
    }
}

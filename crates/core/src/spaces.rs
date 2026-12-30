//! Workspaces, the parts of a screen one draws oneself, and what always happens to the windows of an app.
use crate::{rect, Rect};
use serde::{Deserialize, Serialize};

/// A window of a workspace: whose it is, its place in pixels, and whether it is large.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Seat {
    pub app: String,
    pub at: (i32, i32, i32, i32),
    pub large: bool,
}
/// Everything one needs for one thing: apps with their places, and files, folders and sites to open.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Space {
    pub name: String,
    pub windows: Vec<Seat>,
    pub links: Vec<String>,
}
impl Space {
    /// Which apps have to be started, once for each window that is not there yet. More than a few windows of one app
    /// are the app's own business: a browser opens again what it had.
    pub fn missing(&self, taken: &[bool]) -> Vec<&str> {
        const MOST: usize = 3;
        let mut out: Vec<&str> = vec![];
        for (s, _) in self.windows.iter().zip(taken).filter(|x| !x.1) {
            if out.iter().filter(|a| **a == s.app).count() < MOST {
                out.push(&s.app);
            }
        }
        out
    }
}

/// `Name = left top width height`, in percent of the screen without the bar.
#[derive(Clone, Debug, PartialEq)]
pub struct Zone {
    pub name: String,
    pub part: [f32; 4],
}
pub fn zone(line: &str) -> Option<Zone> {
    let (name, rest) = line.split_once('=')?;
    let n: Vec<f32> = rest.split([' ', ',', ';', '%', '\t']).filter(|x| !x.is_empty()).map(|x| x.parse().ok()).collect::<Option<_>>()?;
    let part: [f32; 4] = n.try_into().ok()?;
    let [x, y, w, h] = part;
    let fits = |a: f32, len: f32| (0.0..100.0).contains(&a) && len >= 5.0 && a + len <= 100.5;
    (!name.trim().is_empty() && fits(x, w) && fits(y, h)).then(|| Zone { name: name.trim().into(), part })
}
/// Sets that are ready to use. Their names are translated by whoever shows them.
pub const READY: [(&str, &[&str]); 4] = [
    ("Three columns", &["1 = 0 0 33.3 100", "2 = 33.3 0 33.4 100", "3 = 66.7 0 33.3 100"]),
    ("Wide middle", &["1 = 0 0 25 100", "2 = 25 0 50 100", "3 = 75 0 25 100"]),
    ("One large, two small", &["1 = 0 0 66.7 100", "2 = 66.7 0 33.3 50", "3 = 66.7 50 33.3 50"]),
    ("Grid", &["1 = 0 0 50 50", "2 = 50 0 50 50", "3 = 0 50 50 50", "4 = 50 50 50 50"]),
];
/// The part of `work` a zone takes. Neighbours meet without a gap.
pub fn part(work: Rect, [x, y, w, h]: [f32; 4]) -> Rect {
    let along = |from: f32, len: f32, a: f32, b: f32| {
        let (a, b) = ((from + len * a / 100.0).round(), (from + len * (a + b).min(100.0) / 100.0).round());
        (a, b - a)
    };
    let ((x, w), (y, h)) = (along(work.x, work.w, x, w), along(work.y, work.h, y, h));
    rect(x, y, w, h)
}
/// The zone at a point. Where some lie on top of each other it is the one whose middle is nearest.
pub fn zone_at(zones: &[Zone], work: Rect, (x, y): (f32, f32)) -> Option<usize> {
    let far = |r: Rect| (r.cx() - x).powi(2) + (r.cy() - y).powi(2);
    let mut v: Vec<(usize, f32)> = zones.iter().enumerate().map(|(n, z)| (n, part(work, z.part))).filter(|(_, r)| r.contains(x, y)).map(|(n, r)| (n, far(r))).collect();
    v.sort_by(|a, b| a.1.total_cmp(&b.1));
    v.first().map(|x| x.0)
}

/// What happens to every new window of an app.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rule {
    pub app: String,
    pub top: bool,
    pub large: bool,
    /// On which screen, counted from 1; 0 leaves it where it opens.
    pub screen: usize,
    /// The name of a zone.
    pub zone: String,
}
impl Rule {
    pub fn idle(&self) -> bool {
        !self.top && !self.large && self.screen == 0 && self.zone.is_empty()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SpacesCfg {
    /// Lines such as `Notes = 0 0 30 100`.
    pub zones: Vec<String>,
    pub rules: Vec<Rule>,
}
impl SpacesCfg {
    pub fn repair(&mut self) {
        let mut names = std::collections::HashSet::new();
        self.zones.retain(|l| zone(l).is_some_and(|z| names.insert(z.name.to_lowercase())));
        self.zones.truncate(24);
        let mut apps = std::collections::HashSet::new();
        self.rules.iter_mut().filter(|r| !r.zone.is_empty() && !names.contains(&r.zone.to_lowercase())).for_each(|r| r.zone.clear());
        self.rules.retain(|r| !r.app.is_empty() && !r.idle() && apps.insert(r.app.clone()));
    }
    pub fn zones(&self) -> Vec<Zone> {
        self.zones.iter().filter_map(|l| zone(l)).collect()
    }
    pub fn named(&self, name: &str) -> Option<Zone> {
        self.zones.iter().filter_map(|l| zone(l)).find(|z| z.name.eq_ignore_ascii_case(name.trim()))
    }
    /// Change what always happens to an app.
    pub fn change(&mut self, app: &str, f: impl FnOnce(&mut Rule)) {
        if let Some(r) = self.rules.iter_mut().find(|r| r.app == app) {
            return f(r);
        }
        let mut r = Rule { app: app.into(), ..Default::default() };
        f(&mut r);
        self.rules.push(r);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn zones_are_lines() {
        assert_eq!(zone(" Notes = 0, 0, 30%, 100% "), Some(Zone { name: "Notes".into(), part: [0.0, 0.0, 30.0, 100.0] }));
        for l in ["Notes", "= 0 0 50 50", "a = 0 0 50", "a = 0 0 50 50 1", "a = 60 0 50 50", "a = 0 0 2 50", "a = x 0 50 50", "a = NaN 0 50 50", "a = -1 0 50 50"] {
            assert_eq!(zone(l), None, "{l}");
        }
        for (_, set) in READY {
            assert!(set.iter().all(|l| zone(l).is_some()));
        }
    }
    #[test]
    fn neighbours_meet() {
        let work = rect(100.0, 0.0, 2561.0, 1401.0);
        for (name, set) in READY {
            let parts: Vec<Rect> = set.iter().map(|l| part(work, zone(l).unwrap().part)).collect();
            let area: f32 = parts.iter().map(|r| r.w * r.h).sum();
            assert_eq!(area, work.w * work.h, "{name}");
        }
    }
    #[test]
    fn the_zone_under_the_pointer() {
        let z: Vec<Zone> = ["all = 0 0 100 100", "left = 0 0 40 100"].iter().filter_map(|l| zone(l)).collect();
        let work = rect(0.0, 0.0, 1000.0, 1000.0);
        assert_eq!(zone_at(&z, work, (210.0, 500.0)), Some(1));
        assert_eq!(zone_at(&z, work, (900.0, 500.0)), Some(0));
        assert_eq!(zone_at(&z, work, (1200.0, 500.0)), None);
    }
    #[test]
    fn only_what_is_missing_is_started() {
        let s = |a: &str| Seat { app: a.into(), ..Default::default() };
        let space = Space { windows: vec![s("a"), s("b"), s("b"), s("c"), s("c"), s("c"), s("c")], ..Default::default() };
        assert_eq!(space.missing(&[true, false, true, false, false, false, false]), ["b", "c", "c", "c"]);
    }
    #[test]
    fn rules_that_do_nothing_go() {
        let mut c = SpacesCfg { zones: vec!["a = 0 0 50 100".into(), "A = 0 0 60 100".into(), "junk".into()], ..Default::default() };
        c.change("x", |r| r.top = true);
        c.change("y", |r| r.zone = "gone".into());
        c.change("z", |r| r.zone = "A".into());
        c.repair();
        assert_eq!(c.zones, ["a = 0 0 50 100"]);
        assert_eq!(c.rules.iter().map(|r| r.app.as_str()).collect::<Vec<_>>(), ["x", "z"]);
        c.change("x", |r| r.top = false);
        c.repair();
        assert_eq!(c.rules.len(), 1);
    }
}

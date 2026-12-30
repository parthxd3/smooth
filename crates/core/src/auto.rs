//! Automations: `headphones = spotify.exe; volume 30`. What happens, and what is done about it. The shell tells how things
//! are, and here it is seen what has changed since the last time, so nothing has to be watched for them.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AutoCfg {
    /// One a line.
    pub rules: Vec<String>,
}
impl AutoCfg {
    pub fn rules(&self) -> impl Iterator<Item = Rule> + '_ {
        self.rules.iter().filter_map(|l| rule(l))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum When {
    /// Smooth has started.
    Start,
    Lock,
    Unlock,
    /// Sound comes out of headphones, or no longer.
    Headphones(bool),
    /// An output with this in its name is the one in use.
    Output(String),
    /// Plugged in, or on battery.
    Power(bool),
    /// The charge has fallen to this, or risen to it.
    Below(u8),
    Above(u8),
    /// A drive with this in its name, or any.
    Drive(String),
    Wifi(String),
    /// How many screens there are.
    Screens(usize),
    /// A program has its first window, or its last one is gone.
    Opens(String),
    Closes(String),
    /// A minute of the day, on every day or only from Monday to Friday.
    Time(i64, bool),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    pub when: When,
    /// What a shortcut could lead to as well.
    pub doing: Vec<String>,
}

/// What can stand before the equals sign, for the settings to list.
pub const NAMES: &str = "start, lock, unlock, headphones, headphones off, output …, plugged in, on battery, below 20, above 80, drive …, wifi …, screens 2, opens …, closes …, 09:00, weekdays 09:00";
/// Some that are of use to many.
pub const READY: [&str; 4] = ["headphones = spotify:; volume 30", "headphones off = volume 0", "wifi office = quiet on; workspace Work", "weekdays 18:00 = quiet on"];

fn minute(s: &str) -> Option<i64> {
    let (h, m) = s.split_once(':')?;
    let (h, m) = (h.trim().parse::<i64>().ok()?, m.trim().parse::<i64>().ok()?);
    ((0..24).contains(&h) && (0..60).contains(&m)).then_some(h * 60 + m)
}
fn when(s: &str) -> Option<When> {
    let s = s.trim().to_lowercase();
    let (first, rest) = s.split_once(' ').map_or((s.as_str(), ""), |x| (x.0, x.1.trim()));
    let named = |f: fn(String) -> When| (!rest.is_empty()).then(|| f(rest.to_string()));
    let part = |f: fn(u8) -> When| rest.trim_end_matches('%').trim().parse().ok().filter(|n| (1..=100).contains(n)).map(f);
    match (first, rest) {
        ("start", "") => Some(When::Start),
        ("lock", "") => Some(When::Lock),
        ("unlock", "") => Some(When::Unlock),
        ("headphones" | "headset", "" | "on") => Some(When::Headphones(true)),
        ("headphones" | "headset", "off") => Some(When::Headphones(false)),
        ("plugged", "in") => Some(When::Power(true)),
        ("on", "battery") => Some(When::Power(false)),
        ("output", _) => named(When::Output),
        ("below", _) => part(When::Below),
        ("above", _) => part(When::Above),
        ("drive" | "usb", _) => Some(When::Drive(rest.into())),
        ("wifi" | "wi-fi", _) => named(When::Wifi),
        ("screens", n) => n.parse().ok().filter(|n| (1..=16).contains(n)).map(When::Screens),
        ("opens", _) => named(When::Opens),
        ("closes", _) => named(When::Closes),
        ("weekdays", t) => minute(t).map(|m| When::Time(m, true)),
        (t, "") => minute(t).map(|m| When::Time(m, false)),
        _ => None,
    }
}
pub fn rule(line: &str) -> Option<Rule> {
    let (w, d) = line.split_once('=')?;
    let doing: Vec<String> = d.split(';').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect();
    (!doing.is_empty()).then_some(Rule { when: when(w)?, doing })
}

/// How things are. What is not known yet is `None`, and nothing happens when it becomes known.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    pub locked: bool,
    pub headphones: Option<bool>,
    pub output: Option<String>,
    pub plugged: Option<bool>,
    pub percent: Option<u8>,
    pub drives: Option<Vec<String>>,
    /// The network without a cable, empty for none.
    pub wifi: Option<String>,
    pub screens: Option<usize>,
    /// The names of the programs that have a window.
    pub apps: Option<Vec<String>>,
    /// Local time in minutes since 1970.
    pub minute: i64,
}

/// After sleeping through a time, how late is still worth it.
const LATE: i64 = 30;

impl When {
    pub fn is_app(&self) -> bool {
        matches!(self, When::Opens(_) | When::Closes(_))
    }
    /// Has this happened between two looks?
    pub fn happened(&self, was: &Facts, now: &Facts) -> bool {
        fn both<'a, T>(a: &'a Option<T>, b: &'a Option<T>) -> Option<(&'a T, &'a T)> {
            a.as_ref().zip(b.as_ref())
        }
        let has = |all: &[String], x: &str| all.iter().any(|a| a.to_lowercase().contains(x));
        let flips = |x: Option<(bool, bool)>, to: bool| x.is_some_and(|(a, b)| a != to && b == to);
        match self {
            // The shell asks for this one by itself.
            When::Start => false,
            When::Lock => !was.locked && now.locked,
            When::Unlock => was.locked && !now.locked,
            When::Headphones(on) => flips(was.headphones.zip(now.headphones), *on),
            When::Output(n) => both(&was.output, &now.output).is_some_and(|(a, b)| a != b && b.to_lowercase().contains(n)),
            When::Power(on) => flips(was.plugged.zip(now.plugged), *on),
            When::Below(n) => was.percent.zip(now.percent).is_some_and(|(a, b)| a > *n && b <= *n),
            When::Above(n) => was.percent.zip(now.percent).is_some_and(|(a, b)| a < *n && b >= *n),
            When::Drive(n) => both(&was.drives, &now.drives).is_some_and(|(a, b)| b.iter().any(|d| !a.contains(d) && d.to_lowercase().contains(n))),
            When::Wifi(n) => both(&was.wifi, &now.wifi).is_some_and(|(a, b)| a != b && b.to_lowercase().contains(n)),
            When::Screens(n) => was.screens.zip(now.screens).is_some_and(|(a, b)| a != b && b == *n),
            When::Opens(n) => both(&was.apps, &now.apps).is_some_and(|(a, b)| !has(a, n) && has(b, n)),
            When::Closes(n) => both(&was.apps, &now.apps).is_some_and(|(a, b)| has(a, n) && !has(b, n)),
            When::Time(m, weekdays) => {
                // The last time it was that minute.
                let at = now.minute - (now.minute - m).rem_euclid(1440);
                // 1970 began on a Thursday.
                let day = (at.div_euclid(1440) + 3).rem_euclid(7);
                was.minute > 0 && at > was.minute && now.minute - at <= LATE && !(*weekdays && day > 4)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_what_people_write() {
        assert_eq!(rule("Headphones = spotify: ; volume 30;"), Some(Rule { when: When::Headphones(true), doing: vec!["spotify:".into(), "volume 30".into()] }));
        // An address has equals signs of its own.
        assert_eq!(rule("9:05 = https://a.com/?a=b").unwrap(), Rule { when: When::Time(545, false), doing: vec!["https://a.com/?a=b".into()] });
        assert_eq!(rule("below 20% = quiet on").unwrap().when, When::Below(20));
        for bad in ["", "headphones", "headphones =", "output = x", "25:00 = x", "below 0 = x", "sometimes = x", "screens many = x"] {
            assert_eq!(rule(bad), None, "{bad}");
        }
        assert!(READY.iter().all(|r| rule(r).is_some()));
    }
    #[test]
    fn happens_once_when_it_changes() {
        let h = When::Headphones(true);
        let f = |on: Option<bool>| Facts { headphones: on, ..Default::default() };
        assert!(h.happened(&f(Some(false)), &f(Some(true))));
        assert!(!h.happened(&f(Some(true)), &f(Some(true))));
        assert!(!h.happened(&f(None), &f(Some(true))), "it was so before anybody looked");
        let b = |p| Facts { percent: Some(p), ..Default::default() };
        assert!(When::Below(20).happened(&b(21), &b(20)) && !When::Below(20).happened(&b(20), &b(19)));
        let apps = |a: &[&str]| Facts { apps: Some(a.iter().map(|x| x.to_string()).collect()), ..Default::default() };
        assert!(When::Opens("spot".into()).happened(&apps(&["Notes"]), &apps(&["Notes", "Spotify"])));
        assert!(When::Closes("spot".into()).happened(&apps(&["Spotify"]), &apps(&[])));
    }
    #[test]
    fn times_come_once_and_not_much_too_late() {
        // 5 January 1970 was a Monday.
        let monday = 4 * 1440;
        let at = |m: i64| Facts { minute: m, ..Default::default() };
        let nine = When::Time(540, true);
        assert!(nine.happened(&at(monday + 539), &at(monday + 540)));
        assert!(!nine.happened(&at(monday + 540), &at(monday + 541)));
        assert!(nine.happened(&at(monday + 100), &at(monday + 560)), "woken up a little later");
        assert!(!nine.happened(&at(monday + 100), &at(monday + 700)));
        assert!(!nine.happened(&at(0), &at(monday + 540)), "the first look");
        assert!(!nine.happened(&at(monday - 1440 + 539), &at(monday - 1440 + 540)), "Sunday");
        assert!(When::Time(540, false).happened(&at(monday - 1440 + 539), &at(monday - 1440 + 540)));
    }
}

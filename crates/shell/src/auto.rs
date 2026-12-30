//! Automations, care for the battery, and making room. Nothing here looks at anything by itself: it is told.
use crate::app::App;
use crate::jobs;
use crate::state::*;
use crate::views::topic;
use smooth_core::auto::{Facts, Rule, When};
use smooth_core::date::DAY;
use smooth_core::i18n::{percent, tr};
use smooth_core::removal::Remove;
use smooth_platform::power::Battery;
use smooth_platform::{clean, stats::Since, util};
use std::sync::Arc;

#[derive(Default)]
pub struct Auto {
    was: Option<Facts>,
    pub locked: bool,
    /// The names of the drives, once they were looked at.
    drives: Option<Vec<String>>,
    /// What everything had done when the plug was pulled.
    since: Option<Arc<Since>>,
}

impl App {
    fn facts(&self, rules: &[Rule]) -> Facts {
        let st = &self.st;
        let out = st.sound.devices.iter().find(|d| d.id == st.sound.device);
        let apps = || st.tasks.iter().filter(|t| !t.windows.is_empty()).map(|t| st.app_name(&t.id)).collect();
        Facts {
            locked: self.auto.locked,
            headphones: out.map(|d| d.headphones),
            output: out.map(|d| d.name.clone()),
            plugged: st.battery.map(|b| b.plugged),
            percent: st.battery.map(|b| b.percent),
            drives: self.auto.drives.clone(),
            wifi: (st.net != Default::default()).then(|| if st.net.wireless { st.net.name.clone() } else { String::new() }),
            screens: Some(self.screens.len()).filter(|n| *n > 0),
            apps: rules.iter().any(|r| r.when.is_app()).then(apps),
            minute: util::local_now().div_euclid(60),
        }
    }
    /// Something may have changed: do what the rules say about it.
    pub fn automate(&mut self) {
        if self.st.cfg.auto.rules.is_empty() || self.run.hands_off {
            self.auto.was = None;
            return;
        }
        let rules: Vec<Rule> = self.st.cfg.auto.rules().collect();
        let now = self.facts(&rules);
        if self.auto.was.as_ref() == Some(&now) {
            return;
        }
        // Kept before anything is done, because that may lead here again.
        let Some(was) = self.auto.was.replace(now.clone()) else { return };
        for r in rules.iter().filter(|r| r.when.happened(&was, &now)) {
            r.doing.iter().for_each(|d| self.follow(d));
        }
    }
    /// The drives were looked at. The first time is a moment after the start, when everything else is there too.
    pub fn drives_known(&mut self) {
        let first = self.auto.drives.is_none();
        self.auto.drives = Some(self.st.drives.iter().map(crate::handy::drive_name).collect());
        if first && !self.run.hands_off {
            let doing: Vec<String> = self.st.cfg.auto.rules().filter(|r| r.when == When::Start).flat_map(|r| r.doing).collect();
            doing.iter().for_each(|d| self.follow(d));
        }
        self.automate();
    }

    pub fn mind_battery(&mut self, was: Option<Battery>, now: Option<Battery>) {
        let Some(b) = now else { return };
        if b.plugged {
            self.auto.since = None;
            self.st.busiest.clear();
        } else if self.auto.since.is_none() {
            jobs::work(&self.link, "since", Since::now, |a, s| a.auto.since = Some(Arc::new(s)));
        }
        let Some(was) = was else { return };
        let (high, low) = (self.st.cfg.alerts.battery_high as u8, self.st.cfg.alerts.battery_low as u8);
        if high > 0 && b.plugged && was.percent < high && b.percent >= high {
            self.say(&tr("Charged to {}").replace("{}", &percent(b.percent)), tr("Unplugging it now is good for the battery"));
        } else if low > 0 && !b.plugged && was.percent > low && b.percent <= low {
            self.say(&tr("{} left").replace("{}", &percent(b.percent)), tr("Time to plug it in"));
        }
    }
    pub fn who_was_busy(&mut self) {
        let Some(s) = self.auto.since.clone() else { return };
        jobs::work(
            &self.link,
            "busiest",
            move || s.busiest(3),
            |a, v| {
                // Plugged in meanwhile.
                if a.auto.since.is_some() {
                    a.st.busiest = v;
                    a.dirty |= topic::POWER | topic::VIEW;
                }
            },
        );
    }

    pub fn look_for_room(&mut self) {
        self.st.room = None;
        jobs::work(&self.link, "room", clean::look, |a, r| {
            a.st.room = Some(r);
            a.dirty |= topic::VIEW;
        });
    }
    pub fn clear_temp(&mut self) {
        if self.run.hands_off {
            return;
        }
        jobs::work(&self.link, "clean", clean::clear_temp, |a, freed| {
            a.say(&tr("{} more room").replace("{}", &crate::ui::bytes(freed)), "");
            a.look_for_room();
        });
    }
    pub fn empty_bin(&mut self) {
        if self.run.hands_off {
            return;
        }
        self.expect();
        self.close(false);
        jobs::work(&self.link, "bin", clean::empty_bin, |_, ()| {});
    }
}

/// Apps that can go because nobody has opened them for three months: their ids, and when that was. Those Windows knows
/// nothing about are left out.
pub fn idle_apps(st: &State) -> Vec<(String, i64)> {
    let Some(r) = &st.room else { return vec![] };
    let long_ago = util::now() - 90 * DAY;
    let mut v: Vec<(String, i64)> = st
        .apps
        .iter()
        .filter(|a| a.remove != Remove::No && !st.screen.days.values().any(|d| d.contains_key(&a.id)) && !st.owner.values().any(|o| *o == a.id))
        .filter_map(|a| Some((a.id.clone(), *r.used.get(&a.id).filter(|t| **t < long_ago)?)))
        .collect();
    v.sort_by_key(|a| a.1);
    v.truncate(12);
    v
}

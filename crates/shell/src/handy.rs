//! Small helpers that wait for something to happen: a drive, a download, a meeting.
use crate::app::{App, Tick};
use crate::jobs::{self, Msg};
use crate::state::*;
use crate::views::topic;
use smooth_core::i18n::tr;
use smooth_core::stash::{together, StashKind};
use smooth_platform::{landing, usb, util};
use std::time::{Duration, Instant};

impl App {
    /// See which drives can be unplugged.
    pub fn look_at_drives(&mut self) {
        jobs::work(&self.link, "drives", usb::drives, |a, found| {
            a.st.drives = found;
            a.dirty |= topic::DISKS;
            a.drives_known();
        });
    }
    pub fn eject(&mut self, d: usb::Drive) {
        if self.run.hands_off {
            return;
        }
        self.close(true);
        let name = drive_name(&d);
        jobs::work(
            &self.link,
            "eject",
            move || usb::eject(&d),
            move |a, done| {
                match done {
                    Ok(()) => a.say(tr("You can unplug it"), &name),
                    Err(by) if by.is_empty() => a.say(tr("Something is still using it"), &name),
                    Err(by) => a.say(&tr("{} is still using it").replace("{}", &by.join(", ")), &name),
                }
                a.look_at_drives();
            },
        );
    }

    /// Listen for finished downloads exactly while that is wanted.
    pub fn mind_downloads(&mut self) {
        let wanted = self.st.cfg.alerts.downloads && !self.run.hands_off;
        if wanted != self.landing.is_some() {
            self.landing = if wanted { landing::watch(util::downloads(), self.link.post(Msg::Landed)) } else { None };
        }
    }
    pub fn landed(&mut self, path: String) {
        if !self.game && std::path::Path::new(&path).is_file() {
            self.st.got = Some(Got { path, until: Instant::now() + Duration::from_secs(self.st.cfg.alerts.seconds as u64) });
            self.dirty |= topic::PILL | topic::NOTES;
        }
    }

    /// Into the meeting that is on or about to begin.
    pub fn join(&mut self) {
        match self.st.meeting(3600).map(|e| e.link.clone()) {
            Some(l) => {
                self.act(Act::Url(l), self.keyboard());
            }
            None => self.say(tr("No meeting with a link in the next hour"), ""),
        }
    }

    /// Choose one more to paste together with others, or leave it out again.
    pub fn mark_clip(&mut self, id: u64) {
        let m = &mut self.st.marks;
        match m.iter().position(|x| *x == id) {
            Some(i) => drop(m.remove(i)),
            None => m.push(id),
        }
        self.dirty |= topic::VIEW;
    }
    /// The marked ones, in the order they were chosen.
    pub fn paste_marked(&mut self) {
        let marks = std::mem::take(&mut self.st.marks);
        let all: Vec<&StashKind> = marks.iter().filter_map(|id| self.st.stash.get(*id)).map(|i| &i.kind).collect();
        if let Some(k) = together(&all) {
            self.paste_kind(k);
        }
    }
    pub fn look_later_at_drives(&mut self) {
        // Windows gives a drive its letter and its name one after the other.
        self.later(Tick::Drives, 700);
    }
}

pub fn drive_name(d: &usb::Drive) -> String {
    let letters = d.letters.iter().map(|l| format!("{l}:")).collect::<Vec<_>>().join(" ");
    if d.name.is_empty() {
        letters
    } else {
        format!("{} ({letters})", d.name)
    }
}

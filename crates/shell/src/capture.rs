//! Films and pictures of the screen: when the recorder runs, and what is said about it.
use crate::acts::At;
use crate::app::{App, Tick};
use crate::jobs::{self, Msg};
use crate::overlay::Slot;
use crate::state::*;
use crate::views::topic;
use smooth_core::i18n::tr;
use smooth_platform::keys::Take;
use smooth_platform::record::{Cmd, Event, Recorder, Setup};
use smooth_platform::{util, wins};
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Filming {
    on: Option<(Recorder, Setup, Instant)>,
    /// Films that are still being finished, so that leaving waits for them.
    ending: Vec<std::thread::JoinHandle<()>>,
}
impl Filming {
    /// Let go of the recorder. It may have a long film to finish, and nobody should wait for that.
    fn release(&mut self) {
        self.ending.retain(|t| !t.is_finished());
        if let Some((r, ..)) = self.on.take() {
            self.ending.extend(std::thread::Builder::new().name("film ends".into()).spawn(move || drop(r)).ok());
        }
    }
    /// Smooth ends: whatever is being written is made whole first.
    pub fn end(&mut self) {
        self.on = None;
        for t in self.ending.drain(..) {
            let _ = t.join();
        }
    }
}
/// The same film but for the microphone, which can change on the way.
fn alike(a: &Setup, b: &Setup) -> bool {
    Setup { mic: b.mic, ..a.clone() } == *b
}

impl App {
    pub fn capture_folder(&self) -> PathBuf {
        crate::views::capture::folder(&self.st.cfg).into()
    }
    /// A new file, called after the program that is in front.
    fn capture_file(&self, ext: &str) -> PathBuf {
        let mut front = wins::foreground();
        if self.screens.iter().any(|s| s.input == front) {
            front = self.before();
        }
        let app = self.st.owner.get(&front).map(|id| self.st.app_name(id)).unwrap_or_default();
        self.capture_folder().join(format!("{}.{ext}", smooth_core::clip::file_name(&app, util::local_now())))
    }
    fn capture_setup(&self, monitor: isize) -> Setup {
        let c = &self.st.cfg.capture;
        Setup { monitor, fps: c.fps, height: c.height, quality: c.quality, sound: c.sound, mic: c.mic, cursor: c.cursor }
    }
    fn capture_say(&mut self, title: &str, body: &str, file: &str) {
        self.say(title, body);
        if let Some(t) = &mut self.st.toast {
            t.to = To::File(file.into());
        }
        // Over a game or a video the pill has to come out for it.
        self.aside();
    }
    /// Have a recorder exactly while something is recorded or kept.
    pub fn capture_wanted(&mut self) {
        self.capture_on(None);
    }
    fn capture_on(&mut self, monitor: Option<isize>) {
        let keep = self.st.cfg.capture.keep;
        if self.st.capture.since.is_none() && !keep {
            return self.filming.release();
        }
        let running = self.filming.on.as_ref().map(|r| r.1.clone());
        let setup = self.capture_setup(monitor.or(running.as_ref().map(|s| s.monitor)).unwrap_or_else(|| self.here()));
        if running.is_some_and(|r| alike(&r, &setup)) {
            return;
        }
        self.filming.release();
        let r = Recorder::start(setup.clone(), self.link.post(Msg::Capture));
        if keep {
            r.send(Cmd::Keep(self.st.cfg.capture.keep_seconds));
        }
        self.filming.on = Some((r, setup, Instant::now()));
    }
    fn capture_send(&self, c: Cmd) {
        if let Some((r, ..)) = &self.filming.on {
            r.send(c);
        }
    }
    /// Begin a film of the screen that is used now, or end the one that is being made.
    pub fn record(&mut self) {
        let film = self.capture_file("mp4");
        if self.st.capture.since.take().is_some() {
            self.capture_send(Cmd::StopRecord);
            // Settings that were changed meanwhile count from now on.
            self.capture_wanted();
        } else {
            let monitor = self.here();
            self.close(true);
            self.st.capture.since = Some(Instant::now());
            self.capture_on(Some(monitor));
            self.capture_send(Cmd::Record(film));
            if self.game || !self.covered.is_empty() {
                self.capture_say(tr("Recording"), tr("The same keys end it"), "");
            }
        }
        self.dirty |= topic::CAPTURE;
    }
    pub fn save_replay(&mut self) {
        if !self.st.cfg.capture.keep || self.filming.on.is_none() {
            return self.capture_say(tr("Instant replay is off"), tr("Switch it on first, then the last seconds are there to be saved"), "");
        }
        self.capture_send(Cmd::SaveKept(self.capture_file("mp4")));
    }
    pub fn picture_now(&mut self) {
        jobs::picture(&self.link, self.here(), self.capture_file("png"));
    }
    pub fn picture_done(&mut self, r: Result<PathBuf, String>) {
        match r {
            Ok(p) => self.capture_saved(tr("Screenshot saved"), p),
            Err(e) => self.capture_say(tr("That did not work"), &e, ""),
        }
    }
    fn capture_saved(&mut self, title: &str, p: PathBuf) {
        let name = p.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        self.capture_say(title, &name, &p.to_string_lossy());
        if self.panel() == Some(&What::Capture) {
            jobs::films(&self.link, self.capture_folder());
        }
    }
    pub fn capture_event(&mut self, e: Event) {
        match e {
            Event::Saved(p, replay) => self.capture_saved(if replay { tr("Replay saved") } else { tr("Recording saved") }, p),
            Event::NotSaved(_, why) => {
                self.st.capture.since = None;
                self.capture_say(tr("The recording could not be saved"), &why, "");
                self.capture_wanted();
            }
            Event::Failed(why) => {
                let long = self.filming.on.as_ref().is_some_and(|r| r.2.elapsed() > Duration::from_secs(10));
                let film = self.st.capture.since.take().is_some();
                self.filming.release();
                if film || !long {
                    self.capture_say(tr("The screen cannot be recorded"), &why, "");
                }
                if long {
                    // The screen went to sleep or was plugged in elsewhere: try again in a moment.
                    self.later(Tick::Capture, 3000);
                } else if self.st.cfg.capture.keep {
                    self.set(|c| c.capture.keep = false);
                }
            }
        }
        self.dirty |= topic::CAPTURE;
    }
    pub fn capture_changed(&mut self, was: &smooth_core::config::Capture) {
        let now = self.st.cfg.capture.clone();
        if was.mic != now.mic {
            self.capture_send(Cmd::Mic(now.mic));
        }
        if (was.keep, was.keep_seconds) != (now.keep, now.keep_seconds) {
            self.capture_send(Cmd::Keep(if now.keep { now.keep_seconds } else { 0 }));
        }
        // A film that is being made stays as it began.
        if self.st.capture.since.is_none() {
            self.capture_wanted();
        }
        self.dirty |= topic::CAPTURE;
    }
    pub fn capture_key(&mut self, t: Take) {
        let monitor = self.here();
        let at = At { monitor, slot: Slot::Sheet, from: Default::default(), x: 0.0, y: 0.0 };
        match t {
            Take::Panel => self.act(Act::Toggle(What::Capture), at),
            Take::Record => self.record(),
            Take::Replay => self.save_replay(),
            Take::Picture => self.act(Act::Picture, at),
            Take::Mic => {
                self.set(|c| c.capture.mic ^= true);
                let on = self.st.cfg.capture.mic;
                self.capture_say(tr("Microphone"), if on { tr("On") } else { tr("Off") }, "");
            }
        }
    }
}

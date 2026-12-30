//! Doing what was asked for.
use crate::app::{App, Tick};
use crate::jobs;
use crate::overlay::{grows_from, panel_owner, Slot};
use crate::state::*;
use crate::surface::{Poke, STEP};
use crate::views::topic;
use smooth_core::edit::TextBox;
use smooth_core::i18n::tr;
use smooth_core::removal::Remove;
use smooth_core::stash::StashKind;
use smooth_core::store::{OwnEvent, Todo};
use smooth_core::{quickadd, Rect};
use smooth_platform::{apps, audio, clipboard, media, net, notify, power, taskbar, tray, util, wallpaper, wins};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::RECT;

/// Where an action was started.
#[derive(Clone, Copy)]
pub struct At {
    pub monitor: isize,
    pub slot: Slot,
    pub from: Rect,
    pub x: f32,
    pub y: f32,
}

impl App {
    /// Send a window to a part of its screen and bring it forward.
    pub fn snap(&mut self, h: isize, s: smooth_core::layout::Snap) {
        if h == 0 || !wins::exists(h) || wins::shell_overlay(h) {
            return;
        }
        if wins::snap(h, s) {
            wins::activate(h);
        }
        self.after(Tick::Windows, 200);
    }
    /// What a shortcut of the user's own leads to.
    pub fn shortcut(&mut self, n: usize) {
        if let Some(b) = self.st.cfg.general.shortcuts.get(n).and_then(|l| smooth_core::binds::parse(l)) {
            self.follow(&b.target);
        }
    }
    /// Do what a shortcut or an automation leads to.
    pub fn follow(&mut self, what: &str) {
        use smooth_core::binds::{target, Target};
        use smooth_platform::keys::{Key, Take};
        let front = wins::foreground();
        match target(what) {
            Target::Volume(v) => _ = self.to.audio.send(audio::Cmd::Volume(v as f32 / 100.0)),
            Target::Mute(on) => {
                if self.st.sound.muted != on {
                    let _ = self.to.audio.send(audio::Cmd::ToggleMute);
                }
            }
            Target::Quiet(on) => self.set(move |c| c.alerts.do_not_disturb = on),
            Target::Dark(on) => self.set(move |c| c.look.theme = if on { smooth_core::config::Theme::Dark } else { smooth_core::config::Theme::Light }),
            Target::Output(name) => match self.st.sound.devices.iter().find(|d| d.name.to_lowercase().contains(&name)).map(|d| d.id.clone()) {
                Some(id) => self.act(Act::Output(id), self.keyboard()),
                None => self.say(tr("No output"), &name),
            },
            Target::Profile(name) => {
                if let Some(p) = self.st.cfg.bar.profiles.iter().find(|p| p.name.to_lowercase() == name).cloned() {
                    self.set(move |c| c.bar.order.clone_from(&p.order));
                }
            }
            Target::Start => self.key(Key::Win),
            Target::Search => self.key(Key::Search),
            Target::Quick => self.key(Key::Quick),
            Target::Clipboard => self.key(Key::Clips),
            Target::Notifications => self.key(Key::Notifications),
            Target::Home => self.key(Key::Home),
            Target::Weather => self.key(Key::Weather),
            Target::Todo => self.key(Key::Todo),
            Target::ScreenTime => self.key(Key::ScreenTime),
            Target::Picker => self.key(Key::Picker),
            Target::OnTop => self.key(Key::OnTop),
            Target::Focus => self.key(Key::FocusTimer),
            Target::Mic => self.mic_off(),
            Target::Meeting => self.join(),
            Target::Words => self.change_selection(),
            Target::Phone => self.open_phone(Default::default()),
            Target::Desktop => self.show_desktop(),
            Target::Settings => self.open(What::Settings(Page::General), Some(self.here()), None),
            Target::Capture => self.key(Key::Capture(Take::Panel)),
            Target::Lights => self.set(|c| c.lights.on ^= true),
            Target::Connections => self.act(Act::Reach(String::new()), self.keyboard()),
            Target::Whiteboard => self.act(Act::Board(false), self.keyboard()),
            Target::Draw => self.act(Act::Board(true), self.keyboard()),
            Target::Record => self.key(Key::Capture(Take::Record)),
            Target::Replay => self.key(Key::Capture(Take::Replay)),
            Target::Picture => self.key(Key::Capture(Take::Picture)),
            Target::NextScreen => self.act(Act::NextScreen(front), self.keyboard()),
            Target::Snap(s) => self.snap(front, s),
            Target::Zone(z) => self.place_in_zone(front, &z),
            Target::Space(s) => self.space_named(&s),
            Target::Open(what) => {
                let (program, given) = smooth_core::binds::command(&what, |p| std::path::Path::new(p).exists());
                if given.is_empty() {
                    self.act(Act::Url(program), self.keyboard());
                } else {
                    self.act(Act::Run(program, given), self.keyboard());
                }
            }
        }
    }
    /// Switch the microphone off for every program, or on again, and say which.
    pub fn mic_off(&mut self) {
        let Some(off) = self.st.sound.mic_off.map(|off| !off) else { return self.say(tr("There is no microphone"), "") };
        self.st.sound.mic_off = Some(off);
        let _ = self.to.audio.send(audio::Cmd::MicOff(off));
        let who: Vec<String> = self.st.in_use.microphone.iter().map(|m| self.st.app_name(m)).collect();
        self.say(if off { tr("Microphone is off") } else { tr("Microphone is on") }, &who.join(", "));
        self.dirty |= topic::SOUND;
    }
    /// Keep a window above the others, or let it go, and say which.
    pub fn on_top(&mut self, h: isize) {
        if h == 0 || !wins::exists(h) {
            return;
        }
        let on = !wins::topmost(h);
        wins::set_topmost(h, on);
        self.say(&format!("{}: {}", tr("Keep on top"), if on { tr("On") } else { tr("Off") }), &wins::title(h));
    }
    /// The pointer has stayed in a corner of a screen: do what that corner is for.
    pub fn corner_reached(&mut self) {
        use smooth_core::config::Corner;
        let Some((n, k)) = self.corner else { return };
        let Some(monitor) = self.screens.get(n).map(|s| s.m.id) else { return };
        if self.game || self.covered.contains(&monitor) || !matches!(self.grab, crate::input::Grab::None) {
            return;
        }
        let act = match self.st.cfg.general.corners[k] {
            Corner::Nothing => return,
            Corner::Desktop => Act::ShowDesktop,
            Corner::Start => Act::Toggle(What::Start),
            Corner::Home => Act::Toggle(What::Home),
            Corner::Quick => Act::Toggle(What::Quick(Quick::Main)),
            Corner::Windows => Act::Does(smooth_platform::keys::Does::TaskView),
            Corner::Lock => Act::Session(Session::Lock),
        };
        let (x, y) = self.screens[n].desktop_point(self.last.0, self.last.1);
        self.act(act, At { monitor, slot: Slot::Pop, from: smooth_core::rect(x, y, 0.0, 0.0), x, y });
    }
    pub fn show_desktop(&mut self) {
        self.close(false);
        if !taskbar::toggle_desktop() {
            self.say(tr("Show desktop"), tr("That did not work"));
        }
    }
    pub fn act(&mut self, a: Act, at: At) {
        // A menu is gone once something was chosen from it.
        if at.slot == Slot::Menu {
            self.close_menu();
        }
        match a {
            Act::None | Act::Slide(_) => {}
            Act::Open(What::Menu(m)) => {
                // A menu of the bar has nothing to do with the panel that is open next to it.
                if matches!(at.slot, Slot::Bar(i) if self.panel().is_some_and(|p| grows_from(&self.st, p) != Some(i))) {
                    self.close(false);
                }
                self.open_menu(What::Menu(m), at.monitor, at.x, at.y)
            }
            // It must not take the keyboard from whatever the screenshot is for.
            Act::Open(What::Shot) => self.open_soft(What::Shot, at.monitor, at.from),
            Act::Open(w) => {
                let from = matches!(w, What::Windows(_)).then_some(at.from);
                self.open(w, Some(at.monitor), from)
            }
            Act::Toggle(w) => {
                if self.is_open(&w, at.monitor) && !self.soft {
                    self.close(true)
                } else {
                    let from = (self.st.cfg.bar.floating_panels && panel_owner(&w).is_some() || matches!(w, What::Widget(smooth_core::config::Island::Apps))).then_some(at.from);
                    self.open(w, Some(at.monitor), from)
                }
            }
            Act::Close => self.close(true),

            Act::App(id) => self.app(&id, at.monitor),
            Act::Windows(id) => self.open(What::Windows(id), Some(at.monitor), Some(at.from)),
            Act::Launch(id) => self.launch(id, false),
            Act::Admin(id) => self.launch(id, true),
            Act::NewWindow(id) => self.launch(id, false),
            Act::Pin(id) => {
                let mut v = self.st.pins().to_vec();
                if !v.contains(&id) {
                    v.push(id);
                }
                self.set(|c| c.bar.pins = Some(v));
            }
            Act::Unpin(id) => {
                let mut v = self.st.pins().to_vec();
                v.retain(|p| *p != id);
                self.set(|c| c.bar.pins = Some(v));
            }
            Act::StartPin(id, on) => {
                let mut v = crate::views::start::pinned(&self.st);
                v.retain(|p| *p != id);
                if on {
                    v.push(id);
                }
                self.set(|c| c.bar.start_pins = Some(v));
            }
            Act::Uninstall(id) => {
                self.expect();
                self.close(false);
                if let Some(a) = self.st.app(&id).cloned() {
                    if matches!(a.remove, Remove::Package(_)) {
                        self.say(&tr("Uninstalling {}").replace("{}", &a.name), "");
                    }
                    jobs::uninstall(&self.link, a);
                }
            }
            Act::HideApp(id) => self.set(|c| c.bar.hidden_apps.push(id)),
            Act::ChooseIcon(id) => {
                self.close(false);
                jobs::choose_icon(&self.link, id);
            }
            Act::ResetIcon(id) => self.set(|c| {
                c.bar.icons.remove(&id);
            }),
            Act::CloseApp(id) => {
                for h in self.windows_of(&id, at.monitor) {
                    wins::close(h);
                }
            }
            Act::EndTask(id) => {
                let mut pids: Vec<u32> = self.st.wins.iter().filter(|w| self.st.owner.get(&w.hwnd) == Some(&id)).map(|w| w.pid).collect();
                pids.sort_unstable();
                pids.dedup();
                let failed = pids.into_iter().filter(|p| !wins::end_task(*p)).count();
                if failed > 0 {
                    self.say(tr("Windows did not allow it"), &self.st.app_name(&id));
                }
            }
            Act::EndExe(exe) => {
                let pids = smooth_platform::stats::pids_of(&exe);
                let failed = pids.iter().filter(|p| !wins::end_task(**p)).count();
                if failed > 0 || pids.is_empty() {
                    self.say(tr("Windows did not allow it"), &self.st.app_name(&exe));
                }
                self.dirty |= topic::ALL;
            }
            Act::EndProcess(pid) => {
                if !wins::end_task(pid) {
                    self.say(tr("Windows did not allow it"), "");
                }
            }
            Act::Window(h) => {
                self.close(false);
                wins::activate(h);
            }
            Act::ShowDesktop => self.show_desktop(),
            Act::Minimize(h) => {
                wins::minimize(h);
                self.after(Tick::Windows, 200);
            }
            Act::Zoom(h) => {
                wins::zoom(h);
                wins::activate(h);
            }
            Act::OnTop(h) => self.on_top(h),
            Act::Jot(n) => {
                if n < self.st.jots.len() {
                    self.st.jots.remove(n);
                    self.jots_changed();
                }
            }
            Act::Gadget(g) => self.gadget(g),
            Act::GadgetScreen(g) => self.gadget_to_next_screen(g),
            Act::Script => {
                self.cancel(Tick::Script);
                self.after(Tick::Script, 0);
            }
            Act::SaveLayout => {
                let places: Vec<_> = self.st.wins.iter().filter_map(|w| Some((self.st.owner.get(&w.hwnd)?.clone(), wins::placement(w.hwnd)?))).map(|(app, (at, large))| (app, at, large)).collect();
                let n = places.len();
                self.st.places = places;
                let saved = smooth_core::store::save(&smooth_platform::util::data_dir().join("windows.json"), &self.st.places).is_ok();
                self.close(true);
                self.say(tr("Window layout"), &if saved { tr("{} windows remembered").replace("{}", &n.to_string()) } else { tr("That did not work").to_string() });
            }
            Act::RestoreLayout => {
                let apps: Vec<String> = self.st.places.iter().map(|p| p.0.clone()).collect();
                let open: Vec<(isize, String)> = self.st.wins.iter().filter_map(|w| Some((w.hwnd, self.st.owner.get(&w.hwnd)?.clone()))).collect();
                let plan = smooth_core::layout::places_again(&apps, &open);
                let done = plan.iter().filter(|(h, k)| wins::set_placement(*h, self.st.places[*k].1, self.st.places[*k].2)).count();
                self.close(true);
                self.say(tr("Window layout"), &if self.st.places.is_empty() { tr("Nothing is remembered yet").to_string() } else { tr("{} windows put back").replace("{}", &done.to_string()) });
                self.after(Tick::Windows, 200);
            }
            Act::MinimizeOthers(h) => {
                let monitor = self.st.wins.iter().find(|w| w.hwnd == h).map(|w| w.monitor);
                for w in self.st.wins.iter().filter(|w| w.hwnd != h && !w.minimized && Some(w.monitor) == monitor) {
                    wins::minimize(w.hwnd);
                }
                self.after(Tick::Windows, 200);
            }
            Act::Does(does) => {
                self.close(false);
                if !smooth_platform::keys::windows_does(does) {
                    self.say(tr("Windows did not allow it"), "");
                }
            }
            Act::Record => self.record(),
            Act::SaveReplay => self.save_replay(),
            Act::Picture => {
                // The panel is not part of the picture.
                let open = self.shown.panel.is_some();
                self.close(true);
                self.later(Tick::Picture, if open { 450 } else { 0 });
            }
            Act::KeepReplay => self.set(|c| c.capture.keep ^= true),
            Act::CaptureMic => self.set(|c| c.capture.mic ^= true),
            Act::CaptureFolder => {
                let dir = self.capture_folder();
                let _ = std::fs::create_dir_all(&dir);
                self.act(Act::Url(dir.to_string_lossy().into_owned()), at);
            }
            Act::Awake => {
                self.st.awake ^= true;
                power::awake(self.st.awake);
                self.dirty |= topic::VIEW;
            }
            Act::DesktopIcons => {
                if wins::toggle_desktop_icons() {
                    // Explorer does it when it gets to it; what the button shows is what it will be.
                    self.st.desk_icons = self.st.desk_icons.map(|on| !on);
                    self.dirty |= topic::VIEW;
                }
            }
            Act::Profile(n) => {
                if let Some(p) = self.st.cfg.bar.profiles.get(n).cloned() {
                    self.close(false);
                    self.set(move |c| c.bar.order.clone_from(&p.order));
                    self.say(tr("Bar"), &p.name);
                }
            }
            Act::Snap(h, s) => self.snap(h, s),
            Act::NextScreen(h) => {
                if h != 0 && wins::exists(h) && !wins::next_screen(h) {
                    self.say(tr("Windows did not allow it"), &wins::title(h));
                }
                self.after(Tick::Windows, 200);
            }
            Act::Opacity(h, p) => util::thread("opacity", move || {
                wins::set_opacity(h, p);
            }),
            Act::RunDialog => {
                self.close(false);
                util::thread("run", || {
                    taskbar::run_dialog();
                });
            }
            Act::CloseWindow(h) => {
                wins::close(h);
                self.st.wins.retain(|x| x.hwnd != h);
                self.st.switch.retain(|x| *x != h);
                self.switch_all.retain(|x| *x != h);
                self.st.selected = self.st.selected.min(self.st.switch.len().saturating_sub(1));
                self.dirty |= topic::ALL;
                self.after(Tick::Windows, 200);
            }

            Act::Media(c) => {
                if c == media::Cmd::Toggle {
                    // Do not wait for the player to answer.
                    if let Some(t) = &mut self.st.track {
                        (t.position, t.at, t.playing) = (t.now(), Instant::now(), !t.playing);
                        self.dirty |= topic::MEDIA;
                    }
                }
                let _ = self.to.media.send(c);
            }
            Act::Timer(s) => self.timer(s, false),
            Act::Focus => self.timer(self.st.cfg.home.focus_minutes * 60, true),
            Act::TimerPause => {
                if let Some(t) = &mut self.st.timer {
                    match t.paused.take() {
                        Some(left) => t.ends = Instant::now() + left,
                        None => t.paused = Some(t.left()),
                    }
                }
                self.cancel(Tick::Second);
                self.dirty |= topic::TIMER;
            }
            Act::TimerStop => {
                self.st.timer = None;
                self.cancel(Tick::Second);
                self.dirty |= topic::TIMER;
            }

            Act::Tab(t) => {
                self.set_field(None);
                self.st.tab = t;
                self.dirty |= topic::VIEW;
            }
            Act::Paste(id) => self.paste(id),
            Act::StashCopy(id) => self.copy_item(id),
            Act::Sort(s) => self.sort_clips(s),
            Act::Edit(p) => self.draw_on(p),
            Act::StashPin(id) => {
                if let Some(i) = self.st.stash.items.iter_mut().find(|i| i.id == id) {
                    i.pinned ^= true;
                }
                self.forget_pictures(vec![]);
            }
            Act::StashDelete(id) => {
                let gone = self.st.stash.remove(id);
                self.forget_pictures(gone);
            }
            Act::StashClear => {
                let gone = self.st.stash.clear();
                self.forget_pictures(gone);
            }
            Act::TodoDone(i) => {
                if let Some(t) = self.st.todos.get_mut(i) {
                    t.done ^= true;
                }
                self.todos_changed();
            }
            Act::TodoDelete(i) => {
                if i < self.st.todos.len() {
                    self.st.todos.remove(i);
                }
                self.todos_changed();
            }
            Act::Agent(id) => {
                if self.st.toast.as_ref().is_some_and(|t| t.to == To::Thread(id.clone())) {
                    self.st.toast = None;
                    self.dirty |= topic::NOTES;
                }
                if let Some(link) = smooth_platform::agents::root().and_then(|r| smooth_platform::agents::link(&r, &id)) {
                    self.act(Act::Url(link), at);
                }
            }
            Act::NoteOpen(id) => {
                let note = self.st.notes.iter().find(|n| n.id == id).or(self.st.toast.as_ref().map(|t| &t.note)).cloned();
                self.dismiss(id);
                match note {
                    Some(notify::Note { link: Some(l), .. }) => self.act(Act::Url(l), at),
                    Some(n) if !n.aumid.is_empty() => self.show(&self.st.sender(&n)),
                    _ => {}
                }
            }
            Act::NoteDismiss(id) => self.dismiss(id),
            Act::NotesClear => {
                self.to.notes(notify::Cmd::Clear);
                self.st.notes.clear();
                self.st.toast = None;
                self.dirty |= topic::NOTES;
            }
            Act::CopyCode => {
                if let Some(c) = self.st.code.clone() {
                    if self.copy(&c.digits) {
                        self.st.code = Some(Code { copied: true, until: Instant::now() + Duration::from_millis(1800), ..c });
                        self.dirty |= topic::PILL;
                    }
                }
            }

            Act::Day(d) => {
                self.st.day = d;
                self.dirty |= topic::VIEW;
            }
            Act::Month => {
                self.st.month ^= true;
                self.dirty |= topic::VIEW;
            }
            Act::EventDelete(i) => {
                if i < self.st.own.len() {
                    self.st.own.remove(i);
                }
                self.events_changed();
            }
            Act::Field(f) => self.set_field(Some(f)),
            Act::Submit(f) => self.submit(f),
            Act::Result(i) => {
                if let Some(h) = self.st.results.get(i).cloned() {
                    self.act(h.act, at);
                }
            }

            Act::Session(s) => {
                self.close(false);
                self.save();
                match s {
                    Session::Lock => util::session::lock(),
                    Session::Sleep => util::session::sleep(),
                    Session::SignOut => util::session::sign_out(),
                    Session::Restart => util::session::restart(),
                    Session::ShutDown => util::session::shut_down(),
                }
            }

            Act::Wifi(on) => {
                self.st.net.wifi = Some(on);
                let _ = self.to.net.send(net::Cmd::WifiPower(on));
                if on {
                    self.after(Tick::Rescan, 0);
                }
                self.dirty |= topic::NET;
            }
            Act::RefreshWifi => self.after(Tick::Rescan, 0),
            Act::Bluetooth(on) => {
                self.st.net.bluetooth = Some(on);
                let _ = self.to.net.send(net::Cmd::BluetoothPower(on));
                self.dirty |= topic::NET;
            }
            Act::Connect(ssid, ask) => {
                if ask {
                    self.st.drafts.insert(Field::WifiPassword, TextBox::default());
                    self.st.wifi_ask = Some(ssid);
                    self.set_field(Some(Field::WifiPassword));
                    self.dirty |= topic::VIEW;
                } else {
                    self.st.wifi_ask = None;
                    let _ = self.to.net.send(net::Cmd::Connect(ssid, None));
                }
            }
            Act::Disconnect => {
                let _ = self.to.net.send(net::Cmd::Disconnect);
            }
            Act::Output(id) => {
                self.st.sound.device.clone_from(&id);
                let _ = self.to.audio.send(audio::Cmd::Device(id));
                self.dirty |= topic::SOUND;
            }
            Act::Mixer => {
                self.st.mixer ^= true;
                let _ = self.to.audio.send(audio::Cmd::Watch(self.st.mixer));
                self.dirty |= topic::SOUND;
            }
            Act::Mute => {
                self.st.sound.muted ^= true;
                let _ = self.to.audio.send(audio::Cmd::ToggleMute);
                self.dirty |= topic::SOUND;
            }
            Act::MicOff => self.mic_off(),
            Act::MuteApp(exe, on) => {
                for s in self.st.sound.sessions.iter_mut().filter(|s| s.exe == exe) {
                    s.muted = on;
                }
                let _ = self.to.audio.send(audio::Cmd::SessionMute(exe, on));
                self.dirty |= topic::SOUND;
            }
            Act::Mode(m) => {
                self.st.mode = Some(m);
                let _ = self.to.power.send(power::Pick::Mode(m));
                self.dirty |= topic::POWER;
            }
            Act::Plan(id) => {
                self.st.plans.iter_mut().for_each(|p| p.active = p.id == id);
                let _ = self.to.power.send(power::Pick::Plan(id));
                self.dirty |= topic::POWER;
            }

            Act::Tray(i) => {
                let again = self.tray_click.take().is_some_and(|(k, t)| k == i && t.elapsed() < tray::double_click_time());
                if !again {
                    self.tray_click = Some((i, Instant::now()));
                    self.later(Tick::TrayClick, tray::double_click_time().as_millis() as u64);
                }
                self.tray_icon(i, at, if again { tray::Click::Double } else { tray::Click::Left });
            }
            Act::TrayMenu(i) => self.tray_icon(i, at, tray::Click::Right),

            Act::Wallpaper(p) => util::thread("set wallpaper", move || {
                wallpaper::set(&p);
            }),
            Act::ScreenDay(d) => {
                self.st.screen_day = d.clamp(-59, 0);
                self.dirty |= topic::VIEW | topic::SCREEN;
            }
            Act::Url(u) => {
                self.expect();
                self.close(false);
                let shot = u.starts_with("ms-screenclip:");
                util::thread("open", move || {
                    if shot {
                        // Our own panel should not be in the picture.
                        std::thread::sleep(Duration::from_millis(350));
                    }
                    util::open(&u);
                });
            }
            Act::Reach(what) => {
                self.expect();
                self.close(false);
                util::thread("open", move || crate::term::open(&what));
            }
            Act::Run(program, given) => {
                self.expect();
                self.close(false);
                util::thread("open", move || {
                    util::run(&program, &given, false);
                });
            }
            Act::Board(screen) => {
                // The panel is not part of the picture that is drawn on.
                let wait = if screen && self.shown.panel.is_some() { 450 } else { 0 };
                let monitor = if at.monitor != 0 { at.monitor } else { self.st.monitor };
                self.expect();
                self.close(screen);
                util::thread("open", move || crate::board::open(screen, monitor, Duration::from_millis(wait)));
            }
            Act::Draw(o) => {
                crate::board::keep(&o);
                self.st.board = o;
                self.dirty |= topic::VIEW;
            }
            Act::Reveal(p) => {
                self.expect();
                self.close(false);
                util::thread("open", move || util::reveal(&p));
            }
            Act::Copy(t) => {
                if self.copy(&t) {
                    self.close(true);
                    self.say(tr("Copied"), &t);
                }
            }
            Act::Town(t) => {
                self.st.drafts.insert(Field::Town, TextBox::default());
                self.set_field(None);
                self.set(|c| c.weather.town = Some(t));
            }
            Act::Set(f) => self.set(|c| f(c)),
            Act::Do(f) => f(self),
            Act::Autostart(on) => {
                if let Err(e) = crate::install::set_autostart(on) {
                    self.say(tr("That did not work"), &e.message());
                }
                self.st.autostart = crate::install::autostart();
                self.dirty |= topic::VIEW;
            }
            Act::Tweak(t, to) => {
                let (on, seen) = (to.unwrap_or_else(|| !t.get()), matches!(self.panel(), Some(What::Settings(Page::Windows))));
                // At once here. Others may take a while to answer.
                self.st.windows.on.retain(|x| *x != t);
                self.st.windows.on.extend(on.then_some(t));
                self.dirty |= topic::VIEW;
                let link = self.link.clone();
                let name = crate::views::settings::tweak_name(t).to_string();
                util::thread("tweak", move || link.send(crate::jobs::Msg::Tweaked(t.set(on).map(|_| (!seen).then_some((name, on))).map_err(|e| e.message()))));
            }
            Act::Level(l, n) => {
                let (from, to) = l.range();
                self.st.windows.levels.iter_mut().filter(|x| x.0 == l).for_each(|x| x.1 = n.clamp(from, to));
                self.dirty |= topic::VIEW;
                let link = self.link.clone();
                util::thread("tweak", move || link.send(crate::jobs::Msg::Tweaked(l.set(n).map(|_| None).map_err(|e| e.message()))));
            }
            Act::Startup(n, on) => {
                if let Some(i) = self.st.startup.as_mut().and_then(|v| v.get_mut(n)) {
                    i.on = on;
                    let i = i.clone();
                    self.dirty |= topic::VIEW;
                    crate::jobs::startup_set(&self.link, i, on);
                }
            }
            Act::Install => {
                let link = self.link.clone();
                smooth_platform::util::thread("install", move || link.send(crate::jobs::Msg::Installed(crate::install::move_in())));
            }
            Act::Claude(to) => {
                let done = if to == Claude::Code { crate::install::claude_setup() } else { crate::install::claude_undo() };
                match &done {
                    Ok(()) if to == Claude::Code => self.say("Claude Code", tr("Connected. The limits appear after its next answer.")),
                    Ok(()) => {}
                    Err(e) => self.say(tr("That did not work"), e),
                }
                if done.is_ok() || to == Claude::Off {
                    self.set(|c| c.ai.claude = to != Claude::Off);
                }
                self.after(Tick::Limits, 0);
                self.st.claude_ready = crate::install::claude_ready();
                self.dirty |= topic::VIEW | topic::LIMITS;
            }
            Act::LookForUpdate => self.look_for_update(),
            Act::Update => {
                if let (Some(r), false) = (self.st.update.newer().cloned(), self.st.update.busy()) {
                    self.st.update.stage = Stage::Fetching(0.0);
                    self.itself = None;
                    self.dirty |= topic::UPDATE;
                    crate::update::fetch(&self.link, r, self.run.trial);
                }
            }
            Act::ColorPicker => {
                self.close(false);
                crate::pick::colour(&self.link);
            }
            Act::Quit => self.quit(),
            Act::Effects(device, family) => {
                self.st.effects = Some((device, family));
                self.dirty |= topic::VIEW;
            }
            Act::FindLights => {
                if let Some(to) = &self.to.lights {
                    let _ = to.send(smooth_platform::lights::Cmd::Search);
                }
            }
            Act::RestartExplorer => util::thread("explorer", || {
                let mut pids: Vec<u32> = taskbar::explorer_bars().into_iter().map(wins::pid).collect();
                pids.dedup();
                for p in pids {
                    wins::end(p);
                }
                // Windows usually starts it again by itself.
                std::thread::sleep(Duration::from_secs(3));
                if taskbar::explorer_bars().is_empty() {
                    util::run("explorer.exe", "", false);
                }
            }),
        }
    }

    fn windows_of(&self, id: &str, monitor: isize) -> Vec<isize> {
        self.st.windows_on(id, monitor).iter().map(|w| w.hwnd).collect()
    }
    /// A click on an app: start it, bring it forward, put it away, or go to its next window.
    fn app(&mut self, id: &str, monitor: isize) {
        let w = self.windows_of(id, monitor);
        let front = w.iter().position(|h| *h == self.st.active);
        let away = front.is_some_and(|i| self.st.wins.iter().any(|x| x.hwnd == w[i] && x.minimized));
        let Some(first) = w.first().copied() else {
            return self.launch(id.to_string(), false);
        };
        match front.filter(|_| !away) {
            Some(i) if w.len() == 1 => {
                self.close(false);
                self.poke(id, Poke::Dip);
                wins::minimize(w[i]);
            }
            Some(_) => {
                self.close(false);
                self.poke(id, Poke::Hop(STEP));
                // The one at the very back comes next, so clicking again goes through all of them.
                wins::activate(*w.last().unwrap());
            }
            None => {
                self.close(false);
                self.poke(id, Poke::Hop(STEP));
                wins::activate(first);
            }
        }
    }
    /// A click on something an app said: bring it forward. Unlike a click on its icon, this never puts it away.
    fn show(&mut self, id: &str) {
        // On whatever screen it is.
        let all: Vec<isize> = self.st.wins.iter().filter(|w| self.st.owner.get(&w.hwnd).is_some_and(|o| o == id)).map(|w| w.hwnd).collect();
        let Some(w) = smooth_core::tasks::to_show(&all, self.st.active) else {
            return self.launch(id.to_string(), false);
        };
        self.close(false);
        self.poke(id, Poke::Hop(STEP));
        wins::activate(w);
    }
    fn launch(&mut self, id: String, admin: bool) {
        self.expect();
        self.close(false);
        self.starts(&id);
        util::thread("launch", move || {
            apps::launch(&id, admin);
        });
    }
    fn timer(&mut self, secs: i64, focus: bool) {
        self.st.timer = Some(Timer { total: secs, ends: Instant::now() + Duration::from_secs(secs.max(1) as u64), paused: None, focus });
        self.cancel(Tick::Second);
        self.dirty |= topic::TIMER;
        if self.panel() == Some(&What::Start) {
            self.close(true);
        }
    }
    fn dismiss(&mut self, id: u32) {
        if id != 0 {
            self.to.notes(notify::Cmd::Remove(id));
            self.st.notes.retain(|n| n.id != id);
        }
        if self.st.toast.as_ref().is_some_and(|t| t.note.id == id) {
            self.st.toast = None;
        }
        self.dirty |= topic::NOTES;
    }
    fn tray_icon(&mut self, i: usize, at: At, c: tray::Click) {
        // Keyboard users can have their pointer on an entirely different monitor.
        if let (Some(t), Some(screen)) = (self.st.tray.get(i).cloned(), self.screen(at.monitor)) {
            let point = |x: f32, y: f32| (screen.m.x + (x * screen.scale).round() as i32, screen.m.y + (y * screen.scale).round() as i32);
            let (x, y) = point(at.x, at.y);
            let ((left, top), (right, bottom)) = (point(at.from.x, at.from.y), point(at.from.right(), at.from.bottom()));
            // Some programs open their menu with the left button too.
            if c == tray::Click::Right || self.shown.panel.is_none() {
                self.begin_tray_menu(screen.input, t.hwnd, tray::owner_pid(&t));
            }
            tray::click(&t, c, x, y, RECT { left, top, right, bottom });
        }
    }
    pub fn copy(&self, t: &str) -> bool {
        // Automatic checks leave the user's clipboard alone.
        if self.run.hands_off {
            return true;
        }
        clipboard::write(self.link_host(), &clipboard::Clip::Text(t.into()))
    }
    fn todos_changed(&mut self) {
        self.unsaved.todos = true;
        self.after(Tick::Save, 500);
        self.dirty |= topic::LISTS;
    }
    fn jots_changed(&mut self) {
        self.unsaved.jots = true;
        self.after(Tick::Save, 500);
        self.dirty |= topic::LISTS | topic::VIEW;
    }
    fn events_changed(&mut self) {
        self.unsaved.own = true;
        self.after(Tick::Save, 500);
        self.dirty |= topic::AGENDA;
    }

    /// Enter in a field, or the button next to it.
    pub fn submit(&mut self, f: Field) {
        let text = self.st.draft(f).trim().to_string();
        let clear = |a: &mut App| {
            a.st.drafts.insert(f, TextBox::default());
            a.dirty |= topic::EDIT;
        };
        match f {
            Field::Search | Field::Filter | Field::Clips => {}
            Field::Rename => self.rename(&text),
            Field::Space => {
                if !text.is_empty() {
                    clear(self);
                    self.set_field(None);
                    self.save_space(&text);
                }
            }
            Field::SpaceLink => {
                if self.space_link(&text) {
                    clear(self);
                } else if !text.is_empty() {
                    self.say(tr("Write it like this"), "Work = https://example.com");
                }
            }
            Field::Zone => {
                if smooth_core::spaces::zone(&text).is_some() {
                    clear(self);
                    self.set(move |c| c.spaces.zones.push(text.clone()));
                } else if !text.is_empty() {
                    self.say(tr("Write it like this"), "Notes = 0 0 30 100");
                }
            }
            Field::Auto => {
                if smooth_core::auto::rule(&text).is_some() {
                    clear(self);
                    self.set(move |c| c.auto.rules.push(text.clone()));
                } else if !text.is_empty() {
                    self.say(tr("Write it like this"), smooth_core::auto::READY[0]);
                }
            }
            Field::Todo | Field::Agenda => {
                let today = self.st.today();
                // On another day's page a day has to be named only to mean a different one.
                let page = if f == Field::Agenda { self.st.day } else { today };
                let Some(e) = quickadd::parse(&text, today, page) else { return };
                let day = e.day;
                match (f, e.minutes) {
                    (Field::Todo, None) => {
                        self.st.todos.push(Todo { text: e.title, done: false, day });
                        self.todos_changed();
                    }
                    (_, m) => {
                        self.st.own.push(OwnEvent { title: e.title, start: day.at(m.unwrap_or(0)) });
                        self.events_changed();
                        if f == Field::Todo {
                            self.st.day = day;
                        }
                    }
                }
                clear(self);
            }
            Field::Timer => {
                if let Some(s) = quickadd::duration(&text) {
                    clear(self);
                    self.set_field(None);
                    self.timer(s, false);
                }
            }
            Field::WifiPassword => {
                if let Some(ssid) = self.st.wifi_ask.take() {
                    let _ = self.to.net.send(net::Cmd::Connect(ssid, Some(self.st.draft(f).to_string())));
                }
                clear(self);
                self.set_field(None);
                self.dirty |= topic::VIEW;
            }
            Field::Town => {
                if let Some(t) = self.st.towns.first().cloned() {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| c.weather.town = Some(t));
                }
            }
            Field::Shortcut => match smooth_core::binds::parse(&text) {
                Some(b) if self.st.cfg.general.shortcuts.iter().filter_map(|l| smooth_core::binds::parse(l)).any(|x| (x.mods, x.vk) == (b.mods, b.vk)) => {
                    self.say(tr("These keys are taken already"), &b.keys);
                }
                Some(b) => {
                    clear(self);
                    let line = smooth_core::binds::line(&b);
                    self.set(move |c| c.general.shortcuts.push(line.clone()));
                }
                None if text.is_empty() => {}
                None => self.say(tr("Write it like this"), "Win+Alt+T = wt.exe"),
            },
            Field::Jot => {
                if !text.is_empty() {
                    clear(self);
                    self.st.jots.insert(0, text);
                    self.jots_changed();
                }
            }
            Field::Profile => {
                if !text.is_empty() {
                    clear(self);
                    self.set_field(None);
                    self.set(move |c| {
                        let when = c.bar.profiles.iter().find(|p| p.name == text).map_or_else(Default::default, |p| p.when);
                        let now = smooth_core::config::Profile { name: text.clone(), order: c.bar.order.clone(), when };
                        match c.bar.profiles.iter_mut().find(|p| p.name == text) {
                            Some(p) => *p = now,
                            None => c.bar.profiles.push(now),
                        }
                    });
                }
            }
            Field::Calendar => {
                let url = text.replacen("webcal://", "https://", 1);
                if url.starts_with("http://") {
                    self.say(tr("Only addresses that start with https:// work"), "");
                } else if url.starts_with("https://") {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| {
                        if !c.feeds.calendars.contains(&url) {
                            c.feeds.calendars.push(url)
                        }
                    });
                }
            }
            Field::Limits => {
                // Explorer copies paths in quotes.
                let from = text.trim().trim_matches('"').to_string();
                if from.starts_with("http://") {
                    self.say(tr("Only addresses that start with https:// work"), "");
                } else if from.starts_with("https://") || std::path::Path::new(&from).is_file() {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| {
                        if !c.ai.sources.contains(&from) {
                            c.ai.sources.push(from)
                        }
                    });
                } else if !from.is_empty() {
                    self.say(tr("There is no such file"), &from);
                }
            }
            Field::Snippet => {
                if smooth_core::config::snippet(&text).is_some() {
                    clear(self);
                    self.set(move |c| c.search.snippets.push(text.clone()));
                } else if !text.is_empty() {
                    self.say(tr("A name of one word, an equals sign, and the text"), &text);
                }
            }
            Field::Name | Field::Font | Field::Github | Field::Accent | Field::Lamp | Field::Lamp2 | Field::Script | Field::CaptureFolder | Field::Into | Field::Key => self.set_field(None),
        }
    }
    /// Fields that hold a setting take effect when they are left.
    pub fn commit_field(&mut self) {
        let Some(f) = self.st.field else { return };
        let t = self.st.draft(f).trim().to_string();
        match f {
            Field::Name => self.set(|c| c.general.name = t),
            Field::Font => self.set(|c| c.look.font = t),
            Field::Script => self.set(|c| c.bar.script = t),
            Field::Into => self.set(|c| c.words.into = t),
            Field::Key => {
                self.st.drafts.remove(&f);
                if !t.is_empty() {
                    self.keep_key(&t);
                }
            }
            Field::CaptureFolder => {
                if t.is_empty() || std::path::Path::new(&t).is_absolute() {
                    self.set(|c| c.capture.folder = t);
                } else {
                    self.say(tr("This is not a folder"), &t);
                }
            }
            Field::Accent => {
                let was_own = smooth_core::color::Color::parse(&self.st.cfg.look.accent).is_some();
                let digits = t.trim_start_matches('#');
                if digits.len() == 6 && digits.chars().all(|c| c.is_ascii_hexdigit()) {
                    let hex = format!("#{}", digits.to_ascii_lowercase());
                    if hex != self.st.cfg.look.accent {
                        self.set(move |c| c.look.accent = hex.clone());
                    }
                } else if t.is_empty() {
                    // Emptied: back to the wallpaper, unless one of the ready colours was chosen meanwhile.
                    if was_own {
                        self.set(|c| c.look.accent.clear());
                    }
                } else {
                    self.say(tr("A colour is written like #7aa2f7"), &t);
                }
            }
            Field::Lamp | Field::Lamp2 => {
                let digits = t.trim_start_matches('#');
                let hex = if digits.len() == 6 && digits.chars().all(|c| c.is_ascii_hexdigit()) { format!("#{}", digits.to_ascii_lowercase()) } else { String::new() };
                if hex.is_empty() && !t.is_empty() {
                    self.say(tr("A colour is written like #7aa2f7"), &t);
                } else {
                    self.set(move |c| *(if f == Field::Lamp { &mut c.lights.all.first } else { &mut c.lights.all.second }) = hex);
                }
            }
            Field::Github => {
                // A pasted address of the profile is fine too.
                let name = t.trim_end_matches('/').rsplit(['/', '@']).next().unwrap_or("").to_string();
                self.set(|c| c.feeds.github = name)
            }
            _ => {}
        }
    }

    /// The colour under the pointer, and the click that takes it.
    pub fn picked(&mut self, p: Option<(smooth_core::color::Color, i32, i32, bool)>) {
        self.shown.picker = None;
        self.dirty |= topic::VIEW;
        let Some((c, x, y, taken)) = p else { return };
        let hex = c.hex();
        if taken {
            self.copy(&hex);
            self.keep(StashKind::Text(hex.clone()));
            self.say(tr("Copied"), &hex);
        } else {
            self.cursor_tip(hex, x, y);
        }
    }

    /// To-dos ticked off before today have done their duty.
    pub fn tidy(&mut self) {
        let today = self.st.today();
        self.st.todos.retain(|t| !(t.done && t.day < today));
        let old = self.st.now - 90 * 86400;
        self.st.own.retain(|e| e.start > old);
    }
}

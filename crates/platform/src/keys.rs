//! The keys the shell answers instead of Windows. The hook has a thread to itself: whatever the
//! rest of the program does, typing stays immediate.
use crate::Post;
use smooth_core::typed::{Stroke, Typed};
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::RwLock;
use windows::Win32::Foundation::*;
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    /// The Windows key on its own.
    Win,
    /// Win+1…9, counted from 0; with Shift: a new window.
    App(usize, bool),
    Quick,
    /// Win+N: the notifications in the home panel.
    Notifications,
    Tray,
    Search,
    /// Win+V: what was copied.
    Clips,
    /// Ctrl+Win+V: the volume of each app, and where the sound goes.
    Sound,
    /// Alt+Tab pressed; true goes backwards.
    Switch(bool),
    /// The same with the key above Tab, among the windows of one app.
    SwitchApp(bool),
    /// Alt released: go to the chosen window.
    SwitchDone,
    /// A key pressed while the switcher is open.
    SwitchKey(u16),
    VolumeUp,
    VolumeDown,
    Mute,
    /// Win+C: the home panel.
    Home,
    /// Win+W: the weather.
    Weather,
    /// Win+J: the to-do list in the home panel.
    Todo,
    /// Win+Y: screen time.
    ScreenTime,
    /// Win+Shift+C: the colour picker.
    Picker,
    /// Win+Shift+T: keep the window in front above the others, or let it go.
    OnTop,
    /// Win+Shift+F: the focus timer.
    FocusTimer,
    /// Win+Shift+A: the microphone off for every program, or on again.
    MicOff,
    /// Win+Alt+1…9 and 0: a place on the screen for the window in front, counted from 0.
    Snap(u8),
    /// Win+Alt and a letter: films and pictures of the screen, also in games.
    Capture(Take),
    /// A window was taken with Win and the mouse: bring it to the front.
    Raise(isize),
    /// It is over that point with Shift held, or Shift was let go of.
    Zones(Option<(i32, i32)>),
    /// And let go of at that point of the desktop.
    Dropped(isize, i32, i32),
    /// A shortcut of the user's own, by its place in the list.
    Custom(usize),
    /// The name of a text at hand was typed somewhere: its place in the list, and how many characters it replaces.
    Expand(usize, usize),
    /// A shortcut that belongs to Windows, but Windows did not get to see it. With Shift?
    Native(u16, bool),
}

/// The same keys as in the Game Bar of Windows, and one for the panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Take {
    Panel,
    Record,
    /// Keep the last seconds.
    Replay,
    Picture,
    Mic,
}
impl Take {
    fn of(vk: u16) -> Option<Take> {
        Some(match vk {
            0x43 => Take::Panel,
            0x52 => Take::Record,
            0x47 => Take::Replay,
            0x4D => Take::Mic,
            0x2C => Take::Picture,
            _ => return None,
        })
    }
}

/// Handle standalone Win while leaving Win combinations to Windows.
pub static WIN_ONLY: AtomicBool = AtomicBool::new(false);
pub static WIN: AtomicBool = AtomicBool::new(false);
pub static ALT_TAB: AtomicBool = AtomicBool::new(false);
pub static VOLUME: AtomicBool = AtomicBool::new(false);
pub static CLIPS: AtomicBool = AtomicBool::new(false);
pub static NOTES: AtomicBool = AtomicBool::new(false);
/// The shortcuts Windows uses for Copilot and its own widgets, and a few it does not use.
pub static MORE: AtomicBool = AtomicBool::new(false);
/// Win+Alt+R and its neighbours.
pub static CAPTURE: AtomicBool = AtomicBool::new(false);
/// Alt+Z for the panel.
pub static ALT_Z: AtomicBool = AtomicBool::new(false);
/// Shortcuts of the user's own: Ctrl 1, Alt 2 and Shift 4 added up, and the key. Win is always part of them.
static CUSTOM: RwLock<Vec<(u8, u16)>> = RwLock::new(Vec::new());
pub fn set_custom(list: Vec<(u8, u16)>) {
    if let Ok(mut c) = CUSTOM.write() {
        *c = list;
    }
}
fn custom(list: &[(u8, u16)], mods: u8, vk: u16) -> Option<usize> {
    list.iter().position(|c| *c == (mods, vk))
}
/// The names of the texts at hand, in small letters. Without any, nobody looks at what is typed.
static NAMES: RwLock<Vec<String>> = RwLock::new(Vec::new());
static EXPAND: AtomicBool = AtomicBool::new(false);
pub fn set_names(list: Vec<String>) {
    EXPAND.store(!list.is_empty(), Relaxed);
    if let Ok(mut n) = NAMES.write() {
        *n = list;
    }
}
/// The window the names are typed in.
static WRITING: AtomicIsize = AtomicIsize::new(0);
/// What this key writes in the window in front, whose keyboard may be another one than ours.
fn stroke(vk: u16, scan: u32) -> Stroke {
    unsafe {
        let v = VIRTUAL_KEY(vk);
        let held = |v: VIRTUAL_KEY| GetAsyncKeyState(v.0 as i32) < 0;
        let (ctrl, alt) = (held(VK_CONTROL), held(VK_MENU));
        if v == VK_BACK {
            return if ctrl || alt { Stroke::Else } else { Stroke::Back };
        }
        // Both together are AltGr, which makes letters.
        if ctrl != alt || held(VK_LWIN) || held(VK_RWIN) {
            return Stroke::Else;
        }
        let front = GetForegroundWindow();
        if WRITING.swap(front.0 as isize, Relaxed) != front.0 as isize {
            return Stroke::Else;
        }
        let mut state = [0u8; 256];
        for (k, on) in [(VK_SHIFT, held(VK_SHIFT)), (VK_CONTROL, ctrl), (VK_MENU, alt)] {
            state[k.0 as usize] = if on { 0x80 } else { 0 };
        }
        state[VK_CAPITAL.0 as usize] = (GetKeyState(VK_CAPITAL.0 as i32) & 1) as u8;
        let mut out = [0u16; 4];
        // 4: leave alone what a dead key has begun.
        let n = ToUnicodeEx(vk as u32, scan, &state, &mut out, 4, Some(GetKeyboardLayout(GetWindowThreadProcessId(front, None))));
        match char::decode_utf16(out[..n.max(0) as usize].iter().copied()).next() {
            Some(Ok(c)) if n == 1 && !c.is_control() => Stroke::Char(c),
            _ => Stroke::Else,
        }
    }
}
/// Take back that many characters and write a text instead. For a text of one line.
pub fn write_over(erase: usize, text: &str) -> bool {
    let mut all = vec![];
    for _ in 0..erase {
        all.extend([press(VK_BACK, false), press(VK_BACK, true)]);
    }
    for unit in text.encode_utf16() {
        for up in [false, true] {
            let mut i = press(VIRTUAL_KEY(0), up);
            unsafe {
                i.Anonymous.ki.wScan = unit;
                i.Anonymous.ki.dwFlags |= KEYEVENTF_UNICODE;
            }
            all.push(i);
        }
    }
    unsafe { SendInput(&all, size_of::<INPUT>() as i32) as usize == all.len() }
}
/// Set by the shell while the window switcher is open.
pub static SWITCHING: AtomicBool = AtomicBool::new(false);
static THREAD: AtomicU32 = AtomicU32::new(0);
/// When keys for a screenshot were pressed last, in milliseconds since the start of Windows; 0 for never.
static SNIP: AtomicU64 = AtomicU64::new(0);

/// Seconds since keys for a screenshot were pressed: Print Screen or Win+Shift+S.
pub fn since_snip() -> Option<u64> {
    let t = SNIP.load(Relaxed);
    (t != 0).then(|| unsafe { GetTickCount64() }.saturating_sub(t) / 1000)
}

/// What to do with one key event. No system calls, so it can be tested.
#[derive(Debug)]
struct Machine {
    win: bool,
    /// By a finger, not by a program.
    by_hand: bool,
    /// Windows itself has seen a Win key held during this press.
    win_async: bool,
    /// Hardware timestamp when `win` became true.
    win_at: u32,
    /// Something else was pressed while Win was down, and Windows saw it.
    used: bool,
    /// Something was pressed and we kept it, so Windows thinks Win was pressed alone.
    kept: bool,
    /// Ctrl, Alt or Shift was held too, as at the beginning of a shortcut. Then letting go of Win does not mean Start.
    with: bool,
    alt: bool,
    shift: bool,
    alt_kept: bool,
    /// Windows does not know that Win is down, see `On::deaf`.
    hidden: bool,
    down: [bool; 256],
    /// Keys whose press never got to Windows.
    eaten: [bool; 256],
}
impl Default for Machine {
    fn default() -> Self {
        Self {
            win: false,
            by_hand: false,
            win_async: false,
            win_at: 0,
            used: false,
            kept: false,
            with: false,
            alt: false,
            shift: false,
            alt_kept: false,
            hidden: false,
            down: [false; 256],
            eaten: [false; 256],
        }
    }
}
#[derive(Debug, PartialEq, Default)]
struct Verdict {
    swallow: bool,
    /// Slip a meaningless key in, so that releasing Win or Alt does not count as pressing it alone.
    mask: bool,
    key: Option<Key>,
}
struct On {
    win_only: bool,
    win: bool,
    alt_tab: bool,
    volume: bool,
    clips: bool,
    notes: bool,
    more: bool,
    capture: bool,
    alt_z: bool,
    switching: bool,
    /// Windows refuses the keys we would slip in. Some games see to that, even while they are minimised. Then the only
    /// way to keep its Start menu closed is not to tell it about Win at all.
    deaf: bool,
}

/// The modifiers as Windows sees them.
#[derive(Clone, Copy)]
struct Held {
    win: bool,
    alt: bool,
    shift: bool,
    ctrl: bool,
}

impl Machine {
    /// Some releases never arrive: after Win+L they go to the lock screen, and a program
    /// running as administrator keeps its keys to itself. Without this the letters typed next
    /// would be taken for shortcuts.
    fn agree(&mut self, vk: u16, h: Held, now: u32) {
        let win = matches!(VIRTUAL_KEY(vk), VK_LWIN | VK_RWIN);
        if matches!(VIRTUAL_KEY(vk), VK_LMENU | VK_RMENU | VK_MENU | VK_LSHIFT | VK_RSHIFT | VK_SHIFT | VK_LCONTROL | VK_RCONTROL) {
            // These change with this very event.
            return;
        }
        if self.win && !win && self.hidden {
            // Windows is no help here. Long after the last key it was let go of where we could not see it.
            if now.wrapping_sub(self.win_at) >= 5000 {
                (self.win, self.used, self.hidden) = (false, true, false);
                self.down[VK_LWIN.0 as usize] = false;
                self.down[VK_RWIN.0 as usize] = false;
            }
        } else if self.win && !win {
            if h.win {
                self.win_async = true;
            } else if self.win_async || self.used || now.wrapping_sub(self.win_at) >= 2000 {
                self.used = true;
                self.win = false;
                self.win_async = false;
                self.down[VK_LWIN.0 as usize] = false;
                self.down[VK_RWIN.0 as usize] = false;
            }
        }
        self.alt &= h.alt;
        self.shift &= h.shift;
        if !h.ctrl {
            self.down[VK_LCONTROL.0 as usize] = false;
            self.down[VK_RCONTROL.0 as usize] = false;
        }
    }
    /// A release has to go where the press went. If Windows saw one and not the other, the key
    /// would stay down for every program.
    fn step(&mut self, vk: u16, down: bool, on: &On, now: u32, injected: bool) -> Verdict {
        let i = vk as usize & 255;
        if matches!(VIRTUAL_KEY(vk), VK_LWIN | VK_RWIN) {
            // Whoever keeps Win back for a moment sends it again while the finger is still on it. Without a finger on it,
            // it is a press like any other: from a remote desktop, or the button of a mouse.
            if injected && (self.win && self.by_hand || !down && !self.down[i]) {
                return Verdict::default();
            }
            if down && !self.win {
                self.by_hand = !injected;
            }
        }
        let was = std::mem::replace(&mut self.down[i], down);
        let mut out = self.decide(vk, down, was, on, now);
        if !down {
            out.swallow = std::mem::take(&mut self.eaten[i]);
        } else if !out.swallow {
            self.eaten[i] = false;
        } else if !was {
            self.eaten[i] = true;
        }
        out
    }
    fn decide(&mut self, vk: u16, down: bool, was: bool, on: &On, now: u32) -> Verdict {
        let v = VIRTUAL_KEY(vk);
        let mut out = Verdict::default();
        match v {
            VK_LWIN | VK_RWIN => {
                if down {
                    if !was && !self.win {
                        let with = self.alt || self.shift || self.down[VK_LCONTROL.0 as usize] || self.down[VK_RCONTROL.0 as usize];
                        (self.win, self.win_async, self.used, self.with, self.kept, self.win_at) = (true, false, false, with, false, now);
                        self.hidden = on.deaf && (on.win || on.win_only);
                    }
                    if self.hidden {
                        self.win_at = now;
                        out.swallow = true;
                    }
                } else if !self.down[VK_LWIN.0 as usize] && !self.down[VK_RWIN.0 as usize] {
                    self.win_async = false;
                    let active = std::mem::replace(&mut self.win, false);
                    if active && !self.used && (on.win || on.win_only || self.kept) {
                        // Again, for those who hold Win back and give it to Windows only after the other key.
                        out.mask = true;
                        if !self.kept && !self.with {
                            out.key = Some(Key::Win);
                        }
                    }
                }
                return out;
            }
            VK_LMENU | VK_RMENU | VK_MENU => {
                if !down {
                    if on.switching {
                        out.key = Some(Key::SwitchDone);
                    }
                    out.mask = std::mem::take(&mut self.alt_kept);
                }
                self.alt = down;
                if self.win {
                    self.used = true;
                }
                return out;
            }
            VK_LSHIFT | VK_RSHIFT | VK_SHIFT => {
                self.shift = down;
                self.with |= self.win && down;
                return out;
            }
            VK_LCONTROL | VK_RCONTROL | VK_CONTROL => {
                self.used |= self.win && down;
                return out;
            }
            _ => {}
        }
        if on.volume && !self.win {
            let k = match v {
                VK_VOLUME_UP => Some(Key::VolumeUp),
                VK_VOLUME_DOWN => Some(Key::VolumeDown),
                VK_VOLUME_MUTE => Some(Key::Mute),
                _ => None,
            };
            if let Some(k) = k {
                return Verdict { swallow: true, mask: false, key: (down && !(was && k == Key::Mute)).then_some(k) };
            }
        }
        if v == VK_TAB && self.alt && !self.win && on.alt_tab {
            self.alt_kept = true;
            return Verdict { swallow: true, mask: false, key: down.then_some(Key::Switch(self.shift)) };
        }
        let ctrl = self.down[VK_LCONTROL.0 as usize] || self.down[VK_RCONTROL.0 as usize];
        if vk == ABOVE_TAB && self.alt && self.down[VK_LMENU.0 as usize] && !ctrl && !self.win && on.alt_tab {
            self.alt_kept = true;
            return Verdict { swallow: true, mask: false, key: down.then_some(Key::SwitchApp(self.shift)) };
        }
        // Ctrl+Esc is the standard Windows fallback for Start; Ctrl+Shift+Esc stays Task Manager.
        if on.win && v == VK_ESCAPE && !self.win && !self.alt && !self.shift && (self.down[VK_LCONTROL.0 as usize] || self.down[VK_RCONTROL.0 as usize]) {
            return Verdict { swallow: true, mask: false, key: (down && !was).then_some(Key::Win) };
        }
        if on.switching && self.alt {
            self.alt_kept = true;
            return Verdict { swallow: true, mask: false, key: down.then_some(Key::SwitchKey(vk)) };
        }
        // Only the left Alt: the right one makes letters on many keyboards, and Windows says Ctrl with it.
        let ctrl = self.down[VK_LCONTROL.0 as usize] || self.down[VK_RCONTROL.0 as usize];
        if on.alt_z && v == VK_Z && self.alt && self.down[VK_LMENU.0 as usize] && !self.win && !ctrl && !self.shift {
            self.alt_kept = true;
            return Verdict { swallow: true, mask: false, key: (down && !was).then_some(Key::Capture(Take::Panel)) };
        }
        if self.win {
            let ctrl = self.down[VK_LCONTROL.0 as usize] || self.down[VK_RCONTROL.0 as usize];
            // The user's own come first, so that one of ours can be given another meaning.
            let mods = ctrl as u8 | (self.alt as u8) << 1 | (self.shift as u8) << 2;
            let own = if on.win { CUSTOM.read().ok().and_then(|c| custom(&c, mods, vk)).map(Key::Custom) } else { None };
            let place = (on.win && on.more && self.alt && !ctrl && !self.shift && (0x30..=0x39).contains(&vk)).then(|| Key::Snap(if vk == 0x30 { 9 } else { (vk - 0x31) as u8 }));
            let take = (on.capture && self.alt && !ctrl && !self.shift).then(|| Take::of(vk)).flatten().map(Key::Capture);
            if let Some(k) = own.or(place).or(take) {
                self.kept = true;
                // Alt let go of on its own would open the menu of the window in front.
                self.alt_kept |= self.alt;
                return Verdict { swallow: true, mask: down && !was, key: (down && !was).then_some(k) };
            }
            if !self.alt && ctrl && !self.shift && vk == 0x56 && on.win {
                self.kept = true;
                return Verdict { swallow: true, mask: down && !was, key: (down && !was).then_some(Key::Sound) };
            }
            if !self.alt && !ctrl {
                let k = match vk {
                    0x56 if on.clips && !self.shift => Some(Key::Clips),
                    _ if !on.win => None,
                    0x31..=0x39 => Some(Key::App(vk as usize - 0x31, self.shift)),
                    0x41 if !self.shift => Some(Key::Quick),
                    0x42 if !self.shift => Some(Key::Tray),
                    0x4E if on.notes && !self.shift => Some(Key::Notifications),
                    // Win+Shift+S is a screenshot and stays with Windows.
                    0x53 | 0x51 if !self.shift => Some(Key::Search),
                    0x43 if on.more => Some(if self.shift { Key::Picker } else { Key::Home }),
                    0x57 if on.more && !self.shift => Some(Key::Weather),
                    0x4A if on.more && !self.shift => Some(Key::Todo),
                    0x59 if on.more && !self.shift => Some(Key::ScreenTime),
                    0x54 if on.more && self.shift => Some(Key::OnTop),
                    0x46 if on.more && self.shift => Some(Key::FocusTimer),
                    0x41 if on.more && self.shift => Some(Key::MicOff),
                    _ => None,
                };
                if let Some(k) = k {
                    self.kept = true;
                    // At once: under load the release of Win may get to Windows without us.
                    return Verdict { swallow: true, mask: down && !was, key: (down && !was).then_some(k) };
                }
            }
            if down {
                self.used = true;
            }
            if self.hidden {
                self.win_at = now;
                let alone = !self.alt && !self.down[VK_LCONTROL.0 as usize] && !self.down[VK_RCONTROL.0 as usize];
                if alone && native(v, self.shift) {
                    return Verdict { swallow: true, mask: false, key: (down && !was).then_some(Key::Native(vk, self.shift)) };
                }
            }
        }
        out
    }
}

/// The shortcuts of Windows that the shell can carry out by itself.
fn native(v: VIRTUAL_KEY, shift: bool) -> bool {
    if shift {
        v == VK_S
    } else {
        matches!(v, VK_D | VK_E | VK_G | VK_I | VK_L | VK_M | VK_P | VK_R | VK_UP | VK_DOWN)
    }
}

/// Press keys together as if on the keyboard, for what Windows only offers as a shortcut: all down, then all up.
pub fn chord(keys: &[VIRTUAL_KEY]) -> bool {
    // Marked as ours, so that our own hook lets them through to Windows.
    let all: Vec<INPUT> = keys.iter().map(|k| press(*k, false)).chain(keys.iter().rev().map(|k| press(*k, true))).collect();
    unsafe { SendInput(&all, size_of::<INPUT>() as i32) as usize == all.len() }
}
/// What Windows does with a shortcut of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Does {
    NextDesktop,
    PreviousDesktop,
    NewDesktop,
    TaskView,
    /// The Snipping Tool reads the text on the screen.
    ReadText,
}
pub fn windows_does(d: Does) -> bool {
    chord(match d {
        Does::NextDesktop => &[VK_LWIN, VK_CONTROL, VK_RIGHT],
        Does::PreviousDesktop => &[VK_LWIN, VK_CONTROL, VK_LEFT],
        Does::NewDesktop => &[VK_LWIN, VK_CONTROL, VK_D],
        Does::TaskView => &[VK_LWIN, VK_TAB],
        Does::ReadText => &[VK_LWIN, VK_SHIFT, VK_T],
    })
}

thread_local! {
    static TYPED: RefCell<Typed> = RefCell::default();
    static STATE: RefCell<(Machine, Option<Post<Key>>)> = RefCell::new((Machine::default(), None));
}

/// The key above Tab, whatever is written on it. The number belongs to no other key.
const ABOVE_TAB: u16 = 0x0E;

const OURS: usize = 0x534d_4f4f;

/// Whether Win is down, on the thread of the hook.
pub(crate) fn win_held() -> bool {
    unsafe { GetAsyncKeyState(VK_LWIN.0 as i32) < 0 || GetAsyncKeyState(VK_RWIN.0 as i32) < 0 || STATE.with_borrow(|s| s.0.win && s.0.hidden) }
}
/// The mouse has made use of Win, on the thread of the hook: letting go of it must not open Start. Pass a word on to the shell too.
pub(crate) fn claim(key: Option<Key>) {
    let first = STATE.with_borrow_mut(|(m, post)| {
        if let (Some(k), Some(p)) = (key, post.as_ref()) {
            p(k);
        }
        m.win && !std::mem::replace(&mut m.kept, true)
    });
    if first {
        mask_key();
    }
}

/// False if Windows did not take it.
fn mask_key() -> bool {
    const NOTHING: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);
    unsafe { SendInput(&[press(NOTHING, false), press(NOTHING, true)], size_of::<INPUT>() as i32) == 2 }
}

fn press(v: VIRTUAL_KEY, up: bool) -> INPUT {
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: v, dwFlags: if up { KEYEVENTF_KEYUP } else { Default::default() }, dwExtraInfo: OURS, ..Default::default() } } }
}
/// Press Ctrl+V for the user.
pub fn paste() {
    with_ctrl(VK_V);
}
/// Press Ctrl+C for the user.
pub fn copy() {
    with_ctrl(VK_C);
}
fn with_ctrl(k: VIRTUAL_KEY) {
    unsafe {
        SendInput(&[press(VK_CONTROL, false), press(k, false), press(k, true), press(VK_CONTROL, true)], size_of::<INPUT>() as i32);
    }
}
/// Is something held down that would turn Ctrl+V into something else, or Enter, which would repeat?
pub fn busy() -> bool {
    [VK_LWIN, VK_RWIN, VK_SHIFT, VK_CONTROL, VK_MENU, VK_RETURN, VK_V].iter().any(|k| unsafe { GetAsyncKeyState(k.0 as i32) } < 0)
}

unsafe extern "system" fn hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if code == HC_ACTION as i32 {
            let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
            if k.dwExtraInfo != OURS {
                let down = matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
                let injected = k.flags.contains(LLKHF_INJECTED);
                let on = On {
                    win_only: WIN_ONLY.load(Relaxed),
                    win: WIN.load(Relaxed),
                    alt_tab: ALT_TAB.load(Relaxed),
                    volume: VOLUME.load(Relaxed),
                    clips: CLIPS.load(Relaxed),
                    notes: NOTES.load(Relaxed),
                    more: MORE.load(Relaxed),
                    capture: CAPTURE.load(Relaxed),
                    alt_z: ALT_Z.load(Relaxed),
                    switching: SWITCHING.load(Relaxed),
                    // Tried out before it matters: once Windows has seen Win it is too late.
                    deaf: down && matches!(VIRTUAL_KEY(k.vkCode as u16), VK_LWIN | VK_RWIN) && !mask_key(),
                };
                let v = STATE.with_borrow_mut(|(m, post)| {
                    let held = |v: VIRTUAL_KEY| GetAsyncKeyState(v.0 as i32) < 0;
                    let v = VIRTUAL_KEY(k.vkCode as u16);
                    if v == VK_SNAPSHOT || down && v == VK_S && held(VK_SHIFT) && (held(VK_LWIN) || held(VK_RWIN)) {
                        SNIP.store(GetTickCount64(), Relaxed);
                    }
                    m.agree(k.vkCode as u16, Held { win: held(VK_LWIN) || held(VK_RWIN), alt: held(VK_MENU), shift: held(VK_SHIFT), ctrl: held(VK_CONTROL) }, k.time);
                    if on.switching && !m.alt && !held(VK_MENU) {
                        // Alt was released where we could not see it.
                        SWITCHING.store(false, Relaxed);
                        if let Some(p) = post.as_ref() {
                            p(Key::SwitchDone);
                        }
                    }
                    let was = m.win;
                    let vk = if k.scanCode == 0x29 && !k.flags.contains(LLKHF_EXTENDED) { ABOVE_TAB } else { k.vkCode as u16 };
                    if down && !m.down[vk as usize & 255] {
                        crate::lights::tap();
                    }
                    let v = m.step(vk, down, &on, k.time, injected);
                    if m.win != was && crate::haul::wanted() || was && !m.win {
                        let _ = PostThreadMessageW(GetCurrentThreadId(), crate::haul::WATCH, WPARAM(m.win as usize), LPARAM(0));
                    }
                    if v.key == Some(Key::Native(VK_S.0, true)) {
                        SNIP.store(GetTickCount64(), Relaxed);
                    }
                    if let (Some(key), Some(p)) = (v.key, post.as_ref()) {
                        // Before the shell gets to it, so the next key already goes to the switcher.
                        if matches!(key, Key::Switch(_) | Key::SwitchApp(_)) {
                            SWITCHING.store(true, Relaxed);
                        }
                        p(key);
                    }
                    v
                });
                if v.mask {
                    mask_key();
                }
                if v.swallow {
                    return LRESULT(1);
                }
                let modifier = matches!(k.vkCode, 0x10..=0x12 | 0x14 | 0xA0..=0xA5);
                if down && !injected && !modifier && EXPAND.load(Relaxed) {
                    let s = stroke(k.vkCode as u16, k.scanCode);
                    let found = NAMES.read().ok().and_then(|n| TYPED.with_borrow_mut(|t| t.step(s, k.time, &n)));
                    if let Some((n, erase)) = found {
                        STATE.with_borrow_mut(|(m, post)| {
                            m.eaten[k.vkCode as usize & 255] = true;
                            if let Some(p) = post.as_ref() {
                                p(Key::Expand(n, erase));
                            }
                        });
                        return LRESULT(1);
                    }
                }
            }
        }
        CallNextHookEx(None, code, w, l)
    }
}

/// Install the hook. Does nothing if it is already there.
pub fn start(post: Post<Key>) {
    if THREAD.load(Relaxed) != 0 {
        return;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    crate::util::thread("keys", move || unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        STATE.set((Machine::default(), Some(post)));
        let h = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), None, 0);
        THREAD.store(GetCurrentThreadId(), Relaxed);
        let _ = tx.send(());
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            crate::haul::message(&m);
        }
        crate::haul::watch(false);
        if let Ok(h) = h {
            let _ = UnhookWindowsHookEx(h);
        }
        THREAD.store(0, Relaxed);
    });
    let _ = rx.recv_timeout(std::time::Duration::from_secs(2));
}
/// Remove the hook entirely.
pub fn stop() {
    let t = THREAD.load(Relaxed);
    if t != 0 {
        unsafe {
            let _ = PostThreadMessageW(t, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        for _ in 0..50 {
            if THREAD.load(Relaxed) == 0 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        SWITCHING.store(false, Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const ALL: On = On { win_only: false, win: true, alt_tab: true, volume: true, clips: true, notes: true, more: true, capture: true, alt_z: true, switching: false, deaf: false };
    fn run(m: &mut Machine, on: &On, keys: &[(u16, bool)]) -> Vec<Verdict> {
        keys.iter().map(|k| m.step(k.0, k.1, on, 0, false)).collect()
    }
    const LWIN: u16 = VK_LWIN.0;
    #[test]
    fn win_that_moved_a_window_does_not_open_start() {
        let mut m = Machine::default();
        run(&mut m, &ALL, &[(LWIN, true)]);
        // What `claim` does.
        m.kept = true;
        let v = run(&mut m, &ALL, &[(LWIN, false)]);
        assert!(v[0].mask && v[0].key.is_none());
        // And the next time it does.
        assert_eq!(run(&mut m, &ALL, &[(LWIN, true), (LWIN, false)])[1].key, Some(Key::Win));
    }
    #[test]
    fn alt_z_opens_the_panel() {
        let (alt, z) = (VK_LMENU.0, 0x5A);
        // In a game too, where nothing else is ours.
        let on = On { win_only: false, win: false, alt_tab: false, volume: false, clips: false, notes: false, more: false, capture: false, ..ALL };
        let v = run(&mut Machine::default(), &on, &[(alt, true), (z, true), (z, true), (z, false), (alt, false)]);
        assert_eq!(v.iter().filter_map(|v| v.key).collect::<Vec<_>>(), [Key::Capture(Take::Panel)]);
        assert!(v[1].swallow && v[2].swallow && v[3].swallow && !v[0].swallow && !v[4].swallow);
        // Or the menu of the window in front would open.
        assert!(v[4].mask);
        // Typing, undoing, the letter on the right Alt, and more keys than that.
        for keys in [
            vec![(z, true)],
            vec![(VK_LCONTROL.0, true), (z, true)],
            vec![(VK_LCONTROL.0, true), (VK_RMENU.0, true), (z, true)],
            vec![(VK_RMENU.0, true), (z, true)],
            vec![(alt, true), (VK_LSHIFT.0, true), (z, true)],
        ] {
            assert!(run(&mut Machine::default(), &on, &keys).iter().all(|v| v.key.is_none() && !v.swallow));
        }
        assert!(run(&mut Machine::default(), &On { alt_z: false, ..on }, &[(alt, true), (z, true)]).iter().all(|v| !v.swallow));
    }
    #[test]
    fn win_shift_a_switches_the_microphone_off() {
        let keys = [(LWIN, true), (VK_LSHIFT.0, true), (0x41, true)];
        let key = |on: &On| run(&mut Machine::default(), on, &keys).last().unwrap().key;
        assert_eq!(key(&ALL), Some(Key::MicOff));
        assert_eq!(key(&On { more: false, ..ALL }), None, "handed back to Windows");
    }
    #[test]
    fn the_key_above_tab_stays_with_the_app() {
        let (alt, shift) = (VK_LMENU.0, VK_LSHIFT.0);
        let v = run(&mut Machine::default(), &ALL, &[(alt, true), (ABOVE_TAB, true), (ABOVE_TAB, false), (alt, false)]);
        assert_eq!(v[1].key, Some(Key::SwitchApp(false)));
        // Or the menu of the window in front would open.
        assert!(v[1].swallow && v[2].swallow && v[3].mask);
        assert_eq!(run(&mut Machine::default(), &ALL, &[(alt, true), (shift, true), (ABOVE_TAB, true)])[2].key, Some(Key::SwitchApp(true)));
        for keys in [vec![(ABOVE_TAB, true)], vec![(VK_RMENU.0, true), (ABOVE_TAB, true)], vec![(VK_LCONTROL.0, true), (alt, true), (ABOVE_TAB, true)]] {
            assert!(run(&mut Machine::default(), &ALL, &keys).iter().all(|v| v.key.is_none() && !v.swallow));
        }
        assert!(!run(&mut Machine::default(), &On { alt_tab: false, ..ALL }, &[(alt, true), (ABOVE_TAB, true)])[1].swallow);
    }
    #[test]
    fn films_can_be_made_in_games() {
        // Stepped aside for a game, nothing but these is ours.
        let on = On { win_only: false, win: false, alt_tab: false, volume: false, clips: false, notes: false, more: false, ..ALL };
        let alt = VK_LMENU.0;
        for (vk, take) in [(0x52, Take::Record), (0x47, Take::Replay), (0x4D, Take::Mic), (0x2C, Take::Picture), (0x43, Take::Panel)] {
            let mut m = Machine::default();
            let v = run(&mut m, &on, &[(LWIN, true), (alt, true), (vk, true), (vk, true), (vk, false), (alt, false), (LWIN, false)]);
            assert_eq!(v.iter().filter_map(|v| v.key).collect::<Vec<_>>(), [Key::Capture(take)]);
            assert!(v[2].swallow && v[4].swallow && !v[0].swallow);
        }
        // Without Alt, or with more than that, it is not for us.
        for keys in [vec![(LWIN, true), (0x52, true)], vec![(alt, true), (0x52, true)], vec![(LWIN, true), (alt, true), (VK_LSHIFT.0, true), (0x52, true)]] {
            assert!(run(&mut Machine::default(), &on, &keys).iter().all(|v| v.key.is_none() && !v.swallow));
        }
        let off = On { capture: false, ..on };
        assert!(run(&mut Machine::default(), &off, &[(LWIN, true), (alt, true), (0x52, true)]).iter().all(|v| !v.swallow));
    }
    #[test]
    fn places_on_the_screen_and_shortcuts_of_ones_own() {
        // Win+Alt+3 and Win+Alt+0, with either of the two pressed first.
        for first in [[LWIN, ALT], [ALT, LWIN]] {
            for (digit, place) in [(0x33, 2), (0x30, 9)] {
                let v = run(&mut Machine::default(), &ALL, &[(first[0], true), (first[1], true), (digit, true), (digit, false), (ALT, false), (LWIN, false)]);
                assert_eq!((v[2].key, v[2].swallow, v[2].mask, v[3].swallow), (Some(Key::Snap(place)), true, true, true));
                assert!(v[4].mask, "Alt must not open a menu");
                assert_eq!(v[5].key, None, "Start must not open");
            }
        }
        let v = run(&mut Machine::default(), &On { more: false, ..ALL }, &[(LWIN, true), (ALT, true), (0x33, true)]);
        assert_eq!((v[2].key, v[2].swallow), (None, false));
        // Only the exact keys: Win+Alt+T is not Win+T, nor Win+Ctrl+Alt+T.
        let list = [(2, 0x54), (0, 0x4B)];
        assert_eq!([custom(&list, 2, 0x54), custom(&list, 0, 0x54), custom(&list, 3, 0x54), custom(&list, 0, 0x4B), custom(&[], 0, 0x4B)], [Some(0), None, None, Some(1), None]);
    }
    #[test]
    fn more_shortcuts_can_be_handed_back() {
        let shift = VK_LSHIFT.0;
        for (keys, key) in [
            (vec![0x43], Key::Home),
            (vec![0x57], Key::Weather),
            (vec![0x4A], Key::Todo),
            (vec![0x59], Key::ScreenTime),
            (vec![shift, 0x43], Key::Picker),
            (vec![shift, 0x54], Key::OnTop),
            (vec![shift, 0x46], Key::FocusTimer),
        ] {
            let presses: Vec<(u16, bool)> = [LWIN].iter().chain(&keys).map(|k| (*k, true)).collect();
            let v = run(&mut Machine::default(), &ALL, &presses);
            assert_eq!((v.last().unwrap().key, v.last().unwrap().swallow), (Some(key), true), "{keys:?}");
            // Without the switch Windows gets them, as it does Win+T and Win+F without Shift.
            let v = run(&mut Machine::default(), &On { more: false, ..ALL }, &presses);
            assert_eq!((v.last().unwrap().key, v.last().unwrap().swallow), (None, false), "{keys:?}");
        }
        for plain in [0x54, 0x46] {
            let v = run(&mut Machine::default(), &ALL, &[(LWIN, true), (plain, true)]);
            assert_eq!((v[1].key, v[1].swallow), (None, false));
        }
    }
    const ALT: u16 = VK_LMENU.0;
    const TAB: u16 = VK_TAB.0;

    #[test]
    fn win_alone_opens_start_and_hides_it_from_windows() {
        let v = run(&mut Machine::default(), &ALL, &[(LWIN, true), (LWIN, true), (LWIN, false)]);
        assert_eq!(v[2], Verdict { swallow: false, mask: true, key: Some(Key::Win) });
        assert!(v.iter().all(|v| !v.swallow));
    }
    #[test]
    fn windows_shortcuts_stay_with_windows() {
        // Win+E, Win+Shift+S
        for keys in [&[(LWIN, true), (0x45, true), (0x45, false), (LWIN, false)][..], &[(LWIN, true), (VK_LSHIFT.0, true), (0x53, true), (0x53, false), (VK_LSHIFT.0, false), (LWIN, false)]] {
            assert!(run(&mut Machine::default(), &ALL, keys).iter().all(|v| *v == Verdict::default()));
        }
    }
    #[test]
    fn game_mode_keeps_win_combinations_native() {
        let on = On { win_only: true, win: false, alt_tab: false, volume: false, clips: false, notes: false, more: false, capture: false, alt_z: false, switching: false, deaf: false };
        for win in [LWIN, VK_RWIN.0] {
            let press = [(win, true), (win, false)];
            assert_eq!(run(&mut Machine::default(), &on, &press)[1], Verdict { swallow: false, mask: true, key: Some(Key::Win) });
            for key in [VK_A.0, VK_S.0, VK_V.0, VK_E.0, VK_1.0] {
                let chord = [(win, true), (key, true), (key, false), (win, false)];
                assert!(run(&mut Machine::default(), &on, &chord).iter().all(|v| *v == Verdict::default()));
            }
        }
        let keys = [(ALT, true), (TAB, true), (TAB, false), (ALT, false), (VK_VOLUME_UP.0, true), (VK_VOLUME_UP.0, false)];
        assert!(run(&mut Machine::default(), &on, &keys).iter().all(|v| *v == Verdict::default()));
    }
    #[test]
    fn when_windows_takes_no_keys_from_us() {
        for on in [On { deaf: true, ..ALL }, On { deaf: true, win_only: true, win: false, clips: false, notes: false, ..ALL }] {
            // On its own: Windows hears nothing of it, so it cannot open its Start either.
            let v = run(&mut Machine::default(), &on, &[(LWIN, true), (LWIN, true), (LWIN, false)]);
            assert!(v.iter().all(|v| v.swallow));
            assert_eq!((v[0].key, v[1].key, v[2].key), (None, None, Some(Key::Win)));
            // What Windows would do with it is left to the shell, and what nobody can do goes to the game.
            let v = run(&mut Machine::default(), &on, &[(LWIN, true), (VK_E.0, true), (VK_E.0, false), (VK_K.0, true), (VK_K.0, false), (LWIN, false), (VK_E.0, true)]);
            assert_eq!((v[1].key, v[1].swallow, v[2].swallow), (Some(Key::Native(VK_E.0, false)), true, true));
            assert!(v[3..5].iter().all(|v| *v == Verdict::default()));
            assert_eq!((v[5].swallow, v[5].key), (true, None), "Start must not open afterwards");
            assert_eq!(v[6], Verdict::default());
        }
        let v = run(&mut Machine::default(), &On { deaf: true, ..ALL }, &[(LWIN, true), (0x33, true), (0x33, false), (LWIN, false)]);
        assert_eq!((v[1].key, v[3].key), (Some(Key::App(2, false)), None));
        // Win left to Windows stays with Windows, whatever becomes of our keys.
        let v = run(&mut Machine::default(), &On { deaf: true, win: false, ..ALL }, &[(LWIN, true), (LWIN, false)]);
        assert!(v.iter().all(|v| !v.swallow && v.key.is_none()));
        // Several while it is held, although Windows says that it is not.
        let mut m = Machine::default();
        let on = On { deaf: true, ..ALL };
        let none = Held { win: false, alt: false, shift: false, ctrl: false };
        let mut at = |vk: u16, down: bool, now: u32| {
            m.agree(vk, none, now);
            m.step(vk, down, &on, now, false)
        };
        at(LWIN, true, 0);
        for t in [1000, 3000, 6000] {
            assert_eq!(at(VK_UP.0, true, t).key, Some(Key::Native(VK_UP.0, false)));
            at(VK_UP.0, false, t + 50);
        }
        assert_eq!(at(VK_E.0, true, 20_000), Verdict::default(), "nobody holds it for that long");
    }
    #[test]
    fn game_switcher_works_with_or_without_start() {
        for win_only in [false, true] {
            let on = On { win_only, win: false, alt_tab: true, volume: false, clips: false, notes: false, more: false, capture: false, alt_z: false, switching: false, deaf: false };
            let mut m = Machine::default();
            let start = run(&mut m, &on, &[(ALT, true), (TAB, true)]);
            assert_eq!(start[1], Verdict { swallow: true, mask: false, key: Some(Key::Switch(false)) });
            let switching = On { switching: true, ..on };
            let next = run(&mut m, &switching, &[(TAB, false), (VK_LSHIFT.0, true), (TAB, true), (TAB, false), (VK_LSHIFT.0, false), (ALT, false)]);
            assert!(next[0].swallow);
            assert_eq!(next[2].key, Some(Key::Switch(true)));
            assert_eq!(next[5].key, Some(Key::SwitchDone));
        }
    }
    #[test]
    fn numbered_apps() {
        let v = run(&mut Machine::default(), &ALL, &[(LWIN, true), (0x33, true), (0x33, true), (0x33, false), (LWIN, false)]);
        assert_eq!(v[1], Verdict { swallow: true, mask: true, key: Some(Key::App(2, false)) });
        assert_eq!(v[2], Verdict { swallow: true, ..Default::default() }, "holding the key does not repeat");
        assert_eq!(v[4], Verdict { swallow: false, mask: true, key: None }, "start must not open afterwards");
    }
    #[test]
    fn win_n_opens_notifications() {
        let v = run(&mut Machine::default(), &ALL, &[(LWIN, true), (0x4E, true), (0x4E, false), (LWIN, false)]);
        assert_eq!(v[1], Verdict { swallow: true, mask: true, key: Some(Key::Notifications) });
        assert!(v[2].swallow);
        assert_eq!(v[3], Verdict { swallow: false, mask: true, key: None });
        // With nothing to show here, it stays with Windows.
        let v = run(&mut Machine::default(), &On { notes: false, ..ALL }, &[(LWIN, true), (0x4E, true), (0x4E, false), (LWIN, false)]);
        assert!(v.iter().all(|v| *v == Verdict::default()));
    }
    #[test]
    fn what_was_copied() {
        const V: u16 = 0x56;
        let press = [(LWIN, true), (V, true), (V, true), (V, false), (LWIN, false)];
        // With and without the Windows key itself; neither opens the Start menu of Windows afterwards.
        for on in [ALL, On { win: false, ..ALL }] {
            let v = run(&mut Machine::default(), &on, &press);
            assert_eq!(v[1], Verdict { swallow: true, mask: true, key: Some(Key::Clips) });
            assert_eq!((v[2].key, v[2].swallow, v[3].swallow), (None, true, true));
            assert_eq!(v[4], Verdict { swallow: false, mask: true, key: None });
        }
        // Otherwise the list of Windows opens, and Win+Shift+V is somebody else's.
        for (on, keys) in [(On { clips: false, ..ALL }, &press[..]), (ALL, &[(LWIN, true), (VK_LSHIFT.0, true), (V, true), (V, false)])] {
            assert!(run(&mut Machine::default(), &on, keys).iter().all(|v| *v == Verdict::default()));
        }
        // Nothing else is touched when only this is on.
        let v = run(&mut Machine::default(), &On { win: false, ..ALL }, &[(LWIN, true), (0x33, true), (0x33, false), (LWIN, false)]);
        assert!(v.iter().all(|v| *v == Verdict::default()));
    }
    #[test]
    fn sound_shortcut() {
        const CTRL: u16 = VK_LCONTROL.0;
        const V: u16 = 0x56;
        // Ctrl then Win then V.
        let v = run(&mut Machine::default(), &ALL, &[(CTRL, true), (LWIN, true), (V, true), (V, true), (V, false), (LWIN, false), (CTRL, false)]);
        assert_eq!(v[2], Verdict { swallow: true, mask: true, key: Some(Key::Sound) });
        assert_eq!((v[3].key, v[3].swallow, v[4].swallow), (None, true, true));
        assert_eq!(v[5], Verdict { swallow: false, mask: true, key: None }, "start must not open afterwards");
        // Win then Ctrl then V.
        let v = run(&mut Machine::default(), &ALL, &[(LWIN, true), (CTRL, true), (V, true), (V, false), (CTRL, false), (LWIN, false)]);
        assert_eq!(v[2], Verdict { swallow: true, mask: true, key: Some(Key::Sound) });
        assert!(v[3].swallow);
        // Ctrl+Win+Shift+V and win: false stay with Windows.
        for (on, keys) in [
            (ALL, &[(CTRL, true), (LWIN, true), (VK_LSHIFT.0, true), (V, true), (V, false), (VK_LSHIFT.0, false), (LWIN, false), (CTRL, false)][..]),
            (On { win: false, ..ALL }, &[(CTRL, true), (LWIN, true), (V, true), (V, false), (LWIN, false), (CTRL, false)][..]),
        ] {
            assert!(run(&mut Machine::default(), &on, keys).iter().all(|v| *v == Verdict::default()));
        }
    }
    #[test]
    fn alt_tab() {
        let mut m = Machine::default();
        let v = run(&mut m, &ALL, &[(ALT, true), (TAB, true)]);
        assert_eq!(v[1].key, Some(Key::Switch(false)));
        let on = On { switching: true, ..ALL };
        let v = run(&mut m, &on, &[(TAB, false), (0x31, true), (ALT, false)]);
        assert_eq!(v[1], Verdict { swallow: true, mask: false, key: Some(Key::SwitchKey(0x31)) });
        assert_eq!(v[2], Verdict { swallow: false, mask: true, key: Some(Key::SwitchDone) });
    }
    #[test]
    fn releases_follow_their_presses() {
        const CTRL: u16 = VK_LCONTROL.0;
        const W: u16 = 0x57;
        let mut m = Machine::default();
        // AltGr is Ctrl and Alt together; W was held before.
        run(&mut m, &ALL, &[(W, true), (CTRL, true), (VK_RMENU.0, true), (TAB, true)]);
        let on = On { switching: true, ..ALL };
        let v = run(&mut m, &on, &[(W, true), (W, false), (CTRL, false), (TAB, false), (0x31, true), (VK_RMENU.0, false)]);
        assert!(v[0].swallow, "repeats belong to the switcher");
        assert!(!v[1].swallow && !v[2].swallow, "Windows saw these go down");
        assert!(v[3].swallow, "and this one it did not");
        assert!(run(&mut m, &ALL, &[(0x31, false)])[0].swallow, "even when the switcher is gone");
        // Win+3, and Win is let go first: what repeats now is typed.
        let v = run(&mut m, &ALL, &[(LWIN, true), (0x33, true), (LWIN, false), (0x33, true), (0x33, false)]);
        assert!(v[1].swallow && !v[3].swallow && !v[4].swallow);
    }
    #[test]
    fn a_release_that_never_came() {
        let mut m = Machine::default();
        // Win+L; Win is let go on the lock screen.
        run(&mut m, &ALL, &[(LWIN, true), (0x4C, true)]);
        m.agree(0x41, Held { win: false, alt: false, shift: false, ctrl: false }, 100);
        assert_eq!(m.step(0x41, true, &ALL, 100, false), Verdict::default(), "just the letter a");
    }
    #[test]
    fn deferred_win_and_injected_replay_for_win_space() {
        let no_win = Held { win: false, alt: false, shift: false, ctrl: false };
        let mut m = Machine::default();
        assert_eq!(m.step(LWIN, true, &ALL, 0, false), Verdict::default());
        m.agree(VK_SPACE.0, no_win, 110);
        assert_eq!(m.step(VK_SPACE.0, true, &ALL, 110, false), Verdict::default());
        // A downstream hook (e.g. PowerToys) re-injects Win down.
        assert_eq!(m.step(LWIN, true, &ALL, 110, true), Verdict::default());
        assert_eq!(m.step(LWIN, false, &ALL, 220, false), Verdict::default());
        m.agree(VK_SPACE.0, no_win, 236);
        assert_eq!(m.step(VK_SPACE.0, false, &ALL, 236, false), Verdict::default());
    }
    #[test]
    fn deferred_win_and_injected_replay_for_win_v_passthrough_and_kept() {
        const V: u16 = 0x56;
        let no_win = Held { win: false, alt: false, shift: false, ctrl: false };

        // Passthrough (clips: false): system Win+V opens and releasing Win neither masks nor opens Start.
        let mut m = Machine::default();
        let off = On { clips: false, ..ALL };
        assert_eq!(m.step(LWIN, true, &off, 0, false), Verdict::default());
        m.agree(V, no_win, 200);
        assert_eq!(m.step(V, true, &off, 200, false), Verdict::default());
        assert_eq!(m.step(LWIN, true, &off, 200, true), Verdict::default());
        assert_eq!(m.step(V, false, &off, 300, false), Verdict::default());
        assert_eq!(m.step(LWIN, false, &off, 360, false), Verdict::default());

        // Kept (clips: true): Win+V is swallowed and emits Key::Clips; releasing Win only masks.
        let mut m = Machine::default();
        assert_eq!(m.step(LWIN, true, &ALL, 0, false), Verdict::default());
        m.agree(V, no_win, 200);
        assert_eq!(m.step(V, true, &ALL, 200, false), Verdict { swallow: true, mask: true, key: Some(Key::Clips) });
        assert_eq!(m.step(LWIN, true, &ALL, 200, true), Verdict::default());
        assert_eq!(m.step(V, false, &ALL, 300, false), Verdict { swallow: true, mask: false, key: None });
        assert_eq!(m.step(LWIN, false, &ALL, 360, false), Verdict { swallow: false, mask: true, key: None });
    }
    #[test]
    fn a_win_key_sent_by_a_program() {
        let mut m = Machine::default();
        let mut sent = |vk, down| m.step(vk, down, &ALL, 0, true);
        assert_eq!(sent(LWIN, true), Verdict::default());
        assert_eq!(sent(LWIN, false), Verdict { swallow: false, mask: true, key: Some(Key::Win) });
        sent(LWIN, true);
        assert_eq!(sent(0x56, true), Verdict { swallow: true, mask: true, key: Some(Key::Clips) });
        sent(0x56, false);
        assert_eq!(sent(LWIN, false), Verdict { swallow: false, mask: true, key: None });
        // The next one is by hand again, and only the finger ends it.
        assert_eq!(m.step(LWIN, true, &ALL, 0, false), Verdict::default());
        assert_eq!(m.step(LWIN, false, &ALL, 0, true), Verdict::default());
        assert_eq!(m.step(LWIN, false, &ALL, 0, false).key, Some(Key::Win));
    }
    #[test]
    fn stray_win_release_does_not_open_start() {
        let v = run(&mut Machine::default(), &ALL, &[(LWIN, false)]);
        assert_eq!(v[0], Verdict::default());
    }
    #[test]
    fn agree_clearing_win_suppresses_start_on_release() {
        let mut m = Machine::default();
        assert_eq!(m.step(LWIN, true, &ALL, 0, false), Verdict::default());
        // After 2s without Windows reporting Win held, agree() clears win and marks used.
        m.agree(VK_SPACE.0, Held { win: false, alt: false, shift: false, ctrl: false }, 2500);
        assert_eq!(m.step(VK_SPACE.0, true, &ALL, 2500, false), Verdict::default());
        assert_eq!(m.step(VK_SPACE.0, false, &ALL, 2510, false), Verdict::default());
        assert_eq!(m.step(LWIN, false, &ALL, 2520, false), Verdict::default());
    }
    #[test]
    fn both_win_keys_held() {
        let mut m = Machine::default();
        let v = run(&mut m, &ALL, &[(LWIN, true), (VK_RWIN.0, true), (0x33, true), (VK_RWIN.0, false), (LWIN, false)]);
        assert_eq!(v[0], Verdict::default());
        assert_eq!(v[1], Verdict::default());
        assert_eq!(v[2], Verdict { swallow: true, mask: true, key: Some(Key::App(2, false)) });
        assert_eq!(v[3], Verdict::default());
        assert_eq!(v[4], Verdict { swallow: false, mask: true, key: None });
    }
    #[test]
    fn win_release_after_modifiers_or_without_press() {
        const CTRL: u16 = VK_LCONTROL.0;
        const SHIFT: u16 = VK_LSHIFT.0;
        // Modifiers held before Win, or Shift pressed with Win, must not open Start on Win release.
        for keys in [
            &[(CTRL, true), (LWIN, true), (LWIN, false), (CTRL, false)][..],
            &[(ALT, true), (LWIN, true), (LWIN, false), (ALT, false)][..],
            &[(SHIFT, true), (LWIN, true), (LWIN, false), (SHIFT, false)][..],
            &[(LWIN, true), (SHIFT, true), (SHIFT, false), (LWIN, false)][..],
        ] {
            assert!(run(&mut Machine::default(), &ALL, keys).iter().all(|v| v.key.is_none()));
        }
        // Win+Shift+1 still launches a new window and masks Windows Start on release, in either modifier order.
        for keys in [
            &[(LWIN, true), (SHIFT, true), (0x31, true), (0x31, false), (SHIFT, false), (LWIN, false)][..],
            &[(SHIFT, true), (LWIN, true), (0x31, true), (0x31, false), (LWIN, false), (SHIFT, false)][..],
        ] {
            let v = run(&mut Machine::default(), &ALL, keys);
            assert_eq!(v[2], Verdict { swallow: true, mask: true, key: Some(Key::App(0, true)) });
            let release = v.iter().zip(keys).find(|(_, k)| *k == &(LWIN, false)).unwrap().0;
            assert_eq!(*release, Verdict { swallow: false, mask: true, key: None });
        }
        // Alt was let go where we could not see it, over a program running as administrator.
        let mut m = Machine::default();
        m.step(ALT, true, &ALL, 0, false);
        m.agree(LWIN, Held { win: false, alt: false, shift: false, ctrl: false }, 0);
        assert_eq!(run(&mut m, &ALL, &[(LWIN, true), (LWIN, false)])[1].key, Some(Key::Win));
    }
    #[test]
    fn ctrl_esc_opens_start() {
        const CTRL: u16 = VK_LCONTROL.0;
        const ESC: u16 = VK_ESCAPE.0;
        let v = run(&mut Machine::default(), &ALL, &[(CTRL, true), (ESC, true), (ESC, true), (ESC, false), (CTRL, false)]);
        assert_eq!(v[1], Verdict { swallow: true, mask: false, key: Some(Key::Win) });
        assert_eq!(v[2], Verdict { swallow: true, ..Default::default() }, "holding the key does not repeat");
        assert!(v[3].swallow && !v[4].swallow);
        // Ctrl+Shift+Esc stays Task Manager, and handing Win back to Windows leaves Ctrl+Esc alone.
        let v = run(&mut Machine::default(), &ALL, &[(CTRL, true), (VK_LSHIFT.0, true), (ESC, true), (ESC, false)]);
        assert!(v.iter().all(|v| *v == Verdict::default()));
        let v = run(&mut Machine::default(), &On { win: false, ..ALL }, &[(CTRL, true), (ESC, true), (ESC, false), (CTRL, false)]);
        assert!(v.iter().all(|v| *v == Verdict::default()));
    }
    #[test]
    fn everything_off_changes_nothing() {
        let off = On { win: false, alt_tab: false, volume: false, clips: false, notes: false, ..ALL };
        let v = run(&mut Machine::default(), &off, &[(LWIN, true), (0x31, true), (0x56, true), (LWIN, false), (ALT, true), (TAB, true), (ALT, false), (VK_VOLUME_UP.0, true)]);
        assert!(v.iter().all(|v| *v == Verdict::default()));
    }
}

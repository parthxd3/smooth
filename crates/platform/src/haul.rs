//! Windows are moved and resized from anywhere on them while Win is held. The mouse is only listened to while that key
//! is down, on the thread of the keyboard hook; the rest of the time this costs nothing.
use crate::keys::{self, Key};
use crate::util::{hwnd, id};
use crate::wins;
use smooth_core::layout::{grip, pull, Grip};
use smooth_core::{rect, Rect};
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Win and a button move or resize the window under the pointer.
pub static DRAG: AtomicBool = AtomicBool::new(false);
/// Win and the wheel change the volume.
pub static WHEEL: AtomicBool = AtomicBool::new(false);
/// There are zones: Shift shows them while a window is carried.
pub static ZONES: AtomicBool = AtomicBool::new(false);
pub fn wanted() -> bool {
    DRAG.load(Relaxed) || WHEEL.load(Relaxed)
}

/// Messages of the hook thread to itself: Win was pressed or let go, the pointer has moved, the button is up.
pub const WATCH: u32 = WM_APP + 11;
pub const MOVED: u32 = WM_APP + 12;
pub const LET_GO: u32 = WM_APP + 13;

/// How far the pointer goes before a maximised window comes off.
const LOOSE: i32 = 8;
const SMALLEST: (f32, f32) = (180.0, 90.0);

struct Haul {
    h: isize,
    /// `None`: it is moved.
    grip: Option<Grip>,
    from: POINT,
    place: Rect,
    left: bool,
    moved: bool,
    zones: bool,
}
#[derive(Default)]
struct Mouse {
    hook: Option<HHOOK>,
    haul: Option<Haul>,
    at: POINT,
    /// A message about a move is on its way. A fast mouse says so thousands of times a second.
    told: bool,
    /// Left and right: its press was kept, so its release is too.
    eaten: [bool; 2],
    turned: i32,
}
thread_local! {
    static MOUSE: RefCell<Mouse> = RefCell::default();
}
fn to_self(message: u32, w: usize) {
    unsafe {
        let _ = PostThreadMessageW(GetCurrentThreadId(), message, WPARAM(w), LPARAM(0));
    }
}
fn down(k: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(k.0 as i32) < 0 }
}
/// Win and nothing with it.
fn win_alone() -> bool {
    keys::win_held() && ![VK_CONTROL, VK_MENU, VK_SHIFT].into_iter().any(down)
}

/// Begin to listen, or stop as soon as nothing is being moved.
pub fn watch(on: bool) {
    MOUSE.with_borrow_mut(|m| {
        if on && m.hook.is_none() && wanted() {
            m.turned = 0;
            m.hook = unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(hook), None, 0) }.ok();
        } else if !on && m.haul.is_none() && m.eaten == [false; 2] {
            if let Some(h) = m.hook.take() {
                unsafe {
                    let _ = UnhookWindowsHookEx(h);
                }
            }
        }
    });
}
unsafe extern "system" fn hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if code == HC_ACTION as i32 {
            let e = &*(l.0 as *const MSLLHOOKSTRUCT);
            if event(w.0 as u32, e.pt, (e.mouseData >> 16) as i16) {
                return LRESULT(1);
            }
        }
        CallNextHookEx(None, code, w, l)
    }
}
/// `true`: nobody else hears of it. Runs inside the hook, so nothing here waits for another program.
fn event(what: u32, at: POINT, wheel: i16) -> bool {
    MOUSE.with_borrow_mut(|m| match what {
        WM_MOUSEMOVE => {
            m.at = at;
            if m.haul.is_some() {
                if !std::mem::replace(&mut m.told, true) {
                    to_self(MOVED, 0);
                }
            } else if !keys::win_held() {
                // It was let go of where we could not see it.
                to_self(WATCH, 0);
            }
            false
        }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
            let left = what == WM_LBUTTONDOWN;
            if m.haul.is_some() {
                m.eaten[!left as usize] = true;
                return true;
            }
            if !DRAG.load(Relaxed) || !win_alone() {
                return false;
            }
            let Some(h) = under(at).filter(|h| allowed(*h)) else { return false };
            let Some(haul) = begin(h, at, left) else { return false };
            (m.haul, m.at) = (Some(haul), at);
            m.eaten[!left as usize] = true;
            keys::claim(Some(Key::Raise(h)));
            true
        }
        WM_LBUTTONUP | WM_RBUTTONUP => {
            let left = what == WM_LBUTTONUP;
            let kept = std::mem::take(&mut m.eaten[!left as usize]);
            if kept {
                m.at = at;
                to_self(LET_GO, left as usize);
            }
            kept
        }
        WM_MOUSEWHEEL if WHEEL.load(Relaxed) && win_alone() => {
            m.turned += wheel as i32;
            // Fine wheels send many small steps.
            let steps = m.turned / 120;
            m.turned -= steps * 120;
            keys::claim(None);
            for _ in 0..steps.abs().min(5) {
                keys::claim(Some(if steps > 0 { Key::VolumeUp } else { Key::VolumeDown }));
            }
            true
        }
        _ => false,
    })
}
/// The window at a point, as a whole.
fn under(at: POINT) -> Option<isize> {
    let h = unsafe { GetAncestor(WindowFromPoint(at), GA_ROOT) };
    (!h.is_invalid()).then(|| id(h))
}
/// Not the desktop, the taskbar, a game or one of ours, nor one that would not listen.
fn allowed(h: isize) -> bool {
    unsafe {
        let pid = wins::pid(hwnd(h));
        let class = wins::class(hwnd(h));
        let shell = matches!(
            class.as_str(),
            "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "XamlExplorerHostIslandWindow" | "Windows.UI.Core.CoreWindow" | "MultitaskingViewFrame" | "#32768"
        );
        pid != GetCurrentProcessId() && !shell && !IsHungAppWindow(hwnd(h)).as_bool() && wins::fullscreen(h).is_none() && (!wins::elevated(pid) || wins::elevated(GetCurrentProcessId()))
    }
}
fn begin(h: isize, at: POINT, moves: bool) -> Option<Haul> {
    unsafe {
        let w = hwnd(h);
        let mut r = RECT::default();
        GetWindowRect(w, &mut r).ok()?;
        let place = rect(r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32);
        if !moves && (IsZoomed(w).as_bool() || GetWindowLongW(w, GWL_STYLE) as u32 & WS_THICKFRAME.0 == 0) {
            return None;
        }
        Some(Haul { h, grip: (!moves).then(|| grip(place, (at.x as f32, at.y as f32))), from: at, place, left: moves, moved: false, zones: false })
    }
}
impl Haul {
    fn to(&mut self, at: POINT) {
        unsafe {
            let w = hwnd(self.h);
            let (dx, dy) = (at.x - self.from.x, at.y - self.from.y);
            if !self.moved && dx == 0 && dy == 0 {
                return;
            }
            if self.grip.is_none() && IsZoomed(w).as_bool() {
                if dx.abs().max(dy.abs()) < LOOSE || self.moved {
                    return;
                }
                // It takes its usual size, with the pointer over the same part of it.
                let Some((n, _)) = wins::placement(self.h) else { return };
                let (nw, nh) = ((n.2 - n.0) as f32, (n.3 - n.1) as f32);
                let part = |p: i32, from: f32, len: f32| ((p as f32 - from) / len.max(1.0)).clamp(0.0, 1.0);
                let (x, y) = (at.x as f32 - nw * part(self.from.x, self.place.x, self.place.w), at.y as f32 - nh * part(self.from.y, self.place.y, self.place.h));
                self.place = rect(x.round(), y.round(), nw, nh);
                self.from = at;
                self.moved = true;
                let p = WINDOWPLACEMENT {
                    length: size_of::<WINDOWPLACEMENT>() as u32,
                    flags: WPF_ASYNCWINDOWPLACEMENT,
                    showCmd: SW_SHOWNOACTIVATE.0 as u32,
                    rcNormalPosition: RECT { left: x as i32, top: y as i32, right: (x + nw) as i32, bottom: (y + nh) as i32 },
                    ..Default::default()
                };
                let _ = SetWindowPlacement(w, &p);
                let _ = SetWindowPos(w, None, x as i32, y as i32, nw as i32, nh as i32, SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
                return;
            }
            self.moved = true;
            let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
            let _ = match self.grip {
                // On a screen with another scale it changes its size by itself.
                None => SetWindowPos(w, None, self.place.x as i32 + dx, self.place.y as i32 + dy, 0, 0, flags | SWP_NOSIZE),
                Some(g) => {
                    let r = pull(self.place, g, (dx as f32, dy as f32), SMALLEST);
                    SetWindowPos(w, None, r.x as i32, r.y as i32, r.w as i32, r.h as i32, flags)
                }
            };
        }
    }
}
/// What the thread sent to itself.
pub fn message(m: &MSG) {
    match m.message {
        WATCH => watch(m.wParam.0 != 0),
        // Windows may call the hook while it moves a window, so nothing is borrowed meanwhile.
        MOVED => {
            let (haul, at) = MOUSE.with_borrow_mut(|m| {
                m.told = false;
                (m.haul.take(), m.at)
            });
            if let Some(mut h) = haul {
                h.to(at);
                let zones = h.moved && h.grip.is_none() && ZONES.load(Relaxed) && down(VK_SHIFT);
                if zones || h.zones {
                    keys::claim(Some(Key::Zones(zones.then_some((at.x, at.y)))));
                }
                h.zones = zones;
                MOUSE.with_borrow_mut(|m| _ = m.haul.get_or_insert(h));
            }
        }
        LET_GO => {
            let left = m.wParam.0 != 0;
            let (haul, at) = MOUSE.with_borrow_mut(|s| (s.haul.take_if(|h| h.left == left), s.at));
            if let Some(mut h) = haul {
                h.to(at);
                if h.moved && h.grip.is_none() {
                    keys::claim(Some(Key::Dropped(h.h, at.x, at.y)));
                }
            }
            if !keys::win_held() {
                watch(false);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::core::w;
    fn place(h: HWND) -> [i32; 4] {
        // Moving is asked for and happens when the window gets to it.
        unsafe {
            let mut m = MSG::default();
            for _ in 0..10 {
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&m);
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            let mut r = RECT::default();
            GetWindowRect(h, &mut r).unwrap();
            [r.left, r.top, r.right - r.left, r.bottom - r.top]
        }
    }
    /// With a real window, but without touching the user's mouse.
    #[test]
    #[ignore = "opens a window for a moment"]
    fn a_window_follows_the_pointer() {
        unsafe {
            let h = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("Static"), w!("haul"), WS_OVERLAPPEDWINDOW, 200, 200, 500, 400, None, None, None, None).unwrap();
            let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            let at = |x, y| POINT { x, y };
            let mut m = begin(id(h), at(300, 300), true).unwrap();
            m.to(at(300, 300));
            assert!(!m.moved);
            m.to(at(340, 280));
            assert_eq!(place(h), [240, 180, 500, 400]);
            // From its lower right corner.
            let mut m = begin(id(h), at(700, 550), false).unwrap();
            m.to(at(760, 600));
            assert_eq!(place(h), [240, 180, 560, 450]);
            // Large: it comes off with the pointer over the same part of it.
            let _ = ShowWindow(h, SW_SHOWMAXIMIZED);
            let [x, y, w, _] = place(h);
            let mut m = begin(id(h), at(x + w / 2, y + 20), true).unwrap();
            m.to(at(x + w / 2 + 3, y + 22));
            assert!(IsZoomed(h).as_bool());
            m.to(at(x + w / 2, y + 60));
            let now = place(h);
            assert!(!IsZoomed(h).as_bool());
            assert_eq!(now[2..], [560, 450]);
            assert!((now[0] + 280 - (x + w / 2)).abs() <= 2, "{now:?}");
            let _ = DestroyWindow(h);
        }
    }
}

//! Shows the zones of the screens while a window is carried over them. The window for that exists only as long.
use crate::util::hwnd;
use smooth_core::Rect;
use std::sync::atomic::{AtomicIsize, Ordering::SeqCst};
use std::sync::Mutex;
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    /// On the desktop.
    pub at: Rect,
    pub name: String,
    /// The window would go here.
    pub lit: bool,
}
static MARKS: Mutex<(Vec<Mark>, u32)> = Mutex::new((vec![], 0));
/// 0: there is none; -1: it is being made.
static WINDOW: AtomicIsize = AtomicIsize::new(0);
/// Wherever this colour is, one sees through.
const CLEAR: COLORREF = COLORREF(0x0003_0201);

/// Show these, with the colour as `0xrrggbb`. Nothing happens when they are there already.
pub fn show(marks: Vec<Mark>, colour: u32) {
    let bgr = (colour & 0xff) << 16 | colour & 0xff00 | colour >> 16 & 0xff;
    let Ok(mut m) = MARKS.lock() else { return };
    if WINDOW.load(SeqCst) != 0 && *m == (marks.clone(), bgr) {
        return;
    }
    *m = (marks, bgr);
    drop(m);
    match WINDOW.compare_exchange(0, -1, SeqCst, SeqCst) {
        Ok(_) => crate::util::thread("zones", run),
        Err(-1) => {}
        Err(h) => unsafe {
            let _ = InvalidateRect(Some(hwnd(h)), None, false);
        },
    }
}
pub fn hide() {
    if let Ok(mut m) = MARKS.lock() {
        m.0.clear();
    }
    let h = WINDOW.load(SeqCst);
    if h > 0 {
        unsafe {
            let _ = PostMessageW(Some(hwnd(h)), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}
fn run() {
    unsafe {
        let class = w!("SmoothZones");
        let module = GetModuleHandleW(None).unwrap_or_default();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: module.into(), lpszClassName: class, ..Default::default() });
        let [x, y, w, h] = [SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN].map(|m| GetSystemMetrics(m));
        let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
        let Ok(win) = CreateWindowExW(ex, class, None, WS_POPUP, x, y, w, h, None, None, Some(module.into()), None) else { return WINDOW.store(0, SeqCst) };
        let _ = SetLayeredWindowAttributes(win, CLEAR, 120, LWA_COLORKEY | LWA_ALPHA);
        WINDOW.store(win.0 as isize, SeqCst);
        // It may have been let go of in the meantime.
        if MARKS.lock().is_ok_and(|m| m.0.is_empty()) {
            hide();
        }
        let _ = ShowWindow(win, SW_SHOWNOACTIVATE);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            DispatchMessageW(&m);
        }
        WINDOW.store(0, SeqCst);
    }
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_ERASEBKGND => LRESULT(1),
            WM_PAINT => {
                let mut p = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut p);
                paint(h, dc);
                let _ = EndPaint(h, &p);
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(h, m, w, l),
        }
    }
}
unsafe fn paint(h: HWND, screen: HDC) {
    unsafe {
        let Ok((marks, colour)) = MARKS.lock().map(|m| m.clone()) else { return };
        let (mut all, mut from) = (RECT::default(), RECT::default());
        if GetClientRect(h, &mut all).is_err() || GetWindowRect(h, &mut from).is_err() {
            return;
        }
        let clear = CreateSolidBrush(CLEAR);
        FillRect(screen, &all, clear);
        let _ = DeleteObject(clear.into());
        SetBkMode(screen, TRANSPARENT);
        SetTextColor(screen, COLORREF(0x00ff_ffff));
        let font = CreateFontW(-44, 0, 0, 0, 600, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, DEFAULT_QUALITY, 0, w!("Segoe UI Variable Display"));
        let old = SelectObject(screen, font.into());
        for k in &marks {
            let brush = CreateSolidBrush(if k.lit { COLORREF(colour) } else { COLORREF(0x0060_5a58) });
            let pen = CreatePen(PS_SOLID, 3, COLORREF(if k.lit { 0x00ff_ffff } else { 0x00a8_a29f }));
            let (b, p) = (SelectObject(screen, brush.into()), SelectObject(screen, pen.into()));
            const GAP: f32 = 6.0;
            let r = k.at.inset(GAP, GAP);
            let mut r = RECT { left: r.x as i32 - from.left, top: r.y as i32 - from.top, right: r.right() as i32 - from.left, bottom: r.bottom() as i32 - from.top };
            let _ = RoundRect(screen, r.left, r.top, r.right, r.bottom, 28, 28);
            let mut name: Vec<u16> = k.name.encode_utf16().collect();
            DrawTextW(screen, &mut name, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS);
            SelectObject(screen, b);
            SelectObject(screen, p);
            let _ = DeleteObject(brush.into());
            let _ = DeleteObject(pen.into());
        }
        SelectObject(screen, old);
        let _ = DeleteObject(font.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "shows two zones for a moment"]
    fn it_comes_and_goes() {
        let mark = |x, lit| Mark { at: smooth_core::rect(x, 300.0, 400.0, 300.0), name: "1".into(), lit };
        for n in 0..3 {
            show(vec![mark(300.0, n % 2 == 0), mark(700.0, n % 2 == 1)], 0x2f7cf6);
            std::thread::sleep(std::time::Duration::from_millis(250));
            assert!(WINDOW.load(SeqCst) > 0);
        }
        hide();
        std::thread::sleep(std::time::Duration::from_millis(250));
        assert_eq!(WINDOW.load(SeqCst), 0, "nothing stays behind");
        // Let go of before it was there.
        show(vec![mark(300.0, true)], 0);
        hide();
        std::thread::sleep(std::time::Duration::from_millis(400));
        assert_eq!(WINDOW.load(SeqCst), 0);
    }
}

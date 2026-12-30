//! The whiteboard: an ordinary window in a process of its own, so that neither it nor the shell can take the other down.
//! The same window, without a frame and over everything, draws on a picture of the screen.
mod solve;
mod view;
pub use view::{ground_name, ink_icon, ink_name, paper_icon, paper_name, style_icon, style_name, tool_icon, tool_name, width_icon};

use crate::uia::{self, Ask, Shown};
use crate::win::{self, Ev};
use smooth_compose::{Bitmap, Gfx, Pane};
use smooth_core::board::*;
use smooth_core::color::{rgb, Color, Palette};
use smooth_core::config::{Config, Theme};
use smooth_core::edit::{Move, TextBox};
use smooth_core::i18n::{self, tr};
use smooth_core::{rect, store, sums, Rect};
use smooth_platform as os;
use smooth_platform::clipboard::{self, Clip};
use smooth_platform::image::Pixels;
use smooth_platform::util::{self, hwnd, id as handle};
use std::cell::RefCell;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Stdio;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};
use view::{Do, Edit, Model, Plan, LASER, RUB};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{CREATE_NEW_PROCESS_GROUP, DETACHED_PROCESS};
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::Ime::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// How long to wait between two pictures. More of them nobody sees.
const FRAME: Duration = Duration::from_millis(12);
/// How long after a change the board is saved, however much follows it.
const PAUSE: Duration = Duration::from_millis(2500);
/// How long until the next try, if that did not work.
const AGAIN: Duration = Duration::from_secs(15);
/// The smallest window, in units of the interface.
pub const LEAST: (f32, f32) = (480.0, 420.0);
/// How far the pointer goes before a click is a drag.
const SLOP: f32 = 3.0;
/// How long the board has to lie still before it is painted once more.
const REST: Duration = Duration::from_millis(180);
/// How long the light of the laser stays.
const LIGHT: Duration = Duration::from_millis(1100);

fn options_file() -> PathBuf {
    util::data_dir().join("whiteboard.json")
}
fn book_file() -> PathBuf {
    util::data_dir().join("whiteboard-pages.json")
}
/// What was chosen last, for the panel in the bar too.
pub fn options() -> Options {
    store::read(&options_file()).map_or_else(Options::default, |t| Options::read(&t))
}
pub fn keep(o: &Options) {
    if let Err(e) = store::save(&options_file(), o) {
        eprintln!("whiteboard: {e}");
    }
}

/// Start the window, from the shell: the board, or the screen to draw on, once `wait` is over.
pub fn open(screen: bool, monitor: isize, wait: Duration) {
    std::thread::sleep(wait);
    let Ok(me) = std::env::current_exe() else { return };
    let mut c = std::process::Command::new(me);
    c.arg("--whiteboard").args(screen.then_some("screen")).arg(monitor.to_string());
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    if let Err(e) = c.creation_flags(CREATE_NEW_PROCESS_GROUP.0 | DETACHED_PROCESS.0).spawn() {
        eprintln!("whiteboard: {e}");
    }
}

/// What the pressed button of the mouse is busy with.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Held {
    Nothing,
    Spot(Do),
    /// The pen, and where the steadied hand is.
    Draw(P),
    /// A line, a box: from here.
    Shape(P),
    /// From here on, and whether something is gone already.
    Erase(P, bool),
    /// Moving the board: the last place on the screen.
    Pan(P),
    Band(P),
    /// Moving things: the last place on the board, and whether they have moved.
    Move(P, bool),
    /// Choosing text.
    Text,
    /// Making things larger or smaller: which edge or corner of the frame, how that was on the board, and whether it has changed.
    Size((i8, i8), Rect, bool),
    Laser,
}
/// Things that were copied, to put them somewhere else.
#[derive(Default)]
struct Copied {
    things: Vec<Arc<Thing>>,
    /// The number of the clipboard then. Is it another one, something newer is in there.
    count: u32,
    /// How often they were put somewhere.
    times: u32,
}

struct App {
    win: isize,
    gfx: Rc<Gfx>,
    pane: Pane,
    scale: f32,
    px: (u32, u32),
    m: Model,
    plan: Plan,
    /// Everything has to be painted, or only these parts.
    all: bool,
    parts: Vec<Rect>,
    /// How many pixels the board has moved since it was painted. Then nearly all of it is there already, only elsewhere.
    slid: (i32, i32),
    /// When to paint all of it once more, after it has slid. Windows sometimes shows only a part of a picture that was moved.
    rest: Option<Instant>,
    /// What lay over the board in the last picture, and does not move with it.
    over_it: Vec<Rect>,
    painted: Instant,
    held: Held,
    /// Where a button went down, and whether the pointer has left that place since.
    from: P,
    far: bool,
    save: Option<Instant>,
    note: Option<Instant>,
    /// What is left of a turn of the wheel.
    turned: f32,
    high: u16,
    /// How the window was before it filled the screen.
    before: Option<WINDOWPLACEMENT>,
    over: bool,
    desk: solve::Desk,
    /// Where the laser was, and when.
    trail: Vec<(P, Instant)>,
    copied: Copied,
    /// The things that are pulled larger, as they were.
    base: Vec<(usize, Item)>,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}
fn with<T>(f: impl FnOnce(&mut App) -> T) -> Option<T> {
    APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}

/// The look somebody has chosen for the shell, for this window too.
fn palette(cfg: &Config) -> Palette {
    let sys = util::system_look();
    i18n::set_language(i18n::resolve(&cfg.general.language, sys.language));
    let dark = match cfg.look.theme {
        Theme::Dark => true,
        Theme::Light => false,
        Theme::Auto => sys.dark,
    };
    let own = sys.accent.map(|c| smooth_core::color::readable(rgb(c)));
    let accent = Color::parse(&cfg.look.accent).or(own).unwrap_or(rgb(0x6aa8ff));
    Palette::new(dark, accent, cfg.look.tint)
}
fn config() -> Config {
    Config::load(&util::data_dir().join("config.toml"))
}
/// The pages as they were left. What is no board is kept aside.
fn pages() -> Book {
    let f = book_file();
    let Some(text) = store::read(&f) else { return Book::default() };
    Book::read(&text).unwrap_or_else(|| {
        let _ = std::fs::rename(&f, f.with_extension("bad"));
        Book::default()
    })
}
/// Whether most of a picture is dark.
fn is_dark(p: &Pixels) -> bool {
    let some: Vec<u32> = p.bgra.as_chunks::<4>().0.iter().step_by(997).map(|c| c[2] as u32 * 3 + c[1] as u32 * 6 + c[0] as u32).collect();
    some.iter().sum::<u32>() < some.len() as u32 * 1100
}
/// Take the picture on a thread of its own; this one belongs to the window.
fn screenshot(monitor: isize) -> std::result::Result<Pixels, String> {
    let (tx, rx) = std::sync::mpsc::channel();
    util::thread("picture", move || {
        let _ = tx.send(os::record::picture(monitor).map_err(|e| e.message()));
    });
    rx.recv_timeout(Duration::from_secs(5)).unwrap_or_else(|e| Err(e.to_string()))
}

/// `[screen] [monitor]`. If the window is there already, it comes forward instead.
pub fn run(args: &[String]) -> Result<()> {
    let screen = args.first().is_some_and(|a| a == "screen");
    let wanted = args.last().and_then(|a| a.parse::<isize>().ok());
    let all = util::monitors();
    let monitor = all.iter().find(|m| Some(m.id) == wanted).or(all.first()).cloned().ok_or(Error::empty())?;
    let class = HSTRING::from(format!("Smooth{}-{:016x}", if screen { "ScreenDrawing" } else { "Whiteboard" }, crate::guard::folder_id()));
    // Tests must not take the keyboard away from whoever is working here.
    let quiet = std::env::var_os("SMOOTH_TEST").is_some();
    // Two of them would write over each other's pages. The other one may only just be opening, or about to end.
    let since = Instant::now();
    while !crate::guard::alone_as(&HSTRING::from(format!("Local\\{class}"))) {
        if let Ok(h) = unsafe { FindWindowW(&class, None) } {
            unsafe {
                if IsIconic(h).as_bool() {
                    let _ = ShowWindow(h, SW_RESTORE);
                }
            }
            if !quiet {
                util::foreground(h);
            }
            return Ok(());
        }
        if since.elapsed() > Duration::from_secs(5) {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED)?;
        let _queue = CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })?;
        let cfg = config();
        let pal = palette(&cfg);
        let gfx = Gfx::new()?;
        gfx.shared.set_family(&cfg.look.font);
        gfx.shared.set_locale(i18n::tag());
        let mut m = Model::new(pal, options(), if screen { Book::default() } else { pages() });
        m.comma = util::decimal_comma();
        if screen {
            let p = screenshot(monitor.id).map_err(|e| Error::new(E_FAIL, e))?;
            m.back = Some((Bitmap::new(p.w, p.h, p.bgra.clone()), is_dark(&p)));
            if matches!(m.opt.tool, Tool::Hand | Tool::Select | Tool::Eraser) {
                // There is nothing to move or to erase yet.
                m.opt.tool = Tool::Pen;
            }
        }
        let hi = GetModuleHandleW(None)?;
        let icon = LoadIconW(Some(hi.into()), PCWSTR(1 as _)).unwrap_or_default();
        let wc = WNDCLASSW {
            style: CS_DBLCLKS,
            lpfnWndProc: Some(proc),
            hInstance: hi.into(),
            lpszClassName: PCWSTR(class.as_ptr()),
            hIcon: icon,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 {
            return Err(Error::from_thread());
        }
        let (style, ex) = if screen { (WS_POPUP, WS_EX_TOPMOST) } else { (WS_OVERLAPPEDWINDOW, WINDOW_EX_STYLE(0)) };
        let mon = (monitor.x, monitor.y, monitor.w, monitor.h);
        // Not the whole screen, which only is the size for when it is no longer maximised.
        let at = if screen { mon } else { (mon.0 + mon.2 / 10, mon.1 + mon.3 / 10, mon.2 * 4 / 5, mon.3 * 4 / 5) };
        let h = CreateWindowExW(ex, &class, &HSTRING::from(tr(if screen { "Draw on the screen" } else { "Whiteboard" })), style, at.0, at.1, at.2, at.3, None, None, Some(hi.into()), None)?;
        let win = handle(h);
        let old = Instant::now().checked_sub(Duration::from_secs(1)).unwrap_or_else(Instant::now);
        let mut a = App {
            win,
            pane: gfx.pane(win, (1, 1))?,
            scale: GetDpiForWindow(h) as f32 / 96.0,
            px: (1, 1),
            m,
            plan: Plan::default(),
            all: true,
            parts: vec![],
            slid: (0, 0),
            rest: None,
            over_it: vec![],
            painted: old,
            held: Held::Nothing,
            from: (0.0, 0.0),
            far: false,
            save: None,
            note: None,
            turned: 0.0,
            high: 0,
            before: None,
            over: false,
            desk: solve::Desk::new(win),
            trail: vec![],
            copied: Copied::default(),
            base: vec![],
            gfx,
        };
        a.frame();
        a.measure();
        APP.set(Some(a));
        let _ = ShowWindow(
            h,
            match (screen, quiet) {
                (_, true) => SW_SHOWNOACTIVATE,
                (true, _) => SW_SHOW,
                _ => SW_SHOWMAXIMIZED,
            },
        );
        let _ = with(|a| a.paint());
        if !quiet {
            util::foreground(h);
        }
        let mut m = MSG::default();
        'all: loop {
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                if m.message == WM_QUIT {
                    break 'all;
                }
                let key = matches!(m.message, WM_KEYDOWN | WM_SYSKEYDOWN) && m.wParam.0 as u16 != VK_PROCESSKEY.0;
                if key && with(|a| a.key(m.wParam.0 as u16)).unwrap_or(false) {
                    continue;
                }
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
            while let Some(e) = win::next() {
                if let Ev::Ask(w, id, what) = e {
                    with(|a| a.asked(w, id, what));
                }
            }
            let wait = with(|a| a.turn()).unwrap_or(None);
            if with(|a| a.over).unwrap_or(true) {
                break;
            }
            let ms = wait.map_or(u32::MAX, |w| w.as_millis() as u32);
            if ms > 0 {
                MsgWaitForMultipleObjectsEx(None, ms, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            }
        }
        uia::forget(win);
        with(|a| a.leave());
        APP.take();
        let _ = DestroyWindow(h);
        Ok(())
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let (x, y) = ((l.0 & 0xffff) as i16 as i32, (l.0 >> 16 & 0xffff) as i16 as i32);
        let done = LRESULT(0);
        let button = match m {
            WM_LBUTTONDOWN | WM_LBUTTONUP | WM_LBUTTONDBLCLK => 0,
            WM_MBUTTONDOWN | WM_MBUTTONUP | WM_MBUTTONDBLCLK => 1,
            _ => 2,
        };
        match m {
            WM_SIZE if w.0 as u32 != SIZE_MINIMIZED => {
                with(|a| {
                    a.measure();
                    a.paint();
                });
                done
            }
            WM_PAINT => {
                let _ = ValidateRect(Some(h), None);
                with(|a| {
                    a.all = true;
                    a.paint();
                });
                done
            }
            WM_ERASEBKGND => LRESULT(1),
            win::WAKE => done,
            WM_GETMINMAXINFO => {
                let s = GetDpiForWindow(h).max(96) as f32 / 96.0;
                // With the frame around it.
                (*(l.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: ((LEAST.0 + 20.0) * s) as i32, y: ((LEAST.1 + 44.0) * s) as i32 };
                done
            }
            WM_DPICHANGED => {
                let r = *(l.0 as *const RECT);
                with(|a| {
                    a.scale = (w.0 & 0xffff) as f32 / 96.0;
                    a.measure();
                });
                let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                done
            }
            WM_SETTINGCHANGE | WM_DWMCOLORIZATIONCOLORCHANGED => {
                with(|a| a.look());
                DefWindowProcW(h, m, w, l)
            }
            WM_ACTIVATE => {
                if w.0 & 0xffff != WA_INACTIVE as usize {
                    with(|a| a.refresh());
                }
                DefWindowProcW(h, m, w, l)
            }
            WM_MOUSEMOVE => {
                with(|a| a.moved(x, y));
                done
            }
            WM_MOUSELEAVE => {
                with(|a| a.point(None));
                done
            }
            WM_LBUTTONDOWN | WM_MBUTTONDOWN | WM_RBUTTONDOWN | WM_LBUTTONDBLCLK | WM_MBUTTONDBLCLK | WM_RBUTTONDBLCLK => {
                SetCapture(h);
                with(|a| a.down(button, m == WM_LBUTTONDBLCLK, x, y));
                done
            }
            WM_LBUTTONUP | WM_MBUTTONUP | WM_RBUTTONUP => {
                with(|a| a.up(x, y));
                let _ = ReleaseCapture();
                done
            }
            // Something else took the mouse: what was drawn until then stays.
            WM_CAPTURECHANGED if l.0 != h.0 as isize => {
                with(|a| a.finish());
                done
            }
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
                let mut p = POINT { x, y };
                let _ = ScreenToClient(h, &mut p);
                with(|a| a.wheel((w.0 >> 16) as i16 as f32 / 120.0, m == WM_MOUSEHWHEEL, p.x, p.y));
                done
            }
            WM_SETCURSOR if (l.0 & 0xffff) as u32 == HTCLIENT => {
                let mut p = POINT::default();
                let _ = GetCursorPos(&mut p);
                let _ = ScreenToClient(h, &mut p);
                let kind = with(|a| a.cursor(p.x, p.y)).unwrap_or(IDC_ARROW);
                if let Ok(c) = LoadCursorW(None, kind) {
                    SetCursor(Some(c));
                }
                LRESULT(1)
            }
            WM_CHAR => {
                with(|a| a.typed(w.0 as u16));
                done
            }
            WM_IME_STARTCOMPOSITION => {
                with(|a| a.place_ime());
                DefWindowProcW(h, m, w, l)
            }
            // A pen draws at once: no waiting for a long press, no flicks, no rings around it. (WM_TABLET_QUERYSYSTEMGESTURESTATUS)
            0x02CC => LRESULT(0x0001_0019),
            WM_CLOSE => {
                with(|a| a.over = true);
                done
            }
            WM_ENDSESSION if w.0 != 0 => {
                with(|a| a.leave());
                done
            }
            WM_GETOBJECT => uia::answer(h, w, l).unwrap_or_else(|| DefWindowProcW(h, m, w, l)),
            _ => DefWindowProcW(h, m, w, l),
        }
    }
}

/// Shift, Ctrl, Alt.
fn mods() -> (bool, bool, bool) {
    let on = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) } < 0;
    (on(VK_SHIFT), on(VK_CONTROL), on(VK_MENU))
}

impl App {
    // The window.

    /// The colours of the part that Windows draws.
    fn frame(&self) {
        let word = |c: [u8; 3]| c[0] as u32 | (c[1] as u32) << 8 | (c[2] as u32) << 16;
        let (c, t) = (self.m.pal.solid.bytes(), self.m.pal.text.bytes());
        unsafe {
            for (what, v) in [(DWMWA_USE_IMMERSIVE_DARK_MODE, self.m.pal.dark as u32), (DWMWA_CAPTION_COLOR, word(c)), (DWMWA_TEXT_COLOR, word(t))] {
                let _ = DwmSetWindowAttribute(hwnd(self.win), what, &v as *const _ as _, 4);
            }
        }
    }
    fn look(&mut self) {
        let pal = palette(&config());
        if pal != self.m.pal {
            self.m.pal = pal;
            self.frame();
            self.all = true;
        }
    }
    /// The panel in the bar may have chosen something else while this window was behind others.
    fn refresh(&mut self) {
        if self.m.back.is_none() && self.held == Held::Nothing {
            let o = options();
            if o != self.m.opt {
                if o.maths && !self.m.opt.maths {
                    self.ask_all();
                }
                self.m.opt = o;
                self.all = true;
            }
        }
    }
    fn size(&self) -> P {
        (self.px.0 as f32 / self.scale, self.px.1 as f32 / self.scale)
    }
    fn measure(&mut self) {
        let mut r = RECT::default();
        if unsafe { GetClientRect(hwnd(self.win), &mut r) }.is_err() {
            return;
        }
        self.px = (r.right.max(1) as u32, r.bottom.max(1) as u32);
        let _ = self.pane.fit(self.px.0, self.px.1);
        self.all = true;
    }
    /// This part of the window has changed.
    fn harm(&mut self, r: Rect) {
        self.parts.push(grow(r, 3.0));
    }
    /// The same for a part of the board.
    fn harm_board(&mut self, r: Rect) {
        let r = self.m.book.page().on_screen(r);
        self.harm(r);
    }
    /// The buttons show something else.
    fn harm_plan(&mut self) {
        let now = self.plan_now();
        let all: Vec<Rect> = self.plan.panels.iter().chain(&now.panels).copied().collect();
        self.plan = now;
        all.into_iter().for_each(|r| self.harm(grow(r, 2.0)));
        self.harm_tip();
    }
    fn plan_now(&self) -> Plan {
        let (w, h) = self.size();
        view::plan(&self.m, w, h)
    }
    fn harm_tip(&mut self) {
        let (w, h) = self.size();
        let shown = self.m.hot.or(self.m.focus);
        if let Some(r) = self.plan.spots.iter().find(|s| Some(s.act) == shown).map(|s| view::tip(&self.gfx.shared, s, w, h)) {
            self.harm(r);
        }
    }
    /// The panels and the name of a button, with their shadows.
    fn over_board(&self) -> Vec<Rect> {
        let (w, h) = self.size();
        let shown = self.m.hot.or(self.m.focus);
        let tip = self.plan.spots.iter().find(|s| Some(s.act) == shown).map(|s| view::tip(&self.gfx.shared, s, w, h));
        self.plan.panels.iter().copied().chain(tip).map(|r| grow(r, 6.0)).collect()
    }
    /// Move the board by so many pixels.
    fn pan(&mut self, d: (i32, i32)) {
        if d == (0, 0) {
            return;
        }
        let k = self.scale;
        let p = self.m.book.page_mut();
        let even = ((p.pan.0 * k).round(), (p.pan.1 * k).round());
        let off = (even.0 - p.pan.0 * k).abs().max((even.1 - p.pan.1 * k).abs());
        p.pan = ((even.0 + d.0 as f32) / k, (even.1 + d.1 as f32) / k);
        self.changed();
        if self.all || off > 0.02 || self.m.note.is_some() {
            // Between two pixels nothing would look the same, and a message stays where it is.
            self.all = true;
            return;
        }
        let by = (d.0 as f32 / k, d.1 as f32 / k);
        self.parts.iter_mut().for_each(|r| *r = r.offset(by.0, by.1));
        self.slid = (self.slid.0 + d.0, self.slid.1 + d.1);
        self.rest = Some(Instant::now() + REST);
    }
    fn paint(&mut self) {
        if unsafe { IsIconic(hwnd(self.win)) }.as_bool() {
            return;
        }
        let whole = rect(0.0, 0.0, self.px.0 as f32, self.px.1 as f32);
        let all = self.all || self.pane.fresh();
        if !all && self.parts.is_empty() && self.slid == (0, 0) {
            return;
        }
        let slid = std::mem::take(&mut self.slid);
        if all || slid != (0, 0) {
            self.plan = self.plan_now();
        }
        let over_it = self.over_board();
        if slid != (0, 0) && !all {
            let d = (slid.0 as f32 / self.scale, slid.1 as f32 / self.scale);
            self.parts.extend(uncovered(self.size(), d));
            self.parts.extend(self.over_it.iter().map(|r| r.offset(d.0, d.1)).chain(over_it.iter().copied()));
            self.pane.slide(slid);
        }
        self.over_it = over_it;
        // Whole pixels, or the seams would show.
        let k = self.scale;
        let parts = merged(std::mem::take(&mut self.parts));
        let px: Vec<Rect> = if all {
            vec![whole]
        } else {
            let cut = |v: f32, most: f32| v.clamp(0.0, most);
            let part = |r: Rect| between((cut((r.x * k).floor(), whole.w), cut((r.y * k).floor(), whole.h)), (cut((r.right() * k).ceil(), whole.w), cut((r.bottom() * k).ceil(), whole.h)));
            parts.into_iter().map(part).filter(|r| r.w > 0.0 && r.h > 0.0).collect()
        };
        self.painted = Instant::now();
        if all {
            self.rest = None;
        }
        self.all = false;
        if px.is_empty() {
            return;
        }
        let only: Vec<_> = px.iter().map(|r| (r.x as i32, r.y as i32, r.right() as i32, r.bottom() as i32)).collect();
        let (m, plan) = (&self.m, &self.plan);
        let r = self.pane.paint(k, if all { &[] } else { &only }, |p| {
            for r in &px {
                let r = r.scale(1.0 / k);
                p.clip(r);
                view::scene(p, m, plan, r);
                p.unclip();
            }
        });
        if r.is_err() {
            // The next time with a new device, if this one is gone.
            self.all = self.gfx.recover();
            return;
        }
        if all || uia::listening() {
            self.publish();
        }
    }
    /// For screen readers.
    fn publish(&self) {
        let mut o = POINT::default();
        let _ = unsafe { ClientToScreen(hwnd(self.win), &mut o) };
        let k = self.scale;
        let mut all: Vec<Shown> =
            self.plan.spots.iter().map(|s| Shown { name: s.label.clone(), role: Some(s.role), r: s.r.scale(k), text: None, secret: false, focused: self.m.focus == Some(s.act) }).collect();
        // Of what is on the board, words can be read.
        let pg = self.m.book.page();
        for t in &pg.things {
            if let Shape::Text { text: name, .. } | Shape::Graph { name, .. } = &t.item.shape {
                all.push(Shown { name: name.clone(), role: None, r: pg.on_screen(t.b).scale(k), text: None, secret: false, focused: false });
            }
        }
        if let Some(n) = &self.m.note {
            all.push(Shown { name: n.clone(), role: None, r: rect(0.0, 0.0, 1.0, 1.0), text: None, secret: false, focused: false });
        }
        uia::show(self.win, (o.x, o.y), tr("Whiteboard"), all);
    }
    fn asked(&mut self, w: isize, id: usize, what: Ask) {
        let Some(act) = self.plan.spots.get(id.wrapping_sub(1)).map(|s| s.act).filter(|_| w == self.win) else { return };
        match what {
            Ask::Press => self.act(act),
            Ask::Focus => self.focus(Some(act)),
            _ => {}
        }
    }
    /// Paint and save, if it is time to. Says when to come back at the latest.
    fn turn(&mut self) -> Option<Duration> {
        // First, as what comes of it has to be saved and painted.
        self.sums();
        let now = Instant::now();
        let mut wait: Option<Duration> = None;
        let mut until = |t: Instant| {
            let left = t.saturating_duration_since(now).max(Duration::from_millis(1));
            wait = Some(wait.map_or(left, |w| w.min(left)));
        };
        match self.note {
            Some(t) if now >= t => (self.note, self.m.note, self.all) = (None, None, true),
            Some(t) => until(t),
            None => {}
        }
        match self.save {
            Some(t) if now >= t && self.held == Held::Nothing => self.save_now(),
            // With a button held, the end of that comes first.
            Some(t) if now < t => until(t),
            _ => {}
        }
        match self.rest {
            Some(t) if now >= t => (self.rest, self.all) = (None, true),
            Some(t) => until(t),
            None => {}
        }
        if self.fade(now) {
            until(now + FRAME);
        }
        if self.m.edit.is_none() && self.held == Held::Nothing {
            self.desk.due.into_iter().for_each(&mut until);
        }
        if self.all || !self.parts.is_empty() || self.slid != (0, 0) {
            let next = self.painted + FRAME;
            if now >= next {
                self.paint();
            } else {
                until(next);
            }
        }
        wait
    }
    /// The light of the laser goes out, a little with every picture. Says whether there is any left.
    fn fade(&mut self, now: Instant) -> bool {
        if self.trail.is_empty() && self.m.laser.is_empty() {
            return false;
        }
        self.harm_laser();
        self.trail.retain(|t| now.saturating_duration_since(t.1) < LIGHT);
        self.m.laser = self.trail.iter().map(|t| (t.0, 1.0 - now.saturating_duration_since(t.1).as_secs_f32() / LIGHT.as_secs_f32())).collect();
        self.harm_laser();
        !self.trail.is_empty()
    }
    fn harm_laser(&mut self) {
        let page = self.m.book.page();
        let all = self.m.laser.iter().map(|l| l.0).chain(self.m.point).map(|q| page.to_screen(q)).map(|q| rect(q.0, q.1, 0.0, 0.0)).reduce(join);
        all.into_iter().for_each(|r| self.harm(grow(r, LASER)));
    }
    fn shine(&mut self, at: P) {
        self.harm_laser();
        self.m.point = Some(at);
        self.trail.push((at, Instant::now()));
        self.m.laser.push((at, 1.0));
        self.harm_laser();
    }
    fn say(&mut self, s: &str) {
        self.m.note = Some(s.into());
        self.note = Some(Instant::now() + Duration::from_millis(2600));
        self.all = true;
    }
    /// The board is not what it was when it was saved last.
    fn changed(&mut self) {
        self.desk.due = Some(Instant::now() + solve::PAUSE);
        if self.m.back.is_none() {
            self.save.get_or_insert(Instant::now() + PAUSE);
        }
    }
    fn save_now(&mut self) {
        self.save = None;
        if let Err(e) = store::write_atomic(&book_file(), self.m.book.write().as_bytes()) {
            self.save = Some(Instant::now() + AGAIN);
            self.say(&format!("{}: {e}", tr("The board could not be saved")));
        }
    }
    /// Before the end: nothing that was written may be lost.
    fn leave(&mut self) {
        self.finish();
        self.commit();
        if self.save.is_some() {
            self.save_now();
        }
    }

    // What can be done.

    fn act(&mut self, d: Do) {
        // The colour and the size of a text can change while it is written.
        if let (Some(e), Do::Ink(_) | Do::Width(_)) = (&mut self.m.edit, d) {
            match d {
                Do::Ink(n) => (e.ink, self.m.opt.ink) = (n, n),
                Do::Width(n) => {
                    self.m.opt.width = n;
                    e.width = self.m.opt.thick();
                }
                _ => {}
            }
            self.kept();
            self.all = true;
            return;
        }
        self.commit();
        if !self.m.able(d) {
            return;
        }
        let (w, h) = self.size();
        match d {
            Do::Tool(t) => {
                self.m.opt.tool = t;
                if t != Tool::Select {
                    self.choose(vec![]);
                }
                self.kept();
            }
            Do::Ink(n) => {
                self.m.opt.ink = n;
                self.restyle(|i| Item { ink: n, ..i.clone() });
                self.kept();
            }
            Do::Width(n) => {
                self.m.opt.width = n;
                let (thick, gfx) = (self.m.opt.thick(), self.gfx.clone());
                self.restyle(|i| {
                    let mut i = Item { width: thick, ..i.clone() };
                    if let Shape::Text { text, size, .. } = &mut i.shape {
                        *size = view::text_room(&gfx.shared, text, text_size(thick));
                    }
                    i
                });
                self.kept();
            }
            Do::Style(style) => {
                self.m.opt.style = style;
                self.restyle(|i| Item { style, ..i.clone() });
                self.kept();
            }
            Do::Fill => {
                self.m.opt.fill ^= true;
                let on = self.m.opt.fill;
                // A text with something behind it is a note. Lines have nothing in them.
                self.restyle(|i| Item { fill: on && !matches!(i.shape, Shape::Pen(_) | Shape::Marker(_) | Shape::Line(..) | Shape::Arrow(..) | Shape::Graph { .. }), ..i.clone() });
                self.kept();
            }
            Do::Neat => {
                self.m.opt.neat ^= true;
                self.kept();
            }
            Do::Steady => {
                self.m.opt.steady ^= true;
                self.kept();
            }
            Do::Maths => {
                self.m.opt.maths ^= true;
                if self.m.opt.maths {
                    self.ask_all();
                }
                self.kept();
            }
            Do::Paper => {
                let n = Paper::ALL.iter().position(|p| *p == self.m.opt.paper).unwrap_or(0);
                self.m.opt.paper = Paper::ALL[(n + 1) % Paper::ALL.len()];
                self.kept();
                self.all = true;
            }
            Do::Ground => {
                let n = Ground::ALL.iter().position(|p| *p == self.m.opt.ground).unwrap_or(0);
                self.m.opt.ground = Ground::ALL[(n + 1) % Ground::ALL.len()];
                self.kept();
                self.all = true;
            }
            Do::Undo | Do::Redo => {
                self.m.chosen.clear();
                let p = self.m.book.page_mut();
                if d == Do::Undo {
                    p.undo();
                } else {
                    p.redo();
                }
                self.page_changed();
            }
            Do::Clear => {
                self.m.chosen.clear();
                self.m.book.page_mut().clear();
                self.page_changed();
            }
            Do::Copy => self.copy(),
            Do::Cut => {
                self.copy();
                let gone = std::mem::take(&mut self.m.chosen);
                self.m.book.page_mut().remove(&gone);
                self.page_changed();
            }
            Do::Raise(up) => {
                self.m.chosen = self.m.book.page_mut().raise(&self.m.chosen, up);
                self.page_changed();
            }
            Do::Read => {
                let these = self.these(|i| matches!(i.shape, Shape::Pen(_) | Shape::Line(..)));
                self.desk.read(these);
            }
            Do::Mend => {
                let Some(r) = self.m.line().cloned() else { return };
                // As large as the writing, on a card below it.
                let z = self.m.book.page().zoom();
                let mut t = TextBox::new(r.text.as_deref().unwrap_or(""));
                t.place(usize::MAX, false);
                self.m.edit = Some(Edit { at: tidy((r.r.x + CARD, r.r.bottom() + CARD + 14.0 / z)), t, ink: 0, width: 4.0 / z, card: true, old: None, mend: Some(r.of) });
                self.m.chosen.clear();
                self.all = true;
                self.say(tr("Write what it should say, then press Enter"));
            }
            Do::Steps => {
                let sh = self.gfx.shared.clone();
                let page = self.m.book.page();
                let new = self.m.answer().and_then(|(i, s)| Some((i, sums::turned(&page.things[i].item, s, |s, size| view::text_room(&sh, s, size))?)));
                let Some((i, new)) = new else { return };
                let page = self.m.book.page_mut();
                page.mark();
                page.change(&[i], |_| new.clone());
                // The answers are still the same.
                self.m.looked = page.mark_of();
                self.page_changed();
            }
            Do::Save => self.export(),
            Do::Full => self.fill_screen(),
            Do::Leave => self.over = true,
            Do::Zoom(by) => self.zoom(2 * by, (w / 2.0, h / 2.0)),
            Do::Whole => {
                self.m.book.page_mut().fit((w, h), 80.0);
                self.page_changed();
            }
            Do::Turn(by) => {
                self.m.chosen.clear();
                if self.m.book.turn(by) {
                    self.page_changed();
                }
            }
            Do::New => {
                self.m.chosen.clear();
                self.m.book.insert();
                self.page_changed();
            }
            Do::Double => {
                let z = self.m.book.page().zoom();
                self.m.chosen = self.m.book.page_mut().double(&self.m.chosen, (18.0 / z, 18.0 / z));
                self.page_changed();
            }
            Do::Remove => {
                let gone = std::mem::take(&mut self.m.chosen);
                self.m.book.page_mut().remove(&gone);
                self.page_changed();
            }
        }
        self.harm_plan();
    }
    fn page_changed(&mut self) {
        self.all = true;
        self.changed();
    }
    /// The panel in the bar shows the same choices.
    fn kept(&mut self) {
        keep(&self.m.opt);
    }
    fn choose(&mut self, v: Vec<usize>) {
        if self.m.chosen != v {
            self.m.chosen = v;
            self.all = true;
        }
    }
    /// Give what is chosen another look, in one step.
    fn restyle(&mut self, f: impl Fn(&Item) -> Item) {
        if !self.m.chosen.is_empty() {
            let p = self.m.book.page_mut();
            p.mark();
            p.change(&self.m.chosen, f);
            self.page_changed();
        }
    }
    fn zoom(&mut self, by: i32, at: P) {
        if self.m.back.is_none() && by != 0 {
            let p = self.m.book.page_mut();
            p.zoom_to(p.level + by, at);
            self.page_changed();
        }
    }
    fn fill_screen(&mut self) {
        if self.m.back.is_some() {
            return;
        }
        unsafe {
            let h = hwnd(self.win);
            if let Some(p) = self.before.take() {
                SetWindowLongW(h, GWL_STYLE, (WS_OVERLAPPEDWINDOW | WS_VISIBLE).0 as i32);
                let _ = SetWindowPlacement(h, &p);
                let _ = SetWindowPos(h, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED);
            } else {
                let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
                let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
                if GetWindowPlacement(h, &mut p).is_err() || !GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut i).as_bool() {
                    return;
                }
                self.before = Some(p);
                SetWindowLongW(h, GWL_STYLE, (WS_POPUP | WS_VISIBLE).0 as i32);
                let r = i.rcMonitor;
                let _ = SetWindowPos(h, Some(HWND_TOP), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_FRAMECHANGED);
            }
        }
        self.m.full = self.before.is_some();
        // The messages about the new size came while nobody could listen.
        self.measure();
    }
    /// The page as a picture: all that is on it, or only these things.
    fn picture(&self, these: &[usize]) -> Result<Pixels> {
        if self.m.back.is_some() {
            let bgra = self.gfx.offscreen(self.px.0, self.px.1, self.scale, |p| view::sheet(p, self.m.book.page(), &self.m, p.area(), None))?;
            return Ok(Pixels { w: self.px.0, h: self.px.1, bgra });
        }
        let page = self.m.book.page();
        let mut only = Page::default();
        only.things = page.things.iter().enumerate().filter(|(i, _)| these.is_empty() || these.contains(i)).map(|t| t.1.clone()).collect();
        let b = grow(only.bounds().ok_or(Error::empty())?, 32.0);
        only.pan = (-b.x, -b.y);
        // Sharp, but never more than programs can open.
        let scale = (8000.0 / b.w.max(b.h)).min(2.0);
        let px = |v: f32| (v * scale).ceil().max(1.0) as u32;
        let (w, h) = (px(b.w), px(b.h));
        let bgra = self.gfx.offscreen(w, h, scale, |p| view::sheet(p, &only, &self.m, p.area(), None))?;
        Ok(Pixels { w, h, bgra })
    }
    /// What is chosen, of this kind.
    fn these(&self, f: impl Fn(&Item) -> bool) -> Vec<Arc<Thing>> {
        let page = self.m.book.page();
        self.m.chosen.iter().filter_map(|i| page.things.get(*i)).filter(|t| f(&t.item)).cloned().collect()
    }
    /// What was copied here, once more; or text from anywhere.
    fn paste(&mut self) {
        let (w, h) = self.size();
        if self.copied.count == clipboard::count() && !self.copied.things.is_empty() {
            let page = self.m.book.page_mut();
            self.copied.times += 1;
            let z = page.zoom();
            let aside = self.copied.times as f32 * 20.0 / z;
            let mut by = (aside, aside);
            if let Some(b) = self.copied.things.iter().map(|t| t.b).reduce(join) {
                if !meet(page.on_screen(b), rect(40.0, 40.0, w - 80.0, h - 80.0)) {
                    // Where it was is not to be seen now.
                    let c = page.to_board((w / 2.0, h / 2.0));
                    by = tidy((c.0 - b.cx() + aside, c.1 - b.cy() + aside));
                }
            }
            self.m.chosen = page.put(&self.copied.things, by);
            self.page_changed();
        } else if let Some(s) = clipboard::text(self.win) {
            let at = self.m.book.page().to_board((w * 0.3, h * 0.35));
            self.write_at(at, None, false);
            self.m.edit.iter_mut().for_each(|e| e.t.insert_lines(s.trim_end()));
        }
    }
    /// Text in place of the strokes that were read.
    fn typeset(&mut self, these: &[Arc<Thing>], text: String) {
        let page = self.m.book.page();
        let here = |t: &Arc<Thing>| these.iter().any(|o| Arc::ptr_eq(o, t));
        let all: Vec<&Arc<Thing>> = page.things.iter().filter(|t| here(t)).collect();
        let Some(b) = all.iter().map(|t| t.b).reduce(join).filter(|_| all.len() == these.len()) else { return };
        if text.is_empty() {
            return self.say(tr("No writing was found there"));
        }
        // As high as it was written.
        let rows = text.split('\n').count() as f32;
        let width = ((b.h / rows * 0.8 - text_size(0.0)) / 3.0).clamp(1.0, 60.0);
        let new = Item {
            ink: all[0].item.ink,
            width,
            fill: false,
            style: Style::Solid,
            shape: Shape::Text { at: tidy((b.x, b.y)), size: view::text_room(&self.gfx.shared, &text, text_size(width)), text },
            of: None,
        };
        let page = self.m.book.page_mut();
        page.mark();
        page.things.retain(|t| !here(t));
        page.things.push(Thing::new(new));
        self.m.chosen = vec![page.things.len() - 1];
        self.page_changed();
        self.harm_plan();
    }
    fn copy(&mut self) {
        let things = self.these(|_| true);
        let ok = self.picture(&self.m.chosen).is_ok_and(|p| clipboard::write(self.win, &Clip::Image(p)));
        self.copied = Copied { things, count: clipboard::count(), times: 0 };
        self.say(if ok { tr("Copied") } else { tr("That did not work") });
    }
    fn export(&mut self) {
        let folder = PathBuf::from(crate::views::capture::folder(&config()));
        let path = folder.join(format!("{}.png", smooth_core::clip::file_name(tr("Whiteboard"), util::local_now())));
        let made = self.picture(&[]).map_err(|e| e.message()).and_then(|p| {
            std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
            os::image::save_png(&path, &p).map_err(|e| e.message())
        });
        match made {
            Ok(()) => self.say(&format!("{}: {}", tr("Saved"), path.display())),
            Err(e) => self.say(&format!("{}: {e}", tr("That did not work"))),
        }
    }

    // Sums.

    /// Look for them on every page, also where there was an answer once.
    fn ask_all(&mut self) {
        self.m.book.pages.iter_mut().for_each(|p| (p.old, p.seen) = (false, Default::default()));
        self.desk.again();
    }
    /// Send what is new to be worked out, and put the answers that have come on the board.
    fn sums(&mut self) {
        let idle = self.held == Held::Nothing && self.m.edit.is_none();
        while let Some(d) = self.desk.done() {
            let d = match d {
                solve::Said::Sums(d) => d,
                solve::Said::Text(these, text) => {
                    if idle {
                        self.typeset(&these, text);
                    }
                    continue;
                }
            };
            let page = self.m.book.page_mut();
            if !d.fits(page) || !idle || !self.m.opt.maths {
                // Something else is there by now, and is looked at in its turn.
                self.desk.missed(page, d);
                continue;
            }
            let sh = self.gfx.shared.clone();
            let chosen: Vec<_> = self.m.chosen.iter().filter_map(|i| page.things.get(*i).cloned()).collect();
            let new = self.desk.write(page, &d, |s, size| view::text_room(&sh, s, size));
            self.m.looked = page.mark_of();
            (self.m.reads, self.m.sums) = (d.reads, d.sums);
            if new {
                self.m.chosen = page.things.iter().enumerate().filter(|(_, t)| chosen.iter().any(|c| Arc::ptr_eq(c, t))).map(|t| t.0).collect();
                self.all = true;
                if self.m.back.is_none() {
                    self.save.get_or_insert(Instant::now() + PAUSE);
                }
            } else if !self.m.chosen.is_empty() {
                self.harm_plan();
            }
        }
        // What is on a page when it is opened is looked at right away, or what is written next would count as old too.
        let opened = self.m.opt.maths && self.m.book.page().old;
        if idle && (opened || self.desk.due.is_some_and(|t| Instant::now() >= t)) {
            self.desk.due = self.desk.due.filter(|_| opened);
            if self.m.opt.maths {
                self.desk.ask(self.m.book.page_mut());
            }
        }
    }

    // Writing.

    fn write_at(&mut self, at: P, old: Option<usize>, card: bool) {
        let page = self.m.book.page();
        self.m.edit = Some(match old.and_then(|i| page.things.get(i)).map(|t| &t.item) {
            Some(Item { shape: Shape::Text { at, text, .. }, ink, width, fill, .. }) => Edit { at: *at, t: TextBox::new(text), ink: *ink, width: *width, card: *fill, old, mend: None },
            _ => Edit { at, t: TextBox::default(), ink: self.m.opt.ink, width: self.m.opt.thick(), card, old: None, mend: None },
        });
        self.m.chosen.clear();
        self.all = true;
    }
    /// What was written becomes a part of the board.
    fn commit(&mut self) {
        let Some(e) = self.m.edit.take() else { return };
        self.all = true;
        let text = e.t.text.trim_end().to_string();
        if let Some(of) = e.mend {
            let was = self.m.reads.iter().find(|r| r.of == of).and_then(|r| r.text.as_deref()).unwrap_or("");
            if !text.is_empty() && text != was {
                // It is asked anew, also where there was no answer before.
                self.m.book.page_mut().seen.retain(|s| *s != of);
                if self.desk.learn(of, text) {
                    self.say(tr("Remembered. Your writing will be read better from now on."));
                }
            }
            return;
        }
        let size = view::text_room(&self.gfx.shared, &text, e.size());
        let new = Item { ink: e.ink, width: e.width, fill: e.card, style: Style::Solid, shape: Shape::Text { at: e.at, text, size }, of: None };
        let page = self.m.book.page_mut();
        let empty = e.t.text.trim().is_empty();
        match e.old {
            Some(i) if page.things.get(i).is_some_and(|t| t.item == new) => return,
            Some(i) if empty => page.remove(&[i]),
            Some(i) => {
                page.mark();
                page.change(&[i], |_| new.clone());
            }
            None if empty => return,
            None => page.add(new),
        }
        self.changed();
    }
    /// A text is longer, shorter, or its caret elsewhere. `was`: the frame around it before.
    fn edited(&mut self, was: Option<Rect>) {
        let now = self.edit_frame();
        for r in [was, now].into_iter().flatten() {
            self.harm(r);
        }
    }
    fn edit_frame(&self) -> Option<Rect> {
        self.m.edit.as_ref().map(|e| view::edit_frame(&self.gfx.shared, self.m.book.page(), e))
    }
    fn typed(&mut self, u: u16) {
        if (0xD800..0xDC00).contains(&u) {
            self.high = u;
            return;
        }
        let pair = [std::mem::take(&mut self.high), u];
        let s = if (0xDC00..0xE000).contains(&u) { &pair[..] } else { &pair[1..] };
        let Some(Ok(c)) = char::decode_utf16(s.iter().copied()).next() else { return };
        let was = self.edit_frame();
        if let Some(e) = self.m.edit.as_mut().filter(|_| !c.is_control()) {
            e.t.insert_lines(&c.to_string());
            self.edited(was);
        }
    }
    /// The window of an input method belongs next to the caret.
    fn place_ime(&mut self) {
        let Some(e) = &self.m.edit else { return };
        let r = view::caret(&self.gfx.shared, self.m.book.page(), e).scale(self.scale);
        unsafe {
            let h = hwnd(self.win);
            let c = ImmGetContext(h);
            if !c.is_invalid() {
                let _ = ImmSetCompositionWindow(c, &COMPOSITIONFORM { dwStyle: CFS_POINT, ptCurrentPos: POINT { x: r.x as i32, y: r.y as i32 }, rcArea: Default::default() });
                let _ = ImmReleaseContext(h, c);
            }
        }
    }

    // The keyboard.

    fn focus(&mut self, d: Option<Do>) {
        self.harm_tip();
        self.m.focus = d;
        self.harm_plan();
    }
    /// Says whether it has done something with the key.
    fn key(&mut self, vk: u16) -> bool {
        let (shift, ctrl, alt) = mods();
        let vk = VIRTUAL_KEY(vk);
        if alt && !ctrl {
            return false;
        }
        // The right Alt key counts as both, and makes signs.
        if self.m.edit.is_some() {
            return self.edit_key(vk, shift, ctrl && !alt);
        }
        if ctrl && alt {
            return false;
        }
        let act = |a: &mut App, d: Do| {
            a.act(d);
            true
        };
        if ctrl {
            return match vk {
                VK_Z if shift => act(self, Do::Redo),
                VK_Z => act(self, Do::Undo),
                VK_Y => act(self, Do::Redo),
                VK_S => act(self, Do::Save),
                VK_C => act(self, Do::Copy),
                VK_N if self.m.back.is_none() => act(self, Do::New),
                VK_D => act(self, Do::Double),
                VK_0 | VK_NUMPAD0 if self.m.back.is_none() => act(self, Do::Whole),
                VK_OEM_PLUS | VK_ADD => act(self, Do::Zoom(1)),
                VK_OEM_MINUS | VK_SUBTRACT => act(self, Do::Zoom(-1)),
                VK_A => {
                    act(self, Do::Tool(Tool::Select));
                    self.choose((0..self.m.book.page().things.len()).collect());
                    true
                }
                VK_X => act(self, Do::Cut),
                VK_V => {
                    self.paste();
                    self.harm_plan();
                    true
                }
                _ => false,
            };
        }
        match vk {
            VK_ESCAPE => {
                if self.held != Held::Nothing {
                    self.drop_live();
                } else if self.m.focus.is_some() {
                    self.focus(None);
                } else if !self.m.chosen.is_empty() {
                    self.choose(vec![]);
                } else if self.m.back.is_some() {
                    self.over = true;
                } else if self.m.full {
                    self.act(Do::Full);
                }
                true
            }
            VK_TAB => {
                let all: Vec<Do> = self.plan.spots.iter().map(|s| s.act).filter(|d| self.m.able(*d)).collect();
                let n = all.len();
                let to = match self.m.focus.and_then(|f| all.iter().position(|d| *d == f)) {
                    Some(i) => (i + if shift { n - 1 } else { 1 }) % n,
                    None if shift => n - 1,
                    None => 0,
                };
                self.focus(all.get(to).copied());
                true
            }
            VK_RETURN | VK_SPACE if self.m.focus.is_some() => {
                let d = self.m.focus.unwrap();
                act(self, d)
            }
            VK_F11 if self.m.back.is_none() => act(self, Do::Full),
            VK_DELETE | VK_BACK => act(self, Do::Remove),
            VK_PRIOR => act(self, Do::Turn(-1)),
            VK_NEXT => act(self, Do::Turn(1)),
            VK_OEM_4 => act(self, Do::Width(self.m.opt.width.saturating_sub(1))),
            VK_OEM_6 => act(self, Do::Width((self.m.opt.width + 1).min(WIDTHS.len() as u8 - 1))),
            VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN => {
                let by = if shift { 10.0 } else { 1.0 };
                let d = match vk {
                    VK_LEFT => (-by, 0.0),
                    VK_RIGHT => (by, 0.0),
                    VK_UP => (0.0, -by),
                    _ => (0.0, by),
                };
                if !self.m.chosen.is_empty() {
                    self.restyle(|i| i.moved(d));
                } else if self.m.back.is_none() {
                    let step = |d: f32| (-d * 40.0 / by * self.scale).round() as i32;
                    self.pan((step(d.0), step(d.1)));
                }
                true
            }
            VIRTUAL_KEY(n @ 0x31..=0x38) => act(self, Do::Ink((n - 0x31) as u8)),
            VIRTUAL_KEY(n) => match Tool::ALL.into_iter().find(|t| t.key() as u16 == n && (self.m.back.is_none() || *t != Tool::Hand)) {
                Some(t) => act(self, Do::Tool(t)),
                None => false,
            },
        }
    }
    fn edit_key(&mut self, vk: VIRTUAL_KEY, shift: bool, ctrl: bool) -> bool {
        let was = self.edit_frame();
        let win = self.win;
        let Some(e) = &mut self.m.edit else { return false };
        let t = &mut e.t;
        // The ends of the line the caret is in.
        let start = t.caret - row_of(&t.text, t.caret).1;
        let end = start + t.text.chars().skip(start).take_while(|c| *c != '\n').count();
        match vk {
            VK_ESCAPE if e.mend.is_some() => {
                // Nothing was meant to be said.
                self.m.edit = None;
                self.all = true;
                return true;
            }
            VK_RETURN if e.mend.is_some() => {
                self.commit();
                return true;
            }
            VK_ESCAPE => {
                self.commit();
                return true;
            }
            VK_RETURN if ctrl => {
                self.commit();
                return true;
            }
            VK_RETURN => t.insert_lines("\n"),
            VK_TAB => t.insert_lines("\t"),
            VK_LEFT => t.go(if ctrl { Move::WordLeft } else { Move::Left }, shift),
            VK_RIGHT => t.go(if ctrl { Move::WordRight } else { Move::Right }, shift),
            VK_UP => t.place(beside(&t.text, t.caret, -1), shift),
            VK_DOWN => t.place(beside(&t.text, t.caret, 1), shift),
            VK_HOME => t.place(if ctrl { 0 } else { start }, shift),
            VK_END => t.place(if ctrl { usize::MAX } else { end }, shift),
            VK_BACK => t.delete(if ctrl { Move::WordLeft } else { Move::Left }),
            VK_DELETE => t.delete(if ctrl { Move::WordRight } else { Move::Right }),
            VK_A if ctrl => t.select_all(),
            VK_C | VK_X if ctrl => {
                let s = t.selected();
                if !s.is_empty() {
                    clipboard::write(win, &Clip::Text(s.replace('\n', "\r\n")));
                    if vk == VK_X {
                        t.delete(Move::Left);
                    }
                }
            }
            VK_V if ctrl => {
                if let Some(s) = clipboard::text(win) {
                    t.insert_lines(s.trim_end_matches(['\r', '\n']));
                }
            }
            _ => return ctrl,
        }
        self.edited(was);
        true
    }

    // The mouse, and pens, which Windows turns into one.

    fn point(&mut self, hot: Option<Do>) {
        if self.m.hot != hot {
            self.harm_tip();
            self.m.hot = hot;
            self.harm_plan();
        }
    }
    fn cursor(&self, x: i32, y: i32) -> PCWSTR {
        let (x, y) = (x as f32 / self.scale, y as f32 / self.scale);
        if self.held == Held::Nothing && self.plan.covers(x, y) {
            return IDC_ARROW;
        }
        if matches!(self.held, Held::Pan(_)) {
            return IDC_SIZEALL;
        }
        match self.m.opt.tool {
            Tool::Hand => IDC_SIZEALL,
            Tool::Text => IDC_IBEAM,
            Tool::Select => {
                let held = if let Held::Size(g, ..) = self.held { Some(g) } else { self.grip(x, y) };
                if let Some(g) = held {
                    return match g {
                        (0, _) => IDC_SIZENS,
                        (_, 0) => IDC_SIZEWE,
                        (a, b) if a == b => IDC_SIZENWSE,
                        _ => IDC_SIZENESW,
                    };
                }
                if self.m.frame().is_some_and(|f| f.contains(x, y)) {
                    IDC_SIZEALL
                } else {
                    IDC_ARROW
                }
            }
            _ => IDC_CROSS,
        }
    }
    /// Which edge or corner of the frame is there.
    fn grip(&self, x: f32, y: f32) -> Option<(i8, i8)> {
        self.m.grips().into_iter().rev().find(|g| grow(g.1, 4.0).contains(x, y)).map(|g| g.0)
    }
    /// How far from a thing a click still counts, on the board.
    fn reach(&self) -> f32 {
        5.0 / self.m.book.page().zoom()
    }
    fn down(&mut self, button: u8, twice: bool, px: i32, py: i32) {
        if self.held != Held::Nothing {
            // A second button while the first is held changes nothing.
            return;
        }
        let at = (px as f32 / self.scale, py as f32 / self.scale);
        (self.from, self.far) = (at, false);
        if self.m.focus.is_some() {
            self.focus(None);
        }
        if let Some(d) = self.plan.spot(at.0, at.1).map(|s| s.act) {
            if button == 0 {
                self.held = Held::Spot(d);
            }
            return;
        }
        if self.plan.covers(at.0, at.1) {
            return;
        }
        let board = self.m.back.is_none();
        let space = unsafe { GetKeyState(VK_SPACE.0 as i32) } < 0 && self.m.edit.is_none();
        if button == 1 || button == 0 && (space || self.m.opt.tool == Tool::Hand) {
            if board {
                self.held = Held::Pan(at);
            }
            return;
        }
        if let Some(f) = self.edit_frame() {
            if button == 0 && f.contains(at.0, at.1) {
                if twice {
                    self.m.edit.iter_mut().for_each(|e| e.t.select_all());
                } else {
                    self.caret_to(at, mods().0);
                    self.held = Held::Text;
                }
                self.edited(None);
                return;
            }
            self.commit();
            if matches!(self.m.opt.tool, Tool::Text | Tool::Note) {
                return;
            }
        }
        let p = self.m.book.page().to_board(at);
        if button == 2 || self.m.opt.tool == Tool::Eraser {
            self.held = Held::Erase(p, false);
            self.choose(vec![]);
            self.rub(at);
            self.erase(p);
            return;
        }
        let reach = self.reach();
        match self.m.opt.tool {
            Tool::Select => {
                let page = self.m.book.page();
                if let (Some(g), Some(b)) = (self.grip(at.0, at.1), self.m.chosen.iter().filter_map(|i| page.things.get(*i)).map(|t| t.b).reduce(join)) {
                    self.base = self.m.chosen.iter().filter_map(|i| Some((*i, page.things.get(*i)?.item.clone()))).collect();
                    self.held = Held::Size(g, b, false);
                    return;
                }
                let hit = self.m.book.page().hit(p, reach);
                let text = hit.filter(|i| matches!(self.m.book.page().things[*i].item.shape, Shape::Text { .. }));
                if let (true, Some(i)) = (twice, text) {
                    return self.write_at(p, Some(i), false);
                }
                let shift = mods().0;
                match hit {
                    Some(i) if shift => {
                        let mut v = self.m.chosen.clone();
                        if v.contains(&i) {
                            v.retain(|x| *x != i);
                        } else {
                            v.push(i);
                        }
                        return self.choose(v);
                    }
                    Some(i) if !self.m.chosen.contains(&i) => self.choose(vec![i]),
                    None if !self.m.frame().is_some_and(|f| f.contains(at.0, at.1)) => {
                        self.choose(vec![]);
                        self.held = Held::Band(p);
                        return;
                    }
                    _ => {}
                }
                self.held = Held::Move(p, false);
            }
            Tool::Text => {
                let old = self.m.book.page().hit(p, reach).filter(|i| matches!(self.m.book.page().things[*i].item.shape, Shape::Text { .. }));
                // The first line stands where the click was.
                let up = text_size(self.m.opt.thick()) * 0.65;
                self.write_at((p.0, p.1 - up), old, false);
            }
            Tool::Note => {
                let old = self.m.book.page().hit(p, reach).filter(|i| matches!(self.m.book.page().things[*i].item, Item { shape: Shape::Text { .. }, fill: true, .. }));
                self.write_at(p, old, true);
            }
            Tool::Laser => {
                self.held = Held::Laser;
                self.trail.clear();
                self.shine(p);
            }
            t => {
                let o = &self.m.opt;
                let p = tidy(p);
                let shape = match t {
                    Tool::Marker => Shape::Marker(vec![p]),
                    Tool::Line => Shape::Line(p, p),
                    Tool::Arrow => Shape::Arrow(p, p),
                    Tool::Box => Shape::Box(p, p),
                    Tool::Ellipse => Shape::Ellipse(p, p),
                    Tool::Triangle => Shape::Triangle(p, p),
                    Tool::Diamond => Shape::Diamond(p, p),
                    _ => Shape::Pen(vec![p]),
                };
                self.held = if matches!(shape, Shape::Pen(_) | Shape::Marker(_)) { Held::Draw(p) } else { Held::Shape(p) };
                let i = Item { ink: o.ink, width: o.thick(), fill: o.fill && t.closed(), style: o.style, shape, of: None };
                self.harm_board(i.bounds());
                self.m.live = Some(i);
            }
        }
    }
    fn caret_to(&mut self, at: P, select: bool) {
        let page = self.m.book.page();
        if let Some(e) = &mut self.m.edit {
            let from = page.to_screen(e.at);
            let to = view::under(&self.gfx.shared, &e.t.text, at.0 - from.0, at.1 - from.1, e.size() * page.zoom());
            e.t.place(to, select);
        }
    }
    fn rub(&mut self, at: P) {
        for p in [self.m.rub, Some(at)].into_iter().flatten() {
            self.harm(grow(rect(p.0, p.1, 0.0, 0.0), RUB + 1.0));
        }
        self.m.rub = Some(at);
    }
    fn erase(&mut self, to: P) {
        let Held::Erase(from, some) = self.held else { return };
        let page = self.m.book.page_mut();
        let gone = page.erase(from, to, RUB / page.zoom(), !some);
        self.held = Held::Erase(to, some || gone.is_some());
        if let Some(r) = gone {
            self.harm_board(r);
            self.harm_plan();
            self.changed();
        }
    }
    fn moved(&mut self, px: i32, py: i32) {
        let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd(self.win), dwHoverTime: 0 };
        let _ = unsafe { TrackMouseEvent(&mut t) };
        let at = (px as f32 / self.scale, py as f32 / self.scale);
        self.far |= (at.0 - self.from.0).hypot(at.1 - self.from.1) > SLOP;
        let p = self.m.book.page().to_board(at);
        let zoom = self.m.book.page().zoom();
        match self.held {
            Held::Nothing => {
                let hot = self.plan.spot(at.0, at.1).map(|s| s.act);
                self.point(hot);
            }
            Held::Spot(_) => {}
            Held::Draw(last) => {
                // A steady hand follows the pointer a little behind.
                let k = if self.m.opt.steady { 0.4 } else { 1.0 };
                let next = (last.0 + (p.0 - last.0) * k, last.1 + (p.1 - last.1) * k);
                self.held = Held::Draw(next);
                self.extend(next, 1.2 / zoom);
            }
            Held::Shape(from) => {
                let straight_on = mods().0;
                let Some(i) = &mut self.m.live else { return };
                let was = i.bounds();
                match &mut i.shape {
                    Shape::Line(_, b) | Shape::Arrow(_, b) => *b = tidy(if straight_on { straight(from, p) } else { p }),
                    Shape::Box(_, b) | Shape::Ellipse(_, b) | Shape::Triangle(_, b) | Shape::Diamond(_, b) => *b = tidy(if straight_on { even(from, p) } else { p }),
                    _ => {}
                }
                let now = i.bounds();
                self.harm_board(join(was, now));
            }
            Held::Erase(..) => {
                self.rub(at);
                self.erase(p);
            }
            Held::Pan(last) => {
                let px = |d: f32| (d * self.scale).round() as i32;
                self.pan((px(at.0 - last.0), px(at.1 - last.1)));
                self.held = Held::Pan(at);
            }
            Held::Band(from) => {
                let old = self.m.band;
                let b = between(from, p);
                self.m.band = Some(b);
                self.harm_board(old.map_or(b, |o| join(o, b)));
            }
            Held::Move(last, some) => {
                if !self.far {
                    return;
                }
                let by = (p.0 - last.0, p.1 - last.1);
                let g = self.m.book.page_mut();
                if !some {
                    g.mark();
                }
                g.change(&self.m.chosen, |i| i.moved(by));
                self.held = Held::Move(p, true);
                // The buttons next to it come along.
                let was = self.plan.panels.last().copied();
                let frames = |a: &App| a.m.frame().map(|f| grow(f, 8.0));
                let now = frames(self);
                let d = (by.0 * zoom, by.1 * zoom);
                for r in [was, now, now.map(|r| r.offset(-d.0, -d.1))].into_iter().flatten() {
                    self.harm(r);
                }
                self.harm_plan();
                self.changed();
            }
            Held::Laser => self.shine(p),
            Held::Size(g, from, some) => {
                if !self.far {
                    return;
                }
                let start = self.m.book.page().to_board(self.from);
                let to = pulled(from, g, (p.0 - start.0, p.1 - start.1), mods().0 || self.m.stiff(), 8.0 / zoom);
                let new = self.base.iter().map(|(n, i)| (*n, i.scaled(from, to))).collect();
                let page = self.m.book.page_mut();
                if !some {
                    page.mark();
                }
                let frame = |a: &App| a.m.frame().map(|f| grow(f, 8.0));
                let was = frame(self);
                self.m.book.page_mut().set(new);
                self.held = Held::Size(g, from, true);
                for r in [was, frame(self)].into_iter().flatten() {
                    self.harm(r);
                }
                self.harm_plan();
                self.changed();
            }
            Held::Text => {
                self.caret_to(at, true);
                self.edited(None);
            }
        }
    }
    /// The next point of the line that is drawn, unless it is hardly any further.
    fn extend(&mut self, to: P, least: f32) {
        let Some(i) = &mut self.m.live else { return };
        let thick = i.thick() + 2.0 * i.halo();
        let whole = matches!(i.style, Style::Dashed | Style::Dotted);
        let (Shape::Pen(v) | Shape::Marker(v)) = &mut i.shape else { return };
        let to = tidy(to);
        let last = v[v.len() - 1];
        if (to.0 - last.0).hypot(to.1 - last.1) < least {
            return;
        }
        v.push(to);
        // The bend before the new point changes with it.
        let end = v[v.len().saturating_sub(if whole { 12 } else { 4 })..].iter().map(|p| rect(p.0, p.1, 0.0, 0.0)).reduce(join);
        end.into_iter().for_each(|r| self.harm_board(grow(r, thick / 2.0)));
    }
    fn up(&mut self, px: i32, py: i32) {
        let at = (px as f32 / self.scale, py as f32 / self.scale);
        match self.held {
            Held::Spot(d) => {
                self.held = Held::Nothing;
                if self.plan.spot(at.0, at.1).is_some_and(|s| s.act == d) {
                    self.act(d);
                }
            }
            Held::Draw(_) if self.far => {
                // The steadied hand catches up.
                let p = self.m.book.page().to_board(at);
                self.extend(p, 0.0);
            }
            _ => {}
        }
        self.finish();
        // Whatever lies under the pointer now.
        self.moved(px, py);
    }
    /// Let go of whatever is held, and keep what came of it.
    fn finish(&mut self) {
        let held = std::mem::replace(&mut self.held, Held::Nothing);
        if let Some(p) = self.m.rub.take() {
            self.harm(grow(rect(p.0, p.1, 0.0, 0.0), RUB + 1.0));
        }
        if let (Held::Band(_), Some(b)) = (held, self.m.band.take()) {
            self.harm_board(b);
            let v = self.m.book.page().within(b);
            self.choose(v);
        }
        if self.m.point.is_some() {
            self.harm_laser();
            self.m.point = None;
        }
        self.base.clear();
        if let Held::Size(_, _, true) = held {
            // Letters are a little wider or narrower when they are larger, so texts are measured again.
            let gfx = self.gfx.clone();
            self.m.book.page_mut().change(&self.m.chosen, |i| {
                let mut i = i.clone();
                if let Shape::Text { text, size, .. } = &mut i.shape {
                    *size = view::text_room(&gfx.shared, text, text_size(i.width));
                }
                i
            });
            self.all = true;
        }
        let Some(mut i) = self.m.live.take() else { return };
        self.harm_board(i.bounds());
        match (&i.shape, held) {
            // A click does not make a shape.
            (_, Held::Shape(_)) if !self.far => return,
            (Shape::Pen(v), _) if self.m.opt.neat => {
                if let Some(s) = recognise(v) {
                    i.shape = s;
                    self.harm_board(i.bounds());
                }
            }
            _ => {}
        }
        // Fewer points look the same, and are sooner painted, read and saved.
        let zoom = self.m.book.page().zoom();
        if let Shape::Pen(v) | Shape::Marker(v) = &mut i.shape {
            *v = slim(v, zoom);
        }
        self.m.book.page_mut().add(i);
        self.harm_plan();
        self.changed();
    }
    /// Esc: as if it had never been begun.
    fn drop_live(&mut self) {
        (self.m.live, self.m.band, self.m.rub, self.m.point, self.held) = (None, None, None, None, Held::Nothing);
        self.all = true;
    }
    fn wheel(&mut self, by: f32, sideways: bool, px: i32, py: i32) {
        let (shift, ctrl, _) = mods();
        if self.m.back.is_some() || !matches!(self.held, Held::Nothing) {
            return;
        }
        if ctrl {
            self.turned += by * 2.0;
            let steps = self.turned.trunc();
            self.turned -= steps;
            return self.zoom(steps as i32, (px as f32 / self.scale, py as f32 / self.scale));
        }
        let far = (by * 90.0 * self.scale).round() as i32;
        self.pan(if sideways {
            (-far, 0)
        } else if shift {
            (far, 0)
        } else {
            (0, far)
        });
    }
}

/// The window as a picture, with things in it that nobody has drawn.
pub fn picture(gfx: &Rc<Gfx>, pal: Palette, what: &str, scale: f32) -> Option<(u32, u32, Vec<u8>)> {
    if !["", "dark", "green", "chosen", "text", "screen", "tip", "note", "small", "maths", "graphs", "more"].contains(&what) {
        return None;
    }
    let m = view::example(&gfx.shared, pal, what);
    let (w, h) = if what == "small" { (LEAST.0, 640.0) } else { (1200.0, 720.0) };
    let (pw, ph) = ((w * scale) as u32, (h * scale) as u32);
    let plan = view::plan(&m, w, h);
    let bgra = gfx.offscreen(pw, ph, scale, |p| view::scene(p, &m, &plan, p.area())).ok()?;
    Some((pw, ph, bgra))
}

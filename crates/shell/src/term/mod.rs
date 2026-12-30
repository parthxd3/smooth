//! Connections to other computers and devices: SSH, SFTP, FTP, Telnet, serial ports, and the programs of this one that
//! live in a console. An ordinary window in a process of its own, so that neither can take the other down.
mod model;
mod view;
pub use view::glyph;

use crate::ui::Role;
use crate::uia::{self, Ask, Shown};
use crate::win::{self, Ev};
use model::*;
use smooth_compose::{Gfx, Grid, Pane};
use smooth_core::color::{rgb, Color, Palette};
use smooth_core::config::{Config, Theme};
use smooth_core::edit::Move;
use smooth_core::hosts::{self, Host, Hosts, Way};
use smooth_core::i18n::{self, tr};
use smooth_core::sftp::{join, parent, Entry};
use smooth_core::telnet::Telnet;
use smooth_core::terminal::{self as vt, Key, Mods, Mouse, Plain, Push};
use smooth_core::{rect, store, Rect};
use smooth_platform::clipboard::{self, Clip};
use smooth_platform::remote::{self, Heard};
use smooth_platform::transfer::{self, Cmd, Told};
use smooth_platform::util::{self, hwnd, id as handle};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Stdio;
use std::rc::Rc;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use view::{Board, Plan, Spot};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{CREATE_NEW_PROCESS_GROUP, DETACHED_PROCESS};
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::Ime::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{DragAcceptFiles, DragFinish, FileOpenDialog, IFileOpenDialog, FILEOPENDIALOGOPTIONS, FOS_ALLOWMULTISELECT, FOS_FORCEFILESYSTEM, HDROP, SIGDN_FILESYSPATH};
use windows::Win32::UI::WindowsAndMessaging::*;

const CLASS: PCWSTR = w!("SmoothConnections");
const FILE: &str = "connections.json";
/// How long to wait between two pictures. More of them nobody sees.
const FRAME: Duration = Duration::from_millis(14);
/// How long what came in may be worked on before something is shown again.
const SLICE: Duration = Duration::from_millis(8);
/// How much may wait to be worked on before whoever sends it has to wait.
const FULL: usize = 1 << 20;

enum Msg {
    Heard(u64, Heard),
    Told(u64, Told),
    Ports(Vec<(String, String)>),
    Key(String),
    Upload(Vec<PathBuf>),
}
#[derive(Default)]
struct Queue {
    all: VecDeque<Msg>,
    bytes: usize,
    called: bool,
}
/// What the other threads have to say.
struct Link {
    q: Mutex<Queue>,
    room: Condvar,
    win: AtomicIsize,
    ui: std::thread::ThreadId,
}
impl Link {
    fn push(&self, m: Msg) {
        let size = if let Msg::Heard(_, Heard::Text(b)) = &m { b.len() } else { 0 };
        let mut q = self.q.lock().unwrap();
        while size > 0 && q.bytes > FULL && std::thread::current().id() != self.ui {
            q = self.room.wait(q).unwrap();
        }
        q.bytes += size;
        q.all.push_back(m);
        if !std::mem::replace(&mut q.called, true) {
            let _ = unsafe { PostMessageW(Some(hwnd(self.win.load(Ordering::Acquire))), win::WAKE, WPARAM(0), LPARAM(0)) };
        }
    }
    fn next(&self) -> Option<Msg> {
        let mut q = self.q.lock().unwrap();
        let m = q.all.pop_front();
        match &m {
            Some(Msg::Heard(_, Heard::Text(b))) => {
                q.bytes -= b.len();
                self.room.notify_all();
            }
            None => q.called = false,
            _ => {}
        }
        m
    }
}

/// What the pressed button of the mouse is busy with.
#[derive(Clone, PartialEq)]
enum Held {
    Nothing,
    Spot(Box<Do>),
    Field(Field),
    /// Choosing text.
    Text,
    /// The program in the terminal hears of it.
    Mouse(u8),
    /// The bar at the side of the terminal, held this far below its upper end.
    Thumb(f32),
}

struct App {
    win: isize,
    gfx: Rc<Gfx>,
    pane: Pane,
    scale: f32,
    /// The size of the window in pixels.
    px: (u32, u32),
    m: Model,
    link: Arc<Link>,
    grid: Grid,
    plan: Plan,
    spots: Vec<Spot>,
    tall: [f32; 3],
    /// The lines of the terminal as they were painted.
    rows: Vec<Row>,
    /// Everything has to be painted, or perhaps only some lines.
    dirty: bool,
    stale: bool,
    painted: Instant,
    held: Held,
    /// When and where the last click was, and how many there were in a row.
    clicks: (Instant, i32, i32, u32),
    next: u64,
    high: u16,
    note: Option<Instant>,
    /// What was answered, if this program was only started to ask.
    answer: Option<String>,
    over: bool,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}
fn with<T>(f: impl FnOnce(&mut App) -> T) -> Option<T> {
    APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}

/// The look somebody has chosen for the shell, for this window too.
fn palette() -> Palette {
    let cfg = Config::load(&util::data_dir().join("config.toml"));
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
fn file() -> PathBuf {
    util::data_dir().join(FILE)
}
/// Start this window, from the shell. It lives on when the shell is updated or closed.
pub fn open(what: &str) {
    let Ok(me) = std::env::current_exe() else { return };
    let mut c = std::process::Command::new(me);
    c.arg("--terminal").args(Some(what).filter(|w| !w.is_empty()));
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    if let Some(home) = std::env::var_os("USERPROFILE").filter(|p| std::path::Path::new(p).is_dir()) {
        c.current_dir(home);
    }
    if let Err(e) = c.creation_flags(CREATE_NEW_PROCESS_GROUP.0 | DETACHED_PROCESS.0).spawn() {
        eprintln!("connections: {e}");
    }
}
/// The connections somebody has saved, for the search of the shell.
pub fn saved() -> Vec<Host> {
    store::load::<Hosts>(&file()).hosts
}
fn shells() -> Vec<Host> {
    let local = |name: &str, run: &str| Host { name: name.into(), way: Way::Local, run: run.into(), ..Default::default() };
    let there = |p: &str| std::path::Path::new(p).is_file();
    let root = std::env::var("SystemRoot").unwrap_or(r"C:\Windows".into());
    let mut v = vec![];
    let new = std::env::var("ProgramFiles").map(|p| format!(r"{p}\PowerShell\7\pwsh.exe")).unwrap_or_default();
    if there(&new) {
        v.push(local("PowerShell 7", &format!("\"{new}\" -NoLogo")));
    }
    v.push(local("PowerShell", &format!(r"{root}\System32\WindowsPowerShell\v1.0\powershell.exe -NoLogo")));
    v.push(local("Command Prompt", &format!(r"{root}\System32\cmd.exe")));
    // Only if Linux is really there: without it the program just explains how to get it.
    let linux = !util::reg_keys(windows::Win32::System::Registry::HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Lxss").is_empty();
    if linux && there(&format!(r"{root}\System32\wsl.exe")) {
        v.push(local("Linux", &format!(r"{root}\System32\wsl.exe ~")));
    }
    let git = std::env::var("ProgramFiles").map(|p| format!(r"{p}\Git\bin\bash.exe")).unwrap_or_default();
    if there(&git) {
        v.push(local("Git Bash", &format!("\"{git}\" -i -l")));
    }
    v
}

/// Open the window, with a connection if one is named: one of the saved ones, or a line such as `ssh user@host`.
pub fn run(what: &str) -> Result<()> {
    start(|a| {
        a.m.hosts = store::load(&file());
        a.m.size = if a.m.hosts.size == 0.0 { 14.0 } else { a.m.hosts.size.clamp(8.0, 40.0) };
        a.m.shells = shells();
        a.imports();
        a.look_for_ports();
        let name = what.trim();
        match a.m.hosts.hosts.iter().find(|h| !name.is_empty() && h.title() == name).cloned().or_else(|| hosts::read(name)) {
            Some(h) => a.connect(h),
            None => a.act(Do::New),
        }
    })?;
    Ok(())
}
/// Ask for a password, or whether a computer is known, on behalf of `ssh`. The answer goes to whoever started this.
pub fn ask(prompt: &str) -> Result<bool> {
    let sure = std::env::var("SSH_ASKPASS_PROMPT").is_ok_and(|p| p == "confirm") || prompt.contains("(yes/no");
    let answer = start(|a| {
        a.m.asking = true;
        a.m.question = Some(Question {
            title: if sure { tr("Trust this computer?") } else { tr("Password") }.into(),
            text: prompt.trim().trim_end_matches(':').into(),
            field: (!sure).then(Default::default),
            secret: true,
            yes: if sure { tr("Connect") } else { tr("Continue") }.into(),
            no: tr("Cancel").into(),
            bad: false,
            then: Then::Answer,
        });
        a.m.focus = (!sure).then_some(Do::Field(Field::Answer));
    })?;
    if let Some(s) = &answer {
        let mut out = std::io::stdout();
        let _ = writeln!(out, "{}", if sure { "yes" } else { s });
        let _ = out.flush();
    }
    Ok(answer.is_some())
}

fn start(prepare: impl FnOnce(&mut App)) -> Result<Option<String>> {
    unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED)?;
        let _queue = CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })?;
        let pal = palette();
        let gfx = Gfx::new()?;
        gfx.shared.set_locale(i18n::tag());
        let hi = GetModuleHandleW(None)?;
        let icon = LoadIconW(Some(hi.into()), PCWSTR(1 as _)).unwrap_or_default();
        let wc = WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: CLASS, hIcon: icon, hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() };
        if RegisterClassW(&wc) == 0 {
            return Err(Error::from_thread());
        }
        let h = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP & WINDOW_EX_STYLE(0),
            CLASS,
            &HSTRING::from(tr("Connections")),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1100,
            720,
            None,
            None,
            Some(hi.into()),
            None,
        )?;
        let win = handle(h);
        let scale = GetDpiForWindow(h) as f32 / 96.0;
        let link = Arc::new(Link { q: Default::default(), room: Condvar::new(), win: AtomicIsize::new(win), ui: std::thread::current().id() });
        let pane = gfx.pane(win, (1, 1))?;
        let grid = gfx.shared.grid(14.0, scale)?;
        let old = Instant::now().checked_sub(Duration::from_secs(1)).unwrap_or_else(Instant::now);
        let mut a = App {
            win,
            pane,
            scale,
            px: (1, 1),
            m: Model::new(pal),
            link,
            grid,
            plan: Plan { side: Rect::default(), strip: Rect::default(), content: Rect::default() },
            spots: vec![],
            tall: [0.0; 3],
            rows: vec![],
            dirty: true,
            stale: false,
            painted: old,
            held: Held::Nothing,
            clicks: (old, 0, 0, 0),
            next: 1,
            high: 0,
            note: None,
            answer: None,
            over: false,
            gfx,
        };
        a.frame();
        // The size comes first: a program in a terminal asks for it at once.
        let mut r = RECT::default();
        let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut r as *mut _ as _), Default::default());
        let work = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
        let (w, tall) = ((1120.0 * scale).min(work.0 * 0.9), (720.0 * scale).min(work.1 * 0.9));
        let _ = SetWindowPos(h, None, r.left + ((work.0 - w) / 2.0) as i32, r.top + ((work.1 - tall) / 2.0) as i32, w as i32, tall as i32, SWP_NOZORDER | SWP_NOACTIVATE);
        a.measure();
        prepare(&mut a);
        if a.m.asking {
            a.shrink();
        } else {
            DragAcceptFiles(h, true);
        }
        APP.set(Some(a));
        let _ = with(|a| a.paint());
        // Tests must not take the keyboard away from whoever is working here.
        let quiet = std::env::var_os("SMOOTH_TEST").is_some();
        let _ = ShowWindow(h, if quiet { SW_SHOWNOACTIVATE } else { SW_SHOWNORMAL });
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
            let ms = wait.map_or(INFINITE, |w| w.as_millis() as u32);
            if ms > 0 {
                MsgWaitForMultipleObjectsEx(None, ms, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            }
        }
        uia::forget(win);
        // The connections end with it.
        let a = APP.take();
        let _ = DestroyWindow(h);
        Ok(a.and_then(|a| a.answer))
    }
}
const INFINITE: u32 = u32::MAX;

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
                    a.dirty = true;
                    a.paint();
                });
                done
            }
            WM_ERASEBKGND => LRESULT(1),
            // While somebody moves the window, only this is called.
            win::WAKE => {
                with(|a| a.turn());
                done
            }
            WM_GETMINMAXINFO => {
                let s = GetDpiForWindow(h).max(96) as f32 / 96.0;
                (*(l.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: (420.0 * s) as i32, y: (220.0 * s) as i32 };
                done
            }
            WM_DPICHANGED => {
                let r = *(l.0 as *const RECT);
                with(|a| a.rescale((w.0 & 0xffff) as f32 / 96.0));
                let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                done
            }
            WM_SETTINGCHANGE | WM_DWMCOLORIZATIONCOLORCHANGED => {
                with(|a| a.look());
                DefWindowProcW(h, m, w, l)
            }
            WM_ACTIVATE => {
                with(|a| {
                    a.m.active = w.0 & 0xffff != WA_INACTIVE as usize;
                    a.dirty = true;
                    a.tell_focus();
                });
                DefWindowProcW(h, m, w, l)
            }
            WM_MOUSEMOVE => {
                with(|a| a.moved(x, y));
                done
            }
            // WM_MOUSELEAVE
            0x02A3 => {
                with(|a| a.point(None));
                done
            }
            WM_LBUTTONDOWN | WM_MBUTTONDOWN | WM_RBUTTONDOWN | WM_LBUTTONDBLCLK | WM_MBUTTONDBLCLK | WM_RBUTTONDBLCLK => {
                SetCapture(h);
                with(|a| a.down(button, x, y));
                done
            }
            WM_LBUTTONUP | WM_MBUTTONUP | WM_RBUTTONUP => {
                with(|a| a.up(button, x, y));
                let _ = ReleaseCapture();
                done
            }
            WM_CAPTURECHANGED => {
                with(|a| a.held = Held::Nothing);
                done
            }
            WM_MOUSEWHEEL => {
                let mut p = POINT { x, y };
                let _ = ScreenToClient(h, &mut p);
                with(|a| a.wheel((w.0 >> 16) as i16 as f32 / 120.0, p.x, p.y));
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
                with(|a| a.typed(w.0 as u16, false));
                done
            }
            // Alt and a letter; Alt+Space still opens the menu of the window.
            WM_SYSCHAR if w.0 != 32 => {
                with(|a| a.typed(w.0 as u16, true));
                done
            }
            WM_IME_STARTCOMPOSITION => {
                with(|a| a.place_ime());
                DefWindowProcW(h, m, w, l)
            }
            WM_DROPFILES => {
                let d = HDROP(w.0 as _);
                let files = clipboard::dropped(d);
                DragFinish(d);
                with(|a| a.dropped(files.into_iter().map(PathBuf::from).collect()));
                done
            }
            // Something was plugged in or pulled out.
            WM_DEVICECHANGE => {
                with(|a| a.look_for_ports());
                LRESULT(1)
            }
            WM_CLOSE => {
                with(|a| a.quit());
                done
            }
            WM_ENDSESSION if w.0 != 0 => {
                with(|a| a.over = true);
                done
            }
            WM_GETOBJECT => uia::answer(h, w, l).unwrap_or_else(|| DefWindowProcW(h, m, w, l)),
            _ => DefWindowProcW(h, m, w, l),
        }
    }
}

fn mods() -> Mods {
    let on = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) } < 0;
    Mods { shift: on(VK_SHIFT), ctrl: on(VK_CONTROL), alt: on(VK_MENU) }
}

impl App {
    // The window.

    /// The colours of the part that Windows draws.
    fn frame(&self) {
        let c = view::ground(&self.m.pal).bytes();
        let t = self.m.pal.text.bytes();
        let word = |c: [u8; 3]| c[0] as u32 | (c[1] as u32) << 8 | (c[2] as u32) << 16;
        unsafe {
            for (what, v) in [(DWMWA_USE_IMMERSIVE_DARK_MODE, self.m.pal.dark as u32), (DWMWA_CAPTION_COLOR, word(c)), (DWMWA_TEXT_COLOR, word(t))] {
                let _ = DwmSetWindowAttribute(hwnd(self.win), what, &v as *const _ as _, 4);
            }
        }
    }
    fn look(&mut self) {
        let pal = palette();
        if pal != self.m.pal {
            self.m.pal = pal;
            for t in &mut self.m.tabs {
                if let Kind::Screen(s) = &mut t.kind {
                    s.term.colours = (pal.text.bytes(), view::paper(&pal).bytes());
                }
            }
            self.frame();
            self.dirty = true;
        }
    }
    fn rescale(&mut self, scale: f32) {
        self.scale = scale;
        self.regrid();
    }
    fn regrid(&mut self) {
        if let Ok(g) = self.gfx.shared.grid(self.m.size, self.scale) {
            self.grid = g;
        }
        self.measure();
    }
    /// The window, the list or the text has another size: everything finds its place again.
    fn measure(&mut self) {
        let mut r = RECT::default();
        if unsafe { GetClientRect(hwnd(self.win), &mut r) }.is_err() {
            return;
        }
        self.px = (r.right.max(1) as u32, r.bottom.max(1) as u32);
        let _ = self.pane.fit(self.px.0, self.px.1);
        self.plan = view::plan(&self.m, self.px.0 as f32 / self.scale, self.px.1 as f32 / self.scale);
        let (_, _, cols, rows) = view::cells(&self.plan, &self.grid, self.scale);
        for t in &mut self.m.tabs {
            if let Kind::Screen(s) = &mut t.kind {
                if (s.term.cols, s.term.rows) != (cols, rows) {
                    s.term.resize(cols, rows);
                    if let Some(w) = &s.wire {
                        w.resize(cols, rows);
                    }
                }
            }
        }
        self.dirty = true;
    }
    /// As big as a question needs it.
    fn shrink(&mut self) {
        let Some(q) = &self.m.question else { return };
        let w = 460.0;
        let h = view::question_height(&self.gfx.shared, q, w);
        unsafe {
            let win = hwnd(self.win);
            let style = WS_POPUP | WS_CAPTION | WS_SYSMENU;
            SetWindowLongW(win, GWL_STYLE, style.0 as i32);
            let mut r = RECT { left: 0, top: 0, right: (w * self.scale) as i32, bottom: (h * self.scale) as i32 };
            let _ = AdjustWindowRectExForDpi(&mut r, style, false, WINDOW_EX_STYLE(0), (self.scale * 96.0) as u32);
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut r as *mut _ as _), Default::default());
            // In front, because somebody is waiting for the answer.
            let _ = SetWindowPos(win, Some(HWND_TOPMOST), (r.left + r.right - w) / 2, (r.top + r.bottom - h) / 2, w, h, SWP_NOACTIVATE | SWP_FRAMECHANGED);
        }
        self.measure();
    }
    fn paint(&mut self) {
        if unsafe { IsIconic(hwnd(self.win)) }.as_bool() {
            return;
        }
        let all = self.dirty || self.pane.fresh();
        let (x, y, ..) = view::cells(&self.plan, &self.grid, self.scale);
        let (content, pal, grid, active) = (self.plan.content, self.m.pal, self.grid, self.m.active && self.m.typing());
        let rows = match self.m.tab() {
            Some(Tab { kind: Kind::Screen(s), .. }) if !self.m.asking => s.rows(active),
            _ => vec![],
        };
        // Up to the bar at the side, which is painted with the last line that changes.
        let wide = rect(content.x, content.y, content.w - 9.0, content.h);
        // What lies over the text is painted with everything, so then everything has to be painted.
        let covered = self.m.question.is_some() || self.m.note.is_some() || self.m.tab().is_some_and(|t| t.state != State::Open);
        let all = all || (covered && rows != self.rows);
        let changed: Vec<usize> = (0..rows.len()).filter(|i| all || self.rows.get(*i) != Some(&rows[*i])).collect();
        self.painted = Instant::now();
        (self.stale, self.dirty) = (false, false);
        if !all && changed.is_empty() {
            return;
        }
        let (k, h) = (self.scale, grid.h);
        let px = |v: f32| (v * k).round() as i32;
        let mut only: Vec<_> = changed.iter().map(|i| (px(content.x), px(y + *i as f32 * h), px(content.right()), px(y + (*i + 1) as f32 * h))).collect();
        only.push((px(content.right() - 9.0), px(content.y), px(content.right()), px(content.bottom())));
        let bar = match self.m.tab().map(|t| &t.kind) {
            Some(Kind::Screen(s)) => view::thumb(s, content),
            _ => None,
        };
        let (m, plan) = (&self.m, self.plan);
        let mut out = None;
        let text = |p: &mut smooth_compose::Painter| {
            for i in &changed {
                view::row(p, &pal, &grid, (x, y + *i as f32 * h), wide, &rows[*i]);
            }
            if !rows.is_empty() {
                p.block(rect(content.right() - 9.0, content.y, 9.0, content.h), view::paper(&pal));
                if let Some((_, t)) = bar {
                    p.fill(rect(t.x + 1.0, t.y, 4.0, t.h), 2.0, pal.track);
                }
            }
        };
        let r = self.pane.paint(k, if all { &[] } else { &only }, |p| {
            if !all {
                return text(p);
            }
            // The text first, and then whatever lies over it.
            let mut b = Board::new(p, m);
            view::draw(&mut b, &plan, &text);
            out = Some((b.spots, b.tall));
        });
        if r.is_err() {
            // The next time with a new device, if this one is gone.
            self.dirty = self.gfx.recover();
            return;
        }
        self.rows = rows;
        if let Some((spots, tall)) = out {
            (self.spots, self.tall) = (spots, tall);
            self.publish();
        } else if uia::listening() {
            self.publish();
        }
    }
    /// For screen readers.
    fn publish(&self) {
        let mut o = POINT::default();
        let _ = unsafe { ClientToScreen(hwnd(self.win), &mut o) };
        let k = self.scale;
        let mut all: Vec<Shown> = self
            .spots
            .iter()
            .map(|s| {
                let field = if let Do::Field(f) = s.act { Some(f) } else { None };
                let secret = field == Some(Field::Answer) && self.m.question.as_ref().is_some_and(|q| q.secret);
                let text = field.map(|f| if secret { String::new() } else { self.m.draft(f).map(|t| t.text.clone()).unwrap_or_default() });
                Shown { name: s.label.clone(), role: Some(s.role), r: s.r.scale(k), text, secret, focused: self.m.focus.as_ref() == Some(&s.act) }
            })
            .collect();
        if let (Some(Tab { kind: Kind::Screen(s), .. }), None) = (self.m.tab(), &self.m.question) {
            let first = s.first();
            let text = s.term.text((first, 0), (first + s.term.rows - 1, usize::MAX - 1));
            all.push(Shown { name: tr("Terminal text").into(), role: Some(Role::Field), r: self.plan.content.scale(k), text: Some(text), secret: false, focused: self.m.focus.is_none() });
        }
        // What is only written there: a question, how a connection ended, a word in passing.
        let gone = match self.m.tab().map(|t| (&t.kind, &t.state)) {
            Some((Kind::Screen(_) | Kind::Files(_), State::Ended(e))) => Some(format!("{} {e}", if e.is_empty() { tr("The connection has ended") } else { tr("Connection lost") })),
            _ => None,
        };
        let asked = self.m.question.as_ref().map(|q| format!("{} {}", q.title, q.text));
        for name in [asked, gone, self.m.note.clone()].into_iter().flatten() {
            all.push(Shown { name, role: None, r: self.plan.content.scale(k), text: None, secret: false, focused: false });
        }
        uia::show(self.win, (o.x, o.y), tr("Connections"), all);
    }
    /// A screen reader wants something.
    fn asked(&mut self, w: isize, id: usize, what: Ask) {
        if w != self.win {
            return;
        }
        let Some(act) = self.spots.get(id.wrapping_sub(1)).map(|s| s.act.clone()) else {
            return self.focus(None);
        };
        match (what, act) {
            (Ask::Press, act) => self.act(act),
            (Ask::Focus, act) => self.focus(Some(act)),
            (Ask::Text(t), Do::Field(f)) => {
                if let Some(d) = self.m.draft_mut(f) {
                    d.set(&t);
                    self.dirty = true;
                }
            }
            _ => {}
        }
    }

    // What came in.

    /// Work on what is there and paint, if it is time to. Says when to come back at the latest.
    fn turn(&mut self) -> Option<Duration> {
        let since = Instant::now();
        let mut more = false;
        while let Some(m) = self.link.next() {
            self.news(m);
            if since.elapsed() > SLICE {
                more = true;
                break;
            }
        }
        let mut wait = None;
        if let Some(t) = self.note {
            if Instant::now() >= t {
                (self.note, self.m.note, self.dirty) = (None, None, true);
            } else {
                wait = Some(t - Instant::now());
            }
        }
        if self.dirty || self.stale {
            let since = self.painted.elapsed();
            if since >= FRAME {
                self.paint();
            } else {
                wait = Some(wait.unwrap_or(FRAME).min(FRAME - since).max(Duration::from_millis(1)));
            }
        }
        if more {
            Some(Duration::ZERO)
        } else {
            wait
        }
    }
    fn news(&mut self, m: Msg) {
        match m {
            Msg::Heard(id, h) => self.heard(id, h),
            Msg::Told(id, t) => self.told(id, t),
            Msg::Ports(p) => {
                if self.m.ports != p {
                    self.m.ports = p;
                    self.dirty = true;
                }
            }
            Msg::Key(k) => {
                if let Some(d) = self.m.draft_mut(Field::Key) {
                    d.set(&k);
                    self.dirty = true;
                }
            }
            Msg::Upload(v) => self.upload(v),
        }
    }
    fn heard(&mut self, id: u64, h: Heard) {
        let shown = self.m.tab().is_some_and(|t| t.id == id);
        let active = self.m.active;
        let Some(i) = self.m.tabs.iter().position(|t| t.id == id) else { return };
        let t = &mut self.m.tabs[i];
        let Kind::Screen(s) = &mut t.kind else { return };
        match h {
            Heard::Open => {
                t.state = State::Open;
                self.dirty = true;
            }
            Heard::Text(b) => {
                let title = std::mem::take(&mut s.term.title);
                s.term.title.clone_from(&title);
                s.term.feed(&b);
                if s.term.title != title {
                    self.dirty = true;
                }
                if let Some(l) = &mut s.log {
                    let _ = l.file.write_all(&l.plain.feed(&b));
                }
                let reply = std::mem::take(&mut s.term.reply);
                if let Some(w) = &s.wire {
                    w.write(reply);
                }
                if std::mem::take(&mut s.term.bell) && !(shown && active) {
                    let f = FLASHWINFO { cbSize: size_of::<FLASHWINFO>() as u32, hwnd: hwnd(self.win), dwFlags: FLASHW_TRAY | FLASHW_TIMERNOFG, uCount: 2, dwTimeout: 0 };
                    let _ = unsafe { FlashWindowEx(&f) };
                }
                self.stale |= shown;
            }
            Heard::Echo(e) => s.echo = !e,
            Heard::Ended(r) => {
                s.wire = None;
                s.log = None;
                t.state = State::Ended(match &r {
                    Ok(0) => String::new(),
                    Ok(n) => tr("It ended with code {}").replace("{}", &n.to_string()),
                    Err(e) => e.trim().to_string(),
                });
                self.dirty = true;
                // Whoever types “exit” wants it gone.
                if t.host.way == Way::Local && r == Ok(0) {
                    self.close(id);
                }
            }
        }
    }
    fn told(&mut self, id: u64, told: Told) {
        let Some(t) = self.m.tabs.iter_mut().find(|t| t.id == id) else { return };
        let Kind::Files(f) = &mut t.kind else { return };
        self.dirty = true;
        match told {
            Told::Folder(path, list) => {
                t.state = State::Open;
                f.busy = None;
                if path == f.path {
                    // The same names stay chosen.
                    let names: Vec<String> = f.chosen.iter().filter_map(|i| f.list.get(*i)).map(|e| e.name.clone()).collect();
                    f.chosen = list.iter().enumerate().filter(|(_, e)| names.contains(&e.name)).map(|(i, _)| i).collect();
                } else {
                    // Going up, the folder one comes from is the one that is chosen.
                    let from = (parent(&f.path) == path).then(|| f.path.rsplit('/').next().unwrap_or("").to_string());
                    f.chosen = list.iter().position(|e| Some(&e.name) == from.as_ref()).into_iter().collect();
                    f.last = f.chosen.first().copied().unwrap_or(0);
                    f.scroll = (f.last as f32 * view::ROW - 120.0).max(0.0);
                }
                f.last = f.last.min(list.len().saturating_sub(1));
                (f.path, f.list) = (path, list);
            }
            Told::Going { name, done, all } => {
                // The other side did not say how much there is, but the list does.
                let all = if all > 0 { all } else { f.list.iter().find(|e| e.name == name).map_or(0, |e| e.size) };
                f.going = Some((name, done, all.max(done)));
                return;
            }
            Told::Done(p) => {
                (f.going, f.trouble) = (None, None);
                f.done = p.or(f.done.take());
                let changed = f.busy.take().is_some_and(|c| !matches!(c, Cmd::Get { .. } | Cmd::List(_)));
                if changed && f.todo.is_empty() {
                    f.todo.push_back(Cmd::List(f.path.clone()));
                }
            }
            Told::Failed(e) => {
                f.going = None;
                match f.busy.take() {
                    // What a link points to shows only now: it is not a folder.
                    Some(Cmd::List(p)) if f.list.iter().any(|e| e.link && join(&f.path, &e.name) == p) => f.todo.push_front(Cmd::Get { from: p, folder: false, to: util::downloads() }),
                    c => {
                        // Nothing to say: somebody has stopped it.
                        f.trouble = (!e.is_empty()).then_some(e);
                        if !matches!(c, Some(Cmd::Get { .. } | Cmd::List(_))) && f.todo.is_empty() {
                            f.todo.push_back(Cmd::List(f.path.clone()));
                        }
                    }
                }
            }
            Told::Ended(e) => {
                t.state = State::Ended(e);
                f.wire = None;
                f.todo.clear();
                (f.going, f.busy) = (None, None);
                return;
            }
        }
        Self::go_on(f);
    }
    /// The next thing to do with files. One after the other, so that the rest can be dropped.
    fn go_on(f: &mut Folder) {
        if f.busy.is_some() {
            return;
        }
        if let (Some(w), Some(c)) = (&f.wire, f.todo.pop_front()) {
            w.ask(c.clone());
            f.busy = Some(c);
        }
    }
    fn order(&mut self, all: impl IntoIterator<Item = Cmd>) {
        if let Some(f) = self.m.folder() {
            f.trouble = None;
            f.todo.extend(all);
            Self::go_on(f);
            self.dirty = true;
        }
    }

    // Connections.

    fn look_for_ports(&self) {
        let link = self.link.clone();
        util::thread("ports", move || link.push(Msg::Ports(remote::ports())));
    }
    fn imports(&mut self) {
        let mine = &self.m.hosts.hosts;
        self.m.putty = remote::putty().into_iter().filter(|h| !mine.iter().any(|m| m.name == h.name)).collect();
    }
    fn save(&mut self) {
        self.m.hosts.size = self.m.size;
        if store::save(&file(), &self.m.hosts).is_err() {
            self.say(tr("That could not be saved"));
        }
        self.dirty = true;
    }
    /// Another window may have saved something meanwhile.
    fn reload(&mut self) {
        self.m.hosts = store::load(&file());
    }
    fn say(&mut self, s: &str) {
        self.m.note = Some(s.into());
        self.note = Some(Instant::now() + Duration::from_millis(2600));
        self.dirty = true;
    }
    fn connect(&mut self, h: Host) {
        self.next += 1;
        let id = self.next;
        let kind = if h.way.files() { Kind::Files(Box::default()) } else { Kind::Screen(Box::new(Screen::new(80, 24, &self.m.pal))) };
        let t = Tab { id, host: h, kind, state: State::Opening };
        // The form it was written into has done its work.
        match self.m.tabs.get_mut(self.m.now) {
            Some(old) if matches!(old.kind, Kind::Form(_)) => *old = t,
            _ => {
                self.m.tabs.push(t);
                self.m.now = self.m.tabs.len() - 1;
            }
        }
        self.focus(None);
        self.open();
    }
    /// Open the connection of the tab in front.
    fn open(&mut self) {
        self.measure();
        self.next += 1;
        let id = self.next;
        let (link, size) = (self.link.clone(), (self.grid, self.plan));
        let Some(t) = self.m.tabs.get_mut(self.m.now) else { return };
        // What the old one still has to say is about nobody.
        t.id = id;
        t.state = State::Opening;
        match &mut t.kind {
            Kind::Screen(s) => {
                let (_, _, cols, rows) = view::cells(&size.1, &size.0, self.scale);
                // What was there before can still be looked at.
                let used = s.term.place();
                if used != (0, 0) {
                    s.term.feed(b"\r\n");
                    s.term.scroll_away(rows);
                }
                s.term.reset();
                s.term.resize(cols, rows);
                (s.top, s.chosen) = (None, None);
                s.echo = t.host.echo || t.host.way == Way::Telnet;
                match remote::open(&t.host, (cols, rows), Arc::new(move |h| link.push(Msg::Heard(id, h)))) {
                    Ok(w) => s.wire = Some(w),
                    Err(e) => t.state = State::Ended(e.trim().into()),
                }
            }
            Kind::Files(f) => {
                f.wire = Some(transfer::open(&t.host, Arc::new(move |h| link.push(Msg::Told(id, h)))));
                f.todo = [Cmd::List(f.path.clone())].into();
                (f.busy, f.trouble) = (None, None);
                Self::go_on(f);
            }
            Kind::Form(_) => {}
        }
        self.dirty = true;
    }
    fn close(&mut self, id: u64) {
        let Some(i) = self.m.tabs.iter().position(|t| t.id == id) else { return };
        self.m.tabs.remove(i);
        if self.m.now > i || self.m.now >= self.m.tabs.len() {
            self.m.now = self.m.now.saturating_sub(1);
        }
        if self.m.tabs.is_empty() {
            self.act(Do::New);
        }
        self.shown();
    }
    /// Another tab is in front now.
    fn shown(&mut self) {
        self.m.form_scroll = 0.0;
        let first = self.m.form().map(|f| if f.host.way == Way::Serial { Field::Com } else { Field::Address });
        self.focus(first.map(Do::Field));
        self.dirty = true;
    }
    fn quit(&mut self) {
        let live = self.m.tabs.iter().filter(|t| t.live()).count();
        if self.m.asking || live == 0 || matches!(&self.m.question, Some(q) if q.then == Then::Quit) {
            self.over = true;
            return;
        }
        self.question(tr("Close the window?"), tr("The open connections would end."), None, tr("Close"), true, Then::Quit);
    }
    fn question(&mut self, title: &str, text: &str, field: Option<&str>, yes: &str, bad: bool, then: Then) {
        let field = field.map(smooth_core::edit::TextBox::new);
        let on = field.is_some();
        self.m.question = Some(Question { title: title.into(), text: text.into(), field, secret: false, yes: yes.into(), no: tr("Cancel").into(), bad, then });
        self.focus(on.then_some(Do::Field(Field::Answer)));
        // Whoever types replaces what is there, and in the name of a file not what kind it is.
        if let Some(t) = self.m.question.as_mut().and_then(|q| q.field.as_mut()) {
            t.select_stem();
        }
    }
    fn yes(&mut self) {
        let Some(q) = self.m.question.take() else { return };
        let text = q.field.as_ref().map(|t| t.text.clone()).unwrap_or_default();
        self.focus(None);
        let path = self.m.folder().map(|f| f.path.clone()).unwrap_or_default();
        // A name, and not a way to somewhere else.
        let name = text.trim();
        let fine = !name.is_empty() && !name.contains('/') && name != "." && name != "..";
        match q.then {
            Then::Remove(v) => self.order(v.into_iter().map(|(path, folder)| Cmd::Remove { path, folder })),
            Then::Put(v) => self.order(v.into_iter().map(|from| Cmd::Put { from, to: path.clone() })),
            Then::Paste(s) => self.paste_now(&s),
            Then::Make if fine => self.order([Cmd::Make(join(&path, name))]),
            Then::Rename(old) if fine && old != name => self.order([Cmd::Rename(join(&path, &old), join(&path, name))]),
            Then::Make | Then::Rename(_) => {}
            Then::Forget(i) => {
                self.reload();
                if i < self.m.hosts.hosts.len() {
                    self.m.hosts.hosts.remove(i);
                }
                self.save();
                self.imports();
                if let Some(id) = self.m.tab().map(|t| t.id) {
                    self.close(id);
                }
            }
            Then::CloseTab(id) => self.close(id),
            Then::Quit => self.over = true,
            Then::Answer => (self.answer, self.over) = (Some(text), true),
        }
    }

    /// What a click or a key wants.
    fn act(&mut self, d: Do) {
        self.dirty = true;
        let form = |a: &mut App, f: &mut dyn FnMut(&mut Form)| {
            if let Some(x) = a.m.form() {
                f(x);
            }
        };
        match d {
            Do::Field(f) => self.focus(Some(Do::Field(f))),
            Do::Side => {
                self.m.side = !self.m.side;
                self.measure();
                if self.m.field() == Some(Field::Quick) {
                    self.focus(None);
                }
            }
            Do::New => {
                // One empty form is enough.
                let empty = self.m.tabs.iter().position(|t| matches!(&t.kind, Kind::Form(f) if f.saved.is_none()));
                self.m.now = empty.unwrap_or_else(|| {
                    self.next += 1;
                    let h = Host::default();
                    self.m.tabs.push(Tab { id: self.next, kind: Kind::Form(Box::new(Form::new(&h, None))), host: h, state: State::Open });
                    self.m.tabs.len() - 1
                });
                self.shown();
            }
            Do::Tab(id) => {
                if let Some(i) = self.m.tabs.iter().position(|t| t.id == id) {
                    self.m.now = i;
                    self.shown();
                }
            }
            Do::Close(id) => match self.m.tabs.iter().find(|t| t.id == id) {
                Some(t) if t.live() => {
                    let title = t.title();
                    self.question(&tr("Close {}?").replace("{}", &title), tr("The connection would end."), None, tr("Close"), true, Then::CloseTab(id));
                }
                _ => self.close(id),
            },
            Do::Connect(h) => self.connect(h),
            Do::Edit(i) => {
                let Some(h) = self.m.hosts.hosts.get(i).cloned() else { return };
                self.m.tabs.retain(|t| !matches!(&t.kind, Kind::Form(_)));
                self.next += 1;
                self.m.tabs.push(Tab { id: self.next, kind: Kind::Form(Box::new(Form::new(&h, Some(i)))), host: h, state: State::Open });
                self.m.now = self.m.tabs.len() - 1;
                self.shown();
            }
            Do::Import => {
                self.reload();
                let new = std::mem::take(&mut self.m.putty);
                self.m.hosts.hosts.extend(new);
                self.save();
            }
            Do::Way(w) => {
                form(self, &mut |f| {
                    f.host.way = w;
                    // The port of the other kind would be wrong now.
                    if f.drafts.get(&Field::Port).is_some_and(|t| Way::ALL.iter().any(|w| w.port().to_string() == t.text)) {
                        f.drafts.insert(Field::Port, Default::default());
                    }
                });
            }
            Do::Parity(p) => form(self, &mut |f| f.host.line.parity = p),
            Do::Flow(p) => form(self, &mut |f| f.host.line.flow = p),
            Do::Bits(n) => form(self, &mut |f| f.host.line.bits = n),
            Do::Stop(n) => form(self, &mut |f| f.host.line.stop = n),
            Do::Echo => form(self, &mut |f| f.host.echo ^= true),
            Do::More => form(self, &mut |f| f.more ^= true),
            Do::Baud(n) => form(self, &mut |f| drop(f.drafts.insert(Field::Speed, smooth_core::edit::TextBox::new(&n.to_string())))),
            Do::Com(s) => form(self, &mut |f| drop(f.drafts.insert(Field::Com, smooth_core::edit::TextBox::new(&s)))),
            Do::Browse => {
                let link = self.link.clone();
                util::thread("key file", move || {
                    if let Some(p) = pick(false).pop() {
                        link.push(Msg::Key(p.to_string_lossy().into_owned()));
                    }
                });
            }
            Do::Go => {
                if let Some(h) = self.m.form().and_then(|f| f.read()) {
                    // With a name it is meant to be kept.
                    if !h.name.is_empty() {
                        self.keep(h.clone());
                    }
                    self.connect(h);
                }
            }
            Do::Save => {
                if let Some(h) = self.m.form().and_then(|f| f.read()) {
                    self.keep(h);
                    self.say(tr("Saved"));
                }
            }
            Do::Forget => {
                let Some(Form { saved: Some(i), host, .. }) = self.m.form() else { return };
                let (i, title) = (*i, host.title());
                self.question(&tr("Delete {}?").replace("{}", &title), tr("Only this entry is removed, nothing on the other computer."), None, tr("Delete"), true, Then::Forget(i));
            }
            Do::Again => self.open(),
            Do::Beside => {
                if let Some(t) = self.m.tab() {
                    let h = Host { way: Way::Sftp, tunnels: vec![], ..t.host.clone() };
                    self.connect(h);
                }
            }
            Do::Record => {
                self.record();
                // What is typed next is meant for the other side.
                self.focus(None);
            }
            Do::Clear => {
                if let Some(s) = self.m.screen() {
                    // The line one is on stays, or it would look as if nothing were there.
                    let y = s.term.place().1;
                    s.term.scroll_away(y);
                    s.term.clear_past();
                    (s.top, s.chosen) = (None, None);
                }
                self.focus(None);
            }
            Do::Entry(i) => self.choose(i),
            Do::Up => {
                if let Some(p) = self.m.folder().map(|f| parent(&f.path)) {
                    self.order([Cmd::List(p)]);
                }
            }
            Do::Refresh => {
                if let Some(p) = self.m.folder().map(|f| f.path.clone()) {
                    self.order([Cmd::List(p)]);
                }
            }
            Do::Make => self.question(tr("New folder"), "", Some(""), tr("Create"), false, Then::Make),
            Do::Rename => {
                if let Some(e) = self.chosen().pop() {
                    self.question(tr("Rename"), "", Some(&e.name), tr("Rename"), false, Then::Rename(e.name.clone()));
                }
            }
            Do::Remove => {
                let v = self.chosen();
                let Some(path) = self.m.folder().map(|f| f.path.clone()).filter(|_| !v.is_empty()) else { return };
                let title = if v.len() == 1 { tr("Delete {}?").replace("{}", &v[0].name) } else { tr("Delete everything selected?").to_string() };
                let all = v.iter().map(|e| (join(&path, &e.name), e.folder && !e.link)).collect();
                self.question(&title, tr("The other computer has no recycle bin, so this cannot be undone."), None, tr("Delete"), true, Then::Remove(all));
            }
            Do::Download => {
                let v = self.chosen();
                let Some(path) = self.m.folder().map(|f| f.path.clone()) else { return };
                self.order(v.into_iter().map(|e| Cmd::Get { from: join(&path, &e.name), folder: e.folder, to: util::downloads() }));
            }
            Do::Upload => {
                let link = self.link.clone();
                util::thread("upload", move || link.push(Msg::Upload(pick(true))));
            }
            Do::Enough => {
                if let Some(f) = self.m.folder() {
                    f.todo.clear();
                    if let Some(w) = &f.wire {
                        w.stop();
                    }
                }
            }
            Do::Show(p) => util::reveal(&p.to_string_lossy()),
            Do::Yes => self.yes(),
            Do::No => {
                self.m.question = None;
                self.over |= self.m.asking;
                self.focus(None);
            }
        }
    }
    fn keep(&mut self, h: Host) {
        self.reload();
        let at = self.m.form().and_then(|f| f.saved);
        let all = &mut self.m.hosts.hosts;
        // One name, one connection.
        let i = at.filter(|i| *i < all.len()).or_else(|| all.iter().position(|x| !h.name.is_empty() && x.name == h.name)).unwrap_or(all.len());
        if i == all.len() {
            all.push(h);
        } else {
            all[i] = h;
        }
        self.save();
        if let Some(f) = self.m.form() {
            f.saved = Some(i);
        }
    }
    fn record(&mut self) {
        let title = self.m.tab().map(|t| t.title()).unwrap_or_default();
        let Some(s) = self.m.screen() else { return };
        if let Some(l) = s.log.take() {
            return util::reveal(&l.path.to_string_lossy());
        }
        let now = util::local_now();
        let (d, t) = (smooth_core::date::Date::of(now), now.rem_euclid(86400));
        let name = format!("{title} {:04}-{:02}-{:02} {:02}.{:02}.{:02}.txt", d.y, d.m, d.d, t / 3600, t / 60 % 60, t % 60);
        let name = smooth_core::sftp::safe_name(&name).unwrap_or("session.txt".into());
        // Windows can keep programs it does not know out of the documents, and then says that there is no such file.
        let new = |dir: PathBuf| std::fs::File::create(dir.join(&name)).map(|f| (dir, f));
        match new(util::documents()).or_else(|_| new(util::downloads())) {
            Ok((dir, file)) => {
                s.log = Some(Log { path: dir.join(&name), file, plain: Plain::default() });
                let place = dir.file_name().unwrap_or_default().to_string_lossy().into_owned();
                self.say(&tr("This session is now also saved to a file in {}").replace("{}", &place));
            }
            Err(e) => self.say(&e.to_string()),
        }
    }

    // Files.

    fn chosen(&mut self) -> Vec<Entry> {
        self.m.folder().map(|f| f.chosen.iter().filter_map(|i| f.list.get(*i).cloned()).collect()).unwrap_or_default()
    }
    fn choose(&mut self, i: usize) {
        let m = mods();
        let Some(f) = self.m.folder() else { return };
        if m.shift {
            f.chosen = (f.last.min(i)..=f.last.max(i)).collect();
            return;
        }
        if !m.ctrl {
            f.chosen.clear();
        }
        if !f.chosen.remove(&i) {
            f.chosen.insert(i);
        }
        f.last = i;
    }
    fn open_entry(&mut self, i: usize) {
        let Some(f) = self.m.folder() else { return };
        let Some(e) = f.list.get(i) else { return };
        let p = join(&f.path, &e.name);
        let c = if e.folder || e.link { Cmd::List(p) } else { Cmd::Get { from: p, folder: false, to: util::downloads() } };
        self.order([c]);
    }
    fn upload(&mut self, v: Vec<PathBuf>) {
        let Some(f) = self.m.folder().filter(|f| f.wire.is_some()) else { return };
        let twice: Vec<String> = v.iter().filter_map(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).filter(|n| f.list.iter().any(|e| e.name == *n)).collect();
        if v.is_empty() {
            return;
        }
        if twice.is_empty() {
            let to = f.path.clone();
            return self.order(v.into_iter().map(|from| Cmd::Put { from, to: to.clone() }));
        }
        let names = twice.iter().take(5).map(|s| s.as_str()).collect::<Vec<_>>().join(", ") + if twice.len() > 5 { ", …" } else { "" };
        self.question(tr("Replace what is already there?"), &names, None, tr("Replace"), true, Then::Put(v));
    }
    fn dropped(&mut self, v: Vec<PathBuf>) {
        if self.m.question.is_some() {
            return;
        }
        if self.m.folder().is_some() {
            return self.upload(v);
        }
        // In a terminal their names are what one wants.
        let names: Vec<String> = v.iter().map(|p| p.to_string_lossy().into_owned()).map(|s| if s.contains(' ') { format!("\"{s}\"") } else { s }).collect();
        self.paste_now(&names.join(" "));
    }

    // The terminal.

    /// Send what somebody typed, and show it if nobody else does.
    fn send(&mut self, b: Vec<u8>) {
        let (i, telnet) = (self.m.now, self.m.tab().is_some_and(|t| t.host.way == Way::Telnet));
        let Some(Tab { kind: Kind::Screen(s), .. }) = self.m.tabs.get_mut(i) else { return };
        let Some(w) = &s.wire else { return };
        if s.top.take().is_some() || s.chosen.take().is_some() {
            self.stale = true;
        }
        if s.echo {
            let mut shown = vec![];
            for c in &b {
                match c {
                    b'\r' => shown.extend(b"\r\n"),
                    8 | 127 => shown.extend(b"\x08 \x08"),
                    // Arrows and the like would only make a mess.
                    0x1B => break,
                    c => shown.push(*c),
                }
            }
            s.term.feed(&shown);
            self.stale = true;
        }
        w.write(if telnet { Telnet::typed(&b) } else { b });
    }
    fn copy(&mut self) -> bool {
        let Some(s) = self.m.screen().and_then(|s| s.selected()) else { return false };
        clipboard::write(self.win, &Clip::Text(s.replace('\n', "\r\n")));
        true
    }
    fn paste(&mut self) {
        let Some(s) = clipboard::text(self.win) else { return };
        let asks = self.m.screen().is_some_and(|t| t.wire.is_some() && !t.term.modes.paste);
        // Every line of it would be carried out at once.
        if asks && s.trim_end().contains('\n') {
            let shown: String = s.trim().lines().take(6).map(|l| l.chars().take(80).collect::<String>()).collect::<Vec<_>>().join("\n");
            return self.question(tr("Paste more than one line?"), &shown, None, tr("Paste"), false, Then::Paste(s));
        }
        self.paste_now(&s);
    }
    fn paste_now(&mut self, s: &str) {
        if let Some(b) = self.m.screen().map(|t| t.term.paste(s)) {
            self.send(b);
        }
    }
    fn resize_text(&mut self, by: f32) {
        self.m.size = if by == 0.0 { 14.0 } else { (self.m.size + by).clamp(8.0, 40.0) };
        self.regrid();
        self.reload();
        self.save();
    }
    /// Line and column under a point, whether or not it is over the text.
    fn cell(&mut self, x: f32, y: f32) -> (usize, usize) {
        let (left, top, ..) = view::cells(&self.plan, &self.grid, self.scale);
        let (cx, cy) = ((x - left) / self.grid.w, (y - top) / self.grid.h);
        let Some(s) = self.m.screen() else { return (0, 0) };
        (s.first() + (cy.max(0.0) as usize).min(s.term.rows - 1), (cx.max(0.0) as usize).min(s.term.cols - 1))
    }
    /// Tell the program about the mouse, if it wants to know. Shift keeps it for us.
    fn report(&mut self, button: u8, what: Push, x: f32, y: f32) -> bool {
        let m = mods();
        let (line, col) = self.cell(x, y);
        let Some(s) = self.m.screen() else { return false };
        if m.shift || s.top.is_some() || s.wire.is_none() || s.term.modes.mouse == Mouse::Off {
            return false;
        }
        if let (Some(b), Some(w)) = (s.term.mouse(button, what, (col, line - s.term.first()), m), &s.wire) {
            w.write(b);
        }
        true
    }
    /// The program may want to know whether anybody is looking.
    fn tell_focus(&mut self) {
        let on = self.m.active;
        if let Some(s) = self.m.screen().filter(|s| s.term.modes.focus) {
            if let Some(w) = &s.wire {
                w.write(if on { b"\x1b[I" } else { b"\x1b[O" }.to_vec());
            }
        }
    }

    // The mouse.

    fn at(&self, x: i32, y: i32) -> (f32, f32) {
        (x as f32 / self.scale, y as f32 / self.scale)
    }
    fn spot(&self, x: f32, y: f32) -> Option<&Spot> {
        self.spots.iter().rev().find(|s| s.r.contains(x, y))
    }
    /// Over the text of a terminal, with nothing on top of it.
    fn on_text(&self, x: f32, y: f32) -> bool {
        self.m.question.is_none() && self.plan.content.contains(x, y) && matches!(self.m.tab(), Some(Tab { kind: Kind::Screen(_), .. })) && self.spot(x, y).is_none()
    }
    fn point(&mut self, hot: Option<Do>) {
        if self.m.hot != hot {
            self.m.hot = hot;
            self.dirty = true;
        }
    }
    fn cursor(&self, x: i32, y: i32) -> PCWSTR {
        let (x, y) = self.at(x, y);
        let field = self.spot(x, y).is_some_and(|s| s.role == Role::Field);
        if field || (self.on_text(x, y) && x < self.plan.content.right() - 9.0) {
            IDC_IBEAM
        } else {
            IDC_ARROW
        }
    }
    fn moved(&mut self, px: i32, py: i32) {
        let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd(self.win), dwHoverTime: 0 };
        let _ = unsafe { TrackMouseEvent(&mut t) };
        let (x, y) = self.at(px, py);
        match self.held.clone() {
            Held::Text => {
                // Beyond the edge there is more.
                let c = self.plan.content;
                let by = if y < c.y { -1 } else { (y > c.bottom()) as isize };
                let at = self.cell(x, y);
                if let Some(s) = self.m.screen() {
                    if by != 0 {
                        s.scroll(by);
                    }
                    if let Some((_, to)) = &mut s.chosen {
                        *to = at;
                    }
                    self.stale = true;
                }
            }
            Held::Mouse(b) => {
                self.report(b, Push::Move, x, y);
            }
            Held::Thumb(off) => {
                let c = self.plan.content;
                if let Some(s) = self.m.screen() {
                    if let Some((track, t)) = view::thumb(s, c) {
                        let above = s.term.above();
                        let part = ((y - off - track.y) / (track.h - t.h).max(1.0)).clamp(0.0, 1.0);
                        let to = s.term.first() - above + (part * above as f32).round() as usize;
                        s.top = (to < s.term.first()).then_some(to);
                        self.stale = true;
                    }
                }
            }
            Held::Field(f) => self.caret_to(f, x, true),
            Held::Nothing if self.on_text(x, y) => {
                self.report(3, Push::Move, x, y);
                self.point(None);
            }
            _ => {
                let hot = self.spot(x, y).map(|s| s.act.clone());
                self.point(hot);
            }
        }
    }
    fn caret_to(&mut self, f: Field, x: f32, select: bool) {
        let Some((r, size)) = self.spots.iter().find(|s| s.act == Do::Field(f)).and_then(|s| s.edit) else { return };
        let secret = f == Field::Answer && self.m.question.as_ref().is_some_and(|q| q.secret);
        let Some(t) = self.m.draft(f) else { return };
        let shown = if secret { "•".repeat(t.len()) } else { t.text.clone() };
        let at = self.gfx.shared.char_at(&shown, size, 400, x - r.x);
        if let Some(t) = self.m.draft_mut(f) {
            t.place(at, select);
        }
        self.dirty = true;
    }
    fn down(&mut self, button: u8, px: i32, py: i32) {
        let (x, y) = self.at(px, py);
        let near = (self.clicks.1 - px).abs() < 5 && (self.clicks.2 - py).abs() < 5 && self.clicks.0.elapsed().as_millis() < unsafe { GetDoubleClickTime() } as u128;
        self.clicks = (Instant::now(), px, py, if near && button == 0 { self.clicks.3 % 3 + 1 } else { 1 });
        let count = self.clicks.3;
        self.m.ring = false;
        if let Some(s) = self.spot(x, y) {
            let act = s.act.clone();
            match (button, &act) {
                (0, Do::Field(f)) => {
                    let f = *f;
                    self.focus(Some(act));
                    self.caret_to(f, x, mods().shift);
                    if count > 1 {
                        self.m.draft_mut(f).into_iter().for_each(|t| t.select_all());
                    }
                    self.held = Held::Field(f);
                }
                (0, Do::Entry(i)) if count == 2 => self.open_entry(*i),
                // At once, as in every list of files.
                (0, Do::Entry(_)) => {
                    self.focus(None);
                    self.act(act);
                }
                (2, Do::Entry(i)) => {
                    let i = *i;
                    if let Some(f) = self.m.folder().filter(|f| !f.chosen.contains(&i)) {
                        f.chosen = [i].into();
                        f.last = i;
                    }
                    self.dirty = true;
                }
                (0, _) => self.held = Held::Spot(act.into()),
                // As everywhere where there are tabs.
                (1, Do::Tab(id)) => self.act(Do::Close(*id)),
                _ => {}
            }
            return;
        }
        if !self.on_text(x, y) {
            if self.m.question.is_none() && self.m.folder().is_some() && self.plan.content.contains(x, y) {
                self.m.folder().into_iter().for_each(|f| f.chosen.clear());
                self.focus(None);
            }
            return;
        }
        self.focus(None);
        let c = self.plan.content;
        if button == 0 && x > c.right() - 12.0 {
            let t = self.m.screen().and_then(|s| view::thumb(s, c));
            if let Some((_, t)) = t {
                self.held = Held::Thumb(if (t.y..t.bottom()).contains(&y) { y - t.y } else { t.h / 2.0 });
                return self.moved(px, py);
            }
        }
        if self.report(button, Push::Down, x, y) {
            self.held = Held::Mouse(button);
            return;
        }
        let at = self.cell(x, y);
        match button {
            0 => {
                let more = mods().shift;
                let Some(s) = self.m.screen() else { return };
                s.chosen = match count {
                    2 => {
                        let (a, b) = s.term.word(at.0, at.1);
                        Some(((at.0, a), (at.0, b)))
                    }
                    3 => Some(((at.0, 0), (at.0, s.term.cols - 1))),
                    _ if more && s.chosen.is_some() => s.chosen.map(|c| (c.0, at)),
                    // Nothing yet: a place alone is not a choice.
                    _ => None,
                };
                self.held = if count == 1 { Held::Text } else { Held::Nothing };
                if count == 1 && !more {
                    self.anchor(at);
                }
                self.stale = true;
            }
            // Take what is chosen, or else put in what was taken.
            2 => {
                if self.copy() {
                    self.m.screen().into_iter().for_each(|s| s.chosen = None);
                    self.stale = true;
                } else {
                    self.paste();
                }
            }
            _ => self.paste(),
        }
    }
    /// Begin to choose text, once the pointer moves on.
    fn anchor(&mut self, at: (usize, usize)) {
        if let Some(s) = self.m.screen() {
            s.chosen = Some((at, at));
        }
    }
    fn up(&mut self, button: u8, px: i32, py: i32) {
        let (x, y) = self.at(px, py);
        match std::mem::replace(&mut self.held, Held::Nothing) {
            Held::Spot(act) => {
                if button == 0 && self.spot(x, y).is_some_and(|s| s.act == *act) {
                    self.act(*act);
                }
            }
            Held::Mouse(b) => {
                self.report(b, Push::Up, x, y);
            }
            Held::Text => {
                // It was only a click.
                if let Some(s) = self.m.screen().filter(|s| s.chosen.is_some_and(|c| c.0 == c.1)) {
                    s.chosen = None;
                    self.stale = true;
                }
            }
            _ => {}
        }
    }
    fn wheel(&mut self, by: f32, px: i32, py: i32) {
        let (x, y) = self.at(px, py);
        if self.m.question.is_some() {
            return;
        }
        let to = |now: f32, tall: f32, place: f32| (now - by * 90.0).clamp(0.0, (tall - place).max(0.0));
        if self.plan.side.contains(x, y) {
            self.m.side_scroll = to(self.m.side_scroll, self.tall[0], self.plan.side.h - 98.0);
            self.dirty = true;
            return;
        }
        let content = self.plan.content;
        if mods().ctrl && self.m.screen().is_some() {
            return self.resize_text(by.signum());
        }
        let tall = self.tall;
        if self.m.form().is_some() {
            self.m.form_scroll = to(self.m.form_scroll, tall[1], content.h);
            self.dirty = true;
        } else if let Some(f) = self.m.folder() {
            f.scroll = to(f.scroll, f.list.len() as f32 * view::ROW + 8.0, view::list_place(content).h);
            self.dirty = true;
        } else {
            let button = if by > 0.0 { 64 } else { 65 };
            if self.report(button, Push::Down, x, y) {
                return;
            }
            let lines = (-by * 3.0).round() as isize;
            let Some(s) = self.m.screen() else { return };
            if s.term.full_screen() {
                // There is nothing to look back at, but a program that shows text can move it.
                let k = vt::key(if by > 0.0 { Key::Up } else { Key::Down }, Mods::default(), &s.term.modes, 127);
                if let Some(w) = &s.wire {
                    w.write(k.repeat(lines.unsigned_abs()));
                }
            } else {
                s.scroll(lines);
                self.stale = true;
            }
        }
    }

    // The keyboard.

    fn focus(&mut self, to: Option<Do>) {
        if let (Some(Do::Field(f)), true) = (&to, self.m.focus != to) {
            if let Some(t) = self.m.draft_mut(*f) {
                t.go(Move::End, false);
            }
        }
        self.m.focus = to;
        self.dirty = true;
    }
    /// The next place the keyboard can go to.
    fn walk(&mut self, back: bool) {
        // A list of files is one place, and the arrows move in it.
        let all: Vec<&Do> = self.spots.iter().map(|s| &s.act).filter(|a| !matches!(a, Do::Entry(_))).collect();
        if all.is_empty() {
            return;
        }
        let n = all.len();
        let now = self.m.focus.as_ref().and_then(|f| all.iter().position(|a| *a == f));
        let next = match (now, back) {
            (None, false) => 0,
            (None, true) => n - 1,
            (Some(i), false) => (i + 1) % n,
            (Some(i), true) => (i + n - 1) % n,
        };
        let to = all[next].clone();
        if let Do::Field(f) = to {
            self.m.draft_mut(f).into_iter().for_each(|t| t.select_all());
            self.m.focus = Some(to);
        } else {
            self.focus(Some(to));
        }
        (self.m.ring, self.dirty) = (true, true);
        // Bring it into view.
        if let Some(s) = self.spots.iter().find(|s| Some(&s.act) == self.m.focus.as_ref()) {
            let (r, c) = (s.r, self.plan.content);
            if self.m.form().is_some() && c.contains(r.x, c.y) {
                let by = if r.h < 30.0 || r.bottom() > c.bottom() - 60.0 { 120.0 } else { -((c.y + 60.0 - r.y).max(0.0)) };
                self.m.form_scroll = (self.m.form_scroll + by).clamp(0.0, (self.tall[1] - c.h).max(0.0));
            }
        }
    }
    /// A key that is not a sign. Says whether it has done something with it.
    fn key(&mut self, vk: u16) -> bool {
        let m = mods();
        let vk = VIRTUAL_KEY(vk);
        // The right Alt key counts as both, and makes signs.
        let sign = m.ctrl && m.alt;
        if m.alt && !m.ctrl && matches!(vk, VK_F4 | VK_SPACE) {
            return false;
        }
        if self.m.question.is_some() {
            match vk {
                VK_ESCAPE => self.act(Do::No),
                VK_RETURN if self.m.focus == Some(Do::No) => self.act(Do::No),
                VK_RETURN => self.act(Do::Yes),
                VK_TAB => self.walk(m.shift),
                VK_SPACE if self.m.focus.as_ref().is_some_and(|f| !matches!(f, Do::Field(_))) => {
                    let act = self.m.focus.clone().unwrap();
                    self.act(act);
                }
                _ => return self.edit_key(vk, m),
            }
            return true;
        }
        if m.ctrl && !m.alt {
            match (vk, m.shift) {
                (VK_TAB, back) => {
                    let n = self.m.tabs.len();
                    self.m.now = (self.m.now + if back { n - 1 } else { 1 }) % n.max(1);
                    self.shown();
                    return true;
                }
                (VK_T, true) => {
                    self.act(Do::New);
                    return true;
                }
                (VK_W, true) => {
                    if let Some(id) = self.m.tab().map(|t| t.id) {
                        self.act(Do::Close(id));
                    }
                    return true;
                }
                (VK_B, true) => {
                    if !self.m.side {
                        self.act(Do::Side);
                    }
                    self.focus(Some(Do::Field(Field::Quick)));
                    return true;
                }
                (VK_OEM_PLUS | VK_ADD, _) => {
                    self.resize_text(1.0);
                    return true;
                }
                (VK_OEM_MINUS | VK_SUBTRACT, _) => {
                    self.resize_text(-1.0);
                    return true;
                }
                (VK_0 | VK_NUMPAD0, false) => {
                    self.resize_text(0.0);
                    return true;
                }
                _ => {}
            }
        }
        if let Some(f) = self.m.focus.clone() {
            match (&f, vk) {
                (_, VK_TAB) => self.walk(m.shift),
                (_, VK_ESCAPE) => self.focus(None),
                (Do::Field(Field::Quick), VK_RETURN) => match hosts::read(&self.m.quick.text) {
                    Some(h) => {
                        self.m.quick.set("");
                        self.connect(h);
                    }
                    None => self.say(tr("Type something like ssh user@host, ftp host or COM3 9600")),
                },
                (Do::Field(_), VK_RETURN) => self.act(Do::Go),
                (Do::Field(_), _) => return self.edit_key(vk, m),
                (_, VK_RETURN | VK_SPACE) => self.act(f),
                (_, VK_DOWN | VK_RIGHT) => self.walk(false),
                (_, VK_UP | VK_LEFT) => self.walk(true),
                _ => return false,
            }
            return true;
        }
        match self.m.tab().map(|t| &t.kind) {
            Some(Kind::Files(_)) => self.files_key(vk, m),
            Some(Kind::Screen(_)) if !sign || !matches!(vk.0, 0x30..=0x5A | 0xBA..=0xDF) => self.terminal_key(vk, m),
            Some(Kind::Form(_)) if vk == VK_TAB => {
                self.walk(m.shift);
                true
            }
            _ => false,
        }
    }
    fn terminal_key(&mut self, vk: VIRTUAL_KEY, m: Mods) -> bool {
        let Some(s) = self.m.screen() else { return false };
        if s.wire.is_none() && vk == VK_RETURN {
            self.act(Do::Again);
            return true;
        }
        let page = s.term.rows.saturating_sub(1).max(1) as isize;
        match (vk, m.ctrl, m.shift) {
            (VK_C | VK_INSERT, true, shift) if (shift && vk == VK_C) || s.selected().is_some() => {
                self.copy();
                self.m.screen().into_iter().for_each(|s| s.chosen = None);
                self.stale = true;
                return true;
            }
            (VK_V, true, true) | (VK_INSERT, false, true) => {
                self.paste();
                return true;
            }
            (VK_A, true, true) => {
                let low = s.term.first();
                s.chosen = Some(((low - s.term.above(), 0), (low + s.term.rows - 1, s.term.cols - 1)));
                self.stale = true;
                return true;
            }
            (VK_PRIOR, false, true) | (VK_NEXT, false, true) => {
                s.scroll(if vk == VK_PRIOR { -page } else { page });
                self.stale = true;
                return true;
            }
            (VK_SPACE, true, _) => {
                self.send(vec![0]);
                return true;
            }
            _ => {}
        }
        let k = match vk {
            VK_UP => Key::Up,
            VK_DOWN => Key::Down,
            VK_LEFT => Key::Left,
            VK_RIGHT => Key::Right,
            VK_HOME => Key::Home,
            VK_END => Key::End,
            VK_INSERT => Key::Insert,
            VK_DELETE => Key::Delete,
            VK_PRIOR => Key::PageUp,
            VK_NEXT => Key::PageDown,
            VK_RETURN => Key::Enter,
            VK_TAB => Key::Tab,
            VK_BACK => Key::Back,
            VK_ESCAPE => Key::Escape,
            v if (VK_F1.0..=VK_F12.0).contains(&v.0) => Key::F((v.0 - VK_F1.0 + 1) as u8),
            _ => return false,
        };
        let b = vt::key(k, m, &s.term.modes, 127);
        self.send(b);
        true
    }
    fn files_key(&mut self, vk: VIRTUAL_KEY, m: Mods) -> bool {
        let place = view::list_place(self.plan.content).h;
        let Some(f) = self.m.folder() else { return false };
        let (n, page) = (f.list.len(), (place / view::ROW) as usize);
        let to = match vk {
            VK_UP => f.last.saturating_sub(1),
            VK_DOWN if f.chosen.is_empty() => 0,
            VK_DOWN => f.last + 1,
            VK_PRIOR => f.last.saturating_sub(page),
            VK_NEXT => f.last + page,
            VK_HOME => 0,
            VK_END => n,
            VK_A if m.ctrl => {
                f.chosen = (0..n).collect();
                self.dirty = true;
                return true;
            }
            VK_RETURN => {
                let i = f.last;
                if f.chosen.contains(&i) {
                    self.open_entry(i);
                }
                return true;
            }
            VK_BACK => {
                self.act(Do::Up);
                return true;
            }
            VK_DELETE => {
                self.act(Do::Remove);
                return true;
            }
            VK_F2 => {
                self.act(Do::Rename);
                return true;
            }
            VK_F5 => {
                self.act(Do::Refresh);
                return true;
            }
            VK_TAB => {
                self.walk(m.shift);
                return true;
            }
            _ => return false,
        };
        if n > 0 {
            let to = to.min(n - 1);
            if m.shift {
                f.chosen.extend(f.last.min(to)..=f.last.max(to));
            } else {
                f.chosen = [to].into();
            }
            f.last = to;
            let y = to as f32 * view::ROW;
            f.scroll = f.scroll.min(y).max(y + view::ROW + 8.0 - place);
            self.dirty = true;
        }
        true
    }
    /// A key in a text field.
    fn edit_key(&mut self, vk: VIRTUAL_KEY, m: Mods) -> bool {
        let Some(f) = self.m.field() else { return false };
        let win = self.win;
        let secret = f == Field::Answer && self.m.question.as_ref().is_some_and(|q| q.secret);
        let Some(t) = self.m.draft_mut(f) else { return false };
        let ctrl = m.ctrl && !m.alt;
        match vk {
            VK_LEFT => t.go(if ctrl { Move::WordLeft } else { Move::Left }, m.shift),
            VK_RIGHT => t.go(if ctrl { Move::WordRight } else { Move::Right }, m.shift),
            VK_HOME => t.go(Move::Start, m.shift),
            VK_END => t.go(Move::End, m.shift),
            VK_BACK => t.delete(if ctrl { Move::WordLeft } else { Move::Left }),
            VK_DELETE => t.delete(if ctrl { Move::WordRight } else { Move::Right }),
            VK_A if ctrl => t.select_all(),
            VK_C | VK_X if ctrl => {
                let s = t.selected();
                // A password does not go anywhere else.
                if !s.is_empty() && !secret {
                    clipboard::write(win, &Clip::Text(s));
                    if vk == VK_X {
                        t.delete(Move::Left);
                    }
                }
            }
            VK_V if ctrl => {
                if let Some(s) = clipboard::text(win) {
                    t.insert(s.trim_end_matches(['\r', '\n']));
                }
            }
            _ => return false,
        }
        self.dirty = true;
        true
    }
    /// A sign, one half of it at a time if it is a rare one.
    fn typed(&mut self, u: u16, alt: bool) {
        if (0xD800..0xDC00).contains(&u) {
            self.high = u;
            return;
        }
        let pair = [std::mem::take(&mut self.high), u];
        let s = if (0xDC00..0xE000).contains(&u) { &pair[..] } else { &pair[1..] };
        let Some(Ok(c)) = char::decode_utf16(s.iter().copied()).next() else { return };
        if let Some(f) = self.m.field() {
            if !c.is_control() {
                self.m.draft_mut(f).into_iter().for_each(|t| t.insert(&c.to_string()));
                self.dirty = true;
            }
            return;
        }
        if self.m.typing() {
            let mut b = if alt { vec![0x1B] } else { vec![] };
            b.extend(c.to_string().bytes());
            return self.send(b);
        }
        // The first file whose name begins like that.
        let shown = view::list_place(self.plan.content).h;
        if let Some(f) = self.m.folder().filter(|_| c.is_alphanumeric()) {
            let (n, c) = (f.list.len(), c.to_lowercase().to_string());
            let from = f.last + !f.chosen.is_empty() as usize;
            if let Some(i) = (0..n).map(|i| (from + i) % n).find(|i| f.list[*i].name.to_lowercase().starts_with(&c)) {
                f.chosen = [i].into();
                f.last = i;
                let y = i as f32 * view::ROW;
                f.scroll = f.scroll.min(y).max(y + view::ROW + 8.0 - shown);
                self.dirty = true;
            }
        }
    }
    /// The window of an input method belongs next to the caret.
    fn place_ime(&mut self) {
        let k = self.scale;
        let (left, top, ..) = view::cells(&self.plan, &self.grid, k);
        let grid = self.grid;
        let field = self.m.field().and_then(|f| self.spots.iter().find(|s| s.act == Do::Field(f))).map(|s| (s.r.x + 12.0, s.r.y + 8.0));
        let at = field.or_else(|| {
            let (x, y) = self.m.screen()?.term.place();
            Some((left + x as f32 * grid.w, top + y as f32 * grid.h))
        });
        let Some((x, y)) = at else { return };
        unsafe {
            let h = hwnd(self.win);
            let c = ImmGetContext(h);
            if !c.is_invalid() {
                let p = POINT { x: (x * k) as i32, y: (y * k) as i32 };
                let _ = ImmSetCompositionWindow(c, &COMPOSITIONFORM { dwStyle: CFS_POINT, ptCurrentPos: p, rcArea: Default::default() });
                let _ = ImmReleaseContext(h, c);
            }
        }
    }
}

/// The window as a picture, with things in it that nobody has.
pub fn picture(gfx: &Rc<Gfx>, pal: Palette, what: &str, scale: f32) -> Option<(u32, u32, Vec<u8>)> {
    let mut m = Model::new(pal);
    let host = |name: &str, way, host: &str, user: &str| Host { name: name.into(), way, host: host.into(), user: user.into(), ..Default::default() };
    m.hosts.hosts = vec![
        host("Web server", Way::Ssh, "web.example.com", "deploy"),
        host("Photos", Way::Sftp, "nas.local", "anna"),
        host("Old printer", Way::Ftp, "192.168.1.40", ""),
        host("", Way::Telnet, "192.168.1.1", ""),
    ];
    let mut board = host("Board on the desk", Way::Serial, "", "");
    board.line.port = "COM4".into();
    m.hosts.hosts.push(board.clone());
    m.shells = vec![host("PowerShell", Way::Local, "", ""), host("Command Prompt", Way::Local, "", "")];
    m.ports = vec![("COM4".into(), "USB Serial Device".into())];
    m.putty = vec![Host::default(); 3];
    let (w, h) = (1120.0, 720.0);
    let grid = gfx.shared.grid(m.size, scale).ok()?;
    let tab = |m: &mut Model, h: &Host, kind, state| {
        m.tabs.push(Tab { id: m.tabs.len() as u64 + 1, host: h.clone(), kind, state });
        m.now = m.tabs.len() - 1;
    };
    let (web, photos) = (m.hosts.hosts[0].clone(), m.hosts.hosts[1].clone());
    let screen = |m: &Model| {
        let (_, _, cols, rows) = view::cells(&view::plan(m, w, h), &grid, scale);
        let mut s = Screen::new(cols, rows, &m.pal);
        // Git may have changed the ends of the lines.
        s.term.feed(include_str!("sample.txt").replace('\r', "").replace('\n', "\r\n").as_bytes());
        Kind::Screen(Box::new(s))
    };
    match what {
        "ssh" | "small" => {
            let (s, t) = (screen(&m), screen(&m));
            tab(&mut m, &photos, Kind::Files(Box::default()), State::Open);
            tab(&mut m, &board, t, State::Ended("COM4".into()));
            tab(&mut m, &web, s, State::Open);
        }
        "ended" => {
            let s = screen(&m);
            tab(&mut m, &web, s, State::Ended(tr("It ended with code {}").replace("{}", "255")));
        }
        "files" | "delete" | "rename" => {
            let e = |name: &str, folder, size| Entry { name: name.into(), folder, size, time: 1_790_000_000, link: false };
            let list = vec![
                e("2025", true, 0),
                e("2026", true, 0),
                e("Garden", true, 0),
                e("beach at noon.jpg", false, 4_812_331),
                e("beach.jpg", false, 3_902_113),
                e("list.txt", false, 912),
                e("mountains.mp4", false, 812_902_113),
            ];
            let mut f = Folder { path: "/volume1/photos".into(), list, chosen: [4].into(), ..Default::default() };
            f.going = (what == "files").then(|| ("mountains.mp4".to_string(), 312_902_113, 812_902_113));
            tab(&mut m, &photos, Kind::Files(Box::new(f)), State::Open);
            let ask = |title: String, text: &str, field: bool, yes: &str, bad| Question {
                title,
                text: text.into(),
                field: field.then(|| smooth_core::edit::TextBox::new("beach.jpg")),
                secret: false,
                yes: yes.into(),
                no: tr("Cancel").into(),
                bad,
                then: Then::Quit,
            };
            match what {
                "delete" => m.question = Some(ask(tr("Delete {}?").replace("{}", "beach.jpg"), tr("The other computer has no recycle bin, so this cannot be undone."), false, tr("Delete"), true)),
                "rename" => {
                    m.question = Some(ask(tr("Rename").into(), "", true, tr("Rename"), false));
                    m.focus = Some(Do::Field(Field::Answer));
                }
                _ => {}
            }
        }
        "form" | "serial" | "ftp" => {
            let h = match what {
                "form" => Host { key: r"C:\Users\anna\.ssh\id_ed25519".into(), jump: "anna@gate.example.com".into(), tunnels: vec!["L8080:localhost:80".into()], ..web },
                "serial" => board,
                _ => m.hosts.hosts[2].clone(),
            };
            tab(&mut m, &h, Kind::Form(Box::new(Form::new(&h, (what != "ftp").then_some(0)))), State::Open);
        }
        "ask" | "known" => {
            m.asking = true;
            let sure = what == "known";
            let text = if sure {
                "The authenticity of host 'web.example.com (203.0.113.7)' can't be established.\nED25519 key fingerprint is SHA256:uNiVztksCsDhcc0u9e8BrUJJtkzGUSSBTJ6eUBTJtUk.\nThis key is not known by any other names\nAre you sure you want to continue connecting (yes/no/[fingerprint])?"
            } else {
                "deploy@web.example.com's password"
            };
            m.question = Some(Question {
                title: if sure { tr("Trust this computer?") } else { tr("Password") }.into(),
                text: text.into(),
                field: (!sure).then(|| smooth_core::edit::TextBox::new("not a real one")),
                secret: true,
                yes: if sure { tr("Connect") } else { tr("Continue") }.into(),
                no: tr("Cancel").into(),
                bad: false,
                then: Then::Answer,
            });
            m.focus = (!sure).then_some(Do::Field(Field::Answer));
        }
        _ => return None,
    }
    let (w, h) = match &m.question {
        Some(q) if m.asking => (460.0, view::question_height(&gfx.shared, q, 460.0)),
        _ if what == "small" => (560.0, 360.0),
        _ => (w, h),
    };
    let plan = view::plan(&m, w, h);
    let (x, y, ..) = view::cells(&plan, &grid, scale);
    let rows = match m.tab() {
        Some(Tab { kind: Kind::Screen(s), .. }) => s.rows(true),
        _ => vec![],
    };
    let (pw, ph) = ((w * scale) as u32, (h * scale) as u32);
    let bgra = gfx
        .offscreen(pw, ph, scale, |p| {
            let mut b = Board::new(p, &m);
            view::draw(&mut b, &plan, &|p| rows.iter().enumerate().for_each(|(i, r)| view::row(p, &pal, &grid, (x, y + i as f32 * grid.h), plan.content, r)));
        })
        .ok()?;
    Some((pw, ph, bgra))
}

/// Let somebody choose files, on a thread of its own.
fn pick(many: bool) -> Vec<PathBuf> {
    use windows::Win32::System::Com::*;
    let go = || unsafe {
        CoUninitialize();
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL)?;
        d.SetOptions(d.GetOptions()? | FOS_FORCEFILESYSTEM | if many { FOS_ALLOWMULTISELECT } else { FILEOPENDIALOGOPTIONS(0) })?;
        d.Show(None)?;
        let all = d.GetResults()?;
        (0..all.GetCount()?).map(|i| Ok(PathBuf::from(util::take(all.GetItemAt(i)?.GetDisplayName(SIGDN_FILESYSPATH)?)))).collect::<Result<Vec<_>>>()
    };
    go().unwrap_or_default()
}

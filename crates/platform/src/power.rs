//! Battery, power modes and plans, screen brightness.
use crate::Post;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::System::Power::*;
use windows::Win32::System::IO::DeviceIoControl;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Battery {
    pub percent: u8,
    pub charging: bool,
    pub plugged: bool,
    pub saver: bool,
    pub minutes: Option<u32>,
}
pub fn battery() -> Option<Battery> {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s).ok()? };
    // 128: no battery; 255: unknown.
    (s.BatteryFlag & 128 == 0 && s.BatteryFlag != 255 && s.BatteryLifePercent <= 100).then_some(Battery {
        percent: s.BatteryLifePercent,
        charging: s.BatteryFlag & 8 != 0,
        plugged: s.ACLineStatus == 1,
        saver: s.SystemStatusFlag == 1,
        minutes: (s.BatteryLifeTime != u32::MAX).then_some(s.BatteryLifeTime / 60),
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Efficiency,
    Balanced,
    Performance,
}
const EFFICIENCY: GUID = GUID::from_u128(0x961cc777_2547_4f9d_8174_7d86181b8a7a);
const BETTER: GUID = GUID::from_u128(0x3af9b8d9_7c97_431d_ad78_34a8bfea439f);
const BEST: GUID = GUID::from_u128(0xded574b5_45a0_4f42_8737_46345c09c238);

fn powrprof(name: PCSTR) -> Option<unsafe extern "system" fn() -> isize> {
    static DLL: OnceLock<Option<isize>> = OnceLock::new();
    let h = (*DLL.get_or_init(|| unsafe { LoadLibraryExW(w!("powrprof.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok().map(|h| h.0 as isize) }))?;
    unsafe { GetProcAddress(HMODULE(h as _), name) }
}
/// The slider in Windows' power settings. `None` when the current plan has no modes.
pub fn mode() -> Option<Mode> {
    unsafe {
        let f: unsafe extern "system" fn(*mut GUID) -> u32 = std::mem::transmute(powrprof(s!("PowerGetEffectiveOverlayScheme"))?);
        let mut g = GUID::zeroed();
        (f(&mut g) == 0).then_some(match g {
            EFFICIENCY => Mode::Efficiency,
            BEST | BETTER => Mode::Performance,
            _ => Mode::Balanced,
        })
    }
}
fn set_mode(m: Mode) {
    unsafe {
        let Some(f) = powrprof(s!("PowerSetActiveOverlayScheme")) else { return };
        let f: unsafe extern "system" fn(*const GUID) -> u32 = std::mem::transmute(f);
        f(&match m {
            Mode::Efficiency => EFFICIENCY,
            Mode::Balanced => GUID::zeroed(),
            Mode::Performance => BEST,
        });
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub id: u128,
    pub name: String,
    pub active: bool,
}
pub fn plans() -> Vec<Plan> {
    unsafe {
        let mut p = std::ptr::null_mut();
        let active = if PowerGetActiveScheme(None, &mut p).is_ok() && !p.is_null() {
            let g = *p;
            let _ = LocalFree(Some(HLOCAL(p as _)));
            g
        } else {
            GUID::zeroed()
        };
        let mut out = vec![];
        for i in 0.. {
            let (mut g, mut n) = (GUID::zeroed(), 16u32);
            if PowerEnumerate(None, None, None, ACCESS_SCHEME, i, Some(&mut g as *mut _ as _), &mut n).is_err() {
                break;
            }
            let (mut b, mut n) = ([0u16; 256], 512u32);
            if PowerReadFriendlyName(None, Some(&g), None, None, Some(b.as_mut_ptr() as _), &mut n).is_ok() {
                out.push(Plan { id: g.to_u128(), name: crate::util::text(&b), active: g == active });
            }
        }
        out
    }
}
fn set_plan(id: u128) {
    let _ = unsafe { PowerSetActiveScheme(None, Some(&GUID::from_u128(id))) };
}

#[derive(Clone, Copy, Debug)]
pub enum Pick {
    Refresh,
    Mode(Mode),
    Plan(u128),
}
/// Sets and tells the mode and the plans away from the interface: Windows takes a third of a second to say which mode is on.
pub fn schemes(post: Post<(Option<Mode>, Vec<Plan>)>) -> Sender<Pick> {
    let (tx, rx) = channel::<Pick>();
    crate::util::thread("schemes", move || {
        let mut next = rx.recv().ok();
        while let Some(first) = next {
            for p in std::iter::once(first).chain(rx.try_iter()) {
                match p {
                    Pick::Refresh => {}
                    Pick::Mode(m) => set_mode(m),
                    Pick::Plan(id) => set_plan(id),
                }
            }
            let now = (mode(), plans());
            // What was picked meanwhile makes this answer an old one.
            next = rx.try_recv().ok();
            if next.is_none() {
                post(now);
                next = rx.recv().ok();
            }
        }
    });
    tx
}

/// One screen whose brightness can be changed, 0–1.
#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    pub monitor: isize,
    pub level: f32,
}
#[derive(Clone, Copy, Debug)]
pub enum Cmd {
    /// Ask every screen again.
    Refresh,
    Set(isize, f32),
    /// Say what the screens were last known to have, without asking them: after the slider is let go of,
    /// so that it never stays where a screen did not follow.
    Tell,
}

const QUERY: u32 = 0x23_0498;
const SET: u32 = 0x23_049C;
fn ac_plugged() -> Option<bool> {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s).ok()? };
    match s.ACLineStatus {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}
fn panel_level(b: [u8; 3], plugged: Option<bool>) -> f32 {
    let raw = match b[0] {
        1 => b[1],
        2 => b[2],
        _ => {
            if plugged == Some(false) {
                b[2]
            } else {
                b[1]
            }
        }
    };
    raw.min(100) as f32 / 100.0
}
/// The laptop's own panel: the way every driver knew for twenty years, then the way Windows itself goes today.
/// Some newer laptops only answer the second.
fn panel(set: Option<f32>) -> Option<f32> {
    panel_by_driver(set).or_else(|| panel_by_wmi(set))
}
/// Ask WMI, as the Settings app does. `None` on a computer without a panel of its own, where there is nobody to answer.
fn panel_by_wmi(set: Option<f32>) -> Option<f32> {
    use windows::Win32::System::Com::*;
    use windows::Win32::System::Variant::VARIANT;
    use windows::Win32::System::Wmi::*;
    unsafe {
        let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER).ok()?;
        let wmi = locator.ConnectServer(&BSTR::from(r"ROOT\WMI"), &BSTR::new(), &BSTR::new(), &BSTR::new(), 0, &BSTR::new(), None).ok()?;
        // WMI answers in the name of whoever asks.
        CoSetProxyBlanket(&wmi, 10, 0, None, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE, None, EOAC_NONE).ok()?;
        let all = |class: &str| -> Vec<IWbemClassObject> {
            let Ok(list) = wmi.ExecQuery(&BSTR::from("WQL"), &BSTR::from(format!("SELECT * FROM {class} WHERE Active = TRUE")), WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY, None) else {
                return vec![];
            };
            let mut out = vec![];
            loop {
                let (mut one, mut n) = ([None], 0u32);
                // Two seconds: a driver that does not answer must not hold the slider of the other screens back for good.
                if list.Next(2000, &mut one, &mut n).is_err() || n == 0 {
                    return out;
                }
                out.extend(one[0].take());
            }
        };
        match set {
            None => {
                let o = all("WmiMonitorBrightness").into_iter().next()?;
                let mut v = VARIANT::default();
                o.Get(w!("CurrentBrightness"), 0, &mut v, None, None).ok()?;
                Some((i32::try_from(&v).ok()?.clamp(0, 100)) as f32 / 100.0)
            }
            Some(level) => {
                let level = level.clamp(0.0, 1.0);
                let mut class = None;
                wmi.GetObject(&BSTR::from("WmiMonitorBrightnessMethods"), Default::default(), None, Some(&mut class), None).ok()?;
                let (mut takes, mut gives) = (None, None);
                class?.GetMethod(w!("WmiSetBrightness"), 0, &mut takes, &mut gives).ok()?;
                let ask = takes?.SpawnInstance(0).ok()?;
                // At once, and for good: a timeout would bring the old brightness back.
                ask.Put(w!("Timeout"), 0, &VARIANT::from(0i32), 0).ok()?;
                ask.Put(w!("Brightness"), 0, &VARIANT::from((level * 100.0).round() as i32), 0).ok()?;
                let mut done = None;
                for o in all("WmiMonitorBrightnessMethods") {
                    let mut path = VARIANT::default();
                    if o.Get(w!("__PATH"), 0, &mut path, None, None).is_ok() {
                        if let Ok(path) = BSTR::try_from(&path) {
                            if wmi.ExecMethod(&path, &BSTR::from("WmiSetBrightness"), Default::default(), None, &ask, None, None).is_ok() {
                                done = Some(level);
                            }
                        }
                    }
                }
                done
            }
        }
    }
}
fn panel_by_driver(set: Option<f32>) -> Option<f32> {
    unsafe {
        let h = CreateFileW(w!(r"\\.\LCD"), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, Default::default(), None).ok()?;
        let mut n = 0u32;
        let r = if let Some(v) = set {
            let v = v.clamp(0.0, 1.0);
            let p = (v * 100.0).round() as u8;
            let b = [3u8, p, p];
            DeviceIoControl(h, SET, Some(b.as_ptr() as _), 3, None, 0, Some(&mut n), None).ok().map(|_| v)
        } else {
            let mut b = [0u8; 3];
            DeviceIoControl(h, QUERY, None, 0, Some(b.as_mut_ptr() as _), 3, Some(&mut n), None).ok().filter(|_| n == 3).map(|_| panel_level(b, ac_plugged()))
        };
        let _ = CloseHandle(h);
        r
    }
}
/// What a monitor needs between two commands over its cable. The standard asks for 40 to 50 ms; one sent
/// sooner is not answered, and Windows does not wait by itself.
const GAP: Duration = Duration::from_millis(60);
/// A monitor may not answer the first time even then. Five tries got through to every one that answers at all.
const TRIES: usize = 5;
/// The number of the brightness in the language monitors speak.
const LUMINANCE: u8 = 0x10;

/// What is remembered of a monitor on a cable: the range of its brightness and where it stood last. Reading it
/// takes long and fails often, so it is only read when the list is made, and never before the slider moves it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Wire {
    lo: u32,
    hi: u32,
    level: f32,
    /// The older way of asking was the one that got an answer.
    plain: bool,
}
impl Wire {
    fn of(lo: u32, now: u32, hi: u32, plain: bool) -> Option<Wire> {
        (hi > lo).then(|| Wire { lo, hi, level: (now.clamp(lo, hi) - lo) as f32 / (hi - lo) as f32, plain })
    }
    fn value(&self, level: f32) -> u32 {
        self.lo + ((self.hi - self.lo) as f32 * level.clamp(0.0, 1.0)).round() as u32
    }
}
/// Ask until there is an answer, keeping the pause the monitor needs since whatever was sent to it last.
fn patiently<T>(last: &mut Option<Instant>, tries: usize, mut ask: impl FnMut() -> Option<T>) -> Option<T> {
    for _ in 0..tries {
        if let Some(wait) = last.and_then(|t| GAP.checked_sub(t.elapsed())) {
            std::thread::sleep(wait);
        }
        let answer = ask();
        *last = Some(Instant::now());
        if answer.is_some() {
            return answer;
        }
    }
    None
}
/// The monitors behind a screen: more than one when it is duplicated.
fn on_cable<T>(m: isize, f: impl FnOnce(&[HANDLE]) -> T) -> Option<T> {
    unsafe {
        let m = HMONITOR(m as _);
        let mut n = 0;
        GetNumberOfPhysicalMonitorsFromHMONITOR(m, &mut n).ok()?;
        let mut v = vec![PHYSICAL_MONITOR::default(); n as usize];
        GetPhysicalMonitorsFromHMONITOR(m, &mut v).ok()?;
        let handles: Vec<HANDLE> = v.iter().map(|p| p.hPhysicalMonitor).collect();
        let out = f(&handles);
        let _ = DestroyPhysicalMonitors(&v);
        Some(out)
    }
}
/// Everything that goes over the cables, with what it has learned about each monitor.
#[derive(Default)]
struct Cables {
    known: HashMap<isize, Wire>,
    /// Monitors that never answered: televisions, adapters, DDC/CI switched off in their menu. They are asked once
    /// each time, not five times, or they would hold the others back.
    silent: HashSet<isize>,
    last: Option<Instant>,
}
impl Cables {
    /// Read the brightness of a monitor. What it said last stands when it does not answer this time.
    fn read(&mut self, m: isize) -> Option<f32> {
        let tries = if self.silent.contains(&m) { 1 } else { TRIES };
        let last = &mut self.last;
        let fresh = on_cable(m, |all| {
            let mut out = None;
            for h in all {
                let direct = patiently(last, tries, || unsafe {
                    let (mut now, mut hi) = (0, 0);
                    (GetVCPFeatureAndVCPFeatureReply(*h, LUMINANCE, None, &mut now, Some(&mut hi)) != 0).then(|| Wire::of(0, now, hi, false)).flatten()
                });
                // Some monitors only answer the question Windows asks its own way.
                let plain = || {
                    patiently(last, 1, || unsafe {
                        let (mut lo, mut now, mut hi) = (0, 0, 0);
                        (GetMonitorBrightness(*h, &mut lo, &mut now, &mut hi) != 0).then(|| Wire::of(lo, now, hi, true)).flatten()
                    })
                };
                out = direct.or_else(plain).or(out);
            }
            out
        })
        .flatten();
        match fresh {
            Some(w) => {
                self.silent.remove(&m);
                self.known.insert(m, w);
            }
            None if !self.known.contains_key(&m) => {
                self.silent.insert(m);
            }
            None => {}
        }
        self.known.get(&m).map(|w| w.level)
    }
    /// Set it. `None` when the monitor did not take it, so that nothing is shown that is not so.
    fn set(&mut self, m: isize, level: f32) -> Option<f32> {
        if !self.known.contains_key(&m) {
            self.read(m)?;
        }
        let w = *self.known.get(&m)?;
        let value = w.value(level);
        let last = &mut self.last;
        let took = on_cable(m, |all| {
            let mut any = false;
            for h in all {
                any |= patiently(last, TRIES, || unsafe { (if w.plain { SetMonitorBrightness(*h, value) } else { SetVCPFeature(*h, LUMINANCE, value) } != 0).then_some(()) }).is_some();
            }
            any
        })?;
        took.then(|| {
            self.known.insert(m, Wire { level, ..w });
            level
        })
    }
    /// Forget the monitors that are gone, and what was said about those that stay silent: one may have been switched on.
    fn keep(&mut self, there: &[isize]) {
        self.known.retain(|m, _| there.contains(m));
        self.silent.retain(|m| there.contains(m));
    }
    fn level(&mut self, m: isize, set: Option<f32>) -> Option<f32> {
        match set {
            Some(v) => self.set(m, v),
            None => self.read(m),
        }
    }
}

/// Is a screen wired into the computer itself, going by how Windows says it is connected?
fn built_in(t: DISPLAYCONFIG_VIDEO_OUTPUT_TECHNOLOGY) -> bool {
    [DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_LVDS, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_UDI_EMBEDDED].contains(&t)
}
/// The names (`\\.\DISPLAY1`) of the screens in use that are built in. `None` when Windows does not say.
fn built_in_names() -> Option<Vec<String>> {
    unsafe {
        let (mut np, mut nm) = (0, 0);
        GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm).ok().ok()?;
        let (mut paths, mut modes) = (vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize], vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize]);
        QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut np, paths.as_mut_ptr(), &mut nm, modes.as_mut_ptr(), None).ok().ok()?;
        paths.truncate(np as usize);
        let mut out = vec![];
        for p in paths.iter().filter(|p| built_in(p.targetInfo.outputTechnology)) {
            let mut n = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
            n.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
            n.header.size = size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32;
            n.header.adapterId = p.sourceInfo.adapterId;
            n.header.id = p.sourceInfo.id;
            if DisplayConfigGetDeviceInfo(&mut n.header) == 0 {
                out.push(crate::util::text(&n.viewGdiDeviceName));
            }
        }
        Some(out)
    }
}
/// The monitor that is the laptop's own panel. It need not be the main one: with a big screen on the desk it seldom is.
fn own_panel(all: &[crate::util::Monitor], names: Option<&[String]>) -> Option<isize> {
    match names {
        Some(n) => all.iter().find(|m| n.contains(&m.name)).map(|m| m.id),
        None => all.iter().find(|m| m.primary || all.len() == 1).map(|m| m.id),
    }
}

/// Windows counts the brightness of ordinary content on an HDR screen in thousandths of 80 nits.
/// Its own slider has a hundred steps, from 80 to 480 nits.
const DIMMEST: u32 = 1000;
const STEP: u32 = 50;
fn level_of(white: u32) -> f32 {
    (white.saturating_sub(DIMMEST) as f32 / STEP as f32 / 100.0).min(1.0)
}
fn white_of(level: f32) -> u32 {
    DIMMEST + STEP * (level.clamp(0.0, 1.0) * 100.0).round() as u32
}

/// `DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO_2`, which tells HDR from a wide range of colours.
#[repr(C)]
struct ColorInfo {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    flags: u32,
    encoding: u32,
    bits: u32,
    mode: u32,
}
#[repr(C)]
struct SetWhite {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    white: u32,
    last: u8,
}
const COLOR_INFO: i32 = 15;
const HDR: u32 = 2;
/// Not documented, though Twinkle Tray uses it too. So the answer is always checked.
const SET_WHITE: i32 = 0xFFFF_FFEE_u32 as i32;
static REFUSED: AtomicBool = AtomicBool::new(false);

fn header<T>(kind: i32, t: &DISPLAYCONFIG_PATH_TARGET_INFO) -> DISPLAYCONFIG_DEVICE_INFO_HEADER {
    DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: DISPLAYCONFIG_DEVICE_INFO_TYPE(kind), size: size_of::<T>() as u32, adapterId: t.adapterId, id: t.id }
}
/// Whether a target shows HDR right now. Versions of Windows without the newer question only know "advanced colour".
fn shows_hdr(t: &DISPLAYCONFIG_PATH_TARGET_INFO) -> bool {
    unsafe {
        let mut c = ColorInfo { header: header::<ColorInfo>(COLOR_INFO, t), flags: 0, encoding: 0, bits: 0, mode: 0 };
        if DisplayConfigGetDeviceInfo(&mut c.header) == 0 {
            return c.mode == HDR;
        }
        let kind = DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO.0;
        let mut c = DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO { header: header::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>(kind, t), ..Default::default() };
        DisplayConfigGetDeviceInfo(&mut c.header) == 0 && c.Anonymous.value & 2 != 0
    }
}
/// The targets behind a screen on a cable that shows HDR; more than one when it is duplicated.
fn hdr_targets(m: isize) -> Vec<DISPLAYCONFIG_PATH_TARGET_INFO> {
    let Some(screen) = crate::util::monitors().into_iter().find(|s| s.id == m) else { return vec![] };
    unsafe {
        let (mut n, mut k) = (0, 0);
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut n, &mut k) != ERROR_SUCCESS {
            return vec![];
        }
        let (mut paths, mut modes) = (vec![DISPLAYCONFIG_PATH_INFO::default(); n as usize], vec![DISPLAYCONFIG_MODE_INFO::default(); k as usize]);
        if QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut n, paths.as_mut_ptr(), &mut k, modes.as_mut_ptr(), None) != ERROR_SUCCESS {
            return vec![];
        }
        paths.truncate(n as usize);
        let here = |p: &DISPLAYCONFIG_PATH_INFO| {
            let header = DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
                adapterId: p.sourceInfo.adapterId,
                id: p.sourceInfo.id,
            };
            let mut s = DISPLAYCONFIG_SOURCE_DEVICE_NAME { header, ..Default::default() };
            DisplayConfigGetDeviceInfo(&mut s.header) == 0 && crate::util::text(&s.viewGdiDeviceName) == screen.name
        };
        // The panel of a laptop keeps its own brightness, with HDR too.
        paths.iter().filter(|p| here(p)).map(|p| p.targetInfo).filter(|t| !built_in(t.outputTechnology) && shows_hdr(t)).collect()
    }
}
/// A screen that shows HDR. Some of them take a brightness over the cable and then do nothing with it, so
/// this is the one Windows has for ordinary content, as in Settings → Display → HDR.
fn hdr(m: isize, set: Option<f32>) -> Option<f32> {
    if REFUSED.load(Ordering::Relaxed) {
        return None;
    }
    let mut out = None;
    for t in hdr_targets(m) {
        unsafe {
            if let Some(v) = set {
                let s = SetWhite { header: header::<SetWhite>(SET_WHITE, &t), white: white_of(v), last: 1 };
                if DisplayConfigSetDeviceInfo(&s.header) != 0 {
                    REFUSED.store(true, Ordering::Relaxed);
                    return None;
                }
                out = set;
            } else {
                let kind = DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL.0;
                let mut w = DISPLAYCONFIG_SDR_WHITE_LEVEL { header: header::<DISPLAYCONFIG_SDR_WHITE_LEVEL>(kind, &t), ..Default::default() };
                if DisplayConfigGetDeviceInfo(&mut w.header) == 0 {
                    out = Some(level_of(w.SDRWhiteLevel));
                }
            }
        }
    }
    out
}

/// The laptop panel is asked as such first; everything else only by way of its own cable, never by way of the panel.
fn level(cables: &mut Cables, m: isize, own: Option<isize>, set: Option<f32>) -> Option<f32> {
    (own == Some(m)).then(|| panel(set)).flatten().or_else(|| hdr(m, set)).or_else(|| cables.level(m, set))
}

pub fn brightness(post: Post<Vec<Screen>>) -> Sender<Cmd> {
    let (tx, rx) = channel::<Cmd>();
    crate::util::thread("brightness", move || {
        let mut screens: Vec<Screen> = vec![];
        let mut cables = Cables::default();
        let own = |all: &[crate::util::Monitor]| own_panel(all, built_in_names().as_deref());
        while let Ok(first) = rx.recv() {
            // A dragged slider sends many values; only the last one for each screen matters.
            let (mut look, mut tell, mut set) = (false, false, vec![]);
            for c in std::iter::once(first).chain(rx.try_iter()) {
                match c {
                    Cmd::Refresh => look = true,
                    Cmd::Tell => tell = true,
                    Cmd::Set(m, v) => {
                        set.retain(|s: &(isize, f32)| s.0 != m);
                        set.push((m, v.clamp(0.0, 1.0)));
                    }
                }
            }
            let mine = if set.is_empty() { None } else { own(&crate::util::monitors()) };
            let mut refused = false;
            for (m, v) in set {
                match level(&mut cables, m, mine, Some(v)) {
                    Some(v) => {
                        if let Some(s) = screens.iter_mut().find(|s| s.monitor == m) {
                            s.level = v;
                        }
                    }
                    None => refused = true,
                }
            }
            // A screen that did not take its brightness shows the one it has.
            if (refused || tell) && !look {
                post(screens.clone());
            }
            if look {
                let all = crate::util::monitors();
                cables.keep(&all.iter().map(|m| m.id).collect::<Vec<_>>());
                let mine = own(&all);
                screens = all.iter().filter_map(|m| level(&mut cables, m.id, mine, None).map(|level| Screen { monitor: m.id, level })).collect();
                post(screens.clone());
            }
        }
    });
    tx
}

/// Keep the computer and its screen awake, or let them rest again. Windows counts this for the thread that asks,
/// so it is always the same one that does.
pub fn awake(on: bool) {
    use windows::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED};
    unsafe {
        SetThreadExecutionState(if on { ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn screen(id: isize, name: &str, primary: bool) -> crate::util::Monitor {
        crate::util::Monitor { id, name: name.into(), x: 0, y: 0, w: 1920, h: 1200, scale: 1.0, primary }
    }
    #[test]
    fn the_laptop_panel_need_not_be_the_main_screen() {
        let desk = [screen(1, "D2", true), screen(2, "D1", false)];
        assert_eq!(own_panel(&desk, Some(&["D1".to_string()])), Some(2));
        assert_eq!(own_panel(&desk, Some(&[])), None, "lid shut, or a desktop computer");
        assert_eq!(own_panel(&desk, None), Some(1));
        assert_eq!(own_panel(&desk[1..], None), Some(2));
    }
    #[test]
    fn brightness_of_an_hdr_screen_is_that_of_the_windows_slider() {
        assert_eq!((level_of(1000), level_of(3500), level_of(6000)), (0.0, 0.5, 1.0));
        assert_eq!((white_of(0.0), white_of(0.5), white_of(1.0)), (1000, 3500, 6000));
        assert_eq!((level_of(0), level_of(9000), white_of(-1.0), white_of(2.0)), (0.0, 1.0, 1000, 6000));
        for n in 0..=100 {
            assert_eq!(white_of(level_of(1000 + 50 * n)), 1000 + 50 * n);
        }
    }
    #[test]
    fn panel_brightness_follows_policy_and_power_source() {
        assert_eq!((panel_level([1, 30, 70], Some(true)), panel_level([1, 30, 70], Some(false)), panel_level([1, 30, 70], None)), (0.3, 0.3, 0.3));
        assert_eq!((panel_level([2, 30, 70], Some(true)), panel_level([2, 30, 70], Some(false)), panel_level([2, 30, 70], None)), (0.7, 0.7, 0.7));
        assert_eq!((panel_level([3, 30, 70], Some(true)), panel_level([3, 30, 70], Some(false)), panel_level([3, 30, 70], None)), (0.3, 0.7, 0.3));
        assert_eq!((panel_level([1, 150, 20], Some(false)), panel_level([2, 20, 255], Some(true))), (1.0, 1.0));
        assert_eq!((panel_level([3, 200, 120], Some(true)), panel_level([3, 200, 120], Some(false)), panel_level([3, 200, 120], None)), (1.0, 1.0, 1.0));
    }
    #[test]
    fn a_monitor_is_asked_again_and_never_too_soon() {
        // The third try gets through, and between two tries there is the pause the monitor needs.
        let (mut last, mut n) = (None, 0);
        let began = Instant::now();
        let got = patiently(&mut last, TRIES, || {
            n += 1;
            (n == 3).then_some(7)
        });
        assert_eq!((got, n), (Some(7), 3));
        assert!(began.elapsed() >= GAP * 2);
        // What comes next waits too, though it is another question.
        let t = Instant::now();
        assert_eq!(patiently(&mut last, 1, || Some(())), Some(()));
        assert!(t.elapsed() >= GAP - Duration::from_millis(5));
        // And there is an end to asking.
        let mut n = 0;
        assert_eq!(
            patiently::<()>(&mut None, TRIES, || {
                n += 1;
                None
            }),
            None
        );
        assert_eq!(n, TRIES);
    }
    #[test]
    fn a_monitor_has_its_own_range_of_brightness() {
        let w = Wire::of(0, 14, 100, false).unwrap();
        assert_eq!((w.level, w.value(0.0), w.value(0.5), w.value(1.0), w.value(7.0)), (0.14, 0, 50, 100, 100));
        let w = Wire::of(20, 50, 80, true).unwrap();
        assert_eq!((w.level, w.value(0.0), w.value(0.25), w.value(1.0)), (0.5, 20, 35, 80));
        // A monitor that did not answer says nothing at all, or a range of nothing. Neither is a brightness.
        assert_eq!((Wire::of(0, 0, 0, false), Wire::of(50, 50, 50, true), Wire::of(10, 5, 0, false)), (None, None, None));
        assert_eq!(Wire::of(10, 3, 20, true).unwrap().level, 0.0);
    }
    #[test]
    fn a_silent_monitor_is_not_asked_five_times_again() {
        // Nothing behind this number: it never answers.
        let mut c = Cables::default();
        assert_eq!((c.read(-1), c.set(-1, 0.5)), (None, None));
        assert!(c.silent.contains(&-1) && c.known.is_empty());
        c.keep(&[1, 2]);
        assert!(c.silent.is_empty());
        // What a monitor said stands when it is silent for once, and goes with the monitor.
        c.known.insert(-1, Wire::of(0, 30, 100, false).unwrap());
        assert_eq!(c.read(-1), Some(0.3));
        assert!(!c.silent.contains(&-1));
        c.keep(&[1]);
        assert_eq!(c.read(-1), None);
    }
    #[test]
    fn a_computer_without_a_panel_has_no_brightness_of_one() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        // With a panel it is a level; without one there is nobody to answer, and that is not an error.
        assert!(panel_by_wmi(None).is_none_or(|v| (0.0..=1.0).contains(&v)));
    }
    #[test]
    #[ignore = "moves the brightness of the monitors one step and back"]
    fn a_monitor_on_a_cable_follows_and_says_so() {
        for m in crate::util::monitors() {
            let mut c = Cables::default();
            let Some(was) = c.read(m.id) else {
                println!("{}: no brightness over its cable", m.name);
                continue;
            };
            let to = if was < 0.5 { was + 0.02 } else { was - 0.02 };
            let t = Instant::now();
            assert_eq!(c.set(m.id, to), Some(to));
            let took = t.elapsed();
            // Another memory, so that the monitor itself is asked.
            let seen = Cables::default().read(m.id).unwrap();
            let back = c.set(m.id, was);
            let again = Cables::default().read(m.id);
            println!("{}: {was} -> {to}, monitor says {seen}, in {took:?}; back {back:?}, monitor says {again:?}", m.name);
            assert!((seen - to).abs() < 0.011, "{seen} is not {to}");
            assert_eq!(back, Some(was));
            assert!((again.unwrap() - was).abs() < 0.011);
        }
    }
    #[test]
    fn structures_have_the_size_windows_expects() {
        assert_eq!((size_of::<ColorInfo>(), size_of::<SetWhite>()), (36, 28));
    }
}

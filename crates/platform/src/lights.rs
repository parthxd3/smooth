//! The lights of the computer. Every kind of device has a driver here, and every driver that found something a thread
//! of its own, which sleeps as long as nothing moves. Nothing is kept by the hardware: after a restart it is as it was.
//!
//! - Motherboards by Gigabyte, with the headers for fans and strips, over USB.
//! - Graphics cards by Gigabyte that are known to have it, through NVIDIA's driver.
//! - Razer's devices over USB, or through the service that comes with them while Synapse runs, so that the two do not fight.
//! - Everything OpenRGB knows, if it runs. That is the way to memory, which only drivers in the kernel can reach.
use crate::Post;
use smooth_core::light::{self, board, card, chroma, openrgb, razer, Effect, Feel, Look, Outside, Rgb};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Devices::HumanInterfaceDevice::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Board,
    /// Fans, strips and the lights of a case, on header 1 or 2 of the board.
    Header(u8),
    Card,
    Memory,
    Cooler,
    Strip,
    Keyboard,
    Mouse,
    Headset,
    Case,
    Other,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    /// The same every time, to remember what was chosen for it.
    pub id: String,
    pub name: String,
    pub kind: Kind,
    /// Where each lamp is, from 0 at the left to 1 at the right.
    pub places: Vec<f32>,
}
/// What all lights are to do.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub look: Look,
    /// Devices with something else, by their id. `None`: hands off.
    pub own: HashMap<String, Option<Look>>,
    /// How many lamps hang on each of the two headers.
    pub lamps: [usize; 2],
    pub razer: bool,
    pub openrgb: bool,
    /// One picture that goes from device to device, and not the same one on each.
    pub flow: bool,
    /// The colours of what is being played, for those who want them.
    pub cover: Vec<Rgb>,
    pub outside: Outside,
}
impl Plan {
    pub fn uses(&self, which: impl Fn(Effect) -> bool) -> bool {
        self.own.values().flatten().chain([&self.look]).any(|l| which(l.effect) && l.brightness > 0)
    }
    /// Does it need to know what is being played?
    pub fn hears(&self) -> bool {
        self.uses(Effect::hears)
    }
    /// Which part of the picture each device shows.
    fn stage(&self, hands: &[Hand]) -> HashMap<String, (f32, f32)> {
        if !self.flow {
            return HashMap::new();
        }
        let mut all: Vec<&Device> = hands.iter().flat_map(|h| &h.devices).filter(|d| !self.own.contains_key(&d.id) && !d.places.is_empty()).collect();
        all.sort_by_key(|d| place_of(d.kind));
        let part = 1.0 / all.len().max(1) as f32;
        all.iter().enumerate().map(|(i, d)| (d.id.clone(), (i as f32 * part, part))).collect()
    }
}
/// A plan, and how often each look has gone round when it began.
#[derive(Clone)]
struct Course {
    plan: Plan,
    turns: f64,
    own: HashMap<String, f64>,
    since: Instant,
    stage: HashMap<String, (f32, f32)>,
}
impl Course {
    fn new(plan: Plan) -> Course {
        Course { plan, turns: 0.0, own: HashMap::new(), since: Instant::now(), stage: HashMap::new() }
    }
    /// All devices have the same clock, so the same look is in step everywhere.
    fn turns(&self, id: &str) -> f64 {
        let (from, look) = match (self.own.get(id), self.plan.own.get(id)) {
            (Some(t), Some(Some(l))) => (*t, l),
            _ => (self.turns, &self.plan.look),
        };
        from + self.since.elapsed().as_secs_f64() * look.rate() as f64
    }
    /// Another speed goes on from where it was.
    fn change(&mut self, plan: Plan) {
        let own = plan.own.iter().filter(|(_, l)| l.is_some()).map(|(id, _)| (id.clone(), self.turns(id))).collect();
        (self.turns, self.own, self.since, self.plan) = (self.turns(""), own, Instant::now(), plan);
    }
}
pub enum Cmd {
    /// `None`: they are not ours any more.
    Plan(Option<Plan>),
    /// Look for devices again.
    Search,
    /// After sleep nothing is as it was.
    Again,
    /// Something arrived, and wants to be seen.
    Flash,
    Gone(u32),
}
/// What was found.
#[derive(Clone, Debug, Default)]
pub struct Found {
    pub devices: Vec<Device>,
    pub openrgb: bool,
    /// The driver through which OpenRGB reaches the memory.
    pub pawnio: bool,
}

/// The last times that something happened. Written without waiting for anybody.
struct Moments {
    n: AtomicU32,
    at: [AtomicU64; 16],
}
impl Moments {
    const fn new() -> Moments {
        Moments { n: AtomicU32::new(0), at: [const { AtomicU64::new(0) }; 16] }
    }
    fn mark(&self) {
        let n = self.n.fetch_add(1, Relaxed);
        self.at[n as usize % self.at.len()].store(unsafe { GetTickCount64() }, Relaxed);
    }
    /// How many seconds ago, and its number, for those that are not older than `most`.
    fn past(&self, most: f32) -> Vec<(f32, u32)> {
        let (now, n) = (unsafe { GetTickCount64() }, self.n.load(Relaxed));
        let ago = |i: u32| (now.saturating_sub(self.at[i as usize % self.at.len()].load(Relaxed)) as f32 / 1000.0, i);
        (n.saturating_sub(self.at.len() as u32)..n).rev().map(ago).filter(|a| a.0 <= most).collect()
    }
}
/// What is being played: each band from 0 to 1000.
static BANDS: [AtomicU32; 5] = [const { AtomicU32::new(0) }; 5];
static BEATS: Moments = Moments::new();
static KEYS: Moments = Moments::new();
/// Somebody wants to know when a key is pressed.
pub static TYPING: AtomicBool = AtomicBool::new(false);
/// How loud each band is, from 0 to 1. Told about 30 times a second while something is playing.
pub fn hear(bands: &[f32; 5]) {
    static EAR: Mutex<Option<light::Ear>> = Mutex::new(None);
    BANDS.iter().zip(bands).for_each(|(b, v)| b.store((v.clamp(0.0, 1.0) * 1000.0) as u32, Relaxed));
    if EAR.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default().beat(bands) {
        BEATS.mark();
    }
}
/// A key was pressed. Nobody here is told which one, and nothing is kept but the time.
pub(crate) fn tap() {
    if TYPING.load(Relaxed) {
        KEYS.mark();
    }
}
/// A game is running: nobody talks to the graphics card without need.
pub static CALM: AtomicBool = AtomicBool::new(false);

const FLASH: Duration = Duration::from_millis(1400);

/// A failure means that the device is gone.
trait Driver: Send {
    fn devices(&self) -> Vec<Device>;
    fn show(&mut self, n: usize, colours: &[Rgb]) -> Result<()>;
    /// Everything of one moment was shown.
    fn done(&mut self) -> Result<()> {
        Ok(())
    }
    /// The time between two pictures.
    fn pace(&self) -> Duration;
    /// Let the device do it by itself. `false` if it cannot.
    fn itself(&mut self, _n: usize, _l: &Look) -> Result<bool> {
        Ok(false)
    }
    /// How often it must hear something, also when nothing changes.
    fn pulse(&self) -> Option<Duration> {
        None
    }
    fn beat(&mut self) -> Result<()> {
        Ok(())
    }
    /// Talking to it can be felt in games.
    fn heavy(&self) -> bool {
        false
    }
    fn leave(&mut self) {}
}

// What the effects need to know.

struct Senses {
    load: Mutex<(Instant, (u64, u64), f32)>,
    screen: Mutex<(Option<Instant>, Vec<Rgb>)>,
    heart: Mutex<(Instant, f64)>,
}
impl Senses {
    fn new() -> Senses {
        Senses { load: Mutex::new((Instant::now(), crate::stats::cpu_times(), 0.0)), screen: Mutex::new((None, vec![])), heart: Mutex::new((Instant::now(), 0.0)) }
    }
    /// How often the heart has beaten: 50 times a minute at rest, 85 times with all the processor can do.
    fn heart(&self) -> f64 {
        let load = self.load() as f64;
        let mut h = self.heart.lock().unwrap_or_else(|e| e.into_inner());
        h.1 += h.0.elapsed().as_secs_f64().min(1.0) * (0.83 + 0.6 * load);
        h.0 = Instant::now();
        h.1
    }
    fn load(&self) -> f32 {
        let mut l = self.load.lock().unwrap_or_else(|e| e.into_inner());
        if l.0.elapsed() > Duration::from_millis(900) {
            let (idle, total) = crate::stats::cpu_times();
            let (i, t) = (idle.saturating_sub(l.1 .0), total.saturating_sub(l.1 .1));
            if t > 0 {
                // Half of the way each time, so that it does not flicker.
                l.2 += ((1.0 - i as f32 / t as f32).clamp(0.0, 1.0) - l.2) * 0.5;
            }
            (l.0, l.1) = (Instant::now(), (idle, total));
        }
        l.2
    }
    fn screen(&self) -> Vec<Rgb> {
        let mut s = self.screen.lock().unwrap_or_else(|e| e.into_inner());
        if s.0.is_none_or(|t| t.elapsed() > Duration::from_millis(90)) {
            if let Some(now) = look_at_the_screen() {
                s.1 = if s.1.len() == now.len() { s.1.iter().zip(&now).map(|(a, b)| light::mix(*a, *b, 0.4)).collect() } else { now };
            }
            s.0 = Some(Instant::now());
        }
        s.1.clone()
    }
}
/// The colours of the main screen from left to right, from a few points of it.
fn look_at_the_screen() -> Option<Vec<Rgb>> {
    const W: usize = 48;
    const H: usize = 18;
    const PARTS: usize = 12;
    unsafe {
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: W as i32, biHeight: -(H as i32), biPlanes: 1, biBitCount: 32, ..Default::default() },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let out = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0).ok().and_then(|b| {
            let old = SelectObject(dc, b.into());
            SetStretchBltMode(dc, COLORONCOLOR);
            let done = StretchBlt(dc, 0, 0, W as i32, H as i32, Some(screen), 0, 0, GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN), SRCCOPY).as_bool() && GdiFlush().as_bool();
            let v = done.then(|| {
                let p = std::slice::from_raw_parts(bits as *const [u8; 4], W * H);
                (0..PARTS)
                    .map(|part| {
                        // What has a colour counts more than what is grey.
                        let (mut sum, mut all) = ([0u32; 3], 0u32);
                        for y in 0..H {
                            for x in part * W / PARTS..(part + 1) * W / PARTS {
                                let [b, g, r, _] = p[y * W + x];
                                let k = 8 + (r.max(g).max(b) - r.min(g).min(b)) as u32;
                                all += k;
                                for (s, v) in sum.iter_mut().zip([r, g, b]) {
                                    *s += v as u32 * k;
                                }
                            }
                        }
                        sum.map(|s| (s / all.max(1)) as u8)
                    })
                    .collect()
            });
            SelectObject(dc, old);
            let _ = DeleteObject(b.into());
            v
        });
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
        out
    }
}

// The threads.

#[derive(Clone)]
enum Say {
    Plan(Arc<Course>),
    Flash(Instant),
}

struct Hand {
    id: u32,
    tx: Sender<Say>,
    devices: Vec<Device>,
    what: What,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum What {
    Board,
    Card,
    Razer,
    OpenRgb,
}

impl Course {
    fn say(&mut self, hands: &[Hand]) {
        self.stage = self.plan.stage(hands);
        let c = Arc::new(self.clone());
        hands.iter().for_each(|h| _ = h.tx.send(Say::Plan(c.clone())));
    }
}

/// Looks after all of them. It does nothing until there is a plan.
pub fn start(post: Post<Found>) -> Sender<Cmd> {
    let (tx, rx) = channel::<Cmd>();
    let back = tx.clone();
    crate::util::thread("lights", move || {
        let senses = Arc::new(Senses::new());
        let mut hands: Vec<Hand> = vec![];
        let mut plan: Option<Course> = None;
        let mut next = 0;
        // Programs that start with Windows, like this one, may need a while.
        let mut tries = 0;
        let mut soon = false;
        loop {
            let got = if plan.is_some() && tries > 0 {
                match rx.recv_timeout(Duration::from_secs(if std::mem::take(&mut soon) { 3 } else { 20 })) {
                    Err(RecvTimeoutError::Disconnected) => return,
                    r => r.ok(),
                }
            } else {
                match rx.recv() {
                    Ok(c) => Some(c),
                    Err(_) => return,
                }
            };
            let mut search = false;
            match got {
                Some(Cmd::Plan(None)) => {
                    plan = None;
                    hands.clear();
                    post(Found::default());
                }
                Some(Cmd::Plan(Some(p))) => {
                    if let Some(old) = &plan {
                        search = p.razer && !old.plan.razer || p.openrgb && !old.plan.openrgb || p.lamps != old.plan.lamps;
                    } else {
                        (search, tries) = (true, 6);
                    }
                    let before = hands.len();
                    hands.retain(|h| match h.what {
                        What::Razer => p.razer,
                        What::OpenRgb => p.openrgb,
                        // It is counted anew.
                        What::Board => plan.as_ref().is_none_or(|old| old.plan.lamps == p.lamps),
                        What::Card => true,
                    });
                    match &mut plan {
                        Some(c) => c.change(p),
                        None => plan = Some(Course::new(p)),
                    }
                    if hands.len() != before && !search {
                        tell(&hands, &post);
                    }
                }
                Some(Cmd::Again) => {
                    hands.clear();
                    (search, tries) = (plan.is_some(), 6);
                }
                Some(Cmd::Search) => (search, tries) = (plan.is_some(), 1),
                Some(Cmd::Flash) => {
                    let now = Instant::now();
                    hands.iter().for_each(|h| _ = h.tx.send(Say::Flash(now)));
                    continue;
                }
                Some(Cmd::Gone(id)) => {
                    hands.retain(|h| h.id != id);
                    tell(&hands, &post);
                    (tries, soon) = (tries.max(3), true);
                    if !plan.as_ref().is_some_and(|c| c.plan.flow) {
                        continue;
                    }
                }
                None => (search, tries) = (true, tries - 1),
            }
            let Some(course) = &mut plan else { continue };
            // Those that are there need not wait for those that may be.
            course.say(&hands);
            if !search {
                continue;
            }
            let before = hands.len();
            for what in [What::Board, What::Card, What::Razer, What::OpenRgb] {
                let there = |w| hands.iter().any(|h: &Hand| h.what == w);
                if there(what) {
                    continue;
                }
                let found: Option<Box<dyn Driver>> = match what {
                    What::Board => Board::open(course.plan.lamps).map(|d| Box::new(d) as _),
                    What::Card => Card::open().map(|d| Box::new(d) as _),
                    What::Razer if course.plan.razer => Razer::open().map(|d| Box::new(d) as _).or_else(|| Mice::open().map(|d| Box::new(d) as _)),
                    What::OpenRgb if course.plan.openrgb => OpenRgb::open(openrgb::PORT, there(What::Board), there(What::Card), there(What::Razer)).map(|d| Box::new(d) as _),
                    _ => None,
                };
                let Some(d) = found else { continue };
                next += 1;
                let (id, back, senses, devices, (tx, rx)) = (next, back.clone(), senses.clone(), d.devices(), channel());
                let _ = tx.send(Say::Plan(Arc::new(course.clone())));
                hands.push(Hand { id, tx, devices, what });
                crate::util::thread("light", move || {
                    if let Err(_e) = run(d, rx, &senses) {
                        #[cfg(test)]
                        eprintln!("{what:?} is gone: {_e:?}");
                        let _ = back.send(Cmd::Gone(id));
                    }
                });
            }
            if course.plan.flow && hands.len() != before {
                course.say(&hands);
            }
            tell(&hands, &post);
        }
    });
    tx
}
/// From the middle of the case to the hands of who sits before it.
fn place_of(k: Kind) -> u8 {
    match k {
        Kind::Board => 0,
        Kind::Header(n) => n + 1,
        Kind::Card => 4,
        Kind::Memory => 5,
        Kind::Cooler | Kind::Case | Kind::Strip => 6,
        Kind::Other => 7,
        Kind::Keyboard => 8,
        Kind::Mouse => 9,
        Kind::Headset => 10,
    }
}
fn tell(hands: &[Hand], post: &Post<Found>) {
    let mut devices: Vec<Device> = hands.iter().flat_map(|h| h.devices.iter().cloned()).collect();
    devices.sort_by_key(|d| place_of(d.kind));
    post(Found { devices, openrgb: hands.iter().any(|h| h.what == What::OpenRgb), pawnio: pawnio() });
}
/// Only administrators may open it. That it says so is enough to know that it is there.
fn pawnio() -> bool {
    let share = FILE_SHARE_READ | FILE_SHARE_WRITE;
    match unsafe { CreateFileW(w!(r"\\?\GLOBALROOT\Device\PawnIO"), 0, share, None, OPEN_EXISTING, Default::default(), None) } {
        Ok(h) => {
            let _ = unsafe { CloseHandle(h) };
            true
        }
        Err(e) => e.code() == ERROR_ACCESS_DENIED.to_hresult(),
    }
}

/// One driver, for as long as it is there and wanted.
fn run(mut d: Box<dyn Driver>, rx: Receiver<Say>, senses: &Senses) -> Result<()> {
    let devices = d.devices();
    let mut shown: Vec<Vec<Rgb>> = vec![vec![]; devices.len()];
    let mut alone: Vec<Option<Look>> = vec![None; devices.len()];
    let mut plan: Option<Arc<Course>> = None;
    let mut flash: Option<Instant> = None;
    let mut heard = Instant::now();
    let mut drawn = Instant::now();
    let mut feel = Feel::default();
    let mut pace = Duration::ZERO;
    loop {
        let look = |p: &Plan, i: usize| p.own.get(&devices[i].id).copied().unwrap_or(Some(p.look));
        let moves = flash.is_some() || plan.as_ref().is_some_and(|p| (0..devices.len()).any(|i| alone[i].is_none() && look(&p.plan, i).is_some_and(|l| l.effect.moves() && l.brightness > 0)));
        let wait = if moves { Some(pace.max(d.pace()).saturating_sub(drawn.elapsed())) } else { d.pulse().map(|p| p.saturating_sub(heard.elapsed())) };
        let mut got = match wait {
            Some(w) => match rx.recv_timeout(w) {
                Ok(s) => Some(s),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => {
                    d.leave();
                    return Ok(());
                }
            },
            None => match rx.recv() {
                Ok(s) => Some(s),
                Err(_) => {
                    d.leave();
                    return Ok(());
                }
            },
        };
        // While a slider is being dragged only the last word counts.
        while let Some(s) = got {
            match s {
                Say::Plan(p) => plan = Some(p),
                Say::Flash(at) => flash = Some(at),
            }
            got = rx.try_recv().ok();
        }
        drawn = Instant::now();
        let Some(p) = plan.clone() else { continue };
        flash = flash.filter(|f| f.elapsed() < FLASH);
        let looks: Vec<Option<Look>> = (0..devices.len()).map(|i| look(&p.plan, i)).collect();
        let uses = |which: &dyn Fn(Effect) -> bool| looks.iter().flatten().any(|l| which(l.effect) && l.brightness > 0);
        feel.flash = flash.map_or(0.0, |f| 1.0 - f.elapsed().as_secs_f32() / FLASH.as_secs_f32());
        // It rises at once and falls slowly, as the ear hears it.
        feel.bands = std::array::from_fn(|i| (BANDS[i].load(Relaxed) as f32 / 1000.0).max(feel.bands[i] * 0.82));
        // The low notes are what one feels.
        feel.sound = feel.bands[0].max(feel.bands[1]).max(feel.bands[2] * 0.8);
        (feel.beats, feel.taps) = (if uses(&|e| matches!(e, Effect::Shock | Effect::Dance)) { BEATS.past(3.0) } else { vec![] }, if uses(&|e| e == Effect::Typing) { KEYS.past(8.0) } else { vec![] });
        feel.heat = light::heat(&feel.taps);
        if uses(&|e| e == Effect::Load) {
            feel.load = senses.load();
        }
        if uses(&|e| e == Effect::Heartbeat) {
            feel.heart = senses.heart();
        }
        if uses(&|e| e == Effect::Screen) {
            let now = senses.screen();
            // There are more pictures than looks at the screen.
            feel.screen = if feel.screen.len() == now.len() { feel.screen.iter().zip(&now).map(|(a, b)| light::mix(*a, *b, 0.5)).collect() } else { now };
        }
        if uses(&|e| e == Effect::Album) {
            let new = &p.plan.cover;
            feel.cover = if feel.cover.len() == new.len() { feel.cover.iter().zip(new).map(|(a, b)| light::mix(*a, *b, 0.1)).collect() } else { new.clone() };
        }
        if uses(&Effect::tells_time) {
            feel.minute = crate::util::local_now().rem_euclid(86400) as f32 / 60.0;
        }
        feel.outside.clone_from(&p.plan.outside);
        let quiet = feel.sound < 0.01 && feel.beats.is_empty() && feel.taps.is_empty();
        pace = Duration::from_millis(match looks.iter().flatten().map(|l| l.effect).filter(|e| e.moves()).map(|e| e.pace(&p.plan.outside)).min() {
            Some(_) if flash.is_some() => 50,
            // Silence can wait a little. The first key should not.
            Some(_) if quiet && looks.iter().flatten().all(|l| !l.effect.moves() || l.effect.waits()) => {
                if uses(&|e| e == Effect::Typing) {
                    90
                } else {
                    250
                }
            }
            Some(ms) => ms,
            None => 50,
        });
        let mut any = false;
        for (i, l) in looks.iter().enumerate() {
            let Some(l) = l else {
                (shown[i], alone[i]) = (vec![], None);
                continue;
            };
            if alone[i] == Some(*l) {
                continue;
            }
            if d.itself(i, l)? {
                (shown[i], alone[i], any) = (vec![], Some(*l), true);
                continue;
            }
            alone[i] = None;
            if d.heavy() && CALM.load(Relaxed) && !shown[i].is_empty() {
                continue;
            }
            let turns = p.turns(&devices[i].id);
            let (from, part) = p.stage.get(&devices[i].id).copied().filter(|_| l.effect != Effect::Screen).unwrap_or((0.0, 1.0));
            // A picture that stays for long is the mean of its time.
            let parts = if d.heavy() && l.effect.has_speed() { 4 } else { 1 };
            let mut sum = vec![[0u32; 3]; devices[i].places.len()];
            for k in 0..parts {
                feel.turns = turns - k as f64 / parts as f64 * d.pace().as_secs_f64() * l.rate() as f64;
                for (n, (at, sum)) in devices[i].places.iter().zip(&mut sum).enumerate() {
                    let c = light::colour(l, &feel, n as u32 + 100 * i as u32, from + at * part);
                    sum.iter_mut().zip(c).for_each(|(s, v)| *s += v as u32);
                }
            }
            let now: Vec<Rgb> = sum.into_iter().map(|c| c.map(|v| (v / parts) as u8)).collect();
            // What nobody would notice is not worth talking about.
            let near = |a: &[Rgb], b: &[Rgb]| a.len() == b.len() && a.iter().flatten().zip(b.iter().flatten()).all(|(a, b)| a.abs_diff(*b) < 6);
            if now != shown[i] && !(d.heavy() && near(&now, &shown[i])) {
                d.show(i, &now)?;
                (shown[i], any) = (now, true);
            }
        }
        if any {
            d.done()?;
        }
        if d.pulse().is_some_and(|p| heard.elapsed() >= p) {
            d.beat()?;
            heard = Instant::now();
        }
    }
}

// Devices on USB that speak in reports.

struct Hid(HANDLE);
// SAFETY: a handle of a file belongs to the process, not to a thread.
unsafe impl Send for Hid {}
impl Drop for Hid {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
impl Hid {
    fn all() -> Vec<String> {
        unsafe {
            let class = HidD_GetHidGuid();
            let mut n = 0;
            if CM_Get_Device_Interface_List_SizeW(&mut n, &class, None, CM_GET_DEVICE_INTERFACE_LIST_PRESENT) != CR_SUCCESS {
                return vec![];
            }
            let mut b = vec![0u16; n as usize];
            if CM_Get_Device_Interface_ListW(&class, None, &mut b, CM_GET_DEVICE_INTERFACE_LIST_PRESENT) != CR_SUCCESS {
                return vec![];
            }
            b.split(|c| *c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
        }
    }
    /// Without `talk` it can only be asked who it is, which nobody minds.
    fn open(path: &str, talk: bool) -> Option<Hid> {
        let access = if talk { GENERIC_READ.0 | GENERIC_WRITE.0 } else { 0 };
        unsafe { CreateFileW(&HSTRING::from(path), access, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, Default::default(), None).ok().map(Hid) }
    }
    fn maker(&self) -> (u16, u16) {
        let mut a = HIDD_ATTRIBUTES { Size: size_of::<HIDD_ATTRIBUTES>() as u32, ..Default::default() };
        unsafe { HidD_GetAttributes(self.0, &mut a) };
        (a.VendorID, a.ProductID)
    }
    fn usage(&self) -> (u16, u16, u16) {
        unsafe {
            let mut p = PHIDP_PREPARSED_DATA::default();
            let mut c = HIDP_CAPS::default();
            if HidD_GetPreparsedData(self.0, &mut p) {
                let _ = HidP_GetCaps(p, &mut c);
                HidD_FreePreparsedData(p);
            }
            (c.UsagePage, c.Usage, c.FeatureReportByteLength)
        }
    }
    fn name(&self) -> String {
        let mut b = [0u16; 126];
        unsafe { HidD_GetProductString(self.0, b.as_mut_ptr() as _, size_of_val(&b) as u32) };
        crate::util::text(&b).trim().to_string()
    }
    fn send(&self, p: &[u8]) -> Result<()> {
        if unsafe { HidD_SetFeature(self.0, p.as_ptr() as _, p.len() as u32) } {
            Ok(())
        } else {
            Err(Error::from_thread())
        }
    }
}

struct Board {
    hid: Hid,
    info: board::Info,
    lamps: [usize; 2],
    changed: u32,
    zones: [Option<Rgb>; 8],
    strips: u8,
}
/// The bits of the board that are not headers for strips. Not every board has something behind each of them.
const ZONES: [u8; 6] = [0, 1, 2, 3, 4, 7];
impl Board {
    /// Asks the chip who it is, and changes nothing.
    fn open(lamps: [usize; 2]) -> Option<Board> {
        let path = Hid::all().into_iter().find(|p| {
            // Seen from the path, so that nothing else is opened.
            p.to_lowercase().contains("vid_048d")
                && Hid::open(p, false).is_some_and(|h| {
                    let (v, id) = h.maker();
                    v == 0x048D && matches!(id, 0x8297 | 0x5702 | 0x8950) && h.usage() == (0xFF89, 0xCC, 64)
                })
        })?;
        let hid = Hid::open(&path, true)?;
        // When the program of the maker asks something at the same moment, the answer is to that. So it is asked again.
        let mut info = None;
        for n in 0..6 {
            if n > 0 {
                std::thread::sleep(Duration::from_millis(15 * n));
            }
            hid.send(&board::short(0x60, 0, 0)).ok()?;
            let mut b = [0u8; 64];
            b[0] = board::REPORT;
            if !unsafe { HidD_GetFeature(hid.0, b.as_mut_ptr() as _, b.len() as u32) } {
                continue;
            }
            info = board::info(&b).or(info);
            if info.as_ref().is_some_and(|i: &board::Info| i.chip.starts_with("IT")) {
                break;
            }
        }
        Some(Board { hid, info: info?, lamps: lamps.map(|n| n.clamp(1, 256)), changed: 0, zones: [None; 8], strips: 0 })
    }
    fn begin(&mut self) -> Result<()> {
        if self.zones == [None; 8] && self.strips == 0 {
            if self.info.lamp_array {
                self.hid.send(&board::short(0x48, 0, 0))?;
            }
            // No dancing of its own, and strips as long as they are.
            self.hid.send(&board::short(0x31, 0, 0))?;
            self.hid.send(&board::lengths(self.lamps))?;
        }
        Ok(())
    }
}
impl Driver for Board {
    fn devices(&self) -> Vec<Device> {
        let name = crate::util::reg_text(windows::Win32::System::Registry::HKEY_LOCAL_MACHINE, r"HARDWARE\DESCRIPTION\System\BIOS", "BaseBoardProduct").unwrap_or_else(|| self.info.chip.clone());
        let mut v = vec![Device { id: "board".into(), name, kind: Kind::Board, places: light::row(ZONES.len()) }];
        v.extend([0u8, 1].map(|i| Device { id: format!("header{}", i + 1), name: String::new(), kind: Kind::Header(i + 1), places: light::row(self.lamps[i as usize]) }));
        v
    }
    fn pace(&self) -> Duration {
        Duration::from_millis(50)
    }
    fn show(&mut self, n: usize, colours: &[Rgb]) -> Result<()> {
        self.begin()?;
        if n == 0 {
            for (z, c) in ZONES.into_iter().zip(colours) {
                if self.zones[z as usize] != Some(*c) {
                    self.hid.send(&board::zone(z, *c))?;
                    self.zones[z as usize] = Some(*c);
                    self.changed |= 1 << z;
                }
            }
            return Ok(());
        }
        let n = n - 1;
        if self.strips & 1 << n == 0 {
            self.strips |= 1 << n;
            self.hid.send(&board::by_lamp(self.strips))?;
            // The chip needs a moment for this.
            std::thread::sleep(Duration::from_millis(50));
        }
        board::strip(n, colours, self.info.orders[n]).iter().try_for_each(|p| self.hid.send(p))
    }
    fn done(&mut self) -> Result<()> {
        match std::mem::take(&mut self.changed) {
            0 => Ok(()),
            z => self.hid.send(&board::apply(z)),
        }
    }
}

// NVIDIA's driver, which passes words on to the chip that has the lights.

#[repr(C)]
struct I2c {
    version: u32,
    screens: u32,
    for_screen: u8,
    address: u8,
    register: *mut u8,
    register_size: u32,
    data: *mut u8,
    size: u32,
    speed: u32,
    speed_khz: u32,
    port: u8,
    has_port: u32,
}
type Ask = unsafe extern "C" fn(u32) -> *const core::ffi::c_void;
type Talk = unsafe extern "C" fn(usize, *mut I2c, *mut u32) -> i32;
struct Card {
    write: Talk,
    gpu: usize,
    name: String,
}
impl Card {
    /// Only cards that are known are spoken to at all, and only the right answer counts.
    fn open() -> Option<Card> {
        unsafe {
            let dll = LoadLibraryExW(w!("nvapi64.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
            // SAFETY: the shapes of these functions are those of NVIDIA's own headers; the numbers are their names.
            let ask: Ask = std::mem::transmute(GetProcAddress(dll, s!("nvapi_QueryInterface"))?);
            let get = |n: u32| Some(ask(n)).filter(|p| !p.is_null());
            let init: unsafe extern "C" fn() -> i32 = std::mem::transmute(get(0x0150_E828)?);
            let list: unsafe extern "C" fn(*mut usize, *mut u32) -> i32 = std::mem::transmute(get(0xE5AC_921F)?);
            let who: unsafe extern "C" fn(usize, *mut u32, *mut u32, *mut u32, *mut u32) -> i32 = std::mem::transmute(get(0x2DDF_B66E)?);
            let full: unsafe extern "C" fn(usize, *mut u8) -> i32 = std::mem::transmute(get(0xCEEE_8E9F)?);
            let write: Talk = std::mem::transmute(get(0x283A_C65A)?);
            let read: Talk = std::mem::transmute(get(0x4D7B_0709)?);
            if init() != 0 {
                return None;
            }
            let (mut all, mut n) = ([0usize; 64], 0u32);
            if list(all.as_mut_ptr(), &mut n) != 0 {
                return None;
            }
            all[..n.min(64) as usize].iter().find_map(|gpu| {
                let (mut device, mut sub, mut rev, mut ext) = (0, 0, 0, 0);
                if who(*gpu, &mut device, &mut sub, &mut rev, &mut ext) != 0 || !card::known(device, sub) {
                    return None;
                }
                let mut name = [0u8; 64];
                let _ = full(*gpu, name.as_mut_ptr());
                let name: String = name.iter().take_while(|b| **b != 0).map(|b| *b as char).collect();
                let c = Card { write, gpu: *gpu, name };
                c.send(&card::ASK).ok()?;
                let mut answer = [0u8; 4];
                (talk(read, *gpu, &mut answer).is_ok() && card::is_it(&answer)).then_some(c)
            })
        }
    }
    fn send(&self, p: &[u8; 8]) -> Result<()> {
        talk(self.write, self.gpu, &mut p.clone())
    }
    fn all(&self, mode: u8, speed: u8, c: Rgb) -> Result<()> {
        card::packets(mode, speed, c).iter().try_for_each(|p| self.send(p))
    }
}
fn talk(f: Talk, gpu: usize, data: &mut [u8]) -> Result<()> {
    let mut i = I2c {
        version: size_of::<I2c>() as u32 | 3 << 16,
        screens: 0,
        for_screen: 0,
        address: card::ADDRESS << 1,
        register: std::ptr::null_mut(),
        register_size: 0,
        data: data.as_mut_ptr(),
        size: data.len() as u32,
        speed: 0xFFFF,
        speed_khz: 0,
        // The one lights are on; screens have others.
        port: 1,
        has_port: 1,
    };
    let mut unknown = 0;
    // Now and then somebody else is just talking on that line.
    for wait in [2, 5, 10, 20, 40, 0] {
        // SAFETY: the driver reads or writes `size` bytes at `data` before it returns.
        if unsafe { f(gpu, &mut i, &mut unknown) } == 0 {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(wait));
    }
    Err(E_FAIL.into())
}
impl Driver for Card {
    fn devices(&self) -> Vec<Device> {
        vec![Device { id: "card".into(), name: self.name.clone(), kind: Kind::Card, places: vec![0.5] }]
    }
    fn pace(&self) -> Duration {
        Duration::from_millis(500)
    }
    fn heavy(&self) -> bool {
        true
    }
    fn itself(&mut self, _: usize, l: &Look) -> Result<bool> {
        let Some(mode) = card::own(l.effect).filter(|_| l.brightness > 0) else { return Ok(false) };
        // Its rainbow is always as bright as it can be.
        if l.effect == Effect::Cycle && l.brightness < 60 {
            return Ok(false);
        }
        self.all(mode, l.speed, light::mix([0; 3], l.first, l.brightness as f32 / 100.0))?;
        Ok(true)
    }
    fn show(&mut self, _: usize, colours: &[Rgb]) -> Result<()> {
        self.all(1, 1, colours[0])
    }
}

// Programs on this computer that listen at a port.

fn connect(port: u16) -> Option<TcpStream> {
    let s = TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, port)), Duration::from_millis(400)).ok()?;
    s.set_nodelay(true).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(3))).ok()?;
    s.set_write_timeout(Some(Duration::from_secs(3))).ok()?;
    Some(s)
}
fn lost<E>(_: E) -> Error {
    E_FAIL.into()
}

struct Razer {
    port: u16,
    path: String,
    line: Option<TcpStream>,
    parts: Vec<(chroma::Part, String)>,
}
impl Razer {
    const PORT: u16 = 54235;
    /// Only while Synapse runs: without it the service listens, and nothing happens.
    fn open() -> Option<Razer> {
        if !synapse() {
            return None;
        }
        let mut parts: Vec<(chroma::Part, String)> = vec![];
        for p in Hid::all().iter().filter(|p| p.to_lowercase().contains("vid_1532")) {
            let name = Hid::open(p, false).map(|h| h.name()).unwrap_or_default();
            let part = chroma::Part::of(&name);
            if !parts.iter().any(|x| x.0 == part) && !name.is_empty() {
                parts.push((part, name));
            }
        }
        if parts.is_empty() {
            return None;
        }
        let mut r = Razer { port: Razer::PORT, path: String::new(), line: None, parts };
        let about = concat!(
            r#"{"title":"Smooth","description":"Lights in step with the desktop","author":{"name":"Smooth","contact":"https://github.com/parthxd3/smooth"},"#,
            r#""device_supported":["keyboard","mouse","headset","mousepad","keypad","chromalink"],"category":"application"}"#
        );
        let (port, path) = chroma::session(&r.ask("POST", "/razer/chromasdk", about).ok()?)?;
        (r.port, r.path, r.line) = (port, path, None);
        // It says yes before it is ready.
        std::thread::sleep(Duration::from_millis(1000));
        r.beat().ok()?;
        // Is what it is told done? This is seen for a moment at most.
        r.show(0, &[[0; 3]]).ok()?;
        Some(r)
    }
    fn ask(&mut self, how: &str, path: &str, body: &str) -> Result<String> {
        // A line that was open for a while may have been closed on the other side.
        let old = self.line.is_some();
        match self.ask_once(how, path, body) {
            Err(_) if old => self.ask_once(how, path, body),
            r => r,
        }
    }
    fn ask_once(&mut self, how: &str, path: &str, body: &str) -> Result<String> {
        let mut s = self.line.take().or_else(|| connect(self.port)).ok_or(Error::from(E_FAIL))?;
        let text = format!("{how} {path} HTTP/1.1\r\nHost: localhost:{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", self.port, body.len());
        s.write_all(text.as_bytes()).map_err(lost)?;
        let (mut all, mut b) = (vec![], [0u8; 2048]);
        loop {
            if let Some((status, head, length)) = chroma::whole(&all) {
                if all.len() >= head + length {
                    if !String::from_utf8_lossy(&all[..head]).to_lowercase().contains("connection: close") {
                        self.line = Some(s);
                    }
                    return if status == 200 { Ok(String::from_utf8_lossy(&all[head..head + length]).into_owned()) } else { Err(E_FAIL.into()) };
                }
            }
            match s.read(&mut b).map_err(lost)? {
                0 => return Err(E_FAIL.into()),
                _ if all.len() > 1 << 16 => return Err(E_FAIL.into()),
                n => all.extend(&b[..n]),
            }
        }
    }
}
impl Driver for Razer {
    fn devices(&self) -> Vec<Device> {
        self.parts.iter().map(|(p, name)| Device { id: format!("razer-{}", p.path()), name: name.clone(), kind: part_kind(*p), places: p.places() }).collect()
    }
    fn pace(&self) -> Duration {
        Duration::from_millis(50)
    }
    fn show(&mut self, n: usize, colours: &[Rgb]) -> Result<()> {
        let part = self.parts[n].0;
        let path = format!("{}/{}", self.path, part.path());
        match self.ask("PUT", &path, &chroma::effect(part, colours)) {
            Ok(a) if chroma::done(&a) => Ok(()),
            Ok(_) => Err(E_FAIL.into()),
            Err(e) => Err(e),
        }
    }
    /// After fifteen seconds of silence it takes the lights back.
    fn pulse(&self) -> Option<Duration> {
        Some(Duration::from_secs(5))
    }
    fn beat(&mut self) -> Result<()> {
        if !synapse() {
            return Err(E_FAIL.into());
        }
        let path = format!("{}/heartbeat", self.path);
        self.ask("PUT", &path, "").map(|_| ())
    }
    fn leave(&mut self) {
        let path = self.path.clone();
        let _ = self.ask("DELETE", &path, "");
    }
}

fn synapse() -> bool {
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    unsafe {
        let Ok(all) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return false };
        let mut p = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(all, &mut p).is_ok();
        let mut found = false;
        while more && !found {
            found = matches!(crate::util::text(&p.szExeFile).to_lowercase().as_str(), "razerappengine.exe" | "razer synapse 3.exe" | "razer synapse service.exe");
            more = Process32NextW(all, &mut p).is_ok();
        }
        let _ = CloseHandle(all);
        found
    }
}
/// Razer's devices without any program of theirs.
struct Mice(Vec<(Hid, razer::Model, u16, String)>);
impl Mice {
    fn open() -> Option<Mice> {
        if synapse() {
            return None;
        }
        let mut v: Vec<(Hid, razer::Model, u16, String)> = vec![];
        for p in Hid::all().iter().filter(|p| p.to_lowercase().contains("vid_1532")) {
            let Some(h) = Hid::open(p, false) else { continue };
            let (vendor, id) = h.maker();
            // Of the many things such a device is, one takes reports of this size.
            let Some(m) = razer::model(id).filter(|_| vendor == 0x1532 && h.usage().2 == 91 && !v.iter().any(|x| x.2 == id)) else { continue };
            let name = h.name();
            let m = (h, m, id, name);
            if Mice::tell(&m, &m.1.ask(), true).is_ok() {
                v.push(m);
            }
        }
        (!v.is_empty()).then_some(Mice(v))
    }
    fn tell((h, m, ..): &(Hid, razer::Model, u16, String), p: &razer::Packet, hear: bool) -> Result<()> {
        h.send(p)?;
        std::thread::sleep(Duration::from_millis(1));
        if !hear {
            return Ok(());
        }
        for _ in 0..20 {
            let mut a = [0u8; 91];
            if !unsafe { HidD_GetFeature(h.0, a.as_mut_ptr() as _, a.len() as u32) } {
                return Err(Error::from_thread());
            }
            match m.answer(p, &a) {
                Some(true) => return Ok(()),
                Some(false) => break,
                None => std::thread::sleep(Duration::from_millis(2)),
            }
        }
        Err(E_FAIL.into())
    }
}
impl Driver for Mice {
    fn devices(&self) -> Vec<Device> {
        self.0.iter().map(|(_, m, _, name)| Device { id: format!("razer-{}", m.part.path()), name: name.clone(), kind: part_kind(m.part), places: m.places() }).collect()
    }
    fn pace(&self) -> Duration {
        Duration::from_millis(50)
    }
    fn show(&mut self, n: usize, colours: &[Rgb]) -> Result<()> {
        self.0[n].1.picture(colours).iter().try_for_each(|p| Mice::tell(&self.0[n], p, false))
    }
    /// Synapse may have been started. Then they are its devices, and it is asked instead.
    fn pulse(&self) -> Option<Duration> {
        Some(Duration::from_secs(30))
    }
    fn beat(&mut self) -> Result<()> {
        if synapse() {
            Err(E_FAIL.into())
        } else {
            Ok(())
        }
    }
}
fn part_kind(p: chroma::Part) -> Kind {
    match p {
        chroma::Part::Keyboard | chroma::Part::Keypad => Kind::Keyboard,
        chroma::Part::Mouse | chroma::Part::Mousepad => Kind::Mouse,
        chroma::Part::Headset => Kind::Headset,
        chroma::Part::Link => Kind::Other,
    }
}

struct OpenRgb {
    line: TcpStream,
    devices: Vec<(u32, openrgb::Device)>,
}
impl OpenRgb {
    /// What our own drivers look after already is left to them.
    fn open(port: u16, board: bool, card: bool, razer: bool) -> Option<OpenRgb> {
        let mut o = OpenRgb { line: connect(port)?, devices: vec![] };
        // The very first versions do not answer this.
        o.send(0, openrgb::SPEAK, &openrgb::VERSION.to_le_bytes()).ok()?;
        let theirs = o.hear(openrgb::SPEAK).ok().and_then(|b| Some(u32::from_le_bytes(b.get(..4)?.try_into().ok()?))).unwrap_or(0);
        let version = theirs.min(openrgb::VERSION);
        o.send(0, openrgb::NAME, b"Smooth\0").ok()?;
        o.send(0, openrgb::COUNT, &[]).ok()?;
        let n = u32::from_le_bytes(o.hear(openrgb::COUNT).ok()?.get(..4)?.try_into().ok()?);
        for i in 0..n.min(200) {
            let ask = version.to_le_bytes();
            o.send(i, openrgb::DATA, if version == 0 { &[] } else { &ask }).ok()?;
            let data = o.hear(openrgb::DATA).ok()?;
            let Some(d) = openrgb::device(&data, version) else { continue };
            if d.direct && d.lamps > 0 && !d.doubled(board, card, razer) {
                o.devices.push((i, d));
            }
        }
        for i in o.devices.iter().map(|d| d.0).collect::<Vec<_>>() {
            o.send(i, openrgb::BY_LAMP, &[]).ok()?;
        }
        Some(o)
    }
    fn send(&mut self, device: u32, what: u32, data: &[u8]) -> Result<()> {
        self.line.write_all(&openrgb::packet(device, what, data)).map_err(lost)
    }
    /// Wait for that answer. Whatever else it says in between is about others.
    fn hear(&mut self, what: u32) -> Result<Vec<u8>> {
        for _ in 0..50 {
            let mut h = [0u8; 16];
            self.line.read_exact(&mut h).map_err(lost)?;
            let (_, id, n) = openrgb::head(&h).ok_or(Error::from(E_FAIL))?;
            let mut b = vec![0; n];
            self.line.read_exact(&mut b).map_err(lost)?;
            if id == what {
                return Ok(b);
            }
        }
        Err(E_FAIL.into())
    }
}
impl Driver for OpenRgb {
    fn devices(&self) -> Vec<Device> {
        let mut seen: HashMap<String, u32> = HashMap::new();
        self.devices
            .iter()
            .map(|(_, d)| {
                // Two sticks of memory have the same name.
                let n = seen.entry(d.name.clone()).or_default();
                *n += 1;
                // Most memory only gives the name of the chip that drives its lamps.
                let name = if d.kind == 1 && d.name.starts_with("ENE") { "RAM" } else { &d.name };
                Device {
                    id: format!("openrgb-{}-{n}", d.name),
                    name: if *n > 1 { format!("{name} {n}") } else { name.into() },
                    kind: match d.kind {
                        0 => Kind::Board,
                        1 => Kind::Memory,
                        2 => Kind::Card,
                        3 => Kind::Cooler,
                        4 => Kind::Strip,
                        5 | 18 => Kind::Keyboard,
                        6 | 7 => Kind::Mouse,
                        8 | 9 => Kind::Headset,
                        15 => Kind::Case,
                        _ => Kind::Other,
                    },
                    // Every zone goes from one end to the other.
                    places: {
                        let mut v: Vec<f32> = d.zones.iter().flat_map(|z| light::row(z.1.min(4096))).collect();
                        v.resize(d.lamps, 0.5);
                        v
                    },
                }
            })
            .collect()
    }
    fn pace(&self) -> Duration {
        Duration::from_millis(50)
    }
    fn show(&mut self, n: usize, colours: &[Rgb]) -> Result<()> {
        self.send(self.devices[n].0, openrgb::LAMPS, &openrgb::lamps(colours))
    }
    fn pulse(&self) -> Option<Duration> {
        Some(Duration::from_secs(5))
    }
    fn beat(&mut self) -> Result<()> {
        self.listen()
    }
    fn done(&mut self) -> Result<()> {
        self.listen()
    }
}
impl OpenRgb {
    /// It says when devices came or went, or when it ends. Then everything starts again.
    fn listen(&mut self) -> Result<()> {
        self.line.set_nonblocking(true).map_err(lost)?;
        let mut h = [0u8; 16];
        let got = self.line.peek(&mut h);
        self.line.set_nonblocking(false).map_err(lost)?;
        match got {
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => Ok(()),
            Ok(n) if n < 16 && n > 0 => Ok(()),
            Ok(16) => {
                self.line.read_exact(&mut h).map_err(lost)?;
                let (_, id, n) = openrgb::head(&h).ok_or(Error::from(E_FAIL))?;
                self.line.read_exact(&mut vec![0; n]).map_err(lost)?;
                if id == openrgb::CHANGED {
                    Err(E_FAIL.into())
                } else {
                    Ok(())
                }
            }
            _ => Err(E_FAIL.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    fn plan(effect: Effect) -> Plan {
        Plan {
            look: Look { effect, first: [255, 0, 0], second: [0, 0, 255], speed: 5, brightness: 100, reverse: false },
            own: HashMap::new(),
            lamps: [30, 30],
            razer: true,
            openrgb: true,
            flow: false,
            cover: vec![],
            outside: Outside::default(),
        }
    }
    #[derive(Default, Debug)]
    struct Seen {
        shown: Vec<(usize, Vec<Rgb>)>,
        beats: usize,
        left: bool,
    }
    struct Fake(Arc<Mutex<Seen>>, usize);
    impl Driver for Fake {
        fn devices(&self) -> Vec<Device> {
            ["a", "b"].map(|id| Device { id: id.into(), name: id.into(), kind: Kind::Other, places: light::row(3) }).to_vec()
        }
        fn pace(&self) -> Duration {
            Duration::from_millis(10)
        }
        fn show(&mut self, n: usize, colours: &[Rgb]) -> Result<()> {
            let mut s = self.0.lock().unwrap();
            s.shown.push((n, colours.to_vec()));
            if s.shown.len() > self.1 {
                Err(E_FAIL.into())
            } else {
                Ok(())
            }
        }
        fn pulse(&self) -> Option<Duration> {
            Some(Duration::from_millis(40))
        }
        fn beat(&mut self) -> Result<()> {
            self.0.lock().unwrap().beats += 1;
            Ok(())
        }
        fn leave(&mut self) {
            self.0.lock().unwrap().left = true;
        }
    }
    fn fake(limit: usize) -> (Arc<Mutex<Seen>>, Sender<Say>, std::thread::JoinHandle<bool>) {
        let seen = Arc::new(Mutex::new(Seen::default()));
        let (tx, rx) = channel();
        let d = Fake(seen.clone(), limit);
        let t = std::thread::spawn(move || run(Box::new(d), rx, &Senses::new()).is_ok());
        (seen, tx, t)
    }
    fn wait(ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }
    #[test]
    fn what_stands_still_is_shown_once() {
        let (seen, tx, t) = fake(1000);
        let mut p = plan(Effect::Static);
        p.own.insert("b".into(), None);
        let say = |p: &Plan| Say::Plan(Arc::new(Course::new(p.clone())));
        tx.send(say(&p)).unwrap();
        tx.send(say(&p)).unwrap();
        wait(150);
        {
            let s = seen.lock().unwrap();
            assert_eq!(s.shown, [(0, vec![[255, 0, 0]; 3])]);
            assert!(s.beats >= 1);
        }
        // A notification is seen, and then it is as before. Hands stay off the other one.
        tx.send(Say::Flash(Instant::now())).unwrap();
        wait(1700);
        {
            let s = seen.lock().unwrap();
            assert!(s.shown.len() > 10 && s.shown.iter().all(|x| x.0 == 0));
            assert_eq!(s.shown.last().unwrap().1, [[255, 0, 0]; 3]);
        }
        drop(tx);
        assert!(t.join().unwrap());
        assert!(seen.lock().unwrap().left);
    }
    #[test]
    fn one_picture_goes_from_device_to_device() {
        let hand = |id, kinds: &[(&str, Kind)]| Hand {
            id,
            tx: channel().0,
            devices: kinds.iter().map(|(id, kind)| Device { id: id.to_string(), name: String::new(), kind: *kind, places: light::row(3) }).collect(),
            what: What::Board,
        };
        let hands = [hand(1, &[("mouse", Kind::Mouse)]), hand(2, &[("board", Kind::Board), ("strip", Kind::Header(1)), ("card", Kind::Card)])];
        let mut p = plan(Effect::Comet);
        assert!(p.stage(&hands).is_empty());
        p.flow = true;
        assert_eq!(["board", "strip", "card", "mouse"].map(|d| p.stage(&hands)[d]), [(0.0, 0.25), (0.25, 0.25), (0.5, 0.25), (0.75, 0.25)]);
        // What has a look of its own is not a part of it.
        p.own.insert("card".into(), Some(p.look));
        p.own.insert("board".into(), None);
        assert_eq!(p.stage(&hands), HashMap::from([("strip".to_string(), (0.0, 0.5)), ("mouse".to_string(), (0.5, 0.5))]));
    }
    #[test]
    fn a_new_speed_goes_on_from_where_it_was() {
        let mut p = plan(Effect::Wave);
        let mut c = Course { since: Instant::now() - Duration::from_secs(100), ..Course::new(p.clone()) };
        let was = c.turns("a");
        assert!((was - 100.0 * p.look.rate() as f64).abs() < 0.01);
        p.look.speed = 10;
        p.own.insert("a".into(), Some(Look { speed: 1, ..p.look }));
        c.change(p);
        assert!((c.turns("a") - was).abs() < 0.05 && (c.turns("b") - was).abs() < 0.05);
        // Each at its own speed from here on.
        c.since -= Duration::from_secs(10);
        assert!(c.turns("a") - was < 0.5 && c.turns("b") - was > 4.0);
    }
    #[test]
    fn moments_are_seen_and_forgotten() {
        let m = Moments::new();
        assert!(m.past(1.0).is_empty());
        (0..20).for_each(|_| m.mark());
        let p = m.past(1.0);
        assert_eq!((p.len(), p[0].1, p[15].1), (16, 19, 4));
        assert!(p.iter().all(|a| a.0 < 0.5));
        wait(120);
        assert!(m.past(0.05).is_empty());
    }
    #[test]
    fn keys_and_beats_make_light() {
        let (seen, tx, t) = fake(100_000);
        let count = || seen.lock().unwrap().shown.len();
        tx.send(Say::Plan(Arc::new(Course::new(plan(Effect::Typing))))).unwrap();
        wait(250);
        // Nobody types: shown once on each, and then nothing.
        assert_eq!(count(), 2);
        tap();
        wait(250);
        assert_eq!(count(), 2, "nobody asked for keys");
        TYPING.store(true, Relaxed);
        tap();
        wait(300);
        assert!(count() > 6);
        TYPING.store(false, Relaxed);
        // Quiet, and then a drum.
        tx.send(Say::Plan(Arc::new(Course::new(plan(Effect::Shock))))).unwrap();
        (0..10).for_each(|_| hear(&[0.1; 5]));
        assert!(BEATS.past(1.0).is_empty());
        hear(&[1.0, 0.8, 0.1, 0.1, 0.1]);
        assert_eq!(BEATS.past(1.0).len(), 1);
        hear(&[0.0; 5]);
        drop(tx);
        assert!(t.join().unwrap());
    }
    #[test]
    fn a_device_that_is_gone_ends_it() {
        let (_seen, tx, t) = fake(5);
        tx.send(Say::Plan(Arc::new(Course::new(plan(Effect::Wave))))).unwrap();
        assert!(!t.join().unwrap());
    }
    #[test]
    fn it_speaks_with_openrgb() {
        let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = l.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut h = [0u8; 16];
            s.read_exact(&mut h).unwrap();
            let (device, what, n) = openrgb::head(&h).unwrap();
            let mut b = vec![0; n];
            s.read_exact(&mut b).unwrap();
            // Something else first, and then that devices have changed.
            s.write_all(&openrgb::packet(0, 51, b"x\0")).unwrap();
            s.write_all(&openrgb::packet(0, openrgb::COUNT, &[2, 0, 0, 0])).unwrap();
            s.write_all(&openrgb::packet(0, openrgb::CHANGED, &[])).unwrap();
            wait(200);
            (device, what, b)
        });
        let mut o = OpenRgb { line: connect(port).unwrap(), devices: vec![(3, openrgb::Device { lamps: 1, ..Default::default() })] };
        o.show(0, &[[1, 2, 3]]).unwrap();
        assert_eq!(o.hear(openrgb::COUNT).unwrap(), [2, 0, 0, 0]);
        wait(50);
        assert!(o.listen().is_err());
        assert_eq!(server.join().unwrap(), (3, openrgb::LAMPS, vec![10, 0, 0, 0, 1, 0, 1, 2, 3, 0]));
    }
    /// From the first word to the first picture, with what OpenRGB 1.1 says to a program that speaks version 4.
    #[test]
    fn memory_follows_through_openrgb() {
        let text = |s: &str| [&((s.len() + 1) as u16).to_le_bytes()[..], s.as_bytes(), &[0]].concat();
        let device = move |kind: u8, name: &str, maker: &str, zone: &str, lamps: u8| {
            let mut p = vec![0, 0, 0, 0, kind, 0, 0, 0];
            [name, maker, "", "", "", "I2C"].iter().for_each(|s| p.extend(text(s)));
            p.extend([1, 0, 0, 0, 0, 0]);
            p.extend(text("Direct"));
            p.extend([0; 50]);
            p.extend([1, 0]);
            p.extend(text(zone));
            p.extend([0; 12]);
            p.extend([lamps, 0, 0, 0, 0, 0, 0, 0, lamps, 0]);
            p
        };
        let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = l.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let all = [device(0, "Z690 AORUS PRO", "Gigabyte", "ARGB_V2_1", 9), device(1, "ENE DRAM", "ENE", "DRAM", 8), device(1, "ENE DRAM", "ENE", "DRAM", 8)];
            let (mut s, _) = l.accept().unwrap();
            let mut heard = vec![];
            let mut h = [0u8; 16];
            while s.read_exact(&mut h).is_ok() {
                let (device, what, n) = openrgb::head(&h).unwrap();
                let mut b = vec![0; n];
                s.read_exact(&mut b).unwrap();
                let answer = match what {
                    openrgb::SPEAK => 6u32.to_le_bytes().to_vec(),
                    openrgb::COUNT => 3u32.to_le_bytes().to_vec(),
                    openrgb::DATA => {
                        assert_eq!(b, 4u32.to_le_bytes());
                        all[device as usize].clone()
                    }
                    _ => {
                        heard.push((device, what, n));
                        continue;
                    }
                };
                s.write_all(&openrgb::packet(device, what, &answer)).unwrap();
            }
            heard
        });
        let mut o = OpenRgb::open(port, true, true, true).unwrap();
        let d = o.devices();
        assert_eq!(d.iter().map(|d| (d.name.as_str(), d.places.len())).collect::<Vec<_>>(), [("RAM", 8), ("RAM 2", 8)]);
        assert!(d.iter().all(|d| d.kind == Kind::Memory) && d[0].id != d[1].id);
        o.show(1, &[[1, 2, 3]; 8]).unwrap();
        drop(o);
        // The board is left to our own driver.
        assert_eq!(server.join().unwrap(), [(0, openrgb::NAME, 7), (1, openrgb::BY_LAMP, 0), (2, openrgb::BY_LAMP, 0), (2, openrgb::LAMPS, 38)]);
    }
    #[test]
    fn the_words_for_the_driver_have_the_right_size() {
        assert_eq!(size_of::<I2c>(), 64);
    }
    #[test]
    #[ignore = "asks the devices of this computer who they are"]
    fn what_is_here() {
        let t = Instant::now();
        let b = Board::open([60, 60]);
        println!("board {:?} {:?}", b.as_ref().map(|b| (b.info.clone(), b.devices().iter().map(|d| d.name.clone()).collect::<Vec<_>>())), t.elapsed());
        let t = Instant::now();
        println!("card {:?} {:?}", Card::open().map(|c| c.name), t.elapsed());
        let razer: Vec<_> = Hid::all().iter().filter(|p| p.to_lowercase().contains("vid_1532")).filter_map(|p| Hid::open(p, false)).map(|h| h.name()).collect();
        println!("razer {razer:?}");
        let t = Instant::now();
        println!("openrgb {} {:?}", connect(openrgb::PORT).is_some(), t.elapsed());
        println!("pawnio {}", pawnio());
        let t = Instant::now();
        println!("screen {:?} {:?}", look_at_the_screen(), t.elapsed());
    }
    /// How much work it is, for the devices and for the processor. They keep the last colour until the next start.
    #[test]
    #[ignore = "changes the lights of this computer"]
    fn everything_follows() {
        use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
        let used = || {
            let (mut a, mut b, mut k, mut u) = Default::default();
            unsafe { GetProcessTimes(GetCurrentProcess(), &mut a, &mut b, &mut k, &mut u).unwrap() };
            Duration::from_nanos(100 * [k, u].map(|t| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64).iter().sum::<u64>())
        };
        if let Some(mut b) = Board::open([60, 60]) {
            let l = plan(Effect::Wave).look;
            let d = b.devices();
            for (n, d) in d.iter().enumerate() {
                let t = Instant::now();
                for i in 0..20 {
                    let f = Feel { turns: i as f64 / 20.0, ..Default::default() };
                    let c: Vec<Rgb> = d.places.iter().map(|at| light::colour(&l, &f, 0, *at)).collect();
                    b.show(n, &c).unwrap();
                    b.done().unwrap();
                }
                println!("{} takes {:?} for a picture", d.id, t.elapsed() / 20);
            }
        }
        if let Some(mut c) = Card::open() {
            let t = Instant::now();
            c.show(0, &[[0, 80, 255]]).unwrap();
            println!("card takes {:?}", t.elapsed());
        }
        let found = Arc::new(Mutex::new(vec![]));
        let to = {
            let found = found.clone();
            start(Arc::new(move |f: Found| found.lock().unwrap().push(f.devices.iter().map(|d| d.id.clone()).collect::<Vec<_>>())))
        };
        for effect in [Effect::Wave, Effect::Load, Effect::Screen, Effect::Static] {
            let mut p = plan(effect);
            p.lamps = [60, 60];
            p.look.first = [0, 80, 255];
            to.send(Cmd::Plan(Some(p))).unwrap();
            // Until all are there.
            wait(if effect == Effect::Wave { 4000 } else { 500 });
            let (t, c) = (Instant::now(), used());
            wait(5000);
            println!("{effect:?}: {:.1} % of one core", (used() - c).as_secs_f64() / t.elapsed().as_secs_f64() * 100.0);
        }
        println!("{:?}", found.lock().unwrap());
        assert_eq!(found.lock().unwrap().len(), 1, "something was lost on the way");
    }
    #[test]
    #[ignore = "changes the lights of Razer's devices"]
    fn razer_follows() {
        println!("Synapse runs: {}", synapse());
        let mut r: Box<dyn Driver> = match Razer::open() {
            Some(r) => Box::new(r),
            None => {
                let m = Mice::open().expect("no device");
                // Here every message must be confirmed.
                for d in &m.0 {
                    for p in d.1.picture(&vec![[0, 80, 255]; d.1.places().len()]) {
                        Mice::tell(d, &p, true).unwrap();
                    }
                }
                Box::new(m)
            }
        };
        let devices = r.devices();
        println!("{:?}", devices.iter().map(|d| (&d.id, &d.name, d.places.len())).collect::<Vec<_>>());
        let l = plan(Effect::Wave).look;
        let t = Instant::now();
        for i in 0..60 {
            let f = Feel { turns: i as f64 / 60.0, ..Default::default() };
            for (n, d) in devices.iter().enumerate() {
                let c: Vec<Rgb> = d.places.iter().map(|at| light::colour(&l, &f, 0, *at)).collect();
                r.show(n, &c).unwrap();
            }
        }
        println!("60 pictures in {:?}", t.elapsed());
        r.beat().unwrap();
        r.leave();
    }
}

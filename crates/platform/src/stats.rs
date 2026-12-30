//! Processor, memory, disks, network traffic. Read only while something shows them.
use std::collections::HashMap;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::NetworkManagement::IpHelper::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::Ioctl::*;
use windows::Win32::System::ProcessStatus::*;
use windows::Win32::System::SystemInformation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::System::IO::DeviceIoControl;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Disk {
    pub letter: char,
    pub label: String,
    pub free: u64,
    pub total: u64,
    /// How much of the time the drive it is on was at work, 0–1.
    pub busy: f32,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Stats {
    /// 0–1.
    pub cpu: f32,
    pub mem_used: u64,
    pub mem_total: u64,
    pub disks: Vec<Disk>,
    /// Bytes per second.
    pub down: f64,
    pub up: f64,
    /// Bytes since the first look, however long ago the last one was: Windows counts on while nobody watches.
    pub down_total: u64,
    pub up_total: u64,
    /// Each logical processor, 0–1. Only measured when asked for.
    pub cores: Vec<f32>,
    /// The graphics card, also only when asked for.
    pub gpu: Option<Gpu>,
}
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Gpu {
    /// 0–1.
    pub load: f32,
    pub used: u64,
    pub total: u64,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Process {
    pub exe: String,
    pub cpu: f32,
    pub memory: u64,
}

#[derive(Default)]
pub struct Sampler {
    cpu: (u64, u64),
    net: Option<(u64, u64, Instant)>,
    /// What Windows had counted when this started.
    net_first: Option<(u64, u64)>,
    /// Idle time and time of each logical processor at the last look.
    cores: Vec<(i64, i64)>,
    /// Idle time and clock of each drive, by its number.
    drives: HashMap<u32, (i64, i64)>,
    /// `(creation_time, kernel + user)` per PID for `top()`.
    per_process: HashMap<u32, (u64, u64)>,
    process_total: u64,
    top_at: Option<Instant>,
    /// The disks as they were read last, and when.
    disks: Option<(Instant, Vec<Disk>)>,
    /// How often they were really read.
    disk_reads: u32,
}

/// How long the room on the disks counts as known. It is shown in whole gigabytes and changes slowly, and asking
/// goes to every drive; how busy they are is another matter and is asked every time.
const DISKS_EVERY: Duration = Duration::from_secs(10);

/// Go through the processes that let themselves be asked.
fn processes(f: &mut dyn FnMut(u32, HANDLE)) {
    unsafe {
        let Ok(s) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(s, &mut e).is_ok();
        while more {
            let pid = e.th32ProcessID;
            if let Some(p) = (pid > 4).then(|| OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()).flatten() {
                f(pid, p);
                let _ = CloseHandle(p);
            }
            more = Process32NextW(s, &mut e).is_ok();
        }
        let _ = CloseHandle(s);
    }
}
fn file_of(p: HANDLE, buf: &mut [u16; 1024]) -> String {
    let mut len = buf.len() as u32;
    unsafe { QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len) }.map(|_| String::from_utf16_lossy(&buf[..len as usize])).unwrap_or_default()
}
/// When it began, and the processor time it has had.
fn times_of(p: HANDLE) -> (u64, u64) {
    let (mut a, mut b, mut k, mut u) = Default::default();
    let _ = unsafe { GetProcessTimes(p, &mut a, &mut b, &mut k, &mut u) };
    (ft(a), ft(k) + ft(u))
}

/// Every process that runs this file.
pub fn pids_of(exe: &str) -> Vec<u32> {
    let (mut out, mut buf) = (vec![], [0u16; 1024]);
    processes(&mut |pid, p| {
        if file_of(p, &mut buf).eq_ignore_ascii_case(exe) {
            out.push(pid);
        }
    });
    out
}

/// The processor time everything has had until some moment. Compared with now it says who has been busy since, and
/// nothing has to be measured in between. What has ended meanwhile is not in it.
pub struct Since(HashMap<u32, (u64, u64)>);
impl Since {
    pub fn now() -> Since {
        let mut all = HashMap::new();
        processes(&mut |pid, p| {
            all.insert(pid, times_of(p));
        });
        Since(all)
    }
    /// The programs that were busiest, with their part of all the time, 0-1.
    pub fn busiest(&self, n: usize) -> Vec<(String, f32)> {
        let (mut by, mut buf) = (HashMap::<String, u64>::new(), [0u16; 1024]);
        processes(&mut |pid, p| {
            let (created, used) = times_of(p);
            let before = self.0.get(&pid).filter(|b| b.0 == created).map_or(0, |b| b.1);
            if used > before {
                *by.entry(file_of(p, &mut buf)).or_default() += used - before;
            }
        });
        let all = by.values().sum::<u64>().max(1) as f32;
        let mut v: Vec<_> = by.into_iter().filter(|x| !x.0.is_empty()).map(|(exe, t)| (exe, t as f32 / all)).collect();
        v.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        v.truncate(n);
        v
    }
}

fn ft(t: FILETIME) -> u64 {
    (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64
}
pub(crate) fn cpu_times() -> (u64, u64) {
    let (mut i, mut k, mut u) = Default::default();
    unsafe {
        let _ = GetSystemTimes(Some(&mut i), Some(&mut k), Some(&mut u));
    }
    // Kernel time includes idle time.
    (ft(i), ft(k) + ft(u))
}

#[link(name = "ntdll")]
extern "system" {
    fn NtQuerySystemInformation(class: u32, info: *mut core::ffi::c_void, len: u32, used: *mut u32) -> i32;
}
/// What Windows keeps of one logical processor, in 100 ns. Kernel time includes idle time.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CoreTimes {
    idle: i64,
    kernel: i64,
    user: i64,
    dpc: i64,
    interrupt: i64,
    interrupts: u32,
}
/// Idle time and time of each logical processor, of the group this runs in: up to 64 of them.
fn core_times() -> Vec<(i64, i64)> {
    const PROCESSOR_PERFORMANCE: u32 = 8;
    let mut all = [CoreTimes::default(); 64];
    let mut used = 0u32;
    let ok = unsafe { NtQuerySystemInformation(PROCESSOR_PERFORMANCE, all.as_mut_ptr() as _, size_of_val(&all) as u32, &mut used) } >= 0;
    if !ok {
        return vec![];
    }
    all[..(used as usize / size_of::<CoreTimes>()).min(all.len())].iter().map(|c| (c.idle, c.kernel + c.user)).collect()
}

impl Sampler {
    pub fn sample(&mut self, disks: bool, disk_activity: bool, cores: bool) -> Stats {
        let (idle, total) = cpu_times();
        let (di, dt) = (idle.saturating_sub(self.cpu.0), total.saturating_sub(self.cpu.1));
        let first_look = self.cpu.1 == 0;
        self.cpu = (idle, total);
        let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        unsafe {
            let _ = GlobalMemoryStatusEx(&mut m);
        }
        let (rx, tx) = traffic();
        let now = Instant::now();
        let (mut down, mut up) = (0.0, 0.0);
        if let Some((r0, t0, at)) = self.net {
            let s = (now - at).as_secs_f64().max(0.001);
            (down, up) = (rx.saturating_sub(r0) as f64 / s, tx.saturating_sub(t0) as f64 / s);
        }
        self.net = Some((rx, tx, now));
        // A counter that went back belongs to another interface: begin again there.
        let first = *self.net_first.get_or_insert((rx, tx));
        if rx < first.0 || tx < first.1 {
            self.net_first = Some((rx, tx));
        }
        let first = self.net_first.unwrap_or((rx, tx));
        let (down_total, up_total) = (rx - first.0, tx - first.1);
        let mut list = match &self.disks {
            _ if !disks => {
                self.disks = None;
                vec![]
            }
            Some((at, known)) if !disk_activity && now - *at < DISKS_EVERY => known.clone(),
            _ => {
                let read = self::disks();
                self.disk_reads += 1;
                self.disks = Some((now, read.clone()));
                read
            }
        };
        if disk_activity && !list.is_empty() {
            self.activity(&mut list);
        } else {
            self.drives.clear();
        }
        let cores = if cores {
            let now = core_times();
            // The first look has nothing to compare with, and neither has one after processors came or went.
            let load = if now.len() == self.cores.len() { self.cores.iter().zip(&now).map(|(was, now)| busy(*was, *now)).collect() } else { vec![0.0; now.len()] };
            self.cores = now;
            load
        } else {
            self.cores.clear();
            vec![]
        };
        Stats {
            cpu: if first_look || dt == 0 { 0.0 } else { 1.0 - di as f32 / dt as f32 },
            mem_used: m.ullTotalPhys - m.ullAvailPhys,
            mem_total: m.ullTotalPhys,
            disks: list,
            down,
            up,
            down_total,
            up_total,
            cores,
            gpu: None,
        }
    }

    /// Partitions of one drive share its activity, as in Task Manager.
    fn activity(&mut self, disks: &mut [Disk]) {
        let mut seen = std::collections::HashMap::new();
        for d in disks {
            let Some(n) = drive(d.letter) else { continue };
            let Some(now) = seen.get(&n).copied().or_else(|| drive_times(n)) else { continue };
            seen.insert(n, now);
            d.busy = self.drives.get(&n).map_or(0.0, |was| busy(*was, now));
        }
        self.drives = seen;
    }

    /// Drop cached per-process timings so reopening the widget starts fresh.
    pub fn clear_top(&mut self) {
        self.per_process.clear();
        self.process_total = 0;
        self.top_at = None;
    }

    /// The hungriest programs, processes of one program added together.
    pub fn top(&mut self, n: usize, by_memory: bool) -> Vec<Process> {
        let now = Instant::now();
        // When the widget was closed (e.g. with no stats island on the bar), old deltas are stale.
        if self.top_at.is_some_and(|t| now.saturating_duration_since(t) > Duration::from_secs(5)) {
            self.clear_top();
        }
        let mut by_exe: HashMap<String, (f32, u64)> = HashMap::new();
        let mut seen = HashMap::with_capacity(self.per_process.len());
        let (_, total) = cpu_times();
        let dt = total.saturating_sub(self.process_total).max(1);
        let mut buf = [0u16; 1024];
        processes(&mut |pid, p| {
            let mut c = PROCESS_MEMORY_COUNTERS_EX::default();
            let _ = unsafe { GetProcessMemoryInfo(p, &mut c as *mut _ as _, size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32) };
            let (created, used) = times_of(p);
            let exe = file_of(p, &mut buf);
            let cpu = process_cpu(self.per_process.get(&pid).copied(), created, used, dt);
            seen.insert(pid, (created, used));
            if !exe.is_empty() {
                let entry = by_exe.entry(exe).or_insert((0.0, 0));
                entry.0 += cpu;
                entry.1 += c.PrivateUsage as u64;
            }
        });
        self.per_process = seen;
        self.process_total = total;
        self.top_at = Some(now);
        let mut out: Vec<Process> = by_exe.into_iter().map(|(exe, (cpu, memory))| Process { exe, cpu, memory }).collect();
        if by_memory {
            out.sort_by_key(|p| std::cmp::Reverse(p.memory));
        } else {
            out.sort_by(|a, b| b.cpu.total_cmp(&a.cpu).then(b.memory.cmp(&a.memory)));
        }
        out.truncate(n);
        out
    }
}

fn process_cpu(old: Option<(u64, u64)>, created: u64, used: u64, dt: u64) -> f32 {
    match old {
        // Ignore a reused PID so a new process does not inherit an old one's CPU delta.
        Some((old_created, old_used)) if old_created == created && dt > 0 => used.saturating_sub(old_used) as f32 / dt as f32,
        _ => 0.0,
    }
}

fn traffic() -> (u64, u64) {
    unsafe {
        // Only the interface that leads to the internet; virtual ones would count twice.
        let mut i = 0u32;
        if GetBestInterface(u32::from_le_bytes([1, 1, 1, 1]), &mut i) != 0 {
            return (0, 0);
        }
        let mut row = MIB_IF_ROW2 { InterfaceIndex: i, ..Default::default() };
        if GetIfEntry2(&mut row).is_err() {
            return (0, 0);
        }
        (row.InOctets, row.OutOctets)
    }
}

/// The part of the time between two readings of (idle time, clock) that was not idle.
fn busy(was: (i64, i64), now: (i64, i64)) -> f32 {
    let (idle, time) = (now.0 - was.0, now.1 - was.1);
    if time <= 0 {
        return 0.0;
    }
    (1.0 - idle as f64 / time as f64).clamp(0.0, 1.0) as f32
}
/// Ask a drive something that needs no rights and does not wake it up.
pub(crate) fn ask<T: Default>(path: &str, code: u32) -> Option<T> {
    unsafe {
        let h = CreateFileW(&HSTRING::from(path), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, Default::default(), None).ok()?;
        let (mut out, mut n) = (T::default(), 0u32);
        let done = DeviceIoControl(h, code, None, 0, Some(&mut out as *mut T as _), size_of::<T>() as u32, Some(&mut n), None);
        let _ = CloseHandle(h);
        done.ok().map(|_| out)
    }
}
/// The number of the drive a letter is on. A volume over several drives has none.
fn drive(letter: char) -> Option<u32> {
    ask::<STORAGE_DEVICE_NUMBER>(&format!(r"\\.\{letter}:"), IOCTL_STORAGE_GET_DEVICE_NUMBER).map(|d| d.DeviceNumber)
}
fn drive_times(n: u32) -> Option<(i64, i64)> {
    ask::<DISK_PERFORMANCE>(&format!(r"\\.\PhysicalDrive{n}"), IOCTL_DISK_PERFORMANCE).map(|p| (p.IdleTime, p.QueryTime))
}

/// The letters of the disks that are built in, or behave like it.
pub(crate) fn fixed() -> Vec<char> {
    const FIXED: u32 = 3;
    let mask = unsafe { GetLogicalDrives() };
    let letters = (0..26u32).filter(|i| mask & (1 << i) != 0).map(|i| (b'A' + i as u8) as char);
    letters.filter(|l| unsafe { GetDriveTypeW(&HSTRING::from(format!("{l}:\\"))) == FIXED }).collect()
}
pub fn disks() -> Vec<Disk> {
    fixed()
        .into_iter()
        .filter_map(|letter| unsafe {
            let root = HSTRING::from(format!("{letter}:\\"));
            let (mut free, mut total) = (0u64, 0u64);
            GetDiskFreeSpaceExW(&root, Some(&mut free), Some(&mut total), None).ok()?;
            let mut b = [0u16; 64];
            let _ = GetVolumeInformationW(&root, Some(&mut b), None, None, None, None);
            (total > 0).then(|| Disk { letter, label: crate::util::text(&b), free, total, busy: 0.0 })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn who_has_been_busy_since() {
        let since = Since::now();
        let t = Instant::now();
        while t.elapsed() < Duration::from_millis(120) {
            std::hint::black_box(cpu_times());
        }
        let me = std::env::current_exe().unwrap().to_string_lossy().into_owned();
        let v = since.busiest(1000);
        assert!(v.iter().any(|x| x.0.eq_ignore_ascii_case(&me) && x.1 > 0.0));
        assert!(v.iter().map(|x| x.1).sum::<f32>() <= 1.001);
    }
    #[test]
    fn activity_is_the_time_not_idle() {
        assert_eq!(busy((0, 0), (75, 100)), 0.25);
        assert_eq!(busy((50, 100), (50, 200)), 1.0);
        // The two clocks are not read at the very same moment.
        assert_eq!(busy((0, 0), (101, 100)), 0.0);
        assert_eq!(busy((10, 100), (10, 100)), 0.0);
        // After a drive was taken out and another has its number.
        assert_eq!(busy((500, 900), (1, 2)), 0.0);
    }
    #[test]
    fn process_cpu_ignores_reused_pids_and_clears_state() {
        assert_eq!(process_cpu(None, 10, 50, 100), 0.0);
        assert_eq!(process_cpu(Some((10, 20)), 10, 45, 100), 0.25);
        assert_eq!(process_cpu(Some((10, 20)), 99, 45, 100), 0.0);
        let mut s = Sampler { process_total: 123, top_at: Some(Instant::now()), ..Default::default() };
        s.per_process.insert(42, (10, 20));
        s.clear_top();
        assert!(s.per_process.is_empty());
        assert_eq!(s.process_total, 0);
        assert!(s.top_at.is_none());
    }
    #[test]
    fn every_processor_is_measured() {
        let n = std::thread::available_parallelism().unwrap().get().min(64);
        let mut s = Sampler::default();
        // Nothing to compare the first look with.
        assert_eq!(s.sample(false, false, true).cores, vec![0.0; n]);
        let mut x = 0u64;
        let until = Instant::now() + Duration::from_millis(120);
        while Instant::now() < until {
            x = std::hint::black_box(x.wrapping_mul(31).wrapping_add(7));
        }
        let cores = s.sample(false, false, true).cores;
        assert_eq!(cores.len(), n);
        assert!(cores.iter().all(|c| (0.0..=1.0).contains(c)), "{cores:?}");
        // This test itself kept one of them busy.
        assert!(cores.iter().any(|c| *c > 0.2), "{cores:?}");
        assert!(s.sample(false, false, false).cores.is_empty());
    }
    #[test]
    fn the_room_on_the_disks_is_not_asked_for_every_time() {
        let mut s = Sampler::default();
        let first = s.sample(true, false, false).disks;
        let again = s.sample(true, false, false).disks;
        assert_eq!((s.disk_reads, &first), (1, &again));
        // Whoever looks at how busy they are has opened the panel, and gets it fresh.
        s.sample(true, true, false);
        assert_eq!(s.disk_reads, 2);
        s.sample(true, false, false);
        assert_eq!(s.disk_reads, 2);
        // What is ten seconds old is asked for again.
        s.disks.as_mut().unwrap().0 -= DISKS_EVERY;
        s.sample(true, false, false);
        assert_eq!(s.disk_reads, 3);
        // Nobody shows them: nothing is kept, and the next one who does starts afresh.
        assert!(s.sample(false, false, false).disks.is_empty());
        assert!(s.disks.is_none());
        s.sample(true, false, false);
        assert_eq!(s.disk_reads, 4);
    }
    #[test]
    fn sample_skips_disks_and_clears_drive_history_when_unused() {
        let mut s = Sampler::default();
        s.drives.insert(0, (10, 20));
        let out = s.sample(false, false, true);
        assert!(out.disks.is_empty());
        assert!(s.drives.is_empty());
    }
}

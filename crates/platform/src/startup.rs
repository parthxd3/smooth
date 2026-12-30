//! What starts when the user signs in: the lists Task Manager shows, and its switches for them. Nothing is removed.
use crate::util::*;
use smooth_core::removal::split;
use std::path::{Path, PathBuf};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::EnhancedStorage::PKEY_Link_TargetParsingPath;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::ProcessStatus::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    User,
    Everyone,
    /// The same for programs of 32 bits.
    Everyone32,
    UserFolder,
    EveryoneFolder,
    /// A task of an app from the Store: the name is its family, a backslash, and the task.
    Package,
}
impl Place {
    const ALL: [Place; 6] = [Place::User, Place::Everyone, Place::Everyone32, Place::UserFolder, Place::EveryoneFolder, Place::Package];
    /// Only an administrator may change it.
    pub fn shared(self) -> bool {
        matches!(self, Place::Everyone | Place::Everyone32 | Place::EveryoneFolder)
    }
    fn root(self) -> HKEY {
        if self.shared() {
            HKEY_LOCAL_MACHINE
        } else {
            HKEY_CURRENT_USER
        }
    }
    /// Where the switches are.
    fn switches(self) -> &'static str {
        match self {
            Place::User | Place::Everyone => r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run",
            Place::Everyone32 => r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run32",
            Place::UserFolder | Place::EveryoneFolder => r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\StartupFolder",
            Place::Package => PACKAGES,
        }
    }
}
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN32: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run";
const PACKAGES: &str = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\SystemAppData";

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub place: Place,
    /// As Windows knows it.
    pub key: String,
    pub name: String,
    pub program: String,
    pub on: bool,
    /// The program is not there any more.
    pub gone: bool,
    /// Memory and seconds of processor time since it was started, if it is running.
    pub running: Option<(u64, u64)>,
}

/// Is that switch on? Without one it is. The lowest bit says off.
fn on(switch: Option<&[u8]>) -> bool {
    switch.and_then(|b| b.first()).is_none_or(|b| b & 1 == 0)
}
/// The switch as Task Manager writes it: with the time, if it is off.
fn switch(on: bool, now: u64) -> [u8; 12] {
    let mut b = [0u8; 12];
    b[0] = if on { 2 } else { 3 };
    if !on {
        b[4..].copy_from_slice(&now.to_le_bytes());
    }
    b
}
/// Programs that only start another say nothing about it by their own name.
fn telling(program: &str) -> bool {
    let windows = std::env::var("SystemRoot").unwrap_or_default().to_lowercase() + "\\";
    let p = program.to_lowercase();
    !p.is_empty() && !p.starts_with(&windows) && !p.ends_with("\\update.exe")
}
fn item(place: Place, key: String, program: String, on: bool) -> Item {
    // A name without a folder is looked for by Windows, so nothing can be said about it.
    let gone = Path::new(&program).is_absolute() && !Path::new(&program).exists();
    let name = if telling(&program) && !gone { crate::wins::describe(&program) } else { key.trim_end_matches(".lnk").to_string() };
    Item { place, name, key, program, on, gone, running: None }
}

/// Everything there is. Looks into many files, so not for the thread of the interface.
pub fn list() -> Vec<Item> {
    let mut out = vec![];
    for p in Place::ALL {
        match p {
            Place::User | Place::Everyone | Place::Everyone32 => {
                let run = if p == Place::Everyone32 { RUN32 } else { RUN };
                for n in reg_values(p.root(), run).into_iter().filter(|n| !n.is_empty()) {
                    let line = reg_text(p.root(), run, &n).unwrap_or_default();
                    let (program, _) = split(&line, |p| Path::new(p).is_file());
                    if !program.is_empty() {
                        let on = on(reg_bytes(p.root(), p.switches(), &n).as_deref());
                        out.push(item(p, n, program, on));
                    }
                }
            }
            Place::UserFolder | Place::EveryoneFolder => {
                let Some(dir) = folder(p) else { continue };
                for f in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                    let n = f.file_name().to_string_lossy().into_owned();
                    if n.eq_ignore_ascii_case("desktop.ini") {
                        continue;
                    }
                    let path = f.path().to_string_lossy().into_owned();
                    let program = target(&path).filter(|t| !t.is_empty()).unwrap_or(path);
                    let on = on(reg_bytes(p.root(), p.switches(), &n).as_deref());
                    out.push(item(p, n, program, on));
                }
            }
            Place::Package => {
                for family in reg_keys(HKEY_CURRENT_USER, PACKAGES) {
                    for task in reg_keys(HKEY_CURRENT_USER, &format!(r"{PACKAGES}\{family}")) {
                        let key = format!(r"{family}\{task}");
                        let at = format!(r"{PACKAGES}\{key}");
                        // Other things are kept here too; only what starts something has both.
                        let (Some(state), Some(_)) = (reg_u32(HKEY_CURRENT_USER, &at, "State"), reg_u32(HKEY_CURRENT_USER, &at, "UserEnabledStartupOnce")) else { continue };
                        let name = family.split('_').next().and_then(|n| n.rsplit('.').next()).unwrap_or(&family).to_string();
                        out.push(Item { place: p, key, name, program: String::new(), on: matches!(state, 2 | 4), gone: false, running: None });
                    }
                }
            }
        }
    }
    let all = processes();
    for i in &mut out {
        let p = i.program.to_lowercase();
        // The program next to it that keeps it up to date starts the real one.
        let beside = p.strip_suffix("update.exe").filter(|d| d.ends_with('\\')).map(str::to_string);
        let mine = all.iter().filter(|x| !p.is_empty() && (x.0 == p || beside.as_ref().is_some_and(|d| x.0.starts_with(d))));
        let sum = mine.fold((0, 0, 0), |a, x| (a.0 + 1, a.1 + x.1, a.2 + x.2));
        i.running = (sum.0 > 0).then_some((sum.1, sum.2));
    }
    out.sort_by_cached_key(|i| (!i.on, i.name.to_lowercase()));
    out
}
fn folder(p: Place) -> Option<PathBuf> {
    let id = if p == Place::UserFolder { &FOLDERID_Startup } else { &FOLDERID_CommonStartup };
    unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok().map(take).filter(|p| !p.is_empty()).map(PathBuf::from) }
}
fn target(link: &str) -> Option<String> {
    unsafe {
        let i: IShellItem2 = SHCreateItemFromParsingName(&HSTRING::from(link), None).ok()?;
        i.GetString(&PKEY_Link_TargetParsingPath).ok().map(take)
    }
}
/// Path in small letters, memory, and seconds of processor time of everything that runs.
fn processes() -> Vec<(String, u64, u64)> {
    let mut out = vec![];
    unsafe {
        let Ok(s) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(s, &mut e).is_ok();
        while more {
            let pid = e.th32ProcessID;
            if let Some(path) = process_path(pid).filter(|_| pid > 4) {
                if let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                    let mut c = PROCESS_MEMORY_COUNTERS_EX::default();
                    let _ = GetProcessMemoryInfo(p, &mut c as *mut _ as _, size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32);
                    let (mut a, mut b, mut k, mut u) = Default::default();
                    let _ = GetProcessTimes(p, &mut a, &mut b, &mut k, &mut u);
                    let _ = CloseHandle(p);
                    let ft = |t: FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
                    out.push((path.to_lowercase(), c.PrivateUsage as u64, (ft(k) + ft(u)) / 10_000_000));
                }
            }
            more = Process32NextW(s, &mut e).is_ok();
        }
        let _ = CloseHandle(s);
    }
    out
}

/// Turn one on or off. Something for everyone on the computer needs an administrator: Windows asks the user, and
/// another copy of this program does it. `Ok(false)`: the user said no.
pub fn set(place: Place, key: &str, on: bool) -> Result<bool> {
    if !place.shared() || crate::wins::elevated(std::process::id()) {
        return write(place, key, on).map(|_| true);
    }
    let n = Place::ALL.iter().position(|p| *p == place).unwrap_or(0);
    let name: String = key.encode_utf16().map(|c| format!("{c:04x}")).collect();
    let exe = std::env::current_exe().unwrap_or_default();
    let (exe, args) = (HSTRING::from(exe.as_os_str()), HSTRING::from(format!("--startup {n} {name} {}", on as u8)));
    unsafe {
        let mut i = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS,
            lpVerb: w!("runas"),
            lpFile: PCWSTR(exe.as_ptr()),
            lpParameters: PCWSTR(args.as_ptr()),
            nShow: SW_HIDE.0,
            ..Default::default()
        };
        if let Err(e) = ShellExecuteExW(&mut i) {
            return if e.code() == ERROR_CANCELLED.to_hresult() { Ok(false) } else { Err(e) };
        }
        WaitForSingleObject(i.hProcess, 15_000);
        let mut code = 1;
        let _ = GetExitCodeProcess(i.hProcess, &mut code);
        let _ = CloseHandle(i.hProcess);
        if code == 0 {
            Ok(true)
        } else {
            Err(E_FAIL.into())
        }
    }
}
/// The other copy: a list, the name in hexadecimal, and 1 or 0. It changes a switch of something that is there, and nothing else.
pub fn told(list: &str, name: &str, to: &str) -> Result<()> {
    let place = list.parse::<usize>().ok().and_then(|n| Place::ALL.get(n).copied()).filter(|p| p.shared()).ok_or(E_INVALIDARG)?;
    let key = unhex(name).ok_or(E_INVALIDARG)?;
    let there = match place {
        Place::EveryoneFolder => folder(place).is_some_and(|d| !key.contains(['\\', '/']) && d.join(&key).is_file()),
        p => reg_values(p.root(), if p == Place::Everyone32 { RUN32 } else { RUN }).contains(&key),
    };
    if !there || !matches!(to, "0" | "1") {
        return Err(E_INVALIDARG.into());
    }
    write(place, &key, to == "1")
}
fn unhex(s: &str) -> Option<String> {
    let units: Option<Vec<u16>> = s.as_bytes().chunks(4).map(|c| u16::from_str_radix(std::str::from_utf8(c).ok().filter(|c| c.len() == 4)?, 16).ok()).collect();
    String::from_utf16(&units?).ok().filter(|s| !s.is_empty())
}
fn write(place: Place, key: &str, on: bool) -> Result<()> {
    if place == Place::Package {
        // On, or switched off by the user.
        return reg_set_u32(HKEY_CURRENT_USER, &format!(r"{PACKAGES}\{key}"), "State", if on { 2 } else { 1 });
    }
    let t = unsafe { GetSystemTimeAsFileTime() };
    reg_set_bytes(place.root(), place.switches(), key, &switch(on, (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn switches_are_those_of_task_manager() {
        assert!(on(None) && on(Some(&[2, 0, 0])) && on(Some(&[6])) && on(Some(&[])));
        assert!(!on(Some(&[3, 0])) && !on(Some(&[7])));
        assert_eq!(switch(true, 99), [2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        let off = switch(false, 0x0102_0304_0506_0708);
        assert!(!on(Some(&off)));
        assert_eq!(off[4..], [8, 7, 6, 5, 4, 3, 2, 1]);
    }
    #[test]
    fn names_survive_the_way_to_the_other_copy() {
        let name = "Zoë \"x\" & 日本";
        let hex: String = name.encode_utf16().map(|c| format!("{c:04x}")).collect();
        assert_eq!(unhex(&hex).as_deref(), Some(name));
        for bad in ["", "00", "zzzz", "0041004"] {
            assert_eq!(unhex(bad), None, "{bad}");
        }
        // It only changes what is there, and only for everyone.
        assert!(told("0", &hex, "1").is_err() && told("1", &hex, "1").is_err() && told("9", &hex, "1").is_err());
    }
    #[test]
    fn the_list_can_be_read() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
        }
        let t = std::time::Instant::now();
        let all = list();
        println!(
            "{} on, {} off, {} gone, {} running, in {:?}",
            all.iter().filter(|i| i.on).count(),
            all.iter().filter(|i| !i.on).count(),
            all.iter().filter(|i| i.gone).count(),
            all.iter().filter(|i| i.running.is_some()).count(),
            t.elapsed()
        );
        assert!(all.iter().all(|i| !i.name.is_empty() && !i.key.is_empty()));
    }
}

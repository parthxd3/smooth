//! What takes up room: old temporary files, large files, apps nobody opens. Only looked for while somebody asks.
use crate::util;
use std::collections::HashMap;
use std::fs::DirEntry;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, SystemTime};
use windows::core::*;
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::UI::Shell::*;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Room {
    /// Old temporary files: how many, and how large all of them are.
    pub temp: (u64, u64),
    pub bin: (u64, u64),
    /// Path and size, the largest first.
    pub large: Vec<(String, u64)>,
    /// App ids, and when Windows last saw them started, in seconds since 1970.
    pub used: HashMap<String, i64>,
}

/// A setup may need its temporary files again after a restart.
const OLD: Duration = Duration::from_secs(7 * 86400);
const LARGE: u64 = 100 << 20;
/// More than this and the rest is left out: a page is waiting.
const MOST: usize = 400_000;

/// The folder for temporary files, if it looks like one. A wrong setting must not lead to someone's documents.
fn temp() -> Option<PathBuf> {
    let t = std::fs::canonicalize(std::env::temp_dir()).ok()?;
    let fits = t.components().count() > 3 && t.file_name().is_some_and(|n| n.eq_ignore_ascii_case("temp") || n.eq_ignore_ascii_case("tmp"));
    fits.then_some(t)
}

/// Every file below some folders, several folders at a time: most of it is waiting for the disk. Links to elsewhere are
/// not followed. What `f` makes of the files comes back together.
fn walk<T: Send>(roots: Vec<PathBuf>, f: impl Fn(&DirEntry, &std::fs::Metadata) -> Option<T> + Sync) -> Vec<T> {
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(2, 8);
    let (mut open, mut out, mut seen) = (roots, vec![], 0);
    while !open.is_empty() && seen < MOST {
        let next = AtomicUsize::new(0);
        let look = || {
            let (mut dirs, mut found, mut n) = (vec![], vec![], 0);
            while let Some(d) = open.get(next.fetch_add(1, Relaxed)) {
                for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
                    n += 1;
                    let Ok(m) = e.metadata() else { continue };
                    if m.is_dir() {
                        dirs.push(e.path());
                    } else if m.is_file() {
                        found.extend(f(&e, &m));
                    }
                }
            }
            (dirs, found, n)
        };
        let parts: Vec<_> = std::thread::scope(|s| {
            let all: Vec<_> = (0..threads.min(open.len())).map(|_| s.spawn(look)).collect();
            all.into_iter().filter_map(|t| t.join().ok()).collect()
        });
        open = vec![];
        for (dirs, found, n) in parts {
            open.extend(dirs);
            out.extend(found);
            seen += n;
        }
    }
    out
}
fn old(m: &std::fs::Metadata, now: SystemTime) -> bool {
    let age = |t: std::io::Result<SystemTime>| t.ok().and_then(|t| now.duration_since(t).ok()).unwrap_or_default();
    // A file that was unpacked keeps an old date of its own, so when it came counts too.
    age(m.modified()) > OLD && age(m.created()) > OLD
}
/// Delete the old files of a folder, and folders left empty by that. How much room that made.
fn clear(dir: &Path, now: SystemTime) -> u64 {
    let mut freed = 0;
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let Ok(m) = e.metadata() else { continue };
        if m.is_dir() {
            let got = clear(&e.path(), now);
            freed += got;
            if got > 0 {
                // This only works when it is empty.
                let _ = std::fs::remove_dir(e.path());
            }
        } else if m.is_file() && old(&m, now) && std::fs::remove_file(e.path()).is_ok() {
            freed += m.len();
        }
    }
    freed
}
pub fn clear_temp() -> u64 {
    temp().map_or(0, |t| clear(&t, SystemTime::now()))
}

pub fn look() -> Room {
    let now = SystemTime::now();
    let mut r = Room::default();
    let sizes = walk(temp().into_iter().collect(), |_, m| old(m, now).then_some(m.len()));
    r.temp = (sizes.len() as u64, sizes.iter().sum());
    let mut q = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
    if unsafe { SHQueryRecycleBinW(PCWSTR::null(), &mut q) }.is_ok() {
        r.bin = (q.i64NumItems.max(0) as u64, q.i64Size.max(0) as u64);
    }
    let mut dirs: Vec<PathBuf> = vec![];
    for id in [FOLDERID_Downloads, FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Videos, FOLDERID_Pictures, FOLDERID_Music] {
        // Someone may keep one of them within another.
        if let Some(d) = util::folder(&id).filter(|d| !dirs.iter().any(|x| d.starts_with(x))) {
            dirs.retain(|x| !x.starts_with(&d));
            dirs.push(d);
        }
    }
    r.large = walk(dirs, |e, m| (m.len() >= LARGE).then(|| (e.path().to_string_lossy().into_owned(), m.len())));
    r.large.sort_by_key(|f| std::cmp::Reverse(f.1));
    r.large.truncate(12);
    r.used = used();
    r
}

/// Windows asks before it empties it.
pub fn empty_bin() {
    unsafe {
        let _ = SHEmptyRecycleBinW(None, PCWSTR::null(), 0);
    }
}

/// When each app was last started from Explorer. Windows writes it down with every letter moved by 13.
fn used() -> HashMap<String, i64> {
    const LIST: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\UserAssist";
    let mut out = HashMap::new();
    for list in util::reg_keys(HKEY_CURRENT_USER, LIST) {
        let path = format!(r"{LIST}\{list}\Count");
        for name in util::reg_values(HKEY_CURRENT_USER, &path) {
            if let Some(t) = util::reg_bytes(HKEY_CURRENT_USER, &path, &name).and_then(|b| last(&b)) {
                let t0 = out.entry(moved(&name)).or_insert(t);
                *t0 = t.max(*t0);
            }
        }
    }
    out
}
fn moved(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'a'..='z' => ((c as u8 - b'a' + 13) % 26 + b'a') as char,
            'A'..='Z' => ((c as u8 - b'A' + 13) % 26 + b'A') as char,
            c => c,
        })
        .collect()
}
/// The time in one entry, a number of 100 ns since 1601 at a fixed place.
fn last(b: &[u8]) -> Option<i64> {
    let t = u64::from_le_bytes(b.get(60..68)?.try_into().ok()?);
    (t > 0).then_some((t / 10_000_000) as i64 - 11_644_473_600).filter(|t| *t > 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_old_files_go() {
        let dir = std::env::temp_dir().join(format!("smooth-clean-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("a/b")).unwrap();
        std::fs::create_dir_all(dir.join("empty")).unwrap();
        std::fs::write(dir.join("a/b/x"), [0; 10]).unwrap();
        std::fs::write(dir.join("y"), [0; 5]).unwrap();
        assert_eq!(clear(&dir, SystemTime::now()), 0);
        assert!(dir.join("a/b/x").exists());
        let later = SystemTime::now() + OLD + Duration::from_secs(60);
        assert_eq!(clear(&dir, later), 15);
        assert!(!dir.join("a").exists() && !dir.join("y").exists());
        assert!(dir.join("empty").exists(), "a folder that was empty before may be waiting for something");
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn reads_when_an_app_was_started() {
        assert_eq!(moved("Zvpebfbsg.JvaqbjfGrezvany_8jrxlo3q8oojr!Ncc"), "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App");
        let mut b = vec![0u8; 72];
        assert_eq!(last(&b), None);
        b[60..68].copy_from_slice(&((1_700_000_000u64 + 11_644_473_600) * 10_000_000).to_le_bytes());
        assert_eq!(last(&b), Some(1_700_000_000));
        assert_eq!(last(&b[..50]), None);
    }
    #[test]
    #[ignore = "reads the folders of this computer, and changes nothing"]
    fn room_of_this_computer() {
        let t = std::time::Instant::now();
        let r = look();
        println!("{:?}: temp {:?}, bin {:?}, {} large files, {} apps with a time", t.elapsed(), r.temp, r.bin, r.large.len(), r.used.len());
        assert!(!r.used.is_empty());
    }
}

//! What an app offers in its menu on the taskbar: its own tasks, and what it opened last.
//!
//! The recent files come from Windows. The tasks are in a file the app has written, named after a sum of its id. That format
//! is not documented; what does not look like it is left alone.
use crate::util::text;
use windows::core::*;
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Storage::EnhancedStorage::{PKEY_AppUserModel_IsDestListSeparator, PKEY_Title};

use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::Common::IObjectArray;
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::Win32::UI::Shell::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Jump {
    pub title: String,
    /// A file, or the program of a task.
    pub path: String,
    pub args: String,
    /// Something the app does, not something it opened.
    pub task: bool,
}

/// The name of the file: a CRC-64 of the id in capitals.
fn name(id: &str) -> String {
    let sum = id.to_uppercase().encode_utf16().flat_map(u16::to_le_bytes).fold(u64::MAX, |sum, b| {
        let mut c = (sum ^ b as u64) & 255;
        for _ in 0..8 {
            c = if c & 1 == 1 { c >> 1 ^ 0x92C6_4265_D321_39A4 } else { c >> 1 };
        }
        c ^ sum >> 8
    });
    format!("{sum:x}")
}

/// Reads the parts of such a file; `link` gets the rest of it and says how long the link at its beginning is.
struct Reader<'a> {
    b: &'a [u8],
}
impl Reader<'_> {
    fn take(&mut self, n: usize) -> Option<&[u8]> {
        let (a, b) = self.b.split_at_checked(n)?;
        self.b = b;
        Some(a)
    }
    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
}
const LINK: [u8; 16] = [0x01, 0x14, 0x02, 0, 0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46];
const END: u32 = 0xBABF_FBAB;
fn tasks<T>(b: &[u8], mut link: impl FnMut(&[u8]) -> Option<(usize, Option<T>)>) -> Option<Vec<T>> {
    let mut r = Reader { b };
    let (version, groups, _) = (r.u32()?, r.u32()?, r.u32()?);
    if version != 2 {
        return None;
    }
    let mut out = vec![];
    for _ in 0..groups.min(16) {
        let kind = r.u32()?;
        let count = match kind {
            // A group of the app's own has a title.
            0 => {
                let n = u16::from_le_bytes(r.take(2)?.try_into().ok()?) as usize;
                r.take(n * 2)?;
                r.u32()?
            }
            1 => {
                r.u32()?;
                0
            }
            2 => r.u32()?,
            _ => return Some(out),
        };
        for _ in 0..count.min(64) {
            if r.take(16)? != LINK {
                return Some(out);
            }
            let Some((n, x)) = link(r.b) else { return Some(out) };
            r.take(n)?;
            // Pages an app lists under a title of its own are left to the app; its tasks are what cannot be had elsewhere.
            out.extend(x.filter(|_| kind == 2));
        }
        if r.u32()? != END {
            return Some(out);
        }
    }
    Some(out)
}

/// A title may be the name of a text in some file.
fn resolved(s: String) -> String {
    if !s.starts_with('@') {
        return s;
    }
    let mut b = [0u16; 256];
    unsafe { SHLoadIndirectString(&HSTRING::from(&s), &mut b, None) }.map(|_| text(&b)).unwrap_or_default()
}
fn of_link(l: &IShellLinkW, task: bool) -> Option<Jump> {
    unsafe {
        let p: IPropertyStore = l.cast().ok()?;
        let get = |k: &PROPERTYKEY| p.GetValue(k).ok();
        if get(&PKEY_AppUserModel_IsDestListSeparator).is_some_and(|v| bool::try_from(&v).unwrap_or(false)) {
            return None;
        }
        let mut b = [0u16; 1024];
        l.GetPath(&mut b, std::ptr::null_mut(), 0).ok()?;
        let path = text(&b);
        b.fill(0);
        let _ = l.GetArguments(&mut b);
        let args = text(&b);
        let title = resolved(get(&PKEY_Title).map(|v| v.to_string()).unwrap_or_default());
        let title = if title.is_empty() { std::path::Path::new(&path).file_name()?.to_string_lossy().into_owned() } else { title };
        (!path.is_empty()).then_some(Jump { title, path, args, task })
    }
}
fn read_link(b: &[u8]) -> Option<(usize, Option<Jump>)> {
    unsafe {
        let s = SHCreateMemStream(Some(b))?;
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        l.cast::<IPersistStream>().ok()?.Load(&s).ok()?;
        let mut at = 0u64;
        s.Seek(0, STREAM_SEEK_CUR, Some(&mut at)).ok()?;
        (at > 0).then(|| (at as usize, of_link(&l, true)))
    }
}

/// What the app opened last, the newest first. Things on other computers are left out: asking for them could take long.
fn recent(id: &str, max: usize) -> Result<Vec<Jump>> {
    unsafe {
        let d: IApplicationDocumentLists = CoCreateInstance(&ApplicationDocumentLists, None, CLSCTX_INPROC_SERVER)?;
        d.SetAppID(&HSTRING::from(id))?;
        let list: IObjectArray = d.GetList(ADLT_RECENT, max as u32 * 2)?;
        let mut out: Vec<Jump> = vec![];
        for i in 0..list.GetCount()? {
            let x: IUnknown = list.GetAt(i)?;
            let path = match (x.cast::<IShellItem>(), x.cast::<IShellLinkW>()) {
                (Ok(s), _) => s.GetDisplayName(SIGDN_FILESYSPATH).map(crate::util::take).unwrap_or_default(),
                (_, Ok(l)) => of_link(&l, false).filter(|j| j.args.is_empty()).map(|j| j.path).unwrap_or_default(),
                _ => continue,
            };
            let Some(title) = std::path::Path::new(&path).file_name().map(|n| n.to_string_lossy().into_owned()) else { continue };
            if !path.starts_with("\\\\") && !out.iter().any(|o| o.path == path) && std::path::Path::new(&path).exists() {
                out.push(Jump { title, path, args: String::new(), task: false });
            }
            if out.len() == max {
                break;
            }
        }
        Ok(out)
    }
}

/// The tasks of an app and up to `max` things it opened last. An app may go by more than one id; the first that knows
/// something counts.
pub fn of(ids: &[String], max: usize) -> Vec<Jump> {
    let Some(dir) = std::env::var_os("APPDATA").map(|d| std::path::PathBuf::from(d).join(r"Microsoft\Windows\Recent\CustomDestinations")) else { return vec![] };
    for id in ids {
        let file = std::fs::read(dir.join(name(id)).with_extension("customDestinations-ms")).unwrap_or_default();
        let mut v = tasks(&file, read_link).unwrap_or_default();
        v.truncate(max);
        v.extend(recent(id, max).unwrap_or_default());
        if !v.is_empty() {
            return v;
        }
    }
    vec![]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_file_of_an_app() {
        assert_eq!(name("Microsoft.Windows.Explorer"), "f01b4d95cf55d32a");
        assert_eq!(name("chrome"), "5d696d521de238c3");
    }
    /// Links are three bytes here: a number and two more.
    fn file(groups: &[(u32, &[u8])]) -> Vec<u8> {
        let mut b = [2u32, groups.len() as u32, 0].iter().flat_map(|n| n.to_le_bytes()).collect::<Vec<u8>>();
        for (kind, links) in groups {
            b.extend(kind.to_le_bytes());
            match kind {
                0 => b.extend([2, 0, b'a', 0, b'b', 0]),
                1 => b.extend(1u32.to_le_bytes()),
                _ => {}
            }
            if *kind != 1 {
                b.extend((links.len() as u32).to_le_bytes());
            }
            for l in *links {
                b.extend(LINK);
                b.extend([*l, 0, 0]);
            }
            b.extend(END.to_le_bytes());
        }
        b
    }
    #[test]
    fn only_tasks_are_taken() {
        let link = |b: &[u8]| Some((3, Some(*b.first()?)));
        assert_eq!(tasks(&file(&[(0, &[1, 2]), (1, &[]), (2, &[3, 4])]), link), Some(vec![3, 4]));
        assert_eq!(tasks(&file(&[(9, &[1])]), link), Some(vec![]));
    }
    #[test]
    fn any_bytes_will_do() {
        let link = |b: &[u8]| Some((b.first().map_or(0, |n| *n as usize), Some(0u8)));
        let whole = file(&[(0, &[1, 2]), (2, &[3, 4])]);
        for n in 0..whole.len() {
            let _ = tasks(&whole[..n], link);
            let mut bent = whole.clone();
            bent[n] = 255;
            let _ = tasks(&bent, link);
        }
        assert_eq!(tasks::<u8>(b"", |_| None), None);
    }
    #[test]
    #[ignore = "reads what the apps of this computer have written"]
    fn apps_of_this_computer() {
        crate::util::thread("jumps", || {
            for id in ["Chrome", "MSEdge", "Microsoft.VisualStudioCode", "Microsoft.Windows.Explorer", "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App"] {
                let t = std::time::Instant::now();
                let v = of(&[id.into()], 6);
                println!("{id}: {} tasks, {} files, {:?}", v.iter().filter(|j| j.task).count(), v.iter().filter(|j| !j.task).count(), t.elapsed());
                v.iter().filter(|j| j.task).for_each(|j| println!("  {} | {}", j.title, util_name(&j.path)));
            }
        });
        std::thread::sleep(std::time::Duration::from_secs(3));
    }
    fn util_name(p: &str) -> String {
        crate::util::file_stem(p)
    }
}

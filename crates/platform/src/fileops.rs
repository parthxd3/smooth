//! Copying, moving, renaming and packing files, the way Explorer does it: with its progress, its questions, and Ctrl+Z.
use crate::util::take;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use windows::core::*;
use windows::Win32::Foundation::{E_ABORT, E_FAIL};
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::*;

#[derive(Clone, Debug, PartialEq)]
pub enum Job {
    CopyTo(PathBuf),
    MoveTo(PathBuf),
    Rename(String),
    /// Into the Recycle Bin.
    Recycle,
}

fn item(p: &Path) -> Result<IShellItem> {
    unsafe { SHCreateItemFromParsingName(&HSTRING::from(p.as_os_str()), None) }
}
/// Slow. Whether it was done; `false` if the user changed their mind.
pub fn run(files: &[PathBuf], job: &Job) -> Result<bool> {
    let (files, job) = (files.to_vec(), job.clone());
    // These objects want a thread that does not share.
    std::thread::spawn(move || unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let done = apply(&files, &job);
        CoUninitialize();
        done
    })
    .join()
    .unwrap_or(Err(E_FAIL.into()))
}
unsafe fn apply(files: &[PathBuf], job: &Job) -> Result<bool> {
    unsafe {
        let o: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        let mut flags = FOF_ALLOWUNDO | FOF_NOCONFIRMMKDIR;
        if *job == Job::Recycle {
            flags |= FOF_NOCONFIRMATION | FOFX_RECYCLEONDELETE;
        }
        o.SetOperationFlags(flags)?;
        let to = match job {
            Job::CopyTo(d) | Job::MoveTo(d) => Some(item(d)?),
            _ => None,
        };
        for f in files {
            let f = item(f)?;
            match job {
                Job::CopyTo(_) => o.CopyItem(&f, to.as_ref().unwrap(), None, None)?,
                Job::MoveTo(_) => o.MoveItem(&f, to.as_ref().unwrap(), None, None)?,
                Job::Rename(n) => o.RenameItem(&f, &HSTRING::from(n), None)?,
                Job::Recycle => o.DeleteItem(&f, None)?,
            }
        }
        match o.PerformOperations() {
            Err(e) if e.code() == E_ABORT || e.code().0 as u32 == 0x8027_0000 => Ok(false),
            Err(e) => Err(e),
            Ok(()) => Ok(!o.GetAnyOperationsAborted()?.as_bool()),
        }
    }
}
/// Slow. Pack a file or a folder next to itself, with the program Windows has for it.
pub fn zip(path: &Path) -> std::result::Result<PathBuf, String> {
    let none = || "?".to_string();
    let (dir, name) = (path.parent().ok_or_else(none)?, path.file_name().ok_or_else(none)?);
    let stem = if path.is_dir() { name } else { path.file_stem().unwrap_or(name) };
    let out = dir.join(smooth_core::filename::free(&stem.to_string_lossy(), "zip", |n| dir.join(n).exists()));
    let tar = PathBuf::from(std::env::var_os("SystemRoot").ok_or_else(none)?).join(r"System32\tar.exe");
    // `./` in front, or a name that begins with a dash or an at sign would mean something else.
    let done = std::process::Command::new(tar).current_dir(dir).arg("-a").arg("-cf").arg(&out).arg(Path::new(".").join(name)).creation_flags(0x0800_0000).output().map_err(|e| e.to_string())?;
    if done.status.success() {
        return Ok(out);
    }
    let _ = std::fs::remove_file(&out);
    Err(String::from_utf8_lossy(&done.stderr).trim().into())
}
/// Ask with which program to open it.
pub fn open_with(path: &str) {
    let path = HSTRING::from(path);
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let _ = SHOpenWithDialog(None, &OPENASINFO { pcszFile: PCWSTR(path.as_ptr()), pcszClass: PCWSTR::null(), oaifInFlags: OAIF_EXEC | OAIF_ALLOW_REGISTRATION });
        CoUninitialize();
    });
}
/// Let the user choose a folder. Blocks.
pub fn choose_folder(title: &str, button: &str) -> Option<PathBuf> {
    let (title, button) = (HSTRING::from(title), HSTRING::from(button));
    let ask = move || unsafe {
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL)?;
        d.SetOptions(d.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)?;
        d.SetTitle(&title)?;
        d.SetOkButtonLabel(&button)?;
        d.Show(None)?;
        d.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH).map(|p| PathBuf::from(take(p)))
    };
    let own = std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let r: Result<PathBuf> = ask();
        CoUninitialize();
        r.ok()
    });
    own.join().ok().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn files_are_copied_renamed_moved_and_packed() {
        let dir = std::env::temp_dir().join(format!("smooth-fileops-{}", std::process::id()));
        let sub = dir.join("to");
        std::fs::create_dir_all(&sub).unwrap();
        let a = dir.join("-a b.txt");
        std::fs::write(&a, "hello").unwrap();
        assert!(run(std::slice::from_ref(&a), &Job::CopyTo(sub.clone())).unwrap());
        assert_eq!(std::fs::read_to_string(sub.join("-a b.txt")).unwrap(), "hello");
        assert!(run(std::slice::from_ref(&a), &Job::Rename("c.txt".into())).unwrap());
        assert!(!a.exists() && dir.join("c.txt").exists());
        assert!(run(&[dir.join("c.txt")], &Job::MoveTo(sub.clone())).unwrap());
        assert!(!dir.join("c.txt").exists() && sub.join("c.txt").exists());
        let one = zip(&sub).unwrap();
        assert_eq!((one.file_name().unwrap().to_str().unwrap(), zip(&sub).unwrap().file_name().unwrap().to_str().unwrap()), ("to.zip", "to (2).zip"));
        assert_eq!(&std::fs::read(&one).unwrap()[..2], b"PK");
        assert!(zip(&sub.join("-a b.txt")).is_ok());
        assert!(run(&[dir.join("nobody")], &Job::Recycle).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

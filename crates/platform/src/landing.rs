//! Tells when a download is complete. Windows says when a name changes in the folder; nothing is looked at in between.
use crate::Post;
use smooth_core::landed::landed;
use std::path::PathBuf;
use std::sync::Arc;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Threading::*;
use windows::Win32::System::IO::*;

struct Handle(HANDLE);
// SAFETY: these handles belong to the process, not to a thread.
unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
/// It goes on until this is dropped.
pub struct Watch(Arc<Handle>);
impl Drop for Watch {
    fn drop(&mut self) {
        unsafe {
            let _ = SetEvent(self.0 .0);
        }
    }
}

/// `post` gets the path of each file that is complete.
pub fn watch(dir: PathBuf, post: Post<String>) -> Option<Watch> {
    let stop = Arc::new(Handle(unsafe { CreateEventW(None, true, false, None) }.ok()?));
    let end = stop.clone();
    crate::util::thread("downloads", move || unsafe {
        let open = CreateFileW(
            &HSTRING::from(dir.as_os_str()),
            FILE_LIST_DIRECTORY.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED,
            None,
        );
        let (Ok(folder), Ok(ready)) = (open.map(Handle), CreateEventW(None, false, false, None).map(Handle)) else { return };
        // It has to begin at a whole number of four bytes.
        let mut b = vec![0u32; 4096];
        let mut old = String::new();
        loop {
            let mut o = OVERLAPPED { hEvent: ready.0, ..Default::default() };
            if ReadDirectoryChangesW(folder.0, b.as_mut_ptr() as _, (b.len() * 4) as u32, false, FILE_NOTIFY_CHANGE_FILE_NAME, None, Some(&mut o), None).is_err() {
                return;
            }
            let stopped = WaitForMultipleObjects(&[end.0, ready.0], false, INFINITE) == WAIT_OBJECT_0;
            if stopped {
                let _ = CancelIoEx(folder.0, Some(&o));
            }
            let mut n = 0;
            // The memory is in use until this is over, also after it was called off.
            let done = GetOverlappedResult(folder.0, &o, &mut n, true).is_ok();
            if stopped || !done {
                return;
            }
            for (what, name) in changes(&b, n as usize) {
                if what == FILE_ACTION_RENAMED_OLD_NAME {
                    old = name;
                } else if what == FILE_ACTION_RENAMED_NEW_NAME && landed(&old, &name) {
                    post(dir.join(name).to_string_lossy().into_owned());
                }
            }
        }
    });
    Some(Watch(stop))
}

/// What happened, and to which name, out of a chain of `FILE_NOTIFY_INFORMATION` with `n` bytes.
fn changes(b: &[u32], n: usize) -> Vec<(FILE_ACTION, String)> {
    // The last name may end in the middle of four bytes.
    let words = &b[..n.div_ceil(4).min(b.len())];
    let (mut at, mut out) = (0, vec![]);
    while let [next, action, len, ..] = words.get(at..).unwrap_or(&[]) {
        let units = *len as usize / 2;
        let name: Vec<u16> = words[at + 3..].iter().flat_map(|w| [*w as u16, (*w >> 16) as u16]).take(units).collect();
        out.push((FILE_ACTION(*action), String::from_utf16_lossy(&name)));
        if *next < 4 {
            break;
        }
        at += *next as usize / 4;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_finished_download_is_told_once() {
        let dir = std::env::temp_dir().join(format!("smooth-landing-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let tx = std::sync::Mutex::new(tx);
        let w = watch(dir.clone(), Arc::new(move |p| drop(tx.lock().unwrap().send(p)))).unwrap();
        // The folder has to be open before anything happens in it.
        std::thread::sleep(std::time::Duration::from_millis(150));
        let (part, whole) = (dir.join("Unconfirmed 1.crdownload"), dir.join("Bücher 2026.pdf"));
        std::fs::write(&part, b"x").unwrap();
        std::fs::rename(&part, &whole).unwrap();
        std::fs::rename(&whole, dir.join("other.pdf")).unwrap();
        let got = rx.recv_timeout(std::time::Duration::from_secs(5));
        assert_eq!(got.as_deref(), Ok(whole.to_str().unwrap()));
        assert!(rx.recv_timeout(std::time::Duration::from_millis(150)).is_err());
        drop(w);
        // The thread lets go of the folder and of `post`.
        assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(5)), Err(std::sync::mpsc::RecvTimeoutError::Disconnected));
        std::fs::remove_dir_all(dir).unwrap();
    }
}

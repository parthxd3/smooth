//! Things nobody else should read: kept in a file only this account can open, and chance that cannot be guessed.
use std::path::Path;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Security::Cryptography::*;

fn blob(b: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB { cbData: b.len() as u32, pbData: b.as_ptr() as *mut u8 }
}
/// Windows writes the result somewhere of its own.
unsafe fn take(b: CRYPT_INTEGER_BLOB) -> Vec<u8> {
    let v = std::slice::from_raw_parts(b.pbData, b.cbData as usize).to_vec();
    // Nothing of it stays behind in memory that is given back.
    std::ptr::write_bytes(b.pbData, 0, b.cbData as usize);
    let _ = LocalFree(Some(HLOCAL(b.pbData as _)));
    v
}
pub fn lock(plain: &[u8]) -> Result<Vec<u8>> {
    unsafe {
        let mut out = CRYPT_INTEGER_BLOB::default();
        CryptProtectData(&blob(plain), PCWSTR::null(), None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)?;
        Ok(take(out))
    }
}
pub fn unlock(locked: &[u8]) -> Result<Vec<u8>> {
    unsafe {
        let mut out = CRYPT_INTEGER_BLOB::default();
        CryptUnprotectData(&blob(locked), None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)?;
        Ok(take(out))
    }
}
/// Keep a word in a file, or forget it when it is empty.
pub fn keep(path: &Path, word: &str) -> std::result::Result<(), String> {
    if word.is_empty() {
        return match std::fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        };
    }
    let b = lock(word.as_bytes()).map_err(|e| e.message())?;
    let part = path.with_extension("part");
    std::fs::write(&part, b).and_then(|_| std::fs::rename(&part, path)).map_err(|e| e.to_string())
}
pub fn read(path: &Path) -> Option<String> {
    String::from_utf8(unlock(&std::fs::read(path).ok()?).ok()?).ok()
}

/// `n` characters nobody can guess.
pub fn chance(n: usize) -> Option<String> {
    const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut b = vec![0u8; n];
    unsafe { BCryptGenRandom(None, &mut b, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.ok().ok()?;
    Some(b.iter().map(|x| SIGNS[(x & 63) as usize] as char).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_locked_on_the_disk() {
        let p = std::env::temp_dir().join(format!("smooth-secret-{}", std::process::id()));
        keep(&p, "sk-ant-secret").unwrap();
        assert!(!String::from_utf8_lossy(&std::fs::read(&p).unwrap()).contains("secret"));
        assert_eq!(read(&p).as_deref(), Some("sk-ant-secret"));
        keep(&p, "").unwrap();
        assert!(!p.exists() && read(&p).is_none());
        keep(&p, "").unwrap();
    }
    #[test]
    fn chance_differs() {
        let (a, b) = (chance(22).unwrap(), chance(22).unwrap());
        assert!(a.len() == 22 && a != b);
    }
}

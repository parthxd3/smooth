//! Names of files, and what the beginning of one looks like as text.

/// Why Windows would not take this as the name of a file.
pub fn wrong(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    let device =
        matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") || stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.ends_with(|c: char| c.is_ascii_digit() && c != '0');
    name.trim().is_empty() || device || name.ends_with(['.', ' ']) || name.contains(|c: char| c < ' ' || "\\/:*?\"<>|".contains(c)) || name.encode_utf16().count() > 255
}
/// A name nobody has yet: `Report.zip`, `Report (2).zip`…
pub fn free(stem: &str, ext: &str, taken: impl Fn(&str) -> bool) -> String {
    let first = format!("{stem}.{ext}");
    std::iter::once(first).chain((2..).map(|n| format!("{stem} ({n}).{ext}"))).find(|n| !taken(n)).unwrap_or_default()
}
/// The beginning of a file as text, or nothing if it is something else.
pub fn text(b: &[u8], whole: bool) -> Option<String> {
    let t = match b {
        [0xFF, 0xFE, rest @ ..] => String::from_utf16_lossy(&rest.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()),
        _ => {
            let b = b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(b);
            match std::str::from_utf8(b) {
                Ok(t) => t.into(),
                // The end may be in the middle of a letter.
                Err(e) if !whole && b.len() - e.valid_up_to() < 4 => std::str::from_utf8(&b[..e.valid_up_to()]).ok()?.into(),
                Err(_) => return None,
            }
        }
    };
    (!t.contains('\0') && !t.trim().is_empty()).then(|| t.replace("\r\n", "\n").replace('\t', "    "))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_windows_refuses() {
        for n in ["", " ", "a/b", "a:b", "con", "NUL.txt", "com1.log", "what?", "end.", "end ", "a\nb"] {
            assert!(wrong(n), "{n:?}");
        }
        for n in ["Report.pdf", "contents", "com10", ".gitignore", "日本.txt", "a b"] {
            assert!(!wrong(n), "{n:?}");
        }
        assert!(wrong(&"x".repeat(256)));
    }
    #[test]
    fn a_free_name() {
        assert_eq!(free("a", "zip", |_| false), "a.zip");
        assert_eq!(free("a", "zip", |n| ["a.zip", "a (2).zip"].contains(&n)), "a (3).zip");
    }
    #[test]
    fn what_is_text() {
        assert_eq!(text(b"a\r\n\tb", true).as_deref(), Some("a\n    b"));
        assert_eq!(text("żó".as_bytes().split_last().unwrap().1, false).as_deref(), Some("ż"));
        assert_eq!(text("żó".as_bytes().split_last().unwrap().1, true), None);
        assert_eq!(text(b"MZ\0\x01", true), None);
        assert_eq!(text(&[0xFF, 0xFE, b'h', 0, b'i', 0], true).as_deref(), Some("hi"));
        assert_eq!(text(b"", true), None);
    }
}

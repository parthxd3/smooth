//! Files on another computer: the words of SFTP (version 3) and of FTP. Who carries them is no concern of this.

/// One entry of a folder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub folder: bool,
    /// Points to something else. Whether that is a folder shows when it is opened.
    pub link: bool,
    pub size: u64,
    /// Seconds since 1970, 0 if unknown.
    pub time: i64,
}
impl Entry {
    /// Folders first, then by name, as everywhere on this computer.
    pub fn sort(v: &mut [Entry]) {
        v.sort_by_cached_key(|e| (!e.folder, e.name.to_lowercase(), e.name.clone()));
    }
}
/// A name from outside that may become the name of a file here: no path, no device, nothing Windows would change.
pub fn safe_name(s: &str) -> Option<String> {
    let bad = |c: char| c.is_control() || "<>:\"/\\|?*".contains(c);
    let s: String = s.chars().map(|c| if bad(c) { '_' } else { c }).collect();
    let s = s.trim_end_matches(['.', ' ']);
    if s.is_empty() {
        return None;
    }
    let stem = s.split('.').next()?.trim_end().to_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.as_bytes()[3].is_ascii_digit());
    Some(if device { format!("_{s}") } else { s.into() })
}
/// `a/b` and `c`, however many strokes there are.
pub fn join(folder: &str, name: &str) -> String {
    format!("{}/{name}", folder.trim_end_matches('/'))
}
pub fn parent(folder: &str) -> String {
    match folder.trim_end_matches('/').rsplit_once('/') {
        Some(("", _)) | None => "/".into(),
        Some((a, _)) => a.into(),
    }
}

pub mod packet {
    use super::Entry;
    pub const HELLO: u8 = 1;
    pub const VERSION: u8 = 2;
    pub const OPEN: u8 = 3;
    pub const CLOSE: u8 = 4;
    pub const READ: u8 = 5;
    pub const WRITE: u8 = 6;
    pub const OPEN_FOLDER: u8 = 11;
    pub const READ_FOLDER: u8 = 12;
    pub const REMOVE: u8 = 13;
    pub const MAKE_FOLDER: u8 = 14;
    pub const REMOVE_FOLDER: u8 = 15;
    pub const REAL_PATH: u8 = 16;
    pub const STAT: u8 = 17;
    pub const RENAME: u8 = 18;
    pub const STATUS: u8 = 101;
    pub const HANDLE: u8 = 102;
    pub const DATA: u8 = 103;
    pub const NAMES: u8 = 104;
    pub const ABOUT: u8 = 105;
    /// Status: done, and nothing more to come.
    pub const OK: u32 = 0;
    pub const END: u32 = 1;
    /// How a file is opened: for reading, or new for writing.
    pub const FOR_READING: u32 = 1;
    pub const FOR_WRITING: u32 = 2 | 8 | 16;
    /// Longer than any server sends.
    pub const LONGEST: usize = 1 << 20;

    /// Builds one: `Out::new(OPEN, 7).text("/x").long(1).done()`.
    pub struct Out(Vec<u8>);
    impl Out {
        pub fn new(kind: u8, id: u32) -> Out {
            Out(vec![0, 0, 0, 0, kind]).long(id)
        }
        pub fn long(mut self, n: u32) -> Out {
            self.0.extend(n.to_be_bytes());
            self
        }
        pub fn huge(mut self, n: u64) -> Out {
            self.0.extend(n.to_be_bytes());
            self
        }
        pub fn bytes(mut self, b: &[u8]) -> Out {
            self.0.extend((b.len() as u32).to_be_bytes());
            self.0.extend(b);
            self
        }
        pub fn text(self, s: &str) -> Out {
            self.bytes(s.as_bytes())
        }
        pub fn done(mut self) -> Vec<u8> {
            let n = (self.0.len() - 4) as u32;
            self.0[..4].copy_from_slice(&n.to_be_bytes());
            self.0
        }
    }
    #[derive(Clone, Copy)]
    pub struct In<'a>(pub &'a [u8]);
    impl<'a> In<'a> {
        fn take(&mut self, n: usize) -> Option<&'a [u8]> {
            let (a, b) = self.0.split_at_checked(n)?;
            self.0 = b;
            Some(a)
        }
        pub fn byte(&mut self) -> Option<u8> {
            self.take(1).map(|b| b[0])
        }
        pub fn long(&mut self) -> Option<u32> {
            Some(u32::from_be_bytes(self.take(4)?.try_into().ok()?))
        }
        pub fn huge(&mut self) -> Option<u64> {
            Some(u64::from_be_bytes(self.take(8)?.try_into().ok()?))
        }
        pub fn bytes(&mut self) -> Option<&'a [u8]> {
            let n = self.long()? as usize;
            self.take(n)
        }
        pub fn text(&mut self) -> Option<String> {
            Some(String::from_utf8_lossy(self.bytes()?).into_owned())
        }
        /// Size, kind and time of a file.
        pub fn about(&mut self) -> Option<Entry> {
            let mut e = Entry::default();
            let has = self.long()?;
            if has & 1 != 0 {
                e.size = self.huge()?;
            }
            if has & 2 != 0 {
                self.take(8)?;
            }
            if has & 4 != 0 {
                let mode = self.long()? & 0o170000;
                (e.folder, e.link) = (mode == 0o040000, mode == 0o120000);
            }
            if has & 8 != 0 {
                self.take(4)?;
                e.time = self.long()? as i64;
            }
            if has & 0x8000_0000 != 0 {
                for _ in 0..self.long()?.min(100) {
                    self.bytes()?;
                    self.bytes()?;
                }
            }
            Some(e)
        }
        pub fn names(&mut self) -> Option<Vec<Entry>> {
            let mut v = vec![];
            for _ in 0..self.long()? {
                let name = self.text()?;
                self.bytes()?;
                v.push(Entry { name, ..self.about()? });
            }
            Some(v)
        }
    }
}

pub mod ftp {
    use super::Entry;
    use crate::date::Date;
    /// The number of an answer, and whether more lines of it follow: `220-Hello` goes on until `220 `.
    pub fn answer(line: &str) -> Option<(u16, bool)> {
        let n = line.get(..3)?.parse().ok().filter(|n| (100..600).contains(n))?;
        match line.as_bytes().get(3) {
            None | Some(b' ') => Some((n, false)),
            Some(b'-') => Some((n, true)),
            _ => None,
        }
    }
    /// Where the other side waits: `(|||6446|)`.
    pub fn port(line: &str) -> Option<u16> {
        let s = &line[line.find('(')? + 1..];
        let d = s.chars().next()?;
        s.split(d).nth(3)?.parse().ok().filter(|p| *p > 0)
    }
    /// The older answer, with the address in it. The address is not believed: it could be anybody's.
    pub fn old_port(line: &str) -> Option<u16> {
        let v: Vec<u16> = line.get(4..)?.split(|c: char| !c.is_ascii_digit()).filter(|s| !s.is_empty()).map(|s| s.parse().ok().filter(|n| *n < 256)).collect::<Option<_>>()?;
        let v = v.get(v.len().checked_sub(6)?..)?;
        Some(v[4] * 256 + v[5]).filter(|p| *p > 0)
    }
    /// The folder in `257 "/home/x" is the current directory`.
    pub fn folder(line: &str) -> Option<String> {
        let s = &line[line.find('"')? + 1..];
        let mut out = String::new();
        let mut c = s.chars().peekable();
        while let Some(x) = c.next() {
            if x == '"' {
                if c.peek() != Some(&'"') {
                    return Some(out);
                }
                c.next();
            }
            out.push(x);
        }
        None
    }
    /// Names end up in orders, one per line. One with a line break would be two orders.
    pub fn fits(s: &str) -> bool {
        !s.contains(['\r', '\n', '\0'])
    }
    /// `type=file;size=12;modify=20260102030405; name`, made to be read by programs.
    pub fn machine(line: &str) -> Option<Entry> {
        let (facts, name) = line.trim_end_matches(['\r', '\n']).split_once(' ')?;
        let mut e = Entry { name: name.into(), ..Default::default() };
        for f in facts.split(';') {
            let (k, v) = f.split_once('=').unwrap_or((f, ""));
            match k.to_lowercase().as_str() {
                "type" => match v.to_lowercase().as_str() {
                    "dir" => e.folder = true,
                    "cdir" | "pdir" => return None,
                    t => e.link = t.contains("link"),
                },
                "size" => e.size = v.parse().unwrap_or(0),
                "modify" => {
                    let n = |a: usize, b: usize| v.get(a..b).and_then(|s| s.parse::<i64>().ok());
                    if let (Some(y), Some(m), Some(d), Some(h), Some(min), Some(s)) = (n(0, 4), n(4, 6), n(6, 8), n(8, 10), n(10, 12), n(12, 14)) {
                        e.time = at(y, m, d) + h * 3600 + min * 60 + s;
                    }
                }
                _ => {}
            }
        }
        (!e.name.is_empty()).then_some(e)
    }
    fn at(y: i64, m: i64, d: i64) -> i64 {
        if !(1970..3000).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
            return 0;
        }
        Date::new(y as i32, m as u8, d as u8).at(0)
    }
    /// A line made to be read by people, as Unix (`-rw-r--r-- 1 a b 12 Jan  2 03:04 name`) or Windows
    /// (`01-02-26 03:04AM <DIR> name`) writes it. `today`: for lines without a year.
    pub fn line(s: &str, today: Date) -> Option<Entry> {
        let s = s.trim_end_matches(['\r', '\n']);
        let mut rest = s;
        let mut word = || {
            rest = rest.trim_start();
            let n = rest.find(' ').unwrap_or(rest.len());
            let (a, b) = rest.split_at(n);
            rest = b;
            a
        };
        if s.starts_with(|c: char| c.is_ascii_digit()) {
            let day: Vec<i64> = word().split('-').filter_map(|n| n.parse().ok()).collect();
            let [m, d, y] = day[..] else { return None };
            let clock = word();
            let (h, min) = clock.get(..5)?.split_once(':')?;
            let h: i64 = h.parse().ok()?;
            let h = match clock.get(5..) {
                Some("PM") => h % 12 + 12,
                Some("AM") => h % 12,
                _ => h,
            };
            let what = word();
            let time = at(
                if y < 70 {
                    y + 2000
                } else if y < 100 {
                    y + 1900
                } else {
                    y
                },
                m,
                d,
            ) + h * 3600
                + min.parse::<i64>().ok()? * 60;
            let e = Entry { name: rest.trim_start().into(), folder: what == "<DIR>", link: false, size: what.parse().unwrap_or(0), time };
            return (!e.name.is_empty()).then_some(e);
        }
        let mode = word();
        if mode.len() < 10 || !"-dlbcps".contains(mode.chars().next()?) {
            return None;
        }
        // How many names, of whom, of which group. Some leave one out, so the month is what counts.
        const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
        let mut size = 0;
        let mut month = None;
        for _ in 0..5 {
            let w = word();
            if let Some(m) = MONTHS.iter().position(|m| w.eq_ignore_ascii_case(m)) {
                month = Some(m as i64 + 1);
                break;
            }
            size = w.parse().unwrap_or(0);
        }
        let (m, d, when) = (month?, word().parse().ok()?, word());
        let time = match when.split_once(':') {
            Some((h, min)) => {
                let t = |y: i32| at(y as i64, m, d);
                // Without a year it was within the last one.
                let y = if t(today.y) > today.at(0) + 86400 { today.y - 1 } else { today.y };
                t(y) + h.parse::<i64>().ok()? * 3600 + min.parse::<i64>().ok()? * 60
            }
            None => at(when.parse().ok()?, m, d),
        };
        // One space, and then the name begins, which may begin with one too.
        let name = rest.strip_prefix(' ')?;
        let link = mode.starts_with('l');
        let name = if link { name.split(" -> ").next()? } else { name };
        (!name.is_empty() && name != "." && name != "..").then(|| Entry { name: name.into(), folder: mode.starts_with('d'), link, size, time })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::date::Date;
    #[test]
    fn packets_are_built_and_read() {
        use packet::*;
        let p = Out::new(OPEN, 7).text("/x").long(FOR_WRITING).done();
        assert_eq!(p, [0, 0, 0, 15, 3, 0, 0, 0, 7, 0, 0, 0, 2, b'/', b'x', 0, 0, 0, 26]);
        let about = |mode: u32| {
            let mut v = 0x0000_000Fu32.to_be_bytes().to_vec();
            v.extend(5u64.to_be_bytes());
            [1u32, 2, mode, 100, 200].iter().for_each(|n| v.extend(n.to_be_bytes()));
            v
        };
        let mut v = vec![0, 0, 0, 2];
        for (n, m) in [("a", 0o100644), ("b", 0o040755)] {
            v.extend([&[0, 0, 0, 1][..], n.as_bytes(), &[0, 0, 0, 1, b'x']].concat());
            v.extend(about(m));
        }
        let mut names = In(&v).names().unwrap();
        assert_eq!((names[0].size, names[0].folder, names[0].time, names[1].folder), (5, false, 200, true));
        Entry::sort(&mut names);
        assert_eq!(names[0].name, "b");
        // Whatever is missing, it only says no. Also when it claims to be long.
        assert!((0..v.len()).all(|n| In(&v[..n]).names().is_none()));
        assert_eq!(In(&[255, 255, 255, 255, 0]).bytes(), None);
    }
    #[test]
    fn names_from_outside_stay_where_they_belong() {
        let s = |n: &str| safe_name(n).unwrap_or_default();
        assert_eq!(["a.txt", "../../x", r"C:\x", "nul", "COM1.log", "a. .", "..", "x\ny", "comic"].map(s), ["a.txt", ".._.._x", "C__x", "_nul", "_COM1.log", "a", "", "x_y", "comic"]);
        assert_eq!([join("/", "a"), join("/a/", "b"), parent("/a/b/"), parent("/a"), parent("/")], ["/a", "/a/b", "/a", "/", "/"]);
    }
    #[test]
    fn ftp_answers_are_read() {
        use ftp::*;
        assert_eq!(["220 Hi", "220-Hi", "220", " 220 x", "22", "abc x", "2200"].map(answer), [Some((220, false)), Some((220, true)), Some((220, false)), None, None, None, None]);
        assert_eq!(port("229 Entering Extended Passive Mode (|||6446|)"), Some(6446));
        assert_eq!(old_port("227 Entering Passive Mode (192,168,1,2,200,13)."), Some(200 * 256 + 13));
        assert_eq!(old_port("227 no"), None);
        assert_eq!(folder("257 \"/a \"\"b\"\"\" is current").as_deref(), Some("/a \"b\""));
        assert!(fits("a b") && !fits("a\r\nDELE b"));
    }
    #[test]
    fn every_kind_of_list_is_read() {
        use ftp::*;
        let day = Date::new(2026, 3, 5);
        let e = |name: &str, folder, link, size, time| Some(Entry { name: name.into(), folder, link, size, time });
        assert_eq!(machine("type=file;size=12;modify=20260102030405; a b.txt\r\n"), e("a b.txt", false, false, 12, Date::new(2026, 1, 2).at(0) + 3 * 3600 + 4 * 60 + 5));
        assert_eq!(machine("Type=dir;Modify=x; d"), e("d", true, false, 0, 0));
        assert_eq!(machine("type=cdir; ."), None);
        assert_eq!(line("-rw-r--r--   1 me  users   1234 Jan  2 03:04 a  b.txt", day), e("a  b.txt", false, false, 1234, Date::new(2026, 1, 2).at(0) + 3 * 3600 + 4 * 60));
        assert_eq!(line("drwxr-xr-x 2 me users 4096 Dec 30 2024 docs", day), e("docs", true, false, 4096, Date::new(2024, 12, 30).at(0)));
        assert_eq!(line("-rw-r--r-- 1 me users 1 Dec 30 10:00 old", day).unwrap().time, Date::new(2025, 12, 30).at(0) + 36000);
        assert_eq!(line("lrwxrwxrwx 1 0 0 7 Mar  1 2020 bin -> usr/bin", day), e("bin", false, true, 7, Date::new(2020, 3, 1).at(0)));
        assert_eq!(line("01-02-26  03:04PM       <DIR>          My Files", day), e("My Files", true, false, 0, Date::new(2026, 1, 2).at(0) + 15 * 3600 + 4 * 60));
        assert_eq!(line("01-02-2026  12:04AM  55 x.bin", day), e("x.bin", false, false, 55, Date::new(2026, 1, 2).at(0) + 4 * 60));
        for s in ["total 12", "", "drwxr-xr-x 2 me users 4096 Dec 30 2024 ..", "-rw-r--r--", "99-99-99 x"] {
            assert_eq!(line(s, day), None, "{s}");
        }
    }
}

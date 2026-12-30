//! Shortcuts of one's own: `Win+Alt+T = wt.exe`. The keys always include Win, which is what tells them from typing.
use crate::layout::Snap;

pub const CTRL: u8 = 1;
pub const ALT: u8 = 2;
pub const SHIFT: u8 = 4;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bind {
    /// `CTRL`, `ALT` and `SHIFT`, added up.
    pub mods: u8,
    /// The virtual key of Windows.
    pub vk: u16,
    /// As it is shown: `Win + Alt + T`.
    pub keys: String,
    pub target: String,
}

/// What a shortcut leads to. A name the shell knows, or something to open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Start,
    Search,
    Quick,
    Clipboard,
    Notifications,
    Home,
    Weather,
    Todo,
    ScreenTime,
    Picker,
    OnTop,
    Focus,
    /// The microphone off for every program, or on again.
    Mic,
    /// Into the next meeting.
    Meeting,
    /// Have the selected text changed.
    Words,
    /// The page for the phone.
    Phone,
    Desktop,
    Settings,
    NextScreen,
    /// The panel for films and pictures of the screen, and what it does.
    Capture,
    Record,
    Lights,
    /// The window for SSH, files elsewhere and serial ports.
    Connections,
    Whiteboard,
    /// The screen as it is, to draw on.
    Draw,
    Replay,
    Picture,
    Snap(Snap),
    /// A part of the screen and a workspace of one's own, by name.
    Zone(String),
    Space(String),
    /// In percent.
    Volume(u32),
    Mute(bool),
    /// Do not disturb.
    Quiet(bool),
    Dark(bool),
    /// An output with this in its name, and the bar kept under a name.
    Output(String),
    Profile(String),
    /// A program, a file, a folder or an address.
    Open(String),
}

/// The names that are understood instead of a program, for the settings to list.
pub const NAMES: &str =
    "start, search, quick, clipboard, notifications, home, weather, todo, screen time, colour picker, on top, focus, mute microphone, join meeting, change text, phone, desktop, settings, next screen, capture, record, lights, connections, whiteboard, draw on screen, save replay, screen picture, snap left, snap right, snap centre, zone …, workspace …, volume 30, mute, unmute, quiet on, quiet off, dark, light, output …, profile …";

fn key(name: &str) -> Option<(u16, String)> {
    let n = name.to_ascii_lowercase();
    let named = |vk: u16, shown: &str| Some((vk, shown.to_string()));
    match n.as_str() {
        "left" => named(0x25, "←"),
        "up" => named(0x26, "↑"),
        "right" => named(0x27, "→"),
        "down" => named(0x28, "↓"),
        "space" => named(0x20, "Space"),
        "enter" | "return" => named(0x0D, "Enter"),
        "esc" | "escape" => named(0x1B, "Esc"),
        "home" => named(0x24, "Home"),
        "end" => named(0x23, "End"),
        "pageup" | "pgup" => named(0x21, "PgUp"),
        "pagedown" | "pgdn" => named(0x22, "PgDn"),
        "insert" | "ins" => named(0x2D, "Ins"),
        "delete" | "del" => named(0x2E, "Del"),
        _ => {
            let mut c = n.chars();
            match (c.next(), c.as_str()) {
                (Some(l @ ('a'..='z' | '0'..='9')), "") => Some((l.to_ascii_uppercase() as u16, l.to_ascii_uppercase().to_string())),
                (Some('f'), d) => d.parse::<u16>().ok().filter(|d| (1..=24).contains(d)).map(|d| (0x6F + d, format!("F{d}"))),
                _ => None,
            }
        }
    }
}

/// `Win+Alt+T = wt.exe`. Nothing for what is not a shortcut: no Win, no key, two keys, or nothing to do.
pub fn parse(line: &str) -> Option<Bind> {
    let (keys, target) = line.split_once('=')?;
    // Quotes around all of it mean nothing; quotes around the program before what it is given do.
    let target = target.trim();
    let target = target.strip_prefix('"').and_then(|t| t.strip_suffix('"')).filter(|t| !t.contains('"')).unwrap_or(target).trim();
    let (mut mods, mut win, mut main) = (0, false, None);
    for part in keys.split('+').map(str::trim) {
        match part.to_ascii_lowercase().as_str() {
            "win" | "windows" | "super" => win = true,
            "ctrl" | "control" => mods |= CTRL,
            "alt" => mods |= ALT,
            "shift" => mods |= SHIFT,
            _ if main.is_some() => return None,
            _ => main = Some(key(part)?),
        }
    }
    let (vk, name) = main?;
    if !win || target.is_empty() {
        return None;
    }
    let shown = ["Win"].into_iter().chain([(CTRL, "Ctrl"), (ALT, "Alt"), (SHIFT, "Shift")].into_iter().filter(|m| mods & m.0 != 0).map(|m| m.1)).chain([name.as_str()]).collect::<Vec<_>>().join(" + ");
    Some(Bind { mods, vk, keys: shown, target: target.to_string() })
}

/// The line a shortcut is kept as.
pub fn line(b: &Bind) -> String {
    format!("{} = {}", b.keys.replace(' ', ""), b.target)
}

/// The program of a line and what it is given: `"C:\Program Files\a.exe" --new` or `code E:\work`.
/// What exists as it stands, and an address, is opened whole. A path with spaces needs no quotes when the file is there.
pub fn command(s: &str, exists: impl Fn(&str) -> bool) -> (String, String) {
    let s = s.trim();
    if !s.contains(' ') || s.contains("://") || exists(s) {
        return (s.to_string(), String::new());
    }
    if let Some((program, rest)) = s.strip_prefix('"').and_then(|r| r.split_once('"')) {
        return (program.to_string(), rest.trim().to_string());
    }
    let cut = s.match_indices(' ').map(|(i, _)| i).filter(|i| exists(&s[..*i])).last().or(s.find(' ')).unwrap_or(s.len());
    (s[..cut].to_string(), s[cut..].trim().to_string())
}

pub fn target(s: &str) -> Target {
    let name = s.trim().to_lowercase().replace(['-', '_'], " ");
    let snap = |n: &str| {
        Some(match n {
            "left" | "left half" => Snap::Left,
            "right" | "right half" => Snap::Right,
            "top left" => Snap::TopLeft,
            "top right" => Snap::TopRight,
            "bottom left" => Snap::BottomLeft,
            "bottom right" => Snap::BottomRight,
            "left third" => Snap::ThirdLeft,
            "middle third" => Snap::ThirdMiddle,
            "right third" => Snap::ThirdRight,
            "left two thirds" => Snap::TwoThirdsLeft,
            "right two thirds" => Snap::TwoThirdsRight,
            "centre" | "center" => Snap::Centre,
            _ => return None,
        })
    };
    match name.as_str() {
        "start" => Target::Start,
        "search" => Target::Search,
        "quick" | "quick settings" => Target::Quick,
        "clipboard" => Target::Clipboard,
        "notifications" => Target::Notifications,
        "home" => Target::Home,
        "weather" => Target::Weather,
        "todo" | "to do" => Target::Todo,
        "screen time" | "screentime" => Target::ScreenTime,
        "colour picker" | "color picker" | "picker" => Target::Picker,
        "on top" | "ontop" => Target::OnTop,
        "focus" => Target::Focus,
        "mute microphone" | "microphone" | "mute mic" | "mic" => Target::Mic,
        "join meeting" | "meeting" | "join" => Target::Meeting,
        "change text" => Target::Words,
        "phone" => Target::Phone,
        "desktop" | "show desktop" => Target::Desktop,
        "settings" => Target::Settings,
        "mute" => Target::Mute(true),
        "unmute" => Target::Mute(false),
        "quiet on" => Target::Quiet(true),
        "quiet off" => Target::Quiet(false),
        "dark" => Target::Dark(true),
        "light" => Target::Dark(false),
        "next screen" => Target::NextScreen,
        "capture" => Target::Capture,
        "record" => Target::Record,
        "lights" => Target::Lights,
        "connections" => Target::Connections,
        "whiteboard" | "board" => Target::Whiteboard,
        "draw on screen" | "draw on the screen" | "draw" => Target::Draw,
        "save replay" | "replay" => Target::Replay,
        "screen picture" | "screenshot" => Target::Picture,
        n => match n.strip_prefix("snap ").and_then(snap) {
            Some(s) => Target::Snap(s),
            None => match n.split_once(' ') {
                Some(("zone", name)) => Target::Zone(name.trim().into()),
                Some(("workspace", name)) => Target::Space(name.trim().into()),
                Some(("output", name)) => Target::Output(name.trim().into()),
                Some(("profile", name)) => Target::Profile(name.trim().into()),
                Some(("volume", n)) => match n.trim().trim_end_matches('%').parse() {
                    Ok(n) if n <= 100 => Target::Volume(n),
                    _ => Target::Open(s.trim().to_string()),
                },
                _ => Target::Open(s.trim().to_string()),
            },
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_shortcuts() {
        let b = parse("win + alt+t = wt.exe").unwrap();
        assert_eq!((b.mods, b.vk, b.keys.as_str(), b.target.as_str()), (ALT, 0x54, "Win + Alt + T", "wt.exe"));
        assert_eq!(line(&b), "Win+Alt+T = wt.exe");
        assert_eq!(parse(&line(&b)), Some(b));
        let b = parse("Ctrl+Shift+Win+F5=\"C:\\Program Files\\a b.exe\"").unwrap();
        assert_eq!((b.mods, b.vk, b.keys.as_str(), b.target.as_str()), (CTRL | SHIFT, 0x74, "Win + Ctrl + Shift + F5", "C:\\Program Files\\a b.exe"));
        assert_eq!(parse("Win+Left = snap left").map(|b| (b.vk, b.keys)), Some((0x25, "Win + ←".into())));
        // An address has a `=` of its own.
        assert_eq!(parse("Win+Y = https://example.com/?q=1").unwrap().target, "https://example.com/?q=1");
        for bad in ["", "Win+T", "Win+T = ", "Alt+T = wt.exe", "Win = wt.exe", "Win+A+B = x", "Win+F25 = x", "Win+Plus = x", "Win+Ä = x"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }
    #[test]
    fn tells_the_program_from_what_it_is_given() {
        let there = |p: &str| ["C:\\Program Files\\a b.exe", "E:\\my notes.txt"].contains(&p);
        let c = |s: &str| command(s, there);
        assert_eq!(c("wt.exe"), ("wt.exe".into(), String::new()));
        assert_eq!(c("code E:\\work"), ("code".into(), "E:\\work".into()));
        assert_eq!(c("E:\\my notes.txt"), ("E:\\my notes.txt".into(), String::new()));
        assert_eq!(c("C:\\Program Files\\a b.exe --new  x"), ("C:\\Program Files\\a b.exe".into(), "--new  x".into()));
        assert_eq!(c("\"D:\\x y\\z.exe\" -a \"b c\""), ("D:\\x y\\z.exe".into(), "-a \"b c\"".into()));
        assert_eq!(c("https://example.com/a b"), ("https://example.com/a b".into(), String::new()));
        // The quotes of a program stay when something follows it.
        assert_eq!(parse("Win+K = \"D:\\x y\\z.exe\" -a").unwrap().target, "\"D:\\x y\\z.exe\" -a");
    }
    #[test]
    fn names_what_the_shell_does_itself() {
        assert_eq!(target(" Screen-Time "), Target::ScreenTime);
        assert_eq!(target("snap top_left"), Target::Snap(Snap::TopLeft));
        assert_eq!(target("snap nowhere"), Target::Open("snap nowhere".into()));
        assert_eq!(target("C:\\Tools\\Home.exe"), Target::Open("C:\\Tools\\Home.exe".into()));
        // Every name the settings list means something.
        assert!(NAMES.split(", ").all(|n| !matches!(target(n), Target::Open(_))), "{NAMES}");
    }
}

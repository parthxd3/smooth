//! Options of Windows itself that are scattered over its settings or found nowhere in them. All of them belong to the
//! current user, need no administrator, and can be put back.
use crate::util::*;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tweak {
    DarkApps,
    DarkSystem,
    Transparency,
    AccentTitles,
    Animations,
    Extensions,
    Hidden,
    ThisPc,
    Compact,
    Ticks,
    Follow,
    Recent,
    Frequent,
    FullMenu,
    IconPc,
    IconBin,
    IconUser,
    Snap,
    SnapLayouts,
    SnapSuggest,
    Shake,
    DragContent,
    Precision,
    HidePointer,
    FindPointer,
    PointToActivate,
    PrintScreen,
    StickyKeys,
    Tips,
    Ads,
    Reminders,
}
/// Those with more than two positions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Level {
    Pointer,
    Wheel,
    KeyRepeat,
}

const ADVANCED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
const EXPLORER: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer";
const THEME: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
const ICONS: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\HideDesktopIcons\NewStartPanel";
const CONTENT: &str = r"Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager";
/// Explorer looks here for its short menu, finds nothing in it, and shows the full one.
const MENU: &str = r"Software\Classes\CLSID\{86ca1aa0-34aa-4e8b-a509-50c905bae2a2}";

/// One value in the registry: where, its name, what it is when on and when off, and which of them it is when it is missing.
type Value = (&'static str, &'static str, u32, u32, bool);
enum How {
    Values(&'static [Value]),
    /// Asked for and told directly. The flag says how: as the parameter itself, or in the place of a pointer.
    System(SYSTEM_PARAMETERS_INFO_ACTION, SYSTEM_PARAMETERS_INFO_ACTION, Told),
    Menu,
    Precision,
    Sticky,
}
#[derive(Clone, Copy, PartialEq)]
enum Told {
    Number,
    Pointer,
}

impl Tweak {
    pub const ALL: [Tweak; 31] = [
        Tweak::DarkApps,
        Tweak::DarkSystem,
        Tweak::Transparency,
        Tweak::AccentTitles,
        Tweak::Animations,
        Tweak::Extensions,
        Tweak::Hidden,
        Tweak::ThisPc,
        Tweak::Compact,
        Tweak::Ticks,
        Tweak::Follow,
        Tweak::Recent,
        Tweak::Frequent,
        Tweak::FullMenu,
        Tweak::IconPc,
        Tweak::IconBin,
        Tweak::IconUser,
        Tweak::Snap,
        Tweak::SnapLayouts,
        Tweak::SnapSuggest,
        Tweak::Shake,
        Tweak::DragContent,
        Tweak::Precision,
        Tweak::HidePointer,
        Tweak::FindPointer,
        Tweak::PointToActivate,
        Tweak::PrintScreen,
        Tweak::StickyKeys,
        Tweak::Tips,
        Tweak::Ads,
        Tweak::Reminders,
    ];
    fn how(self) -> How {
        use How::*;
        use Told::*;
        match self {
            Tweak::DarkApps => Values(&[(THEME, "AppsUseLightTheme", 0, 1, false)]),
            Tweak::DarkSystem => Values(&[(THEME, "SystemUsesLightTheme", 0, 1, false)]),
            Tweak::Transparency => Values(&[(THEME, "EnableTransparency", 1, 0, true)]),
            Tweak::AccentTitles => Values(&[(r"Software\Microsoft\Windows\DWM", "ColorPrevalence", 1, 0, false)]),
            Tweak::Animations => System(SPI_GETCLIENTAREAANIMATION, SPI_SETCLIENTAREAANIMATION, Pointer),
            Tweak::Extensions => Values(&[(ADVANCED, "HideFileExt", 0, 1, false)]),
            Tweak::Hidden => Values(&[(ADVANCED, "Hidden", 1, 2, false)]),
            Tweak::ThisPc => Values(&[(ADVANCED, "LaunchTo", 1, 2, false)]),
            Tweak::Compact => Values(&[(ADVANCED, "UseCompactMode", 1, 0, false)]),
            Tweak::Ticks => Values(&[(ADVANCED, "AutoCheckSelect", 1, 0, false)]),
            Tweak::Follow => Values(&[(ADVANCED, "NavPaneExpandToCurrentFolder", 1, 0, false)]),
            Tweak::Recent => Values(&[(EXPLORER, "ShowRecent", 1, 0, true)]),
            Tweak::Frequent => Values(&[(EXPLORER, "ShowFrequent", 1, 0, true)]),
            Tweak::FullMenu => Menu,
            Tweak::IconPc => Values(&[(ICONS, "{20D04FE0-3AEA-1069-A2D8-08002B30309D}", 0, 1, false)]),
            Tweak::IconBin => Values(&[(ICONS, "{645FF040-5081-101B-9F08-00AA002F954E}", 0, 1, true)]),
            Tweak::IconUser => Values(&[(ICONS, "{59031a47-3f72-44a7-89c5-5595fe6b30ee}", 0, 1, false)]),
            Tweak::Snap => System(SPI_GETWINARRANGING, SPI_SETWINARRANGING, Number),
            Tweak::SnapLayouts => Values(&[(ADVANCED, "EnableSnapAssistFlyout", 1, 0, true), (ADVANCED, "EnableSnapBar", 1, 0, true)]),
            Tweak::SnapSuggest => Values(&[(ADVANCED, "SnapAssist", 1, 0, true)]),
            Tweak::Shake => Values(&[(ADVANCED, "DisallowShaking", 0, 1, false)]),
            Tweak::DragContent => System(SPI_GETDRAGFULLWINDOWS, SPI_SETDRAGFULLWINDOWS, Number),
            Tweak::Precision => Precision,
            Tweak::HidePointer => System(SPI_GETMOUSEVANISH, SPI_SETMOUSEVANISH, Pointer),
            Tweak::FindPointer => System(SPI_GETMOUSESONAR, SPI_SETMOUSESONAR, Pointer),
            Tweak::PointToActivate => System(SPI_GETACTIVEWINDOWTRACKING, SPI_SETACTIVEWINDOWTRACKING, Pointer),
            Tweak::PrintScreen => Values(&[(r"Control Panel\Keyboard", "PrintScreenKeyForSnippingEnabled", 1, 0, true)]),
            Tweak::StickyKeys => Sticky,
            Tweak::Tips => Values(&[
                (CONTENT, "SubscribedContent-338387Enabled", 1, 0, true),
                (CONTENT, "SubscribedContent-338388Enabled", 1, 0, true),
                (CONTENT, "SubscribedContent-338389Enabled", 1, 0, true),
                (CONTENT, "SubscribedContent-338393Enabled", 1, 0, true),
                (CONTENT, "SubscribedContent-353694Enabled", 1, 0, true),
                (CONTENT, "SubscribedContent-353696Enabled", 1, 0, true),
                (CONTENT, "SoftLandingEnabled", 1, 0, true),
                (CONTENT, "SystemPaneSuggestionsEnabled", 1, 0, true),
                (CONTENT, "SilentInstalledAppsEnabled", 1, 0, true),
                (ADVANCED, "ShowSyncProviderNotifications", 1, 0, true),
            ]),
            Tweak::Ads => Values(&[(r"Software\Microsoft\Windows\CurrentVersion\AdvertisingInfo", "Enabled", 1, 0, true)]),
            Tweak::Reminders => Values(&[(r"Software\Microsoft\Windows\CurrentVersion\UserProfileEngagement", "ScoobeSystemSettingEnabled", 1, 0, true)]),
        }
    }
    pub fn get(self) -> bool {
        match self.how() {
            How::Values(all) => read("", all),
            How::System(ask, ..) => {
                let mut on = BOOL(0);
                unsafe { SystemParametersInfoW(ask, 0, Some(&mut on as *mut _ as _), Default::default()) }.is_ok() && on.as_bool()
            }
            How::Menu => reg_bytes(HKEY_CURRENT_USER, &format!(r"{MENU}\InprocServer32"), "").is_some(),
            How::Precision => mouse().is_some_and(|m| m[2] != 0),
            How::Sticky => sticky().is_some_and(|s| s.dwFlags.contains(SKF_HOTKEYACTIVE)),
        }
    }
    /// Tells everybody who has to know, which may take a moment.
    pub fn set(self, on: bool) -> Result<()> {
        match self.how() {
            How::Values(all) => write("", all, on)?,
            How::System(_, tell, told) => {
                let (n, p) = if told == Told::Number { (on as u32, 0) } else { (0, on as usize) };
                unsafe { SystemParametersInfoW(tell, n, Some(p as _), KEEP)? }
            }
            How::Menu if on => reg_set_text(HKEY_CURRENT_USER, &format!(r"{MENU}\InprocServer32"), "", "")?,
            How::Menu => reg_delete_tree(HKEY_CURRENT_USER, MENU),
            How::Precision => {
                // The two distances from which on it gets faster, as Windows sets them.
                let mut m = if on { [6i32, 10, 1] } else { [0; 3] };
                unsafe { SystemParametersInfoW(SPI_SETMOUSE, 0, Some(m.as_mut_ptr() as _), KEEP)? }
            }
            How::Sticky => {
                let mut s = sticky().ok_or_else(Error::from_thread)?;
                s.dwFlags = if on { s.dwFlags | SKF_HOTKEYACTIVE } else { s.dwFlags & !SKF_HOTKEYACTIVE };
                unsafe { SystemParametersInfoW(SPI_SETSTICKYKEYS, s.cbSize, Some(&mut s as *mut _ as _), KEEP)? }
            }
        }
        match self {
            Tweak::DarkApps | Tweak::DarkSystem | Tweak::Transparency | Tweak::AccentTitles => tell(w!("ImmersiveColorSet")),
            Tweak::Extensions | Tweak::Hidden | Tweak::Compact | Tweak::Ticks | Tweak::Follow | Tweak::Recent | Tweak::Frequent | Tweak::IconPc | Tweak::IconBin | Tweak::IconUser => {
                tell(w!("ShellState"));
                // Explorer looks at its options again when kinds of files change.
                unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
            }
            Tweak::SnapLayouts | Tweak::SnapSuggest | Tweak::Shake => tell(w!("TraySettings")),
            _ => {}
        }
        Ok(())
    }
}

/// Remember it for the next time, and tell the others.
const KEEP: SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS = SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(SPIF_UPDATEINIFILE.0 | SPIF_SENDCHANGE.0);

fn read(base: &str, all: &[Value]) -> bool {
    all.iter().any(|(path, name, on, _, missing)| reg_u32(HKEY_CURRENT_USER, &format!("{base}{path}"), name).map_or(*missing, |v| v == *on))
}
fn write(base: &str, all: &[Value], on: bool) -> Result<()> {
    all.iter().try_for_each(|(path, name, yes, no, _)| reg_set_u32(HKEY_CURRENT_USER, &format!("{base}{path}"), name, if on { *yes } else { *no }))
}
fn tell(what: PCWSTR) {
    unsafe {
        SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(what.as_ptr() as isize), SMTO_ABORTIFHUNG, 200, None);
    }
}
fn mouse() -> Option<[i32; 3]> {
    let mut m = [0i32; 3];
    unsafe { SystemParametersInfoW(SPI_GETMOUSE, 0, Some(m.as_mut_ptr() as _), Default::default()) }.is_ok().then_some(m)
}
fn sticky() -> Option<STICKYKEYS> {
    let mut s = STICKYKEYS { cbSize: size_of::<STICKYKEYS>() as u32, ..Default::default() };
    unsafe { SystemParametersInfoW(SPI_GETSTICKYKEYS, s.cbSize, Some(&mut s as *mut _ as _), Default::default()) }.is_ok().then_some(s)
}

impl Level {
    pub const ALL: [Level; 3] = [Level::Pointer, Level::Wheel, Level::KeyRepeat];
    pub fn range(self) -> (i32, i32) {
        match self {
            Level::Pointer | Level::Wheel => (1, 20),
            Level::KeyRepeat => (0, 31),
        }
    }
    pub fn get(self) -> Option<i32> {
        let ask = match self {
            Level::Pointer => SPI_GETMOUSESPEED,
            Level::Wheel => SPI_GETWHEELSCROLLLINES,
            Level::KeyRepeat => SPI_GETKEYBOARDSPEED,
        };
        let mut n = 0i32;
        unsafe { SystemParametersInfoW(ask, 0, Some(&mut n as *mut _ as _), Default::default()) }.is_ok().then_some(n)
    }
    /// A whole page for each turn of the wheel is a number out of range, and becomes the nearest one.
    pub fn set(self, n: i32) -> Result<()> {
        let (from, to) = self.range();
        let n = n.clamp(from, to);
        unsafe {
            match self {
                Level::Pointer => SystemParametersInfoW(SPI_SETMOUSESPEED, 0, Some(n as usize as _), KEEP),
                Level::Wheel => SystemParametersInfoW(SPI_SETWHEELSCROLLLINES, n as u32, None, KEEP),
                Level::KeyRepeat => SystemParametersInfoW(SPI_SETKEYBOARDSPEED, n as u32, None, KEEP),
            }
        }
    }
}

/// How all of them stand.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Now {
    pub on: Vec<Tweak>,
    pub levels: Vec<(Level, i32)>,
}
impl Now {
    pub fn read() -> Now {
        Now { on: Tweak::ALL.into_iter().filter(|t| t.get()).collect(), levels: Level::ALL.into_iter().filter_map(|l| Some((l, l.get()?))).collect() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// In a corner of the registry of its own, never where Windows looks.
    #[test]
    fn values_are_written_and_read_back() {
        let base = format!(r"Software\SmoothTest{}\", std::process::id());
        let mut seen = std::collections::HashSet::new();
        for t in Tweak::ALL {
            assert!(seen.insert(t));
            let How::Values(all) = t.how() else { continue };
            // As Windows comes, and then both ways.
            assert_eq!(read(&base, all), all[0].4, "{t:?}");
            for on in [true, false, true] {
                write(&base, all, on).unwrap();
                assert_eq!(read(&base, all), on, "{t:?}");
            }
        }
        reg_delete_tree(HKEY_CURRENT_USER, base.trim_end_matches('\\'));
        assert!(reg_keys(HKEY_CURRENT_USER, base.trim_end_matches('\\')).is_empty());
    }
    #[test]
    fn levels_are_within_their_range() {
        let t = std::time::Instant::now();
        let now = Now::read();
        println!("{now:?} in {:?}", t.elapsed());
        assert!(now.levels.iter().any(|(l, n)| *l == Level::Pointer && (1..=20).contains(n)));
    }
    /// Tells Windows what it says already, which changes nothing.
    #[test]
    #[ignore]
    fn windows_takes_what_it_is_told() {
        for t in Tweak::ALL {
            // Only what could really be read is written back, never a guess.
            match t.how() {
                How::System(ask, ..) => {
                    let mut on = BOOL(0);
                    unsafe { SystemParametersInfoW(ask, 0, Some(&mut on as *mut _ as _), Default::default()) }.unwrap();
                }
                How::Precision if matches!(mouse().unwrap(), [6, 10, 1] | [0, 0, 0]) => {}
                How::Sticky => drop(sticky().unwrap()),
                _ => continue,
            }
            let was = t.get();
            t.set(was).unwrap_or_else(|e| panic!("{t:?}: {e}"));
            assert_eq!(t.get(), was, "{t:?}");
        }
        for l in Level::ALL {
            let (n, (from, to)) = (l.get().unwrap(), l.range());
            if (from..=to).contains(&n) {
                l.set(n).unwrap();
                assert_eq!(l.get(), Some(n), "{l:?}");
            }
        }
    }
}

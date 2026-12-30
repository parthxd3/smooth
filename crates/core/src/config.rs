//! Settings. One TOML file; anything missing or wrong falls back to its default.
use crate::color::Color;
use crate::feeds::Town;
use crate::light::{self, Effect};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

macro_rules! choice {
    ($(#[$m:meta])* $n:ident { $($v:ident),+ }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "kebab-case")]
        pub enum $n { #[default] $($v),+ }
        impl $n { pub const ALL: &'static [$n] = &[$($n::$v),+]; }
    };
}

choice!(Edge { Bottom, Top });
choice!(
    /// Which open apps the bar of a screen shows, when there is one on every screen. `MainAndOwn`: all of them on the
    /// main one, elsewhere those with a window there. `Own`: on each those with a window there; pins stay on the main one.
    AppsOn { Everywhere, MainAndOwn, Own }
);
choice!(
    /// When the bar leaves by itself.
    Hide { Never, Covered, Always }
);
choice!(
    /// Which limit of an account stands for all of them.
    Number { Fullest, Session, Week }
);
choice!(
    /// What the numbers and rings of the AI limits stand for.
    Count { Left, Used }
);
choice!(
    /// How much of the AI limits the bar shows: only rings, one inside the other, or also words.
    Detail { Rings, Numbers, Names }
);
choice!(
    /// Which news of the agents in T3 Code the pill tells: none, only when one cannot go on alone, or also when one is done.
    Agents { Off, Needed, All }
);
choice!(
    /// Where an AI account is shown.
    Seat { Bar, Panel, Hidden }
);
choice!(
    /// What the disk island tells: the space that is left, or how busy the drive is.
    DiskShows { Free, Activity }
);
choice!(Glass { Live, Wallpaper, Solid });
choice!(Theme { Dark, Light, Auto });
choice!(MotionStyle { Springy, Calm });
choice!(MotionSpeed { Normal, Relaxed, Snappy });
choice!(Clock { Auto, H24, H12 });
choice!(Units { Celsius, Fahrenheit });
choice!(Size { Normal, Small, Large, Larger });
choice!(Engine { Google, DuckDuckGo, Bing, Brave });

impl Size {
    pub fn factor(self) -> f32 {
        match self {
            Size::Small => 0.88,
            Size::Normal => 1.0,
            Size::Large => 1.14,
            Size::Larger => 1.3,
        }
    }
}

impl Engine {
    pub fn url(self, q: &str) -> String {
        let base = match self {
            Engine::Google => "https://www.google.com/search?q=",
            Engine::DuckDuckGo => "https://duckduckgo.com/?q=",
            Engine::Bing => "https://www.bing.com/search?q=",
            Engine::Brave => "https://search.brave.com/search?q=",
        };
        format!("{base}{}", crate::search::encode(q))
    }
    pub fn name(self) -> &'static str {
        match self {
            Engine::Google => "Google",
            Engine::DuckDuckGo => "DuckDuckGo",
            Engine::Bing => "Bing",
            Engine::Brave => "Brave",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Island {
    Status,
    Pill,
    Apps,
    Memory,
    Cpu,
    Disk,
    Network,
    Ai,
    Github,
    ScreenTime,
    Wallpaper,
    /// What the calendar has next.
    Agenda,
    Battery,
    /// Quick notes.
    Jots,
    /// The first line of what a command of one's own says.
    Script,
    /// What plugins say.
    Plugins,
    Tray,
    /// Pages to draw and write on.
    Board,
    ShowDesktop,
}

impl Island {
    pub const ALL: &'static [Island] = &[
        Island::Status,
        Island::Pill,
        Island::Apps,
        Island::Memory,
        Island::Cpu,
        Island::Disk,
        Island::Network,
        Island::Ai,
        Island::Github,
        Island::ScreenTime,
        Island::Wallpaper,
        Island::Agenda,
        Island::Battery,
        Island::Jots,
        Island::Script,
        Island::Plugins,
        Island::Tray,
        Island::Board,
        Island::ShowDesktop,
    ];
    /// The pill and the apps are the bar itself; the rest can be switched off.
    pub fn fixed(self) -> bool {
        matches!(self, Island::Pill | Island::Apps | Island::Status)
    }
}

/// Something that sits on the desktop, behind the windows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Gadget {
    #[default]
    Clock,
    Weather,
    Agenda,
    Notes,
    /// Processor, memory, disk and network in one.
    System,
    Battery,
    ScreenTime,
    /// What is playing, with its buttons.
    Media,
    Todo,
    /// The month.
    Calendar,
    Timer,
}
impl Gadget {
    pub const ALL: &'static [Gadget] =
        &[Gadget::Clock, Gadget::Weather, Gadget::Agenda, Gadget::Notes, Gadget::System, Gadget::Battery, Gadget::ScreenTime, Gadget::Media, Gadget::Todo, Gadget::Calendar, Gadget::Timer];
}
/// One of them and where its top left corner is, in units of the interface from the corner of its screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Placed {
    pub gadget: Gadget,
    pub x: f32,
    pub y: f32,
    /// Which screen: 0 is the main one. One that is not there counts as the main one.
    pub screen: usize,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Desk {
    pub widgets: Vec<Placed>,
}

impl SearchCfg {
    /// The names that turn into their texts wherever they are typed.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.snippets.iter().filter(|_| self.expand).filter_map(|l| snippet(l)).map(|s| s.0)
    }
    /// The text with that place among them, with its lines apart.
    pub fn text(&self, n: usize) -> Option<String> {
        self.snippets.iter().filter_map(|l| snippet(l)).nth(n).map(|s| s.1.replace("\\n", "\n"))
    }
}

/// A line of the snippets as its name and its text.
pub fn snippet(line: &str) -> Option<(&str, &str)> {
    let (name, text) = line.split_once('=')?;
    let (name, text) = (name.trim(), text.trim());
    (!name.is_empty() && !text.is_empty() && !name.contains(char::is_whitespace)).then_some((name, text))
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub general: General,
    pub look: Look,
    pub bar: Bar,
    pub home: Home,
    pub weather: WeatherCfg,
    pub search: SearchCfg,
    pub alerts: Alerts,
    pub spaces: crate::spaces::SpacesCfg,
    pub auto: crate::auto::AutoCfg,
    pub games: Games,
    pub feeds: Feeds,
    pub ai: Ai,
    pub words: crate::ask::Words,
    pub plugins: crate::plug::PlugCfg,
    pub desk: Desk,
    pub capture: Capture,
    pub mouse: Mouse,
    pub lights: Lights,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    /// `auto`, or the code of one of the languages in `i18n`.
    pub language: String,
    pub name: String,
    pub size: Size,
    pub replace_taskbar: bool,
    pub win_key: bool,
    pub alt_tab: bool,
    pub media_keys: bool,
    /// Win+V opens our list of copied things.
    pub clips_key: bool,
    /// Win+C, Win+W, Win+J, Win+Y and three with Shift.
    pub more_keys: bool,
    /// Shortcuts of one's own, each a line such as `Win+Alt+T = wt.exe`. See `binds`.
    pub shortcuts: Vec<String>,
    /// What the corners of the screen do: top left, top right, bottom left, bottom right.
    pub corners: [Corner; 4],
    pub clock: Clock,
    pub week_starts_monday: bool,
    pub welcomed: bool,
    /// Ask GitHub for new versions.
    pub updates: bool,
    /// Install them while nobody is there.
    pub auto_update: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub theme: Theme,
    pub glass: Glass,
    /// 0.3 (clear) – 0.95 (nearly solid).
    pub tint: f32,
    /// `#rrggbb`; empty follows the wallpaper.
    pub accent: String,
    pub font: String,
    pub style: MotionStyle,
    pub speed: MotionSpeed,
    pub marquee: bool,
    pub album_colour: bool,
    pub corners: Corners,
    pub shadows: Shadows,
}

/// A bar kept under a name: which islands, in which order.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub name: String,
    pub order: Vec<Island>,
    /// When the bar changes to it by itself.
    pub when: When,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum When {
    /// Only when asked.
    #[default]
    Never,
    OnBattery,
    PluggedIn,
    /// During the quiet hours of the notifications, and outside them.
    QuietHours,
    Daytime,
}
impl When {
    pub const ALL: [When; 5] = [When::Never, When::OnBattery, When::PluggedIn, When::QuietHours, When::Daytime];
    /// Is it the moment? `on_battery` is unknown on a computer without one.
    pub fn now(self, on_battery: Option<bool>, quiet: bool) -> bool {
        match self {
            When::Never => false,
            When::OnBattery => on_battery == Some(true),
            When::PluggedIn => on_battery == Some(false),
            When::QuietHours => quiet,
            When::Daytime => !quiet,
        }
    }
}
/// What the pointer does in a corner of the screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Corner {
    #[default]
    Nothing,
    Desktop,
    Start,
    Home,
    Quick,
    Windows,
    Lock,
}
impl Corner {
    pub const ALL: [Corner; 7] = [Corner::Nothing, Corner::Desktop, Corner::Start, Corner::Home, Corner::Quick, Corner::Windows, Corner::Lock];
}
/// How round the glass is, and how much shadow it throws.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Corners {
    #[default]
    Round,
    Soft,
    Square,
}
impl Corners {
    /// How much of the usual radius is left.
    pub fn factor(self) -> f32 {
        match self {
            Corners::Round => 1.0,
            Corners::Soft => 0.55,
            Corners::Square => 0.2,
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Shadows {
    None,
    #[default]
    Soft,
    Deep,
}
impl Shadows {
    pub fn factor(self) -> f32 {
        match self {
            Shadows::None => 0.0,
            Shadows::Soft => 1.0,
            Shadows::Deep => 1.7,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bar {
    pub edge: Edge,
    pub order: Vec<Island>,
    /// This bar knows of the whiteboard. A file without it is from before there was one.
    pub board: bool,
    /// Bars to change to, for work and for play.
    pub profiles: Vec<Profile>,
    /// A command whose first line of output the island of one's own shows, and how often it runs, in seconds.
    pub script: String,
    pub script_every: u32,
    pub all_screens: bool,
    /// Only with a bar on every screen.
    pub apps_on: AppsOn,
    /// Open panels beside the bar without moving its islands.
    pub floating_panels: bool,
    pub hide: Hide,
    /// Only while the bar never hides.
    pub reserve_space: bool,
    /// App icon size in device-independent pixels.
    pub icon_size: f32,
    pub magnify: bool,
    pub middle_click_closes: bool,
    pub labels: bool,
    pub disk: DiskShows,
    /// App ids. `None` until the first change: then the taskbar's own pins are used.
    pub pins: Option<Vec<String>>,
    pub hidden_apps: Vec<String>,
    pub icons: BTreeMap<String, String>,
    pub start_pins: Option<Vec<String>>,
    /// Persistent notification icon identities, in the order they were pinned.
    pub tray_pins: Vec<String>,
}

impl Bar {
    pub fn toggle_tray_pin(&mut self, key: &str) {
        if self.tray_pins.iter().any(|k| k == key) {
            self.tray_pins.retain(|k| k != key);
        } else {
            self.tray_pins.push(key.to_owned());
            if !self.order.contains(&Island::Tray) {
                let at = self.order.iter().position(|i| *i == Island::Status).unwrap_or(0);
                self.order.insert(at, Island::Tray);
            }
        }
    }
}

impl Bar {
    pub const ICON_SIZE_MIN: f32 = 16.0;
    pub const ICON_SIZE_MAX: f32 = 32.0;
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Home {
    pub media: bool,
    pub timer: bool,
    pub stash: bool,
    pub todo: bool,
    pub notifications: bool,
    pub calendar: bool,
    pub focus_minutes: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WeatherCfg {
    pub town: Option<Town>,
    pub units: Units,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchCfg {
    pub engine: Engine,
    pub files: bool,
    pub recent: bool,
    /// Every app below the pins in Start; without it the search still finds them.
    pub all_apps: bool,
    /// Texts to have at hand, each a line such as `sig = Kind regards, Ola`: typing the name in Start copies the text.
    pub snippets: Vec<String>,
    /// Typing `;sig` in any program puts the text there.
    pub expand: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Alerts {
    pub do_not_disturb: bool,
    pub in_pill: bool,
    pub codes: bool,
    pub seconds: u32,
    pub agents: Agents,
    /// Screenshots wait in the pill for a moment, to be dragged somewhere.
    pub shots: bool,
    /// So do finished downloads.
    pub downloads: bool,
    /// Say so when the battery is charged to this, or down to this. 0 for never.
    pub battery_high: u32,
    pub battery_low: u32,
    pub muted: Vec<String>,
    /// Do not disturb by the clock: from one minute of the day until another, also over midnight.
    pub quiet_hours: bool,
    pub quiet_from: u32,
    pub quiet_to: u32,
}
impl Alerts {
    /// Is that minute of the day within the quiet hours? The same time twice means the whole day.
    pub fn quiet_at(&self, minute: u32) -> bool {
        let (m, from, to) = (minute % 1440, self.quiet_from % 1440, self.quiet_to % 1440);
        self.quiet_hours && if from < to { (from..to).contains(&m) } else { m >= from || m < to }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Games {
    pub step_aside: bool,
    pub exes: Vec<String>,
}

/// What turning the wheel over the bar does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BarWheel {
    #[default]
    Volume,
    Desktops,
    Nothing,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mouse {
    /// Win and a button move or resize a window from anywhere on it.
    pub drag: bool,
    /// Win and the wheel change the volume, wherever the pointer is.
    pub win_wheel: bool,
    pub bar_wheel: BarWheel,
}
impl Default for Mouse {
    fn default() -> Self {
        Self { drag: true, win_wheel: true, bar_wheel: BarWheel::Volume }
    }
}

/// How lights look, for all of them or for one device.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lamps {
    pub effect: Effect,
    /// As `#rrggbb`; empty for the accent colour of the desktop, and for one that goes with the first.
    pub first: String,
    pub second: String,
    /// 1 to 10.
    pub speed: u8,
    /// 0 to 100.
    pub brightness: u8,
    pub reverse: bool,
}
impl Default for Lamps {
    fn default() -> Self {
        Self { effect: Effect::Static, first: String::new(), second: String::new(), speed: 4, brightness: 100, reverse: false }
    }
}
impl Lamps {
    fn repair(&mut self) {
        for c in [&mut self.first, &mut self.second] {
            if Color::parse(c).is_none() {
                c.clear();
            }
        }
        self.speed = self.speed.clamp(1, 10);
        self.brightness = self.brightness.min(100);
    }
    /// Where no colour was chosen it is the one that suits the effect, or that of the desktop.
    pub fn look(&self, accent: Color) -> light::Look {
        let natural = self.effect.natural();
        let chosen = Color::parse(&self.first).map(Color::bytes);
        let first = chosen.or(natural.map(|n| n[0])).unwrap_or_else(|| light::vivid(accent.bytes()));
        let second = Color::parse(&self.second).map(Color::bytes).or(natural.filter(|_| chosen.is_none()).map(|n| n[1])).unwrap_or_else(|| light::partner(first));
        light::Look { effect: self.effect, first, second, speed: self.speed, brightness: self.brightness, reverse: self.reverse }
    }
    pub fn is(&self, s: &light::Scene) -> bool {
        self.effect == s.effect && (self.effect.colours() < 1 || self.first == s.first) && (self.effect.colours() < 2 || self.second == s.second) && (!self.effect.has_speed() || self.speed == s.speed)
    }
    /// Another effect. Colours that came with a ready-made look go with it.
    pub fn turn_to(&mut self, e: light::Effect) {
        if e != self.effect && light::SCENES.iter().any(|s| self.is(s)) {
            self.first.clear();
            self.second.clear();
        }
        self.effect = e;
    }
    pub fn with(mut self, e: light::Effect) -> Lamps {
        self.turn_to(e);
        self
    }
    pub fn take(&mut self, s: &light::Scene) {
        (self.effect, self.first, self.second, self.speed) = (s.effect, s.first.into(), s.second.into(), s.speed);
    }
}
/// The lights of the computer and of what is connected to it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lights {
    pub on: bool,
    /// Through Razer's service, and through OpenRGB if it runs.
    pub razer: bool,
    pub openrgb: bool,
    /// Dark while the computer is locked or its screen is off.
    pub dark_away: bool,
    pub dark_quiet: bool,
    /// A notification makes them flash.
    pub flash: bool,
    /// Lamps on each of the two headers for strips.
    pub strips: [usize; 2],
    /// One picture across all devices, and not the same one on each.
    pub flow: bool,
    /// Devices nobody touches.
    pub alone: Vec<String>,
    pub all: Lamps,
    /// Devices with a look of their own.
    pub own: BTreeMap<String, Lamps>,
}
impl Default for Lights {
    fn default() -> Self {
        Self { on: false, razer: true, openrgb: true, dark_away: true, dark_quiet: false, flash: false, strips: [60; 2], flow: false, alone: vec![], all: Lamps::default(), own: BTreeMap::new() }
    }
}
impl Lights {
    /// The look of one device, or of all.
    pub fn of(&mut self, device: Option<&str>) -> &mut Lamps {
        match device {
            Some(d) => self.own.entry(d.into()).or_default(),
            None => &mut self.all,
        }
    }
}

/// Films and pictures of the screen.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Capture {
    /// Where they go; empty for a folder of ours among the videos.
    pub folder: String,
    pub fps: u32,
    /// The short side of a film in dots; 0 for that of the screen.
    pub height: u32,
    /// 0 small, 1 good, 2 best.
    pub quality: u8,
    /// What the computer plays, and the microphone.
    pub sound: bool,
    pub mic: bool,
    pub cursor: bool,
    /// The last seconds are always kept, so that they can be saved after something happened.
    pub keep: bool,
    pub keep_seconds: u32,
    /// Win+Alt+R and its neighbours, also in games.
    pub keys: bool,
    /// Alt+Z opens the panel.
    pub alt_z: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Feeds {
    pub github: String,
    pub calendars: Vec<String>,
    pub clipboard: bool,
    /// Take the tracking out of addresses that are copied.
    pub clean_links: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ai {
    /// Read what T3 Code knows.
    pub t3: bool,
    /// Read what the Claude app and Claude Code tell.
    pub claude: bool,
    pub codex: bool,
    /// Files and https addresses with numbers of one's own.
    pub sources: Vec<String>,
    pub number: Number,
    pub count: Count,
    pub detail: Detail,
    pub warn: bool,
    /// By account. For the others see `usage::seats`.
    pub accounts: BTreeMap<String, Seat>,
}

impl Default for General {
    fn default() -> Self {
        Self {
            language: crate::i18n::AUTO.into(),
            name: String::new(),
            size: Size::Normal,
            replace_taskbar: true,
            win_key: true,
            alt_tab: true,
            media_keys: true,
            clips_key: true,
            more_keys: true,
            shortcuts: vec![],
            corners: [Corner::Nothing; 4],
            clock: Clock::Auto,
            week_starts_monday: true,
            welcomed: false,
            updates: true,
            auto_update: true,
        }
    }
}
impl Default for Look {
    fn default() -> Self {
        Self {
            theme: Theme::Auto,
            glass: Glass::Live,
            tint: 0.62,
            accent: String::new(),
            font: String::new(),
            style: MotionStyle::Springy,
            speed: MotionSpeed::Normal,
            marquee: true,
            album_colour: true,
            corners: Corners::Round,
            shadows: Shadows::Soft,
        }
    }
}
impl Default for Bar {
    fn default() -> Self {
        use Island::*;
        Self {
            edge: Edge::Bottom,
            order: vec![Disk, Memory, Cpu, Status, Pill, Apps, Board, Ai],
            board: true,
            profiles: vec![],
            script: String::new(),
            script_every: 60,
            all_screens: true,
            apps_on: AppsOn::Everywhere,
            floating_panels: false,
            hide: Hide::Never,
            reserve_space: true,
            icon_size: 26.0,
            magnify: true,
            middle_click_closes: false,
            labels: true,
            disk: DiskShows::Free,
            pins: None,
            hidden_apps: vec![],
            icons: BTreeMap::new(),
            start_pins: None,
            tray_pins: vec![],
        }
    }
}
impl Default for Home {
    fn default() -> Self {
        Self { media: true, timer: true, stash: true, todo: true, notifications: true, calendar: true, focus_minutes: 25 }
    }
}
impl Default for WeatherCfg {
    fn default() -> Self {
        Self { town: None, units: Units::Celsius }
    }
}
impl Default for SearchCfg {
    fn default() -> Self {
        Self { engine: Engine::Google, files: true, recent: true, all_apps: true, snippets: vec![], expand: true }
    }
}
impl Default for Alerts {
    fn default() -> Self {
        Self {
            do_not_disturb: false,
            in_pill: true,
            codes: true,
            seconds: 6,
            agents: Agents::Off,
            shots: true,
            downloads: true,
            battery_high: 80,
            battery_low: 20,
            muted: vec![],
            quiet_hours: false,
            quiet_from: 22 * 60,
            quiet_to: 7 * 60,
        }
    }
}
impl Default for Games {
    fn default() -> Self {
        Self { step_aside: true, exes: vec![] }
    }
}
impl Default for Capture {
    fn default() -> Self {
        Self { folder: String::new(), fps: 60, height: 0, quality: 1, sound: true, mic: false, cursor: true, keep: false, keep_seconds: 30, keys: true, alt_z: true }
    }
}
impl Default for Feeds {
    fn default() -> Self {
        Self { github: String::new(), calendars: vec![], clipboard: true, clean_links: false }
    }
}

impl Default for Ai {
    fn default() -> Self {
        Self { t3: true, claude: true, codex: true, sources: vec![], number: Number::Fullest, count: Count::Left, detail: Detail::Rings, warn: true, accounts: BTreeMap::new() }
    }
}
impl Ai {
    /// What to show for a limit of which this share, 0–1, is used.
    pub fn shown(&self, used: f32) -> f32 {
        match self.count {
            Count::Left => 1.0 - used,
            Count::Used => used,
        }
    }
}
impl Config {
    /// One bad value must not throw away the whole file, so each section is read on its own.
    pub fn parse(text: &str) -> Config {
        let Ok(t) = text.parse::<toml::Table>() else { return Config::default() };
        fn section<T: for<'a> Deserialize<'a> + Default + Serialize>(t: &toml::Table, k: &str) -> T {
            let Some(v) = t.get(k) else { return T::default() };
            if let Ok(x) = v.clone().try_into() {
                return x;
            }
            // Drop the keys that do not parse, keep the rest.
            let mut good = toml::Table::new();
            for (key, val) in v.as_table().into_iter().flatten() {
                let mut one = toml::Table::new();
                one.insert(key.clone(), val.clone());
                if toml::Value::Table(one).try_into::<T>().is_ok() {
                    good.insert(key.clone(), val.clone());
                }
            }
            toml::Value::Table(good).try_into().unwrap_or_default()
        }
        let mut c = Config {
            general: section(&t, "general"),
            look: section(&t, "look"),
            bar: section(&t, "bar"),
            home: section(&t, "home"),
            weather: section(&t, "weather"),
            search: section(&t, "search"),
            alerts: section(&t, "alerts"),
            spaces: section(&t, "spaces"),
            auto: section(&t, "auto"),
            games: section(&t, "games"),
            feeds: section(&t, "feeds"),
            ai: section(&t, "ai"),
            words: section(&t, "words"),
            plugins: section(&t, "plugins"),
            desk: section(&t, "desk"),
            capture: section(&t, "capture"),
            mouse: section(&t, "mouse"),
            lights: section(&t, "lights"),
        };
        // A bar from before there was a whiteboard gets it too, once: taken off after that, it stays off.
        let before = t.get("bar").is_some_and(|b| b.get("order").is_some() && b.get("board").is_none());
        if before && !c.bar.order.contains(&Island::Board) {
            let at = c.bar.order.iter().position(|i| *i == Island::Apps).map_or(c.bar.order.len(), |i| i + 1);
            c.bar.order.insert(at, Island::Board);
        }
        c.bar.board = true;
        c.repair();
        c
    }
    /// Does anything need the notifications of other programs? If not, nobody reads them.
    pub fn reads_notifications(&self) -> bool {
        self.home.notifications || self.alerts.in_pill || self.alerts.codes
    }
    pub fn repair(&mut self) {
        // A language this version does not have, from a newer one or a typo, follows the system.
        if crate::i18n::find(&self.general.language).is_none() {
            self.general.language = crate::i18n::AUTO.into();
        }
        let mut seen = std::collections::HashSet::new();
        self.bar.order.retain(|i| seen.insert(*i));
        for (must, at) in [(Island::Pill, self.bar.order.len() / 2), (Island::Status, 0), (Island::Apps, usize::MAX)] {
            if !self.bar.order.contains(&must) {
                self.bar.order.insert(at.min(self.bar.order.len()), must);
            }
        }
        self.look.tint = if self.look.tint.is_finite() { self.look.tint.clamp(0.3, 0.95) } else { 0.62 };
        self.bar.icon_size = if self.bar.icon_size.is_finite() { self.bar.icon_size.clamp(Bar::ICON_SIZE_MIN, Bar::ICON_SIZE_MAX).round() } else { 26.0 };
        if !matches!(self.look.accent.as_str(), "" | "windows") && Color::parse(&self.look.accent).is_none() {
            self.look.accent.clear();
        }
        // One of each on the desktop, at a place that is one.
        let mut there = std::collections::HashSet::new();
        self.desk.widgets.retain(|p| p.x.is_finite() && p.y.is_finite() && there.insert(p.gadget));
        let mut names = std::collections::HashSet::new();
        self.bar.profiles.retain(|p| !p.name.trim().is_empty() && names.insert(p.name.clone()));
        // What is not a shortcut cannot be pressed either, and the same keys twice only work once.
        let mut keys = std::collections::HashSet::new();
        self.general.shortcuts.retain(|l| crate::binds::parse(l).is_some_and(|b| keys.insert((b.mods, b.vk))));
        let mut short = std::collections::HashSet::new();
        self.search.snippets.retain(|l| snippet(l).is_some_and(|s| short.insert(s.0.to_lowercase())));
        self.spaces.repair();
        self.auto.rules.retain(|l| crate::auto::rule(l).is_some());
        self.alerts.battery_high = self.alerts.battery_high.min(100);
        self.alerts.battery_low = self.alerts.battery_low.min(100);
        self.bar.script_every = self.bar.script_every.clamp(5, 3600);
        self.capture.fps = self.capture.fps.clamp(15, 144);
        self.capture.quality = self.capture.quality.min(2);
        self.capture.keep_seconds = self.capture.keep_seconds.clamp(10, 300);
        self.lights.all.repair();
        self.lights.own.values_mut().for_each(Lamps::repair);
        self.lights.strips = self.lights.strips.map(|n| n.clamp(1, 256));
        self.alerts.seconds = self.alerts.seconds.clamp(2, 60);
        self.alerts.quiet_from %= 1440;
        self.alerts.quiet_to %= 1440;
        self.home.focus_minutes = self.home.focus_minutes.clamp(1, 240);
    }
    /// The profile the bar changes to by itself now: the first whose moment it is.
    pub fn profile_now(&self, on_battery: Option<bool>, minute: u32) -> Option<&Profile> {
        let quiet = self.alerts.quiet_at(minute);
        self.bar.profiles.iter().find(|p| p.when.now(on_battery, quiet))
    }
    pub fn load(path: &Path) -> Config {
        let Some(t) = crate::store::read(path) else { return Config::default() };
        if t.parse::<toml::Table>().is_err() {
            // A slip made by hand would otherwise be lost for good with the next change.
            let _ = std::fs::copy(path, path.with_extension("broken.toml"));
        }
        Config::parse(&t)
    }
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let text = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        crate::store::write_atomic(path, text.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_bar_changes_by_itself_at_the_right_moment() {
        let mut c = Config::default();
        let p = |name: &str, when| Profile { name: name.into(), order: vec![Island::Pill], when };
        c.bar.profiles = vec![p("Work", When::Never), p("Away", When::OnBattery), p("Desk", When::PluggedIn), p("Night", When::QuietHours)];
        c.alerts.quiet_hours = true;
        let name = |c: &Config, b, m| c.profile_now(b, m).map(|p| p.name.clone());
        assert_eq!(name(&c, Some(true), 12 * 60).as_deref(), Some("Away"));
        assert_eq!(name(&c, Some(false), 12 * 60).as_deref(), Some("Desk"));
        // Without a battery only the hours count.
        assert_eq!(name(&c, None, 12 * 60), None);
        assert_eq!(name(&c, None, 23 * 60).as_deref(), Some("Night"));
        // The first one whose moment it is, as they are listed.
        assert_eq!(name(&c, Some(true), 23 * 60).as_deref(), Some("Away"));
        c.bar.profiles.iter_mut().for_each(|p| p.when = When::Never);
        assert_eq!(name(&c, Some(true), 23 * 60), None);
        let text = toml::to_string(&p("Away", When::OnBattery)).unwrap();
        assert!(text.contains("when = \"on-battery\""), "{text}");
    }
    #[test]
    fn snippets_have_a_name_of_one_word() {
        assert_eq!(snippet("sig = Kind regards, Ola"), Some(("sig", "Kind regards, Ola")));
        assert_eq!(snippet("mail=a=b"), Some(("mail", "a=b")));
        for no in ["", "sig", "= text", "sig =", "two words = text"] {
            assert_eq!(snippet(no), None, "{no}");
        }
        let mut c = Config::default();
        c.search.snippets = vec!["sig = one".into(), "nonsense".into(), "SIG = two".into(), "addr = Main St 1".into()];
        c.bar.script_every = 0;
        c.repair();
        assert_eq!(c.search.snippets, ["sig = one", "addr = Main St 1"]);
        assert_eq!(c.bar.script_every, 5);
        assert_eq!(Config::default().general.corners, [Corner::Nothing; 4]);
    }
    #[test]
    fn the_desktop_keeps_one_of_each_widget() {
        let mut c = Config::default();
        assert!(c.desk.widgets.is_empty());
        let at = |gadget, x: f32| Placed { gadget, x, y: 40.0, screen: 0 };
        c.desk.widgets = vec![at(Gadget::Clock, 10.0), at(Gadget::System, f32::NAN), at(Gadget::Clock, 300.0), at(Gadget::ScreenTime, 20.0)];
        c.repair();
        assert_eq!(c.desk.widgets, [at(Gadget::Clock, 10.0), at(Gadget::ScreenTime, 20.0)]);
        let text = toml::to_string(&c).unwrap();
        assert!(text.contains("gadget = \"screen-time\""), "{text}");
        assert_eq!(Config::parse(&text).desk, c.desk);
        // One that a later version adds does not take the others along.
        let odd = "[[desk.widgets]]\ngadget = \"clock\"\nx = 5.0\ny = 6.0\n";
        assert_eq!(Config::parse(odd).desk.widgets, [Placed { gadget: Gadget::Clock, x: 5.0, y: 6.0, screen: 0 }]);
    }
    #[test]
    fn shortcuts_and_profiles_are_kept_and_tidied() {
        let mut c = Config::default();
        c.auto.rules = vec!["headphones = volume 30".into(), "nonsense".into()];
        c.general.shortcuts = vec!["Win+Alt+T = wt.exe".into(), "nonsense".into(), "win+alt+t = notepad.exe".into(), "Win+K = home".into()];
        c.bar.profiles = vec![
            Profile { name: "Work".into(), order: vec![Island::Cpu, Island::Pill], ..Default::default() },
            Profile { name: " ".into(), ..Default::default() },
            Profile { name: "Work".into(), ..Default::default() },
        ];
        c.repair();
        assert_eq!(c.general.shortcuts, ["Win+Alt+T = wt.exe", "Win+K = home"]);
        assert_eq!(c.bar.profiles.len(), 1);
        let back = Config::parse(&toml::to_string(&c).unwrap());
        assert_eq!(back.auto.rules, ["headphones = volume 30"]);
        assert_eq!((back.general.shortcuts, back.bar.profiles), (c.general.shortcuts, c.bar.profiles));
    }
    #[test]
    fn quiet_hours_go_over_midnight() {
        let mut a = Alerts { quiet_hours: true, quiet_from: 22 * 60, quiet_to: 7 * 60, ..Default::default() };
        assert_eq!([21 * 60 + 59, 22 * 60, 23 * 60 + 59, 0, 6 * 60 + 59, 7 * 60, 12 * 60].map(|m| a.quiet_at(m)), [false, true, true, true, true, false, false]);
        (a.quiet_from, a.quiet_to) = (13 * 60, 14 * 60 + 30);
        assert_eq!([12 * 60 + 59, 13 * 60, 14 * 60 + 29, 14 * 60 + 30, 0].map(|m| a.quiet_at(m)), [false, true, true, false, false]);
        a.quiet_to = a.quiet_from;
        assert!(a.quiet_at(0) && a.quiet_at(13 * 60));
        a.quiet_hours = false;
        assert!(!a.quiet_at(13 * 60));
        assert!(!Alerts::default().quiet_at(23 * 60));
    }
    #[test]
    fn middle_click_keeps_the_old_default_and_remembers_the_choice() {
        let mut c = Config::parse("[bar]\nmagnify = false");
        assert!(!c.bar.middle_click_closes);
        c.bar.middle_click_closes = true;
        let saved = Config::parse(&toml::to_string_pretty(&c).unwrap());
        assert!(saved.bar.middle_click_closes);
        assert!(!saved.bar.magnify);
    }

    #[test]
    fn round_trip() {
        let mut c = Config::default();
        c.bar.icons.insert("app".into(), "C:\\x.png".into());
        c.weather.town = Some(Town { name: "Łódź".into(), region: "PL".into(), lat: 51.7, lon: 19.4 });
        c.bar.pins = Some(vec!["a".into()]);
        assert!(!Config::parse("[bar]\nall_screens = false").bar.floating_panels);
        c.bar.floating_panels = true;
        // Nothing leaves the computer and nothing of others runs before somebody has said so.
        assert!(!c.words.on && c.plugins.on.is_empty());
        c.words = crate::ask::Words { on: true, into: "Polski".into(), ..c.words };
        c.plugins.on.push("hello".into());
        c.bar.order.push(Island::Plugins);
        assert!(!c.bar.order.contains(&Island::ShowDesktop));
        c.bar.order.push(Island::ShowDesktop);
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
    }

    #[test]
    fn an_older_bar_gets_the_whiteboard_once() {
        use Island::*;
        assert!(Config::default().bar.order.contains(&Board) && Config::parse("").bar.order.contains(&Board));
        let mut c = Config::parse("[bar]\norder = [\"cpu\", \"status\", \"pill\", \"apps\", \"ai\"]");
        assert_eq!(c.bar.order, [Cpu, Status, Pill, Apps, Board, Ai]);
        // Taken off, it stays off.
        c.bar.order.retain(|i| *i != Board);
        let saved = Config::parse(&toml::to_string_pretty(&c).unwrap());
        assert_eq!(saved.bar.order, [Cpu, Status, Pill, Apps, Ai]);
        // Moved, it stays where it is.
        c.bar.order.insert(0, Board);
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()).bar.order, c.bar.order);
    }
    #[test]
    fn tray_pins_keep_their_order_and_their_place_on_the_bar() {
        let mut c = Config::parse("[bar]\norder = [\"status\", \"pill\", \"apps\"]");
        assert!(c.bar.tray_pins.is_empty() && !c.bar.order.contains(&Island::Tray));
        c.bar.toggle_tray_pin("app:chat:1");
        c.bar.toggle_tray_pin("guid:2222");
        assert_eq!(c.bar.tray_pins, ["app:chat:1", "guid:2222"]);
        assert!(c.bar.order.windows(2).any(|pair| pair == [Island::Tray, Island::Status]));
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
        c.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(c.bar.tray_pins, ["guid:2222"]);
        c.bar.order.rotate_left(1);
        c.bar.toggle_tray_pin("guid:2222");
        c.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(c.bar.order.last(), Some(&Island::Tray));
        assert_eq!(c.bar.order.iter().filter(|i| **i == Island::Tray).count(), 1);
    }
    #[test]
    fn languages_round_trip() {
        for lang in ["auto", "en", "pl", "ru"] {
            let c = Config::parse(&format!("[general]\nlanguage = \"{lang}\"\n"));
            assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
            assert_eq!(c.general.language, lang);
        }
        assert_eq!(Config::parse("[general]\nlanguage = \"unknown\"\n").general.language, "auto");
    }
    #[test]
    fn one_bad_value_costs_one_value() {
        let c = Config::parse("[look]\ntint = \"lots\"\nglass = \"solid\"\n[general]\nname = \"Ola\"\nsize = \"gigantic\"\n[bar]\norder = [\"cpu\", \"cpu\"]\n");
        assert_eq!((c.look.glass, c.look.tint, c.general.name.as_str(), c.general.size), (Glass::Solid, 0.62, "Ola", Size::Normal));
        for must in [Island::Pill, Island::Apps, Island::Status] {
            assert_eq!(c.bar.order.iter().filter(|i| **i == must).count(), 1);
        }
        assert_eq!(Config::parse("not toml ["), Config::default());
    }
    #[test]
    fn limits_count_down_unless_told_otherwise() {
        let ai = |s: &str| Config::parse(s).ai;
        assert_eq!((ai("").shown(0.25), ai("[ai]\ncount = \"used\"\n").shown(0.25)), (0.75, 0.25));
    }
    #[test]
    fn a_broken_file_is_kept() {
        let p = std::env::temp_dir().join(format!("smooth-{}.toml", std::process::id()));
        std::fs::write(&p, "[look\ntint = 0.5").unwrap();
        assert_eq!(Config::load(&p), Config::default());
        let copy = p.with_extension("broken.toml");
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), "[look\ntint = 0.5");
        let _ = (std::fs::remove_file(p), std::fs::remove_file(copy));
    }
    #[test]
    fn values_are_clamped() {
        let c = Config::parse("[look]\ntint = 9.0\naccent = \"red\"\n[alerts]\nseconds = 0\n");
        assert_eq!((c.look.tint, c.look.accent.as_str(), c.alerts.seconds), (0.95, "", 2));
        assert_eq!(Config::parse("[look]\naccent = \"windows\"\n").look.accent, "windows");
    }
}

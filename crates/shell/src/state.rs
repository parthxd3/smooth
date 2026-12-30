//! Everything the interface can show, and everything it can ask for.
use smooth_compose::Bitmap;
use smooth_core::agents::{Agent, Phase};
use smooth_core::color::{Color, Palette};
use smooth_core::config::{Agents, AppsOn, Config, Island};
use smooth_core::date::{minutes, Date};
use smooth_core::edit::TextBox;
use smooth_core::feeds::{Town, Weather};
use smooth_core::ics::Event;
use smooth_core::release::{Release, Version};
use smooth_core::stash::{Sort, Stash};
use smooth_core::store::{OwnEvent, ScreenTime, Todo};
use smooth_core::tasks::Task;
use smooth_core::usage::Plan;
use smooth_platform as os;
use smooth_platform::image::Pixels;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Something that can be shown in a piece of glass.
#[derive(Clone, Debug, PartialEq)]
pub enum What {
    Island(Island),
    Home,
    Start,
    Code,
    /// What was copied, to choose from.
    Clips,
    /// The screenshot that was just taken.
    Shot,
    /// A new version, and what is new in it.
    Update,
    Switcher,
    Quick(Quick),
    Widget(Island),
    /// One of the widgets that lie on the desktop.
    Desk(smooth_core::config::Gadget),
    Weather,
    /// The windows of one app.
    Windows(String),
    /// One of them, taken from there by the pointer.
    Carried(isize),
    Menu(Menu),
    Tip(String),
    Settings(Page),
    Welcome(u8),
    /// Films and pictures of the screen.
    Capture,
    /// A file seen from up close, and what can be done with it.
    Look(String),
    /// A selected text, and what can be made of it.
    Ask,
    /// The code that opens a page on the phone.
    Phone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quick {
    Main,
    Tray,
    Wifi,
    Bluetooth,
    Sound,
    Power,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Menu {
    App(String),
    StartApp(String),
    /// Asks first: many uninstallers do not.
    Uninstall(String),
    File(String),
    /// One window: what its own title bar offers, and a little more.
    Window(isize),
    /// The bars kept under a name.
    Profiles,
    /// A widget on the desktop.
    Desk(smooth_core::config::Gadget),
    /// When the bar changes to a profile by itself.
    When(usize),
    /// What a corner of the screen does.
    Corner(usize),
    /// Looks for the lights that are ready: for all of them, or for those of one device.
    Scene(Option<String>),
    /// Whether a light goes with the others.
    Light(String),
    /// The workspaces, and one of them.
    Spaces,
    Space(usize),
    /// What always happens to the windows of an app.
    Rule(String),
    /// Where on its screen a window can go.
    Snap(isize),
    /// How much of a window can be seen.
    Opacity(isize),
    /// Where one program plays.
    Output(String),
    /// Asks before old temporary files are deleted.
    ClearTemp,
    /// Ways to paste a copied text differently.
    Tidy(u64),
    /// A program in the lists of the memory and processor panels, by its file.
    Process(String),
    Bar,
    Power,
    /// The languages to choose from.
    Language,
    Stash(u64),
    /// A program that may have nothing but its icon in the notification area.
    Tray(Option<u32>, String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    General,
    Look,
    Bar,
    Home,
    Search,
    Alerts,
    Keys,
    Ai,
    Feeds,
    Privacy,
    About,
    Desktop,
    Capture,
    Windows,
    Startup,
    Lights,
    /// Workspaces, zones and what always happens to an app.
    Spaces,
    Auto,
    Clean,
}
impl Page {
    pub const ALL: [Page; 19] = [
        Page::General,
        Page::Look,
        Page::Bar,
        Page::Desktop,
        Page::Home,
        Page::Spaces,
        Page::Auto,
        Page::Capture,
        Page::Search,
        Page::Alerts,
        Page::Keys,
        Page::Windows,
        Page::Startup,
        Page::Clean,
        Page::Lights,
        Page::Ai,
        Page::Feeds,
        Page::Privacy,
        Page::About,
    ];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Stash,
    Todo,
    Notes,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Field {
    Search,
    Todo,
    Agenda,
    Timer,
    WifiPassword,
    Town,
    Github,
    Calendar,
    /// A file or address with limits.
    Limits,
    Name,
    Font,
    /// A colour of one's own for the accent, as `#rrggbb`.
    Accent,
    /// The same for the lights.
    Lamp,
    Lamp2,
    /// A shortcut of one's own: `Win+Alt+T = wt.exe`.
    Shortcut,
    /// A quick note.
    Jot,
    /// The name the bar is kept under.
    Profile,
    /// The command of the island of one's own.
    Script,
    /// A text to have at hand.
    Snippet,
    /// Where films go.
    CaptureFolder,
    Filter,
    /// The search in what was copied.
    Clips,
    /// The new name of a file.
    Rename,
    /// The name what is open now is kept under, and something to open with it.
    Space,
    SpaceLink,
    /// A part of the screen: `Notes = 0 0 30 100`.
    Zone,
    /// `headphones = spotify:; volume 30`
    Auto,
    /// What Claude is asked with, and the language it translates into.
    Key,
    Into,
}

impl Field {
    /// Nobody may read over the shoulder.
    pub fn secret(self) -> bool {
        matches!(self, Field::WifiPassword | Field::Key)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Slide {
    Volume,
    Brightness(isize),
    App(String),
    Seek,
    Tint,
    IconSize,
    /// How bright the lights are, all or those of one device.
    Lights(Option<String>),
}

/// Where a window of an app was: the app, the place in pixels, and whether it was large.
pub type Place = (String, (i32, i32, i32, i32), bool);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Session {
    Lock,
    Sleep,
    SignOut,
    Restart,
    ShutDown,
}

/// Something to do that needs no name of its own.
pub type Deed = Rc<dyn Fn(&mut crate::app::App)>;
pub fn deed(f: impl Fn(&mut crate::app::App) + 'static) -> Act {
    Act::Do(Rc::new(f))
}
/// A change to the settings.
pub type Change = Rc<dyn Fn(&mut Config)>;

/// Which programs of Claude tell its limits. Claude Code has to be connected; the app is read as well then.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Claude {
    Off,
    App,
    Code,
}

/// What happens when something is clicked.
#[derive(Clone)]
pub enum Act {
    None,
    Open(What),
    Toggle(What),
    Close,
    App(String),
    Windows(String),
    Launch(String),
    Admin(String),
    NewWindow(String),
    Pin(String),
    Unpin(String),
    StartPin(String, bool),
    Uninstall(String),
    HideApp(String),
    ChooseIcon(String),
    ResetIcon(String),
    CloseApp(String),
    EndTask(String),
    EndProcess(u32),
    /// Every process of this program file.
    EndExe(String),
    Window(isize),
    ShowDesktop,
    CloseWindow(isize),
    Minimize(isize),
    /// Maximise, or back from it.
    Zoom(isize),
    /// Keep above the other windows, or no longer.
    OnTop(isize),
    RunDialog,
    /// The window with the connections, and one of them at once: its name, or `ssh user@host`.
    Reach(String),
    /// Change the bar to one kept under a name.
    Profile(usize),
    /// Put a widget on the desktop, or take it away.
    Gadget(smooth_core::config::Gadget),
    /// Send it to the next screen.
    GadgetScreen(smooth_core::config::Gadget),
    /// Run the command of the island of one's own again.
    Script,
    /// Remember where the windows are, and put them back there.
    SaveLayout,
    RestoreLayout,
    MinimizeOthers(isize),
    /// Something Windows only does for its own shortcut.
    Does(smooth_platform::keys::Does),
    /// Begin a film of the screen or end it, save the last seconds, take a picture.
    Record,
    SaveReplay,
    Picture,
    /// Keep the last seconds from now on, or no longer; hear the microphone or not.
    KeepReplay,
    CaptureMic,
    CaptureFolder,
    /// Keep the computer awake, or let it rest again.
    Awake,
    DesktopIcons,
    /// Throw a quick note away.
    Jot(usize),
    Snap(isize, smooth_core::layout::Snap),
    NextScreen(isize),
    /// In percent.
    Opacity(isize, u8),
    Media(os::media::Cmd),
    Timer(i64),
    Focus,
    TimerPause,
    TimerStop,
    Tab(Tab),
    /// Copy it and put it where the user was writing.
    Paste(u64),
    StashCopy(u64),
    StashPin(u64),
    StashDelete(u64),
    StashClear,
    Sort(Sort),
    /// Draw on a picture.
    Edit(String),
    TodoDone(usize),
    TodoDelete(usize),
    NoteOpen(u32),
    /// Show a thread of T3 Code.
    Agent(String),
    NoteDismiss(u32),
    NotesClear,
    CopyCode,
    Day(Date),
    Month,
    EventDelete(usize),
    Field(Field),
    Submit(Field),
    Slide(Slide),
    Result(usize),
    Session(Session),
    Wifi(bool),
    RefreshWifi,
    Bluetooth(bool),
    Connect(String, bool),
    Disconnect,
    Output(String),
    Mixer,
    Mute,
    /// The microphone off for every program, or on again.
    MicOff,
    MuteApp(String, bool),
    Mode(os::power::Mode),
    Plan(u128),
    Tray(usize),
    TrayMenu(usize),
    Wallpaper(String),
    ScreenDay(i64),
    Url(String),
    /// A program, and what it is given.
    Run(String, String),
    Reveal(String),
    Copy(String),
    Town(Town),
    Set(Change),
    Do(Deed),
    Autostart(bool),
    /// Change an option of Windows: to that, or to the other.
    Tweak(os::tweaks::Tweak, Option<bool>),
    Level(os::tweaks::Level, i32),
    /// Whether something starts with Windows, by its place in the list.
    Startup(usize, bool),
    /// Copy this program to where installed ones are, and go on from there.
    Install,
    Claude(Claude),
    /// Ask for a new version now.
    LookForUpdate,
    Update,
    ColorPicker,
    Quit,
    RestartExplorer,
    /// Look for lights again.
    FindLights,
    /// Open the whiteboard, or draw on what is on the screen.
    Board(bool),
    /// What the whiteboard draws with, and on what.
    Draw(smooth_core::board::Options),
    /// Show other effects for the lights, or for those of one device.
    Effects(Option<String>, smooth_core::light::Family),
}

#[derive(Clone, Debug, PartialEq)]
pub enum IconRef {
    Glyph(char),
    App(String),
    File(String),
}

#[derive(Clone)]
pub struct Hit {
    pub title: String,
    pub sub: String,
    pub icon: IconRef,
    pub act: Act,
    pub kind: &'static str,
    /// Further things to do: glyph, name, action.
    pub more: Vec<(char, &'static str, Act)>,
    pub score: i32,
}

#[derive(Clone, Debug)]
pub struct Timer {
    pub total: i64,
    pub ends: Instant,
    pub paused: Option<Duration>,
    pub focus: bool,
}
impl Timer {
    pub fn left(&self) -> Duration {
        self.paused.unwrap_or_else(|| self.ends.saturating_duration_since(Instant::now()))
    }
}

/// Something the pill says for a few seconds.
#[derive(Clone, Debug)]
pub struct Toast {
    pub note: os::notify::Note,
    pub until: Instant,
    /// Where a click leads.
    pub to: To,
}
#[derive(Clone, Debug, PartialEq)]
pub enum To {
    /// Whoever sent it.
    Sender,
    /// A thread of T3 Code.
    Thread(String),
    Update,
    /// A film or a picture; without a name, the panel that makes them.
    File(String),
}

/// The state of films of the screen.
#[derive(Clone, Debug, Default)]
pub struct Capture {
    /// Since when one is being made.
    pub since: Option<Instant>,
    /// The newest ones.
    pub films: Vec<String>,
}

/// What is known about new versions.
#[derive(Clone, Debug, Default)]
pub struct Update {
    /// The newest one, which may be the one that is running.
    pub release: Option<Release>,
    pub stage: Stage,
    /// When GitHub answered last, in local time.
    pub looked: Option<i64>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Stage {
    #[default]
    Rest,
    Looking,
    Fetching(f32),
    /// In place; this copy is about to end.
    Ready,
    Failed(String),
}
impl Update {
    /// A version newer than this one.
    pub fn newer(&self) -> Option<&Release> {
        self.release.as_ref().filter(|r| r.version > Version::own())
    }
    pub fn busy(&self) -> bool {
        matches!(self.stage, Stage::Fetching(_) | Stage::Ready)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Code {
    pub digits: String,
    pub from: String,
    pub copied: bool,
    pub until: Instant,
}

/// A screenshot the pill has on offer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    pub id: u64,
    pub until: Instant,
    /// Its picture is still on the way there.
    pub away: bool,
}

/// A download that has just finished, on offer in the pill.
#[derive(Clone, Debug, PartialEq)]
pub struct Got {
    pub path: String,
    pub until: Instant,
}
/// What stands for it where things from the clipboard history have their number.
pub const GOT: u64 = u64::MAX;

/// What the pill is showing while closed; the first that applies.
#[derive(Clone, Debug, PartialEq)]
pub enum Pill {
    /// Agents that wait or work, when there is nothing else to tell.
    Agents,
    Volume,
    Toast,
    Shot,
    /// A finished download.
    Got,
    Code,
    Timer,
    Media,
    /// When it starts, and its title.
    Next(i64, String),
    Idle,
}

pub struct State {
    pub cfg: Config,
    pub look: os::util::SystemLook,
    pub pal: Palette,
    /// Taken from the wallpaper.
    pub accent: Color,
    /// Local time in seconds.
    pub now: i64,
    pub user: String,

    pub apps: Vec<os::apps::App>,
    pub wins: Vec<os::wins::Win>,
    /// Window → app id.
    pub owner: HashMap<isize, String>,
    pub names: HashMap<String, String>,
    pub active: isize,
    pub attention: HashSet<isize>,
    pub tasks: Vec<Task>,
    pub order: Vec<String>,
    pub taskbar_pins: Vec<String>,
    /// The same pins as Windows keeps them.
    pub shortcuts: Vec<smooth_core::tasks::Shortcut>,
    pub icons: RefCell<HashMap<String, Option<Rc<Bitmap>>>>,
    pub wanted: RefCell<HashSet<String>>,

    pub track: Option<os::media::Track>,
    pub players: Vec<os::media::Player>,
    pub cover: Option<(Arc<Pixels>, Rc<Bitmap>, Option<Color>)>,
    /// The colours of the cover, for the lights.
    pub hues: Vec<smooth_core::light::Rgb>,
    /// Which effects the settings show, and for which lights. Nothing for those that go with the one that is on.
    pub effects: Option<(Option<String>, smooth_core::light::Family)>,
    pub levels: [f32; os::audio::BANDS],
    pub sound: os::audio::Sound,
    pub mixer: bool,
    /// What the whiteboard draws with. Its window changes it too, so it is read again whenever it is shown.
    pub board: smooth_core::board::Options,
    pub net: os::net::Net,
    pub battery: Option<os::power::Battery>,
    pub screens: Vec<os::power::Screen>,
    pub mode: Option<os::power::Mode>,
    pub plans: Vec<os::power::Plan>,
    pub in_use: os::privacy::InUse,

    pub stats: os::stats::Stats,
    pub cpu: VecDeque<f32>,
    pub traffic: VecDeque<(f32, f32)>,
    pub top: Vec<os::stats::Process>,
    /// Quick notes, the newest first.
    pub jots: Vec<String>,
    /// What the command of one's own said last.
    pub script: String,
    /// The plugins that are there, what is wrong with others, and what the islands of those said last.
    pub plugins: Vec<smooth_core::plug::Plugin>,
    pub plugin_trouble: Vec<(String, String)>,
    pub said: HashMap<(String, usize), String>,
    /// The text that is being changed, and whether there is a key for that.
    pub ask: Option<crate::ask::Asking>,
    pub has_key: bool,
    pub phone: Option<PhonePage>,
    pub capture: Capture,
    /// The computer is kept awake.
    pub awake: bool,
    /// The icons of the desktop are to be seen; unknown without a desktop.
    pub desk_icons: Option<bool>,
    /// Where the windows were when their places were remembered: app, place, large.
    pub places: Vec<Place>,
    pub spaces: Vec<smooth_core::spaces::Space>,
    /// The charge of the battery as it changed since Smooth started: local time and percent.
    pub charge: VecDeque<(i64, u8)>,

    pub notes: Vec<os::notify::Note>,
    pub notes_denied: bool,
    pub toast: Option<Toast>,
    /// The threads of T3 Code, once they are known.
    pub agents: Option<Vec<Agent>>,
    pub code: Option<Code>,
    pub shot: Option<Shot>,
    pub volume_until: Option<Instant>,
    pub got: Option<Got>,
    /// Drives that can be unplugged.
    pub drives: Vec<os::usb::Drive>,
    /// What takes up room, once it was looked at.
    pub room: Option<os::clean::Room>,
    /// The programs that were busiest since the battery is in use, and their part of the work.
    pub busiest: Vec<(String, f32)>,
    /// What was chosen in the clipboard history to be pasted together, in order.
    pub marks: Vec<u64>,
    pub tray: Vec<os::tray::Icon>,

    pub weather: Option<Weather>,
    pub towns: Vec<Town>,
    pub events: Vec<Event>,
    pub own: Vec<OwnEvent>,
    pub todos: Vec<Todo>,
    pub stash: Stash,
    pub screen: ScreenTime,
    pub accounts: Vec<Plan>,
    pub found: crate::jobs::Found,
    pub github: Vec<(Date, u8, u32)>,
    pub update: Update,
    pub wallpaper: Option<Rc<Bitmap>>,
    pub wallpapers: Vec<String>,
    pub recent: Vec<(String, String)>,
    /// The file that is looked at: the beginning of its text, and a few words about it.
    pub glance: Option<(Option<String>, String)>,
    /// What the app whose menu is open offers there.
    pub jumps: Vec<os::jumps::Jump>,
    pub timer: Option<Timer>,

    // The interface itself.
    pub tab: Tab,
    pub day: Date,
    pub month: bool,
    pub drafts: BTreeMap<Field, TextBox>,
    pub field: Option<Field>,
    pub results: Vec<Hit>,
    /// The saved connections, for the search.
    pub hosts: Vec<smooth_core::hosts::Host>,
    /// What the list of copied things shows, and which part of them.
    pub clips: Vec<u64>,
    pub sort: Sort,
    /// Which of them, in search, in that list and in the switcher.
    pub selected: usize,
    pub screen_day: i64,
    /// The address on the local network, looked up when the network panel opens.
    pub ip: String,
    pub wifi_ask: Option<String>,
    pub switch: Vec<isize>,
    pub monitor: isize,
    /// The main one of the screens with a bar.
    pub main: isize,
    pub claude_ready: bool,
    pub autostart: bool,
    /// What starts with Windows, once it was looked up.
    pub startup: Option<Vec<os::startup::Item>>,
    /// The lights that were found, while they are ours.
    pub lights: os::lights::Found,
    /// How the options of Windows stood when the settings were opened.
    pub windows: os::tweaks::Now,
    /// This is the installed copy.
    pub installed: bool,
}

/// What the panel for the phone shows.
#[derive(Clone, Debug)]
pub struct PhonePage {
    pub qr: smooth_core::qr::Qr,
    pub offer: os::phone::Offer,
}

impl State {
    /// A plugin that may run.
    pub fn plugin(&self, id: &str) -> Option<&smooth_core::plug::Plugin> {
        self.plugins.iter().find(|p| p.id == id && self.cfg.plugins.on.contains(&p.id))
    }
    /// The islands of all of them: plugin, number, and what it is.
    pub fn chips(&self) -> impl Iterator<Item = (&str, usize, &smooth_core::plug::Chip)> {
        self.plugins.iter().filter(|p| self.cfg.plugins.on.contains(&p.id)).flat_map(|p| p.island.iter().enumerate().map(|(n, c)| (p.id.as_str(), n, c)))
    }
    /// The sky and the sun where the user lives, for the lights.
    pub fn outside(&self) -> smooth_core::light::Outside {
        let usual = smooth_core::light::Outside::default();
        self.weather.as_ref().map_or(usual.clone(), |w| smooth_core::light::Outside { sky: w.sky, day: w.day, sun: w.sun.map_or(usual.sun, |(rise, set)| (rise as f32, set as f32)) })
    }
    pub fn new(cfg: Config, look: os::util::SystemLook) -> State {
        let accent = smooth_core::color::rgb(0x7aa2f7);
        let now = os::util::local_now();
        State {
            pal: Palette::new(true, accent, cfg.look.tint),
            cfg,
            look,
            accent,
            now,
            user: String::new(),
            apps: vec![],
            wins: vec![],
            owner: Default::default(),
            names: Default::default(),
            active: 0,
            attention: Default::default(),
            agents: None,
            tasks: vec![],
            order: vec![],
            taskbar_pins: vec![],
            shortcuts: vec![],
            icons: Default::default(),
            wanted: Default::default(),
            track: None,
            players: vec![],
            cover: None,
            hues: vec![],
            effects: None,
            levels: Default::default(),
            sound: Default::default(),
            mixer: false,
            board: Default::default(),
            net: Default::default(),
            battery: None,
            screens: vec![],
            mode: None,
            plans: vec![],
            in_use: Default::default(),
            stats: Default::default(),
            cpu: Default::default(),
            traffic: Default::default(),
            top: vec![],
            jots: vec![],
            script: String::new(),
            plugins: vec![],
            plugin_trouble: vec![],
            said: Default::default(),
            ask: None,
            has_key: false,
            phone: None,
            capture: Capture::default(),
            awake: false,
            desk_icons: None,
            places: vec![],
            spaces: vec![],
            charge: VecDeque::new(),
            notes: vec![],
            notes_denied: false,
            toast: None,
            code: None,
            shot: None,
            volume_until: None,
            got: None,
            drives: vec![],
            room: None,
            busiest: vec![],
            marks: vec![],
            tray: vec![],
            weather: None,
            towns: vec![],
            events: vec![],
            own: vec![],
            todos: vec![],
            stash: Default::default(),
            screen: Default::default(),
            accounts: vec![],
            found: Default::default(),
            github: vec![],
            update: Update::default(),
            wallpaper: None,
            wallpapers: vec![],
            recent: vec![],
            glance: None,
            jumps: vec![],
            timer: None,
            tab: Tab::Stash,
            day: Date::of(now),
            month: false,
            drafts: Default::default(),
            field: None,
            results: vec![],
            hosts: vec![],
            clips: vec![],
            sort: Sort::All,
            selected: 0,
            screen_day: 0,
            ip: String::new(),
            wifi_ask: None,
            switch: vec![],
            monitor: 0,
            main: 0,
            claude_ready: false,
            autostart: false,
            startup: None,
            lights: Default::default(),
            windows: Default::default(),
            installed: true,
        }
    }
    pub fn today(&self) -> Date {
        Date::of(self.now)
    }
    pub fn h24(&self) -> bool {
        use smooth_core::config::Clock;
        match self.cfg.general.clock {
            Clock::Auto => self.look.h24,
            Clock::H24 => true,
            Clock::H12 => false,
        }
    }
    pub fn clock(&self, minutes: i64) -> String {
        smooth_core::date::clock(minutes, self.h24())
    }
    pub fn draft(&self, f: Field) -> &str {
        self.drafts.get(&f).map_or("", |t| t.text.as_str())
    }
    /// Which of the listed clips to begin with: the one copied last. Those kept for good stand above
    /// it. In a search the best is always the first.
    pub fn newest(&self) -> usize {
        let kept = |id: &u64| self.stash.get(*id).is_some_and(|i| i.pinned);
        self.clips.iter().position(|id| !kept(id)).filter(|_| self.draft(Field::Clips).trim().is_empty()).unwrap_or(0)
    }
    /// The picture for an app or file, or nothing yet; a missing one is asked for.
    pub fn icon(&self, key: &str) -> Option<Rc<Bitmap>> {
        let icons = self.icons.borrow();
        match icons.get(key) {
            Some(i) => i.clone(),
            None => {
                self.wanted.borrow_mut().insert(key.to_string());
                None
            }
        }
    }
    /// The app behind a notification. Some programs send theirs under a name of their own.
    pub fn sender(&self, n: &os::notify::Note) -> String {
        let (id, name) = (&n.aumid, &n.app);
        let under = |a: &str| id.strip_prefix(a).is_some_and(|r| r.starts_with('.'));
        let app = self.apps.iter().find(|a| a.id == *id).or_else(|| self.apps.iter().filter(|a| under(&a.id)).max_by_key(|a| a.id.len()));
        app.or_else(|| self.apps.iter().find(|a| !name.is_empty() && a.name == *name)).map_or(id, |a| &a.id).clone()
    }
    pub fn app_name(&self, id: &str) -> String {
        if let Some(a) = self.app(id) {
            return a.name.clone();
        }
        self.names.get(id).cloned().unwrap_or_else(|| os::util::file_stem(id))
    }
    pub fn app(&self, id: &str) -> Option<&os::apps::App> {
        self.apps.iter().find(|a| a.id == id)
    }
    pub fn pins(&self) -> &[String] {
        self.cfg.bar.pins.as_deref().unwrap_or(&self.taskbar_pins)
    }
    /// Whether the bar of a screen leaves out what is on the others.
    fn own_only(&self, monitor: isize) -> bool {
        let b = &self.cfg.bar;
        b.all_screens && (b.apps_on == AppsOn::Own || b.apps_on == AppsOn::MainAndOwn && monitor != self.main)
    }
    /// The app buttons of one screen.
    pub fn tasks_on(&self, monitor: isize) -> Vec<Task> {
        if !self.own_only(monitor) {
            return self.tasks.clone();
        }
        smooth_core::tasks::only(&self.tasks, monitor == self.main, |h| self.wins.iter().any(|w| w.hwnd == h && w.monitor == monitor))
    }
    /// The windows an app button of that screen stands for, front to back. If they are all elsewhere, those.
    pub fn windows_on(&self, id: &str, monitor: isize) -> Vec<&os::wins::Win> {
        let all: Vec<_> = self.wins.iter().filter(|w| self.owner.get(&w.hwnd).is_some_and(|o| o == id)).collect();
        let own: Vec<_> = all.iter().copied().filter(|w| w.monitor == monitor).collect();
        if own.is_empty() || !self.own_only(monitor) {
            all
        } else {
            own
        }
    }
    pub fn pill(&self) -> Pill {
        let now = Instant::now();
        let toast = self.toast.as_ref().map(|t| t.until).filter(|t| *t > now);
        let shot = self.shot.map(|s| s.until).filter(|t| *t > now);
        let got = self.got.as_ref().map(|g| g.until).filter(|t| *t > now);
        if self.volume_until.is_some_and(|t| t > now) {
            Pill::Volume
        } else if shot.is_some() && shot > toast && shot >= got {
            // Of these three whichever came last.
            Pill::Shot
        } else if got.is_some() && got > toast {
            Pill::Got
        } else if toast.is_some() {
            Pill::Toast
        } else if self.code.as_ref().is_some_and(|c| c.until > now) {
            Pill::Code
        } else if let Some(e) = self.meeting(300).filter(|e| self.now < e.start + 300) {
            // Nobody wants to look for the way in at the last moment.
            Pill::Next(e.start, e.title.clone())
        } else if self.timer.is_some() {
            Pill::Timer
        } else if self.track.as_ref().is_some_and(|t| t.playing) {
            Pill::Media
        } else if let Some((start, title)) = self.next_event() {
            Pill::Next(start, title.into())
        } else if !self.busy_agents().is_empty() {
            Pill::Agents
        } else if self.track.is_some() {
            Pill::Media
        } else {
            Pill::Idle
        }
    }
    /// T3 Code, if it is installed.
    pub fn t3(&self) -> Option<&os::apps::App> {
        self.apps.iter().find(|a| a.name.starts_with("T3 Code"))
    }
    /// The agents that wait for the user, or else those at work, if that is of interest.
    pub fn busy_agents(&self) -> Vec<&Agent> {
        let all = || self.agents.iter().flatten();
        let waiting: Vec<_> = all().filter(|a| a.phase.waits()).collect();
        if waiting.is_empty() && self.cfg.alerts.agents == Agents::All {
            all().filter(|a| a.phase == Phase::Working).collect()
        } else {
            waiting
        }
    }
    /// Does a program want the user?
    pub fn alert(&self, t: &Task) -> bool {
        t.windows.iter().any(|w| self.attention.contains(w)) || !t.windows.is_empty() && self.t3().is_some_and(|a| a.id == t.id) && self.agents.iter().flatten().any(|a| a.phase.waits())
    }
    /// The first event starting within the hour, own ones included.
    fn next_event(&self) -> Option<(i64, &str)> {
        let events = self.events.iter().filter(|e| !e.all_day).map(|e| (e.start, e.title.as_str()));
        // Without a time they are kept at midnight.
        let own = self.own.iter().filter(|e| minutes(e.start) != 0).map(|e| (e.start, e.title.as_str()));
        events.chain(own).filter(|e| (self.now - 300..=self.now + 3600).contains(&e.0)).min_by_key(|e| e.0)
    }
    /// The video meeting that is on, or begins within so many seconds.
    pub fn meeting(&self, within: i64) -> Option<&Event> {
        let on = |e: &&Event| !e.link.is_empty() && !e.all_day && e.start - within <= self.now && self.now < e.end.max(e.start + 300);
        // Of two, the one that begins later: the other is nearly over.
        self.events.iter().filter(on).filter(|e| e.start <= self.now).max_by_key(|e| e.start).or_else(|| self.events.iter().filter(on).min_by_key(|e| e.start))
    }
    /// What the pill or the clipboard history has on offer under this number.
    pub fn thing(&self, id: u64) -> Option<smooth_core::stash::StashItem> {
        if id != GOT {
            return self.stash.get(id).cloned();
        }
        let g = self.got.as_ref()?;
        Some(smooth_core::stash::StashItem { id, at: self.now, pinned: false, kind: smooth_core::stash::StashKind::Files(vec![g.path.clone()]), picture: None })
    }
    /// Events of one day, own ones included, in order: start, end, title, place, index of an own event.
    pub fn agenda(&self, day: Date) -> Vec<(i64, i64, String, String, Option<usize>)> {
        let (a, b) = (day.at(0), day.add(1).at(0));
        let mut v: Vec<_> = self
            .events
            .iter()
            .filter(|e| e.start < b && e.end.max(e.start + 1) > a)
            .map(|e| (if e.all_day { a } else { e.start }, if e.all_day { b } else { e.end }, e.title.clone(), e.place.clone(), None))
            .collect();
        v.extend(self.own.iter().enumerate().filter(|(_, e)| e.start >= a && e.start < b).map(|(i, e)| (e.start, e.start, e.title.clone(), String::new(), Some(i))));
        v.sort_by(|a, b| a.0.cmp(&b.0).then(a.2.cmp(&b.2)));
        v
    }
    /// What is still to come today and what tomorrow brings: whether it is tomorrow, when, whether it takes the whole day, what and where.
    pub fn upcoming(&self) -> Vec<(bool, i64, bool, String, String)> {
        let today = self.today();
        let mut v = vec![];
        for (later, day, most) in [(false, today, 5), (true, today.add(1), 3)] {
            let (a, b) = (day.at(0), day.add(1).at(0));
            // One's own without a time is written down for the day; with one it stays for a quarter of an hour after it began.
            let whole = |e: &(i64, i64, String, String, Option<usize>)| if e.4.is_some() { e.0 == a } else { e.0 <= a && e.1 >= b };
            let ahead = |e: &(i64, i64, String, String, Option<usize>)| later || whole(e) || if e.4.is_some() { e.0 + 900 > self.now } else { e.1 > self.now };
            v.extend(self.agenda(day).into_iter().filter(ahead).take(most).map(|e| (later, e.0, whole(&e), e.2, e.3)));
        }
        v
    }
    /// The charge over the hours Smooth has seen, at most twelve: 48 values from 0 to 1, and when they begin.
    pub fn charge_history(&self) -> (Vec<f32>, i64) {
        let now = self.now;
        let level = self.battery.map_or(0, |b| b.percent);
        let first = self.charge.front().map_or(now, |s| s.0).clamp(now - 12 * 3600, now);
        let span = (now - first).max(600);
        let from = now - span;
        let at = |t: i64| self.charge.iter().rev().find(|s| s.0 <= t).or(self.charge.front()).map_or(level, |s| s.1) as f32 / 100.0;
        ((0..48).map(|k| at(from + span * k / 47)).collect(), from)
    }
    pub fn unread(&self) -> usize {
        self.notes.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_second_screen_shows_what_is_on_it() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        st.main = 1;
        for (hwnd, id, monitor) in [(10, "a", 1), (11, "a", 2), (12, "b", 1)] {
            st.wins.push(os::wins::Win { hwnd, title: "x".into(), aumid: id.into(), exe: String::new(), pid: 1, minimized: false, monitor });
            st.owner.insert(hwnd, id.into());
        }
        let task = |id: &str, windows: &[isize], pinned| Task { id: id.into(), windows: windows.to_vec(), pinned };
        st.tasks = vec![task("pin", &[], true), task("a", &[10, 11], false), task("b", &[12], false)];
        let shown = |st: &State, m| st.tasks_on(m).iter().map(|t| format!("{}{}", t.id, t.windows.len())).collect::<Vec<_>>().join(" ");
        let windows = |st: &State, id, m| st.windows_on(id, m).iter().map(|w| w.hwnd).collect::<Vec<_>>();
        assert_eq!((shown(&st, 1), shown(&st, 2)), ("pin0 a2 b1".into(), "pin0 a2 b1".into()));
        st.cfg.bar.apps_on = AppsOn::MainAndOwn;
        assert_eq!((shown(&st, 1), shown(&st, 2)), ("pin0 a2 b1".into(), "a1".into()));
        assert_eq!((windows(&st, "a", 1), windows(&st, "a", 2)), (vec![10, 11], vec![11]));
        assert_eq!(windows(&st, "b", 2), [12], "better the one elsewhere than a second one");
        st.cfg.bar.apps_on = AppsOn::Own;
        assert_eq!((shown(&st, 1), shown(&st, 2)), ("pin0 a1 b1".into(), "a1".into()));
        // With a single bar nothing may go missing.
        st.cfg.bar.all_screens = false;
        assert_eq!(shown(&st, 1), "pin0 a2 b1");
    }
    #[test]
    fn a_holiday_lasts_all_day() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        let d = Date::new(2026, 12, 24);
        st.events = vec![Event { title: "Holiday".into(), place: String::new(), start: d.at(0), end: d.add(2).at(0), all_day: true, link: String::new() }];
        for day in [d, d.add(1)] {
            let v = st.agenda(day);
            assert_eq!((v.len(), v[0].0, v[0].1), (1, day.at(0), day.add(1).at(0)));
        }
        assert!(st.agenda(d.add(2)).is_empty());
    }
    #[test]
    fn the_pill_shows_events_of_your_own() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        let d = Date::new(2026, 12, 24);
        let own = |title: &str, start| OwnEvent { title: title.into(), start };
        st.now = d.at(14 * 60 + 30);
        st.own = vec![own("Later", d.at(16 * 60)), own("Dentist", d.at(15 * 60))];
        assert_eq!(st.pill(), Pill::Next(d.at(15 * 60), "Dentist".into()));
        st.events = vec![Event { title: "Call".into(), place: String::new(), start: d.at(14 * 60 + 45), end: d.at(15 * 60), all_day: false, link: String::new() }];
        assert_eq!(st.pill(), Pill::Next(d.at(14 * 60 + 45), "Call".into()));
        // One without a time is kept at midnight, and does not start then.
        st.now = d.at(23 * 60 + 30);
        st.own = vec![own("Birthday", d.add(1).at(0))];
        assert_eq!(st.next_event(), None);
    }
}

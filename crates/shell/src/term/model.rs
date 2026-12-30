//! What the window of the connections knows, without the window.
use smooth_core::color::Palette;
use smooth_core::edit::TextBox;
use smooth_core::hosts::{Flow, Host, Hosts, Parity, Way};
use smooth_core::sftp::Entry;
use smooth_core::terminal::{Line, Terminal};
use smooth_platform::remote::Wire;
use smooth_platform::transfer::{Cmd, Files};
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Field {
    /// A line such as `ssh root@host` that connects at once.
    Quick,
    Name,
    Address,
    Port,
    User,
    Key,
    Jump,
    Tunnels,
    Com,
    Speed,
    Run,
    /// The one in a question.
    Answer,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    Field(Field),
    Side,
    /// A new tab, for a new connection.
    New,
    Tab(u64),
    Close(u64),
    Connect(Host),
    /// Change what is saved.
    Edit(usize),
    Import,
    // The form.
    Way(Way),
    Parity(Parity),
    Flow(Flow),
    Bits(u8),
    Stop(u8),
    Baud(u32),
    Com(String),
    Echo,
    More,
    Browse,
    Go,
    Save,
    Forget,
    // The terminal.
    Again,
    Beside,
    Record,
    Clear,
    // Files.
    Entry(usize),
    Up,
    Refresh,
    Make,
    Upload,
    Download,
    Rename,
    Remove,
    Enough,
    Show(PathBuf),
    // A question.
    Yes,
    No,
}

/// What is left to do once somebody has said yes.
#[derive(Clone, Debug, PartialEq)]
pub enum Then {
    Remove(Vec<(String, bool)>),
    Put(Vec<PathBuf>),
    Paste(String),
    Make,
    Rename(String),
    Forget(usize),
    CloseTab(u64),
    Quit,
    /// This program was only started to ask.
    Answer,
}
pub struct Question {
    pub title: String,
    pub text: String,
    /// Something is to be typed.
    pub field: Option<TextBox>,
    pub secret: bool,
    pub yes: String,
    pub no: String,
    /// It cannot be taken back.
    pub bad: bool,
    pub then: Then,
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Opening,
    Open,
    /// What went wrong, if something did.
    Ended(String),
}
pub struct Form {
    /// Everything that is not text.
    pub host: Host,
    /// Which one of the saved ones it is.
    pub saved: Option<usize>,
    pub more: bool,
    pub drafts: HashMap<Field, TextBox>,
}
impl Form {
    pub fn new(h: &Host, saved: Option<usize>) -> Form {
        let port = if h.port == 0 { String::new() } else { h.port.to_string() };
        let all = [
            (Field::Name, h.name.clone()),
            (Field::Address, h.host.clone()),
            (Field::Port, port),
            (Field::User, h.user.clone()),
            (Field::Key, h.key.clone()),
            (Field::Jump, h.jump.clone()),
            (Field::Tunnels, h.tunnels.join(", ")),
            (Field::Com, h.line.port.clone()),
            (Field::Speed, h.line.speed.to_string()),
            (Field::Run, h.run.clone()),
        ];
        let more = !h.key.is_empty() || !h.jump.is_empty() || !h.tunnels.is_empty();
        Form { host: h.clone(), saved, more, drafts: all.into_iter().map(|(f, s)| (f, TextBox::new(&s))).collect() }
    }
    fn text(&self, f: Field) -> String {
        self.drafts.get(&f).map(|t| t.text.trim().to_string()).unwrap_or_default()
    }
    /// The connection as it stands there, or nothing if it cannot be one.
    pub fn read(&self) -> Option<Host> {
        let mut h = self.host.clone();
        let port = self.text(Field::Port);
        (h.name, h.host, h.user) = (self.text(Field::Name), self.text(Field::Address), self.text(Field::User));
        (h.key, h.jump, h.run) = (self.text(Field::Key), self.text(Field::Jump), self.text(Field::Run));
        h.port = if port.is_empty() { 0 } else { port.parse().ok()? };
        if h.port == h.way.port() {
            h.port = 0;
        }
        h.tunnels = self.text(Field::Tunnels).split([',', ';']).map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect();
        h.line.port = self.text(Field::Com).to_uppercase();
        h.line.speed = self.text(Field::Speed).parse().ok().or((h.way != Way::Serial).then_some(h.line.speed))?;
        let ssh = matches!(h.way, Way::Ssh | Way::Sftp);
        (h.ready() && (!ssh || h.ssh().is_some())).then_some(h)
    }
}

pub struct Log {
    pub path: PathBuf,
    pub file: std::fs::File,
    pub plain: smooth_core::terminal::Plain,
}
pub struct Screen {
    pub term: Terminal,
    pub wire: Option<Wire>,
    /// The first line that is shown, while somebody looks at what was before.
    pub top: Option<usize>,
    /// From where to where, line and column, in the order they were chosen.
    pub chosen: Option<((usize, usize), (usize, usize))>,
    /// Nobody else shows what is typed.
    pub echo: bool,
    pub log: Option<Log>,
}
impl Screen {
    pub fn new(cols: usize, rows: usize, pal: &Palette) -> Screen {
        let mut term = Terminal::new(cols, rows, KEEP);
        term.colours = (pal.text.bytes(), super::view::paper(pal).bytes());
        Screen { term, wire: None, top: None, chosen: None, echo: false, log: None }
    }
    pub fn first(&self) -> usize {
        let low = self.term.first();
        self.top.map_or(low, |t| t.clamp(low - self.term.above(), low))
    }
    pub fn scroll(&mut self, by: isize) {
        let low = self.term.first();
        let to = self.first().saturating_add_signed(by).max(low - self.term.above());
        self.top = (to < low).then_some(to);
    }
    pub fn selected(&self) -> Option<String> {
        self.chosen.map(|(a, b)| self.term.text(a, b)).filter(|s| !s.is_empty())
    }
    /// Which cells of a line are chosen, both ends included.
    pub fn marked(&self, line: usize) -> Option<(usize, usize)> {
        let (a, b) = self.chosen.map(|(a, b)| (a.min(b), a.max(b)))?;
        (a.0..=b.0).contains(&line).then_some((if line == a.0 { a.1 } else { 0 }, if line == b.0 { b.1 } else { usize::MAX }))
    }
}
/// How many lines are kept to look back at.
const KEEP: usize = 10_000;

#[derive(Default)]
pub struct Folder {
    pub wire: Option<Files>,
    pub path: String,
    pub list: Vec<Entry>,
    pub chosen: BTreeSet<usize>,
    /// The one chosen last, from where Shift goes on.
    pub last: usize,
    pub scroll: f32,
    /// What is on its way: name, how much of it, of how much.
    pub going: Option<(String, u64, u64)>,
    pub todo: VecDeque<Cmd>,
    pub busy: Option<Cmd>,
    pub trouble: Option<String>,
    pub done: Option<PathBuf>,
}
pub enum Kind {
    Form(Box<Form>),
    Screen(Box<Screen>),
    Files(Box<Folder>),
}
pub struct Tab {
    pub id: u64,
    pub host: Host,
    pub kind: Kind,
    pub state: State,
}
impl Tab {
    pub fn title(&self) -> String {
        match &self.kind {
            Kind::Form(f) if f.saved.is_none() => smooth_core::i18n::tr("New connection").into(),
            Kind::Screen(s) if self.host.way == Way::Local && self.host.name.is_empty() && !s.term.title.is_empty() => s.term.title.clone(),
            _ => self.host.title(),
        }
    }
    /// Closing it would end something.
    pub fn live(&self) -> bool {
        !matches!(self.kind, Kind::Form(_)) && self.host.way != Way::Local && self.state == State::Open
    }
}

pub struct Model {
    pub pal: Palette,
    /// The size of the text in a terminal.
    pub size: f32,
    pub hosts: Hosts,
    pub shells: Vec<Host>,
    pub ports: Vec<(String, String)>,
    /// What PuTTY has and is not here yet.
    pub putty: Vec<Host>,
    pub tabs: Vec<Tab>,
    pub now: usize,
    pub side: bool,
    pub side_scroll: f32,
    pub form_scroll: f32,
    pub quick: TextBox,
    pub question: Option<Question>,
    /// Only a question, nothing else.
    pub asking: bool,
    /// Where the keyboard is. Nothing: in the content.
    pub focus: Option<Do>,
    /// Shown only once somebody uses the keyboard to get around.
    pub ring: bool,
    pub hot: Option<Do>,
    pub active: bool,
    /// Said for a moment at the bottom.
    pub note: Option<String>,
}
impl Model {
    pub fn new(pal: Palette) -> Model {
        Model {
            pal,
            size: 14.0,
            hosts: Hosts::default(),
            shells: vec![],
            ports: vec![],
            putty: vec![],
            tabs: vec![],
            now: 0,
            side: true,
            side_scroll: 0.0,
            form_scroll: 0.0,
            quick: TextBox::default(),
            question: None,
            asking: false,
            focus: None,
            ring: false,
            hot: None,
            active: true,
            note: None,
        }
    }
    pub fn tab(&self) -> Option<&Tab> {
        self.tabs.get(self.now)
    }
    pub fn form(&mut self) -> Option<&mut Form> {
        match &mut self.tabs.get_mut(self.now)?.kind {
            Kind::Form(f) => Some(f),
            _ => None,
        }
    }
    pub fn screen(&mut self) -> Option<&mut Screen> {
        match &mut self.tabs.get_mut(self.now)?.kind {
            Kind::Screen(s) => Some(s),
            _ => None,
        }
    }
    pub fn folder(&mut self) -> Option<&mut Folder> {
        match &mut self.tabs.get_mut(self.now)?.kind {
            Kind::Files(f) => Some(f),
            _ => None,
        }
    }
    pub fn field(&self) -> Option<Field> {
        match self.focus {
            Some(Do::Field(f)) => Some(f),
            _ => None,
        }
    }
    pub fn draft(&self, f: Field) -> Option<&TextBox> {
        match f {
            Field::Quick => Some(&self.quick),
            Field::Answer => self.question.as_ref()?.field.as_ref(),
            _ => match &self.tab()?.kind {
                Kind::Form(form) => form.drafts.get(&f),
                _ => None,
            },
        }
    }
    pub fn draft_mut(&mut self, f: Field) -> Option<&mut TextBox> {
        match f {
            Field::Quick => Some(&mut self.quick),
            Field::Answer => self.question.as_mut()?.field.as_mut(),
            _ => self.form()?.drafts.get_mut(&f),
        }
    }
    /// The keyboard goes to the program in the terminal.
    pub fn typing(&self) -> bool {
        self.question.is_none() && self.focus.is_none() && matches!(self.tab(), Some(Tab { kind: Kind::Screen(_), .. }))
    }
}

/// How a line of the terminal looked when it was painted, to see whether it has to be painted again.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub line: Line,
    pub marked: Option<(usize, usize)>,
    /// The caret: its column, and whether it is filled.
    pub caret: Option<(usize, bool, smooth_core::terminal::Caret)>,
}
impl Screen {
    pub fn rows(&self, active: bool) -> Vec<Row> {
        let first = self.first();
        let low = self.term.first();
        let (x, y) = self.term.place();
        (first..first + self.term.rows)
            .map(|n| Row { line: self.term.line(n).cloned().unwrap_or_default(), marked: self.marked(n), caret: (self.term.modes.caret && n == low + y).then_some((x, active, self.term.caret)) })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_form_becomes_a_connection() {
        let mut f = Form::new(&Host { host: "a.b".into(), port: 2222, tunnels: vec!["D1080".into()], ..Default::default() }, None);
        assert!(f.more);
        assert_eq!(f.read().unwrap().address(), "a.b:2222");
        f.drafts.get_mut(&Field::Port).unwrap().set("22");
        f.drafts.get_mut(&Field::Tunnels).unwrap().set("L80:x:80 , R1:y:2");
        let h = f.read().unwrap();
        assert_eq!((h.port, h.tunnels), (0, vec!["L80:x:80".to_string(), "R1:y:2".into()]));
        for (field, bad) in [(Field::Port, "x"), (Field::Tunnels, "nonsense"), (Field::Address, ""), (Field::Address, "-oProxyCommand=calc"), (Field::Jump, "a b")] {
            let mut f = Form::new(&h_ok(), None);
            f.drafts.get_mut(&field).unwrap().set(bad);
            assert!(f.read().is_none(), "{field:?} {bad}");
        }
        let mut f = Form::new(&Host { way: Way::Serial, ..Default::default() }, None);
        assert!(f.read().is_none());
        f.drafts.get_mut(&Field::Com).unwrap().set("com4");
        assert_eq!(f.read().unwrap().address(), "COM4 115200 8N1");
    }
    fn h_ok() -> Host {
        Host { host: "a.b".into(), ..Default::default() }
    }
    #[test]
    fn looking_back_stays_where_it_is() {
        let mut s = Screen::new(10, 3, &Palette::new(true, smooth_core::color::rgb(0x3366ff), 0.7));
        (0..20).for_each(|n| s.term.feed(format!("{n}\r\n").as_bytes()));
        assert_eq!((s.first(), s.top), (18, None));
        s.scroll(-4);
        assert_eq!(s.first(), 14);
        s.term.feed(b"more\r\n");
        assert_eq!(s.first(), 14);
        s.scroll(-400);
        assert_eq!(s.first(), 0);
        s.scroll(400);
        assert_eq!((s.first(), s.top), (19, None));
        s.chosen = Some(((3, 1), (2, 0)));
        assert_eq!((s.selected().as_deref(), s.marked(2), s.marked(3), s.marked(4)), (Some("2\n3"), Some((0, usize::MAX)), Some((0, 1)), None));
    }
}

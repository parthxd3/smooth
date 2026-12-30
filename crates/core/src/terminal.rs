//! The screen of a terminal: takes what a program or a distant computer writes, and knows what is to be seen.
//! It speaks what xterm speaks, as far as programs of today use it.
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ink {
    #[default]
    Plain,
    /// One of 256.
    Index(u8),
    Rgb([u8; 3]),
}
pub const BOLD: u8 = 1;
pub const DIM: u8 = 2;
pub const ITALIC: u8 = 4;
pub const UNDER: u8 = 8;
pub const SWAPPED: u8 = 16;
pub const HIDDEN: u8 = 32;
pub const STRUCK: u8 = 64;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pen {
    pub fg: Ink,
    pub bg: Ink,
    pub marks: u8,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub c: char,
    /// An accent on top of it, or 0.
    pub over: char,
    /// How many cells it takes: 1, 2, or 0 for the second half of the one before.
    pub w: u8,
    pub pen: Pen,
}
impl Cell {
    fn blank(bg: Ink) -> Cell {
        Cell { c: ' ', over: '\0', w: 1, pen: Pen { bg, ..Default::default() } }
    }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    pub cells: Vec<Cell>,
    /// The next line goes on where this one had no more room.
    pub on: bool,
}
impl Line {
    fn new(cols: usize, bg: Ink) -> Line {
        Line { cells: vec![Cell::blank(bg); cols], on: false }
    }
    fn text(&self, from: usize, to: usize) -> String {
        let to = to.min(self.cells.len());
        self.cells[from.min(to)..to].iter().filter(|c| c.w > 0).flat_map(|c| [c.c, c.over]).filter(|c| *c != '\0').collect()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mouse {
    #[default]
    Off,
    Press,
    Drag,
    Move,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Caret {
    #[default]
    Block,
    Under,
    Bar,
}
/// What the program has asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Modes {
    pub arrows: bool,
    pub paste: bool,
    pub mouse: Mouse,
    pub sgr: bool,
    pub focus: bool,
    pub caret: bool,
    pub wrap: bool,
    insert: bool,
    origin: bool,
    /// Enter also sends a line feed, and a line feed goes to the start.
    pub newline: bool,
}
impl Default for Modes {
    fn default() -> Self {
        Modes { arrows: false, paste: false, mouse: Mouse::Off, sgr: false, focus: false, caret: true, wrap: true, insert: false, origin: false, newline: false }
    }
}
#[derive(Clone, Copy, Debug, Default)]
struct Place {
    x: usize,
    y: usize,
    /// The last column is written; the next sign begins a new line.
    full: bool,
    pen: Pen,
    /// Which of the two sets of signs draws lines, and which one is in use.
    lines: [bool; 2],
    set: usize,
}
#[derive(Default)]
enum Reading {
    #[default]
    Text,
    Escape,
    /// After `ESC (` and the like.
    One(u8),
    Order(Vec<u8>),
    /// A title and other words, until they end.
    Words(Vec<u8>),
    /// What nobody here needs.
    Skip,
}
/// More than this of one order is nonsense.
const LONG: usize = 4096;

pub struct Terminal {
    pub cols: usize,
    pub rows: usize,
    now: Vec<Line>,
    /// The other screen, while a program such as an editor has one of its own.
    other: Option<(Vec<Line>, Place)>,
    past: VecDeque<Line>,
    /// Lines that were forgotten, so that a place keeps its number.
    gone: usize,
    keep: usize,
    at: Place,
    saved: Place,
    top: usize,
    bottom: usize,
    tabs: Vec<bool>,
    pub modes: Modes,
    pub caret: Caret,
    pub title: String,
    pub bell: bool,
    /// What the program wants to hear back.
    pub reply: Vec<u8>,
    /// Text and background, for programs that ask.
    pub colours: ([u8; 3], [u8; 3]),
    reading: Reading,
    /// The beginning of a sign whose rest is still to come.
    half: Vec<u8>,
    last: char,
}

impl Terminal {
    pub fn new(cols: usize, rows: usize, keep: usize) -> Terminal {
        let (cols, rows) = (cols.max(2), rows.max(1));
        Terminal {
            cols,
            rows,
            now: vec![Line::new(cols, Ink::Plain); rows],
            other: None,
            past: VecDeque::new(),
            gone: 0,
            keep,
            at: Place::default(),
            saved: Place::default(),
            top: 0,
            bottom: rows - 1,
            tabs: tabs(cols),
            modes: Modes::default(),
            caret: Caret::Block,
            title: String::new(),
            bell: false,
            reply: vec![],
            colours: ([230; 3], [20; 3]),
            reading: Reading::Text,
            half: vec![],
            last: ' ',
        }
    }
    /// Everything from the beginning, as if just opened. What was there stays in the past.
    pub fn reset(&mut self) {
        let (keep, colours) = (self.keep, self.colours);
        if self.other.is_some() {
            self.alternate(false);
        }
        let (past, gone) = (std::mem::take(&mut self.past), self.gone);
        *self = Terminal { past, gone, colours, reply: std::mem::take(&mut self.reply), ..Terminal::new(self.cols, self.rows, keep) };
    }
    /// Move the first `n` lines of the screen into the past.
    pub fn scroll_away(&mut self, n: usize) {
        if self.other.is_none() {
            for _ in 0..n.min(self.rows - 1) {
                let l = self.now.remove(0);
                self.past.push_back(l);
                self.now.push(Line::new(self.cols, Ink::Plain));
                self.at.y = self.at.y.saturating_sub(1);
            }
        }
    }
    pub fn clear_past(&mut self) {
        self.gone += self.past.len();
        self.past.clear();
    }
    /// A program with a screen of its own is running.
    pub fn full_screen(&self) -> bool {
        self.other.is_some()
    }
    /// Column and row of the caret.
    pub fn place(&self) -> (usize, usize) {
        (self.at.x.min(self.cols - 1), self.at.y)
    }
    /// How many lines lie above the screen.
    pub fn above(&self) -> usize {
        if self.other.is_some() {
            0
        } else {
            self.past.len()
        }
    }
    /// The number of the first line on the screen. Numbers stay the same when lines move up.
    pub fn first(&self) -> usize {
        self.gone + self.past.len()
    }
    pub fn line(&self, n: usize) -> Option<&Line> {
        let i = n.checked_sub(self.gone)?;
        self.past.get(i).or_else(|| self.now.get(i - self.past.len()))
    }
    /// The text between two places, both included, in reading order.
    pub fn text(&self, a: (usize, usize), b: (usize, usize)) -> String {
        let (a, mut b) = (a.min(b), a.max(b));
        let last = self.first() + self.rows - 1;
        if b.0 > last {
            b = (last, usize::MAX - 1);
        }
        let mut out = String::new();
        for n in a.0.max(self.gone)..=b.0 {
            let Some(l) = self.line(n) else { break };
            let part = l.text(if n == a.0 { a.1 } else { 0 }, if n == b.0 { b.1 + 1 } else { usize::MAX });
            if l.on && n < b.0 {
                // A wide sign that did not fit any more has left a gap.
                let gap = l.cells.last().is_some_and(|c| c.c == ' ' && c.w == 1) && self.line(n + 1).is_some_and(|l| l.cells.first().is_some_and(|c| c.w == 2));
                out += if gap { part.strip_suffix(' ').unwrap_or(&part) } else { &part };
            } else {
                out += part.trim_end();
                if n < b.0 {
                    out.push('\n');
                }
            }
        }
        out
    }
    /// From where to where the word at a place goes. Addresses and paths are one word.
    pub fn word(&self, n: usize, x: usize) -> (usize, usize) {
        let Some(l) = self.line(n) else { return (x, x) };
        let is = |i: usize| l.cells.get(i).is_some_and(|c| c.w == 0 || c.c.is_alphanumeric() || "_-./~:@%+#?&=$\\".contains(c.c));
        if !is(x) {
            return (x, x);
        }
        ((0..x).rev().take_while(|i| is(*i)).last().unwrap_or(x), (x..l.cells.len()).take_while(|i| is(*i)).last().unwrap_or(x))
    }

    pub fn resize(&mut self, cols: usize, rows: usize) {
        let (cols, rows) = (cols.max(2), rows.max(1));
        if (cols, rows) == (self.cols, self.rows) {
            return;
        }
        let main = self.other.is_none();
        let fit = |now: &mut Vec<Line>, y: usize| {
            for l in now.iter_mut() {
                l.cells.resize(cols, Cell::blank(Ink::Plain));
                // A sign that lost its second half is not a sign.
                if l.cells[cols - 1].w == 2 {
                    l.cells[cols - 1] = Cell::blank(Ink::Plain);
                }
            }
            // The line with the caret stays.
            let up = (y + 1).saturating_sub(rows);
            let past: Vec<Line> = now.drain(..up).collect();
            now.resize(rows, Line::new(cols, Ink::Plain));
            (past, up)
        };
        let (past, up) = fit(&mut self.now, self.at.y);
        self.at.y -= up;
        if main {
            past.into_iter().for_each(|l| self.remember(l));
        }
        if let Some((now, at)) = &mut self.other {
            let (past, up) = fit(now, at.y);
            at.y -= up;
            at.x = at.x.min(cols - 1);
            past.into_iter().for_each(|l| self.remember(l));
        }
        self.at.x = self.at.x.min(cols - 1);
        self.at.full = false;
        (self.saved.x, self.saved.y) = (self.saved.x.min(cols - 1), self.saved.y.min(rows - 1));
        (self.cols, self.rows, self.top, self.bottom) = (cols, rows, 0, rows - 1);
        self.tabs = tabs(cols);
    }
    fn remember(&mut self, mut l: Line) {
        // Empty ends are not worth keeping.
        if !l.on {
            let n = l.cells.iter().rposition(|c| *c != Cell::blank(Ink::Plain)).map_or(0, |i| i + 1);
            l.cells.truncate(n);
            l.cells.shrink_to_fit();
        }
        self.past.push_back(l);
        while self.past.len() > self.keep {
            self.past.pop_front();
            self.gone += 1;
        }
    }

    pub fn feed(&mut self, bytes: &[u8]) {
        for &b in bytes {
            match std::mem::take(&mut self.reading) {
                Reading::Text => self.byte(b),
                Reading::Escape => self.escape(b),
                Reading::One(what) => match what {
                    b'(' | b')' => self.at.lines[(what == b')') as usize] = b == b'0',
                    b'#' if b == b'8' => {
                        for l in &mut self.now {
                            l.cells.fill(Cell { c: 'E', ..Cell::blank(Ink::Plain) });
                        }
                    }
                    _ => {}
                },
                Reading::Order(mut v) => match b {
                    0x40..=0x7E => self.order(&v, b),
                    0x1B => self.reading = Reading::Escape,
                    0x18 | 0x1A => {}
                    // These count even in the middle of an order.
                    0..=0x1F => {
                        self.byte(b);
                        self.reading = Reading::Order(v);
                    }
                    _ => {
                        if v.len() < LONG {
                            v.push(b);
                        }
                        self.reading = Reading::Order(v);
                    }
                },
                Reading::Words(mut v) => match b {
                    7 => self.words(&v),
                    0x1B => {
                        self.words(&v);
                        self.reading = Reading::Escape;
                    }
                    0x18 | 0x1A => {}
                    _ => {
                        if v.len() < LONG {
                            v.push(b);
                        }
                        self.reading = Reading::Words(v);
                    }
                },
                Reading::Skip => match b {
                    0x1B => self.reading = Reading::Escape,
                    0x18 | 0x1A | 7 => {}
                    _ => self.reading = Reading::Skip,
                },
            }
        }
    }
    fn byte(&mut self, b: u8) {
        if !self.half.is_empty() {
            if b & 0xC0 == 0x80 {
                self.half.push(b);
                let want = match self.half[0] {
                    0xC2..=0xDF => 2,
                    0xE0..=0xEF => 3,
                    _ => 4,
                };
                if self.half.len() == want {
                    let v = std::mem::take(&mut self.half);
                    let c = std::str::from_utf8(&v).ok().and_then(|s| s.chars().next()).unwrap_or('\u{FFFD}');
                    self.write(c);
                }
                return;
            }
            self.half.clear();
            self.write('\u{FFFD}');
        }
        match b {
            0x1B => self.reading = Reading::Escape,
            7 => self.bell = true,
            8 => {
                self.at.x = self.at.x.min(self.cols - 1).saturating_sub(1);
                self.at.full = false;
            }
            9 => self.tab(1),
            10..=12 => {
                self.down();
                if self.modes.newline {
                    self.go_x(0);
                }
            }
            13 => self.go_x(0),
            14 => self.at.set = 1,
            15 => self.at.set = 0,
            0..=0x1F | 0x7F => {}
            0x20..=0x7E => {
                let c = if self.at.lines[self.at.set] { drawn(b) } else { b as char };
                self.write(c);
            }
            0xC2..=0xF4 => self.half.push(b),
            _ => self.write('\u{FFFD}'),
        }
    }
    fn write(&mut self, c: char) {
        let w = width(c);
        if w == 0 {
            // It belongs to the sign before.
            let x = if self.at.full { self.at.x } else { self.at.x.saturating_sub(1) };
            let l = &mut self.now[self.at.y].cells;
            let x = if l[x].w == 0 { x.saturating_sub(1) } else { x };
            if l[x].over == '\0' && !matches!(c, '\u{200B}'..='\u{200F}' | '\u{FEFF}') {
                l[x].over = c;
            }
            return;
        }
        if self.at.full || w == 2 && self.at.x + 1 >= self.cols {
            if self.modes.wrap {
                self.now[self.at.y].on = true;
                self.down();
                self.at.x = 0;
            }
            self.at.full = false;
        }
        if w == 2 && self.at.x + 1 >= self.cols {
            self.at.x = self.cols - 2;
        }
        let (x, pen, bg) = (self.at.x, self.at.pen, self.at.pen.bg);
        let l = &mut self.now[self.at.y].cells;
        if self.modes.insert {
            for _ in 0..w {
                l.pop();
                l.insert(x, Cell::blank(bg));
            }
        }
        // Whoever writes over one half takes the other away.
        if l[x].w == 0 && x > 0 {
            l[x - 1] = Cell::blank(l[x - 1].pen.bg);
        }
        let end = x + w;
        if end < l.len() && l[end].w == 0 {
            l[end] = Cell::blank(l[end].pen.bg);
        }
        l[x] = Cell { c, over: '\0', w: w as u8, pen };
        if w == 2 {
            l[x + 1] = Cell { c: ' ', over: '\0', w: 0, pen };
        }
        self.last = c;
        self.at.x += w;
        if self.at.x >= self.cols {
            self.at.x = self.cols - 1;
            self.at.full = true;
        }
    }
    fn go_x(&mut self, x: usize) {
        self.at.x = x.min(self.cols - 1);
        self.at.full = false;
    }
    /// A row as the program counts it.
    fn go_y(&mut self, y: usize) {
        self.at.y = if self.modes.origin { (self.top + y).min(self.bottom) } else { y.min(self.rows - 1) };
        self.at.full = false;
    }
    fn tab(&mut self, n: usize) {
        for _ in 0..n.min(self.cols) {
            let x = (self.at.x + 1..self.cols).find(|x| self.tabs[*x]).unwrap_or(self.cols - 1);
            self.go_x(x);
        }
    }
    fn down(&mut self) {
        self.at.full = false;
        if self.at.y == self.bottom {
            self.scroll(1);
        } else if self.at.y + 1 < self.rows {
            self.at.y += 1;
        }
    }
    fn up(&mut self) {
        self.at.full = false;
        if self.at.y == self.top {
            self.scroll_back(self.top, 1);
        } else {
            self.at.y = self.at.y.saturating_sub(1);
        }
    }
    /// The region moves up. What leaves at the very top is remembered.
    fn scroll(&mut self, n: usize) {
        for _ in 0..n.min(self.rows) {
            let l = std::mem::replace(&mut self.now[self.top], Line::new(self.cols, self.at.pen.bg));
            if self.top == 0 && self.other.is_none() {
                self.remember(l);
            }
            self.now[self.top..=self.bottom].rotate_left(1);
        }
    }
    fn scroll_back(&mut self, from: usize, n: usize) {
        for _ in 0..n.min(self.rows) {
            self.now[self.bottom] = Line::new(self.cols, self.at.pen.bg);
            self.now[from..=self.bottom].rotate_right(1);
        }
    }
    fn erase(&mut self, y: usize, from: usize, to: usize) {
        let bg = self.at.pen.bg;
        let l = &mut self.now[y];
        let (mut from, mut to) = (from.min(self.cols), to.min(self.cols));
        if from >= to {
            return;
        }
        if l.cells[from].w == 0 {
            from -= 1;
        }
        if to < self.cols && l.cells[to].w == 0 {
            to += 1;
        }
        l.cells[from..to].fill(Cell::blank(bg));
        if to == self.cols {
            l.on = false;
        }
    }
    fn alternate(&mut self, on: bool) {
        if on == self.other.is_some() {
            return;
        }
        match self.other.take() {
            None => {
                let new = vec![Line::new(self.cols, Ink::Plain); self.rows];
                self.other = Some((std::mem::replace(&mut self.now, new), self.at));
            }
            Some((now, at)) => (self.now, self.at) = (now, at),
        }
        (self.top, self.bottom) = (0, self.rows - 1);
        self.at.full = false;
    }
    fn escape(&mut self, b: u8) {
        match b {
            b'[' => self.reading = Reading::Order(vec![]),
            b']' => self.reading = Reading::Words(vec![]),
            b'P' | b'X' | b'^' | b'_' => self.reading = Reading::Skip,
            b'(' | b')' | b'*' | b'+' | b'#' | b'%' | b' ' => self.reading = Reading::One(b),
            b'7' => self.saved = self.at,
            b'8' => self.at = self.saved,
            b'D' => self.down(),
            b'E' => {
                self.down();
                self.go_x(0);
            }
            b'H' => self.tabs[self.at.x] = true,
            b'M' => self.up(),
            b'c' => self.reset(),
            0x1B => self.reading = Reading::Escape,
            _ => {}
        }
    }
    fn words(&mut self, v: &[u8]) {
        let s = String::from_utf8_lossy(v);
        let (n, rest) = s.split_once(';').unwrap_or((&s, ""));
        match (n, rest) {
            ("0" | "2", t) => self.title = t.chars().filter(|c| !c.is_control()).take(200).collect(),
            ("10" | "11", "?") => {
                let c = if n == "10" { self.colours.0 } else { self.colours.1 };
                let [r, g, b] = c.map(|v| v as u32 * 257);
                self.reply.extend(format!("\x1b]{n};rgb:{r:04x}/{g:04x}/{b:04x}\x1b\\").bytes());
            }
            _ => {}
        }
    }
    fn order(&mut self, v: &[u8], what: u8) {
        let s = std::str::from_utf8(v).unwrap_or("");
        let own = s.chars().next().filter(|c| "<=>?".contains(*c));
        let s = if own.is_some() { &s[1..] } else { s };
        let extra = s.trim_start_matches(|c: char| c.is_ascii_digit() || c == ';' || c == ':');
        let list = &s[..s.len() - extra.len()];
        let nums: Vec<Vec<Option<usize>>> = list.split(';').map(|g| g.split(':').map(|n| n.parse::<usize>().ok().map(|n| n.min(65535))).collect()).collect();
        let raw = |i: usize| nums.get(i).and_then(|g| g[0]);
        // Nothing and zero mean one, almost everywhere.
        let n = |i: usize| raw(i).unwrap_or(1).max(1);
        match (own, extra, what) {
            (Some('?'), "", b'h' | b'l') => nums.iter().filter_map(|g| g[0]).for_each(|m| self.mode(m, what == b'h')),
            (None, "", b'h' | b'l') => {
                let on = what == b'h';
                for m in nums.iter().filter_map(|g| g[0]) {
                    match m {
                        4 => self.modes.insert = on,
                        20 => self.modes.newline = on,
                        _ => {}
                    }
                }
            }
            (None, "", b'm') => self.paint(&nums),
            (None, "", b'A') => {
                let stop = if self.at.y >= self.top { self.top } else { 0 };
                self.at.y = self.at.y.saturating_sub(n(0)).max(stop);
                self.at.full = false;
            }
            (None, "", b'B' | b'e') => {
                let stop = if self.at.y <= self.bottom { self.bottom } else { self.rows - 1 };
                self.at.y = (self.at.y + n(0)).min(stop);
                self.at.full = false;
            }
            (None, "", b'C' | b'a') => self.go_x(self.at.x + n(0)),
            (None, "", b'D') => self.go_x(self.at.x.saturating_sub(n(0))),
            (None, "", b'E' | b'F') => {
                self.order(list.as_bytes(), if what == b'E' { b'B' } else { b'A' });
                self.go_x(0);
            }
            (None, "", b'G' | b'`') => self.go_x(n(0) - 1),
            (None, "", b'd') => self.go_y(n(0) - 1),
            (None, "", b'H' | b'f') => {
                self.go_y(n(0) - 1);
                self.go_x(n(1) - 1);
            }
            (None, "", b'I') => self.tab(n(0)),
            (None, "", b'Z') => {
                for _ in 0..n(0).min(self.cols) {
                    let x = (0..self.at.x).rev().find(|x| self.tabs[*x]).unwrap_or(0);
                    self.go_x(x);
                }
            }
            (None | Some('?'), "", b'J') => {
                let (x, y) = (self.at.x, self.at.y);
                match raw(0).unwrap_or(0) {
                    0 => {
                        self.erase(y, x, self.cols);
                        (y + 1..self.rows).for_each(|y| self.erase(y, 0, self.cols));
                    }
                    1 => {
                        (0..y).for_each(|y| self.erase(y, 0, self.cols));
                        self.erase(y, 0, x + 1);
                    }
                    2 => (0..self.rows).for_each(|y| self.erase(y, 0, self.cols)),
                    3 => self.clear_past(),
                    _ => {}
                }
            }
            (None | Some('?'), "", b'K') => match raw(0).unwrap_or(0) {
                0 => self.erase(self.at.y, self.at.x, self.cols),
                1 => self.erase(self.at.y, 0, self.at.x + 1),
                2 => self.erase(self.at.y, 0, self.cols),
                _ => {}
            },
            (None, "", b'L') if (self.top..=self.bottom).contains(&self.at.y) => {
                self.scroll_back(self.at.y, n(0));
                self.go_x(0);
            }
            (None, "", b'M') if (self.top..=self.bottom).contains(&self.at.y) => {
                for _ in 0..n(0).min(self.rows) {
                    self.now[self.at.y] = Line::new(self.cols, self.at.pen.bg);
                    self.now[self.at.y..=self.bottom].rotate_left(1);
                }
                self.go_x(0);
            }
            (None, "", b'P') | (None, "", b'@') => {
                let (x, bg, k) = (self.at.x, self.at.pen.bg, n(0).min(self.cols - self.at.x));
                let l = &mut self.now[self.at.y].cells;
                if what == b'P' {
                    l.drain(x..x + k);
                    l.resize(self.cols, Cell::blank(bg));
                } else {
                    l.splice(x..x, std::iter::repeat_n(Cell::blank(bg), k));
                    l.truncate(self.cols);
                }
                mend(l);
                self.at.full = false;
            }
            (None, "", b'X') => self.erase(self.at.y, self.at.x, self.at.x + n(0)),
            (None, "", b'S') => self.scroll(n(0)),
            (None, "", b'T') if nums.len() < 2 => self.scroll_back(self.top, n(0)),
            (None, "", b'b') => {
                let c = self.last;
                (0..n(0).min(self.cols * self.rows)).for_each(|_| self.write(c));
            }
            (None, "", b'g') => match raw(0).unwrap_or(0) {
                0 => self.tabs[self.at.x] = false,
                3 => self.tabs.fill(false),
                _ => {}
            },
            (None, "", b'r') => {
                let (a, b) = (n(0) - 1, raw(1).filter(|n| *n > 0).unwrap_or(self.rows).min(self.rows) - 1);
                if a < b {
                    (self.top, self.bottom) = (a, b);
                    self.go_y(0);
                    self.go_x(0);
                }
            }
            (None, "", b's') => self.saved = self.at,
            (None, "", b'u') => self.at = self.saved,
            (None, "", b'c') => self.reply.extend(b"\x1b[?62;22c"),
            (Some('>'), "", b'c') => self.reply.extend(b"\x1b[>1;10;0c"),
            (None, "", b'n') => match raw(0) {
                Some(5) => self.reply.extend(b"\x1b[0n"),
                Some(6) => {
                    let y = if self.modes.origin { self.at.y.saturating_sub(self.top) } else { self.at.y };
                    self.reply.extend(format!("\x1b[{};{}R", y + 1, self.place().0 + 1).bytes());
                }
                _ => {}
            },
            (None, " ", b'q') => {
                self.caret = match raw(0).unwrap_or(0) {
                    3 | 4 => Caret::Under,
                    5 | 6 => Caret::Bar,
                    _ => Caret::Block,
                }
            }
            (None, "!", b'p') => {
                self.modes = Modes::default();
                (self.top, self.bottom, self.at.pen) = (0, self.rows - 1, Pen::default());
            }
            _ => {}
        }
    }
    fn mode(&mut self, m: usize, on: bool) {
        match m {
            1 => self.modes.arrows = on,
            6 => {
                self.modes.origin = on;
                self.go_y(0);
                self.go_x(0);
            }
            7 => self.modes.wrap = on,
            25 => self.modes.caret = on,
            9 | 1000 | 1002 | 1003 => {
                self.modes.mouse = match (on, m) {
                    (false, _) => Mouse::Off,
                    (_, 1002) => Mouse::Drag,
                    (_, 1003) => Mouse::Move,
                    _ => Mouse::Press,
                }
            }
            1004 => self.modes.focus = on,
            1006 => self.modes.sgr = on,
            47 | 1047 => self.alternate(on),
            1048 if on => self.saved = self.at,
            1048 => self.at = self.saved,
            1049 => self.alternate(on),
            2004 => self.modes.paste = on,
            _ => {}
        }
    }
    fn paint(&mut self, nums: &[Vec<Option<usize>>]) {
        let mut i = 0;
        while i < nums.len() {
            let g = &nums[i];
            let p = &mut self.at.pen;
            let mark = |p: &mut Pen, bits: u8, on: bool| if on { p.marks |= bits } else { p.marks &= !bits };
            let v = g[0].unwrap_or(0);
            match v {
                0 => *p = Pen::default(),
                1 => mark(p, BOLD, true),
                2 => mark(p, DIM, true),
                3 => mark(p, ITALIC, true),
                4 => mark(p, UNDER, g.get(1) != Some(&Some(0))),
                7 => mark(p, SWAPPED, true),
                8 => mark(p, HIDDEN, true),
                9 => mark(p, STRUCK, true),
                21 => mark(p, UNDER, true),
                22 => mark(p, BOLD | DIM, false),
                23 => mark(p, ITALIC, false),
                24 => mark(p, UNDER, false),
                27 => mark(p, SWAPPED, false),
                28 => mark(p, HIDDEN, false),
                29 => mark(p, STRUCK, false),
                30..=37 => p.fg = Ink::Index(v as u8 - 30),
                39 => p.fg = Ink::Plain,
                40..=47 => p.bg = Ink::Index(v as u8 - 40),
                49 => p.bg = Ink::Plain,
                90..=97 => p.fg = Ink::Index(v as u8 - 82),
                100..=107 => p.bg = Ink::Index(v as u8 - 92),
                38 | 48 | 58 => {
                    // Either all in one, with colons, or one after the other.
                    let (list, used): (Vec<usize>, bool) =
                        if g.len() > 1 { (g[1..].iter().flatten().copied().collect(), false) } else { (nums[i + 1..].iter().map(|g| g[0].unwrap_or(0)).take(4).collect(), true) };
                    let byte = |n: usize| n.min(255) as u8;
                    let (ink, n) = match list[..] {
                        [5, c, ..] => (Some(Ink::Index(byte(c))), 2),
                        [2, .., r, g, b] if list.len() >= 4 => (Some(Ink::Rgb([r, g, b].map(byte))), 4),
                        _ => (None, 0),
                    };
                    if let Some(ink) = ink {
                        match v {
                            38 => p.fg = ink,
                            48 => p.bg = ink,
                            _ => {}
                        }
                    }
                    if used {
                        i += n;
                    }
                }
                _ => {}
            }
            i += 1;
        }
    }
    /// What pasted text becomes. Orders hidden in it are taken out, whatever the program has asked for.
    pub fn paste(&self, s: &str) -> Vec<u8> {
        let s: String = s.replace("\r\n", "\r").replace('\n', "\r").chars().filter(|c| !c.is_control() || matches!(c, '\r' | '\t')).collect();
        if self.modes.paste {
            format!("\x1b[200~{s}\x1b[201~").into_bytes()
        } else {
            s.into_bytes()
        }
    }
    /// What a program that wants the mouse is told. `button`: 0 left, 1 middle, 2 right, 3 none, 64 and 65 the wheel.
    pub fn mouse(&self, button: u8, what: Push, at: (usize, usize), m: Mods) -> Option<Vec<u8>> {
        let want = match (self.modes.mouse, what) {
            (Mouse::Off, _) => false,
            (Mouse::Press, Push::Move) => false,
            (Mouse::Drag, Push::Move) => button != 3,
            _ => true,
        };
        if !want {
            return None;
        }
        let mut b = button + if what == Push::Move { 32 } else { 0 } + if m.shift { 4 } else { 0 } + if m.alt { 8 } else { 0 } + if m.ctrl { 16 } else { 0 };
        let (x, y) = (at.0 + 1, at.1 + 1);
        if self.modes.sgr {
            return Some(format!("\x1b[<{b};{x};{y}{}", if what == Push::Up { 'm' } else { 'M' }).into_bytes());
        }
        if what == Push::Up {
            b = b & !3 | 3;
        }
        (x < 224 && y < 224).then(|| vec![0x1B, b'[', b'M', b + 32, x as u8 + 32, y as u8 + 32])
    }
}
fn tabs(cols: usize) -> Vec<bool> {
    (0..cols).map(|x| x % 8 == 0 && x > 0).collect()
}
/// Halves without the other half are taken away.
fn mend(l: &mut [Cell]) {
    for x in 0..l.len() {
        let bad = match l[x].w {
            2 => l.get(x + 1).is_none_or(|c| c.w != 0),
            0 => x == 0 || l[x - 1].w != 2,
            _ => false,
        };
        if bad {
            l[x] = Cell::blank(l[x].pen.bg);
        }
    }
}
/// The set of signs for lines and boxes.
fn drawn(b: u8) -> char {
    match b {
        b'`' => '◆',
        b'a' => '▒',
        b'f' => '°',
        b'g' => '±',
        b'j' => '┘',
        b'k' => '┐',
        b'l' => '┌',
        b'm' => '└',
        b'n' => '┼',
        b'o' => '⎺',
        b'p' => '⎻',
        b'q' => '─',
        b'r' => '⎼',
        b's' => '⎽',
        b't' => '├',
        b'u' => '┤',
        b'v' => '┴',
        b'w' => '┬',
        b'x' => '│',
        b'y' => '≤',
        b'z' => '≥',
        b'{' => 'π',
        b'|' => '≠',
        b'}' => '£',
        b'~' => '·',
        _ => b as char,
    }
}
/// How many cells a sign takes.
pub fn width(c: char) -> usize {
    let n = c as u32;
    match n {
        0..=0x2FF => (n != 0xAD) as usize,
        0x300..=0x36F | 0x483..=0x489 | 0x591..=0x5BD | 0x610..=0x61A | 0x64B..=0x65F | 0x6D6..=0x6DC | 0x93C | 0x941..=0x948 | 0x94D | 0xE31 | 0xE34..=0xE3A | 0xE47..=0xE4E => 0,
        0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x200B..=0x200F | 0x2060..=0x2064 | 0x20D0..=0x20FF | 0xFE00..=0xFE0F | 0xFE20..=0xFE2F | 0xFEFF | 0xE0100..=0xE01EF | 0x1F3FB..=0x1F3FF => 0,
        0x1100..=0x115F | 0x2E80..=0x303E | 0x3041..=0x33FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xA000..=0xA4CF | 0xA960..=0xA97F | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF => 2,
        0xFE30..=0xFE6F | 0xFF00..=0xFF60 | 0xFFE0..=0xFFE6 | 0x1F300..=0x1F64F | 0x1F680..=0x1F6FF | 0x1F900..=0x1F9FF | 0x1FA70..=0x1FAFF | 0x20000..=0x3FFFD => 2,
        0x231A | 0x231B | 0x23E9..=0x23EC | 0x23F0 | 0x23F3 | 0x25FD | 0x25FE | 0x2614 | 0x2615 | 0x26A1 | 0x26AA | 0x26AB | 0x26BD | 0x26BE | 0x26C4 | 0x26D4 | 0x2705 | 0x270A | 0x270B => 2,
        0x2728 | 0x274C | 0x274E | 0x2753..=0x2755 | 0x2757 | 0x2795..=0x2797 | 0x27B0 | 0x2B1B | 0x2B1C | 0x2B50 | 0x2B55 | 0x1F004 | 0x1F0CF | 0x1F18E | 0x1F191..=0x1F19A => 2,
        _ => 1,
    }
}

/// Takes the orders out of what a program writes, so that a file with it can be read by people.
#[derive(Default)]
pub struct Plain {
    state: u8,
}
impl Plain {
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<u8> {
        let mut out = vec![];
        for b in bytes {
            self.state = match (self.state, *b) {
                (_, 0x1B) => 1,
                (0, 0x20..=0x7E | b'\n' | b'\t' | 0x80..) => {
                    out.push(*b);
                    0
                }
                (0, _) => 0,
                // `ESC [` until a letter, `ESC ]` and the like until a bell or `ESC \`, `ESC (` and one more.
                (1, b'[') => 2,
                (1, b']' | b'P' | b'X' | b'^' | b'_') => 3,
                (1, 0x20..=0x2F) => 1,
                (1, _) => 0,
                (2, 0x40..=0x7E) => 0,
                (3, 7) => 0,
                (s, _) => s,
            };
        }
        out
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Push {
    Down,
    Up,
    Move,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    Right,
    Left,
    Home,
    End,
    Insert,
    Delete,
    PageUp,
    PageDown,
    Enter,
    Tab,
    Back,
    Escape,
    F(u8),
}
/// What a key sends. `back`: what the backspace key sends, which is 127 almost everywhere.
pub fn key(k: Key, m: Mods, modes: &Modes, back: u8) -> Vec<u8> {
    let n = 1 + m.shift as u8 + 2 * m.alt as u8 + 4 * m.ctrl as u8;
    let letter = |l: char, app: bool| match n {
        1 if app => format!("\x1bO{l}"),
        1 => format!("\x1b[{l}"),
        _ => format!("\x1b[1;{n}{l}"),
    };
    let number = |v: u8| if n == 1 { format!("\x1b[{v}~") } else { format!("\x1b[{v};{n}~") };
    let plain = |s: &str| if m.alt { format!("\x1b{s}") } else { s.to_string() };
    match k {
        Key::Up => letter('A', modes.arrows),
        Key::Down => letter('B', modes.arrows),
        Key::Right => letter('C', modes.arrows),
        Key::Left => letter('D', modes.arrows),
        Key::Home => letter('H', modes.arrows),
        Key::End => letter('F', modes.arrows),
        Key::Insert => number(2),
        Key::Delete => number(3),
        Key::PageUp => number(5),
        Key::PageDown => number(6),
        Key::Enter => plain(if modes.newline { "\r\n" } else { "\r" }),
        Key::Tab if m.shift => "\x1b[Z".into(),
        Key::Tab => plain("\t"),
        Key::Back => plain(if m.ctrl { "\x08" } else { std::str::from_utf8(std::slice::from_ref(&back)).unwrap_or("\x7f") }),
        Key::Escape => plain("\x1b"),
        Key::F(f @ 1..=4) => letter((b'P' + f - 1) as char, true),
        Key::F(f) => number(match f {
            5 => 15,
            6..=10 => f + 11,
            _ => f + 12,
        }),
    }
    .into_bytes()
}

/// What a colour of the 256 looks like. The first sixteen are chosen so that they can be read on dark and on light.
pub fn colour(n: u8, dark: bool) -> [u8; 3] {
    const DARK: [u32; 16] = [0x3B4048, 0xF7768E, 0x8CCF7E, 0xE5C76B, 0x7AA2F7, 0xC58FFF, 0x6CCFE0, 0xC8CCD4, 0x6B7280, 0xFF8FA3, 0xA6E39A, 0xF5DA8B, 0x9ABDFF, 0xD7B0FF, 0x8FE3F0, 0xFFFFFF];
    const LIGHT: [u32; 16] = [0x24292E, 0xC4263B, 0x1F7A3A, 0x8A6200, 0x1F5FCC, 0x8033B8, 0x0F7285, 0x5C6370, 0x4B5158, 0xD9334A, 0x2A9148, 0xA57400, 0x2F74E8, 0x9A4AD6, 0x15879C, 0x1A1D21];
    let split = |v: u32| [(v >> 16) as u8, (v >> 8) as u8, v as u8];
    match n {
        0..=15 => split(if dark { DARK } else { LIGHT }[n as usize]),
        16..=231 => {
            let n = n - 16;
            [n / 36, n / 6 % 6, n % 6].map(|v| if v == 0 { 0 } else { 55 + v * 40 })
        }
        _ => [8 + (n - 232) * 10; 3],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn t(cols: usize, rows: usize, s: &str) -> Terminal {
        let mut t = Terminal::new(cols, rows, 100);
        t.feed(s.as_bytes());
        t
    }
    #[test]
    fn a_file_gets_only_the_text() {
        let mut p = Plain::default();
        let mut out = p.feed("\x1b]0;title\x07a\x1b[1;3".as_bytes());
        out.extend(p.feed("1mbć\x1b[0m\x1b(B\r\n\x1b]8;;x\x1b\\c\x08\td".as_bytes()));
        assert_eq!(String::from_utf8(out).unwrap(), "abć\nc\td");
    }
    fn screen(t: &Terminal) -> Vec<String> {
        t.now.iter().map(|l| l.text(0, usize::MAX).trim_end().to_string()).collect()
    }

    #[test]
    fn text_goes_where_it_should() {
        assert_eq!(screen(&t(5, 3, "ab\r\ncd\te\u{8}f")), ["ab", "cd fe", ""]);
        // A full line waits with the new one until there is something for it.
        let a = t(5, 3, "12345");
        assert_eq!(a.place(), (4, 0));
        assert_eq!(screen(&t(5, 3, "1234567")), ["12345", "67", ""]);
        assert_eq!(screen(&t(5, 3, "12345\r\n6")), ["12345", "6", ""]);
        assert_eq!(screen(&t(5, 2, "\x1b[?7l1234567")), ["12347", ""]);
        assert_eq!(screen(&t(5, 2, "\x1b(0lqk\x1b(B lq")), ["┌─┐ l", "q"]);
    }
    #[test]
    fn lines_that_leave_are_remembered() {
        let mut a = t(4, 2, "1\r\n2\r\n3\r\n4");
        assert_eq!((screen(&a), a.above(), a.first()), (vec!["3".to_string(), "4".into()], 2, 2));
        assert_eq!(a.text((0, 0), (3, 3)), "1\n2\n3\n4");
        // A line that was too long is still one line.
        assert_eq!(t(4, 2, "abcdefgh\r\nij").text((0, 0), (9, 3)).trim_end(), "abcdefgh\nij");
        a.keep = 3;
        a.feed(b"\r\n5\r\n6\r\n7");
        assert_eq!((a.above(), a.first()), (3, 5));
        assert_eq!(a.text((0, 0), (4, 0)), "3\n4\n5");
        // An editor leaves everything as it was.
        a.feed(b"\x1b[?1049h\x1b[2Jvim\r\n\r\n\r\n\r\n");
        assert!(a.full_screen() && a.above() == 0);
        a.feed(b"\x1b[?1049l");
        assert_eq!((screen(&a), a.above()), (vec!["6".to_string(), "7".into()], 3));
    }
    #[test]
    fn regions_scroll_on_their_own() {
        let mut a = t(3, 5, "a\r\nb\r\nc\r\nd\r\ne\x1b[2;4r\x1b[4;1H\n");
        assert_eq!((screen(&a), a.above()), (["a", "c", "d", "", "e"].map(String::from).to_vec(), 0));
        a.feed(b"\x1b[2;1H\x1bMx");
        assert_eq!(screen(&a), ["a", "x", "c", "d", "e"]);
        a.feed(b"\x1b[2;1H\x1b[Ly\x1b[3;1H\x1b[M");
        assert_eq!(screen(&a), ["a", "y", "c", "", "e"]);
        // Outside of it nothing moves.
        a.feed(b"\x1b[5;1H\n\x1b[L");
        assert_eq!(screen(&a), ["a", "y", "c", "", "e"]);
    }
    #[test]
    fn signs_can_be_taken_away_and_put_between() {
        assert_eq!(screen(&t(6, 1, "abcdef\x1b[3G\x1b[2P")), ["abef"]);
        assert_eq!(screen(&t(6, 1, "abcdef\x1b[3G\x1b[2@")), ["ab  cd"]);
        assert_eq!(screen(&t(6, 1, "abcdef\x1b[3G\x1b[2X")), ["ab  ef"]);
        assert_eq!(screen(&t(6, 1, "abcdef\x1b[3G\x1b[K")), ["ab"]);
        assert_eq!(screen(&t(6, 1, "abcdef\x1b[3G\x1b[1K")), ["   def"]);
        assert_eq!(screen(&t(6, 1, "abc\x1b[1G\x1b[4hx\x1b[4ly")), ["xybc"]);
        assert_eq!(screen(&t(6, 1, "a\x1b[3b")), ["aaaa"]);
        assert_eq!(screen(&t(4, 3, "1\r\n2\r\n3\x1b[2;1H\x1b[J")), ["1", "", ""]);
    }
    #[test]
    fn wide_signs_take_two_cells() {
        let a = t(5, 2, "日本語");
        assert_eq!(screen(&a), ["日本", "語"]);
        assert_eq!(a.text((0, 0), (1, 4)), "日本語");
        // Half a sign is none.
        assert_eq!(screen(&t(5, 1, "日本\x1b[2Gx")), [" x本"]);
        assert_eq!(screen(&t(5, 1, "日本\x1b[1Gx")), ["x 本"]);
        assert_eq!(screen(&t(5, 1, "日本\x1b[2G\x1b[P")), [" 本"]);
        assert_eq!(screen(&t(5, 1, "e\u{301}x")), ["e\u{301}x"]);
        assert_eq!([width('a'), width('界'), width('🙂'), width('\u{301}'), width('─')], [1, 2, 2, 0, 1]);
    }
    #[test]
    fn colours_are_read_in_every_way_there_is() {
        let pen = |s: &str| t(9, 1, &format!("\x1b[{s}mx")).now[0].cells[0].pen;
        assert_eq!(pen("1;31;44"), Pen { fg: Ink::Index(1), bg: Ink::Index(4), marks: BOLD });
        assert_eq!(pen("38;5;200;4"), Pen { fg: Ink::Index(200), bg: Ink::Plain, marks: UNDER });
        assert_eq!(pen("48;2;1;2;3;3").bg, Ink::Rgb([1, 2, 3]));
        assert_eq!(pen("48;2;1;2;3;3").marks, ITALIC);
        assert_eq!(pen("38:2::1:2:3").fg, Ink::Rgb([1, 2, 3]));
        assert_eq!(pen("38:2:1:2:3").fg, Ink::Rgb([1, 2, 3]));
        assert_eq!(pen("38:5:9;7"), Pen { fg: Ink::Index(9), bg: Ink::Plain, marks: SWAPPED });
        assert_eq!(pen("97;105;4:0"), Pen { fg: Ink::Index(15), bg: Ink::Index(13), marks: 0 });
        assert_eq!(pen("1;2;22;31;"), Pen::default());
        assert_eq!((colour(196, true), colour(255, true), colour(16, false)), ([255, 0, 0], [238; 3], [0; 3]));
    }
    #[test]
    fn questions_are_answered() {
        let r = |s: &str| String::from_utf8(t(9, 4, s).reply).unwrap();
        assert_eq!(r("ab\r\nc\x1b[6n"), "\x1b[2;2R");
        assert_eq!(r("\x1b[c\x1b[5n"), "\x1b[?62;22c\x1b[0n");
        assert_eq!(r("\x1b]11;?\x07"), "\x1b]11;rgb:1414/1414/1414\x1b\\");
        let a = t(9, 1, "\x1b]0;user@host: ~\x07x\x07\x1b]2;b\x1b\\y");
        assert_eq!((a.title.as_str(), a.bell, screen(&a)), ("b", true, vec!["xy".to_string()]));
        assert_eq!(t(9, 1, "\x1b[6 q").caret, Caret::Bar);
    }
    #[test]
    fn nonsense_does_no_harm() {
        // Every sequence cut off everywhere, and bytes at random.
        let s = "a\x1b[38;2;1;2;3mb\x1b]0;t\x07日\x1b[?1049h\x1b[5;2r\x1b(0q\x1bP1$r\x1b\\";
        for n in 0..s.len() {
            let mut a = Terminal::new(3, 2, 5);
            a.feed(&s.as_bytes()[..n]);
            a.feed(b"\x1b\\ok");
        }
        let mut seed = 7u32;
        let mut a = Terminal::new(7, 4, 9);
        for n in 0..200_000u32 {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let b = (seed >> 24) as u8;
            // Orders are rare in noise, so they are helped along.
            a.feed(if n % 5 == 0 { b"\x1b[" } else { std::slice::from_ref(&b) });
            if n % 997 == 0 {
                a.resize(2 + (seed >> 8) as usize % 12, 1 + (seed >> 12) as usize % 9);
            }
            assert!(a.now.len() == a.rows && a.now.iter().all(|l| l.cells.len() == a.cols) && a.at.y < a.rows && a.at.x < a.cols);
        }
        assert_eq!(screen(&t(4, 1, "\x1b[99999999999;1Hx\x1b[1;99999999999Hy")), ["x  y"]);
    }
    #[test]
    fn the_size_can_change() {
        let mut a = t(4, 4, "1\r\n2\r\n3\r\n4");
        a.resize(6, 2);
        assert_eq!((screen(&a), a.above(), a.place()), (vec!["3".to_string(), "4".into()], 2, (1, 1)));
        a.resize(6, 4);
        a.feed(b"567890");
        assert_eq!(screen(&a), ["3", "456789", "0", ""]);
        // Also behind an editor.
        a.feed(b"\x1b[?1049h");
        a.resize(3, 2);
        a.feed(b"\x1b[?1049l");
        assert_eq!(screen(&a).len(), 2);
    }
    #[test]
    fn keys_and_the_mouse_are_told_as_asked() {
        let mut a = Terminal::new(80, 24, 0);
        let none = Mods::default();
        let ctrl = Mods { ctrl: true, ..none };
        let k = |a: &Terminal, k, m| String::from_utf8(key(k, m, &a.modes, 127)).unwrap();
        assert_eq!([k(&a, Key::Up, none), k(&a, Key::Right, ctrl), k(&a, Key::F(1), none), k(&a, Key::F(5), none), k(&a, Key::F(12), none)], ["\x1b[A", "\x1b[1;5C", "\x1bOP", "\x1b[15~", "\x1b[24~"]);
        assert_eq!(
            [k(&a, Key::Delete, none), k(&a, Key::Back, none), k(&a, Key::Enter, Mods { alt: true, ..none }), k(&a, Key::Tab, Mods { shift: true, ..none })],
            ["\x1b[3~", "\x7f", "\x1b\r", "\x1b[Z"]
        );
        assert_eq!(a.mouse(0, Push::Down, (1, 2), none), None);
        a.feed(b"\x1b[?1h\x1b[?1000h\x1b[?1006h\x1b[?2004h");
        assert_eq!(k(&a, Key::Up, none), "\x1bOA");
        assert_eq!(a.mouse(0, Push::Up, (1, 2), ctrl).unwrap(), b"\x1b[<16;2;3m");
        assert_eq!(a.mouse(0, Push::Move, (1, 2), none), None);
        // Nothing that is pasted can end the pasting, or give orders.
        assert_eq!(a.paste("a\r\nb\x1b[201~\x03c\n"), b"\x1b[200~a\rb[201~c\r\x1b[201~");
        a.feed(b"\x1b[?1006l\x1b[?2004l");
        assert_eq!(a.mouse(2, Push::Down, (0, 0), none).unwrap(), [27, 91, 77, 34, 33, 33]);
        assert_eq!(a.paste("a\nb"), b"a\rb");
    }
    #[test]
    fn a_double_click_takes_a_whole_path() {
        let a = t(40, 1, "cp /etc/hosts root@10.0.0.1:~ (now)");
        assert_eq!(a.word(0, 6), (3, 12));
        assert_eq!(a.text((0, 14), (0, a.word(0, 20).1)), "root@10.0.0.1:~");
        assert_eq!((a.word(0, 2), a.word(0, 31)), ((2, 2), (31, 33)));
    }
}

//! What the whiteboard looks like. Nothing here changes anything.
use crate::ui::{g, Role, Ui};
use smooth_compose::painter::Shared;
use smooth_compose::{Align, Bitmap, Dash, Painter, TextStyle};
use smooth_core::board::*;
use smooth_core::color::{rgb, Color, Palette};
use smooth_core::edit::TextBox;
use smooth_core::i18n::{decimal_comma, percent, tr};
use smooth_core::sums::{Read, Sum};
use smooth_core::{rect, Rect};
use std::rc::Rc;

const UNDO: char = '\u{E7A7}';
const REDO: char = '\u{E7A6}';
const SAVE: char = '\u{E74E}';
const LARGE: char = '\u{E740}';
const SMALL: char = '\u{E73F}';
const FARTHER: char = '\u{E71F}';
const CLOSER: char = '\u{E8A3}';
const RULERS: char = '\u{EB3C}';
const DOUBLE: char = '\u{F407}';
const SUMS: char = '\u{E8EF}';
const READ: char = '\u{E929}';
const MEND: char = '\u{E70F}';
const STEPS: char = '\u{E8FD}';

/// Between the panels and the edge of the window.
const EDGE: f32 = 12.0;
const PAD: f32 = 5.0;
const TALL: f32 = 34.0;
/// The space between two groups, with a line in it.
const APART: f32 = 13.0;

/// Something that can be done with a button.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Do {
    Tool(Tool),
    Ink(u8),
    Width(u8),
    Style(Style),
    Fill,
    Neat,
    Steady,
    Maths,
    Paper,
    Ground,
    Undo,
    Redo,
    Copy,
    Save,
    Clear,
    Full,
    Leave,
    Zoom(i32),
    /// Show everything there is.
    Whole,
    Turn(isize),
    New,
    Double,
    /// Over all others, or under them.
    Raise(bool),
    /// Make typed text of what is written by hand.
    Read,
    /// Put right what was read in a line.
    Mend,
    /// Show how one gets to an answer, or hide it again.
    Steps,
    /// Copy, and take away.
    Cut,
    Remove,
}

/// Text that is being written.
pub struct Edit {
    pub at: P,
    pub t: TextBox,
    pub ink: u8,
    pub width: f32,
    /// Whether it lies on a card.
    pub card: bool,
    /// The text on the board this one takes the place of.
    pub old: Option<usize>,
    /// It is no text for the board, but what this line says.
    pub mend: Option<u64>,
}
impl Edit {
    pub fn size(&self) -> f32 {
        text_size(self.width)
    }
}

pub struct Model {
    pub pal: Palette,
    pub opt: Options,
    pub book: Book,
    /// What is being drawn at the moment.
    pub live: Option<Item>,
    pub chosen: Vec<usize>,
    /// The frame that is pulled up around things to choose them, on the board.
    pub band: Option<Rect>,
    /// Where the eraser is, on the screen.
    pub rub: Option<P>,
    /// Where the laser was, on the board, and how fresh that is, from 0 to 1.
    pub laser: Vec<(P, f32)>,
    /// Where it points now.
    pub point: Option<P>,
    pub edit: Option<Edit>,
    pub hot: Option<Do>,
    pub focus: Option<Do>,
    pub note: Option<String>,
    /// The picture of the screen that is drawn on instead of a board, and whether it is a dark one.
    pub back: Option<(Rc<Bitmap>, bool)>,
    pub full: bool,
    /// Whether numbers are written with a comma here.
    pub comma: bool,
    /// What was read on the page, and the answers, when it looked like `looked`.
    pub reads: Vec<Read>,
    pub sums: Vec<Sum>,
    pub looked: usize,
}
impl Model {
    pub fn new(pal: Palette, opt: Options, book: Book) -> Model {
        Model {
            pal,
            opt,
            book,
            live: None,
            chosen: vec![],
            band: None,
            rub: None,
            laser: vec![],
            point: None,
            edit: None,
            hot: None,
            focus: None,
            note: None,
            back: None,
            full: false,
            comma: decimal_comma(),
            reads: vec![],
            sums: vec![],
            looked: 0,
        }
    }
    pub fn dark(&self) -> bool {
        self.back.as_ref().map_or(self.opt.ground.dark(), |b| b.1)
    }
    /// Whether that is what is chosen now; nothing for what only happens once.
    fn on(&self, d: Do) -> Option<bool> {
        let o = &self.opt;
        Some(match d {
            Do::Tool(t) => o.tool == t,
            Do::Ink(n) => o.ink == n,
            Do::Width(n) => o.width == n,
            Do::Style(s) => o.style == s,
            Do::Fill => o.fill,
            Do::Neat => o.neat,
            Do::Steady => o.steady,
            Do::Maths => o.maths,
            Do::Full => self.full,
            _ => return None,
        })
    }
    /// Whether it would do anything now.
    pub fn able(&self, d: Do) -> bool {
        let p = self.book.page();
        match d {
            Do::Undo => p.can_undo(),
            Do::Redo => p.can_redo(),
            Do::Clear | Do::Whole => !p.things.is_empty(),
            Do::Copy | Do::Save => self.back.is_some() || !p.things.is_empty(),
            Do::Turn(by) => self.book.now.checked_add_signed(by).is_some_and(|n| n < self.book.pages.len()),
            Do::New => !p.things.is_empty(),
            Do::Double | Do::Remove | Do::Raise(_) | Do::Cut => !self.chosen.is_empty(),
            Do::Read => self.chosen.iter().filter_map(|i| p.things.get(*i)).any(|t| matches!(t.item.shape, Shape::Pen(_))),
            Do::Mend => self.line().is_some(),
            Do::Steps => self.answer().is_some(),
            _ => true,
        }
    }
    fn role(&self, d: Do) -> Role {
        match (d, self.on(d)) {
            (Do::Tool(_) | Do::Ink(_) | Do::Width(_) | Do::Style(_), Some(on)) => Role::Radio(on),
            (_, Some(on)) => Role::Toggle(on),
            _ => Role::Button,
        }
    }
    fn label(&self, d: Do) -> String {
        let with = |s: &str, k: &str| format!("{s}  ·  {k}");
        let p = self.book.page();
        match d {
            Do::Tool(t) => with(tool_name(t), &t.key().to_string()),
            Do::Ink(n) => with(ink_name(n, self.dark()), &(n + 1).to_string()),
            Do::Width(n) => format!("{} {}", tr("Thickness"), n + 1),
            Do::Style(s) => style_name(s).into(),
            Do::Fill => tr("Fill shapes").into(),
            Do::Neat => tr("Neat shapes").into(),
            Do::Steady => tr("Steady hand").into(),
            Do::Maths => tr("Solve maths").into(),
            Do::Paper => format!("{}: {}", tr("Paper"), paper_name(self.opt.paper)),
            Do::Ground => format!("{}: {}", tr("Board"), ground_name(self.opt.ground)),
            Do::Undo => with(tr("Undo"), "Ctrl + Z"),
            Do::Redo => with(tr("Redo"), "Ctrl + Y"),
            Do::Copy => with(tr("Copy as a picture"), "Ctrl + C"),
            Do::Save => with(tr("Save as a picture"), "Ctrl + S"),
            Do::Clear => tr("Clear the page").into(),
            Do::Full => with(tr("Full screen"), "F11"),
            Do::Leave => with(tr("Close"), "Esc"),
            Do::Zoom(by) => with(if by < 0 { tr("Zoom out") } else { tr("Zoom in") }, if by < 0 { "Ctrl + −" } else { "Ctrl + +" }),
            Do::Whole => with(tr("Show everything"), "Ctrl + 0"),
            Do::Turn(by) => with(if by < 0 { tr("Previous page") } else { tr("Next page") }, if by < 0 { "PgUp" } else { "PgDn" }),
            Do::New => with(tr("New page"), "Ctrl + N"),
            Do::Double => with(tr("Duplicate"), "Ctrl + D"),
            Do::Raise(true) => tr("Bring to the front").into(),
            Do::Raise(false) => tr("Send to the back").into(),
            Do::Read => tr("Turn handwriting into text").into(),
            Do::Mend => tr("Correct what was read").into(),
            Do::Steps if self.answer().is_some_and(|(i, _)| matches!(&p.things[i].item.shape, Shape::Text { text, .. } if text.contains('\n'))) => tr("Hide the steps").into(),
            Do::Steps => tr("Show the steps").into(),
            Do::Cut => with(tr("Cut"), "Ctrl + X"),
            Do::Remove => with(tr("Delete"), "Del"),
        }
    }
    /// The line that was read and is chosen: by its answer, or by its strokes.
    pub fn line(&self) -> Option<&Read> {
        let p = self.book.page();
        if self.chosen.is_empty() || p.mark_of() != self.looked {
            return None;
        }
        let these = || self.chosen.iter().filter_map(|i| p.things.get(*i));
        if let Some(of) = these().find_map(|t| t.item.of) {
            return self.reads.iter().find(|r| r.of == of);
        }
        let within = |r: &Read| these().all(|t| matches!(t.item.shape, Shape::Pen(_) | Shape::Line(..) | Shape::Ellipse(..)) && grow(r.r, 4.0).contains(t.b.cx(), t.b.cy()));
        self.reads.iter().find(|r| within(r))
    }
    /// The answer that is chosen, or whose line is, if there is a way to it: which of the things, and what it is made of.
    pub fn answer(&self) -> Option<(usize, &Sum)> {
        let p = self.book.page();
        if p.mark_of() != self.looked {
            return None;
        }
        let of = self.chosen.iter().filter_map(|i| p.things.get(*i)).find_map(|t| t.item.of).or_else(|| Some(self.line()?.of))?;
        let s = self.sums.iter().find(|s| s.of == of && s.steps.is_some())?;
        Some((p.things.iter().position(|t| t.item.of == Some(of) && matches!(t.item.shape, Shape::Text { .. }))?, s))
    }
    /// Where the chosen things are, on the screen.
    pub fn frame(&self) -> Option<Rect> {
        let p = self.book.page();
        let all = self.chosen.iter().filter_map(|i| p.things.get(*i)).map(|t| t.b).reduce(join)?;
        Some(grow(p.on_screen(all), 6.0))
    }
    /// Whether what is chosen has to keep the form it has.
    pub fn stiff(&self) -> bool {
        let p = self.book.page();
        self.chosen.iter().filter_map(|i| p.things.get(*i)).any(|t| t.item.stiff())
    }
    /// Where the frame can be pulled: which edge or corner, and its place on the screen.
    pub fn grips(&self) -> Vec<((i8, i8), Rect)> {
        let Some(f) = self.frame().filter(|f| f.w.max(f.h) > 36.0 && self.edit.is_none()) else { return vec![] };
        let stiff = self.stiff();
        let may = |g: &(i8, i8)| match g {
            (0, 0) => false,
            (0, _) => !stiff && f.w > 72.0,
            (_, 0) => !stiff && f.h > 72.0,
            _ => true,
        };
        let all = [(0, -1), (0, 1), (-1, 0), (1, 0), (-1, -1), (1, -1), (-1, 1), (1, 1)];
        all.into_iter().filter(may).map(|g| (g, rect(f.cx() + g.0 as f32 * f.w / 2.0, f.cy() + g.1 as f32 * f.h / 2.0, 0.0, 0.0))).map(|(g, r)| (g, grow(r, 5.0))).collect()
    }
}

pub fn tool_name(t: Tool) -> &'static str {
    match t {
        Tool::Select => tr("Select"),
        Tool::Hand => tr("Move the board"),
        Tool::Pen => tr("Pen"),
        Tool::Marker => tr("Highlighter"),
        Tool::Eraser => tr("Eraser"),
        Tool::Line => tr("Line"),
        Tool::Arrow => tr("Arrow"),
        Tool::Box => tr("Rectangle"),
        Tool::Ellipse => tr("Ellipse"),
        Tool::Triangle => tr("Triangle"),
        Tool::Diamond => tr("Diamond"),
        Tool::Text => tr("Text"),
        Tool::Note => tr("Sticky note"),
        Tool::Laser => tr("Laser pointer"),
    }
}
pub fn style_name(s: Style) -> &'static str {
    match s {
        Style::Solid => tr("Solid line"),
        Style::Dashed => tr("Dashed line"),
        Style::Dotted => tr("Dotted line"),
        Style::Glow => tr("Glowing line"),
    }
}
pub fn paper_name(p: Paper) -> &'static str {
    match p {
        Paper::Blank => tr("Blank"),
        Paper::Dots => tr("Dots"),
        Paper::Grid => tr("Grid"),
        Paper::Lines => tr("Lines"),
        Paper::Axes => tr("Axes"),
        Paper::Staves => tr("Music lines"),
    }
}
pub fn ground_name(g: Ground) -> &'static str {
    match g {
        Ground::White => tr("White"),
        Ground::Black => tr("Black"),
        Ground::Green => tr("Green"),
    }
}
pub fn ink_name(n: u8, dark: bool) -> &'static str {
    match n {
        0 if dark => tr("White"),
        0 => tr("Black"),
        1 => tr("Red"),
        2 => tr("Orange"),
        3 => tr("Yellow"),
        4 => tr("Green"),
        5 => tr("Blue"),
        6 => tr("Violet"),
        _ => tr("Pink"),
    }
}

/// The sign of a tool; shapes stand for themselves.
pub fn tool_icon(p: &Painter, t: Tool, r: Rect, col: Color) {
    let q = r.center(15.0, 15.0);
    let glyph = match t {
        Tool::Select => '\u{E8B0}',
        Tool::Hand => '\u{E7C2}',
        Tool::Pen => '\u{E76D}',
        Tool::Marker => '\u{E7E6}',
        Tool::Eraser => '\u{E75C}',
        Tool::Text => g::TEXT,
        Tool::Line => return p.lines(&[(q.x + 1.0, q.bottom() - 1.0), (q.right() - 1.0, q.y + 1.0)], 1.5, col),
        Tool::Arrow => {
            let (a, b) = ((q.x + 1.0, q.bottom() - 1.0), (q.right() - 1.0, q.y + 1.0));
            p.lines(&[a, b], 1.5, col);
            return p.lines(&[(b.0 - 7.0, b.1), b, (b.0, b.1 + 7.0)], 1.5, col);
        }
        Tool::Box => return p.stroke(q.inset(0.0, 1.5), 2.5, 1.4, col),
        Tool::Ellipse => return p.ellipse(q.inset(0.8, 0.8), Some(1.4), col),
        Tool::Triangle | Tool::Diamond => {
            let (a, b) = ((q.x + 0.5, q.y + 1.0), (q.right() - 0.5, q.bottom() - 1.0));
            let s = if t == Tool::Triangle { Shape::Triangle(a, b) } else { Shape::Diamond(a, b) };
            return p.corners(&edges(&s).unwrap_or_default(), Some(1.4), col);
        }
        Tool::Note => {
            // A card with one corner turned up.
            let (x, y, r, b, c) = (q.x + 0.5, q.y + 0.5, q.right() - 0.5, q.bottom() - 0.5, 5.0);
            p.corners(&[(x, y), (r, y), (r, b - c), (r - c, b), (x, b)], Some(1.4), col);
            return p.lines(&[(r, b - c), (r - c, b - c), (r - c, b)], 1.4, col);
        }
        Tool::Laser => {
            p.lines(&[(q.x + 1.0, q.bottom() - 1.0), (q.x + 6.5, q.bottom() - 6.5)], 1.5, col);
            let (x, y) = (q.right() - 5.0, q.y + 5.0);
            p.circle(x, y, 2.4, col);
            for (a, b) in [(0.0, -5.0), (5.0, 0.0), (3.6, -3.6), (-3.6, -3.6), (3.6, 3.6)] {
                p.lines(&[(x + a * 0.85, y + b * 0.85), (x + a * 1.05, y + b * 1.05)], 1.4, col);
            }
            return;
        }
    };
    p.icon(glyph, r, 16.0, col);
}
/// A line of that thickness, as a sign for it.
pub fn width_icon(p: &Painter, n: u8, r: Rect, col: Color) {
    let s = 3.0 + n as f32 * 3.0;
    p.circle(r.cx(), r.cy(), s / 2.0, col);
}
pub fn ink_icon(p: &Painter, c: &Palette, col: Color, on: bool, r: Rect) {
    p.circle(r.cx(), r.cy(), 8.5, col);
    // Black would be lost on a dark panel, and white on a light one.
    p.ellipse(r.center(17.0, 17.0), Some(1.0), c.text.alpha(0.28));
    if on {
        p.ellipse(r.center(24.0, 24.0), Some(1.8), c.accent);
    }
}

/// A short line in that style.
pub fn style_icon(p: &Painter, s: Style, r: Rect, col: Color) {
    let (a, b) = ((r.cx() - 8.0, r.cy()), (r.cx() + 8.0, r.cy()));
    if s == Style::Glow {
        for (w, a_) in [(11.0, 0.14), (7.5, 0.24)] {
            p.lines(&[a, b], w, col.alpha(a_));
        }
    }
    p.dashed(dash(s), || p.lines(&[a, b], 2.0, col));
}
fn dash(s: Style) -> Dash {
    match s {
        Style::Solid | Style::Glow => Dash::None,
        Style::Dashed => Dash::Long,
        Style::Dotted => Dash::Dots,
    }
}
pub fn paper_icon(p: &Painter, n: Paper, r: Rect, col: Color) {
    let b = r.center(14.0, 14.0);
    p.stroke(b, 2.5, 1.2, col);
    let at = [4.6, 9.4];
    match n {
        Paper::Blank => {}
        Paper::Dots => at.iter().for_each(|x| at.iter().for_each(|y| p.circle(b.x + x, b.y + y, 1.0, col))),
        Paper::Grid => at.iter().for_each(|d| {
            p.block(rect(b.x + d - 0.5, b.y + 1.0, 1.0, 12.0), col);
            p.block(rect(b.x + 1.0, b.y + d - 0.5, 12.0, 1.0), col);
        }),
        Paper::Lines => at.iter().for_each(|d| p.block(rect(b.x + 1.0, b.y + d - 0.5, 12.0, 1.0), col)),
        Paper::Axes => {
            p.block(rect(b.x + 4.0, b.y + 1.0, 1.4, 12.0), col);
            p.block(rect(b.x + 1.0, b.y + 8.6, 12.0, 1.4), col);
        }
        Paper::Staves => (0..4).for_each(|i| p.block(rect(b.x + 1.0, b.y + 3.6 + i as f32 * 2.0, 12.0, 0.8), col)),
    }
}

pub struct Spot {
    pub r: Rect,
    pub act: Do,
    pub label: String,
    pub role: Role,
}
/// Where the panels and the buttons are.
#[derive(Default)]
pub struct Plan {
    pub panels: Vec<Rect>,
    pub spots: Vec<Spot>,
    lines: Vec<Rect>,
    words: Vec<(Rect, String)>,
}
impl Plan {
    pub fn spot(&self, x: f32, y: f32) -> Option<&Spot> {
        self.spots.iter().rev().find(|s| s.r.contains(x, y))
    }
    pub fn covers(&self, x: f32, y: f32) -> bool {
        self.panels.iter().any(|p| p.contains(x, y))
    }
}

enum Part {
    Button(Do, f32),
    Word(String, f32),
    Gap,
}
fn wide(v: &[Part]) -> f32 {
    2.0 * PAD + v.iter().map(|p| if let Part::Button(_, w) | Part::Word(_, w) = p { *w } else { APART }).sum::<f32>()
}
fn lay(m: &Model, pl: &mut Plan, x: f32, y: f32, rows: &[&[Part]]) -> Rect {
    let w = rows.iter().map(|r| wide(r)).fold(0.0, f32::max);
    let panel = rect(x, y, w, 2.0 * PAD + rows.len() as f32 * TALL);
    for (n, row) in rows.iter().enumerate() {
        let mut a = rect(x + (w - wide(row)) / 2.0 + PAD, y + PAD + n as f32 * TALL, wide(row), TALL);
        for p in *row {
            match p {
                Part::Button(d, w) => {
                    let r = a.cut_left(*w);
                    pl.spots.push(Spot { r, act: *d, label: m.label(*d), role: m.role(*d) });
                }
                Part::Word(s, w) => pl.words.push((a.cut_left(*w), s.clone())),
                Part::Gap => {
                    let r = a.cut_left(APART);
                    pl.lines.push(rect(r.cx() - 0.5, r.y + 7.0, 1.0, r.h - 14.0));
                }
            }
        }
    }
    pl.panels.push(panel);
    panel
}

pub fn plan(m: &Model, w: f32, h: f32) -> Plan {
    let mut pl = Plan::default();
    let b = |d: Do| Part::Button(d, 34.0);
    let screen = m.back.is_some();
    // Below: what one draws with, in as many rows as it takes.
    let tools = |shapes: bool| {
        let here = move |t: &Tool| (t.closed() || matches!(t, Tool::Line | Tool::Arrow)) == shapes && (!screen || *t != Tool::Hand);
        Tool::ALL.into_iter().filter(here).map(|t| Part::Button(Do::Tool(t), 34.0)).collect::<Vec<Part>>()
    };
    let inks = (0..INKS).map(|n| Part::Button(Do::Ink(n), 28.0)).collect();
    let widths = (0..WIDTHS.len() as u8).map(|n| Part::Button(Do::Width(n), 28.0)).collect();
    let styles = Style::ALL.into_iter().map(|s| Part::Button(Do::Style(s), 30.0)).collect();
    let mut rows: Vec<Vec<Part>> = vec![];
    for mut group in [tools(false), tools(true), inks, widths, styles] {
        match rows.last_mut().filter(|r| wide(r) + APART + wide(&group) - 2.0 * PAD <= w - 2.0 * EDGE) {
            Some(r) => {
                r.push(Part::Gap);
                r.append(&mut group);
            }
            None => rows.push(group),
        }
    }
    let rows: Vec<&[Part]> = rows.iter().map(|r| r.as_slice()).collect();
    let across = rows.iter().map(|r| wide(r)).fold(0.0, f32::max);
    lay(m, &mut pl, ((w - across) / 2.0).round(), h - EDGE - rows.len() as f32 * TALL - 2.0 * PAD, &rows);
    // Above on the right: what one does with it.
    let mut acts = vec![b(Do::Undo), b(Do::Redo), Part::Gap, b(Do::Fill), b(Do::Neat), b(Do::Steady), b(Do::Maths)];
    if !screen {
        acts.extend([b(Do::Paper), b(Do::Ground)]);
    }
    acts.extend([Part::Gap, b(Do::Copy), b(Do::Save), b(Do::Clear), Part::Gap]);
    acts.push(b(if screen { Do::Leave } else { Do::Full }));
    let mut y = EDGE;
    if !screen {
        // Above on the left: the pages, and how near they are.
        let book = &m.book;
        let pages = [
            b(Do::Turn(-1)),
            Part::Word(format!("{} / {}", book.now + 1, book.pages.len()), 48.0),
            b(Do::Turn(1)),
            b(Do::New),
            Part::Gap,
            b(Do::Zoom(-1)),
            Part::Button(Do::Whole, 50.0),
            b(Do::Zoom(1)),
        ];
        let left = lay(m, &mut pl, EDGE, y, &[&pages]);
        if left.right() + EDGE + wide(&acts) + EDGE > w {
            y = left.bottom() + 8.0;
        }
    }
    lay(m, &mut pl, (w - EDGE - wide(&acts)).max(0.0), y, &[&acts]);
    // Next to what is chosen: what can be done with that.
    if let Some(f) = m.frame().filter(|_| m.edit.is_none()) {
        let row = [b(Do::Read), b(Do::Mend), b(Do::Steps), Part::Gap, b(Do::Double), b(Do::Raise(true)), b(Do::Raise(false)), Part::Gap, b(Do::Remove)];
        let (tw, th) = (wide(&row), TALL + 2.0 * PAD);
        let over = f.y - th - 12.0;
        let ty = if over > y + th + 8.0 { over } else { f.bottom() + 12.0 };
        lay(m, &mut pl, (f.cx() - tw / 2.0).clamp(0.0, (w - tw).max(0.0)), ty.clamp(0.0, (h - 2.0 * th - EDGE).max(0.0)), &[&row]);
    }
    pl
}

/// Where the name of the button under the pointer is shown.
pub fn tip(sh: &Shared, s: &Spot, w: f32, h: f32) -> Rect {
    let tw = sh.measure(&s.label, 12.0, 400, None).0.ceil() + 20.0;
    let y = if s.r.cy() > h / 2.0 { s.r.y - 40.0 } else { s.r.bottom() + 12.0 };
    rect((s.r.cx() - tw / 2.0).clamp(4.0, (w - tw - 4.0).max(4.0)), y, tw, 28.0)
}

fn center(p: &Painter, s: &str, r: Rect, size: f32, weight: u16, col: Color) {
    p.text(s, r, Ui::style(size, weight, col, Align::Center));
}

fn chrome(p: &mut Painter, m: &Model, pl: &Plan) {
    let c = &m.pal;
    let body = if c.dark { c.solid.mix(Color::WHITE, 0.04) } else { c.solid.mix(Color::WHITE, 0.55) };
    for r in &pl.panels {
        for (by, a) in [(3.0, 0.035), (2.0, 0.045), (1.0, 0.06)] {
            p.fill(grow(*r, by).offset(0.0, 1.0), 15.0 + by, Color::BLACK.alpha(a));
        }
        p.fill(*r, 14.0, body);
        p.stroke(*r, 14.0, 1.0, c.line);
    }
    pl.lines.iter().for_each(|r| p.block(*r, c.line));
    for (r, s) in &pl.words {
        center(p, s, *r, 12.5, 600, c.text);
    }
    for s in &pl.spots {
        let (r, d) = (s.r, s.act);
        let (able, on) = (m.able(d), m.on(d) == Some(true));
        let q = r.inset(1.0, 1.5);
        let swatch = matches!(d, Do::Ink(_));
        if on && !swatch {
            p.fill(q, 10.0, c.accent);
        } else if m.hot == Some(d) && able {
            p.fill(q, 10.0, c.track);
        }
        if m.focus == Some(d) {
            p.stroke(r.inset(-0.5, 0.5), 10.5, 1.8, if on && !swatch { c.text } else { c.accent });
        }
        let col = if on {
            c.on_accent
        } else if able {
            c.text.alpha(0.86)
        } else {
            c.text.alpha(0.26)
        };
        let glyph = match d {
            Do::Tool(t) => {
                tool_icon(p, t, r, col);
                continue;
            }
            Do::Ink(n) => {
                ink_icon(p, c, ink(n, m.dark()), on, r);
                continue;
            }
            Do::Width(n) => {
                width_icon(p, n, r, col);
                continue;
            }
            Do::Fill => {
                let b = r.center(15.0, 12.0);
                p.stroke(b, 2.5, 1.4, col);
                p.fill(b.inset(3.2, 3.2), 1.0, col);
                continue;
            }
            Do::Steady => {
                let y = r.cy();
                p.strokes(&[&[(r.cx() - 8.0, y + 3.0), (r.cx() - 4.0, y - 6.0), (r.cx() + 1.0, y + 7.0), (r.cx() + 5.0, y - 4.0), (r.cx() + 8.0, y)]], 1.6, col);
                continue;
            }
            Do::Paper => {
                paper_icon(p, m.opt.paper, r, col);
                continue;
            }
            Do::Style(s) => {
                style_icon(p, s, r, col);
                continue;
            }
            Do::Raise(up) => {
                let (a, b) = (rect(r.cx() - 7.5, r.cy() - 7.5, 9.5, 9.5), rect(r.cx() - 2.0, r.cy() - 2.0, 9.5, 9.5));
                p.stroke(if up { a } else { b }, 2.0, 1.3, col.alpha(col.a * 0.6));
                p.fill(if up { b } else { a }, 2.0, col);
                continue;
            }
            Do::Ground => {
                let b = r.center(16.0, 13.0);
                p.fill(b, 3.0, m.opt.ground.color());
                p.stroke(b, 3.0, 1.2, col);
                continue;
            }
            Do::Whole => {
                center(p, &percent((m.book.page().zoom() * 100.0).round()), r, 12.0, 600, col);
                continue;
            }
            Do::Neat => RULERS,
            Do::Maths => SUMS,
            Do::Undo => UNDO,
            Do::Redo => REDO,
            Do::Copy | Do::Cut => g::COPY,
            Do::Read => READ,
            Do::Mend => MEND,
            Do::Steps => STEPS,
            Do::Save => SAVE,
            Do::Clear | Do::Remove => g::DELETE,
            Do::Full if m.full => SMALL,
            Do::Full => LARGE,
            Do::Leave => g::CLOSE,
            Do::Zoom(by) if by < 0 => FARTHER,
            Do::Zoom(_) => CLOSER,
            Do::Turn(by) if by < 0 => g::LEFT,
            Do::Turn(_) => g::RIGHT,
            Do::New => g::ADD,
            Do::Double => DOUBLE,
        };
        p.icon(glyph, r, 15.0, col);
    }
}

/// The parts of a line that come near `clip`, with enough on both sides that the bends are the same.
fn runs(v: &[P], clip: Rect, width: f32) -> Vec<&[P]> {
    let near = grow(clip, width / 2.0 + 2.0);
    let mut out: Vec<(usize, usize)> = vec![];
    for i in 0..v.len().max(2) - 1 {
        if meet(between(v[i], v[(i + 1).min(v.len() - 1)]), near) {
            let (a, b) = (i.saturating_sub(3), (i + 5).min(v.len()));
            match out.last_mut() {
                Some(l) if l.1 >= a => l.1 = b,
                _ => out.push((a, b)),
            }
        }
    }
    out.into_iter().map(|(a, b)| &v[a..b]).collect()
}

/// The points of a line on the screen, without those that lie on each other from afar.
fn seen(pg: &Page, v: &[P]) -> Vec<P> {
    let mut out: Vec<P> = Vec::with_capacity(v.len());
    for (n, q) in v.iter().map(|q| pg.to_screen(*q)).enumerate() {
        if n + 1 == v.len() || out.last().is_none_or(|l| (q.0 - l.0).abs() + (q.1 - l.1).abs() > 1.5) {
            out.push(q);
        }
    }
    out
}
/// The line of a shape, without anything in it.
fn outline(p: &Painter, pg: &Page, i: &Item, (w, col): (f32, Color), clip: Rect) {
    let z = pg.zoom();
    let at = |q: P| pg.to_screen(q);
    let d = dash(i.style);
    match &i.shape {
        Shape::Pen(v) | Shape::Marker(v) => {
            let v = seen(pg, v);
            // Pieces begin where the whole line begins, so then all of it is drawn.
            let some = if d == Dash::None { runs(&v, clip, w) } else { vec![&v[..]] };
            p.dashed(d, || p.strokes(&some, w, col));
        }
        Shape::Line(a, b) => p.dashed(d, || p.lines(&[at(*a), at(*b)], w, col)),
        Shape::Arrow(a, b) => {
            let [h, k] = head(*a, *b, i.width);
            p.dashed(d, || p.lines(&[at(*a), at(*b)], w, col));
            p.lines(&[at(h), at(*b), at(k)], w, col);
        }
        Shape::Box(a, b) => {
            let r = between(at(*a), at(*b));
            p.dashed(d, || p.stroke(grow(r, w / 2.0), 3.0 * z + w / 2.0, w, col));
        }
        Shape::Ellipse(a, b) => p.dashed(d, || p.ellipse(between(at(*a), at(*b)), Some(w), col)),
        Shape::Triangle(..) | Shape::Diamond(..) => {
            let c: Vec<P> = edges(&i.shape).unwrap_or_default().into_iter().map(at).collect();
            p.dashed(d, || p.corners(&c, Some(w), col));
        }
        Shape::Text { .. } | Shape::Graph { .. } => {}
    }
}
fn item(p: &Painter, pg: &Page, i: &Item, m: &Model, clip: Rect) {
    let (z, dark) = (pg.zoom(), m.dark());
    let col = ink(i.ink, dark);
    let w = (i.thick() * z).max(0.7);
    let at = |q: P| pg.to_screen(q);
    if i.fill {
        let inside = col.alpha(0.3);
        match &i.shape {
            Shape::Box(a, b) => p.fill(between(at(*a), at(*b)), 3.0 * z, inside),
            Shape::Ellipse(a, b) => p.ellipse(between(at(*a), at(*b)), None, inside),
            s => {
                if let Some(c) = edges(s) {
                    p.corners(&c.into_iter().map(at).collect::<Vec<P>>(), None, inside);
                }
            }
        }
    }
    match &i.shape {
        Shape::Marker(_) => outline(p, pg, i, (w, col.alpha(SHEER)), clip),
        Shape::Text { at: q, text, size } => {
            if i.fill {
                note(p, pg.on_screen(i.bounds()), i.ink, z);
            }
            words(p, text, at(*q), text_size(i.width) * z, size.1 * z, if i.fill { ink(0, false) } else { col });
        }
        Shape::Graph { .. } => graph(p, pg.on_screen(i.bounds()), i, m),
        _ if i.style == Style::Glow => {
            let far = 2.0 * i.halo() * z;
            for (k, a) in [(0.94, 0.06), (0.68, 0.08), (0.42, 0.13), (0.2, 0.24)] {
                outline(p, pg, i, (w + far * k, col.alpha(a)), clip);
            }
            outline(p, pg, i, (w, col), clip);
            // The tube itself is nearly white.
            outline(p, pg, i, ((w * 0.42).max(0.6), col.mix(Color::WHITE, if dark { 0.82 } else { 0.6 })), clip);
        }
        _ => outline(p, pg, i, (w, col), clip),
    }
}
/// The card of a note.
fn note(p: &Painter, r: Rect, n: u8, z: f32) {
    for (by, a) in [(4.0, 0.03), (2.5, 0.05), (1.0, 0.08)] {
        p.fill(grow(r, (by - 1.0) * z).offset(0.0, 1.5 * z), 5.0 * z, Color::BLACK.alpha(a));
    }
    p.fill(r, 4.0 * z, card(n));
}
fn figure(v: f32, places: usize, comma: bool) -> String {
    let s = format!("{v:.places$}").replace('-', "−");
    let s = if comma { s.replace('.', ",") } else { s };
    if s.chars().all(|c| matches!(c, '−' | '0' | '.' | ',')) {
        "0".into()
    } else {
        s
    }
}
/// The picture of a formula, on a card of its own.
fn graph(p: &Painter, r: Rect, i: &Item, m: &Model) {
    let Shape::Graph { size, x, y, lines, marks, name, .. } = &i.shape else { return };
    let dark = m.dark();
    // As large as the card is, whatever that is on the screen.
    let k = r.w / size.0 * (size.0.min(size.1 / 0.72) / 300.0);
    let (line, col) = (ink(0, dark), ink(i.ink, dark));
    let paper = if m.back.is_some() {
        if dark {
            rgb(0x1c1f24)
        } else {
            Color::WHITE
        }
    } else {
        m.opt.ground.color().mix(line, 0.035)
    };
    p.fill(r, 10.0 * k, paper);
    p.stroke(r, 10.0 * k, (1.0 * k).max(0.6), line.alpha(0.2));
    let mut a = r.inset(12.0 * k, 10.0 * k);
    let top = a.cut_top(20.0 * k);
    p.text(&smooth_core::maths::written(name), top, Ui::style(13.0 * k, 600, col, Align::Left));
    a.cut_top(4.0 * k);
    let px = |v: f32| a.x + (v - x.0) / (x.1 - x.0) * a.w;
    let py = |v: f32| a.bottom() - (v - y.0) / (y.1 - y.0) * a.h;
    let (across, down) = (ticks(x.0, x.1, 6.0), ticks(y.0, y.1, 5.0));
    let thin = (0.9 * k).max(0.5);
    p.blocks(across.0.iter().map(|v| rect(px(*v) - thin / 2.0, a.y, thin, a.h)), line.alpha(0.09));
    p.blocks(down.0.iter().map(|v| rect(a.x, py(*v) - thin / 2.0, a.w, thin)), line.alpha(0.09));
    // The axes, or the edges, if they are not in it.
    let (ax, ay) = (px(0f32.clamp(x.0, x.1)), py(0f32.clamp(y.0, y.1)));
    p.blocks([rect(ax - thin, a.y, 2.0 * thin, a.h), rect(a.x, ay - thin, a.w, 2.0 * thin)].into_iter(), line.alpha(0.42));
    let small = Ui::style(9.5 * k, 400, line.alpha(0.62), Align::Center);
    if r.w > 90.0 {
        let zero = |v: f32| v.abs() < 1e-6;
        let under = if ay + 14.0 * k > a.bottom() { ay - 13.0 * k } else { ay + 1.0 * k };
        for v in across.0.iter().filter(|v| !zero(**v)) {
            let q = rect((px(*v) - 16.0 * k).clamp(a.x - 6.0 * k, a.right() - 26.0 * k), under, 32.0 * k, 12.0 * k);
            p.text(&figure(*v, across.1, m.comma), q, small);
        }
        for v in down.0.iter().filter(|v| !zero(**v)) {
            let left = ax - 30.0 * k < a.x;
            let q = rect(if left { ax + 4.0 * k } else { ax - 34.0 * k }, py(*v) - 6.0 * k, 30.0 * k, 12.0 * k);
            p.text(&figure(*v, down.1, m.comma), q, TextStyle { align: if left { Align::Left } else { Align::Right }, ..small });
        }
    }
    let at = |q: &P| (a.x + q.0 * a.w, a.y + q.1 * a.h);
    for l in lines {
        p.lines(&l.iter().map(at).collect::<Vec<P>>(), 2.4 * k, col);
    }
    for q in marks.iter().map(at) {
        p.circle(q.0, q.1, 4.0 * k, paper);
        p.circle(q.0, q.1, 2.8 * k, col);
    }
}
fn words(p: &Painter, s: &str, at: P, size: f32, h: f32, col: Color) {
    p.text(s, rect(at.0, at.1, 1e5, h + 2.0 * size), TextStyle { size, weight: 400, align: Align::Left, color: col, wrap: true });
}
/// How much room a text takes at that size.
pub fn text_room(sh: &Shared, s: &str, size: f32) -> P {
    let (w, h) = sh.measure(if s.is_empty() { " " } else { s }, size, 400, Some(1e5));
    // Nearer and further away, letters are a little wider or narrower.
    ((w * 1.05 + 4.0).ceil(), h.ceil())
}
/// Where a place in the text is, seen from its corner.
fn place(sh: &Shared, s: &str, at: usize, size: f32) -> P {
    let (row, col) = row_of(s, at);
    let line: String = s.split('\n').nth(row).unwrap_or("").chars().take(col).collect();
    let over: Vec<&str> = s.split('\n').take(row).collect();
    (sh.measure(&line, size, 400, None).0, if row == 0 { 0.0 } else { sh.measure(&over.join("\n"), size, 400, Some(1e5)).1 })
}
/// Which place in the text is under the pointer.
pub fn under(sh: &Shared, s: &str, x: f32, y: f32, size: f32) -> usize {
    let lines: Vec<&str> = s.split('\n').collect();
    let tall = sh.measure("Ag", size, 400, None).1.max(1.0);
    let row = ((y / tall).max(0.0) as usize).min(lines.len() - 1);
    lines[..row].iter().map(|l| l.chars().count() + 1).sum::<usize>() + sh.char_at(lines[row], size, 400, x)
}
/// Where the caret stands, on the screen.
pub fn caret(sh: &Shared, pg: &Page, e: &Edit) -> Rect {
    let size = e.size() * pg.zoom();
    let (at, c) = (pg.to_screen(e.at), place(sh, &e.t.text, e.t.caret, size));
    rect(at.0 + c.0, at.1 + c.1, 2.0, sh.measure("Ag", size, 400, None).1)
}
/// The frame around text that is being written, on the screen.
pub fn edit_frame(sh: &Shared, pg: &Page, e: &Edit) -> Rect {
    let r = text_room(sh, &e.t.text, e.size() * pg.zoom());
    let at = pg.to_screen(e.at);
    grow(rect(at.0, at.1, r.0.max(40.0), r.1), if e.card { CARD * pg.zoom() } else { 6.0 })
}

fn paper(p: &Painter, pg: &Page, o: &Options, clip: Rect) {
    let (z, px) = (pg.zoom(), 1.0 / p.scale);
    let s = step(z) * z;
    let col = if o.ground.dark() { Color::WHITE } else { rgb_ink() };
    let snap = |v: f32| (v * p.scale).round() / p.scale;
    let along = |from: f32, to: f32, pan: f32| {
        let first = ((from - pan) / s).floor() as i64;
        let last = ((to - pan) / s).ceil() as i64;
        (first..=last).map(move |i| snap(i as f32 * s + pan))
    };
    // The axes cross where they cross, and the squares go along.
    let from = if o.paper == Paper::Axes { pg.to_screen(CROSS) } else { pg.pan };
    let across = || along(clip.x, clip.right(), from.0);
    let down = || along(clip.y, clip.bottom(), from.1);
    match o.paper {
        Paper::Blank => {}
        Paper::Dots => p.blocks(down().flat_map(|y| across().map(move |x| rect(x - px, y - px, 2.0 * px, 2.0 * px))), col.alpha(0.3)),
        Paper::Grid | Paper::Axes => {
            p.blocks(across().map(|x| rect(x, clip.y, px, clip.h)), col.alpha(0.1));
            p.blocks(down().map(|y| rect(clip.x, y, clip.w, px)), col.alpha(0.1));
        }
        Paper::Lines => p.blocks(down().map(|y| rect(clip.x, y, clip.w, px)), col.alpha(0.16)),
        Paper::Staves => {
            let first = ((clip.y - from.1) / (4.0 * s)).floor() as i64;
            let last = ((clip.bottom() - from.1) / (4.0 * s)).ceil() as i64;
            let all = (first..=last).flat_map(|n| (0..5).map(move |k| (n as f32 * 4.0 + 1.0 + k as f32 * 0.4) * s + from.1));
            p.blocks(all.map(|y| rect(clip.x, snap(y), clip.w, px)), col.alpha(0.3));
        }
    }
    if o.paper == Paper::Axes {
        p.blocks([rect(snap(from.0) - px, clip.y, 3.0 * px, clip.h), rect(clip.x, snap(from.1) - px, clip.w, 3.0 * px)].into_iter(), col.alpha(0.55));
        // One square is one; from afar only some of them have a number.
        let one = step(z) / 32.0;
        let every = [1, 2, 5, 10].into_iter().find(|n| *n as f32 * s >= 54.0).unwrap_or(10);
        let numbers = |from: f32, a: f32, b: f32| {
            let n = every as f32 * s;
            (((a - from) / n).floor() as i64..=((b - from) / n).ceil() as i64).filter(|i| *i != 0).map(move |i| (i as f32 * n + from, figure((i * every) as f32 * one, 0, false)))
        };
        let small = |align| Ui::style(11.0, 400, col.alpha(0.6), align);
        for (x, t) in numbers(from.0, clip.x - 30.0, clip.right() + 30.0) {
            p.text(&t, rect(x - 28.0, from.1 + 4.0, 56.0, 16.0), small(Align::Center));
        }
        for (y, t) in numbers(from.1, clip.y - 20.0, clip.bottom() + 20.0) {
            p.text(&if let Some(t) = t.strip_prefix('−') { t.to_string() } else { format!("−{t}") }, rect(from.0 - 62.0, y - 8.0, 56.0, 16.0), small(Align::Right));
        }
    }
}
fn rgb_ink() -> Color {
    ink(0, false)
}

/// The board and what is on it, without anything that belongs to the window.
pub fn sheet(p: &Painter, pg: &Page, m: &Model, clip: Rect, but: Option<usize>) {
    match &m.back {
        Some((b, _)) => p.image(b, p.area(), 0.0, 1.0),
        None => {
            p.block(clip, m.opt.ground.color());
            paper(p, pg, &m.opt, clip);
        }
    }
    for (_, t) in pg.things.iter().enumerate().filter(|(i, _)| Some(*i) != but) {
        if meet(grow(pg.on_screen(t.b), 2.0), clip) {
            item(p, pg, &t.item, m, clip);
        }
    }
}

/// How far the light of the laser goes.
pub const LASER: f32 = 14.0;
fn laser(p: &Painter, pg: &Page, m: &Model) {
    let red = rgb(0xff2d2d);
    let v: Vec<(P, f32)> = m.laser.iter().map(|(q, f)| (pg.to_screen(*q), *f)).collect();
    if v.len() > 1 {
        let line: Vec<P> = v.iter().map(|q| q.0).collect();
        let fresh = v[v.len() - 1].1;
        for (w, a) in [(18.0, 0.08), (11.0, 0.14)] {
            p.strokes(&[&line], w, red.alpha(a * fresh));
        }
        // Thinner where it is older. Each piece begins in the last one, so no seams show.
        for (w, col) in [(5.0, red), (1.8, red.mix(Color::WHITE, 0.85))] {
            for q in v.windows(2).filter(|q| q[1].1 > 0.02) {
                p.lines(&[q[0].0, q[1].0], w * q[1].1.sqrt(), col);
            }
        }
    }
    if let Some(q) = m.point.map(|q| pg.to_screen(q)) {
        for (r, col) in [(LASER, red.alpha(0.1)), (9.5, red.alpha(0.2)), (5.5, red), (2.4, Color::WHITE)] {
            p.circle(q.0, q.1, r, col);
        }
    }
}

/// Everything in `clip`.
pub fn scene(p: &mut Painter, m: &Model, pl: &Plan, clip: Rect) {
    let pg = m.book.page();
    let c = &m.pal;
    let sh = p.shared();
    sheet(p, pg, m, clip, m.edit.as_ref().and_then(|e| e.old));
    if let Some(i) = &m.live {
        item(p, pg, i, m, clip);
    }
    if let Some(f) = m.frame() {
        if m.chosen.len() > 1 {
            for t in m.chosen.iter().filter_map(|i| pg.things.get(*i)) {
                p.stroke(grow(pg.on_screen(t.b), 3.0), 4.0, 1.0, c.accent.alpha(0.5));
            }
        }
        p.stroke(f, 6.0, 1.5, c.accent);
        for (_, r) in m.grips() {
            p.fill(r, 3.0, c.solid.alpha(1.0));
            p.stroke(r, 3.0, 1.5, c.accent);
        }
    }
    if let Some(b) = m.band {
        let r = pg.on_screen(b);
        p.fill(r, 3.0, c.accent.alpha(0.12));
        p.stroke(r, 3.0, 1.0, c.accent);
    }
    if let Some(e) = &m.edit {
        let (size, at) = (e.size() * pg.zoom(), pg.to_screen(e.at));
        let col = ink(if e.card { 0 } else { e.ink }, m.dark() && !e.card);
        if e.card {
            note(p, edit_frame(sh, pg, e), e.ink, pg.zoom());
        }
        p.stroke(edit_frame(sh, pg, e), 6.0, 1.2, c.accent.alpha(0.7));
        let (from, to) = e.t.selection();
        let tall = sh.measure("Ag", size, 400, None).1;
        let mut start = 0;
        for line in e.t.text.split('\n') {
            let end = start + line.chars().count();
            if from != to && from <= end && to > start {
                let (a, b) = (place(sh, &e.t.text, from.max(start), size), place(sh, &e.t.text, to.min(end), size));
                p.fill(rect(at.0 + a.0, at.1 + a.1, (b.0 - a.0).max(4.0), tall), 3.0, c.accent.alpha(0.3));
            }
            start = end + 1;
        }
        if !e.t.is_empty() {
            words(p, &e.t.text, at, size, text_room(sh, &e.t.text, size).1, col);
        }
        p.fill(caret(sh, pg, e), 1.0, col);
    }
    laser(p, pg, m);
    if let Some(r) = m.rub {
        p.ellipse(rect(r.0 - RUB, r.1 - RUB, 2.0 * RUB, 2.0 * RUB), Some(1.4), if m.dark() { Color::WHITE.alpha(0.8) } else { Color::BLACK.alpha(0.6) });
    }
    chrome(p, m, pl);
    let (w, h) = p.size;
    let shown = m.hot.or(m.focus);
    if let Some(s) = pl.spots.iter().find(|s| Some(s.act) == shown).filter(|_| m.live.is_none()) {
        let r = tip(sh, s, w, h);
        p.fill(r, 9.0, c.text);
        center(p, &s.label, r, 12.0, 400, c.solid.alpha(1.0));
    }
    if let Some(n) = &m.note {
        let nw = (p.measure(n, 12.5, 600) + 36.0).min(w - 24.0);
        let r = rect((w - nw) / 2.0, pl.panels.first().map_or(h, |b| b.y) - 46.0, nw, 34.0);
        p.fill(r, 17.0, c.text);
        center(p, n, r.inset(14.0, 0.0), 12.5, 600, c.solid.alpha(1.0));
    }
}
/// How far the eraser reaches, on the screen.
pub const RUB: f32 = 9.0;

/// A board somebody has worked on, for pictures of it.
pub fn example(sh: &Shared, pal: Palette, what: &str) -> Model {
    match what {
        "maths" => return maths(sh, pal),
        "graphs" => return graphs(sh, pal),
        "more" => return more(sh, pal),
        _ => {}
    }
    let mut b = Book::default();
    let pg = b.page_mut();
    let put = |pg: &mut Page, ink: u8, width: f32, fill: bool, shape: Shape| pg.add(Item { ink, width, fill, style: Style::Solid, shape, of: None });
    let text = |s: &str, x: f32, y: f32, width: f32| Shape::Text { at: (x, y), text: s.into(), size: text_room(sh, s, text_size(width)) };
    let wave = |x: f32, y: f32, w: f32, h: f32, n: f32| (0..=90).map(|i| i as f32 / 90.0).map(|t| (x + t * w, y + (t * n).sin() * h)).collect::<Vec<P>>();
    put(pg, 3, 7.0, false, Shape::Marker(wave(150.0, 138.0, 300.0, 2.0, 7.0)));
    put(pg, 0, 7.0, false, text("Garden party", 150.0, 110.0, 7.0));
    put(pg, 5, 4.0, true, Shape::Box((150.0, 220.0), (360.0, 320.0)));
    put(pg, 0, 3.0, false, text("Invitations\nby Friday", 175.0, 240.0, 3.0));
    put(pg, 0, 4.0, false, Shape::Arrow((380.0, 270.0), (540.0, 270.0)));
    put(pg, 4, 4.0, true, Shape::Ellipse((560.0, 210.0), (780.0, 330.0)));
    put(pg, 0, 3.0, false, text("Food & music", 603.0, 256.0, 3.0));
    put(pg, 1, 4.0, false, Shape::Pen(wave(560.0, 420.0, 330.0, 34.0, 22.0)));
    put(pg, 6, 4.0, false, Shape::Line((150.0, 470.0), (470.0, 390.0)));
    put(pg, 7, 12.0, false, Shape::Pen(vec![(860.0, 180.0), (872.0, 196.0), (884.0, 208.0), (902.0, 170.0), (930.0, 130.0)]));
    let mut o = Options { paper: Paper::Dots, ink: 5, neat: true, ..Default::default() };
    match what {
        "dark" => (o.ground, o.paper, o.ink) = (Ground::Black, Paper::Grid, 0),
        "green" => (o.ground, o.paper, o.ink) = (Ground::Green, Paper::Lines, 0),
        "chosen" => o.tool = Tool::Select,
        "text" => o.tool = Tool::Text,
        _ => {}
    }
    let mut m = Model::new(pal, o, b);
    match what {
        "chosen" => m.chosen = vec![2, 3],
        "text" => {
            let mut t = TextBox::new("Bring a cake\nand a chair");
            (t.anchor, t.caret) = (8, 16);
            m.edit = Some(Edit { at: (150.0, 520.0), t, ink: 5, width: 4.0, card: false, old: None, mend: None });
        }
        "screen" => {
            let px: Vec<u8> = (0..720u32).flat_map(|y| (0..1200u32).flat_map(move |x| [(150 - x / 12) as u8, (60 + y / 8) as u8, (40 + x / 10) as u8, 255])).collect();
            m.back = Some((Bitmap::new(1200, 720, px), true));
        }
        "tip" => m.hot = Some(Do::Neat),
        "note" => m.note = Some(tr("Copied").into()),
        _ => {}
    }
    m
}

/// What else can be drawn: line styles, notes, triangles, the laser.
fn more(sh: &Shared, pal: Palette) -> Model {
    let mut b = Book::default();
    let pg = b.page_mut();
    let put = |pg: &mut Page, ink: u8, fill: bool, style: Style, shape: Shape| pg.add(Item { ink, width: 4.0, fill, style, shape, of: None });
    let wave = |x: f32, y: f32| (0..=90).map(|i| i as f32 / 90.0).map(|t| (x + t * 260.0, y + (t * 14.0).sin() * 26.0)).collect::<Vec<P>>();
    for (n, s) in Style::ALL.into_iter().enumerate() {
        let y = 130.0 + n as f32 * 80.0;
        put(pg, [0, 5, 4, 7][n], false, s, Shape::Pen(wave(100.0, y)));
        put(pg, [0, 5, 4, 2][n], false, s, Shape::Arrow((400.0, y + 20.0), (520.0, y - 20.0)));
        let (a, c) = ((560.0 + n as f32 * 140.0, 120.0), (670.0 + n as f32 * 140.0, 210.0));
        put(pg, 5, n % 2 == 1, s, [Shape::Triangle(a, c), Shape::Diamond(a, c), Shape::Box(a, c), Shape::Ellipse(a, c)][n].clone());
    }
    for (n, t) in ["Call the printer\nbefore noon", "Two more chairs", "Done!"].into_iter().enumerate() {
        put(pg, [0, 5, 4][n], true, Style::Solid, Shape::Text { at: ([600.0, 815.0, 1050.0][n], 280.0), text: t.into(), size: text_room(sh, t, text_size(4.0)) });
    }
    let mut m = Model::new(pal, Options { ground: Ground::Black, paper: Paper::Axes, tool: Tool::Laser, style: Style::Glow, ..Default::default() }, b);
    m.laser = (0..40).map(|i| i as f32 / 39.0).map(|t| ((620.0 + t * 330.0, 470.0 - (t * 4.0).sin() * 40.0), t)).collect();
    m.point = m.laser.last().map(|l| l.0);
    m
}
/// Formulas and what they look like.
fn graphs(sh: &Shared, pal: Palette) -> Model {
    let mut b = Book::default();
    let pg = b.page_mut();
    for (n, (s, x, y)) in [("y=x^(2)-4", 90.0, 170.0), ("y=2sin(x)", 90.0, 420.0)].into_iter().enumerate() {
        for v in smooth_core::hand::sample::write(s, (x, y), 48.0, 0.02, n as u64 * 7 + 3) {
            pg.add(Item { ink: 0, width: 4.0, fill: false, style: Style::Solid, shape: Shape::Pen(v), of: None });
        }
    }
    let typed = "∫_0^2 x² dx =\n(x³)' =\nx² − 5x + 6 = 0\nx² + 1 = 0\n2x + 3 < 9\nx + y = 10\nx − y = 4\nlim_(x→0) sin(x)/x =\nsum(k, k=1, 100) =\n10 km in miles =";
    pg.add(Item { ink: 0, width: 3.0, fill: false, style: Style::Solid, shape: Shape::Text { at: (790.0, 110.0), text: typed.into(), size: text_room(sh, typed, text_size(3.0)) }, of: None });
    let sums = smooth_core::sums::Solver::default().solve(&smooth_core::sums::asking(pg), decimal_comma(), None);
    smooth_core::sums::write(pg, &sums, false, |s, size| text_room(sh, s, size));
    let mut m = Model::new(pal, Options { paper: Paper::Dots, tool: Tool::Select, ..Default::default() }, b);
    m.chosen = m.book.page().things.iter().position(|t| matches!(t.item.shape, Shape::Graph { .. })).into_iter().collect();
    m
}
/// A board with sums on it, answered as they would be for somebody who writes there.
fn maths(sh: &Shared, pal: Palette) -> Model {
    let mut b = Book::default();
    let pg = b.page_mut();
    let lines = [
        ("12×3+4=", 110.0, 130.0, 52.0),
        ("(1)/(2)+(3)/(4)=", 120.0, 290.0, 46.0),
        ("√(16)+2^(3)=", 110.0, 440.0, 48.0),
        ("2x+3=11", 620.0, 130.0, 52.0),
        ("x^(2)=9", 620.0, 250.0, 52.0),
        ("7+5=13", 620.0, 360.0, 52.0),
    ];
    for (n, (s, x, y, h)) in lines.into_iter().enumerate() {
        for v in smooth_core::hand::sample::write(s, (x, y), h, 0.025, n as u64 * 77 + 5) {
            pg.add(Item { ink: 0, width: 4.0, fill: false, style: Style::Solid, shape: Shape::Pen(v), of: None });
        }
    }
    let typed = "F = 12\nm = 1.5\nF = m*a";
    pg.add(Item { ink: 0, width: 4.0, fill: false, style: Style::Solid, shape: Shape::Text { at: (620.0, 470.0), text: typed.into(), size: text_room(sh, typed, text_size(4.0)) }, of: None });
    let sums = smooth_core::sums::Solver::default().solve(&smooth_core::sums::asking(pg), decimal_comma(), None);
    smooth_core::sums::write(pg, &sums, false, |s, size| text_room(sh, s, size));
    Model::new(pal, Options { paper: Paper::Grid, ..Default::default() }, b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model() -> Model {
        example(&smooth_compose::Gfx::fonts().unwrap(), Palette::new(true, rgb(0x7aa2f7), 0.62), "")
    }
    #[test]
    fn every_button_has_its_place_in_every_window() {
        for what in ["", "screen", "chosen"] {
            let sh = smooth_compose::Gfx::fonts().unwrap();
            let m = example(&sh, Palette::new(true, rgb(0x7aa2f7), 0.62), what);
            for (w, h) in [(super::super::LEAST.0, super::super::LEAST.1), (700.0, 500.0), (1000.0, 700.0), (2560.0, 1400.0)] {
                let pl = plan(&m, w, h);
                for (i, s) in pl.spots.iter().enumerate() {
                    assert!(s.r.x >= 0.0 && s.r.right() <= w && s.r.y >= 0.0 && s.r.bottom() <= h, "{:?} {:?} in {w}x{h}", s.act, s.r);
                    assert!(!s.label.is_empty() && pl.panels.iter().any(|p| join(*p, s.r) == *p));
                    // What belongs to the chosen things may lie over them all.
                    let fixed = |d: Do| !matches!(d, Do::Double | Do::Remove | Do::Read | Do::Mend | Do::Steps | Do::Raise(_));
                    let clash = pl.spots[..i].iter().find(|o| fixed(o.act) && fixed(s.act) && meet(o.r.inset(0.5, 0.5), s.r.inset(0.5, 0.5)));
                    assert!(clash.is_none(), "{:?} and {:?} in {w}x{h}", s.act, clash.map(|c| c.act));
                }
                for t in Tool::ALL {
                    assert_eq!(pl.spots.iter().any(|s| s.act == Do::Tool(t)), what != "screen" || t != Tool::Hand);
                }
            }
        }
    }
    #[test]
    fn buttons_that_would_do_nothing_say_so() {
        let mut m = model();
        assert!(m.able(Do::Undo) && !m.able(Do::Redo) && m.able(Do::Clear) && !m.able(Do::Turn(1)) && !m.able(Do::Turn(-1)));
        m.book.page_mut().undo();
        assert!(m.able(Do::Redo));
        m.book.insert();
        assert!(!m.able(Do::Clear) && !m.able(Do::Save) && !m.able(Do::New) && m.able(Do::Turn(-1)));
    }
    #[test]
    fn only_the_near_parts_of_a_long_line_are_painted() {
        let v: Vec<P> = (0..1000).map(|i| (i as f32 * 5.0, 0.0)).collect();
        let r = runs(&v, rect(1000.0, -5.0, 20.0, 10.0), 4.0);
        assert_eq!(r.len(), 1);
        assert!(r[0].len() < 25 && r[0][0].0 < 985.0 && r[0][r[0].len() - 1].0 > 1035.0);
        assert!(runs(&v, rect(0.0, 100.0, 50.0, 50.0), 4.0).is_empty());
        // A dot is a line too.
        assert_eq!(runs(&[(5.0, 5.0)], rect(0.0, 0.0, 10.0, 10.0), 4.0), [&[(5.0, 5.0)]]);
    }
    #[test]
    #[ignore]
    fn heavy() {
        use windows::Win32::System::WinRT::*;
        unsafe { RoInitialize(RO_INIT_SINGLETHREADED).unwrap() };
        let _queue = unsafe {
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
        };
        let gfx = smooth_compose::Gfx::new().unwrap();
        let mut m = Model::new(Palette::new(true, rgb(0x7aa2f7), 0.62), Options::default(), Book::default());
        for i in 0..3000 {
            let (x, y) = ((i % 100) as f32 * 40.0, (i / 100) as f32 * 60.0);
            let v = (0..60).map(|k| k as f32).map(|k| (x + k * 0.6 + (k * 0.3).sin() * 6.0, y + (k * 0.21).cos() * 18.0)).collect();
            m.book.page_mut().things.push(Thing::new(Item { ink: 0, width: 4.0, fill: false, style: Style::Solid, shape: Shape::Pen(v), of: None }));
        }
        m.book.page_mut().level = -10;
        for n in 0..4 {
            let t = std::time::Instant::now();
            gfx.offscreen(1600, 900, 1.0, |p| sheet(p, m.book.page(), &m, p.area(), None)).unwrap();
            println!("whole {n}: {:?}", t.elapsed());
        }
        let t = std::time::Instant::now();
        gfx.offscreen(1600, 900, 1.0, |p| {
            p.clip(rect(400.0, 300.0, 40.0, 40.0));
            sheet(p, m.book.page(), &m, rect(400.0, 300.0, 40.0, 40.0), None);
            p.unclip();
        })
        .unwrap();
        println!("a part: {:?}", t.elapsed());
        let t = std::time::Instant::now();
        gfx.offscreen(1600, 900, 1.0, |p| p.block(p.area(), Color::WHITE)).unwrap();
        println!("nothing: {:?}", t.elapsed());
    }
    #[test]
    fn a_click_in_a_text_finds_its_letter() {
        let sh = smooth_compose::Gfx::fonts().unwrap();
        let s = "one\nlonger line\n\nx";
        for at in [0, 2, 3, 4, 9, 15, 16, 17, 18] {
            let p = place(&sh, s, at, 24.0);
            assert_eq!(under(&sh, s, p.0 + 0.5, p.1 + 5.0, 24.0), at);
        }
    }
}

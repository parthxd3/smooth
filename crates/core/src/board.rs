//! The whiteboard: what is drawn on it and everything that can be done with that. Places are in units of the board, which
//! has no edges. The window only says where the pointer is and paints what is here.
use crate::color::{rgb, Color};
use crate::{rect, Rect};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::Arc;

pub type P = (f32, f32);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Tool {
    Select,
    Hand,
    #[default]
    Pen,
    Marker,
    Eraser,
    Line,
    Arrow,
    Box,
    Ellipse,
    Triangle,
    Diamond,
    Text,
    /// Text on a coloured card.
    Note,
    /// Points at something, and leaves nothing behind.
    Laser,
}
impl Tool {
    pub const ALL: [Tool; 14] =
        [Tool::Select, Tool::Hand, Tool::Pen, Tool::Marker, Tool::Eraser, Tool::Laser, Tool::Line, Tool::Arrow, Tool::Box, Tool::Ellipse, Tool::Triangle, Tool::Diamond, Tool::Text, Tool::Note];
    /// The key that takes it.
    pub fn key(self) -> char {
        match self {
            Tool::Select => 'V',
            Tool::Hand => 'H',
            Tool::Pen => 'P',
            Tool::Marker => 'M',
            Tool::Eraser => 'E',
            Tool::Line => 'L',
            Tool::Arrow => 'A',
            Tool::Box => 'R',
            Tool::Ellipse => 'O',
            Tool::Triangle => 'G',
            Tool::Diamond => 'D',
            Tool::Text => 'T',
            Tool::Note => 'N',
            Tool::Laser => 'K',
        }
    }
    /// Whether it draws a shape from one corner to the other that has something inside.
    pub fn closed(self) -> bool {
        matches!(self, Tool::Box | Tool::Ellipse | Tool::Triangle | Tool::Diamond)
    }
}

/// How a line is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Style {
    #[default]
    Solid,
    Dashed,
    Dotted,
    /// It shines like a neon sign.
    Glow,
}
impl Style {
    pub const ALL: [Style; 4] = [Style::Solid, Style::Dashed, Style::Dotted, Style::Glow];
    fn plain(&self) -> bool {
        *self == Style::Solid
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Paper {
    #[default]
    Blank,
    Dots,
    Grid,
    Lines,
    /// Squares with two axes and their numbers.
    Axes,
    /// Five lines, and five lines, for music.
    Staves,
}
impl Paper {
    pub const ALL: [Paper; 6] = [Paper::Blank, Paper::Dots, Paper::Grid, Paper::Lines, Paper::Axes, Paper::Staves];
}

/// What the board is made of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Ground {
    #[default]
    White,
    Black,
    Green,
}
impl Ground {
    pub const ALL: [Ground; 3] = [Ground::White, Ground::Black, Ground::Green];
    pub fn dark(self) -> bool {
        self != Ground::White
    }
    pub fn color(self) -> Color {
        rgb(match self {
            Ground::White => 0xfdfdfc,
            Ground::Black => 0x17181b,
            Ground::Green => 0x1f3d33,
        })
    }
}

/// How many colours there are to draw with. The first is black on a light board and white on a dark one.
pub const INKS: u8 = 8;
pub fn ink(n: u8, dark: bool) -> Color {
    let c = rgb(match n {
        0 if dark => 0xf4f4f2,
        0 => 0x1c1d21,
        1 => 0xe03a3e,
        2 => 0xf07a13,
        3 => 0xe5ac00,
        4 => 0x2c9c4b,
        5 => 0x2f6fe4,
        6 => 0x8450dc,
        _ => 0xe0479b,
    });
    if dark && n > 0 {
        c.mix(Color::WHITE, 0.22)
    } else {
        c
    }
}
/// The paper of a note in that colour. What is written on it is always dark.
pub fn card(n: u8) -> Color {
    match n {
        0 => rgb(0xffe58a),
        n => ink(n, false).mix(Color::WHITE, 0.6),
    }
}
/// Between the text of a note and its edge.
pub const CARD: f32 = 14.0;
pub const WIDTHS: [f32; 5] = [2.0, 4.0, 7.0, 12.0, 20.0];
/// How much wider the highlighter is than the pen, and how much of what is below shows through.
pub const MARKER: f32 = 4.0;
pub const SHEER: f32 = 0.38;

/// How big text is that is written with a pen of this width.
pub fn text_size(width: f32) -> f32 {
    12.0 + width * 3.0
}

/// What was chosen last, in the panel of the bar and in the window alike.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub tool: Tool,
    pub ink: u8,
    /// One of `WIDTHS`.
    pub width: u8,
    pub style: Style,
    pub paper: Paper,
    pub ground: Ground,
    /// Boxes and ellipses are filled.
    pub fill: bool,
    /// Shaky lines are evened out.
    pub steady: bool,
    /// What looks like a line, a box or an ellipse becomes one.
    pub neat: bool,
    /// Sums and equations are answered.
    pub maths: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self { tool: Tool::Pen, ink: 0, width: 1, style: Style::Solid, paper: Paper::Dots, ground: Ground::White, fill: false, steady: true, neat: false, maths: true }
    }
}
impl Options {
    pub fn read(text: &str) -> Options {
        let mut o: Options = serde_json::from_str(text).unwrap_or_default();
        o.ink = o.ink.min(INKS - 1);
        o.width = o.width.min(WIDTHS.len() as u8 - 1);
        o
    }
    pub fn thick(&self) -> f32 {
        WIDTHS[self.width as usize % WIDTHS.len()]
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Shape {
    Pen(Vec<P>),
    Marker(Vec<P>),
    Line(P, P),
    Arrow(P, P),
    Box(P, P),
    Ellipse(P, P),
    Triangle(P, P),
    Diamond(P, P),
    /// Filled, it is a note on a card.
    Text {
        at: P,
        text: String,
        /// How much room it takes, as it was measured.
        size: P,
    },
    /// What a formula looks like. Places in it go from 0 to 1.
    Graph {
        at: P,
        size: P,
        x: P,
        y: P,
        lines: Vec<Vec<P>>,
        marks: Vec<P>,
        name: String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub ink: u8,
    pub width: f32,
    #[serde(default)]
    pub fill: bool,
    #[serde(default, skip_serializing_if = "Style::plain")]
    pub style: Style,
    pub shape: Shape,
    /// The line of maths this is the answer to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub of: Option<u64>,
}

pub fn dist(a: P, b: P) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}
/// How far `p` is from the line between `a` and `b`.
pub fn off(p: P, a: P, b: P) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l = dx * dx + dy * dy;
    let t = if l > 0.0 { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / l).clamp(0.0, 1.0) } else { 0.0 };
    dist(p, (a.0 + dx * t, a.1 + dy * t))
}
/// The box with these two corners, whichever they are.
pub fn between(a: P, b: P) -> Rect {
    rect(a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs())
}
/// A box around both.
pub fn join(a: Rect, b: Rect) -> Rect {
    let (x, y) = (a.x.min(b.x), a.y.min(b.y));
    rect(x, y, a.right().max(b.right()) - x, a.bottom().max(b.bottom()) - y)
}
pub fn meet(a: Rect, b: Rect) -> bool {
    a.x <= b.right() && b.x <= a.right() && a.y <= b.bottom() && b.y <= a.bottom()
}
pub fn grow(r: Rect, by: f32) -> Rect {
    rect(r.x - by, r.y - by, r.w + 2.0 * by, r.h + 2.0 * by)
}
/// The box around some points.
pub fn around(v: &[P]) -> Rect {
    let Some(f) = v.first() else { return Rect::default() };
    let (mut a, mut b) = (*f, *f);
    for p in v {
        a = (a.0.min(p.0), a.1.min(p.1));
        b = (b.0.max(p.0), b.1.max(p.1));
    }
    between(a, b)
}
fn corners(r: Rect) -> [P; 4] {
    [(r.x, r.y), (r.right(), r.y), (r.right(), r.bottom()), (r.x, r.bottom())]
}
pub fn oval(r: Rect) -> impl Iterator<Item = P> {
    (0..=48).map(move |i| {
        let (s, c) = (i as f32 / 48.0 * std::f32::consts::TAU).sin_cos();
        (r.cx() + r.w / 2.0 * c, r.cy() + r.h / 2.0 * s)
    })
}
/// The two ends of the head of an arrow from `a` to `b`.
pub fn head(a: P, b: P, width: f32) -> [P; 2] {
    let l = dist(a, b).max(0.001);
    let long = (10.0 + width * 2.6).min(l * 0.6);
    let (x, y) = ((a.0 - b.0) / l * long, (a.1 - b.1) / l * long);
    let turn = |s: f32| {
        let c = 0.87;
        (b.0 + x * c - y * s, b.1 + x * s + y * c)
    };
    [turn(0.5), turn(-0.5)]
}

/// The corners of a triangle or a diamond in that box.
pub fn edges(s: &Shape) -> Option<Vec<P>> {
    let r = match s {
        Shape::Triangle(a, b) | Shape::Diamond(a, b) => between(*a, *b),
        _ => return None,
    };
    Some(match s {
        Shape::Triangle(..) => vec![(r.cx(), r.y), (r.right(), r.bottom()), (r.x, r.bottom())],
        _ => vec![(r.cx(), r.y), (r.right(), r.cy()), (r.cx(), r.bottom()), (r.x, r.cy())],
    })
}
/// Whether a place lies within these corners.
fn inside(p: P, v: &[P]) -> bool {
    let cross = |i: usize| {
        let (a, b) = (v[i], v[(i + 1) % v.len()]);
        (a.1 > p.1) != (b.1 > p.1) && p.0 < (b.0 - a.0) * (p.1 - a.1) / (b.1 - a.1) + a.0
    };
    (0..v.len()).filter(|i| cross(*i)).count() % 2 == 1
}

impl Item {
    /// How far its light reaches.
    pub fn halo(&self) -> f32 {
        match (&self.shape, self.style) {
            (Shape::Text { .. } | Shape::Graph { .. } | Shape::Marker(_), _) | (_, Style::Solid | Style::Dashed | Style::Dotted) => 0.0,
            _ => 6.0 + self.width * 1.6,
        }
    }
    /// How wide its line really is.
    pub fn thick(&self) -> f32 {
        match self.shape {
            Shape::Marker(_) => self.width * MARKER,
            _ => self.width,
        }
    }
    /// Everything that is painted lies within.
    pub fn bounds(&self) -> Rect {
        let r = match &self.shape {
            Shape::Pen(v) | Shape::Marker(v) => around(v),
            Shape::Line(a, b) | Shape::Box(a, b) | Shape::Ellipse(a, b) | Shape::Triangle(a, b) | Shape::Diamond(a, b) => between(*a, *b),
            Shape::Arrow(a, b) => {
                let [h, k] = head(*a, *b, self.width);
                around(&[*a, *b, h, k])
            }
            Shape::Text { at, size, .. } => return grow(rect(at.0, at.1, size.0, size.1), if self.fill { CARD } else { 0.0 }),
            Shape::Graph { at, size, .. } => return rect(at.0, at.1, size.0, size.1),
        };
        grow(r, self.thick() / 2.0 + self.halo())
    }
    /// Whether it is no further from `p` than `r`.
    pub fn near(&self, p: P, r: f32) -> bool {
        let r = r + self.thick() / 2.0;
        let along = |v: &[P]| v.windows(2).any(|w| off(p, w[0], w[1]) <= r) || v.first().is_some_and(|f| dist(*f, p) <= r);
        match &self.shape {
            Shape::Pen(v) | Shape::Marker(v) => along(v),
            Shape::Line(a, b) | Shape::Arrow(a, b) => off(p, *a, *b) <= r,
            Shape::Box(a, b) => {
                let q = between(*a, *b);
                let c = corners(q);
                self.fill && q.contains(p.0, p.1) || (0..4).any(|i| off(p, c[i], c[(i + 1) % 4]) <= r)
            }
            Shape::Ellipse(a, b) => {
                let q = between(*a, *b);
                let inside = q.w > 0.0 && q.h > 0.0 && ((p.0 - q.cx()) / (q.w / 2.0)).powi(2) + ((p.1 - q.cy()) / (q.h / 2.0)).powi(2) <= 1.0;
                self.fill && inside || along(&oval(q).collect::<Vec<_>>())
            }
            Shape::Triangle(..) | Shape::Diamond(..) => {
                let c = edges(&self.shape).unwrap_or_default();
                self.fill && inside(p, &c) || (0..c.len()).any(|i| off(p, c[i], c[(i + 1) % c.len()]) <= r)
            }
            Shape::Text { .. } | Shape::Graph { .. } => grow(self.bounds(), r).contains(p.0, p.1),
        }
    }
    /// The same with every place somewhere else.
    fn placed(&self, go: impl Fn(P) -> P) -> Item {
        let all = |v: &[P]| v.iter().map(|p| go(*p)).collect();
        let shape = match &self.shape {
            Shape::Pen(v) => Shape::Pen(all(v)),
            Shape::Marker(v) => Shape::Marker(all(v)),
            Shape::Line(a, b) => Shape::Line(go(*a), go(*b)),
            Shape::Arrow(a, b) => Shape::Arrow(go(*a), go(*b)),
            Shape::Box(a, b) => Shape::Box(go(*a), go(*b)),
            Shape::Ellipse(a, b) => Shape::Ellipse(go(*a), go(*b)),
            Shape::Triangle(a, b) => Shape::Triangle(go(*a), go(*b)),
            Shape::Diamond(a, b) => Shape::Diamond(go(*a), go(*b)),
            Shape::Text { at, text, size } => Shape::Text { at: go(*at), text: text.clone(), size: *size },
            Shape::Graph { at, size, x, y, lines, marks, name } => {
                let (a, b) = (go(*at), go((at.0 + size.0, at.1 + size.1)));
                Shape::Graph { at: a, size: (b.0 - a.0, b.1 - a.1), x: *x, y: *y, lines: lines.clone(), marks: marks.clone(), name: name.clone() }
            }
        };
        Item { shape, ..self.clone() }
    }
    pub fn moved(&self, by: P) -> Item {
        self.placed(|p| (p.0 + by.0, p.1 + by.1))
    }
    /// As large as if the box `from` had become the box `to`. Letters keep their form, and lines their width.
    pub fn scaled(&self, from: Rect, to: Rect) -> Item {
        let k = (to.w / from.w.max(1e-3), to.h / from.h.max(1e-3));
        let go = |p: P| (to.x + (p.0 - from.x) * k.0, to.y + (p.1 - from.y) * k.1);
        let mut i = self.placed(|p| tidy(go(p)));
        if let Shape::Text { size, .. } = &mut i.shape {
            let k = k.0.min(k.1);
            let width = ((text_size(self.width) * k - text_size(0.0)) / 3.0).clamp(0.1, 180.0);
            let k = text_size(width) / text_size(self.width);
            (*size, i.width) = ((size.0 * k, size.1 * k), width);
        }
        i
    }
    /// Whether it only makes sense with its sides as they are to each other.
    pub fn stiff(&self) -> bool {
        matches!(self.shape, Shape::Text { .. })
    }
    /// A file may say anything; what cannot be painted must not get here.
    fn sound(&self) -> bool {
        let ok = |p: &P| p.0.abs() < 1e7 && p.1.abs() < 1e7;
        (0.1..=200.0).contains(&self.width)
            && match &self.shape {
                Shape::Pen(v) | Shape::Marker(v) => !v.is_empty() && v.iter().all(ok),
                Shape::Line(a, b) | Shape::Arrow(a, b) | Shape::Box(a, b) | Shape::Ellipse(a, b) | Shape::Triangle(a, b) | Shape::Diamond(a, b) => ok(a) && ok(b),
                Shape::Text { at, text, size } => ok(at) && ok(size) && !text.trim().is_empty(),
                Shape::Graph { at, size, x, y, lines, marks, .. } => {
                    let part = |p: &P| (-0.1..=1.1).contains(&p.0) && (-0.1..=1.1).contains(&p.1);
                    ok(at) && ok(size) && size.0 > 1.0 && size.1 > 1.0 && x.0 < x.1 && y.0 < y.1 && x.1 - x.0 < 1e9 && y.1 - y.0 < 1e9 && lines.iter().flatten().chain(marks).all(part)
                }
            }
    }
}

/// Something on the board, with its bounds, which are asked for all the time.
#[derive(Debug, PartialEq)]
pub struct Thing {
    pub item: Item,
    pub b: Rect,
}
impl Thing {
    pub fn new(item: Item) -> Arc<Thing> {
        Arc::new(Thing { b: item.bounds(), item })
    }
}
type Things = Vec<Arc<Thing>>;

/// How many steps back there are.
const STEPS: usize = 200;
pub const NEAR: i32 = 17;
pub const FAR: i32 = -20;

/// A step back is the list as it was. The things in it are shared, so a list is only as long as the number of them.
#[derive(Clone, Debug, Default)]
pub struct Page {
    pub things: Things,
    past: Vec<Things>,
    future: Vec<Things>,
    /// Where the corner of the board is on the screen.
    pub pan: P,
    /// Steps of a tenth, so that text only ever has a few sizes.
    pub level: i32,
    /// It was read from a file, and nobody has looked for sums on it yet.
    pub old: bool,
    /// The lines that had an answer when it was last looked at.
    pub seen: HashSet<u64>,
}
impl Page {
    /// Another number whenever something on it is different.
    pub fn mark_of(&self) -> usize {
        self.things.iter().fold(self.things.len(), |h, t| (h.rotate_left(5) ^ Arc::as_ptr(t) as usize ^ t.b.x.to_bits() as usize).wrapping_mul(0x9e37_79b9))
    }
    pub fn zoom(&self) -> f32 {
        1.1f32.powi(self.level)
    }
    pub fn to_board(&self, p: P) -> P {
        let z = self.zoom();
        ((p.0 - self.pan.0) / z, (p.1 - self.pan.1) / z)
    }
    pub fn to_screen(&self, p: P) -> P {
        let z = self.zoom();
        (p.0 * z + self.pan.0, p.1 * z + self.pan.1)
    }
    pub fn on_screen(&self, r: Rect) -> Rect {
        let (a, z) = (self.to_screen((r.x, r.y)), self.zoom());
        rect(a.0, a.1, r.w * z, r.h * z)
    }
    /// Zoom, with what is at `at` on the screen staying there.
    pub fn zoom_to(&mut self, level: i32, at: P) {
        let p = self.to_board(at);
        self.level = level.clamp(FAR, NEAR);
        let q = self.to_screen(p);
        self.pan = (self.pan.0 + at.0 - q.0, self.pan.1 + at.1 - q.1);
    }
    /// Show everything there is in a window of this size, but nothing larger than it is.
    pub fn fit(&mut self, (w, h): P, margin: f32) {
        let Some(b) = self.bounds() else {
            (self.pan, self.level) = ((0.0, 0.0), 0);
            return;
        };
        let room = ((w - 2.0 * margin).max(1.0), (h - 2.0 * margin).max(1.0));
        self.level = (FAR..=0).rev().find(|l| b.w * 1.1f32.powi(*l) <= room.0 && b.h * 1.1f32.powi(*l) <= room.1).unwrap_or(FAR);
        let z = self.zoom();
        self.pan = (w / 2.0 - b.cx() * z, h / 2.0 - b.cy() * z);
    }
    pub fn bounds(&self) -> Option<Rect> {
        self.things.iter().map(|t| t.b).reduce(join)
    }
    /// What comes next can be undone in one step.
    pub fn mark(&mut self) {
        if self.past.len() == STEPS {
            self.past.remove(0);
        }
        self.past.push(self.things.clone());
        self.future.clear();
    }
    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }
    pub fn undo(&mut self) -> bool {
        let Some(t) = self.past.pop() else { return false };
        self.future.push(std::mem::replace(&mut self.things, t));
        true
    }
    pub fn redo(&mut self) -> bool {
        let Some(t) = self.future.pop() else { return false };
        self.past.push(std::mem::replace(&mut self.things, t));
        true
    }
    pub fn add(&mut self, i: Item) {
        self.mark();
        self.things.push(Thing::new(i));
    }
    pub fn clear(&mut self) {
        if !self.things.is_empty() {
            self.mark();
            self.things.clear();
        }
    }
    /// The uppermost thing at that place.
    pub fn hit(&self, p: P, r: f32) -> Option<usize> {
        self.things.iter().rposition(|t| meet(grow(t.b, r), rect(p.0, p.1, 0.0, 0.0)) && t.item.near(p, r))
    }
    /// Everything that lies wholly in there.
    pub fn within(&self, r: Rect) -> Vec<usize> {
        (0..self.things.len()).filter(|i| join(self.things[*i].b, r) == r).collect()
    }
    /// Take away what the eraser touches on its way. Says where something is gone. With `first`, it can be undone up to here.
    pub fn erase(&mut self, a: P, b: P, r: f32, first: bool) -> Option<Rect> {
        let way = grow(between(a, b), r);
        // Most of the time there is nothing in the way, and nothing to copy.
        if !self.things.iter().any(|t| meet(t.b, way)) {
            return None;
        }
        let n = ((dist(a, b) / r.max(0.5)).ceil() as usize).clamp(1, 400);
        let at = |i: usize| (a.0 + (b.0 - a.0) * i as f32 / n as f32, a.1 + (b.1 - a.1) * i as f32 / n as f32);
        let hit = |t: &Thing| meet(t.b, way) && (0..=n).any(|i| t.item.near(at(i), r));
        let (gone, stay): (Things, Things) = self.things.iter().cloned().partition(|t| hit(t));
        let area = gone.iter().map(|t| t.b).reduce(join)?;
        if first {
            self.mark();
        }
        self.things = stay;
        Some(area)
    }
    /// Change some of them. The caller says before whether that is a step of its own.
    pub fn change(&mut self, which: &[usize], f: impl Fn(&Item) -> Item) {
        for i in which {
            if let Some(t) = self.things.get_mut(*i) {
                *t = Thing::new(f(&t.item));
            }
        }
    }
    /// Put these in their places instead of what is there.
    pub fn set(&mut self, these: Vec<(usize, Item)>) {
        for (i, new) in these {
            if let Some(t) = self.things.get_mut(i) {
                *t = Thing::new(new);
            }
        }
    }
    /// Lay them over all others, or under them. Says which they are then.
    pub fn raise(&mut self, which: &[usize], up: bool) -> Vec<usize> {
        let (these, rest): (Vec<_>, Vec<_>) = self.things.iter().cloned().enumerate().partition(|(i, _)| which.contains(i));
        let (these, rest) = (these.into_iter().map(|t| t.1), rest.into_iter().map(|t| t.1));
        let n = these.len();
        let new: Things = if up { rest.chain(these).collect() } else { these.chain(rest).collect() };
        if self.things.iter().zip(&new).any(|(a, b)| !Arc::ptr_eq(a, b)) {
            self.mark();
            self.things = new;
        }
        let from = if up { self.things.len() - n } else { 0 };
        (from..from + n).collect()
    }
    pub fn remove(&mut self, which: &[usize]) {
        if !which.is_empty() {
            self.mark();
            let mut n = 0;
            self.things.retain(|_| {
                n += 1;
                !which.contains(&(n - 1))
            });
        }
    }
    /// Put copies on top, a little aside. Says which they are.
    pub fn double(&mut self, which: &[usize], by: P) -> Vec<usize> {
        let these: Things = which.iter().filter_map(|i| self.things.get(*i)).cloned().collect();
        self.put(&these, by)
    }
    /// The same with things from anywhere.
    pub fn put(&mut self, these: &[Arc<Thing>], by: P) -> Vec<usize> {
        let new: Things = these.iter().map(|t| Thing::new(Item { of: None, ..t.item.moved(by) })).collect();
        if new.is_empty() {
            return vec![];
        }
        self.mark();
        let n = self.things.len();
        self.things.extend(new);
        (n..self.things.len()).collect()
    }
}

/// The pages of the board. There is always one.
#[derive(Clone, Debug)]
pub struct Book {
    pub pages: Vec<Page>,
    pub now: usize,
}
impl Default for Book {
    fn default() -> Self {
        Self { pages: vec![Page::default()], now: 0 }
    }
}
#[derive(Serialize)]
struct Out<'a> {
    now: usize,
    pages: Vec<OutPage<'a>>,
}
#[derive(Serialize)]
struct OutPage<'a> {
    pan: P,
    level: i32,
    items: Vec<&'a Item>,
}
#[derive(Default, Deserialize)]
#[serde(default)]
struct In {
    now: usize,
    pages: Vec<InPage>,
}
#[derive(Default, Deserialize)]
#[serde(default)]
struct InPage {
    pan: P,
    level: i32,
    /// One that a later version adds does not take the others along.
    items: Vec<serde_json::Value>,
}
impl Book {
    pub fn page(&self) -> &Page {
        &self.pages[self.now]
    }
    pub fn page_mut(&mut self) -> &mut Page {
        &mut self.pages[self.now]
    }
    /// A new page after this one. An empty one is as good as new.
    pub fn insert(&mut self) {
        if !self.page().things.is_empty() {
            self.now += 1;
            self.pages.insert(self.now, Page::default());
        }
    }
    pub fn turn(&mut self, by: isize) -> bool {
        let to = self.now.saturating_add_signed(by).min(self.pages.len() - 1);
        std::mem::replace(&mut self.now, to) != to
    }
    /// As it is kept. Empty pages are not, except the one that is open.
    pub fn write(&self) -> String {
        let kept = |i: &usize| *i == self.now || !self.pages[*i].things.is_empty();
        let all: Vec<usize> = (0..self.pages.len()).filter(kept).collect();
        let page = |i: &usize| {
            let p = &self.pages[*i];
            OutPage { pan: p.pan, level: p.level, items: p.things.iter().map(|t| &t.item).collect() }
        };
        let out = Out { now: all.iter().position(|i| *i == self.now).unwrap_or(0), pages: all.iter().map(page).collect() };
        serde_json::to_string(&out).unwrap_or_default()
    }
    /// Nothing, if that is not a board.
    pub fn read(text: &str) -> Option<Book> {
        let f: In = serde_json::from_str(text).ok()?;
        let page = |p: InPage| Page {
            things: p.items.into_iter().filter_map(|v| serde_json::from_value::<Item>(v).ok()).filter(Item::sound).map(Thing::new).collect(),
            pan: if p.pan.0.abs() < 1e7 && p.pan.1.abs() < 1e7 { p.pan } else { (0.0, 0.0) },
            level: p.level.clamp(FAR, NEAR),
            old: true,
            ..Default::default()
        };
        let pages: Vec<Page> = f.pages.into_iter().map(page).collect();
        if pages.is_empty() {
            return Some(Book::default());
        }
        Some(Book { now: f.now.min(pages.len() - 1), pages })
    }
}

/// Between the lines of the paper, in units of the board. Seen from afar there are fewer of them.
pub fn step(zoom: f32) -> f32 {
    let mut s = 32.0;
    while s * zoom < 16.0 {
        s *= 2.0;
    }
    s
}
/// Fewer parts that cover the same, where two of them together are hardly more than each alone. Never more than a dozen.
pub fn merged(mut all: Vec<Rect>) -> Vec<Rect> {
    let area = |r: &Rect| r.w * r.h;
    let mut i = 0;
    while i < all.len() {
        let near = (i + 1..all.len()).find(|j| area(&join(all[i], all[*j])) <= 1.15 * (area(&all[i]) + area(&all[*j])));
        match near {
            Some(j) => {
                let other = all.swap_remove(j);
                all[i] = join(all[i], other);
                // It may touch one now that was looked at before.
                i = 0;
            }
            None => i += 1,
        }
    }
    if all.len() > 12 {
        all = all.into_iter().reduce(join).into_iter().collect();
    }
    all
}
/// What is uncovered at the edges of a window when everything in it moves by `d`.
pub fn uncovered((w, h): P, d: P) -> Vec<Rect> {
    let side = |d: f32, len: f32| if d > 0.0 { (0.0, d.min(len)) } else { ((len + d).max(0.0), (-d).min(len)) };
    let (x, y) = (side(d.0, w), side(d.1, h));
    [rect(x.0, 0.0, x.1, h), rect(0.0, y.0, w, y.1)].into_iter().filter(|r| r.w > 0.0 && r.h > 0.0).collect()
}
/// Where the axes cross on the paper that has some.
pub const CROSS: P = (640.0, 384.0);
/// Numbers to write along an axis from `a` to `b`, about `n` of them, and how many places they need.
pub fn ticks(a: f32, b: f32, n: f32) -> (Vec<f32>, usize) {
    let rough = ((b - a) / n.max(1.0)).max(1e-6);
    let ten = 10f32.powi(rough.log10().floor() as i32);
    let s = [1.0, 2.0, 5.0, 10.0].map(|k| k * ten).into_iter().find(|s| *s >= rough * 0.999).unwrap_or(10.0 * ten);
    let places = (-(s.log10() + 1e-4).floor()).max(0.0) as usize;
    let (first, last) = ((a / s - 1e-3).ceil() as i64, (b / s + 1e-3).floor() as i64);
    ((first..=last.min(first + 60)).map(|i| i as f32 * s).collect(), places)
}
/// The box after one of its edges or corners was pulled. `grip`: which, from -1 to 1 in both directions. With `keep`, its sides stay as they
/// are to each other. It never turns over, and nothing gets smaller than `least`.
pub fn pulled(r: Rect, grip: (i8, i8), by: P, keep: bool, least: f32) -> Rect {
    let side = |g: i8, len: f32, by: f32| (len + g as f32 * by).max(least.min(len));
    let (mut w, mut h) = (side(grip.0, r.w, by.0), side(grip.1, r.h, by.1));
    if keep {
        let k = match (grip.0 != 0, grip.1 != 0) {
            (true, false) => w / r.w.max(1e-3),
            (false, true) => h / r.h.max(1e-3),
            _ => (w / r.w.max(1e-3)).max(h / r.h.max(1e-3)),
        };
        (w, h) = (r.w * k, r.h * k);
    }
    rect(if grip.0 < 0 { r.right() - w } else { r.x }, if grip.1 < 0 { r.bottom() - h } else { r.y }, w, h)
}
/// Full precision would only make the file larger.
pub fn tidy(p: P) -> P {
    let r = |v: f32| (v * 8.0).round() / 8.0;
    (r(p.0), r(p.1))
}
/// A line without the points that say nothing: where it goes straight on, every second or third is enough. Bends keep all of theirs.
/// `zoom`: how near the board was when it was drawn.
pub fn slim(v: &[P], zoom: f32) -> Vec<P> {
    let mut v = v.to_vec();
    for far in [7.0, 14.0].map(|f| f / zoom.max(0.1)) {
        if v.len() < 6 {
            break;
        }
        let bend = |i: usize| {
            let (a, b, c) = (v[i - 1], v[i], v[i + 1]);
            let (p, q) = ((b.0 - a.0, b.1 - a.1), (c.0 - b.0, c.1 - b.1));
            (p.0 * q.1 - p.1 * q.0).abs().atan2(p.0 * q.0 + p.1 * q.1)
        };
        let calm: Vec<bool> = (0..v.len()).map(|i| i > 0 && i + 1 < v.len() && bend(i) < 0.13).collect();
        let mut out = vec![v[0], v[1]];
        let mut dropped = false;
        for i in 2..v.len() - 2 {
            let gone = !dropped && calm[i - 1] && calm[i] && calm[i + 1] && dist(v[i - 1], v[i + 1]) < far;
            if !gone {
                out.push(v[i]);
            }
            dropped = gone;
        }
        out.extend(&v[v.len() - 2..]);
        v = out;
    }
    v
}
/// The end of a line from `a` that is level, upright or halfway between.
pub fn straight(a: P, b: P) -> P {
    let turn = std::f32::consts::FRAC_PI_4;
    let k = ((b.1 - a.1).atan2(b.0 - a.0) / turn).round() * turn;
    let l = (b.0 - a.0) * k.cos() + (b.1 - a.1) * k.sin();
    (a.0 + l * k.cos(), a.1 + l * k.sin())
}
/// The other corner of a square or a circle.
pub fn even(a: P, b: P) -> P {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let s = dx.abs().max(dy.abs());
    (a.0 + s.copysign(dx), a.1 + s.copysign(dy))
}

/// What somebody wanted to draw: a line, a box, an ellipse, a triangle or a diamond. Nothing if it looks like none of them.
pub fn recognise(v: &[P]) -> Option<Shape> {
    let (first, last) = (*v.first()?, *v.last()?);
    let r = around(v);
    let size = r.w.hypot(r.h);
    if size < 28.0 {
        return None;
    }
    // The way without the trembling of the hand, which adds up.
    let (mut long, mut from) = (0.0, first);
    for p in v {
        let d = dist(from, *p);
        if d > size * 0.05 {
            (long, from) = (long + d, *p);
        }
    }
    long += dist(from, last);
    let chord = dist(first, last);
    if chord > long * 0.93 && v.iter().all(|p| off(*p, first, last) < chord * 0.05) {
        // Nearly level or upright was meant to be.
        let (dx, dy) = ((last.0 - first.0).abs(), (last.1 - first.1).abs());
        let end = if dy < dx * 0.07 {
            (last.0, first.1)
        } else if dx < dy * 0.07 {
            (first.0, last.1)
        } else {
            last
        };
        return Some(Shape::Line(first, end));
    }
    // The hand rarely ends where it began, or goes a little further.
    if chord > size * 0.28 || r.w < 14.0 || r.h < 14.0 {
        return None;
    }
    let (a, b) = ((r.x, r.y), (r.right(), r.bottom()));
    let round = |c: Vec<P>| (0..=c.len()).map(|i| c[i % c.len()]).collect::<Vec<P>>();
    // Points along the edges, near which there has to be something. Who only drew three sides of a box did not mean the whole.
    let along = |c: &[P]| c.windows(2).flat_map(|w| (0..12).map(move |i| i as f32 / 12.0).map(move |t| (w[0].0 + (w[1].0 - w[0].0) * t, w[0].1 + (w[1].1 - w[0].1) * t))).collect::<Vec<P>>();
    let all = [
        (Shape::Box(a, b), round(corners(r).to_vec()), (0.036, 0.24)),
        (Shape::Ellipse(a, b), oval(r).collect(), (0.036, 0.24)),
        (Shape::Triangle(a, b), round(edges(&Shape::Triangle(a, b)).unwrap_or_default()), (0.026, 0.13)),
        (Shape::Diamond(a, b), round(edges(&Shape::Diamond(a, b)).unwrap_or_default()), (0.026, 0.13)),
    ];
    let error = |c: &[P]| v.iter().map(|p| c.windows(2).map(|w| off(*p, w[0], w[1])).fold(f32::MAX, f32::min)).sum::<f32>() / v.len() as f32 / size;
    let best = all.into_iter().map(|(s, c, most)| (error(&c), s, c, most)).min_by(|p, q| p.0.total_cmp(&q.0))?;
    let points = if matches!(best.1, Shape::Ellipse(..)) { best.2.clone() } else { along(&best.2) };
    let whole = points.iter().all(|q| v.iter().any(|p| dist(*p, *q) < size * (best.3).1));
    (whole && best.0 <= (best.3).0).then_some(best.1)
}

/// The line and the column of a place in a text of several lines.
pub fn row_of(text: &str, caret: usize) -> (usize, usize) {
    text.chars().take(caret).fold((0, 0), |(r, c), x| if x == '\n' { (r + 1, 0) } else { (r, c + 1) })
}
/// The place in the text one line further up or down, or the end of it on that side.
pub fn beside(text: &str, caret: usize, by: isize) -> usize {
    let (row, col) = row_of(text, caret);
    let lines: Vec<usize> = text.split('\n').map(|l| l.chars().count()).collect();
    match row.checked_add_signed(by) {
        None => 0,
        Some(to) if to >= lines.len() => text.chars().count(),
        Some(to) => lines[..to].iter().map(|n| n + 1).sum::<usize>() + col.min(lines[to]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(shape: Shape) -> Item {
        Item { ink: 1, width: 4.0, fill: false, style: Style::Solid, shape, of: None }
    }
    /// A hand that is not quite steady.
    fn drawn(f: impl Fn(f32) -> P, wobble: f32) -> Vec<P> {
        (0..=80)
            .map(|i| {
                let p = f(i as f32 / 80.0);
                (p.0 + (i as f32 * 1.7).sin() * wobble, p.1 + (i as f32 * 2.3).cos() * wobble)
            })
            .collect()
    }
    fn around_box(w: f32, h: f32) -> impl Fn(f32) -> P {
        move |t| {
            let d = t * 2.0 * (w + h);
            if d < w {
                (d, 0.0)
            } else if d < w + h {
                (w, d - w)
            } else if d < 2.0 * w + h {
                (2.0 * w + h - d, h)
            } else {
                (0.0, 2.0 * (w + h) - d)
            }
        }
    }

    #[test]
    fn rough_shapes_become_neat_ones() {
        let s = |v: Vec<P>| recognise(&v);
        assert!(matches!(s(drawn(|t| (t * 300.0, t * 120.0), 1.5)), Some(Shape::Line(..))));
        // Nearly level is level.
        let Some(Shape::Line(a, b)) = s(drawn(|t| (t * 300.0, t * 9.0), 1.0)) else { panic!() };
        assert_eq!(a.1, b.1);
        let Some(Shape::Box(a, b)) = s(drawn(around_box(220.0, 130.0), 3.0)) else { panic!() };
        assert!(dist(a, (0.0, 0.0)) < 6.0 && dist(b, (220.0, 130.0)) < 6.0);
        let circle = |t: f32| (100.0 + 80.0 * (t * 6.6).cos(), 100.0 + 80.0 * (t * 6.6).sin());
        assert!(matches!(s(drawn(circle, 3.0)), Some(Shape::Ellipse(..))));
        assert!(matches!(s(drawn(|t| (200.0 * (t * 6.1).cos(), 60.0 * (t * 6.1).sin()), 3.0)), Some(Shape::Ellipse(..))));
        // Writing, a wave, three sides of a box and a dot stay as they are.
        assert_eq!(s(drawn(|t| (t * 300.0, (t * 30.0).sin() * 40.0), 0.0)), None);
        assert_eq!(s(drawn(|t| (100.0 * (t * 25.0).sin(), 60.0 * (t * 17.0).cos()), 0.0)), None);
        let triangle = |t: f32| {
            if t < 0.33 {
                (t * 600.0, 200.0)
            } else if t < 0.66 {
                (200.0 - (t - 0.33) * 300.0, 200.0 - (t - 0.33) * 600.0)
            } else {
                ((1.0 - t) * 300.0, (t - 0.66) * 588.0)
            }
        };
        assert!(matches!(s(drawn(triangle, 1.0)), Some(Shape::Triangle(..))));
        assert_eq!(s(drawn(|t| around_box(200.0, 200.0)(t * 0.74), 1.0)), None);
        assert_eq!(s(vec![(5.0, 5.0), (8.0, 9.0)]), None);
        assert_eq!(s(vec![]), None);
    }
    #[test]
    fn triangles_and_diamonds_are_known_too() {
        let path = |c: Vec<P>| {
            drawn(
                move |t| {
                    let at = t * c.len() as f32;
                    let i = (at as usize).min(c.len() - 1);
                    let (a, b, k) = (c[i], c[(i + 1) % c.len()], at - i as f32);
                    (a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k)
                },
                2.0,
            )
        };
        let (a, b) = ((10.0, 20.0), (210.0, 190.0));
        for s in [Shape::Triangle(a, b), Shape::Diamond(a, b)] {
            let got = recognise(&path(edges(&s).unwrap()));
            assert!(matches!((&s, &got), (Shape::Triangle(..), Some(Shape::Triangle(..))) | (Shape::Diamond(..), Some(Shape::Diamond(..)))), "{s:?}: {got:?}");
        }
        // Inside counts only when there is something in it.
        let t = item(Shape::Triangle(a, b));
        assert!(!t.near((110.0, 150.0), 1.0) && Item { fill: true, ..t.clone() }.near((110.0, 150.0), 1.0) && !Item { fill: true, ..t }.near((20.0, 40.0), 1.0));
    }
    #[test]
    fn a_line_with_fewer_points_looks_the_same() {
        let v: Vec<P> = (0..400).map(|i| i as f32 * 0.03).map(|t| (t * 60.0, (t * 2.0).sin() * 50.0)).chain([(730.0, 0.0), (735.0, 40.0), (740.0, 80.0), (745.0, 120.0)]).collect();
        let w = slim(&v, 1.0);
        assert!(w.len() * 2 < v.len() && w[0] == v[0] && w.last() == v.last(), "{} of {}", w.len(), v.len());
        assert!(v.iter().all(|p| w.windows(2).any(|q| off(*p, q[0], q[1]) < 0.35)));
        // Corners keep all they have.
        let c: Vec<P> = (0..20).map(|i| (i as f32 * 3.0, 0.0)).chain((0..20).map(|i| (57.0, i as f32 * 3.0 + 3.0))).collect();
        let d = slim(&c, 1.0);
        assert!([(54.0, 0.0), (57.0, 0.0), (57.0, 3.0)].iter().all(|p| d.contains(p)));
        assert_eq!(slim(&[(1.0, 2.0)], 1.0), [(1.0, 2.0)]);
        // From nearby, less may be left out.
        assert!(slim(&v, 4.0).len() > w.len());
    }
    #[test]
    fn things_can_be_made_larger() {
        let text = Item { width: 4.0, ..item(Shape::Text { at: (100.0, 50.0), text: "a".into(), size: (40.0, 30.0) }) };
        let (from, to) = (rect(100.0, 50.0, 100.0, 60.0), rect(100.0, 50.0, 200.0, 120.0));
        let t = text.scaled(from, to);
        assert!((text_size(t.width) - 48.0).abs() < 0.01 && matches!(t.shape, Shape::Text { size: (80.0, 60.0), at: (100.0, 50.0), .. }), "{t:?}");
        assert_eq!(item(Shape::Line((150.0, 80.0), (200.0, 110.0))).scaled(from, to).shape, Shape::Line((200.0, 110.0), (300.0, 170.0)));
        // A line that is level has no height to be made larger.
        let flat = rect(0.0, 10.0, 50.0, 0.0);
        assert!(item(Shape::Line((0.0, 10.0), (50.0, 10.0))).scaled(flat, rect(0.0, 10.0, 90.0, 0.0)).sound());
    }
    #[test]
    fn a_frame_is_pulled_at_its_edges_and_corners() {
        let r = rect(100.0, 100.0, 80.0, 40.0);
        assert_eq!(pulled(r, (1, 1), (20.0, 10.0), false, 8.0), rect(100.0, 100.0, 100.0, 50.0));
        assert_eq!(pulled(r, (-1, 0), (20.0, 99.0), false, 8.0), rect(120.0, 100.0, 60.0, 40.0));
        assert_eq!(pulled(r, (1, 1), (80.0, 0.0), true, 8.0), rect(100.0, 100.0, 160.0, 80.0));
        assert_eq!(pulled(r, (-1, -1), (0.0, -40.0), true, 8.0), rect(20.0, 60.0, 160.0, 80.0));
        // Past the other side it stays small.
        assert_eq!(pulled(r, (1, 1), (-500.0, -500.0), false, 8.0), rect(100.0, 100.0, 8.0, 8.0));
    }
    #[test]
    fn axes_get_round_numbers() {
        assert_eq!(ticks(-5.0, 5.0, 5.0), (vec![-4.0, -2.0, 0.0, 2.0, 4.0], 0));
        assert_eq!(ticks(0.0, 1.0, 5.0).1, 1);
        let (v, n) = ticks(-0.013, 0.021, 4.0);
        assert!(n == 2 && v.len() == 4 && (v[3] - 0.02).abs() < 1e-6, "{v:?} {n}");
        assert_eq!(ticks(0.0, 40.0, 4.0), (vec![0.0, 10.0, 20.0, 30.0, 40.0], 0));
    }
    #[test]
    fn things_can_be_laid_over_and_under_others() {
        let mut p = Page::default();
        (0..4).for_each(|i| p.add(item(Shape::Line((i as f32, 0.0), (i as f32, 9.0)))));
        let order = |p: &Page| p.things.iter().map(|t| if let Shape::Line(a, _) = t.item.shape { a.0 as i32 } else { -1 }).collect::<Vec<_>>();
        assert_eq!((p.raise(&[0, 2], true), order(&p)), (vec![2, 3], vec![1, 3, 0, 2]));
        assert_eq!((p.raise(&[3], false), order(&p)), (vec![0], vec![2, 1, 3, 0]));
        // What lies there already is no step.
        let n = p.past.len();
        assert!(p.raise(&[0], false) == [0] && p.past.len() == n && p.undo() && order(&p) == [1, 3, 0, 2]);
    }
    #[test]
    fn parts_that_lie_on_each_other_become_one() {
        let r = |x: f32| rect(x, 0.0, 10.0, 10.0);
        assert_eq!(merged(vec![r(0.0), r(50.0), r(4.0), r(8.0)]), [rect(0.0, 0.0, 18.0, 10.0), r(50.0)]);
        assert_eq!(merged(vec![]), []);
        assert_eq!(merged((0..20).map(|i| r(i as f32 * 50.0)).collect()), [rect(0.0, 0.0, 960.0, 10.0)]);
        assert_eq!(uncovered((100.0, 50.0), (5.0, -7.0)), [rect(0.0, 0.0, 5.0, 50.0), rect(0.0, 43.0, 100.0, 7.0)]);
        assert_eq!(uncovered((100.0, 50.0), (0.0, 200.0)), [rect(0.0, 0.0, 100.0, 50.0)]);
    }
    #[test]
    fn copies_can_go_to_another_page() {
        let (mut p, mut q) = (Page::default(), Page::default());
        p.add(Item { of: Some(7), ..item(Shape::Line((0.0, 0.0), (9.0, 9.0))) });
        assert_eq!(q.put(&p.things, (1.0, 2.0)), [0]);
        assert!(q.things[0].item.shape == Shape::Line((1.0, 2.0), (10.0, 11.0)) && q.things[0].item.of.is_none() && q.undo() && q.things.is_empty());
    }
    #[test]
    fn every_step_can_be_taken_back() {
        let mut p = Page::default();
        assert!(!p.undo() && !p.redo());
        p.add(item(Shape::Line((0.0, 0.0), (100.0, 0.0))));
        p.add(item(Shape::Box((0.0, 50.0), (100.0, 90.0))));
        let two = p.things.clone();
        // One stroke of the eraser is one step, however much it takes.
        assert!(p.erase((50.0, -20.0), (50.0, 20.0), 5.0, true).is_some());
        assert!(p.erase((50.0, 20.0), (50.0, 60.0), 5.0, false).is_some());
        assert!(p.things.is_empty() && p.undo());
        assert_eq!(p.things, two);
        assert!(p.redo() && p.things.is_empty() && !p.redo());
        p.undo();
        p.clear();
        assert!(p.can_undo() && !p.can_redo() && p.undo());
        assert_eq!(p.things, two);
        p.remove(&[0]);
        assert_eq!(p.things, two[1..]);
        for _ in 0..2 * STEPS {
            p.mark();
        }
        assert_eq!(p.past.len(), STEPS);
        // Clearing an empty page is nothing to take back.
        let mut e = Page::default();
        e.clear();
        e.remove(&[]);
        assert!(!e.can_undo());
    }
    #[test]
    fn the_eraser_misses_nothing_on_a_fast_way() {
        let mut p = Page::default();
        p.add(item(Shape::Pen(vec![(500.0, 0.0), (500.0, 100.0)])));
        assert_eq!(p.erase((0.0, 200.0), (1000.0, 200.0), 6.0, true), None);
        assert!(p.erase((0.0, 50.0), (1000.0, 50.0), 6.0, true).is_some());
        assert!(p.things.is_empty());
    }
    #[test]
    fn a_click_finds_the_uppermost_thing_it_touches() {
        let mut p = Page::default();
        p.add(Item { fill: true, ..item(Shape::Box((0.0, 0.0), (100.0, 100.0))) });
        p.add(item(Shape::Ellipse((20.0, 20.0), (80.0, 80.0))));
        assert_eq!(p.hit((50.0, 20.0), 3.0), Some(1));
        // The ellipse is hollow; the box below is not.
        assert_eq!(p.hit((50.0, 50.0), 3.0), Some(0));
        assert_eq!(p.hit((120.0, 50.0), 3.0), None);
        p.add(item(Shape::Text { at: (200.0, 0.0), text: "Hello".into(), size: (60.0, 24.0) }));
        assert_eq!(p.hit((230.0, 12.0), 3.0), Some(2));
        assert_eq!(p.within(rect(-10.0, -10.0, 150.0, 150.0)), [0, 1]);
        let new = p.double(&[1, 9], (10.0, 10.0));
        assert_eq!(new, [3]);
        assert_eq!(p.things[3].item.shape, Shape::Ellipse((30.0, 30.0), (90.0, 90.0)));
        p.change(&new, |i| Item { ink: 5, ..i.clone() });
        assert_eq!((p.things[3].item.ink, p.things[1].item.ink), (5, 1));
    }
    #[test]
    fn what_is_painted_lies_within_the_bounds() {
        let b = item(Shape::Arrow((0.0, 0.0), (100.0, 0.0))).bounds();
        let [h, k] = head((0.0, 0.0), (100.0, 0.0), 4.0);
        for p in [h, k] {
            assert!(b.contains(p.0, p.1) && p.0 < 100.0, "{p:?}");
        }
        assert!(h.1 * k.1 < 0.0, "one on each side");
        // A highlighter is wider than a pen.
        let at = vec![(0.0, 0.0), (10.0, 0.0)];
        assert!(item(Shape::Marker(at.clone())).bounds().h > item(Shape::Pen(at)).bounds().h);
        // Whichever way it was drawn.
        assert_eq!(item(Shape::Box((10.0, 10.0), (0.0, 0.0))).bounds(), item(Shape::Box((0.0, 0.0), (10.0, 10.0))).bounds());
    }
    #[test]
    fn zooming_keeps_the_place_under_the_pointer() {
        let mut p = Page { pan: (30.0, -80.0), ..Default::default() };
        let at = (400.0, 300.0);
        let under = p.to_board(at);
        for level in [3, 9, 100, -5, -100, 0] {
            p.zoom_to(level, at);
            assert!((FAR..=NEAR).contains(&p.level));
            assert!(dist(p.to_board(at), under) < 0.05, "{level}");
        }
        p.add(item(Shape::Box((-2000.0, 0.0), (3000.0, 900.0))));
        p.fit((1200.0, 800.0), 60.0);
        let r = p.on_screen(p.bounds().unwrap());
        assert!(r.x >= 59.0 && r.right() <= 1141.0 && r.y >= 59.0 && r.bottom() <= 741.0, "{r:?}");
        // Something small is shown as it is.
        let mut p = Page::default();
        p.add(item(Shape::Line((0.0, 0.0), (10.0, 0.0))));
        p.fit((1200.0, 800.0), 60.0);
        assert_eq!(p.level, 0);
        for l in FAR..=NEAR {
            let z = 1.1f32.powi(l);
            assert!((16.0..200.0).contains(&(step(z) * z)), "{l}");
        }
    }
    #[test]
    fn a_book_is_kept_and_read_again() {
        let mut b = Book::default();
        assert!(!b.turn(1) && !b.turn(-1));
        b.insert();
        assert_eq!(b.pages.len(), 1, "an empty page is as good as a new one");
        b.page_mut().add(item(Shape::Pen(vec![(1.5, 2.0), (3.0, 4.0)])));
        b.page_mut().add(item(Shape::Text { at: (0.0, 0.0), text: "Zażółć\n2".into(), size: (60.0, 48.0) }));
        b.insert();
        b.insert();
        assert_eq!((b.pages.len(), b.now), (2, 1));
        b.page_mut().add(item(Shape::Ellipse((0.0, 0.0), (9.0, 9.0))));
        (b.page_mut().pan, b.page_mut().level) = ((5.0, 6.0), -3);
        b.insert();
        assert!(b.turn(-1));
        let back = Book::read(&b.write()).unwrap();
        // The third page was empty and nobody looked at it.
        assert_eq!((back.pages.len(), back.now), (2, 1));
        for (x, y) in back.pages.iter().zip(&b.pages) {
            assert_eq!((&x.things, x.pan, x.level), (&y.things, y.pan, y.level));
        }
        assert!(!back.page().can_undo());
    }
    #[test]
    fn a_strange_file_costs_only_what_is_strange_in_it() {
        assert!(Book::read("not a board").is_none());
        assert_eq!(Book::read("{}").unwrap().pages.len(), 1);
        let odd = r#"{"now":7,"pages":[{"level":999,"items":[
            {"ink":2,"width":4.0,"shape":{"line":[[0.0,0.0],[5.0,5.0]]}},
            {"ink":2,"width":4.0,"shape":{"hologram":[1]}},
            {"ink":2,"width":4.0,"shape":{"pen":[]}},
            {"ink":2,"width":-1.0,"shape":{"line":[[0.0,0.0],[5.0,5.0]]}},
            {"ink":2,"width":4.0,"shape":{"line":[[0.0,1e30],[5.0,5.0]]}}]}]}"#;
        let b = Book::read(odd).unwrap();
        assert_eq!((b.now, b.page().things.len(), b.page().level), (0, 1, NEAR));
        let o = Options::read(r#"{"ink":200,"width":99,"paper":"grid"}"#);
        assert_eq!((o.ink, o.width, o.paper, o.steady), (INKS - 1, 4, Paper::Grid, true));
        assert_eq!(Options::read("?"), Options::default());
        let mine = Options { tool: Tool::Arrow, neat: true, ..Default::default() };
        assert_eq!(Options::read(&serde_json::to_string(&mine).unwrap()), mine);
    }
    #[test]
    fn shift_makes_lines_straight_and_boxes_square() {
        assert_eq!(straight((0.0, 0.0), (100.0, 8.0)).1, 0.0);
        let (x, y) = straight((0.0, 0.0), (100.0, 90.0));
        assert!((x - y).abs() < 0.01 && x > 90.0);
        assert_eq!(even((0.0, 0.0), (-30.0, 50.0)), (-50.0, 50.0));
    }
    #[test]
    fn the_caret_goes_from_line_to_line() {
        let t = "one\nlonger\n\nx";
        assert_eq!((row_of(t, 0), row_of(t, 5), row_of(t, 11)), ((0, 0), (1, 1), (2, 0)));
        assert_eq!(beside(t, 9, -1), 3, "a shorter line ends earlier");
        assert_eq!(beside(t, 2, 1), 6);
        assert_eq!((beside(t, 2, -1), beside(t, 12, 1)), (0, 13));
    }
    #[test]
    fn every_colour_can_be_seen_and_every_tool_has_a_key() {
        for g in Ground::ALL {
            for n in 0..INKS {
                assert!(ink(n, g.dark()).contrast(g.color()) > 1.9, "{g:?} {n}");
            }
        }
        let keys: std::collections::HashSet<char> = Tool::ALL.iter().map(|t| t.key()).collect();
        assert_eq!(keys.len(), Tool::ALL.len());
    }
}

//! Answers on the whiteboard: which lines of a page ask for something, and where the answer to each belongs.
use crate::board::{Item, Page, Shape, Style, Thing, CARD, P};
use crate::convert;
use crate::hand::{self, Hand, Line, Memory, Second, Stroke};
use crate::maths::{self, Graph};
use std::collections::HashMap;
use std::sync::Arc;

/// The answer to one line.
#[derive(Clone, Debug, PartialEq)]
pub struct Sum {
    /// Which line this is: the same as long as nothing in it changes or moves.
    pub of: u64,
    pub text: String,
    /// What the formula looks like, instead of a text.
    pub graph: Option<Graph>,
    /// The answer with the way to it, line by line, if there is one worth showing.
    pub steps: Option<String>,
    /// What was read.
    pub name: String,
    /// Where it begins, and the middle of its height.
    pub at: P,
    /// How large its letters are.
    pub size: f32,
    pub ink: u8,
}
/// The colours of an answer: blue, or green next to something blue; right, and wrong.
const INK: u8 = 5;
const OTHER: u8 = 4;
const WRONG: u8 = 1;
/// More than this on a page is a drawing.
const MOST: usize = 4000;

/// Whether a typed line may ask for something.
fn asks(line: &str) -> bool {
    line.contains(['=', '<', '>', '≤', '≥'])
}
/// What of a page can be a question. It goes to another thread, which knows nothing of the page.
pub fn asking(p: &Page) -> Vec<Arc<Thing>> {
    let may = |i: &Item| match &i.shape {
        Shape::Pen(_) | Shape::Line(..) | Shape::Ellipse(..) => !i.fill,
        Shape::Text { text, .. } => i.of.is_none() && asks(text),
        _ => false,
    };
    p.things.iter().filter(|t| may(&t.item)).cloned().collect()
}
/// The points of what is drawn with a pen. Neat shapes were a minus or a nought before.
fn stroke(i: &Item) -> Option<Stroke> {
    match &i.shape {
        Shape::Pen(v) => Some(v.clone()),
        Shape::Line(a, b) => Some((0..=8).map(|n| n as f32 / 8.0).map(|t| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)).collect()),
        Shape::Ellipse(a, b) => Some(crate::board::oval(crate::board::between(*a, *b)).collect()),
        _ => None,
    }
}
/// The same number for the same points on every computer and in every version, as it is kept in a file.
fn name(points: impl Iterator<Item = P>, more: &str) -> u64 {
    let bytes = points.flat_map(|p| [p.0.to_bits(), p.1.to_bits()]).flat_map(u32::to_le_bytes);
    bytes.chain(more.bytes()).fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

/// `v` and `V` are one letter if only one of them has a value: nobody writes both equally high all the time.
fn alike(says: &mut [(String, bool)]) {
    for c in ['c', 'p', 's', 'u', 'v', 'w', 'z'] {
        let large = c.to_ascii_uppercase();
        let alone = |s: &str, c: char| {
            let v: Vec<char> = s.chars().collect();
            (0..v.len()).any(|i| v[i] == c && !(i > 0 && v[i - 1].is_ascii_alphabetic() && v.get(i + 1).is_some_and(|n| n.is_ascii_alphabetic())))
        };
        let given = |c: char| says.iter().any(|s| s.0.strip_prefix(c).is_some_and(|r| r.starts_with('=') && r.len() > 1));
        let there = |c: char| says.iter().any(|s| s.1 && alone(&s.0, c));
        if !there(c) || !there(large) || given(c) == given(large) {
            continue;
        }
        let (from, to) = if given(c) { (large, c) } else { (c, large) };
        for s in says.iter_mut().filter(|s| s.1) {
            let v: Vec<char> = s.0.chars().collect();
            let word = |i: usize| ["sin", "cos", "cot", "csc", "sec", "exp", "abs"].iter().any(|w| (0..3).any(|k| i >= k && v[i - k..].iter().take(3).collect::<String>() == *w));
            s.0 = (0..v.len()).map(|i| if v[i] == from && !word(i) { to } else { v[i] }).collect();
        }
    }
}
/// `5 km in miles =`, if that is no sum.
fn units(line: &str, comma: bool) -> Option<String> {
    let q = line.trim_end().strip_suffix('=')?;
    if q.contains('=') || !q.contains(char::is_alphabetic) {
        return None;
    }
    let (v, unit) = convert::convert(q.trim(), comma)?;
    let v = convert::show(v);
    Some(format!("{} {unit}", if comma { v.replace('.', ",") } else { v }))
}

/// A line written by hand, as it was looked at last.
#[derive(Clone, Debug, PartialEq)]
pub struct Read {
    pub of: u64,
    pub r: crate::Rect,
    /// What it says, as one would type it; nothing if it made no sense.
    pub text: Option<String>,
}

/// Remembers what lines say, so that only new ones have to be read.
#[derive(Default)]
pub struct Solver {
    read: HashMap<u64, Option<String>>,
    know: Memory,
    /// The lines of the page, with their strokes.
    lines: Vec<(Read, Vec<Stroke>, Line)>,
}
impl Solver {
    /// One that knows somebody's hand.
    pub fn with(hand: Hand) -> Solver {
        Solver { know: Memory::with(hand), ..Solver::default() }
    }
    /// Forget the hand that was known, and take this one.
    pub fn knows(&mut self, hand: Hand) {
        self.know = Memory::with(hand);
    }
    /// Everything on the page that was read, or should have been.
    pub fn lines(&self) -> Vec<Read> {
        self.lines.iter().map(|l| l.0.clone()).collect()
    }
    /// Somebody says what a line really says. All lines are read again with what that teaches. Gives what is to be kept of it.
    pub fn teach(&mut self, of: u64, says: &str) -> Option<Hand> {
        let (_, strokes, line) = self.lines.iter().find(|l| l.0.of == of)?;
        self.know.teach(strokes, line, says);
        self.read.clear();
        Some(self.know.hand())
    }
    /// What somebody has written there, as text: sums as they would be typed, and everything else as `words` reads it.
    pub fn text(&self, things: &[Arc<Thing>], second: Option<Second>, words: impl Fn(&[Stroke]) -> Vec<(String, crate::Rect)>) -> String {
        let strokes: Vec<Stroke> = things.iter().filter_map(|t| stroke(&t.item)).collect();
        if strokes.is_empty() || strokes.len() > MOST {
            return String::new();
        }
        let mut done = vec![false; strokes.len()];
        let mut all = vec![];
        for l in hand::lines(&strokes) {
            if let Some(t) = hand::recall(&strokes, &l, second, &self.know).filter(|t| maths::makes_sense(t)) {
                l.strokes.iter().for_each(|i| done[*i] = true);
                all.push((maths::written(&t), l.r));
            }
        }
        let rest: Vec<Stroke> = strokes.into_iter().zip(done).filter(|s| !s.1).map(|s| s.0).collect();
        if !rest.is_empty() {
            all.extend(words(&rest));
        }
        hand::set(&all)
    }
    pub fn solve(&mut self, things: &[Arc<Thing>], comma: bool, second: Option<Second>) -> Vec<Sum> {
        let (strokes, inks): (Vec<Stroke>, Vec<u8>) = things.iter().filter_map(|t| Some((stroke(&t.item)?, t.item.ink))).unzip();
        // What each line says, and whether it was written by hand.
        let mut says: Vec<(String, bool)> = vec![];
        let mut asked: Vec<Sum> = vec![];
        let mut ask = |of: u64, at: P, size: f32, blue: bool, text: String, hand: bool| {
            asked.push(Sum { of, text: String::new(), graph: None, steps: None, name: text.clone(), at, size, ink: if blue { OTHER } else { INK } });
            says.push((text, hand));
        };
        let before = std::mem::take(&mut self.read);
        self.lines.clear();
        for l in if strokes.len() > MOST { vec![] } else { hand::lines(&strokes) } {
            let of = name(l.strokes.iter().flat_map(|i| strokes[*i].iter().copied()), "");
            let read = before.get(&of).cloned().unwrap_or_else(|| hand::recall(&strokes, &l, second, &self.know));
            self.read.insert(of, read.clone());
            let own: Vec<Stroke> = l.strokes.iter().map(|i| strokes[*i].clone()).collect();
            let known = Read { of, r: l.r, text: read.as_deref().map(maths::written) };
            self.lines.push((known, own, Line { strokes: (0..l.strokes.len()).collect(), ..l.clone() }));
            let Some(text) = read else { continue };
            let blue = l.strokes.iter().filter(|i| inks[**i] == INK).count() * 2 > l.strokes.len();
            let at = (l.r.right() + l.tall * 0.45, l.equals.cy());
            // As large as the digits, without the smaller signs between them. Those of a font are about seven tenths of its size.
            let mut high: Vec<f32> = l.strokes.iter().map(|i| crate::board::around(&strokes[*i]).h).filter(|h| (0.85..1.8).contains(&(h / l.tall))).collect();
            high.sort_by(f32::total_cmp);
            let digit = high.get(high.len() / 2).copied().unwrap_or(l.tall);
            ask(of, at, digit * 1.25, blue, text, true);
        }
        for i in things.iter().map(|t| &t.item) {
            let Shape::Text { at, text, size } = &i.shape else { continue };
            let rows = text.split('\n').count() as f32;
            let font = crate::board::text_size(i.width);
            for (n, line) in text.split('\n').enumerate().filter(|l| asks(l.1)) {
                let from = (at.0 + size.0 + font * 0.4 + if i.fill { CARD } else { 0.0 }, at.1 + size.1 * (n as f32 + 0.5) / rows);
                let of = name([*at, (n as f32, font)].into_iter(), line);
                ask(of, from, font, i.ink == INK, line.trim().to_string(), false);
            }
        }
        alike(&mut says);
        let (says, hand): (Vec<String>, Vec<bool>) = says.into_iter().unzip();
        let answer = |(((s, a), said), hand): (((Sum, maths::Answer), &String), bool)| {
            let unit = units(said, comma);
            let steps = (unit.is_none() && a.steps.len() > 1).then(|| a.steps.join("\n"));
            let text = unit.or(a.text);
            if text.is_none() && a.graph.is_none() {
                return None;
            }
            let text = text.unwrap_or_default();
            let ink = if text.starts_with('✓') {
                OTHER
            } else if text.starts_with('✗') {
                WRONG
            } else {
                s.ink
            };
            // As large as handwriting, a long answer would run off the page.
            let size = if hand { s.size * (18.0 / text.chars().count().max(1) as f32).sqrt().clamp(0.5, 1.0) } else { s.size };
            Some(Sum { graph: a.graph.filter(|_| text.is_empty()), text, steps, ink, size, ..s })
        };
        asked.into_iter().zip(maths::answers(&says, comma)).zip(&says).zip(hand).filter_map(answer).collect()
    }
}

/// How large the picture of a formula is, for its letters.
fn picture(size: f32) -> P {
    let w = (size * 8.5).clamp(230.0, 520.0);
    (w.round(), (w * 0.72).round())
}
/// Whether that is what the answer says now, and otherwise the same thing saying it.
fn same(i: &Item, s: &Sum, room: &impl Fn(&str, f32) -> P) -> Option<Item> {
    match (&i.shape, &s.graph) {
        (Shape::Text { text, .. }, None) if *text == s.text || s.steps.as_ref() == Some(text) => None,
        (Shape::Text { text, at, .. }, None) => {
            // Where the way was shown, it still is.
            let now = s.steps.as_ref().filter(|_| text.contains('\n')).unwrap_or(&s.text);
            let sign = [text, &s.text].iter().any(|t| t.starts_with(['✓', '✗']));
            let shape = Shape::Text { at: *at, text: now.clone(), size: room(now, crate::board::text_size(i.width)) };
            Some(Item { shape, ink: if sign { s.ink } else { i.ink }, ..i.clone() })
        }
        (Shape::Graph { x, y, lines, .. }, Some(g)) if (x, y, lines) == (&g.x, &g.y, &g.lines) => None,
        (Shape::Graph { at, size, .. }, Some(g)) => Some(Item { shape: drawn(g, *at, *size, &s.name), ..i.clone() }),
        // A picture where a text was, or the other way round.
        _ => Some(fresh(s, room)),
    }
}
fn drawn(g: &Graph, at: P, size: P, name: &str) -> Shape {
    Shape::Graph { at, size, x: g.x, y: g.y, lines: g.lines.clone(), marks: g.marks.clone(), name: name.to_string() }
}
/// The answer as it is put next to its line.
fn fresh(s: &Sum, room: &impl Fn(&str, f32) -> P) -> Item {
    if let Some(g) = &s.graph {
        let size = picture(s.size);
        let at = (s.at.0 + s.size * 0.5, s.at.1 - size.1 / 2.0);
        return Item { ink: s.ink, width: 4.0, fill: false, style: Style::Solid, shape: drawn(g, at, size, &s.name), of: Some(s.of) };
    }
    let width = ((s.size - crate::board::text_size(0.0)) / 3.0).clamp(0.2, 150.0);
    let size = room(&s.text, crate::board::text_size(width));
    Item { ink: s.ink, width, fill: false, style: Style::Solid, shape: Shape::Text { at: (s.at.0, s.at.1 - size.1 / 2.0), text: s.text.clone(), size }, of: Some(s.of) }
}

/// Put the answers on the page: new ones next to their lines, others in place of what has changed, and none where the line is gone.
/// It is no step of its own, so taking back the last stroke takes its answer along. A line that had one already gets no other: an
/// answer somebody has removed does not come back. With `old`, the page has just been opened, and nothing new is written on it.
/// Says whether anything is different now. `room` measures a text of that size.
pub fn write(p: &mut Page, sums: &[Sum], old: bool, room: impl Fn(&str, f32) -> P) -> bool {
    let mut left: Vec<&Sum> = sums.iter().collect();
    let mut changed = false;
    let mut things = Vec::with_capacity(p.things.len() + sums.len());
    for t in &p.things {
        let Some(of) = t.item.of else {
            things.push(t.clone());
            continue;
        };
        let Some(s) = left.iter().position(|s| s.of == of).map(|i| left.remove(i)) else {
            changed = true;
            continue;
        };
        match same(&t.item, s, &room) {
            Some(new) => {
                things.push(Thing::new(new));
                changed = true;
            }
            None => things.push(t.clone()),
        }
    }
    for s in left {
        if old || p.seen.contains(&s.of) {
            continue;
        }
        changed = true;
        let new = fresh(s, &room);
        // Copied along with its line, it is there already.
        let here = new.bounds();
        let copy = |t: &Arc<Thing>| {
            let alike = match (&t.item.shape, &new.shape) {
                (Shape::Text { text, .. }, Shape::Text { text: other, .. }) => text == other,
                (Shape::Graph { lines, .. }, Shape::Graph { lines: other, .. }) => lines == other,
                _ => false,
            };
            alike && t.item.of.is_none() && t.b.contains(here.cx(), here.cy())
        };
        match things.iter().position(copy) {
            Some(i) => things[i] = Thing::new(Item { of: Some(s.of), ..things[i].item.clone() }),
            None => things.push(Thing::new(new)),
        }
    }
    // Only those that are still there: a line that goes and comes again asks again.
    p.seen = sums.iter().map(|s| s.of).collect();
    if changed {
        p.things = things;
    }
    changed
}

/// The answer with the way to it, or without it again.
pub fn turned(i: &Item, s: &Sum, room: impl Fn(&str, f32) -> P) -> Option<Item> {
    let (Shape::Text { at, text, .. }, Some(steps)) = (&i.shape, &s.steps) else { return None };
    let new = if text.contains('\n') { &s.text } else { steps };
    Some(Item { shape: Shape::Text { at: *at, text: new.clone(), size: room(new, crate::board::text_size(i.width)) }, ..i.clone() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rect;

    fn room(s: &str, size: f32) -> P {
        (s.chars().count() as f32 * size * 0.55, size * 1.33)
    }
    fn pen(v: &[P]) -> Item {
        Item { ink: 0, width: 4.0, fill: false, style: Style::Solid, shape: Shape::Pen(v.to_vec()), of: None }
    }
    fn typed(s: &str, x: f32, y: f32) -> Item {
        Item { ink: 0, width: 4.0, fill: false, style: Style::Solid, shape: Shape::Text { at: (x, y), text: s.into(), size: room(s, 24.0) }, of: None }
    }
    fn texts(p: &Page) -> Vec<String> {
        p.things.iter().filter(|t| t.item.of.is_some()).map(|t| if let Shape::Text { text, .. } = &t.item.shape { text.clone() } else { String::new() }).collect()
    }
    /// `1+1=` in six strokes.
    fn one_and_one(p: &mut Page, x: f32, y: f32) {
        let at = |a: f32, b: f32| (x + a, y + b);
        for v in [[(0.0, 0.0), (1.0, 50.0)], [(40.0, 8.0), (40.0, 42.0)], [(23.0, 25.0), (57.0, 25.0)], [(80.0, 0.0), (81.0, 50.0)], [(110.0, 18.0), (140.0, 18.0)], [(110.0, 31.0), (141.0, 31.0)]] {
            p.add(pen(&v.map(|q| at(q.0, q.1))));
        }
    }
    struct Desk {
        p: Page,
        s: Solver,
    }
    impl Desk {
        fn go(&mut self) -> Vec<String> {
            let sums = self.s.solve(&asking(&self.p), false, None);
            write(&mut self.p, &sums, false, room);
            // Nothing is left to do a second time.
            let sums = self.s.solve(&asking(&self.p), false, None);
            assert!(!write(&mut self.p, &sums, false, room));
            texts(&self.p)
        }
    }
    fn desk() -> Desk {
        Desk { p: Page::default(), s: Solver::default() }
    }
    #[test]
    fn an_answer_stands_next_to_its_line_and_goes_with_it() {
        let mut d = desk();
        one_and_one(&mut d.p, 100.0, 100.0);
        assert_eq!(d.go(), ["2"]);
        let a = d.p.things.last().unwrap().clone();
        assert!(a.b.x > 241.0 && a.b.x < 290.0 && (a.b.cy() - 124.5).abs() < 2.0, "{:?}", a.b);
        // The last stroke is taken back, and the answer with it; then both come again.
        assert!(d.p.undo() && d.p.things.len() == 5 && d.go().is_empty());
        assert!(d.p.redo() && d.go() == ["2"]);
        // Without its line there is no answer.
        d.p.remove(&[0]);
        assert!(d.go().is_empty());
        d.p.undo();
        assert_eq!(d.go(), ["2"]);
    }
    #[test]
    fn a_removed_answer_stays_away_and_a_moved_one_stays_where_it_is() {
        let mut d = desk();
        one_and_one(&mut d.p, 100.0, 100.0);
        d.go();
        d.p.change(&[6], |i| i.moved((0.0, 90.0)));
        let at = d.p.things[6].b;
        assert_eq!(d.go(), ["2"]);
        assert_eq!(d.p.things[6].b, at);
        d.p.remove(&[6]);
        assert!(d.go().is_empty());
        // Another line has one of its own.
        one_and_one(&mut d.p, 100.0, 400.0);
        assert_eq!(d.go(), ["2"]);
        // A line that has moved asks again.
        d.p.change(&[0, 1, 2, 3, 4, 5], |i| i.moved((300.0, 0.0)));
        assert_eq!(d.go().len(), 2);
    }
    #[test]
    fn a_copy_takes_its_answer_along_only_once() {
        let mut d = desk();
        one_and_one(&mut d.p, 100.0, 100.0);
        d.go();
        d.p.double(&[0, 1, 2, 3, 4, 5, 6], (0.0, 300.0));
        assert_eq!(d.go(), ["2", "2"]);
        assert_eq!(d.p.things.len(), 14);
    }
    #[test]
    fn what_is_typed_counts_too() {
        let _g = crate::i18n::alone();
        crate::i18n::set_language("en");
        let mut d = desk();
        d.p.add(typed("a = 5\n3a+1=\nTotal = fine", 50.0, 50.0));
        assert_eq!(d.go(), ["16"]);
        d.p.add(typed("a^2=", 50.0, 300.0));
        assert_eq!(d.go(), ["16", "25"]);
        // A letter has another value: the answers stay and say something else.
        d.p.change(&[0], |_| typed("a = 2\n3a+1=\nTotal = fine", 50.0, 50.0));
        let mut all = d.go();
        all.sort();
        assert_eq!(all, ["4", "7"]);
        d.p.add(typed("2+2=5", 50.0, 500.0));
        assert!(d.go().contains(&"✗  4".to_string()));
    }
    #[test]
    fn writing_becomes_text() {
        let mut p = Page::default();
        for s in crate::hand::sample::write("(1)/(2)+3=", (50.0, 300.0), 50.0, 0.02, 4) {
            p.add(pen(&s));
        }
        // Two strokes that are no sum.
        p.add(pen(&[(50.0, 60.0), (55.0, 90.0), (70.0, 60.0)]));
        p.add(pen(&[(80.0, 60.0), (81.0, 75.0), (80.0, 95.0)]));
        let words = |s: &[Stroke]| {
            assert_eq!(s.len(), 2);
            vec![("Hello".to_string(), rect(50.0, 60.0, 40.0, 35.0))]
        };
        assert_eq!(Solver::default().text(&p.things, None, words), "Hello\n1/2+3=");
        assert_eq!(Solver::default().text(&[], None, |_| vec![]), "");
    }
    #[test]
    fn units_and_inequalities_are_answered_too() {
        let _g = crate::i18n::alone();
        crate::i18n::set_language("en");
        let mut d = desk();
        d.p.add(typed("10 km in miles =\n2x+3 < 7\nif a < b we win", 50.0, 50.0));
        let all = d.go();
        assert!(all.len() == 2 && all[0].starts_with("6.21") && all[1] == "x < 2", "{all:?}");
    }
    #[test]
    fn a_formula_gets_its_picture_and_keeps_its_place() {
        let mut d = desk();
        d.p.add(typed("y = x^2 - 4", 50.0, 50.0));
        d.go();
        let of = |p: &Page| p.things.iter().filter(|t| matches!(t.item.shape, Shape::Graph { .. })).cloned().collect::<Vec<_>>();
        let g = of(&d.p);
        assert!(g.len() == 1 && g[0].b.x > d.p.things[0].b.right(), "{g:?}");
        // Moved and made larger, it shows the new formula there.
        d.p.change(&[1], |i| i.moved((100.0, 300.0)));
        let was = of(&d.p)[0].b;
        d.p.change(&[0], |_| typed("y = x^2 - 4", 50.0, 50.0));
        d.go();
        assert_eq!(of(&d.p)[0].b, was);
        // Once x has a value, there is a number and no picture.
        d.p.add(typed("x = 3", 50.0, 700.0));
        assert_eq!(d.go(), ["y = 5"]);
        assert!(of(&d.p).is_empty());
    }
    #[test]
    fn high_and_low_letters_that_look_alike_are_one() {
        let one = |v: &[&str]| {
            let mut v: Vec<(String, bool)> = v.iter().map(|s| (s.to_string(), true)).collect();
            alike(&mut v);
            v.into_iter().map(|s| s.0).collect::<Vec<_>>()
        };
        assert_eq!(one(&["V=5", "2v="]), ["V=5", "2V="]);
        assert_eq!(one(&["v=5", "cos(0)V="]), ["v=5", "cos(0)v="]);
        // Both have a value, so they are two.
        assert_eq!(one(&["V=5", "v=2", "Vv="]), ["V=5", "v=2", "Vv="]);
        assert_eq!(one(&["C=2", "cos(0)+C="]), ["C=2", "cos(0)+C="]);
    }
    #[test]
    fn a_line_that_comes_back_is_answered_again() {
        let mut d = desk();
        d.p.add(typed("1+2=", 50.0, 50.0));
        assert_eq!(d.go(), ["3"]);
        d.p.change(&[0], |_| typed("1+4=", 50.0, 50.0));
        assert_eq!(d.go(), ["5"]);
        d.p.change(&[0], |_| typed("1+2=", 50.0, 50.0));
        assert_eq!(d.go(), ["3"]);
    }
    #[test]
    fn the_way_to_an_answer_can_be_shown_and_hidden() {
        let mut d = desk();
        d.p.add(typed("2x+3=7", 50.0, 50.0));
        assert_eq!(d.go(), ["x = 2"]);
        let turn = |d: &mut Desk| {
            let s = d.s.solve(&asking(&d.p), false, None).remove(0);
            let new = turned(&d.p.things[1].item, &s, room).unwrap();
            d.p.change(&[1], |_| new.clone());
        };
        turn(&mut d);
        assert_eq!(d.go(), ["2x = 4\nx = 2"]);
        // It stays open while the line changes only what it says.
        turn(&mut d);
        assert_eq!(d.go(), ["x = 2"]);
    }
    #[test]
    fn a_corrected_line_gets_another_answer() {
        let mut d = desk();
        one_and_one(&mut d.p, 100.0, 100.0);
        assert_eq!(d.go(), ["2"]);
        let r = d.s.lines().remove(0);
        assert_eq!(r.text.as_deref(), Some("1+1="));
        assert!(d.s.teach(r.of, "7+1=").is_some() && d.s.teach(1, "5=").is_none());
        assert_eq!(d.go(), ["8"]);
    }
    #[test]
    fn opening_a_page_adds_nothing() {
        let mut d = desk();
        one_and_one(&mut d.p, 100.0, 100.0);
        let sums = d.s.solve(&asking(&d.p), false, None);
        assert!(!write(&mut d.p, &sums, true, room));
        assert!(d.go().is_empty());
    }
    #[test]
    fn a_drawing_asks_for_nothing() {
        let mut d = desk();
        // A house, a road, a wave and two level lines far from each other.
        for v in [
            vec![(0.0, 100.0), (0.0, 200.0), (120.0, 200.0), (120.0, 100.0), (0.0, 100.0)],
            vec![(-10.0, 100.0), (60.0, 30.0), (130.0, 100.0)],
            vec![(-200.0, 230.0), (400.0, 231.0)],
            vec![(-200.0, 270.0), (400.0, 268.0)],
        ] {
            d.p.add(pen(&v));
        }
        d.p.add(pen(&(0..80).map(|i| (200.0 + i as f32 * 3.0, 100.0 + (i as f32 * 0.4).sin() * 20.0)).collect::<Vec<_>>()));
        assert!(d.go().is_empty(), "{:?}", texts(&d.p));
    }
}

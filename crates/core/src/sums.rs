//! Answers on the whiteboard: which lines of a page ask for something, and where the answer to each belongs.
use crate::board::{Item, Page, Shape, Thing, P};
use crate::hand::{self, Second, Stroke};
use crate::{maths, rect};
use std::collections::HashMap;
use std::rc::Rc;

/// The answer to one line.
#[derive(Clone, Debug, PartialEq)]
pub struct Sum {
    /// Which line this is: the same as long as nothing in it changes or moves.
    pub of: u64,
    pub text: String,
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

/// What of a page can be a question. It goes to another thread, which knows nothing of the page.
pub fn asking(p: &Page) -> Vec<Item> {
    let asks = |i: &Item| match &i.shape {
        Shape::Pen(_) | Shape::Line(..) | Shape::Ellipse(..) => !i.fill,
        Shape::Text { text, .. } => i.of.is_none() && text.contains('='),
        _ => false,
    };
    p.things.iter().map(|t| &t.item).filter(|i| asks(i)).cloned().collect()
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

/// Remembers what lines say, so that only new ones have to be read.
#[derive(Default)]
pub struct Solver {
    read: HashMap<u64, Option<String>>,
}
impl Solver {
    pub fn solve(&mut self, items: &[Item], comma: bool, second: Option<Second>) -> Vec<Sum> {
        let drawn: Vec<(Stroke, u8)> = items.iter().filter_map(|i| Some((stroke(i)?, i.ink))).collect();
        let strokes: Vec<Stroke> = drawn.iter().map(|d| d.0.clone()).collect();
        let mut asked: Vec<(Sum, String)> = vec![];
        let before = std::mem::take(&mut self.read);
        for l in if strokes.len() > MOST { vec![] } else { hand::lines(&strokes) } {
            let of = name(l.strokes.iter().flat_map(|i| strokes[*i].iter().copied()), "");
            let says = before.get(&of).cloned().unwrap_or_else(|| hand::read(&strokes, &l, second));
            self.read.insert(of, says.clone());
            let blue = l.strokes.iter().filter(|i| drawn[**i].1 == INK).count() * 2 > l.strokes.len();
            let at = (l.r.right() + l.tall * 0.45, l.equals.cy());
            // As large as the digits, without the smaller signs between them. Those of a font are about seven tenths of its size.
            let mut high: Vec<f32> = l.strokes.iter().map(|i| crate::board::around(&strokes[*i]).h).filter(|h| (0.85..1.8).contains(&(h / l.tall))).collect();
            high.sort_by(f32::total_cmp);
            let digit = high.get(high.len() / 2).copied().unwrap_or(l.tall);
            asked.extend(says.map(|s| (Sum { of, text: String::new(), at, size: digit * 1.25, ink: if blue { OTHER } else { INK } }, s)));
        }
        for i in items {
            let Shape::Text { at, text, size } = &i.shape else { continue };
            let rows = text.split('\n').count() as f32;
            let font = crate::board::text_size(i.width);
            for (n, line) in text.split('\n').enumerate().filter(|l| l.1.contains('=')) {
                let from = (at.0 + size.0 + font * 0.4, at.1 + size.1 * (n as f32 + 0.5) / rows);
                let of = name([*at, (n as f32, font)].into_iter(), line);
                asked.push((Sum { of, text: String::new(), at: from, size: font, ink: if i.ink == INK { OTHER } else { INK } }, line.trim().to_string()));
            }
        }
        let says: Vec<String> = asked.iter().map(|a| a.1.clone()).collect();
        let answer = |((s, _), a): ((Sum, String), Option<String>)| {
            let text = a?;
            let ink = if text.starts_with('✓') {
                OTHER
            } else if text.starts_with('✗') {
                WRONG
            } else {
                s.ink
            };
            Some(Sum { text, ink, ..s })
        };
        asked.into_iter().zip(maths::answers(&says, comma)).filter_map(answer).collect()
    }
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
        match &t.item.shape {
            Shape::Text { text, at, .. } if *text != s.text => {
                let sign = [text, &s.text].iter().any(|t| t.starts_with(['✓', '✗']));
                let shape = Shape::Text { at: *at, text: s.text.clone(), size: room(&s.text, crate::board::text_size(t.item.width)) };
                things.push(Thing::new(Item { shape, ink: if sign { s.ink } else { t.item.ink }, ..t.item.clone() }));
                changed = true;
            }
            _ => things.push(t.clone()),
        }
    }
    for s in left {
        if old || p.seen.contains(&s.of) {
            continue;
        }
        changed = true;
        let width = ((s.size - crate::board::text_size(0.0)) / 3.0).clamp(0.2, 150.0);
        let size = room(&s.text, crate::board::text_size(width));
        let at = (s.at.0, s.at.1 - size.1 / 2.0);
        // Copied along with its line, it is there already.
        let here = rect(at.0, at.1, size.0, size.1);
        let copy = things.iter().position(|t: &Rc<Thing>| matches!(&t.item.shape, Shape::Text { text, .. } if *text == s.text) && t.item.of.is_none() && t.b.contains(here.cx(), here.cy()));
        match copy {
            Some(i) => things[i] = Thing::new(Item { of: Some(s.of), ..things[i].item.clone() }),
            None => things.push(Thing::new(Item { ink: s.ink, width, fill: false, shape: Shape::Text { at, text: s.text.clone(), size }, of: Some(s.of) })),
        }
    }
    // Only those that are still there: a line that goes and comes again asks again.
    p.seen = sums.iter().map(|s| s.of).collect();
    if changed {
        p.things = things;
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn room(s: &str, size: f32) -> P {
        (s.chars().count() as f32 * size * 0.55, size * 1.33)
    }
    fn pen(v: &[P]) -> Item {
        Item { ink: 0, width: 4.0, fill: false, shape: Shape::Pen(v.to_vec()), of: None }
    }
    fn typed(s: &str, x: f32, y: f32) -> Item {
        Item { ink: 0, width: 4.0, fill: false, shape: Shape::Text { at: (x, y), text: s.into(), size: room(s, 24.0) }, of: None }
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

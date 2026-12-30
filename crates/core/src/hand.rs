//! Sums written by hand, as text: `1+2=`, or `(1)/(2)+x^(2)=3` for a fraction and a raised digit.
//!
//! Every sign has a few drawings of how people write it. Which strokes belong to one sign, and which sign that is, is decided
//! together, for the cheapest reading of the whole line; then their places say what is raised, over a bar or under a root.
use crate::board::{around, dist, grow, join, meet, off, P};
use crate::{maths, rect, Rect};
use std::cell::RefCell;
use std::collections::{BinaryHeap, HashMap, HashSet};

mod learn;
pub use learn::{Hand, Own};

pub type Stroke = Vec<P>;
/// Somebody else's idea of what a few strokes are, the best first. For what this one is not sure about.
pub type Second<'a> = &'a dyn Fn(&[&Stroke]) -> Vec<char>;

/// How signs are written, on a grid of ten by ten: strokes of points, with a line between strokes, and how wide it is for its height.
const DRAWINGS: &[(char, f32, &str)] = &[
    ('0', 0.65, "50 20 03 06 29 69 96 93 70 50"),
    ('0', 0.95, "50 20 03 06 29 69 96 93 70 50"),
    ('0', 0.7, "70 30 04 07 39 79 96 93 60 20"),
    ('1', 0.06, "50 59"),
    ('1', 0.4, "03 90 99"),
    ('1', 0.25, "02 90 99"),
    ('1', 0.55, "02 50 59|09 99"),
    ('2', 0.65, "02 20 60 83 75 37 09 99"),
    ('2', 0.65, "12 30 70 92 84 46 09 38 69 99"),
    ('2', 0.7, "01 40 82 65 28 08 17 38 69 98"),
    ('2', 0.8, "02 30 71 73 46 09 59 99"),
    ('3', 0.6, "01 30 70 82 64 34 64 86 88 59 29 07"),
    ('3', 0.6, "00 80 43 74 87 69 29 07"),
    ('3', 0.55, "02 40 82 54 24 64 96 78 39 08"),
    ('4', 0.7, "30 06 96|62 69"),
    ('4', 0.7, "10 05 95|80 89"),
    ('4', 0.7, "69 60 06 96"),
    ('4', 0.75, "20 15 45 95|70 65 59"),
    ('5', 0.65, "10 14 44 75 87 59 19 07|10 90"),
    ('5', 0.65, "90 10 14 54 86 68 29 07"),
    ('5', 0.7, "80 20 14 43 74 87 69 29 08"),
    ('6', 0.6, "70 31 05 08 39 69 87 75 44 16"),
    ('6', 0.6, "50 13 07 39 79 97 65 25 07"),
    ('6', 0.5, "80 32 06 29 69 86 65 26 08"),
    ('7', 0.65, "00 90 39"),
    ('7', 0.65, "00 90 39|24 84"),
    ('7', 0.65, "02 00 90 54 39"),
    ('8', 0.6, "80 40 11 23 64 87 59 29 07 26 64 82 80"),
    ('8', 0.6, "50 11 23 55 87 59 17 35 73 81 50"),
    ('8', 0.6, "50 11 13 44 73 81 50|44 06 18 49 88 96 44"),
    ('9', 0.6, "82 50 11 13 34 63 82|82 79"),
    ('9', 0.6, "82 50 11 13 34 63 82 86 59"),
    ('9', 0.6, "92 60 11 13 45 74 91 96 79 39 17"),
    ('9', 0.55, "82 50 11 13 34 63 81 89"),
    ('+', 1.0, "50 59|04 94"),
    ('+', 0.75, "50 59|05 95"),
    ('+', 1.4, "50 59|05 95"),
    ('x', 0.9, "00 99|90 09"),
    ('x', 0.8, "00 30 69 99|90 60 39 09"),
    ('x', 0.9, "00 43 46 09|90 54 56 99"),
    ('x', 1.1, "01 20 45 78 97|90 45 09"),
    ('(', 0.3, "90 33 36 99"),
    ('(', 0.2, "90 13 16 99"),
    (')', 0.3, "00 63 66 09"),
    (')', 0.2, "00 83 86 09"),
    ('/', 0.55, "90 09"),
    ('/', 0.35, "90 09"),
    ('%', 0.9, "90 09|20 01 13 32 20|76 67 79 98 76"),
    ('π', 1.1, "02 10 90|30 28 19|70 77 99"),
    ('π', 1.1, "01 91|31 28 19|61 67 89"),
    ('π', 1.1, "01 91|31 28|61 68"),
    ('°', 1.0, "50 20 03 06 29 69 96 93 70 50"),
    ('y', 0.7, "00 44|90 09"),
    ('y', 0.75, "00 46|90 57 39 09"),
    ('y', 0.8, "00 45|90 45 28 19 09"),
    ('y', 0.65, "00 12 44 73 80|80 87 59 28"),
    ('y', 0.65, "00 12 44 73 80 87 59 28"),
    ('z', 0.8, "00 90 09 99"),
    ('z', 0.8, "00 90 09 99|24 74"),
    ('a', 0.85, "81 40 05 29 68 82|80 88 99"),
    ('a', 0.85, "81 40 05 29 68 80 87 99"),
    ('b', 0.6, "00 09|05 44 85 88 49 08"),
    ('b', 0.6, "00 08 49 88 85 44 07"),
    ('c', 0.75, "82 40 04 07 49 98"),
    ('d', 0.65, "84 44 06 08 49 78|80 89"),
    ('d', 0.65, "84 44 06 08 49 77 80 89"),
    ('e', 0.9, "05 75 82 40 04 07 49 98"),
    ('f', 0.55, "90 50 33 39|04 84"),
    ('g', 0.55, "82 40 12 14 45 73 81 87 59 18"),
    ('h', 0.6, "00 09|05 44 75 89"),
    ('h', 0.6, "00 09 05 44 75 89"),
    ('k', 0.65, "00 09|83 06 99"),
    ('l', 0.35, "20 28 59 99"),
    ('m', 1.4, "00 09|03 20 40 49|43 60 80 99"),
    ('m', 1.4, "00 09 03 20 40 49 43 60 80 89"),
    ('n', 0.85, "00 09|03 40 70 99"),
    ('n', 0.85, "00 09 03 40 70 89"),
    ('p', 0.55, "00 09|01 50 83 55 05"),
    ('r', 0.7, "00 09|04 40 90"),
    ('r', 0.7, "00 09 04 40 90"),
    ('s', 0.65, "81 40 12 35 75 88 49 08"),
    ('t', 0.6, "40 48 79|03 83"),
    ('t', 0.55, "50 59|02 92"),
    ('u', 0.8, "00 07 49 78 80 89"),
    ('u', 0.8, "00 07 49 88 90"),
    ('v', 0.8, "00 49 90"),
    ('w', 1.3, "00 29 52 79 90"),
    ('A', 0.85, "09 40 89|25 75"),
    ('A', 0.85, "40 09|40 89|25 75"),
    ('E', 0.7, "90 00 09 99|04 74"),
    ('E', 0.7, "00 09|00 90|04 74|09 99"),
    ('F', 0.65, "00 09|00 90|04 74"),
    ('F', 0.65, "90 00 09|04 74"),
    ('R', 0.65, "00 09|00 60 82 55 05|45 99"),
    ('T', 0.8, "00 90|50 59"),
    ('B', 0.65, "00 09|00 60 72 54 04|54 86 78 59 09"),
    ('B', 0.65, "00 09 00 60 72 54 04 54 86 78 59 09"),
    ('D', 0.75, "00 09|00 50 93 96 59 09"),
    ('D', 0.75, "00 09 00 50 93 96 59 09"),
    ('G', 0.85, "82 40 04 07 49 88 85 55"),
    ('H', 0.75, "00 09|90 99|04 94"),
    ('I', 0.5, "50 59|00 90|09 99"),
    ('L', 0.6, "00 09 99"),
    ('M', 1.0, "09 00 47 90 99"),
    ('M', 1.0, "00 09|00 47 90 99"),
    ('N', 0.8, "09 00 99 90"),
    ('N', 0.8, "00 09|00 99 90"),
    ('Q', 0.9, "50 20 03 06 29 69 96 93 70 50|66 99"),
    ('Y', 0.8, "00 44 90|44 49"),
    ('q', 0.55, "81 40 11 13 45 74 82|80 89"),
    ('<', 0.8, "90 04 99"),
    ('<', 0.8, "80 05 98"),
    ('>', 0.8, "00 94 09"),
    ('>', 0.8, "10 95 08"),
    ('≤', 0.8, "80 03 86|09 99"),
    ('≤', 0.8, "80 03 86|18 99"),
    ('≥', 0.8, "10 93 16|09 99"),
    ('≥', 0.8, "10 93 16|08 89"),
    ('∫', 0.4, "91 70 52 47 39 08"),
    ('∫', 0.3, "91 60 42 57 39 08"),
    ('Σ', 0.75, "91 90 00 55 09 99 98"),
    ('Σ', 0.75, "90 00 55 09 99"),
    ('∞', 2.0, "44 21 03 06 28 46 72 93 96 78 44"),
    ('→', 1.7, "05 95|72 95 78"),
    ('→', 1.7, "05 95 72 95 78"),
    ('θ', 0.62, "50 20 03 06 29 69 96 93 70 50|05 95"),
    ('α', 1.15, "90 66 39 16 03 20 53 99"),
    ('β', 0.6, "09 02 30 72 54 24 64 87 58 16"),
    ('λ', 0.75, "00 30 99|54 09"),
    ('μ', 0.8, "20 09|16 47 75|80 77 98"),
    ('ω', 1.2, "10 04 28 57 54 57 78 94 80"),
];
/// How many points a sign is compared by, first roughly and then closely.
const ROUGH: usize = 14;
const FINE: usize = 36;
/// The most strokes one sign has.
const MOST: usize = 4;
/// What every sign costs besides, so that a sign is not taken apart into others that fit a little better.
const SIGN: f32 = 0.03;
/// Longer lines are no sums, and would take forever.
const LONG: usize = 90;

/// How many points are looked at in one go.
const SIDE: usize = 8;
/// Points and which way the line goes there, either way round. All that is compared lies next to each other.
#[derive(Default)]
struct Dots {
    n: usize,
    x: Vec<f32>,
    y: Vec<f32>,
    u: Vec<f32>,
    v: Vec<f32>,
}
impl Dots {
    fn push(&mut self, x: f32, y: f32, u: f32, v: f32) {
        self.x.push(x);
        self.y.push(y);
        self.u.push(u);
        self.v.push(v);
        self.n += 1;
    }
    /// Filled up with points that are near nothing.
    fn full(mut self) -> Dots {
        let to = self.n.next_multiple_of(SIDE);
        self.x.resize(to, 1e3);
        self.y.resize(to, 1e3);
        self.u.resize(to, 0.0);
        self.v.resize(to, 0.0);
        self
    }
}

/// Points at even distances along all strokes, in a box around nothing whose longer side is one.
fn even(strokes: &[&[P]], n: usize) -> Dots {
    let r = strokes.iter().map(|s| around(s)).reduce(join).unwrap_or_default();
    let k = 1.0 / r.w.max(r.h).max(1e-3);
    let put = |p: P| ((p.0 - r.cx()) * k, (p.1 - r.cy()) * k);
    let long = |s: &[P]| s.windows(2).map(|w| dist(w[0], w[1])).sum::<f32>();
    let whole: f32 = strokes.iter().map(|s| long(s)).sum::<f32>().max(1e-3);
    let mut out = Dots::default();
    for s in strokes {
        let l = long(s);
        let m = ((l / whole * n as f32).round() as usize).max(2);
        let (mut i, mut gone) = (0, 0.0);
        for j in 0..m {
            let at = l * j as f32 / (m - 1) as f32;
            while i + 2 < s.len() && gone + dist(s[i], s[i + 1]) < at {
                gone += dist(s[i], s[i + 1]);
                i += 1;
            }
            let (a, b) = (s[i], s[(i + 1).min(s.len() - 1)]);
            let d = dist(a, b);
            let t = if d > 0.0 { ((at - gone) / d).clamp(0.0, 1.0) } else { 0.0 };
            let p = put((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
            let (dx, dy) = if d > 0.0 { ((b.0 - a.0) / d, (b.1 - a.1) / d) } else { (0.0, 0.0) };
            out.push(p.0, p.1, dx, dy);
        }
    }
    out.full()
}
/// How unlike two drawings are: how far the points of each are from the nearest of the other, on average.
fn unlike(a: &Dots, b: &Dots) -> f32 {
    let one = |a: &Dots, b: &Dots| {
        let (mut sum, mut most) = (0.0f32, 0.0f32);
        let eight = |v: &[f32]| -> [f32; SIDE] { v.try_into().unwrap_or([0.0; SIDE]) };
        for i in 0..a.n {
            let (x, y, u, v) = (a.x[i], a.y[i], a.u[i], a.v[i]);
            let mut near = [f32::MAX; SIDE];
            for c in 0..b.x.len() / SIDE {
                let at = c * SIDE..(c + 1) * SIDE;
                let (bx, by, bu, bv) = (eight(&b.x[at.clone()]), eight(&b.y[at.clone()]), eight(&b.u[at.clone()]), eight(&b.v[at]));
                for k in 0..SIDE {
                    let (dx, dy, turn) = (x - bx[k], y - by[k], u * bv[k] - v * bu[k]);
                    let d = dx * dx + dy * dy + 0.03 * turn * turn;
                    near[k] = if d < near[k] { d } else { near[k] };
                }
            }
            let d = near.iter().copied().fold(f32::MAX, f32::min).sqrt();
            sum += d;
            most = most.max(d);
        }
        // A part that has nothing near it in the other says more than many small differences.
        0.8 * sum / a.n as f32 + 0.2 * most
    };
    (one(a, b) + one(b, a)) / 2.0
}
/// A line through these points without corners, as a hand makes it. Straight ones stay straight.
fn soft(v: &[P]) -> Vec<P> {
    if v.len() < 4 {
        return v.to_vec();
    }
    let mut v = v.to_vec();
    for _ in 0..2 {
        let mut w = vec![v[0]];
        for s in v.windows(2) {
            let part = |t: f32| (s[0].0 + (s[1].0 - s[0].0) * t, s[0].1 + (s[1].1 - s[0].1) * t);
            w.extend([part(0.25), part(0.75)]);
        }
        w.push(v[v.len() - 1]);
        v = w;
    }
    v
}
/// One of the drawings as strokes, as high as one, and slanted by that.
fn drawing(wide: f32, s: &str, slant: f32) -> Vec<Stroke> {
    let point = |t: &str| {
        let d: Vec<f32> = t.bytes().map(|b| (b - b'0') as f32 / 9.0).collect();
        (d[0] * wide - (d[1] - 0.5) * slant, d[1])
    };
    s.split('|').map(|s| soft(&s.split(' ').map(point).collect::<Vec<_>>())).collect()
}

struct Model {
    c: char,
    /// Which of the drawings.
    of: usize,
    strokes: usize,
    rough: Dots,
    fine: Dots,
}
fn models() -> &'static [Model] {
    static ALL: std::sync::OnceLock<Vec<Model>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| {
        let mut all = vec![];
        for (of, (c, wide, s)) in DRAWINGS.iter().enumerate() {
            let thin = *wide < 0.1;
            for (k, slant) in [(1.0, 0.0), (0.78, 0.0), (1.28, 0.0), (1.0, 0.25), (1.0, -0.18)] {
                if thin && k != 1.0 {
                    continue;
                }
                let d = drawing(wide * k, s, if matches!(c, '/' | '(' | ')') { 0.0 } else { slant });
                let v: Vec<&[P]> = d.iter().map(|s| s.as_slice()).collect();
                all.push(Model { c: *c, of, strokes: d.len(), rough: even(&v, ROUGH), fine: even(&v, FINE) });
            }
        }
        all
    })
}

/// What a sign may be, and how much it costs to read it as that.
type Ideas = Vec<(char, f32)>;

/// Whoever lifts the pen less often still writes the same sign; more often is less likely.
fn other_number(model: usize, here: usize) -> f32 {
    0.012 * model.saturating_sub(here) as f32 + 0.03 * here.saturating_sub(model) as f32
}
/// Signs that turn up less often in sums need to fit a little better.
fn rare(c: char) -> f32 {
    match c {
        '0'..='9' | '+' | 'x' | '(' | ')' | '°' => 0.0,
        '/' | 'y' | 'a' | 'b' | 'c' | 'n' | 's' | 't' => 0.008,
        '<' | '>' | '≤' | '≥' | '∞' | '→' | 'Σ' | '∫' => 0.012,
        'B' | 'D' | 'G' | 'H' | 'I' | 'L' | 'M' | 'N' | 'Q' | 'Y' | 'q' => 0.028,
        'α'..='μ' | 'ω' => 0.032,
        _ => 0.02,
    }
}
fn compare(strokes: &[&[P]]) -> Ideas {
    let (rough, fine) = (even(strokes, ROUGH), even(strokes, FINE));
    // Every drawing as it is, and then the better ones wider, narrower and slanted.
    let all = models();
    let how = |m: &'static Model| (unlike(&rough, &m.rough) + other_number(m.strokes, strokes.len()), m);
    let plain = |i: usize| i == 0 || all[i - 1].of != all[i].of;
    let mut near: Vec<(f32, &Model)> = (0..all.len()).filter(|i| plain(*i)).map(|i| how(&all[i])).collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut better = [false; DRAWINGS.len()];
    near.iter().take(40).for_each(|n| better[n.1.of] = true);
    near.extend((0..all.len()).filter(|i| better[all[*i].of] && !plain(*i)).map(|i| how(&all[i])));
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Ideas = vec![];
    for (_, m) in near.into_iter().take(45) {
        let d = unlike(&fine, &m.fine) + rare(m.c) + other_number(m.strokes, strokes.len());
        match out.iter_mut().find(|o| o.0 == m.c) {
            Some(o) => o.1 = o.1.min(d),
            None => out.push((m.c, d)),
        }
    }
    out.sort_by(|a, b| a.1.total_cmp(&b.1));
    out.truncate(8);
    out
}

/// What was compared before. A line that gets another sign has all the others already, wherever it has moved to.
#[derive(Default)]
pub struct Memory {
    own: RefCell<HashMap<u64, Ideas>>,
    other: RefCell<HashMap<u64, Vec<char>>>,
    /// Signs as somebody writes them, and lines they have corrected.
    taught: Vec<learn::Taught>,
    said: Vec<(u64, String)>,
}
impl Memory {
    /// As much as a very full page needs.
    const MOST: usize = 20_000;
    /// The same number for the same strokes at any place.
    fn key(strokes: &[&Stroke]) -> u64 {
        let r = strokes.iter().map(|s| around(s)).reduce(join).unwrap_or_default();
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        for s in strokes {
            for p in s.iter() {
                for v in [p.0 - r.x, p.1 - r.y] {
                    h = (h ^ v.to_bits() as u64).wrapping_mul(0x100_0000_01b3).rotate_left(5);
                }
            }
            h = h.wrapping_mul(31).wrapping_add(7);
        }
        h
    }
    fn get<T: Clone>(all: &RefCell<HashMap<u64, T>>, key: u64, make: impl FnOnce() -> T) -> T {
        if let Some(v) = all.borrow().get(&key) {
            return v.clone();
        }
        let v = make();
        let mut all = all.borrow_mut();
        if all.len() >= Memory::MOST {
            all.clear();
        }
        all.insert(key, v.clone());
        v
    }
    fn compare(&self, strokes: &[&Stroke]) -> Ideas {
        Memory::get(&self.own, Memory::key(strokes), || {
            let v: Vec<&[P]> = strokes.iter().map(|s| s.as_slice()).collect();
            let mut all = compare(&v);
            self.own_hand(&v, &mut all);
            all
        })
    }
    fn ask(&self, strokes: &[&Stroke], second: Second) -> Vec<char> {
        Memory::get(&self.other, Memory::key(strokes), || second(strokes))
    }
}

fn high(s: &[P]) -> f32 {
    let r = around(s);
    r.w.max(r.h)
}
/// A line that is about level.
fn level(s: &[P]) -> bool {
    let r = around(s);
    let long: f32 = s.windows(2).map(|w| dist(w[0], w[1])).sum();
    r.w > 0.0 && r.h < r.w * 0.36 && dist(s[0], s[s.len() - 1]) > long * 0.82
}
/// Down, up, and a long way to the right. Says where it has come up.
fn root(s: &[P]) -> Option<f32> {
    let r = around(s);
    let low = (0..s.len()).max_by(|a, b| s[*a].1.total_cmp(&s[*b].1))?;
    let end = s[s.len() - 1];
    if r.h <= 0.0 || r.w < r.h * 0.7 || low == 0 || low + 2 >= s.len() || end.0 < r.right() - r.w * 0.1 {
        return None;
    }
    // Behind the lowest point it climbs to the top at once, and stays there.
    let top = (low..s.len()).find(|i| s[*i].1 < r.y + r.h * 0.25);
    top.filter(|t| s[*t].0 - s[low].0 < r.h * 0.75 && r.right() - s[*t].0 > r.w * 0.35 && s[*t..].iter().all(|p| p.1 < r.y + r.h * 0.38) && s[low].0 < r.x + r.w * 0.5).map(|t| s[t].0)
}
/// Two straight lines that meet in a tip on the left or on the right: `<` or `>`, and where that tip is.
fn wedge(s: &[P]) -> Option<(char, P)> {
    let r = around(s);
    let (a, b) = (*s.first()?, *s.last()?);
    if r.w < r.h * 0.4 || r.h < r.w * 0.4 || (a.1 - b.1).abs() < r.h * 0.7 {
        return None;
    }
    let left = s.iter().copied().min_by(|p, q| p.0.total_cmp(&q.0))?;
    let right = s.iter().copied().max_by(|p, q| p.0.total_cmp(&q.0))?;
    let (c, tip) = if a.0.min(b.0) > r.x + r.w * 0.65 {
        ('<', left)
    } else if a.0.max(b.0) < r.x + r.w * 0.35 {
        ('>', right)
    } else {
        return None;
    };
    let middle = (tip.1 - r.cy()).abs() < r.h * 0.25;
    (middle && s.iter().all(|p| off(*p, a, tip).min(off(*p, tip, b)) < r.w.hypot(r.h) * 0.07)).then_some((c, tip))
}
/// A level line with a head at its right end.
fn arrow(a: &[P], b: &[P]) -> bool {
    let (shaft, head) = if level(a) { (a, b) } else { (b, a) };
    let (s, h) = (around(shaft), around(head));
    level(shaft)
        && !level(head)
        && h.h > s.w * 0.15
        && h.h < s.w * 1.1
        && h.w > h.h * 0.2
        && h.x > s.x + s.w * 0.45
        && (h.right() - s.right()).abs() < s.w * 0.25
        && (h.cy() - s.cy()).abs() < h.h * 0.35
}
/// How far two strokes are from each other.
fn apart(a: &[P], b: &[P]) -> f32 {
    if crossing(a, b) {
        return 0.0;
    }
    // A dot has no line to it.
    let to = |a: &[P], b: &[P]| a.iter().flat_map(|p| b.windows(2).map(move |w| off(*p, w[0], w[1]))).fold(f32::MAX, f32::min);
    to(a, b).min(to(b, a)).min(dist(a[0], b[0]))
}
fn crossing(a: &[P], b: &[P]) -> bool {
    if !meet(around(a), around(b)) {
        return false;
    }
    let side = |a: P, b: P, c: P| (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
    a.windows(2).any(|v| b.windows(2).any(|w| side(v[0], v[1], w[0]) * side(v[0], v[1], w[1]) < 0.0 && side(w[0], w[1], v[0]) * side(w[0], w[1], v[1]) < 0.0))
}
fn middle(mut v: Vec<f32>) -> f32 {
    v.sort_by(f32::total_cmp);
    v.get(v.len() / 2).copied().unwrap_or(0.0)
}

/// A line of writing with an equals sign.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// Which of the strokes, in the order they were written.
    pub strokes: Vec<usize>,
    pub r: Rect,
    /// Where the last equals sign is.
    pub equals: Rect,
    /// How high a digit is.
    pub tall: f32,
}

/// Words in the places where they were written, put into lines.
pub fn set(words: &[(String, Rect)]) -> String {
    let mut words: Vec<&(String, Rect)> = words.iter().filter(|w| !w.0.trim().is_empty()).collect();
    words.sort_by(|a, b| a.1.cy().total_cmp(&b.1.cy()));
    let mut rows: Vec<Vec<&(String, Rect)>> = vec![];
    for w in words {
        // In the same line if its middle is within the height of what is there.
        let here = |r: &Vec<&(String, Rect)>| {
            let n = r.len() as f32;
            let (at, tall) = (r.iter().map(|w| w.1.cy()).sum::<f32>() / n, r.iter().map(|w| w.1.h).sum::<f32>() / n);
            (w.1.cy() - at).abs() < tall.max(w.1.h) * 0.5
        };
        match rows.last_mut().filter(|r| here(r)) {
            Some(r) => r.push(w),
            None => rows.push(vec![w]),
        }
    }
    let line = |mut r: Vec<&(String, Rect)>| {
        r.sort_by(|a, b| a.1.x.total_cmp(&b.1.x));
        r.iter().map(|w| w.0.trim()).collect::<Vec<_>>().join(" ")
    };
    rows.into_iter().map(line).collect::<Vec<_>>().join("\n")
}

/// Two level lines, one over the other.
fn pairs(strokes: &[Stroke]) -> Vec<(usize, usize)> {
    let bars: Vec<(usize, Rect)> = strokes.iter().enumerate().filter(|(_, s)| level(s)).map(|(i, s)| (i, around(s))).collect();
    let mut used = HashSet::new();
    let mut out = vec![];
    for (n, (i, a)) in bars.iter().enumerate() {
        for (j, b) in &bars[n + 1..] {
            let (small, large) = (a.w.min(b.w), a.w.max(b.w));
            let shared = a.right().min(b.right()) - a.x.max(b.x);
            let gap = (a.cy() - b.cy()).abs();
            if used.contains(i) || used.contains(j) || large > small * 2.2 || shared < small * 0.55 || gap < large * 0.08 || gap > large * 1.05 {
                continue;
            }
            // With something between them, or right above and below, these are two other lines.
            let all = join(*a, *b);
            let within = rect(all.x + all.w * 0.1, all.y - gap * 0.6, all.w * 0.8, all.h + gap * 1.2);
            let free = strokes.iter().enumerate().all(|(k, s)| {
                let r = around(s);
                k == *i || k == *j || !within.contains(r.cx(), r.cy()) && !(meet(within, r) && r.w < all.w * 1.5 && r.x > all.x - all.w * 0.2 && r.right() < all.right() + all.w * 0.2)
            });
            if free {
                used.extend([*i, *j]);
                out.push((*i, *j));
            }
        }
    }
    out
}

/// Something that makes a line a question: an equals sign, or a sign for more or less.
struct Seed {
    strokes: Vec<usize>,
    r: Rect,
    /// It stands in the limits of a sum, and asks for nothing.
    within: bool,
}
fn seeds(strokes: &[Stroke], all: &[Rect]) -> Vec<Seed> {
    let mut out: Vec<Seed> = vec![];
    for (a, b) in pairs(strokes) {
        let r = join(all[a], all[b]);
        // `k = 1` below a sum.
        let sum = |i: usize| {
            let s = all[i];
            s.h > r.w * 0.9 && s.bottom() < r.y && r.y - s.bottom() < s.h * 0.75 && r.cx() > s.x - s.w * 0.6 && r.cx() < s.right() + s.w * 0.6
        };
        let within = (0..strokes.len()).any(|i| sum(i) && compare(&[&strokes[i]]).iter().take(4).any(|c| c.0 == 'Σ'));
        out.push(Seed { strokes: vec![a, b], r, within });
    }
    for (i, s) in strokes.iter().enumerate() {
        let Some((_, tip)) = wedge(s) else { continue };
        // With a line that ends in its tip, it is the head of an arrow.
        let size = all[i].w.max(all[i].h);
        let shaft = |o: &Stroke| {
            let (a, b) = (o[0], o[o.len() - 1]);
            let long: f32 = o.windows(2).map(|w| dist(w[0], w[1])).sum();
            long > size * 0.8 && dist(a, b) > long * 0.75 && (dist(a, tip).min(dist(b, tip)) < size * 0.25 || crossing(o, s))
        };
        // And with one that touches it there, it is the half of an `x` or the arms of a `k`.
        let touched = |o: &Stroke| o.windows(2).any(|w| off(tip, w[0], w[1]) < size * 0.14);
        let arrow = strokes.iter().enumerate().any(|(j, o)| j != i && meet(grow(all[j], size * 0.25), all[i]) && (shaft(o) || touched(o)));
        if !arrow {
            out.push(Seed { strokes: vec![i], r: all[i], within: false });
        }
    }
    out
}

/// The lines among these strokes that ask for something. The rest of a page may be anything.
pub fn lines(strokes: &[Stroke]) -> Vec<Line> {
    let strokes_r: Vec<Rect> = strokes.iter().map(|s| around(s)).collect();
    let signs = seeds(strokes, &strokes_r);
    let mut taken: Vec<Option<usize>> = vec![None; strokes.len()];
    let mut out: Vec<Line> = vec![];
    for (n, seed) in signs.iter().enumerate() {
        let at = &seed.r;
        if seed.within || seed.strokes.iter().any(|i| taken[*i].is_some()) {
            continue;
        }
        // How large the writing around it is.
        let around_it = grow(*at, at.w * 6.0);
        let sizes = |i: &usize| meet(around_it, strokes_r[*i]) && (strokes_r[*i].cy() - at.cy()).abs() < at.w * 2.5 && !level(&strokes[*i]);
        let near: Vec<Rect> = (0..strokes.len()).filter(sizes).map(|i| strokes_r[i]).filter(|r| r.h > at.w * 0.5).collect();
        // Those on the line itself count, however many small ones are above and below it.
        let mut on: Vec<f32> = near.iter().filter(|r| r.y < at.cy() && r.bottom() > at.cy()).map(|r| r.h).collect();
        on.sort_by(f32::total_cmp);
        let on = on.get(on.len().saturating_sub(1) / 2).copied().unwrap_or(0.0);
        // Small letters are lower than digits, so not the one in the middle.
        let mut all: Vec<f32> = near.iter().map(|r| r.h).collect();
        all.sort_by(f32::total_cmp);
        let most = all.get(all.len() * 7 / 10).copied().unwrap_or(0.0);
        let tall = most.max(on).clamp(at.w * 0.8, at.w * 5.0);
        let mut line = seed.strokes.clone();
        let mut inside = vec![false; strokes.len()];
        line.iter().for_each(|i| inside[*i] = true);
        let mut next = 0;
        while next < line.len() {
            let r = strokes_r[line[next]];
            // From the bar of a fraction it is further to what is over it and under it.
            let far = tall * if r.h < tall * 0.2 && r.w > tall * 0.9 { 0.5 } else { 0.33 };
            let reach = rect(r.x - tall * 1.15, r.y - far, r.w + tall * 2.3, r.h + 2.0 * far);
            for (i, s) in strokes_r.iter().enumerate() {
                // Whatever is much larger than the writing goes around it or under it.
                if !inside[i] && meet(reach, *s) && taken[i].is_none() && s.h <= tall * 5.0 && s.w <= tall * 14.0 {
                    inside[i] = true;
                    line.push(i);
                }
            }
            next += 1;
        }
        // Written close below each other: each stroke belongs to the nearest sign.
        let others: Vec<&Rect> = signs.iter().enumerate().filter(|(m, s)| *m != n && !s.within && inside[s.strokes[0]] && (s.r.cy() - at.cy()).abs() > tall * 0.8).map(|s| &s.1.r).collect();
        line.retain(|i| others.iter().all(|o| (strokes_r[*i].cy() - at.cy()).abs() <= (strokes_r[*i].cy() - o.cy()).abs()));
        line.sort_unstable();
        line.iter().for_each(|i| taken[*i] = Some(out.len()));
        let own = signs.iter().filter(|s| !s.within && line.contains(&s.strokes[0]));
        let equals = own.map(|s| s.r).max_by(|a, b| a.x.total_cmp(&b.x)).unwrap_or(*at);
        let r = line.iter().map(|i| strokes_r[*i]).reduce(join).unwrap_or(*at);
        out.push(Line { strokes: line, r, equals, tall });
    }
    out
}

#[derive(Clone, Debug)]
struct Sign {
    ideas: Ideas,
    r: Rect,
    /// Where a root has come up.
    hook: f32,
}

/// What a few strokes are when they are taken for one sign.
fn ideas(group: &[&Stroke], tall: f32, base: f32, know: &Memory) -> Ideas {
    let r = group.iter().map(|s| around(s)).reduce(join).unwrap_or_default();
    // A short line that touches another is a part of it, like the bar of a seven, and no dot.
    let touches = |s: &Stroke| group.iter().any(|o| !std::ptr::eq(*o, s) && high(o) > tall * 0.24 && apart(o, s) < tall * 0.03);
    let small = |s: &Stroke| high(s) < tall * 0.24 && !(high(s) > tall * 0.08 && touches(s));
    match group {
        [a] if small(a) => return vec![('.', 0.01), ('-', if r.w > r.h * 1.6 { 0.05 } else { 0.2 })],
        // A comma hangs below the line.
        [a] if high(a) < tall * 0.4 && r.y > base - tall * 0.12 && r.w < r.h * 1.2 => return vec![('.', 0.02)],
        [a] if root(a).is_some() => return vec![('√', 0.02)],
        [a] if level(a) => return vec![('-', 0.02 + (r.h / r.w) * 0.1)],
        [a, b] if r.w > tall * 0.3 && (level(a) || level(b)) && arrow(a, b) => return vec![('→', 0.02)],
        [a, b] if level(a) != level(b) => {
            // `<` and `>` with a line below.
            let (bar, tip) = if level(a) { (around(a), b) } else { (around(b), a) };
            let t = around(tip);
            if let Some((c, _)) =
                wedge(tip).filter(|_| bar.w > t.w * 0.6 && bar.w < t.w * 1.7 && (bar.cx() - t.cx()).abs() < t.w * 0.45 && bar.cy() > t.cy() + t.h * 0.3 && bar.y < t.bottom() + t.h * 0.7)
            {
                return vec![(if c == '<' { '≤' } else { '≥' }, 0.02)];
            }
        }
        [a, b] if small(a) != small(b) => {
            let (dot, other) = if small(a) { (around(a), b) } else { (around(b), a) };
            let o = around(other);
            // `!` and `i`; a dot beside something is one of its own.
            if o.h > o.w * 1.4 && dot.cx() > o.x - tall * 0.2 && dot.cx() < o.right() + tall * 0.2 {
                if dot.cy() > o.bottom() {
                    return vec![('!', 0.0)];
                }
                if dot.cy() < o.y && o.h < tall * 0.9 {
                    return vec![('i', 0.0)];
                }
            }
            return vec![];
        }
        [a, b] if small(a) && small(b) => {
            let (a, b) = (around(a), around(b));
            return if (a.cx() - b.cx()).abs() < tall * 0.25 && (a.cy() - b.cy()).abs() > tall * 0.2 { vec![('÷', 0.05)] } else { vec![] };
        }
        [_, _, _] if group.iter().filter(|s| small(s)).count() == 2 => {
            let bar = group.iter().find(|s| !small(s)).map(|s| around(s)).unwrap_or_default();
            let mut dots = group.iter().filter(|s| small(s)).map(|s| around(s));
            let (Some(a), Some(b)) = (dots.next(), dots.next()) else { return vec![] };
            let over = |d: &Rect| d.cx() > bar.x && d.cx() < bar.right();
            return if bar.h < bar.w * 0.4 && over(&a) && over(&b) && (a.cy() < bar.cy()) != (b.cy() < bar.cy()) { vec![('÷', 0.03)] } else { vec![] };
        }
        _ if group.iter().any(|s| small(s)) => return vec![],
        _ => {}
    }
    let mut all = know.compare(group);
    // A ring is a degree only if it is small, and a nought only if it is not.
    all.retain(|i| i.0 != '°' || r.h < tall * 0.42);
    if r.h < tall * 0.42 {
        all.iter_mut().filter(|i| i.0 == '0').for_each(|i| i.1 += 0.02);
    }
    // An integral and the lines around `|x|` are higher than digits.
    let over = r.h / tall;
    all.iter_mut().filter(|i| i.0 == '∫').for_each(|i| i.1 += if over > 1.25 { -0.02 } else { 0.03 });
    if let ([_], Some(one)) = (group, all.iter().position(|i| i.0 == '1').filter(|_| r.w < r.h * 0.22)) {
        let cost = all[one].1;
        all[one].1 += if over > 1.3 { 0.03 } else { 0.0 };
        all.push(('|', cost + if over > 1.2 { 0.0 } else { 0.022 }));
        all.retain(|i| i.0 != 'I');
        all.push(('I', cost + 0.03));
    }
    all.sort_by(|a, b| a.1.total_cmp(&b.1));
    all
}

/// Which strokes make one sign: the cheapest way to share them out in the order they were written.
fn signs(strokes: &[&Stroke], tall: f32, second: Option<Second>, know: &Memory) -> Option<Vec<Sign>> {
    // Where most of the higher signs end.
    let base = middle(strokes.iter().map(|s| around(s)).filter(|r| r.h > tall * 0.6 && r.h < tall * 1.3).map(|r| r.bottom()).collect());
    // Both bars of an equals sign count as one stroke, even if somebody came back for the second.
    let own: Vec<Stroke> = strokes.iter().map(|s| (*s).clone()).collect();
    let equal = pairs(&own);
    let mut out: Vec<Sign> = equal.iter().map(|(a, b)| Sign { ideas: vec![('=', 0.0)], r: join(around(strokes[*a]), around(strokes[*b])), hook: 0.0 }).collect();
    let s: Vec<&Stroke> = strokes.iter().enumerate().filter(|(i, _)| !equal.iter().any(|(a, b)| a == i || b == i)).map(|(_, s)| *s).collect();
    let n = s.len();
    let bar = |i: usize| root(s[i]).is_some() || level(s[i]) && around(s[i]).w > tall * 1.1;
    // Strokes that cross are hardly ever two signs.
    let cut = |k: usize| {
        let mut cost = 0.0;
        for i in k.saturating_sub(2)..k {
            for j in k..(k + 2).min(n) {
                if j - i <= 2 && !bar(i) && !bar(j) {
                    if crossing(s[i], s[j]) {
                        cost += if j - i == 1 { 0.25 } else { 0.1 };
                    } else if j - i == 1 && high(s[i]).min(high(s[j])) > tall * 0.08 && apart(s[i], s[j]) < tall * 0.035 {
                        cost += 0.05;
                    }
                }
            }
        }
        cost
    };
    let mut best: Vec<Option<(f32, usize, Ideas)>> = vec![None; n + 1];
    best[0] = Some((0.0, 0, vec![]));
    for k in 1..=n {
        for m in 1..=MOST.min(k) {
            let Some((before, _, _)) = best[k - m] else { continue };
            let group = &s[k - m..k];
            // They must hang together somehow.
            let near = |i: usize| {
                let a = around(group[i]);
                (0..group.len()).any(|j| {
                    let b = around(group[j]);
                    let shared = a.right().min(b.right()) - a.x.max(b.x);
                    let dot = high(group[i]).min(high(group[j])) < tall * 0.24 && (a.cx() - b.cx()).abs() < tall * 0.25;
                    j != i && (dot || apart(group[i], group[j]) < tall * 0.24 || shared > a.w.min(b.w) * 0.6 && (a.cy() - b.cy()).abs() < tall * 1.1)
                })
            };
            let r = group.iter().map(|g| around(g)).reduce(join)?;
            if m > 1 && (!(0..m).all(near) || r.h > tall * 2.3 || r.w > tall * 2.0) {
                continue;
            }
            // Parts of a sign touch, or nearly do.
            let gap = |i: usize| {
                let d = (0..m).filter(|j| *j != i && high(group[*j]) > tall * 0.24).map(|j| apart(group[i], group[j])).fold(f32::MAX, f32::min);
                if d == f32::MAX || high(group[i]) < tall * 0.24 {
                    return 0.0;
                }
                (d / tall - 0.05).max(0.0) * if level(group[i]) { 0.6 } else { 0.3 }
            };
            let loose = if m > 1 { (0..m).map(gap).fold(0.0, f32::max) } else { 0.0 };
            let v = ideas(group, tall, base, know);
            let Some(first) = v.first() else { continue };
            let loose = if matches!(first.0, '≤' | '≥') { 0.0 } else { loose };
            let cost = before + first.1 * (m as f32).powf(0.3) + SIGN + loose + cut(k - m);
            if best[k].as_ref().is_none_or(|b| cost < b.0) {
                best[k] = Some((cost, k - m, v));
            }
        }
    }
    let mut k = n;
    while k > 0 {
        let (_, from, mut v) = best[k].take()?;
        let group = &s[from..k];
        if let Some(ask) = second.filter(|_| v.len() > 1 && v[0].0 != '.') {
            weigh(&mut v, &know.ask(group, ask));
        }
        out.push(Sign { ideas: v, r: group.iter().map(|g| around(g)).reduce(join)?, hook: root(group[0]).unwrap_or(0.0) });
        k = from;
    }
    capitals(&mut out);
    Some(out)
}
/// `v` and `V` look the same: next to digits and higher letters their height says which it is.
fn capitals(all: &mut [Sign]) {
    let first = |s: &Sign| s.ideas.first().map_or(' ', |i| i.0);
    let high = |c: char| c.is_ascii_digit() || matches!(c, 'b' | 'd' | 'h' | 'k' | 'l' | 't' | 'f' | 'β' | 'θ' | 'λ') || c.is_ascii_uppercase();
    let tops: Vec<f32> = all.iter().filter(|s| high(first(s))).map(|s| s.r.h).collect();
    let lows: Vec<f32> = all.iter().filter(|s| matches!(first(s), 'a' | 'e' | 'm' | 'n' | 'r' | 'x')).map(|s| s.r.h).collect();
    let least = if !tops.is_empty() {
        middle(tops) * 0.86
    } else if !lows.is_empty() {
        middle(lows) * 1.3
    } else {
        return;
    };
    for s in all.iter_mut().filter(|s| s.r.h >= least) {
        for i in &mut s.ideas {
            if matches!(i.0, 'c' | 's' | 'v' | 'w' | 'u' | 'p' | 'z') {
                i.0 = i.0.to_ascii_uppercase();
            }
        }
    }
}
/// How much the other opinion counts. More helps with shaky writing, but costs where the writing is clear.
const OTHER: f32 = 0.2;
/// What this one thinks, and a little of what the other one thinks.
fn weigh(own: &mut Ideas, other: &[char]) {
    if other.is_empty() {
        return;
    }
    let mut seen: Vec<char> = vec![];
    for c in other {
        let as_here = |c: char| match c {
            'O' | 'o' => '0',
            'l' | '|' => '1',
            'X' | '×' | '*' => 'x',
            'Z' => 'z',
            'S' => 's',
            'C' => 'c',
            'Y' => 'y',
            'V' => 'v',
            'W' => 'w',
            'U' => 'u',
            'K' => 'k',
            '\\' => '1',
            c => c,
        };
        let c = as_here(*c);
        if !seen.contains(&c) {
            seen.push(c);
        }
    }
    const MISSING: f32 = 0.13;
    let rank = |c: char| {
        // What people write alike counts as alike.
        let like = |a: char, b: char| {
            a == b
                || matches!(
                    (a, b),
                    ('g', '9')
                        | ('9', 'g')
                        | ('9', 'q')
                        | ('z', '2')
                        | ('s', '5')
                        | ('b', '6')
                        | ('°', '0')
                        | ('π', 'n')
                        | ('t', '+')
                        | ('+', 't')
                        | ('Q' | 'D', '0')
                        | ('I' | 'L', '1')
                        | ('Σ', 'E' | 'z')
                        | ('θ', '0' | '8')
                        | ('α', 'a' | 'd')
                        | ('β', 'B' | 'b')
                        | ('∞', '8')
                        | ('μ', 'u')
                        | ('ω', 'w')
                        | ('|', '1')
                        | ('∫', 'f' | 's' | 'S' | '1')
                )
        };
        seen.iter().position(|s| like(c, *s)).map_or(MISSING, |n| (n as f32 * 0.018 + if seen[n] == c { 0.0 } else { 0.02 }).min(MISSING))
    };
    own.iter_mut().for_each(|i| i.1 = (1.0 - OTHER) * i.1 + OTHER * rank(i.0));
    for (n, c) in seen.iter().enumerate().take(3) {
        if DRAWINGS.iter().any(|d| d.0 == *c) && !own.iter().any(|i| i.0 == *c) {
            own.push((*c, (1.0 - OTHER) * 0.12 + OTHER * n as f32 * 0.018));
        }
    }
    own.sort_by(|a, b| a.1.total_cmp(&b.1));
}

/// A piece of the text: one of the signs, or what its place adds.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Piece {
    Sign(usize),
    /// A dot, and whether it is as high as a sign for times.
    Dot(bool),
    Say(&'static str),
}
#[derive(Clone, Debug)]
struct Node {
    r: Rect,
    pieces: Vec<Piece>,
    /// The sign it is, if it is only one.
    sign: Option<usize>,
    /// A fraction of a few digits, which can follow a whole number.
    part: bool,
}
impl Node {
    fn new(r: Rect, pieces: Vec<Piece>) -> Node {
        Node { r, pieces, sign: None, part: false }
    }
}
/// The first idea of what a sign is.
fn first(all: &[Sign], i: usize) -> char {
    all[i].ideas.first().map_or(' ', |f| f.0)
}
fn say(v: &'static str) -> Vec<Piece> {
    vec![Piece::Say(v)]
}
/// What stands above and below something: `Σ` from where to where, `lim` with what goes where.
fn limits(all: &[Sign], left: &mut Vec<usize>, nodes: &mut Vec<Node>, tall: f32) {
    let is = |i: usize| first(all, i);
    // `x→0`, small, below three letters nobody has to read.
    for i in left.clone() {
        if is(i) != '→' || !left.contains(&i) {
            continue;
        }
        let mut below = vec![i];
        let mut r = all[i].r;
        while let Some(j) = left.iter().copied().find(|j| {
            let q = all[*j].r;
            let gap = (q.x - r.right()).max(r.x - q.right());
            !below.contains(j) && q.h < tall * 0.9 && (q.cy() - all[i].r.cy()).abs() < tall * 0.42 && gap < tall * 0.32
        }) {
            below.push(j);
            r = join(r, all[j].r);
        }
        let over = |j: &usize| {
            let q = all[*j].r;
            !below.contains(j) && q.bottom() < r.y + tall * 0.2 && q.bottom() > r.y - tall * if q.h < tall * 0.25 { 2.4 } else { 0.8 } && q.cx() > r.x - tall * 0.3 && q.cx() < r.right() + tall * 0.3
        };
        let word: Vec<usize> = left.iter().copied().filter(over).collect();
        if below.len() > 2 && (1..=4).contains(&word.len()) {
            below.sort_unstable();
            left.retain(|j| !below.contains(j) && !word.contains(j));
            let r = word.iter().map(|j| all[*j].r).fold(r, join);
            nodes.push(Node::new(r, [say("lim_("), arrange(all, &below, tall), say(")")].concat()));
        }
    }
    for i in left.clone() {
        if is(i) != 'Σ' || !left.contains(&i) {
            continue;
        }
        let r = all[i].r;
        let near = |j: &usize| {
            let q = all[*j].r;
            *j != i && q.h < r.h * 0.8 && q.cx() > r.x - r.w * 0.8 && q.cx() < r.right() + r.w * 0.8
        };
        let above: Vec<usize> = left.iter().copied().filter(|j| near(j) && all[*j].r.bottom() < r.y + r.h * 0.12 && all[*j].r.bottom() > r.y - tall * 0.8).collect();
        let below: Vec<usize> = left.iter().copied().filter(|j| near(j) && all[*j].r.y > r.bottom() - r.h * 0.12 && all[*j].r.y < r.bottom() + tall * 0.8).collect();
        if above.is_empty() || below.is_empty() {
            continue;
        }
        left.retain(|j| *j != i && !above.contains(j) && !below.contains(j));
        // The limits are as wide as they are; what comes behind is next to the sign itself.
        nodes.push(Node::new(r, [say("Σ_("), arrange(all, &below, tall), say(")^("), arrange(all, &above, tall), say(")")].concat()));
    }
}

/// From places to an order: what is over a bar, under a root, raised and lowered.
fn arrange(all: &[Sign], list: &[usize], tall: f32) -> Vec<Piece> {
    let is = |i: usize| first(all, i);
    let mut left = list.to_vec();
    let mut nodes: Vec<Node> = vec![];
    limits(all, &mut left, &mut nodes, tall);
    // The outer ones first: a bar reaches over the root on it, and a root over the bar in it.
    let width = |i: usize| {
        let r = all[i].r;
        let under = list.iter().filter(|j| is(**j) == '√' && all[**j].r.contains(r.cx(), r.cy()) && r.cy() > all[**j].r.y + all[**j].r.h * 0.15).map(|j| all[*j].r.w).fold(0.0, f32::max);
        match is(i) {
            '√' => r.w,
            _ if under > 0.0 => (under * 0.99).min(r.w * 1.25),
            _ => r.w * 1.25,
        }
    };
    let mut order: Vec<(usize, f32)> = left.iter().filter(|i| matches!(is(**i), '-' | '√')).map(|i| (*i, width(*i))).collect();
    order.sort_by(|a, b| b.1.total_cmp(&a.1));
    for (i, _) in order {
        if !left.contains(&i) {
            continue;
        }
        let r = all[i].r;
        let over: Vec<usize> = left.iter().copied().filter(|j| *j != i && is(*j) != '=' && all[*j].r.cx() > r.x - r.w * 0.08 && all[*j].r.cx() < r.right() + r.w * 0.08).collect();
        let bounds = |v: &[usize]| v.iter().map(|j| all[*j].r).fold(r, join);
        let mut part = false;
        let (pieces, used) = if is(i) == '√' {
            // Which root it is stands small in its hook.
            let hook = all[i].hook;
            let index = |j: &usize| all[*j].r.cx() < hook && all[*j].r.h < tall * 0.75 && all[*j].r.bottom() < r.bottom() - r.h * 0.18;
            let which: Vec<usize> = left.iter().copied().filter(|j| *j != i && index(j) && all[*j].r.right() > r.x - tall * 0.3 && all[*j].r.bottom() > r.y - tall * 0.2).collect();
            let within: Vec<usize> = over.into_iter().filter(|j| !which.contains(j) && all[*j].r.cy() > r.y && all[*j].r.cy() < r.bottom() + r.h * 0.2).collect();
            if within.is_empty() {
                continue;
            }
            let body = arrange(all, &within, tall);
            let pieces = if which.is_empty() { [say("sqrt("), body, say(")")].concat() } else { [say("root("), arrange(all, &which, tall), say(";"), body, say(")")].concat() };
            (pieces, [which, within].concat())
        } else {
            let (up, down): (Vec<usize>, Vec<usize>) = over.into_iter().partition(|j| all[*j].r.cy() < r.cy());
            if up.is_empty() || down.is_empty() {
                continue;
            }
            part = up.len() < 3 && down.len() < 4 && up.iter().chain(&down).all(|j| is(*j).is_ascii_digit());
            ([say("("), arrange(all, &up, tall), say(")/("), arrange(all, &down, tall), say(")")].concat(), [up, down].concat())
        };
        left.retain(|j| *j != i && !used.contains(j));
        nodes.push(Node { part, ..Node::new(bounds(&used), pieces) });
    }
    nodes.extend(left.into_iter().map(|i| Node { sign: Some(i), ..Node::new(all[i].r, vec![Piece::Sign(i)]) }));
    nodes.sort_by(|a, b| a.r.cx().total_cmp(&b.r.cx()));
    let mut out = vec![];
    row(all, &nodes, tall, &mut out);
    out
}
/// One node after the other. What is raised above one or lowered below it goes into brackets.
fn row(all: &[Sign], nodes: &[Node], tall: f32, out: &mut Vec<Piece>) {
    let is = |n: &Node| n.sign.map(|i| first(all, i));
    let group = |out: &mut Vec<Piece>, open: &'static str, v: Vec<Node>| {
        if !v.is_empty() {
            out.push(Piece::Say(open));
            row(all, &v, tall, out);
            out.push(Piece::Say(")"));
        }
    };
    let mut i = 0;
    while i < nodes.len() {
        let base = &nodes[i];
        i += 1;
        if is(base) == Some('.') {
            let high = i > 1 && base.r.cy() < nodes[i - 2].r.cy() + nodes[i - 2].r.h * 0.2;
            out.push(Piece::Dot(high));
            continue;
        }
        out.extend(&base.pieces);
        if is(base) == Some('∫') {
            // From where to where, at its two ends on the right.
            let (mut up, mut down, mut end) = (vec![], vec![], base.r.right());
            while let Some(n) = nodes.get(i).filter(|n| n.r.h < base.r.h * 0.55 && n.r.x < end + tall * 0.45) {
                if n.r.cy() < base.r.y + base.r.h * 0.23 {
                    up.push(n.clone());
                } else if n.r.cy() > base.r.bottom() - base.r.h * 0.23 {
                    down.push(n.clone());
                } else {
                    break;
                }
                end = end.max(n.r.right());
                i += 1;
            }
            group(out, "_(", down);
            group(out, "^(", up);
            continue;
        }
        if matches!(is(base), Some('+' | '-' | '=' | '÷' | '/' | '√' | '<' | '>' | '≤' | '≥' | '→')) {
            continue;
        }
        // A fraction says less about where the line is than a digit does.
        let deep = |c: char| matches!(c, 'y' | 'g' | 'p' | 'q' | 'μ');
        let low = i > 1 && base.r.bottom() > nodes[i - 2].r.bottom() + tall * 0.18;
        let hangs = is(base).is_some_and(deep) || low && is(base) == Some('9');
        let h = (base.r.h * if hangs { 0.62 } else { 1.0 }).max(tall * 0.55);
        let mid = base.r.y + h.min(base.r.h) / 2.0;
        let sum = |n: &Node| n.sign.is_some_and(|i| all[i].ideas.iter().take(3).any(|d| d.0 == '+'));
        let sign = |n: &Node| matches!(is(n), Some('=' | '.' | '<' | '>' | '≤' | '≥' | '→'));
        let raised = |n: &Node| !sign(n) && (!sum(n) || n.r.bottom() < mid) && n.r.bottom() < mid + h * 0.12 && n.r.cy() < base.r.y + h * if is(n) == Some('-') { 0.12 } else { 0.28 };
        let letter = is(base).is_some_and(|c| c.is_alphabetic() && !matches!(c, 'π' | 'Σ')) || hangs;
        let lowered = |n: &Node| {
            letter && n.sign.is_some() && !sign(n) && !matches!(is(n), Some('+' | '-' | '/' | '√' | '(' | ')')) && n.r.h < h * 0.95 && n.r.y > base.r.y + h * 0.4 && n.r.bottom() > base.r.y + h * 1.08
        };
        // `f'` and `f''`.
        let stroke =
            |n: &Node| matches!(is(base), Some('f'..='h')) && n.r.h < h * 0.5 && n.r.w < n.r.h * 1.3 && n.r.cy() < base.r.y + h * 0.3 && matches!(is(n), Some('1' | '|' | '/' | '.' | ')' | '('));
        while nodes.get(i).is_some_and(stroke) {
            out.push(Piece::Say("'"));
            i += 1;
        }
        let (mut up, mut down): (Vec<Node>, Vec<Node>) = (vec![], vec![]);
        while let Some(n) = nodes.get(i) {
            if raised(n) {
                up.push(n.clone());
            } else if down.len() < 2 && lowered(n) {
                down.push(n.clone());
            } else {
                break;
            }
            i += 1;
        }
        group(out, "_(", down);
        match &up[..] {
            [n] if n.r.h < h * 0.5 && n.sign.is_some_and(|s| all[s].ideas.iter().take(3).any(|d| matches!(d.0, '0' | '°'))) => out.push(Piece::Say("°")),
            [] => {
                // One and a half.
                if is(base).is_some_and(|c| c.is_ascii_digit()) && nodes.get(i).is_some_and(|n| n.part && n.r.x < base.r.right() + tall * 0.7) {
                    out.push(Piece::Say("&"));
                }
            }
            _ => group(out, "^(", up),
        }
    }
}

/// The text of these pieces with a sign chosen for each, and how much less likely it is than the signs alone say.
fn text(pieces: &[Piece], chosen: &[char]) -> (String, f32) {
    // What is written like an x is one, or a sign for times.
    #[derive(PartialEq)]
    enum Next {
        Digit,
        Open,
        Else,
    }
    let next = |k: usize| match pieces.get(k + 1) {
        Some(Piece::Sign(i)) => match chosen[*i] {
            c if c.is_ascii_digit() => Next::Digit,
            '(' | '√' | 'π' | '∞' => Next::Open,
            _ => Next::Else,
        },
        Some(Piece::Say("(" | "sqrt(" | "root(")) => Next::Open,
        _ => Next::Else,
    };
    // Of the lines around `|x|`, every second one opens.
    let opens = |k: usize| pieces[..=k].iter().filter(|p| matches!(p, Piece::Sign(i) if chosen[*i] == '|')).count() % 2 == 1;
    let behind = |k: usize| match k.checked_sub(1).map(|k| (k, pieces[k])) {
        Some((k, Piece::Sign(i))) if chosen[i] == '|' => !opens(k),
        Some((_, Piece::Sign(i))) => !matches!(chosen[i], '+' | '-' | '=' | '(' | '/' | '÷' | '√' | '<' | '>' | '≤' | '≥' | '∫' | '→'),
        Some((_, Piece::Say(s))) => s.ends_with(')') || s == "°",
        _ => false,
    };
    let is_x = |k: usize| matches!(pieces[k], Piece::Sign(i) if chosen[i] == 'x');
    let unknown = (0..pieces.len()).any(|k| is_x(k) && (!behind(k) || next(k) == Next::Else));
    let mut s = String::new();
    for (k, p) in pieces.iter().enumerate() {
        match p {
            Piece::Say(t) => s += t,
            Piece::Dot(high) => s.push(if *high { '*' } else { '.' }),
            Piece::Sign(i) => match chosen[*i] {
                'x' if behind(k) && (next(k) == Next::Digit || next(k) == Next::Open && !unknown) => s.push('*'),
                '√' => s += "sqrt",
                '÷' => s.push('/'),
                c => s.push(c),
            },
        }
    }
    // Words made of signs that look alike.
    let mut cost = 0.0;
    for (from, to) in [
        ("5in", "sin"),
        ("s1n", "sin"),
        ("51n", "sin"),
        ("c0s", "cos"),
        ("c05", "cos"),
        ("co5", "cos"),
        ("+an", "tan"),
        ("1n(", "ln("),
        ("l0g", "log"),
        ("10g(", "log("),
        ("10g_", "log_"),
        ("l09", "log"),
        ("109(", "log("),
        ("m0d", "mod"),
        ("9cd(", "gcd("),
        ("1cm(", "lcm("),
        ("ab5(", "abs("),
        ("m1n(", "min("),
    ] {
        if s.contains(from) {
            s = s.replace(from, to);
            cost -= 0.03;
        }
    }
    // Between brackets of these, a dot is a comma that nobody has seen.
    for word in ["gcd(", "lcm(", "max(", "min(", "mean("] {
        if let Some(at) = s.find(word).map(|a| a + word.len()) {
            let end = s[at..].find(')').map_or(s.len(), |e| at + e);
            let within = s[at..end].replace('.', ";");
            s.replace_range(at..end, &within);
        }
    }
    let area = s.contains('∫') || s.contains("(d)/(d");
    let c: Vec<char> = s.chars().collect();
    // `V = I·R`: whoever begins with a letter goes on with letters.
    let formula = c.len() > 3 && c[1] == '=' && c[0].is_alphabetic() && c[0] != 'x';
    // `0=12` says nothing, `D=12` does.
    if c.iter().all(|c| c.is_ascii_digit() || matches!(c, '=' | '.')) && c.last() != Some(&'=') {
        cost += 0.07;
    }
    let mut k = 0;
    while k < c.len() {
        const WORDS: [&str; 17] = ["sin", "cos", "tan", "log", "lim", "mod", "gcd", "lcm", "max", "min", "abs", "mean", "sqrt", "root", "ln", "dx", "dt"];
        let word = WORDS.into_iter().find(|w| w.chars().enumerate().all(|(i, x)| c.get(k + i) == Some(&x)) && (area || !w.starts_with('d')));
        if let Some(w) = word {
            if !matches!(w, "sqrt" | "root" | "lim") {
                cost -= 0.02 * w.len() as f32;
            }
            k += w.len();
            continue;
        }
        let letter = |k: Option<usize>| k.and_then(|k| c.get(k)).is_some_and(|c| c.is_alphabetic() && !matches!(c, 'π' | 'Σ'));
        if letter(Some(k)) {
            cost += match c[k] {
                'x' => 0.0,
                'y' | 'a' | 'b' | 'n' => 0.02,
                _ => 0.035,
            } * if formula && k > 0 { 0.0 } else { 1.0 };
            if letter(Some(k + 1)) && !formula {
                cost += 0.02;
            }
            if c.get(k + 1).is_some_and(|c| c.is_ascii_digit()) {
                cost += 0.08;
            }
        }
        // Nobody writes a one in front of a letter: it is the line of `|x|`.
        if c[k] == '1' && (k == 0 || !c[k - 1].is_ascii_digit() && c[k - 1] != '.') && letter(Some(k + 1)) {
            cost += 0.05;
        }
        // `05` is rarely meant.
        if c[k] == '0' && c.get(k + 1).is_some_and(|c| c.is_ascii_digit()) && (k == 0 || !c[k - 1].is_ascii_digit() && c[k - 1] != '.') {
            cost += 0.02;
        }
        k += 1;
    }
    (s, cost)
}

/// A choice of signs that is still to be tried, the cheapest first.
struct Try {
    cost: f32,
    pick: Vec<u8>,
}
impl PartialEq for Try {
    fn eq(&self, o: &Self) -> bool {
        self.cmp(o).is_eq()
    }
}
impl Eq for Try {}
impl PartialOrd for Try {
    fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Try {
    fn cmp(&self, o: &Self) -> std::cmp::Ordering {
        o.cost.total_cmp(&self.cost).then_with(|| o.pick.cmp(&self.pick))
    }
}
/// How many of them are tried, and what a sign may cost at most, on average, for writing to be writing.
const TRIES: usize = 1500;
const WORST: f32 = 0.115;
/// How much less likely a sum is that is wrong.
const UNTRUE: f32 = 0.05;
/// The same without an equals sign, as many things look a little like a `<`.
const STRICT: f32 = 0.085;

/// What a line says, if that makes sense.
pub fn read(strokes: &[Stroke], line: &Line, second: Option<Second>) -> Option<String> {
    recall(strokes, line, second, &Memory::default())
}
/// The same, with what is known from the last time.
pub fn recall(strokes: &[Stroke], line: &Line, second: Option<Second>, know: &Memory) -> Option<String> {
    if line.strokes.len() > LONG {
        return None;
    }
    let own: Vec<&Stroke> = line.strokes.iter().filter_map(|i| strokes.get(*i)).collect();
    if let Some(s) = know.told(&own) {
        return Some(s);
    }
    let all = signs(&own, line.tall, second, know)?;
    let pieces = arrange(&all, &(0..all.len()).collect::<Vec<_>>(), line.tall);
    let cost = |pick: &[u8]| all.iter().zip(pick).map(|(s, p)| s.ideas[*p as usize].1).sum::<f32>();
    let first = vec![0u8; all.len()];
    let mut heap = BinaryHeap::from([Try { cost: cost(&first), pick: first.clone() }]);
    let mut seen = HashSet::from([first]);
    let mut best: Option<(f32, f32, String)> = None;
    for _ in 0..TRIES {
        let Some(t) = heap.pop() else { break };
        // Words can only make it a little cheaper.
        if best.as_ref().is_some_and(|b| t.cost - 0.15 > b.0) {
            break;
        }
        let chosen: Vec<char> = all.iter().zip(&t.pick).map(|(s, p)| s.ideas[*p as usize].0).collect();
        let (s, more) = text(&pieces, &chosen);
        let better = |whole: f32| best.as_ref().is_none_or(|b| whole < b.0);
        let mut whole = t.cost + more;
        if better(whole) && maths::makes_sense(&s) {
            // Hardly anybody writes `4-7=8`. It is rather something that looks like it.
            whole += if maths::untrue(&s) { UNTRUE } else { 0.0 };
            if better(whole) {
                best = Some((whole, t.cost, s));
            }
        }
        for i in 0..all.len() {
            if (t.pick[i] as usize) + 1 < all[i].ideas.len() {
                let mut pick = t.pick.clone();
                pick[i] += 1;
                if seen.insert(pick.clone()) {
                    heap.push(Try { cost: cost(&pick), pick });
                }
            }
        }
    }
    let (_, plain, s) = best?;
    let most = if s.contains('=') { WORST } else { STRICT };
    (plain / all.len() as f32 <= most && (s.contains('=') || all.len() > 2)).then_some(s)
}

/// Writing that nobody has written, for pictures and for tests.
pub mod sample {
    use super::*;

    /// Shakes a little, always in the same way.
    struct Shake(u64);
    impl Shake {
        fn next(&mut self) -> f32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 40) as f32 / (1u64 << 24) as f32 * 2.0 - 1.0
        }
    }
    /// One sign in a box of that height, by one of its drawings, never quite the same.
    fn sign(c: char, x: f32, y: f32, h: f32, by: f32, z: &mut Shake) -> (Vec<Stroke>, f32) {
        let line = |a: P, b: P| (0..=12).map(|i| (a.0 + (b.0 - a.0) * i as f32 / 12.0, a.1 + (b.1 - a.1) * i as f32 / 12.0)).collect::<Stroke>();
        let (mut v, wide) = match c {
            '-' => (vec![line((0.05, 0.52), (0.5, 0.5))], 0.55),
            '=' => (vec![line((0.05, 0.4), (0.55, 0.38)), line((0.05, 0.62), (0.57, 0.6))], 0.6),
            '.' => (vec![vec![(0.1, 0.97), (0.12, 0.99)]], 0.22),
            '·' => (vec![vec![(0.1, 0.5), (0.12, 0.52)]], 0.22),
            '÷' => (vec![line((0.0, 0.5), (0.5, 0.5)), vec![(0.25, 0.28), (0.26, 0.29)], vec![(0.25, 0.74), (0.26, 0.75)]], 0.55),
            '!' => (vec![line((0.1, 0.0), (0.1, 0.7)), vec![(0.1, 0.97), (0.11, 0.98)]], 0.2),
            '|' => (vec![line((0.08, -0.2), (0.08, 1.2))], 0.16),
            ',' => (vec![vec![(0.12, 0.92), (0.1, 1.05), (0.04, 1.15)]], 0.22),
            'i' => (vec![line((0.08, 0.45), (0.1, 1.0)), vec![(0.1, 0.2), (0.11, 0.21)]], 0.2),
            _ => {
                let c = if c == '×' {
                    'x'
                } else if c == 'o' {
                    '0'
                } else {
                    c
                };
                // Some capitals are only higher.
                let c = if DRAWINGS.iter().any(|d| d.0 == c) { c } else { c.to_ascii_lowercase() };
                let all: Vec<_> = DRAWINGS.iter().filter(|d| d.0 == c).collect();
                assert!(!all.is_empty(), "{c}");
                let d = all[((z.next() + 1.0) / 2.0 * all.len() as f32) as usize % all.len()];
                let wide = d.1 * (1.0 + 0.12 * z.next());
                (drawing(wide, d.2, 0.12 * z.next()), wide)
            }
        };
        // Small letters are small.
        let (top, k) = match c {
            'x' | '×' | 'a' | 'n' | 'm' | 'r' | 'c' | 's' | 'z' | 'o' | 'u' | 'v' | 'w' | 'π' => (0.35, 0.65),
            '+' => (0.2, 0.62),
            'e' | 'α' | 'ω' => (0.35, 0.65),
            '∞' => (0.3, 0.5),
            '→' => (0.35, 0.45),
            '<' | '>' => (0.18, 0.66),
            '≤' | '≥' => (0.15, 0.75),
            'y' | 'g' | 'p' | 'μ' | 'q' => (0.35, 0.95),
            '∫' => (-0.35, 1.75),
            'Σ' => (-0.15, 1.3),
            _ => (0.0, 1.0),
        };
        let (a, b, d, e) = (z.next() * 3.0, z.next() * 3.0, z.next(), z.next());
        for p in v.iter_mut().flatten() {
            let q = *p;
            let wave = |s: f32| by * ((q.0 * 5.0 + a + s).sin() + (q.1 * 6.0 + b - s).cos()) * 0.5;
            *p = (x + (q.0 * k + wave(0.0) + by * 0.1 * z.next()) * h, y + (top + q.1 * k + wave(d + 1.0) + e * 0.02) * h);
        }
        (v, wide * k * h)
    }
    /// `1+2=`, with `^(…)` raised, `_(…)` lowered, `(…)/(…)` over a bar and `√(…)` under a root. Behind `∫`, `Σ` and `lim` they are limits.
    fn part_of(s: &str, x: f32, y: f32, h: f32, by: f32, z: &mut Shake) -> (Vec<Stroke>, f32) {
        let c: Vec<char> = s.chars().collect();
        let close = |from: usize| {
            let mut deep = 0;
            (from..c.len()).find(|i| {
                deep += (c[*i] == '(') as i32 - (c[*i] == ')') as i32;
                deep == 0
            })
        };
        let part = |a: usize, b: usize| c[a..b].iter().collect::<String>();
        let (mut out, mut at, mut i) = (vec![], x, 0);
        while i < c.len() {
            let gap = h * (0.2 + 0.05 * z.next());
            let of = part(0, i);
            let limits = if of.ends_with('∫') {
                Some((at - gap * 0.6, y - h * 0.52, y + h * 1.08, 0.42))
            } else if of.ends_with('Σ') {
                Some((at - gap - h * 0.95, y - h * 0.72, y + h * 1.3, 0.42))
            } else if of.ends_with("lim") {
                Some((at - gap - h * 1.5, y, y + h * 1.18, 0.45))
            } else {
                None
            };
            if let (Some((x, up, down, k)), '_' | '^') = (limits, c[i]) {
                // Below and above, and then on with the line itself.
                let mut end = at;
                let mut j = i;
                while let Some(m @ ('_' | '^')) = c.get(j).copied() {
                    let e = close(j + 1).unwrap();
                    let (v, to) = part_of(&part(j + 2, e), x, if m == '_' { down } else { up }, h * k, by, z);
                    out.extend(v);
                    if of.ends_with('∫') {
                        end = end.max(to);
                    }
                    j = e + 1;
                }
                (at, i) = (end + gap * 0.5, j);
            } else if c[i] == '_' {
                let e = close(i + 1).unwrap();
                let (v, end) = part_of(&part(i + 2, e), at - gap * 0.6, y + h * 0.68, h * 0.5, by, z);
                out.extend(v);
                (at, i) = (end, e + 1);
            } else if c[i] == '\'' {
                out.push((0..5).map(|k| (at - gap * 0.4 - k as f32 * h * 0.01, y - h * 0.12 + k as f32 * h * 0.06)).collect());
                i += 1;
            } else if c[i] == '^' {
                let e = close(i + 1).unwrap();
                let (v, end) = part_of(&part(i + 2, e), at - gap * 0.6, y - h * 0.32, h * 0.55, by, z);
                out.extend(v);
                (at, i) = (end, e + 1);
            } else if c[i] == '√' {
                let e = close(i + 1).unwrap();
                let (v, end) = part_of(&part(i + 2, e), at + h * 0.6, y, h, by, z);
                let top = y - h * 0.25;
                out.push(soft(&[(at, y + h * 0.6), (at + h * 0.12, y + h * 0.55), (at + h * 0.28, y + h * 1.02), (at + h * 0.5, top), (at + h * 0.7, top), (end, top + h * 0.03)]));
                out.extend(v);
                (at, i) = (end + gap, e + 1);
            } else if c[i] == '(' && close(i).is_some_and(|e| c.get(e + 1) == Some(&'/') && c.get(e + 2) == Some(&'(')) {
                let e = close(i).unwrap();
                let f = close(e + 2).unwrap();
                let (up, down) = (part(i + 1, e), part(e + 3, f));
                let (a, end_a) = part_of(&up, at + h * 0.1, y - h * 0.62, h * 0.9, by, z);
                let (b, end_b) = part_of(&down, at + h * 0.1, y + h * 0.68, h * 0.9, by, z);
                let end = end_a.max(end_b);
                out.extend(a);
                out.push((0..=16).map(|k| (at + (end - at) * k as f32 / 16.0, y + h * 0.5 + (k as f32).sin() * by * h * 0.2)).collect());
                out.extend(b);
                (at, i) = (end + gap, f + 1);
            } else {
                let (v, wide) = sign(c[i], at, y, h, by, z);
                out.extend(v);
                (at, i) = (at + wide + gap, i + 1);
            }
        }
        (out, at)
    }
    /// `s` as strokes, with its first digit of height `h` at `at`. `by`: how unsteady the hand is.
    pub fn write(s: &str, at: P, h: f32, by: f32, seed: u64) -> Vec<Stroke> {
        part_of(s, at.0, at.1, h, by, &mut Shake(seed)).0
    }
}

#[cfg(test)]
mod tests {
    use super::sample::write;
    use super::*;

    fn reads(s: &str, h: f32, by: f32, seed: u64) -> Option<String> {
        let v = write(s, (100.0, 200.0), h, by, seed);
        let l = lines(&v);
        if l.len() > 1 {
            return Some(format!("{} lines: {l:?}", l.len()));
        }
        read(&v, l.first()?, None)
    }
    fn share(all: &[(&str, &str)], by: f32) -> f32 {
        let (mut good, mut n) = (0, 0);
        for (s, want) in all {
            for seed in 1..=8u64 {
                let got = reads(s, 60.0, by, seed * 7919 + 13);
                n += 1;
                if got.as_deref() == Some(want) {
                    good += 1;
                } else if std::env::var_os("SMOOTH_SHOW").is_some() {
                    println!("{s} [{seed}] → {got:?}");
                }
            }
        }
        good as f32 / n as f32
    }
    const PLAIN: &[(&str, &str)] =
        &[("1+2=", "1+2="), ("34+56=", "34+56="), ("78-90=", "78-90="), ("12×3=", "12*3="), ("8÷2=", "8/2="), ("3.5+4=", "3.5+4="), ("2·6=", "2*6="), ("(7+2)×5=", "(7+2)*5=")];
    const BUILT: &[(&str, &str)] =
        &[("2x+3=7", "2x+3=7"), ("x^(2)=9", "x^(2)=9"), ("(1)/(2)+(3)/(4)=", "(1)/(2)+(3)/(4)="), ("√(16)+1=", "sqrt(16)+1="), ("(x+1)/(3)=5", "(x+1)/(3)=5"), ("5!=", "5!="), ("2^(10)=", "2^(10)=")];
    /// More signs, and more places for them.
    const RICHER: &[(&str, &str)] = &[
        ("2x+3<7", "2x+3<7"),
        ("x^(2)≥4", "x^(2)≥4"),
        ("|x-2|=5", "|x-2|=5"),
        ("x_(1)+x_(2)=", "x_(1)+x_(2)="),
        ("2(1)/(2)+1=", "2&(1)/(2)+1="),
        ("∫_(0)^(2)x^(2)dx=", "∫_(0)^(2)x^(2)dx="),
        ("Σ_(k=1)^(9)k=", "Σ_(k=1)^(9)k="),
        ("lim_(x→0)(sin(x))/(x)=", "lim_(x→0)(sin(x))/(x)="),
        ("(d)/(dx)(x^(3))=", "(d)/(dx)(x^(3))="),
        ("f'(x)=", "f'(x)="),
        ("gcd(12,18)=", "gcd(12;18)="),
        ("log_(2)(8)=", "log_(2)(8)="),
        ("V=5", "V=5"),
        ("P=VI", "P=VI"),
        ("tan(θ)=1", "tan(θ)=1"),
    ];
    #[test]
    fn words_find_their_lines() {
        let w = |s: &str, x: f32, y: f32| (s.to_string(), rect(x, y, 60.0, 30.0));
        assert_eq!(set(&[w("you", 200.0, 12.0), w("How", 0.0, 10.0), w("today?", 10.0, 64.0), w("are", 90.0, 4.0), w(" ", 300.0, 0.0)]), "How are you\ntoday?");
        assert_eq!(set(&[]), "");
    }
    #[test]
    fn sums_are_read() {
        let (calm, hasty) = (share(PLAIN, 0.02), share(PLAIN, 0.06));
        println!("plain {calm} {hasty}");
        assert!(calm > 0.95 && hasty > 0.8, "{calm} {hasty}");
    }
    #[test]
    fn fractions_powers_and_roots_are_read() {
        let (calm, hasty) = (share(BUILT, 0.02), share(BUILT, 0.06));
        println!("built {calm} {hasty}");
        assert!(calm > 0.95 && hasty > 0.8, "{calm} {hasty}");
    }
    #[test]
    fn limits_indices_and_other_signs_are_read() {
        let (calm, hasty) = (share(RICHER, 0.02), share(RICHER, 0.05));
        println!("richer {calm} {hasty}");
        assert!(calm > 0.85 && hasty > 0.65, "{calm} {hasty}");
    }
    #[test]
    fn a_wrong_sum_is_read_as_it_is_written() {
        let all = [("5+3=9", "5+3=9"), ("12-4=7", "12-4=7"), ("3×4=13", "3*4=13"), ("20+6=25", "20+6=25")];
        let good = share(&all, 0.02);
        assert!(good > 0.9, "{good}");
    }
    #[test]
    fn a_drawing_with_arrows_is_no_question() {
        let line = |a: P, b: P| (0..=12).map(|i| (a.0 + (b.0 - a.0) * i as f32 / 12.0, a.1 + (b.1 - a.1) * i as f32 / 12.0)).collect::<Stroke>();
        // A box, an arrow to another, and a tent.
        let v = vec![
            [line((0.0, 0.0), (90.0, 0.0)), line((90.0, 0.0), (90.0, 60.0)), line((90.0, 60.0), (0.0, 60.0)), line((0.0, 60.0), (0.0, 0.0))].concat(),
            line((100.0, 30.0), (190.0, 31.0)),
            vec![(170.0, 15.0), (180.0, 23.0), (191.0, 31.0), (180.0, 40.0), (171.0, 47.0)],
            [line((200.0, 60.0), (240.0, 0.0)), line((240.0, 0.0), (280.0, 60.0))].concat(),
        ];
        assert!(lines(&v).is_empty(), "{:?}", lines(&v));
    }
    #[test]
    fn what_was_read_once_is_known() {
        let v = write("12+34=", (100.0, 200.0), 60.0, 0.02, 7).into_iter().map(|s| s.into_iter().map(crate::board::tidy).collect::<Stroke>()).collect::<Vec<_>>();
        let know = Memory::default();
        let l = lines(&v);
        let says = recall(&v, &l[0], None, &know);
        let n = know.own.borrow().len();
        // Moved somewhere else, there is nothing new to compare.
        let w: Vec<Stroke> = v.iter().map(|s| s.iter().map(|p| (p.0 + 320.0, p.1 - 64.0)).collect()).collect();
        assert_eq!(recall(&w, &lines(&w)[0], None, &know), says);
        assert!(says.is_some() && n > 5 && know.own.borrow().len() == n);
    }
}

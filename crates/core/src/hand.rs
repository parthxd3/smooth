//! Sums written by hand, as text: `1+2=`, or `(1)/(2)+x^(2)=3` for a fraction and a raised digit.
//!
//! Every sign has a few drawings of how people write it. Which strokes belong to one sign, and which sign that is, is decided
//! together, for the cheapest reading of the whole line; then their places say what is raised, over a bar or under a root.
use crate::board::{around, dist, grow, join, meet, off, P};
use crate::{maths, rect, Rect};
use std::collections::{BinaryHeap, HashSet};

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

/// A point and which way the line goes there, either way round.
type Dot = (f32, f32, f32, f32);

/// Points at even distances along all strokes, in a box around nothing whose longer side is one.
fn even(strokes: &[&[P]], n: usize) -> Vec<Dot> {
    let r = strokes.iter().map(|s| around(s)).reduce(join).unwrap_or_default();
    let k = 1.0 / r.w.max(r.h).max(1e-3);
    let put = |p: P| ((p.0 - r.cx()) * k, (p.1 - r.cy()) * k);
    let long = |s: &[P]| s.windows(2).map(|w| dist(w[0], w[1])).sum::<f32>();
    let whole: f32 = strokes.iter().map(|s| long(s)).sum::<f32>().max(1e-3);
    let mut out = Vec::with_capacity(n + strokes.len());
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
            out.push((p.0, p.1, dx, dy));
        }
    }
    out
}
/// How unlike two drawings are: how far the points of each are from the nearest of the other, on average.
fn unlike(a: &[Dot], b: &[Dot]) -> f32 {
    let one = |a: &[Dot], b: &[Dot]| {
        let far = |p: &Dot| {
            b.iter()
                .map(|q| {
                    let turn = p.2 * q.3 - p.3 * q.2;
                    (p.0 - q.0).powi(2) + (p.1 - q.1).powi(2) + 0.03 * turn * turn
                })
                .fold(f32::MAX, f32::min)
        };
        let v: Vec<f32> = a.iter().map(|p| far(p).sqrt()).collect();
        let most = v.iter().copied().fold(0.0, f32::max);
        // A part that has nothing near it in the other says more than many small differences.
        0.8 * v.iter().sum::<f32>() / v.len() as f32 + 0.2 * most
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
    strokes: usize,
    rough: Vec<Dot>,
    fine: Vec<Dot>,
}
fn models() -> &'static [Model] {
    static ALL: std::sync::OnceLock<Vec<Model>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| {
        let mut all = vec![];
        for (c, wide, s) in DRAWINGS {
            let thin = *wide < 0.1;
            for (k, slant) in [(1.0, 0.0), (0.78, 0.0), (1.28, 0.0), (1.0, 0.25), (1.0, -0.18)] {
                if thin && k != 1.0 {
                    continue;
                }
                let d = drawing(wide * k, s, if matches!(c, '/' | '(' | ')') { 0.0 } else { slant });
                let v: Vec<&[P]> = d.iter().map(|s| s.as_slice()).collect();
                all.push(Model { c: *c, strokes: d.len(), rough: even(&v, ROUGH), fine: even(&v, FINE) });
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
        _ => 0.02,
    }
}
fn compare(strokes: &[&[P]]) -> Ideas {
    let (rough, fine) = (even(strokes, ROUGH), even(strokes, FINE));
    let mut near: Vec<(f32, &Model)> = models().iter().map(|m| (unlike(&rough, &m.rough) + other_number(m.strokes, strokes.len()), m)).collect();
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
    out.truncate(7);
    out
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
/// Down, up, and a long way to the right.
fn root(s: &[P]) -> bool {
    let r = around(s);
    let Some(low) = (0..s.len()).max_by(|a, b| s[*a].1.total_cmp(&s[*b].1)) else { return false };
    let end = s[s.len() - 1];
    if r.h <= 0.0 || r.w < r.h * 0.7 || low == 0 || low + 2 >= s.len() || end.0 < r.right() - r.w * 0.1 {
        return false;
    }
    // Behind the lowest point it climbs to the top at once, and stays there.
    let top = (low..s.len()).find(|i| s[*i].1 < r.y + r.h * 0.25);
    top.is_some_and(|t| s[t].0 - s[low].0 < r.h * 0.75 && r.right() - s[t].0 > r.w * 0.35 && s[t..].iter().all(|p| p.1 < r.y + r.h * 0.38) && s[low].0 < r.x + r.w * 0.5)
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

/// The lines among these strokes that ask for something. The rest of a page may be anything.
pub fn lines(strokes: &[Stroke]) -> Vec<Line> {
    let strokes_r: Vec<Rect> = strokes.iter().map(|s| around(s)).collect();
    let signs: Vec<(usize, usize, Rect)> = pairs(strokes).into_iter().map(|(a, b)| (a, b, join(strokes_r[a], strokes_r[b]))).collect();
    let mut taken: Vec<Option<usize>> = vec![None; strokes.len()];
    let mut out: Vec<Line> = vec![];
    for (a, b, at) in &signs {
        if taken[*a].is_some() || taken[*b].is_some() {
            continue;
        }
        // How large the writing around it is.
        let around_it = grow(*at, at.w * 6.0);
        let sizes = |i: &usize| meet(around_it, strokes_r[*i]) && (strokes_r[*i].cy() - at.cy()).abs() < at.w * 2.5 && !level(&strokes[*i]);
        let tall = middle((0..strokes.len()).filter(sizes).map(|i| strokes_r[i].h).filter(|h| *h > at.w * 0.5).collect()).clamp(at.w * 0.8, at.w * 5.0);
        let mut line = vec![*a, *b];
        let mut next = 0;
        while next < line.len() {
            let r = strokes_r[line[next]];
            let reach = rect(r.x - tall * 1.15, r.y - tall * 0.33, r.w + tall * 2.3, r.h + tall * 0.66);
            for (i, s) in strokes_r.iter().enumerate() {
                // Whatever is much larger than the writing goes around it or under it.
                let huge = s.h > tall * 5.0 || s.w > tall * 14.0;
                if !line.contains(&i) && taken[i].is_none() && !huge && meet(reach, *s) {
                    line.push(i);
                }
            }
            next += 1;
        }
        // Written close below each other: each stroke belongs to the nearest sign.
        let others: Vec<&Rect> = signs.iter().filter(|s| s.0 != *a && line.contains(&s.0) && (s.2.cy() - at.cy()).abs() > tall * 0.8).map(|s| &s.2).collect();
        line.retain(|i| others.iter().all(|o| (strokes_r[*i].cy() - at.cy()).abs() <= (strokes_r[*i].cy() - o.cy()).abs()));
        line.sort_unstable();
        line.iter().for_each(|i| taken[*i] = Some(out.len()));
        let equals = signs.iter().filter(|s| line.contains(&s.0)).map(|s| s.2).max_by(|a, b| a.x.total_cmp(&b.x)).unwrap_or(*at);
        let r = line.iter().map(|i| strokes_r[*i]).reduce(join).unwrap_or(*at);
        out.push(Line { strokes: line, r, equals, tall });
    }
    out
}

#[derive(Clone, Debug)]
struct Sign {
    ideas: Ideas,
    r: Rect,
}

/// What a few strokes are when they are taken for one sign.
fn ideas(group: &[&Stroke], tall: f32) -> Ideas {
    let r = group.iter().map(|s| around(s)).reduce(join).unwrap_or_default();
    // A short line that touches another is a part of it, like the bar of a seven, and no dot.
    let touches = |s: &Stroke| group.iter().any(|o| !std::ptr::eq(*o, s) && high(o) > tall * 0.24 && apart(o, s) < tall * 0.03);
    let small = |s: &Stroke| high(s) < tall * 0.24 && !(high(s) > tall * 0.08 && touches(s));
    match group {
        [a] if small(a) => return vec![('.', 0.01), ('-', if r.w > r.h * 1.6 { 0.05 } else { 0.2 })],
        [a] if root(a) => return vec![('√', 0.02)],
        [a] if level(a) => return vec![('-', 0.02 + (r.h / r.w) * 0.1)],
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
    let v: Vec<&[P]> = group.iter().map(|s| s.as_slice()).collect();
    let mut all = compare(&v);
    // A ring is a degree only if it is small, and a nought only if it is not.
    all.retain(|i| i.0 != '°' || r.h < tall * 0.6);
    if r.h < tall * 0.42 {
        all.iter_mut().filter(|i| i.0 == '0').for_each(|i| i.1 += 0.02);
    }
    all
}

/// Which strokes make one sign: the cheapest way to share them out in the order they were written.
fn signs(strokes: &[&Stroke], tall: f32, second: Option<Second>) -> Option<Vec<Sign>> {
    // Both bars of an equals sign count as one stroke, even if somebody came back for the second.
    let own: Vec<Stroke> = strokes.iter().map(|s| (*s).clone()).collect();
    let equal = pairs(&own);
    let mut out: Vec<Sign> = equal.iter().map(|(a, b)| Sign { ideas: vec![('=', 0.0)], r: join(around(strokes[*a]), around(strokes[*b])) }).collect();
    let s: Vec<&Stroke> = strokes.iter().enumerate().filter(|(i, _)| !equal.iter().any(|(a, b)| a == i || b == i)).map(|(_, s)| *s).collect();
    let n = s.len();
    let bar = |i: usize| root(s[i]) || level(s[i]) && around(s[i]).w > tall * 1.1;
    // Strokes that cross are hardly ever two signs.
    let cut = |k: usize| {
        let mut cost = 0.0;
        for i in k.saturating_sub(2)..k {
            for j in k..(k + 2).min(n) {
                if j - i <= 2 && !bar(i) && !bar(j) {
                    if crossing(s[i], s[j]) {
                        cost += if j - i == 1 { 0.25 } else { 0.1 };
                    } else if j - i == 1 && high(s[i]).min(high(s[j])) > tall * 0.08 && apart(s[i], s[j]) < tall * 0.05 {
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
            let v = ideas(group, tall);
            let Some(first) = v.first() else { continue };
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
            weigh(&mut v, &ask(group));
        }
        out.push(Sign { ideas: v, r: group.iter().map(|g| around(g)).reduce(join)? });
        k = from;
    }
    Some(out)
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
            'O' | 'o' | 'Q' | 'D' => '0',
            'l' | 'I' | '|' | 'L' => '1',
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
        let like = |a: char, b: char| a == b || matches!((a, b), ('g', '9') | ('9', 'g') | ('9', 'q') | ('z', '2') | ('s', '5') | ('b', '6') | ('°', '0') | ('π', 'n') | ('t', '+') | ('+', 't'));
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
}

/// From places to an order: what is over a bar, under a root and raised.
fn arrange(all: &[Sign], list: &[usize], tall: f32) -> Vec<Piece> {
    let is = |i: usize| all[i].ideas.first().map_or(' ', |f| f.0);
    let mut left = list.to_vec();
    let mut nodes: Vec<Node> = vec![];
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
    let mut order: Vec<(usize, f32)> = list.iter().filter(|i| matches!(is(**i), '-' | '√')).map(|i| (*i, width(*i))).collect();
    order.sort_by(|a, b| b.1.total_cmp(&a.1));
    for (i, _) in order {
        if !left.contains(&i) {
            continue;
        }
        let r = all[i].r;
        let over: Vec<usize> = left.iter().copied().filter(|j| *j != i && is(*j) != '=' && all[*j].r.cx() > r.x - r.w * 0.08 && all[*j].r.cx() < r.right() + r.w * 0.08).collect();
        let bounds = |v: &[usize]| v.iter().map(|j| all[*j].r).fold(r, join);
        let (pieces, used) = if is(i) == '√' {
            let within: Vec<usize> = over.into_iter().filter(|j| all[*j].r.cy() > r.y && all[*j].r.cy() < r.bottom() + r.h * 0.2).collect();
            if within.is_empty() {
                continue;
            }
            ([vec![Piece::Say("sqrt(")], arrange(all, &within, tall), vec![Piece::Say(")")]].concat(), within)
        } else {
            let (up, down): (Vec<usize>, Vec<usize>) = over.into_iter().partition(|j| all[*j].r.cy() < r.cy());
            if up.is_empty() || down.is_empty() {
                continue;
            }
            ([vec![Piece::Say("(")], arrange(all, &up, tall), vec![Piece::Say(")/(")], arrange(all, &down, tall), vec![Piece::Say(")")]].concat(), [up, down].concat())
        };
        left.retain(|j| *j != i && !used.contains(j));
        nodes.push(Node { r: bounds(&used), pieces, sign: None });
    }
    nodes.extend(left.into_iter().map(|i| Node { r: all[i].r, pieces: vec![Piece::Sign(i)], sign: Some(i) }));
    nodes.sort_by(|a, b| a.r.cx().total_cmp(&b.r.cx()));
    let mut out = vec![];
    row(all, &nodes, tall, &mut out);
    out
}
/// One node after the other, and what is raised above one goes into brackets.
fn row(all: &[Sign], nodes: &[Node], tall: f32, out: &mut Vec<Piece>) {
    let is = |n: &Node| n.sign.map(|i| all[i].ideas.first().map_or(' ', |f| f.0));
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
        if matches!(is(base), Some('+' | '-' | '=' | '÷' | '/' | '√')) {
            continue;
        }
        // A fraction says less about where the line is than a digit does.
        let hangs = matches!(is(base), Some('y' | 'g' | 'p'));
        let h = (base.r.h * if hangs { 0.62 } else { 1.0 }).max(tall * 0.55);
        let mid = base.r.y + h.min(base.r.h) / 2.0;
        let sum = |n: &Node| n.sign.is_some_and(|i| all[i].ideas.iter().take(3).any(|d| d.0 == '+'));
        let raised =
            |n: &Node| !matches!(is(n), Some('=' | '.')) && (!sum(n) || n.r.bottom() < mid) && n.r.bottom() < mid + h * 0.12 && n.r.cy() < base.r.y + h * if is(n) == Some('-') { 0.12 } else { 0.28 };
        let from = i;
        while i < nodes.len() && raised(&nodes[i]) {
            i += 1;
        }
        let up = &nodes[from..i];
        match up {
            [] => {}
            [n] if n.r.h < h * 0.5 && n.sign.is_some_and(|s| all[s].ideas.iter().take(3).any(|d| matches!(d.0, '0' | '°'))) => out.push(Piece::Say("°")),
            _ => {
                out.push(Piece::Say("^("));
                row(all, up, tall, out);
                out.push(Piece::Say(")"));
            }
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
            '(' | '√' | 'π' => Next::Open,
            _ => Next::Else,
        },
        Some(Piece::Say("(" | "sqrt(")) => Next::Open,
        _ => Next::Else,
    };
    let behind = |k: usize| match k.checked_sub(1).map(|k| pieces[k]) {
        Some(Piece::Sign(i)) => !matches!(chosen[i], '+' | '-' | '=' | '(' | '/' | '÷' | '√'),
        Some(Piece::Say(s)) => s.ends_with(')') || s == "°",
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
        ("l09", "log"),
        ("109(", "log("),
    ] {
        if s.contains(from) {
            s = s.replace(from, to);
            cost -= 0.03;
        }
    }
    let c: Vec<char> = s.chars().collect();
    let mut k = 0;
    while k < c.len() {
        let word = ["sin", "cos", "tan", "log", "ln", "sqrt"].into_iter().find(|w| w.chars().enumerate().all(|(i, x)| c.get(k + i) == Some(&x)));
        if let Some(w) = word {
            if w != "sqrt" {
                cost -= 0.02 * w.len() as f32;
            }
            k += w.len();
            continue;
        }
        let letter = |k: Option<usize>| k.and_then(|k| c.get(k)).is_some_and(|c| c.is_ascii_alphabetic());
        if letter(Some(k)) {
            cost += match c[k] {
                'x' => 0.0,
                'y' | 'a' | 'b' | 'n' => 0.02,
                _ => 0.035,
            };
            if letter(Some(k + 1)) {
                cost += 0.02;
            }
            if c.get(k + 1).is_some_and(|c| c.is_ascii_digit()) {
                cost += 0.08;
            }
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

/// What a line says, if that makes sense.
pub fn read(strokes: &[Stroke], line: &Line, second: Option<Second>) -> Option<String> {
    if line.strokes.len() > LONG {
        return None;
    }
    let own: Vec<&Stroke> = line.strokes.iter().filter_map(|i| strokes.get(*i)).collect();
    let all = signs(&own, line.tall, second)?;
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
        let whole = t.cost + more;
        if best.as_ref().is_none_or(|b| whole < b.0) && maths::makes_sense(&s) {
            best = Some((whole, t.cost, s));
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
    (plain / all.len() as f32 <= WORST).then_some(s)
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
            'i' => (vec![line((0.08, 0.45), (0.1, 1.0)), vec![(0.1, 0.2), (0.11, 0.21)]], 0.2),
            _ => {
                let c = if c == '×' {
                    'x'
                } else if c == 'o' {
                    '0'
                } else {
                    c
                };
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
            'y' | 'g' | 'p' => (0.35, 0.95),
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
    /// `1+2=`, with `^(…)` raised, `(…)/(…)` over a bar and `√(…)` under a root.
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
            if c[i] == '^' {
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
        assert!(l.len() <= 1, "{s}: {l:?}");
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
}

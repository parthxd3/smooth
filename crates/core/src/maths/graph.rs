//! What a formula looks like: which part of it is worth seeing, and the curve in it.
use super::read::E;
use super::solve::found;
use super::{calculus, Known};

/// A curve in a frame. Places in it go from 0 to 1, from the left and from the top.
#[derive(Clone, Debug, PartialEq)]
pub struct Graph {
    /// From where to where the frame reaches.
    pub x: (f32, f32),
    pub y: (f32, f32),
    pub lines: Vec<Vec<(f32, f32)>>,
    /// Where it crosses the middle line or turns.
    pub marks: Vec<(f32, f32)>,
}

/// Into how many steps the frame is cut from left to right.
const STEPS: usize = 320;

pub fn graph(e: &E, x: char, k: &Known) -> Option<Graph> {
    let mut own = k.clone();
    own.s.remove(&x);
    let mut f = |v: f64| {
        own.v.insert(x, v);
        e.value(&own)
    };
    // Where something happens, near the middle.
    let mut places: Vec<f64> = found(e, x, k).zeros;
    if let Some(s) = calculus::slope(e, x, 1) {
        places.extend(found(&s, x, k).zeros);
    }
    places.retain(|v| v.abs() < 60.0 && f(*v).is_finite());
    places.sort_by(|a, b| a.abs().total_cmp(&b.abs()));
    places.truncate(8);
    let far = places.iter().map(|v| v.abs()).fold(0.0, f64::max) * 1.25;
    let far = if far < 0.5 { 5.0 } else { far.max(2.0) };
    let wide = [2.0, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0, 15.0, 20.0, 30.0, 50.0, 80.0].into_iter().find(|w| *w >= far)?;
    let v: Vec<(f64, f64)> = (0..=STEPS).map(|i| wide * (2.0 * i as f64 / STEPS as f64 - 1.0)).map(|x| (x, f(x))).collect();
    let good: Vec<f64> = v.iter().map(|v| v.1).filter(|v| v.is_finite()).collect();
    if good.len() < STEPS / 20 {
        return None;
    }
    // As high as what happens in the middle, and never so high that it is only a line up and down.
    let middle = v.iter().filter(|v| v.0.abs() <= wide * 0.85 && v.1.is_finite()).map(|v| v.1.clamp(-1.5 * wide, 1.5 * wide));
    let special: Vec<f64> = places.iter().map(|p| f(*p)).filter(|v| v.is_finite() && v.abs() < 1e5).collect();
    let (mut low, mut high) = middle.chain(special).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
    if !low.is_finite() {
        (low, high) = good.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v.clamp(-50.0, 50.0)), b.max(v.clamp(-50.0, 50.0))));
    }
    // The line that everything is measured from belongs into it, if it is not far away.
    let tall = (high - low).max(1e-6);
    if low > 0.0 && low < tall * 2.0 {
        low = 0.0;
    }
    if high < 0.0 && -high < tall * 2.0 {
        high = 0.0;
    }
    if high - low < 0.2 * wide.min(10.0) && special_is_flat(&good) {
        let m = (high + low) / 2.0;
        (low, high) = (m - 1.0, m + 1.0);
    }
    let room = (high - low) * 0.12;
    (low, high) = (low - room, high + room);
    let put = |x: f64, y: f64| (((x + wide) / (2.0 * wide)) as f32, ((high - y) / (high - low)) as f32);
    let mut lines: Vec<Vec<(f32, f32)>> = vec![];
    let mut now: Vec<(f32, f32)> = vec![];
    let end = |now: &mut Vec<(f32, f32)>, lines: &mut Vec<Vec<(f32, f32)>>| {
        if now.len() > 1 {
            lines.push(thinned(now, 0.0012));
        }
        now.clear();
    };
    let within = |y: f64| y.is_finite() && (low..=high).contains(&y);
    for w in v.windows(2) {
        let ((x0, y0), (x1, y1)) = (w[0], w[1]);
        // Up and away on one side, and back from the other end.
        let torn = y0.is_finite() && y1.is_finite() && (y1 - y0).abs() > (high - low) * 0.6 && {
            let m = f((x0 + x1) / 2.0);
            !m.is_finite() || (m - y0).abs().max((m - y1).abs()) > (y1 - y0).abs() * 0.98
        };
        if torn || !y0.is_finite() && !y1.is_finite() {
            end(&mut now, &mut lines);
            continue;
        }
        if y0.is_finite() != y1.is_finite() {
            // It begins or ends here: find out where.
            let (mut yes, mut no) = if y0.is_finite() { (x0, x1) } else { (x1, x0) };
            for _ in 0..40 {
                let m = (yes + no) / 2.0;
                if f(m).is_finite() {
                    yes = m;
                } else {
                    no = m;
                }
            }
            let y = f(yes).clamp(low, high);
            if y0.is_finite() {
                if within(y0) {
                    now.push(put(yes, y));
                }
                end(&mut now, &mut lines);
            } else {
                end(&mut now, &mut lines);
                if within(y1) || within(f(yes)) {
                    now.extend([put(yes, y), put(x1, y1.clamp(low, high))]);
                }
            }
            continue;
        }
        if now.is_empty() && within(y0) {
            now.push(put(x0, y0));
        }
        // Only the part between the upper and the lower edge.
        let cut = |y: f64| x0 + (x1 - x0) * (y - y0) / (y1 - y0);
        match (within(y0), within(y1)) {
            (true, true) => now.push(put(x1, y1)),
            (true, false) => {
                let y = if y1 > high { high } else { low };
                now.push(put(cut(y), y));
                end(&mut now, &mut lines);
            }
            (false, true) => {
                let y = if y0 > high { high } else { low };
                now = vec![put(cut(y), y), put(x1, y1)];
            }
            _ => {}
        }
    }
    end(&mut now, &mut lines);
    if lines.is_empty() {
        return None;
    }
    let marks = places.iter().map(|p| (*p, f(*p))).filter(|p| within(p.1) && p.0.abs() < wide).map(|p| put(p.0, p.1)).collect();
    Some(Graph { x: (-wide as f32, wide as f32), y: (low as f32, high as f32), lines, marks })
}
fn special_is_flat(v: &[f64]) -> bool {
    let (a, b) = v.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(*v), b.max(*v)));
    b - a < 1e-6
}
/// Without the points that lie on a line between others anyway.
pub fn thinned(v: &[(f32, f32)], by: f32) -> Vec<(f32, f32)> {
    let mut keep = vec![false; v.len()];
    let mut left = vec![(0, v.len().saturating_sub(1))];
    if let (Some(a), true) = (keep.first_mut(), v.len() > 1) {
        *a = true;
    }
    if let Some(b) = keep.last_mut() {
        *b = true;
    }
    while let Some((a, b)) = left.pop() {
        let far = (a + 1..b).map(|i| (i, crate::board::off(v[i], v[a], v[b]))).max_by(|p, q| p.1.total_cmp(&q.1));
        if let Some((i, d)) = far.filter(|f| f.1 > by) {
            let _ = d;
            keep[i] = true;
            left.extend([(a, i), (i, b)]);
        }
    }
    v.iter().zip(keep).filter(|p| p.1).map(|p| *p.0).collect()
}

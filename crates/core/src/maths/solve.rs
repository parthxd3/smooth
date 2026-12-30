//! What a letter has to be so that something is true.
use super::algebra::{of, rational_roots, Atom, How, Sum, Q};
use super::read::{name, num, two, E};
use super::show::{brief, equals, show};
use super::{calculus, Known};
use crate::i18n::tr;

/// Where `f` goes through nothing between two places on different sides of it.
fn between(f: &mut impl FnMut(f64) -> f64, mut a: f64, mut b: f64) -> f64 {
    let up = f(a) < 0.0;
    for _ in 0..200 {
        let m = (a + b) / 2.0;
        if m == a || m == b {
            break;
        }
        if (f(m) < 0.0) == up {
            a = m
        } else {
            b = m
        }
    }
    (a + b) / 2.0
}
/// All real places where a sum of powers is nothing. Between two turning points there is at most one.
pub fn roots(p: &[f64]) -> Vec<f64> {
    let n = p.len().saturating_sub(1);
    match n {
        0 => return vec![],
        1 => return vec![-p[0] / p[1]],
        2 => {
            let (a, b, c) = (p[2], p[1], p[0]);
            let d = b * b - 4.0 * a * c;
            // What only the rounding made less or more than nothing.
            if d.abs() <= 1e-12 * (b * b).max((4.0 * a * c).abs()) {
                return vec![-b / (2.0 * a)];
            }
            if d < 0.0 {
                return vec![];
            }
            // The one that does not lose digits, and the other from it.
            let q = -(b + d.sqrt().copysign(b)) / 2.0;
            let mut v = vec![q / a, c / q];
            v.sort_by(f64::total_cmp);
            return v;
        }
        _ => {}
    }
    let mut f = |x: f64| p.iter().rev().fold(0.0, |v, c| v * x + c);
    let slope: Vec<f64> = p.iter().enumerate().skip(1).map(|(i, c)| c * i as f64).collect();
    let far = 1.0 + p[..n].iter().map(|c| (c / p[n]).abs()).fold(0.0, f64::max);
    let mut at = vec![-far];
    at.extend(roots(&slope));
    at.push(far);
    let mut v: Vec<f64> = vec![];
    for x in &at {
        // It may only touch.
        let size: f64 = p.iter().enumerate().map(|(i, c)| (c * x.powi(i as i32)).abs()).sum();
        if f(*x).abs() <= 1e-12 * size {
            v.push(*x);
        }
    }
    for w in at.windows(2) {
        if f(w[0]) * f(w[1]) < 0.0 {
            v.push(between(&mut f, w[0], w[1]));
        }
    }
    v.sort_by(f64::total_cmp);
    v.dedup_by(|a, b| (*a - *b).abs() <= 1e-7 * (1.0 + b.abs()));
    v
}

/// What was found by looking at many places. It may miss some.
#[derive(Default)]
pub struct Found {
    /// Where it is nothing, the nearest first.
    pub zeros: Vec<f64>,
    /// Where it jumps, or begins and ends to have a value.
    pub edges: Vec<f64>,
}
pub fn found(e: &E, x: char, k: &Known) -> Found {
    let mut own = k.clone();
    own.s.remove(&x);
    let mut f = |v: f64| {
        own.v.insert(x, v);
        e.value(&own)
    };
    let steep = calculus::slope(e, x, 1);
    let mut other = k.clone();
    let mut g = |v: f64| {
        other.v.insert(x, v);
        steep.as_ref().map_or(f64::NAN, |s| s.value(&other))
    };
    let at = |i: i32| (i as f64 * 0.005 + 0.000_37).sinh();
    let mut out = Found::default();
    let v: Vec<(f64, f64)> = (-1801..=1800).map(|i| (at(i), f(at(i)))).collect();
    for (i, w) in v.windows(2).enumerate() {
        let (a, b) = (w[0], w[1]);
        if a.1.is_finite() != b.1.is_finite() {
            let (mut yes, mut no) = if a.1.is_finite() { (a.0, b.0) } else { (b.0, a.0) };
            for _ in 0..80 {
                let m = (yes + no) / 2.0;
                if f(m).is_finite() {
                    yes = m;
                } else {
                    no = m;
                }
            }
            // What is nearly a round number is one.
            let edge = Q::near(yes).map_or(yes, Q::value);
            if f(edge).abs() < 1e-9 {
                out.zeros.push(edge);
            }
            out.edges.push(edge);
        } else if a.1 * b.1 < 0.0 {
            let x = between(&mut f, a.0, b.0);
            // Where it jumps from one side to the other there is no solution.
            if f(x).abs() <= 1e-6 * (a.1.abs() + b.1.abs()) {
                out.zeros.push(x);
            } else {
                out.edges.push(x);
            }
        } else if a.1 == 0.0 {
            out.zeros.push(a.0);
        } else if i > 0 && v[i - 1].1.abs() > a.1.abs() && b.1.abs() > a.1.abs() && a.1.abs() < 0.01 * (1.0 + v[i - 1].1.abs()) {
            // It may only touch, where it is neither steep up nor down.
            let (l, r) = (v[i - 1].0, b.0);
            if g(l) * g(r) < 0.0 {
                let x = between(&mut g, l, r);
                if f(x).abs() < 1e-11 * (1.0 + x.abs()) {
                    out.zeros.push(x);
                }
            }
        }
    }
    out.zeros.sort_by(|a, b| a.abs().total_cmp(&b.abs()));
    out.zeros.dedup_by(|a, b| (*a - *b).abs() <= 1e-9 * (1.0 + b.abs()));
    out
}

/// A solution, and the same exactly if that is known.
#[derive(Clone, Debug)]
pub struct Root {
    pub v: f64,
    pub s: Option<Sum>,
}
/// All that makes both sides the same.
#[derive(Debug)]
enum Zeros {
    All,
    /// The solutions, `(p ± r)` if two of them are like that, and whether there may be more.
    Some(Vec<Root>, Option<Pair>, bool),
    /// None that is real, but these two.
    Not(Pair),
}
#[derive(Clone, Debug)]
struct Pair {
    middle: Sum,
    off: Sum,
}
impl Pair {
    fn both(&self) -> Option<[Sum; 2]> {
        Some([self.middle.less(&self.off)?, self.middle.plus(&self.off)?])
    }
    /// `1 ± √2`, or `(1 ± √5)/2`.
    fn write(&self, how: How) -> String {
        let sign = |s: &Sum| s.write(how).replace('-', "−");
        if self.middle.is_zero() {
            return format!("±{}", sign(&self.off));
        }
        let below = self.middle.0.values().chain(self.off.0.values()).map(|q| q.d).max().unwrap_or(1);
        let whole = |s: &Sum| s.scaled(Q::whole(below)).filter(|s| s.0.values().all(|q| q.d == 1));
        match (whole(&self.middle), whole(&self.off)) {
            (Some(m), Some(o)) if below > 1 => format!("({} ± {})/{below}", sign(&m), sign(&o)),
            _ => format!("{} ± {}", sign(&self.middle), sign(&self.off)),
        }
    }
}
/// The places where `l` and `r` are the same.
fn zeros(l: &E, r: &E, x: char, k: &Known) -> Zeros {
    let real = |v: f64| {
        let k = k.with(x, v);
        l.value(&k).is_finite() && r.value(&k).is_finite()
    };
    let exactly = || -> Option<Zeros> {
        let (above, below) = of(l, k)?.less(&of(r, k)?)?.tidy()?.fraction()?;
        if above.is_zero() {
            return Some(Zeros::All);
        }
        if !above.has(&Atom::Var(x)) {
            return above.plain().then(|| Zeros::Some(vec![], None, false));
        }
        let allowed = |v: f64| below.value(&k.with(x, v)).abs() > 1e-9 && real(v);
        let Some(p) = above.poly(x) else {
            // Powers with other numbers than fractions in front of them.
            let mut p = vec![0.0; 1];
            for (t, c) in &above.0 {
                let (own, rest): (Vec<_>, Vec<_>) = t.iter().cloned().partition(|a| a.0 == Atom::Var(x));
                let rest = Sum([(rest, *c)].into_iter().collect());
                let n = match own[..] {
                    [] => 0,
                    [(_, Q { n: n @ 1..=60, d: 1 })] => n as usize,
                    _ => return None,
                };
                if !rest.plain() || rest.has(&Atom::I) {
                    return None;
                }
                p.resize(p.len().max(n + 1), 0.0);
                p[n] += rest.value(k);
            }
            return Some(Zeros::Some(roots(&p).into_iter().filter(|v| allowed(*v)).map(|v| Root { v, s: None }).collect(), None, false));
        };
        let (plain, rest) = rational_roots(&p)?;
        let mut v: Vec<Root> = vec![];
        for q in plain {
            if allowed(q.value()) && !v.iter().any(|r| r.v == q.value()) {
                v.push(Root { v: q.value(), s: Some(Sum::q(q)) });
            }
        }
        let mut pair = None;
        if let [c, b, a] = rest[..] {
            let half = Q::ONE.over(a.times(Q::whole(2))?)?;
            let disc = b.times(b)?.plus(a.times(c)?.times(Q::whole(-4))?)?;
            let off = Sum::q(disc).power(Q { n: 1, d: 2 })?.scaled(Q { n: half.n.abs(), d: half.d })?;
            let two = Pair { middle: Sum::q(b.minus().times(half)?), off };
            if disc.n < 0 {
                if v.is_empty() {
                    return Some(Zeros::Not(two));
                }
            } else {
                let both = two.both()?.map(|s| Root { v: s.value(k), s: Some(s) });
                if both.iter().all(|r| allowed(r.v)) {
                    pair = v.is_empty().then_some(two);
                }
                v.extend(both.into_iter().filter(|r| allowed(r.v)));
            }
        } else if rest.len() > 3 {
            v.extend(roots(&rest.iter().map(|q| q.value()).collect::<Vec<_>>()).into_iter().filter(|v| allowed(*v)).map(|v| Root { v, s: None }));
        }
        v.sort_by(|a, b| a.v.total_cmp(&b.v));
        Some(Zeros::Some(v, pair, false))
    };
    exactly().unwrap_or_else(|| {
        let f = found(&two('-', l.clone(), r.clone()), x, k);
        let more = f.zeros.len() > 4;
        let mut v: Vec<f64> = f.zeros.into_iter().take(4).collect();
        v.sort_by(f64::total_cmp);
        Zeros::Some(v.into_iter().map(|v| Root { v, s: None }).collect(), None, more)
    })
}

/// The unknown of an equation, if it is the only one: what to say, and its value if there is only one.
pub fn alone(l: &E, r: &E, x: char, k: &Known, how: How) -> (Option<String>, Option<Root>) {
    let k = &k.without(x);
    let (v, pair, more) = match zeros(l, r, x, k) {
        Zeros::All => return (Some(tr("True for every number").into()), None),
        Zeros::Not(p) => return (Some(format!("{}; {} = {}", tr("No real solution"), name(x), p.write(how))), None),
        Zeros::Some(v, p, more) => (v, p, more),
    };
    // What was looked for in many places and not found may still be somewhere.
    let sure = of(l, k).zip(of(r, k)).and_then(|(a, b)| a.less(&b)?.fraction()?.0.poly(x)).is_some();
    match &v[..] {
        [] => {
            let none = sure || !l.has(x) && !r.has(x);
            return (none.then(|| tr("No solution").into()).or_else(|| never(l, r, x, k)), None);
        }
        [one] => return (Some(equals(x, one.v, one.s.as_ref(), how)), Some(one.clone())),
        [a, b] if !more => {
            if let Some(p) = pair {
                let s = format!("{} = {}", name(x), p.write(how));
                let near = |v: f64| super::show::decimal(v, how.comma).0;
                return (Some(if p.middle.is_zero() { format!("{s} ≈ ±{}", near(b.v)) } else { format!("{s} ≈ {}; {}", near(a.v), near(b.v)) }), None);
            }
            if (a.v + b.v).abs() < 1e-12 * b.v.abs() {
                let s = show(b.v, b.s.as_ref(), how, "");
                let s = match s.strip_prefix("≈ ") {
                    Some(s) => format!("{} ≈ ±{s}", name(x)),
                    None => format!("{} = ±{}", name(x), s.replace("≈ ", "≈ ±")),
                };
                return (Some(s), None);
            }
        }
        _ => {}
    }
    let dots = if more || v.len() > 6 { "; …" } else { "" };
    (Some(v.iter().take(6).map(|r| equals(x, r.v, r.s.as_ref(), how)).collect::<Vec<_>>().join("; ") + dots), None)
}
/// `sin(x) = 2` cannot be: it is not true anywhere, and never close to it.
fn never(l: &E, r: &E, x: char, k: &Known) -> Option<String> {
    let mut k = k.clone();
    let mut least = f64::INFINITY;
    let mut seen = 0;
    for i in -400..=400 {
        k.v.insert(x, (i as f64 * 0.02).sinh() * 1.7 + 0.013);
        let d = (l.value(&k) - r.value(&k)).abs();
        if d.is_finite() {
            seen += 1;
            least = least.min(d);
        }
    }
    (seen > 50 && least > 0.05).then(|| tr("No solution").into())
}

/// Whether what these signs say about the numbers between them is true.
fn holds(v: &[f64], signs: &[char]) -> bool {
    signs.iter().zip(v.windows(2)).all(|(s, w)| {
        let (a, b) = (w[0], w[1]);
        let same = (a - b).abs() <= 1e-10 * a.abs().max(b.abs()).max(1.0);
        match s {
            '<' => a < b && !same,
            '>' => a > b && !same,
            '≤' => a <= b || same,
            '≥' => a >= b || same,
            _ => !same,
        }
    }) && v.iter().all(|v| !v.is_nan())
}
/// `2x + 3 < 7`: where that is true.
pub fn than(parts: &[E], signs: &[char], x: Option<char>, k: &Known, how: How) -> Option<String> {
    let Some(x) = x else {
        let v: Vec<f64> = parts.iter().map(|p| p.value(k)).collect();
        return v.iter().all(|v| !v.is_nan()).then(|| if holds(&v, signs) { "✓".into() } else { "✗".into() });
    };
    let k = k.without(x);
    let mut own = k.clone();
    let mut is = |v: f64| {
        own.v.insert(x, v);
        holds(&parts.iter().map(|p| p.value(&own)).collect::<Vec<_>>(), signs)
    };
    // Between these places nothing changes.
    let mut at: Vec<Root> = vec![];
    let mut more = false;
    for w in parts.windows(2) {
        match zeros(&w[0], &w[1], x, &k) {
            Zeros::Some(v, _, m) => {
                at.extend(v);
                more |= m;
            }
            Zeros::All | Zeros::Not(_) => {}
        }
        // Where something has no value, or jumps.
        let below = |e: &E| of(e, &k).and_then(|s| s.fraction()).map(|f| f.1);
        for e in [&w[0], &w[1]] {
            match below(e) {
                Some(b) if b.poly(x).is_some() => {
                    if b.has(&Atom::Var(x)) {
                        if let Zeros::Some(v, ..) = zeros(&b.back(), &num(0.0), x, &k) {
                            at.extend(v);
                        }
                    }
                    if !of(e, &k).is_some_and(|s| s.fraction().is_some_and(|f| f.0.poly(x).is_some())) {
                        at.extend(found(e, x, &k).edges.into_iter().map(|v| Root { v, s: None }));
                    }
                }
                _ => at.extend(found(e, x, &k).edges.into_iter().map(|v| Root { v, s: None })),
            }
        }
    }
    at.sort_by(|a, b| a.v.total_cmp(&b.v).then(b.s.is_some().cmp(&a.s.is_some())));
    at.dedup_by(|a, b| (a.v - b.v).abs() <= 1e-9 * (1.0 + b.v.abs()));
    // The parts where it is true: from and to, and whether the ends belong to them.
    type End = Option<(usize, bool)>;
    let mut out: Vec<(End, End)> = vec![];
    let n = at.len();
    let mut open: Option<End> = None;
    for i in 0..=n {
        let middle = match (i.checked_sub(1).map(|i| at[i].v), at.get(i).map(|a| a.v)) {
            (None, None) => 0.37,
            (None, Some(b)) => b - 1.0 - b.abs() * 0.1,
            (Some(a), None) => a + 1.0 + a.abs() * 0.1,
            (Some(a), Some(b)) => (a + b) / 2.0,
        };
        let inside = is(middle);
        if inside && open.is_none() {
            open = Some(i.checked_sub(1).map(|i| (i, false)));
        }
        if !inside {
            if let Some(from) = open.take() {
                out.push((from, i.checked_sub(1).map(|i| (i, true))));
            }
        }
        if i == n {
            break;
        }
        // And the place itself.
        let here = is(at[i].v);
        match (inside, here) {
            (true, false) => out.push((open.take()?, Some((i, false)))),
            (false, true) => open = Some(Some((i, true))),
            _ => {}
        }
    }
    if let Some(from) = open {
        out.push((from, None));
    }
    let x = name(x);
    let say = |i: usize| brief(at[i].v, at[i].s.as_ref(), how);
    if let [(None, Some((a, false))), (Some((b, false)), None)] = out[..] {
        if a == b {
            return Some(format!("{x} ≠ {}", say(a)));
        }
    }
    match out[..] {
        [] => return Some(tr("No solution").into()),
        [(None, None)] => return Some(tr("True for every number").into()),
        _ => {}
    }
    if out.len() > 5 || more {
        // The ones around the middle say how it goes on.
        out.sort_by(|a, b| {
            let near = |e: &(End, End)| [e.0, e.1].iter().flatten().map(|e| at[e.0].v.abs()).fold(f64::INFINITY, f64::min);
            near(a).total_cmp(&near(b))
        });
        more = out.len() > 3;
        out.truncate(3);
        out.sort_by_key(|e| e.0.map_or(0, |e| e.0 + 1));
    }
    let sign = |with: bool, a: &str, b: &str| if with { b.to_string() } else { a.to_string() };
    let one = |(a, b): &(End, End)| match (a, b) {
        (Some((a, _)), Some((b, _))) if a == b => format!("{x} = {}", say(*a)),
        (Some((a, i)), Some((b, j))) => format!("{} {} {x} {} {}", say(*a), sign(*i, "<", "≤"), sign(*j, "<", "≤"), say(*b)),
        (Some((a, i)), None) => format!("{x} {} {}", sign(*i, ">", "≥"), say(*a)),
        (None, Some((b, j))) => format!("{x} {} {}", sign(*j, "<", "≤"), say(*b)),
        _ => String::new(),
    };
    let mut s = out.iter().map(one).collect::<Vec<_>>().join("; ");
    if let [(a, b)] = out[..] {
        // With one end, there is room for how much that is.
        if let (Some((i, _)), None) | (None, Some((i, _))) = (a, b) {
            let (near, all) = super::show::decimal(at[i].v, how.comma);
            if !all && !s.ends_with(&near) {
                s += &format!(" ≈ {near}");
            }
        }
    }
    Some(if more { s + "; …" } else { s })
}

/// What came out of several equations together.
pub enum Together {
    One(Vec<f64>),
    Several(Vec<Vec<f64>>, bool),
    Never,
}
/// As many unknowns as equations.
pub fn together(eqs: &[(&E, &E)], x: &[char], k: &Known) -> Option<Together> {
    let n = x.len();
    let mut own = k.clone();
    x.iter().for_each(|x| {
        own.s.remove(x);
    });
    let mut at = |e: &(&E, &E), v: &[f64]| {
        x.iter().zip(v).for_each(|(x, v)| {
            own.v.insert(*x, *v);
        });
        e.0.value(&own) - e.1.value(&own)
    };
    let mut m: Vec<Vec<f64>> = vec![];
    for e in eqs {
        let zero = at(e, &vec![0.0; n]);
        let mut row: Vec<f64> = (0..n).map(|i| at(e, &(0..n).map(|j| (i == j) as u8 as f64).collect::<Vec<_>>()) - zero).collect();
        // At some other place it has to be what these say, or one of them is raised or multiplied with another.
        let v: Vec<f64> = (0..n).map(|i| 1.7 + 0.9 * i as f64).collect();
        let say: f64 = zero + row.iter().zip(&v).map(|(a, b)| a * b).sum::<f64>();
        let is = at(e, &v);
        if !is.is_finite() || (say - is).abs() > 1e-9 * (1.0 + is.abs()) {
            return bent(eqs, n, &mut at);
        }
        row.push(-zero);
        m.push(row);
    }
    let mut rank = 0;
    for i in 0..n {
        let best = (rank..m.len()).max_by(|a, b| m[*a][i].abs().total_cmp(&m[*b][i].abs()));
        let Some(best) = best.filter(|b| m[*b][i].abs() > 1e-10) else { continue };
        m.swap(rank, best);
        for j in (0..m.len()).filter(|j| *j != rank) {
            let by = m[j][i] / m[rank][i];
            for c in i..=n {
                m[j][c] -= by * m[rank][c];
            }
        }
        rank += 1;
    }
    // Equations that are left over must not say anything else.
    if m[rank..].iter().any(|r| r[n].abs() > 1e-9) {
        return Some(Together::Never);
    }
    (rank == n).then(|| Together::One((0..n).map(|i| m[i][n] / m[i][i]).collect()))
}
/// Steps downhill from many places, until nothing new turns up.
fn bent(eqs: &[(&E, &E)], n: usize, at: &mut impl FnMut(&(&E, &E), &[f64]) -> f64) -> Option<Together> {
    let starts: &[f64] = match n {
        2 => &[0.6, -0.7, 1.9, -2.1, 4.3, -4.7, 9.1, -9.7, 27.0, -29.0, 0.05],
        3 => &[0.6, -0.7, 2.1, -2.3, 7.1, -7.7],
        _ => return None,
    };
    let mut out: Vec<Vec<f64>> = vec![];
    for i in 0..starts.len().pow(n as u32) {
        let mut v: Vec<f64> = (0..n).map(|d| starts[i / starts.len().pow(d as u32) % starts.len()]).collect();
        let mut size = f64::INFINITY;
        for _ in 0..50 {
            let f: Vec<f64> = eqs[..n].iter().map(|e| at(e, &v)).collect();
            size = f.iter().map(|f| f.abs()).fold(0.0, f64::max);
            if !size.is_finite() || size < 1e-13 {
                break;
            }
            // The slopes, and then the step that would bring all of them to nothing.
            let mut m: Vec<Vec<f64>> = vec![vec![0.0; n + 1]; n];
            for c in 0..n {
                let h = 1e-6 * (1.0 + v[c].abs());
                let was = v[c];
                v[c] = was + h;
                let up: Vec<f64> = eqs[..n].iter().map(|e| at(e, &v)).collect();
                v[c] = was - h;
                for r in 0..n {
                    m[r][c] = (up[r] - at(&eqs[r], &v)) / (2.0 * h);
                }
                v[c] = was;
            }
            (0..n).for_each(|r| m[r][n] = -f[r]);
            let mut good = true;
            for i in 0..n {
                let Some(b) = (i..n).max_by(|a, b| m[*a][i].abs().total_cmp(&m[*b][i].abs())).filter(|b| m[*b][i].abs() > 1e-12) else {
                    good = false;
                    break;
                };
                m.swap(i, b);
                for j in (0..n).filter(|j| *j != i) {
                    let by = m[j][i] / m[i][i];
                    (i..=n).for_each(|c| m[j][c] -= by * m[i][c]);
                }
            }
            if !good {
                break;
            }
            let step: Vec<f64> = (0..n).map(|i| m[i][n] / m[i][i]).collect();
            let long = step.iter().map(|s| s.abs()).fold(0.0, f64::max);
            if !long.is_finite() {
                break;
            }
            let by = (50.0 / long).min(1.0);
            v.iter_mut().zip(&step).for_each(|(v, s)| *v += by * s);
            if long < 1e-14 * (1.0 + v.iter().map(|v| v.abs()).fold(0.0, f64::max)) {
                break;
            }
        }
        // Next to a fraction it is that fraction.
        for a in &mut v {
            if let Some(q) = Q::near((*a * 1e8).round() / 1e8).filter(|q| q.d <= 50 && (q.value() - *a).abs() < 1e-7) {
                *a = q.value();
            }
        }
        let good = size < 1e-9 && eqs.iter().all(|e| at(e, &v).abs() < 1e-7);
        if good && !out.iter().any(|o| o.iter().zip(&v).all(|(a, b)| (a - b).abs() < 1e-5 * (1.0 + b.abs()))) {
            out.push(v);
            if out.len() > 8 {
                break;
            }
        }
    }
    let more = out.len() > 4;
    out.sort_by(|a, b| a.iter().map(|v| v.abs()).sum::<f64>().total_cmp(&b.iter().map(|v| v.abs()).sum()));
    out.truncate(4);
    out.sort_by(|a, b| a.iter().zip(b).map(|(a, b)| a.total_cmp(b)).find(|o| o.is_ne()).unwrap_or(std::cmp::Ordering::Equal));
    match out.len() {
        0 => None,
        1 => out.pop().map(Together::One),
        _ => Some(Together::Several(out, more)),
    }
}

/// A formula turned round for one of its letters: `a = F/m`.
pub fn turned(l: &E, r: &E, x: char, k: &Known, how: How) -> Option<String> {
    let whole = of(l, k)?.less(&of(r, k)?)?.fraction()?.0;
    // Where it stands in only one power, all the rest goes to the other side.
    let mut by: Option<Q> = None;
    let (mut with, mut rest) = (Sum::zero(), Sum::zero());
    let mut simple = true;
    for (t, c) in &whole.0 {
        let own = t.iter().find(|a| a.0 == Atom::Var(x)).map(|a| a.1);
        let one = Sum([(t.iter().filter(|a| a.0 != Atom::Var(x)).cloned().collect(), *c)].into_iter().collect());
        if one.has(&Atom::Var(x)) || own.is_some_and(|e| by.is_some_and(|b| b != e)) {
            simple = false;
            break;
        }
        if own.is_some() {
            by = own;
            with = with.plus(&one)?;
        } else {
            rest = rest.plus(&one)?;
        }
    }
    let x_name = name(x);
    if let (true, Some(e)) = (simple, by) {
        let (above, below) = rest.minus().over(&with)?.fraction()?;
        let text = ratio(&above, &below, how);
        if e == Q::ONE {
            return Some(format!("{x_name} = {text}"));
        }
        let body = if text.chars().count() == 1 { text } else { format!("({text})") };
        return Some(match (e.n, e.d) {
            (2, 1) => format!("{x_name} = ±√{body}"),
            (3, 1) => format!("{x_name} = ∛{body}"),
            (1, 2) => format!("{x_name} = {body}²"),
            (n, d) => format!("{x_name} = {body}^({d}{})", if n == 1 { String::new() } else { format!("/{n}") }),
        });
    }
    // Under a function: one layer after the other.
    let (mut l, mut r) = if l.has(x) { (l.clone(), r.clone()) } else { (r.clone(), l.clone()) };
    if r.has(x) {
        return None;
    }
    for _ in 0..40 {
        (l, r) = match l {
            E::Var(_) => {
                let (a, b) = of(&r, k)?.fraction()?;
                return Some(format!("{x_name} = {}", ratio(&a, &b, how)));
            }
            E::Neg(a) => (*a, E::Neg(r.into())),
            E::Two(op, a, b) => match (op, a.has(x), b.has(x)) {
                (_, true, true) => return None,
                ('+', true, _) => (*a, two('-', r, *b)),
                ('+', ..) => (*b, two('-', r, *a)),
                ('-', true, _) => (*a, two('+', r, *b)),
                ('-', ..) => (*b, two('-', *a, r)),
                ('*', true, _) => (*a, two('/', r, *b)),
                ('*', ..) => (*b, two('/', r, *a)),
                ('/', true, _) => (*a, two('*', r, *b)),
                ('/', ..) => (*b, two('/', *a, r)),
                ('^', true, _) => (*a, two('^', r, two('/', num(1.0), *b))),
                ('^', ..) => (*b, two('/', E::Fn("ln", r.into()), E::Fn("ln", a))),
                _ => return None,
            },
            E::Fn(n, a) => {
                let back = match n {
                    "ln" => E::Fn("exp", r.into()),
                    "exp" => E::Fn("ln", r.into()),
                    "log" => two('^', num(10.0), r),
                    "sqrt" => two('^', r, num(2.0)),
                    "cbrt" => two('^', r, num(3.0)),
                    "sin" => E::Fn("asin", r.into()),
                    "cos" => E::Fn("acos", r.into()),
                    "tan" => E::Fn("atan", r.into()),
                    "asin" => E::Fn("sin", r.into()),
                    "acos" => E::Fn("cos", r.into()),
                    "atan" => E::Fn("tan", r.into()),
                    _ => return None,
                };
                (*a, back)
            }
            _ => return None,
        };
    }
    None
}
/// One over the other, as one writes it.
pub fn ratio(above: &Sum, below: &Sum, how: How) -> String {
    if below.rational() == Some(Q::ONE) {
        return above.write(how);
    }
    let group = |s: &Sum| {
        let t = s.write(how);
        if s.0.len() > 1 || t.contains('/') || t.contains('·') {
            format!("({t})")
        } else {
            t
        }
    };
    if let (1, Some(s)) = (below.0.len(), above.over(below).filter(|s| above.0.len() == 1 && s.0.len() == 1)) {
        return s.write(how);
    }
    let top = if above.0.len() > 1 { format!("({})", above.write(how)) } else { above.write(how) };
    let bottom = match below.factored(how) {
        Some(f) => format!("({f})"),
        None if below.0.len() == 1 => {
            let t = group(below);
            // `2x` below a bar needs brackets when it is written in one line.
            if t.chars().count() > 1 && !t.starts_with('(') && below.0.keys().next().is_some_and(|t| !t.is_empty()) && !below.0.values().all(|c| *c == Q::ONE)
                || below.0.keys().any(|t| t.len() > 1) && !t.starts_with('(')
            {
                format!("({t})")
            } else {
                t
            }
        }
        None => group(below),
    };
    format!("{top}/{bottom}")
}

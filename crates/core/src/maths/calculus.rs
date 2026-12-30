//! Slopes, areas, long sums, and where something goes.
use super::algebra::{function, of, raise, Atom, Sum, Term, Q};
use super::read::E;
use super::Known;
use std::collections::BTreeMap;

thread_local! {
    /// How often something may still be worked out for this line.
    static LEFT: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}
/// Sums within sums within sums would go on for ever. Every line starts anew.
pub fn begin() {
    LEFT.set(1_500_000);
}
/// Whether there is still time for one more.
pub fn spend() -> bool {
    LEFT.set(LEFT.get().saturating_sub(1));
    LEFT.get() > 0
}

/// How steep it is, as something that can be worked out in its turn.
pub fn slope(e: &E, x: char, times: u32) -> Option<E> {
    let mut s = of(e, &Known::default())?;
    for _ in 0..times {
        s = steep(&s, x)?.tidy()?;
    }
    Some(s.back())
}
/// The same for a sum.
pub fn steep(s: &Sum, x: char) -> Option<Sum> {
    let mut out = Sum::zero();
    for (t, c) in &s.0 {
        for (i, (a, e)) in t.iter().enumerate() {
            let d = inner(a, x)?;
            if d.is_zero() {
                continue;
            }
            let rest = t.iter().enumerate().filter(|(k, _)| *k != i).map(|a| a.1.clone()).collect::<Term>();
            let rest = Sum(BTreeMap::from([(rest, *c)]));
            let own = Sum(BTreeMap::from([(vec![(a.clone(), Q::ONE)], Q::ONE)])).power(e.plus(Q::whole(-1))?)?;
            out = out.plus(&rest.times(&own)?.times(&d)?.scaled(*e)?)?;
        }
    }
    Some(out)
}
fn inner(a: &Atom, x: char) -> Option<Sum> {
    let one = Sum::whole(1);
    Some(match a {
        Atom::Var(c) if *c == x => one,
        Atom::Sum(s) => steep(s, x)?,
        Atom::Raise(b, up) => {
            let (db, du) = (steep(b, x)?, steep(up, x)?);
            let itself = Sum::atom(a.clone());
            let grown = du.times(&function("ln", b)?)?;
            let based = if db.is_zero() { db } else { up.times(&db)?.over(b)? };
            itself.times(&grown.plus(&based)?)?
        }
        Atom::Fn(n, u) => {
            let d = steep(u, x)?;
            if d.is_zero() {
                return Some(d);
            }
            let square = |s: &Sum| s.power(Q::whole(2));
            let under = |s: Sum, p: Q| s.power(p);
            let half = Q { n: -1, d: 2 };
            let minus = Q::whole(-1);
            d.times(&match *n {
                "sin" => function("cos", u)?,
                "cos" => function("sin", u)?.minus(),
                "tan" => under(function("cos", u)?, Q::whole(-2))?,
                "ln" => under(u.clone(), minus)?,
                "log" => under(u.times(&function("ln", &Sum::whole(10))?)?, minus)?,
                "abs" => u.over(&Sum::atom(a.clone()))?,
                "asin" => under(one.less(&square(u)?)?, half)?,
                "acos" => under(one.less(&square(u)?)?, half)?.minus(),
                "atan" => under(one.plus(&square(u)?)?, minus)?,
                "sinh" => function("cosh", u)?,
                "cosh" => function("sinh", u)?,
                "tanh" => under(function("cosh", u)?, Q::whole(-2))?,
                "asinh" => under(square(u)?.plus(&one)?, half)?,
                "acosh" => under(square(u)?.less(&one)?, half)?,
                "atanh" => under(one.less(&square(u)?)?, minus)?,
                _ => return None,
            })?
        }
        _ => Sum::zero(),
    })
}

/// What has this slope, if it can be found. Whatever is found is tried out, so it is right or not there.
pub fn whole(s: &Sum, x: char) -> Option<Sum> {
    let all = pieces(s, x, 0).or_else(|| swapped(s, x))?;
    let back = steep(&all, x)?;
    let mut others: Known = Known::default();
    for (i, c) in s.letters().into_iter().filter(|c| *c != x).enumerate() {
        others.v.insert(c, 1.3 + 0.7 * i as f64);
    }
    let mut same = 0;
    for at in [0.31, 0.77, 1.43, 2.9, -0.6, -1.7, 5.3] {
        others.v.insert(x, at);
        let (a, b) = (s.value(&others), back.value(&others));
        if a.is_finite() && b.is_finite() {
            if (a - b).abs() > 1e-7 * (1.0 + a.abs()) {
                return None;
            }
            same += 1;
        }
    }
    (same >= 2).then_some(all)
}
fn pieces(s: &Sum, x: char, deep: u32) -> Option<Sum> {
    let mut out = Sum::zero();
    for (t, c) in &s.0 {
        let (own, rest): (Term, Term) = t.iter().cloned().partition(|a| Sum::atom(a.0.clone()).has(&Atom::Var(x)));
        let rest = Sum(BTreeMap::from([(rest, *c)]));
        out = out.plus(&rest.times(&piece(&own, x, deep)?)?)?;
    }
    Some(out)
}
/// `ax + b`: both of them.
fn straight(s: &Sum, x: char) -> Option<(Sum, Sum)> {
    let a = steep(s, x)?;
    if a.is_zero() || a.has(&Atom::Var(x)) {
        return None;
    }
    let b = s.less(&a.times(&Sum::var(x))?)?;
    (!b.has(&Atom::Var(x))).then_some((a, b))
}
/// What has the slope `f(x)`, for the functions one knows by heart.
fn by_heart(n: &str, u: &Sum) -> Option<Sum> {
    let f = |n: &'static str| function(n, u);
    let size = |s: Sum| function("ln", &function("abs", &s)?);
    Some(match n {
        "sin" => f("cos")?.minus(),
        "cos" => f("sin")?,
        "tan" => size(f("cos")?)?.minus(),
        "sinh" => f("cosh")?,
        "cosh" => f("sinh")?,
        "tanh" => function("ln", &f("cosh")?)?,
        "ln" => u.times(&f("ln")?)?.less(u)?,
        "atan" => u.times(&f("atan")?)?.less(&function("ln", &u.power(Q::whole(2))?.plus(&Sum::whole(1))?)?.scaled(Q { n: 1, d: 2 })?)?,
        "asin" => u.times(&f("asin")?)?.plus(&Sum::whole(1).less(&u.power(Q::whole(2))?)?.power(Q { n: 1, d: 2 })?)?,
        "acos" => u.times(&f("acos")?)?.less(&Sum::whole(1).less(&u.power(Q::whole(2))?)?.power(Q { n: 1, d: 2 })?)?,
        _ => return None,
    })
}
/// A product, all of which has the letter in it.
fn piece(t: &Term, x: char, deep: u32) -> Option<Sum> {
    if deep > 14 {
        return None;
    }
    let var = Sum::var(x);
    let one = Q::ONE;
    let single = |a: &Atom, e: Q| Sum(BTreeMap::from([(vec![(a.clone(), e)], one)]));
    // What the power of x is, and what stands next to it.
    let power = t.iter().find(|a| a.0 == Atom::Var(x)).map_or(Q::ZERO, |a| a.1);
    let others: Vec<&(Atom, Q)> = t.iter().filter(|a| a.0 != Atom::Var(x)).collect();
    // One over the letter, or over something straight, is a logarithm.
    let climb = |u: &Sum, e: Q| -> Option<Sum> {
        if e == Q::whole(-1) {
            return function("ln", &function("abs", u)?);
        }
        let up = e.plus(one)?;
        u.power(up)?.scaled(one.over(up)?)
    };
    match others[..] {
        [] if power.n == 0 => Some(var),
        [] => climb(&var, power),
        [(a, e)] => {
            let n = (power.d == 1 && power.n >= 0).then_some(power.n);
            match a {
                Atom::Sum(u) => {
                    if let (Some((a, b)), Some(n)) = (straight(u, x), n) {
                        // With u = ax + b in place of it: x is (u − b)/a.
                        let y = 'υ';
                        let back = Sum::var(y).less(&b)?.over(&a)?;
                        let all = if n == 0 { Sum::whole(1) } else { back.power(power)? }.times(&single(&Atom::Var(y), *e))?;
                        let mut out = Sum::zero();
                        for (t, c) in &all.0 {
                            let e = t.iter().find(|a| a.0 == Atom::Var(y)).map_or(Q::ZERO, |a| a.1);
                            let rest: Term = t.iter().filter(|a| a.0 != Atom::Var(y)).cloned().collect();
                            out = out.plus(&climb(u, e)?.times(&Sum(BTreeMap::from([(rest, *c)])))?)?;
                        }
                        return out.over(&a);
                    }
                    bowl(u, *e, x, n?)
                }
                Atom::Fn(name, u) => {
                    let (a, b) = straight(u, x)?;
                    if *e == one {
                        if *name == "ln" || matches!(*name, "atan" | "asin" | "acos") && power.n == 0 {
                            if power.n == 0 {
                                return by_heart(name, u)?.over(&a);
                            }
                            // By parts, the power first.
                            let up = climb(&var, power)?;
                            if power == Q::whole(-1) && b.is_zero() {
                                return function("ln", u)?.power(Q::whole(2))?.scaled(Q { n: 1, d: 2 });
                            }
                            let left = up.times(&a)?.over(u)?;
                            return up.times(&function("ln", u)?)?.less(&pieces(&left, x, deep + 1)?);
                        }
                        let big = by_heart(name, u)?.over(&a)?;
                        return match n? {
                            0 => Some(big),
                            _ => by_parts(power, &big, x, deep),
                        };
                    }
                    if e.d != 1 {
                        return None;
                    }
                    // Squares: `sin² u = (1 − cos 2u)/2`.
                    let double = u.scaled(Q::whole(2))?;
                    let half = Q { n: 1, d: 2 };
                    let rest = |s: Sum| Some(if power.n == 0 { s } else { s.times(&single(&Atom::Var(x), power))? });
                    match (*name, e.n) {
                        ("sin", 2) => pieces(&rest(Sum::whole(1).less(&function("cos", &double)?)?.scaled(half)?)?, x, deep + 1),
                        ("cos", 2) => pieces(&rest(Sum::whole(1).plus(&function("cos", &double)?)?.scaled(half)?)?, x, deep + 1),
                        ("cos", -2) if power.n == 0 => function("tan", u)?.over(&a),
                        ("sin", -2) if power.n == 0 => function("cos", u)?.over(&function("sin", u)?.times(&a)?).map(|s| s.minus()),
                        ("cos", -1) if power.n == 0 => {
                            let s = function("cos", u)?.power(Q::whole(-1))?.plus(&function("tan", u)?)?;
                            function("ln", &function("abs", &s)?)?.over(&a)
                        }
                        ("tan", 2) if power.n == 0 => function("tan", u)?.over(&a)?.less(&var),
                        ("ln", k @ 2..=6) if n.is_some() => {
                            // By parts as often as there are logarithms.
                            let up = climb(&var, power)?;
                            let ln = function("ln", u)?;
                            let left = up.times(&a)?.over(u)?.times(&ln.power(Q::whole(k - 1))?)?.scaled(Q::whole(k))?;
                            up.times(&ln.power(*e)?)?.less(&pieces(&left, x, deep + 1)?)
                        }
                        _ => None,
                    }
                }
                Atom::Raise(b, u) => {
                    let (a, _) = straight(u, x)?;
                    if b.has(&Atom::Var(x)) {
                        return None;
                    }
                    let big = raise(b, u)?.over(&a.times(&function("ln", b)?)?)?;
                    match n? {
                        0 => Some(big),
                        _ => by_parts(power, &big, x, deep),
                    }
                }
                _ => None,
            }
        }
        [(Atom::Fn("cos", u), Q::ONE), (Atom::Fn("sin", v), Q::ONE)] if u == v => {
            let s = function("sin", &u.scaled(Q::whole(2))?)?.scaled(Q { n: 1, d: 2 })?;
            let s = if power.n == 0 { s } else { s.times(&single(&Atom::Var(x), power))? };
            pieces(&s, x, deep + 1)
        }
        // `e^(ax) sin(bx)`, which comes back after two turns.
        [(Atom::Fn(name @ ("sin" | "cos"), u), Q::ONE), (r @ Atom::Raise(base, up), Q::ONE)] if power.n == 0 && *base == Sum::atom(Atom::Euler) => {
            let ((a, _), (b, _)) = (straight(up, x)?, straight(u, x)?);
            let (s, c) = (function("sin", u)?, function("cos", u)?);
            let two = Q::whole(2);
            let all = if *name == "sin" { a.times(&s)?.less(&b.times(&c)?)? } else { a.times(&c)?.plus(&b.times(&s)?)? };
            Sum::atom(r.clone()).times(&all)?.over(&a.power(two)?.plus(&b.power(two)?)?)
        }
        _ => None,
    }
}
/// `x^n` times something whose whole is known.
fn by_parts(n: Q, big: &Sum, x: char, deep: u32) -> Option<Sum> {
    let var = Sum::var(x);
    let less = n.plus(Q::whole(-1))?;
    let left = if less.n == 0 { big.clone() } else { var.power(less)?.times(big)? };
    var.power(n)?.times(big)?.less(&pieces(&left.scaled(n)?, x, deep + 1)?)
}
/// `x^n` over `ax² + bx + c`, or over the root of that.
fn bowl(u: &Sum, e: Q, x: char, n: i128) -> Option<Sum> {
    let p = u.poly(x).filter(|p| p.len() == 3)?;
    let [c, b, a] = [p[0], p[1], p[2]];
    let (s, var) = (Sum::q, Sum::var(x));
    let disc = b.times(b)?.plus(a.times(c)?.times(Q::whole(-4))?)?;
    let slope = var.scaled(a.times(Q::whole(2))?)?.plus(&s(b))?;
    let half = Q { n: 1, d: 2 };
    let base = if e == Q::whole(-1) {
        match disc.n.cmp(&0) {
            std::cmp::Ordering::Less => {
                let r = s(disc.minus()).power(half)?;
                function("atan", &slope.over(&r)?)?.scaled(Q::whole(2))?.over(&r)?
            }
            std::cmp::Ordering::Greater => {
                let r = s(disc).power(half)?;
                let part = slope.less(&r)?.over(&slope.plus(&r)?)?;
                function("ln", &function("abs", &part)?)?.over(&r)?
            }
            _ => slope.power(Q::whole(-1))?.scaled(Q::whole(-2))?,
        }
    } else if e == half.minus() {
        if a.n < 0 {
            let r = s(disc).power(half)?;
            function("asin", &slope.over(&r)?.minus())?.over(&s(a.minus()).power(half)?)?
        } else {
            let r = s(disc.minus()).power(half)?;
            if r.has(&Atom::I) {
                return None;
            }
            function("asinh", &slope.over(&r)?)?.over(&s(a).power(half)?)?
        }
    } else if e == half && n == 0 {
        let off = disc.minus().over(a.times(Q::whole(8))?)?;
        let own = slope.times(&u.power(half)?)?.scaled(Q::ONE.over(a.times(Q::whole(4))?)?)?;
        return own.plus(&bowl(u, half.minus(), x, 0)?.scaled(off)?);
    } else {
        return None;
    };
    match n {
        0 => Some(base),
        1 => {
            // x is a part of the slope, and a number.
            let lead = if e == Q::whole(-1) { function("ln", &function("abs", u)?)? } else { u.power(half)?.scaled(Q::whole(2))? };
            let by = Q::ONE.over(a.times(Q::whole(2))?)?;
            lead.scaled(by)?.less(&base.scaled(b.times(by)?)?)
        }
        _ if e == Q::whole(-1) => {
            // Divided first, until less than a square is left above the bar.
            let mut top = vec![Q::ZERO; n as usize + 1];
            top[n as usize] = Q::ONE;
            let (whole, left) = super::algebra::divided(&top, &p)?;
            let mut out = Sum::zero();
            for (i, c) in whole.iter().enumerate() {
                out = out.plus(&var.power(Q::whole(i as i128 + 1))?.scaled(c.over(Q::whole(i as i128 + 1))?)?)?;
            }
            for (i, c) in left.iter().enumerate().filter(|c| c.1.n != 0) {
                out = out.plus(&bowl(u, e, x, i as i128)?.scaled(*c)?)?;
            }
            Some(out)
        }
        _ => None,
    }
}
/// `f(u) · u'`: some part of it is the slope of another one.
fn swapped(s: &Sum, x: char) -> Option<Sum> {
    let mut tries: Vec<(Sum, Sum, Sum)> = vec![];
    let climb = |u: &Sum, e: Q| if e == Q::whole(-1) { function("ln", &function("abs", u)?) } else { u.power(e.plus(Q::ONE)?)?.scaled(Q::ONE.over(e.plus(Q::ONE)?)?) };
    for (a, e) in s.0.keys().flatten() {
        if !Sum::atom(a.clone()).has(&Atom::Var(x)) {
            continue;
        }
        let own = Sum(BTreeMap::from([(vec![(a.clone(), *e)], Q::ONE)]));
        // The part itself, raised to its power.
        if let Some(big) = climb(&Sum::atom(a.clone()), *e) {
            tries.push((if let Atom::Sum(u) = a { u.clone() } else { Sum::atom(a.clone()) }, own.clone(), big));
        }
        match a {
            Atom::Fn(n, u) if *e == Q::ONE => tries.extend(by_heart(n, u).map(|big| (u.clone(), own.clone(), big))),
            Atom::Raise(b, u) if !b.has(&Atom::Var(x)) => tries.extend(own.over(&function("ln", b)?).map(|big| (u.clone(), own.clone(), big))),
            _ => {}
        }
    }
    let mut k = Known::default();
    tries.into_iter().find_map(|(u, own, big)| {
        let d = steep(&u, x)?;
        let share: Vec<f64> = [0.37, 0.81, 1.27, 1.9, 2.6]
            .into_iter()
            .map(|at| {
                k.v.insert(x, at);
                s.value(&k) / (d.value(&k) * own.value(&k))
            })
            .filter(|v| v.is_finite())
            .collect();
        let first = *share.first()?;
        let same = share.len() > 1 && share.iter().all(|v| (v - first).abs() < 1e-9 * (1.0 + first.abs()));
        same.then(|| big.scaled(Q::near(first)?))?
    })
}

/// The area below something between two places. Not a number if it has none.
pub fn area(e: &E, x: char, from: f64, to: f64, k: &Known) -> f64 {
    if from == to {
        return 0.0;
    }
    if from > to {
        return -area(e, x, to, from, k);
    }
    let mut k = k.clone();
    k.s.remove(&x);
    let mut f = |at: f64| {
        k.v.insert(x, at);
        if spend() {
            e.value(&k)
        } else {
            f64::NAN
        }
    };
    if from.is_nan() || to.is_nan() {
        return f64::NAN;
    }
    if from.is_finite() && to.is_finite() {
        // Where it shoots up on one side and down on the other, both would only seem to make up for each other.
        let step = (to - from) / 700.3;
        let mut last = f(from + step * 0.5);
        for i in 1..700 {
            let at = from + step * (i as f64 + 0.5);
            let now = f(at);
            if last * now < 0.0 && last.abs().min(now.abs()) > 1.0 {
                let (mut a, mut b) = (at - step, at);
                for _ in 0..60 {
                    let m = (a + b) / 2.0;
                    if f(m) * last > 0.0 {
                        a = m;
                    } else {
                        b = m;
                    }
                }
                if f(a).abs() > 1e6 {
                    return f64::NAN;
                }
            }
            last = now;
        }
    }
    // Points that crowd towards both ends, so that an end may be where it has no value.
    let mut at = |t: f64| -> f64 {
        let half_pi = std::f64::consts::FRAC_PI_2;
        let (v, w) = match (from.is_finite(), to.is_finite()) {
            (true, true) => {
                let s = half_pi * t.sinh();
                // How far from the nearer end, which would be lost in the difference.
                let near = (to - from) / (1.0 + (2.0 * s.abs()).exp());
                let p = if s < 0.0 { from + near } else { to - near };
                if p <= from || p >= to {
                    return 0.0;
                }
                (p, (to - from) / 2.0 * half_pi * t.cosh() / s.cosh().powi(2))
            }
            (true, false) => {
                let g = (half_pi * t.sinh()).exp();
                (from + g, half_pi * t.cosh() * g)
            }
            (false, true) => {
                let g = (half_pi * t.sinh()).exp();
                (to - g, half_pi * t.cosh() * g)
            }
            _ => {
                let s = half_pi * t.sinh();
                (s.sinh(), half_pi * t.cosh() * s.cosh())
            }
        };
        if w == 0.0 || !w.is_finite() || !v.is_finite() {
            return 0.0;
        }
        let y = f(v);
        // So far out that it no longer has a size of its own.
        if t.abs() > 3.0 && !(y * w).is_finite() {
            return 0.0;
        }
        y * w
    };
    const FAR: f64 = 4.3;
    let mut h = 0.5;
    let count = (FAR / h) as i32;
    let mut sum: f64 = (-count..=count).map(|i| at(i as f64 * h)).sum();
    let mut last = sum * h;
    for level in 0..7 {
        h /= 2.0;
        let count = (FAR / h) as i32;
        sum += (-count..=count).filter(|i| i % 2 != 0).map(|i| at(i as f64 * h)).sum::<f64>();
        let now = sum * h;
        if !now.is_finite() {
            return f64::NAN;
        }
        if level > 1 && (now - last).abs() <= 1e-11 * now.abs().max(1e-3) {
            return if now.abs() < 1e-13 { 0.0 } else { now };
        }
        last = now;
    }
    if !from.is_finite() || !to.is_finite() {
        return f64::NAN;
    }
    // Something with corners: many small parts instead.
    let k0 = k.clone();
    let mut k = k0;
    let mut f = |at: f64| {
        k.v.insert(x, at);
        e.value(&k)
    };
    let mut left = 200_000;
    let v = split(&mut f, from, to, 1e-10 * last.abs().max(1.0), 0, &mut left);
    if (v - last).abs() > 1e-3 * (1.0 + v.abs()) {
        f64::NAN
    } else {
        v
    }
}
/// Halved where it is not smooth enough yet.
fn split(f: &mut impl FnMut(f64) -> f64, a: f64, b: f64, close: f64, deep: u32, left: &mut i32) -> f64 {
    // Seven and three points of Gauss's, which never ask for the ends.
    const G: [(f64, f64); 4] =
        [(0.0, 0.417_959_183_673_469), (0.405_845_151_377_397_2, 0.381_830_050_505_118_9), (0.741_531_185_599_394_3, 0.279_705_391_489_276_64), (0.949_107_912_342_758_5, 0.129_484_966_168_869_7)];
    let (m, h) = ((a + b) / 2.0, (b - a) / 2.0);
    let mut seven = f(m) * G[0].1;
    for (x, w) in &G[1..] {
        seven += w * (f(m - h * x) + f(m + h * x));
    }
    let s = (0.6f64).sqrt();
    let three = (5.0 * (f(m - h * s) + f(m + h * s)) + 8.0 * f(m)) / 9.0;
    *left -= 10;
    if deep > 40 || *left < 0 || ((seven - three) * h).abs() <= close {
        return seven * h;
    }
    split(f, a, m, close / 1.5, deep + 1, left) + split(f, m, b, close / 1.5, deep + 1, left)
}

/// `op`: `+` or `*`. From one whole number to another, or on without an end.
pub fn row(op: char, x: char, from: f64, to: f64, e: &E, k: &Known) -> f64 {
    if from.fract() != 0.0 || !from.is_finite() || to.is_finite() && to.fract() != 0.0 || to.is_nan() || to == f64::NEG_INFINITY {
        return f64::NAN;
    }
    let mut own = k.clone();
    own.s.remove(&x);
    let mut f = |i: f64| {
        own.v.insert(x, i);
        if spend() {
            e.value(&own)
        } else {
            f64::NAN
        }
    };
    let zero = if op == '+' { 0.0 } else { 1.0 };
    if to.is_finite() {
        if to - from > 200_000.0 {
            return f64::NAN;
        }
        let mut v: f64 = zero;
        let mut i = from;
        while i <= to && !v.is_nan() {
            v = if op == '+' { v + f(i) } else { v * f(i) };
            i += 1.0;
        }
        return v;
    }
    if op != '+' {
        return f64::NAN;
    }
    // Does it turn its sign each time? Then the ones between the steps come closer and closer.
    let first: Vec<f64> = (0..60).map(|i| f(from + i as f64)).collect();
    if first.iter().any(|v| !v.is_finite()) {
        return f64::NAN;
    }
    if first[10..].windows(2).all(|w| w[0] * w[1] < 0.0) {
        if first[59].abs() > first[30].abs() {
            return f64::NAN;
        }
        // Of Cohen, Villegas and Zagier.
        let n = 40;
        let head: f64 = first[..10].iter().sum();
        let tail = &first[10..];
        let mut d = (3.0 + 8.0f64.sqrt()).powi(n);
        d = (d + 1.0 / d) / 2.0;
        let (mut b, mut c, mut s) = (-1.0, -d, 0.0);
        for i in 0..n {
            c = b - c;
            let sign = if i % 2 == 0 { 1.0 } else { -1.0 };
            s += c * sign * tail[i as usize];
            b *= (i + n) as f64 * (i - n) as f64 / ((i as f64 + 0.5) * (i as f64 + 1.0));
        }
        return head + s / d;
    }
    // The quick ones are over soon, and factorials have no value further out.
    let (mut v, mut small) = (0.0f64, 0);
    for (i, t) in first.iter().enumerate() {
        v += t;
        small = if t.abs() < 1e-17 * v.abs() { small + 1 } else { 0 };
        if small == 3 && i > 5 {
            return v;
        }
    }
    const MANY: i32 = 3000;
    let mut v: f64 = 0.0;
    for i in (0..MANY).rev() {
        v += f(from + i as f64);
    }
    let end = f(from + MANY as f64);
    if end == 0.0 || end.abs() < 1e-18 * v.abs() {
        return v;
    }
    // All the others are nearly the area below them.
    let rest = area(e, x, from + MANY as f64 - 0.5, f64::INFINITY, k);
    if rest.abs() > v.abs().max(1.0) * 50.0 {
        return f64::NAN;
    }
    // By how much the middle of a step is off.
    let bend = (f(from + MANY as f64) - f(from + MANY as f64 - 1.0)) / 24.0;
    v + rest + bend
}

/// Where it goes when `x` goes to a place. Without an end: infinity. Nowhere: not a number.
pub fn goes(e: &E, x: char, to: f64, side: i8, k: &Known) -> f64 {
    let mut own = k.clone();
    own.s.remove(&x);
    let mut from = |s: f64| -> f64 {
        let mut f = |h: f64| {
            let at = if to.is_finite() { to + s * h } else { to.signum() / h };
            own.v.insert(x, at);
            if spend() {
                e.value(&own)
            } else {
                f64::NAN
            }
        };
        // Does it grow without an end?
        let far: Vec<f64> = [1e-3, 1e-6, 1e-9, 1e-12].iter().map(|h| f(*h)).collect();
        if far.iter().any(|v| v.is_infinite())
            || far.iter().all(|v| v.is_finite()) && far.windows(3).all(|w| (w[2] - w[1]).abs() >= 0.9 * (w[1] - w[0]).abs() && (w[2] - w[1]).abs() > 1.0 && (w[2] > w[1]) == (w[1] > w[0]))
        {
            let last = far.iter().rev().find(|v| !v.is_nan()).copied().unwrap_or(f64::NAN);
            return f64::INFINITY.copysign(last);
        }
        // Ever nearer, and each time what the steps before say about the rest.
        let mut rows: Vec<f64> = vec![];
        let (mut best, mut off) = (f64::NAN, f64::INFINITY);
        let mut h = 0.25;
        for _ in 0..14 {
            h /= 2.0;
            let mut now = vec![f(h)];
            if !now[0].is_finite() {
                rows.clear();
                continue;
            }
            let mut by = 1.0;
            for r in &rows {
                by *= 2.0;
                let v = now[now.len() - 1] + (now[now.len() - 1] - r) / (by - 1.0);
                now.push(v);
            }
            for i in 1..now.len() {
                let d = (now[i] - now[i - 1]).abs().max((now[i] - rows[i - 1]).abs());
                if d < off {
                    (best, off) = (now[i], d);
                }
            }
            rows = now;
        }
        if off > 1e-6 * (1.0 + best.abs()) {
            // It may come close more slowly than that.
            let near = f(1e-10);
            return if (near - far[2]).abs() < 1e-7 * (1.0 + near.abs()) { round(near) } else { f64::NAN };
        }
        round(best)
    };
    if !to.is_finite() {
        return from(1.0);
    }
    match side {
        0 => {
            let (a, b) = (from(-1.0), from(1.0));
            if a == b || (a - b).abs() < 1e-6 * (1.0 + a.abs()) {
                (a + b) / 2.0
            } else {
                f64::NAN
            }
        }
        s => from(s as f64),
    }
}
/// The last digits of something that was only approached say nothing.
fn round(v: f64) -> f64 {
    match Q::near((v * 1e9).round() / 1e9) {
        Some(q) if (q.value() - v).abs() < 1e-8 && q.d <= 60 => q.value(),
        _ if v.abs() < 1e-9 => 0.0,
        _ => v,
    }
}

/// `Σ k` up to a letter: `n(n + 1)/2`. For sums of powers, which are such a sum themselves.
pub fn summed(x: char, from: &E, to: &E, of_: &E, k: &Known) -> Option<Sum> {
    let (E::Var(n), Some(a)) = (to, of(from, k)?.rational().filter(|a| a.d == 1)) else { return None };
    if *n == x || k.v.contains_key(n) {
        return None;
    }
    let p = of(of_, k)?.poly(x).filter(|p| p.len() <= 9)?;
    // As many values as it takes, and the only curve through them.
    let count = p.len() as i128 + 1;
    let mut values = vec![];
    let mut sum = Q::ZERO;
    for i in 0..count {
        let at = Q::whole(a.n + i);
        sum = sum.plus(p.iter().rev().try_fold(Q::ZERO, |v, c| v.times(at)?.plus(*c))?)?;
        values.push((at, sum));
    }
    let mut out = Sum::zero();
    for (i, (xi, yi)) in values.iter().enumerate() {
        let mut one = Sum::q(*yi);
        for (_, (xj, _)) in values.iter().enumerate().filter(|(j, _)| *j != i) {
            let by = Q::ONE.over(xi.plus(xj.minus())?)?;
            one = one.times(&Sum::var(*n).less(&Sum::q(*xj))?.scaled(by)?)?;
        }
        out = out.plus(&one)?;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maths::read::Said;

    fn read(s: &str) -> E {
        begin();
        match crate::maths::read::page(&[format!("{s}=")], false).remove(0) {
            Some(Said::Asks(e, _)) => e,
            s => panic!("{s:?}"),
        }
    }
    fn value(s: &str) -> f64 {
        read(s).value(&Known::default())
    }
    #[test]
    fn areas_have_their_size() {
        let pi = std::f64::consts::PI;
        for (s, v) in [
            ("∫_0^1 x^2 dx", 1.0 / 3.0),
            ("∫_0^π sin(x) dx", 2.0),
            ("∫_1^e 1/x dx", 1.0),
            ("∫_0^1 1/sqrt(x) dx", 2.0),
            ("∫_1^∞ 1/x^2 dx", 1.0),
            ("∫_(-∞)^∞ e^(-x^2) dx", pi.sqrt()),
            ("∫_(-1)^2 |x| dx", 2.5),
            ("∫_2^0 x dx", -2.0),
            ("∫_0^1 ln(x) dx", -1.0),
            ("∫_0^3 floor(x) dx", 3.0),
            ("int(x^3; 0; 2)", 4.0),
        ] {
            assert!((value(s) - v).abs() < 1e-6, "{s}: {} and not {v}", value(s));
        }
        for s in ["∫_(-1)^1 1/x dx", "∫_1^∞ 1/x dx", "∫_0^1 1/x^2 dx", "∫_0^∞ sin(x) dx", "∫_0^3 tan(x) dx"] {
            assert!(!value(s).is_finite(), "{s}: {}", value(s));
        }
    }
    #[test]
    fn rows_add_up() {
        let pi = std::f64::consts::PI;
        for (s, v) in [
            ("Σ_(k=1)^(10) k^2", 385.0),
            ("Σ_k=1^4 k", 10.0),
            ("sum(k=1;100;k)", 5050.0),
            ("Π_(k=1)^5 k", 120.0),
            ("sum(1;2;3)", 6.0),
            ("Σ_(n=0)^∞ 1/2^n", 2.0),
            ("Σ_(n=1)^∞ 1/n^2", pi * pi / 6.0),
            ("Σ_(n=0)^∞ 1/n!", std::f64::consts::E),
            ("Σ_(n=0)^∞ (-1)^n/(2n+1)", pi / 4.0),
        ] {
            assert!((value(s) - v).abs() < 1e-9 * v.abs().max(1.0), "{s}: {} and not {v}", value(s));
        }
        for s in ["Σ_(n=1)^∞ 1/n", "Σ_(n=1)^∞ n", "Σ_(n=0)^∞ (-2)^n"] {
            assert!(!value(s).is_finite(), "{s}: {}", value(s));
        }
    }
    #[test]
    fn limits_are_where_they_should_be() {
        let e = std::f64::consts::E;
        for (s, v) in [
            ("lim x→0 sin(x)/x", 1.0),
            ("lim_(x→2) (x^2-4)/(x-2)", 4.0),
            ("lim(x→∞) (1+1/x)^x", e),
            ("lim(x→0) (1-cos(x))/x^2", 0.5),
            ("lim(x→∞) (3x^2+1)/(2x^2-x)", 1.5),
            ("lim(x→∞) 1/x", 0.0),
            ("lim(x→0+) 1/x", f64::INFINITY),
            ("lim(x→0-) 1/x", f64::NEG_INFINITY),
            ("lim(x→0) 1/x^2", f64::INFINITY),
            ("lim(x→∞) ln(x)", f64::INFINITY),
            ("lim(x→0) (e^x-1)/x", 1.0),
            ("lim(x→∞) sqrt(x^2+x)-x", 0.5),
        ] {
            let is = value(s);
            assert!(is == v || (is - v).abs() < 1e-7, "{s}: {is} and not {v}");
        }
        for s in ["lim(x→0) 1/x", "lim(x→0) |x|/x", "lim(x→∞) sin(x)"] {
            assert!(value(s).is_nan(), "{s}: {}", value(s));
        }
    }
    #[test]
    fn what_was_found_has_the_right_slope() {
        // `whole` checks that itself; here it has to find something.
        for s in [
            "x^3-2x+1",
            "1/x",
            "1/(2x+1)",
            "sqrt(x)",
            "x*e^x",
            "x^2*sin(x)",
            "cos(3x)",
            "sin(x)^2",
            "sin(x)*cos(x)",
            "tan(x)",
            "ln(x)",
            "x*ln(x)",
            "1/(x^2+1)",
            "1/(x^2-1)",
            "x/(x^2+4)",
            "1/sqrt(1-x^2)",
            "2x*e^(x^2)",
            "e^(2x)*sin(3x)",
            "x/(x+1)",
            "x*sqrt(x+1)",
            "ln(x)/x",
            "ln(x)^2",
            "sin(x)^3*cos(x)",
            "x^2/(x^2+1)",
            "1/cos(x)^2",
            "2^x",
            "a*x^2+b",
            "atan(x)",
            "1/(x*ln(x))",
            "cosh(x)",
        ] {
            let e = of(&read(s), &Known::default()).unwrap_or_else(|| panic!("{s}"));
            assert!(whole(&e, 'x').is_some(), "{s}");
        }
        // There is none that could be written down.
        let e = of(&read("e^(x^2)"), &Known::default()).unwrap();
        assert!(whole(&e, 'x').is_none());
    }
    #[test]
    fn long_sums_have_a_formula() {
        let k = Known::default();
        let E::Row(_, x, v) = read("Σ_(k=1)^n k^2") else { panic!() };
        let s = summed(x, &v.0, &v.1, &v.2, &k).unwrap();
        assert_eq!(s.factored(Default::default()).unwrap(), "n(n + 1)(2n + 1)/6");
    }
}

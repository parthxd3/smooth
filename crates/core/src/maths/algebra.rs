//! Sums with letters, roots and π in them, kept exactly. Everything is a sum of products, so that what is the same looks the same.
use super::read::{self, name, num, two, E};
use super::Known;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

/// More parts than that nobody wants to read, and the highest power that is multiplied out.
const MANY: usize = 400;
const MOST: i128 = 12;

fn shared(a: i128, b: i128) -> i128 {
    let (mut a, mut b) = (a.unsigned_abs(), b.unsigned_abs());
    while b > 0 {
        (a, b) = (b, a % b);
    }
    a as i128
}
/// A fraction of whole numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Q {
    pub n: i128,
    pub d: i128,
}
impl Ord for Q {
    fn cmp(&self, o: &Q) -> Ordering {
        self.value().total_cmp(&o.value()).then(self.n.cmp(&o.n)).then(self.d.cmp(&o.d))
    }
}
impl PartialOrd for Q {
    fn partial_cmp(&self, o: &Q) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Q {
    pub const ZERO: Q = Q { n: 0, d: 1 };
    pub const ONE: Q = Q { n: 1, d: 1 };
    const HALF: Q = Q { n: 1, d: 2 };
    pub fn new(n: i128, d: i128) -> Option<Q> {
        const LARGEST: u128 = 1 << 120;
        if d == 0 || n.unsigned_abs() > LARGEST || d.unsigned_abs() > LARGEST {
            return None;
        }
        let by = shared(n, d).max(1) * d.signum();
        Some(Q { n: n / by, d: d / by })
    }
    pub fn whole(n: i128) -> Q {
        Q { n, d: 1 }
    }
    /// The number as it was written: 0.1 is a tenth.
    pub fn of(v: f64) -> Option<Q> {
        if !v.is_finite() {
            return None;
        }
        let s = format!("{v}");
        let (a, b) = s.split_once('.').unwrap_or((&s, ""));
        if b.len() > 30 {
            return None;
        }
        Q::new(format!("{a}{b}").parse().ok()?, 10i128.checked_pow(b.len() as u32)?)
    }
    /// The fraction this must be, if one with small numbers is next to it.
    pub fn near(v: f64) -> Option<Q> {
        if !v.is_finite() || v.abs() > 1e9 {
            return None;
        }
        (1..=1000).find_map(|d| {
            let n = v * d as f64;
            ((n - n.round()).abs() < 1e-10 * n.abs().max(1.0)).then(|| Q::new(n.round() as i128, d))
        })?
    }
    pub fn value(self) -> f64 {
        self.n as f64 / self.d as f64
    }
    pub fn plus(self, o: Q) -> Option<Q> {
        Q::new(self.n.checked_mul(o.d)?.checked_add(o.n.checked_mul(self.d)?)?, self.d.checked_mul(o.d)?)
    }
    pub fn times(self, o: Q) -> Option<Q> {
        let (a, b) = (shared(self.n, o.d).max(1), shared(o.n, self.d).max(1));
        Q::new((self.n / a).checked_mul(o.n / b)?, (self.d / b).checked_mul(o.d / a)?)
    }
    pub fn over(self, o: Q) -> Option<Q> {
        self.times(Q::new(o.d, o.n)?)
    }
    pub fn minus(self) -> Q {
        Q { n: -self.n, d: self.d }
    }
    fn power(self, by: i128) -> Option<Q> {
        let p = u32::try_from(by.unsigned_abs()).ok()?;
        let (n, d) = (self.n.checked_pow(p)?, self.d.checked_pow(p)?);
        if by < 0 {
            Q::new(d, n)
        } else {
            Q::new(n, d)
        }
    }
    fn is_whole(self) -> bool {
        self.d == 1
    }
}

/// Something that is multiplied with others.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Atom {
    /// A prime under a root.
    Whole(i128),
    Pi,
    Euler,
    Var(char),
    Fn(&'static str, Sum),
    /// A sum under a root or below a bar.
    Sum(Sum),
    /// Something to a power that has letters in it.
    Raise(Sum, Sum),
    /// The root of -1.
    I,
}
pub type Term = Vec<(Atom, Q)>;
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Sum(pub BTreeMap<Term, Q>);

impl Sum {
    pub fn zero() -> Sum {
        Sum::default()
    }
    pub fn q(v: Q) -> Sum {
        Sum::one(vec![], v)
    }
    pub fn whole(n: i128) -> Sum {
        Sum::q(Q::whole(n))
    }
    fn one(t: Term, c: Q) -> Sum {
        let mut s = Sum::zero();
        if c.n != 0 {
            s.0.insert(t, c);
        }
        s
    }
    pub fn atom(a: Atom) -> Sum {
        Sum::one(vec![(a, Q::ONE)], Q::ONE)
    }
    pub fn var(c: char) -> Sum {
        Sum::atom(Atom::Var(c))
    }
    pub fn is_zero(&self) -> bool {
        self.0.is_empty()
    }
    /// The number it is, if it is a plain one.
    pub fn rational(&self) -> Option<Q> {
        match self.0.len() {
            0 => Some(Q::ZERO),
            1 => self.0.get(&vec![]).copied(),
            _ => None,
        }
    }
    fn put(&mut self, t: Term, c: Q) -> Option<()> {
        let v = self.0.get(&t).copied().unwrap_or(Q::ZERO).plus(c)?;
        if v.n == 0 {
            self.0.remove(&t);
        } else {
            self.0.insert(t, v);
        }
        (self.0.len() <= MANY).then_some(())
    }
    pub fn plus(&self, o: &Sum) -> Option<Sum> {
        let mut s = self.clone();
        for (t, c) in &o.0 {
            s.put(t.clone(), *c)?;
        }
        Some(s)
    }
    pub fn scaled(&self, by: Q) -> Option<Sum> {
        if by.n == 0 {
            return Some(Sum::zero());
        }
        Some(Sum(self.0.iter().map(|(t, c)| Some((t.clone(), c.times(by)?))).collect::<Option<_>>()?))
    }
    pub fn minus(&self) -> Sum {
        Sum(self.0.iter().map(|(t, c)| (t.clone(), c.minus())).collect())
    }
    pub fn less(&self, o: &Sum) -> Option<Sum> {
        self.plus(&o.minus())
    }
    pub fn times(&self, o: &Sum) -> Option<Sum> {
        if self.0.len() * o.0.len() > 10 * MANY {
            return None;
        }
        let mut s = Sum::zero();
        for (a, c) in &self.0 {
            for (b, d) in &o.0 {
                for (t, c) in product(a, b, c.times(*d)?)?.0 {
                    s.put(t, c)?;
                }
            }
        }
        Some(s)
    }
    pub fn over(&self, o: &Sum) -> Option<Sum> {
        self.times(&o.power(Q::whole(-1))?)
    }
    pub fn power(&self, by: Q) -> Option<Sum> {
        if by.n == 0 {
            return (!self.is_zero()).then(|| Sum::whole(1));
        }
        if self.is_zero() {
            return (by.n > 0).then(Sum::zero);
        }
        if by == Q::ONE {
            return Some(self.clone());
        }
        if self.0.len() == 1 {
            let (t, c) = self.0.iter().next()?;
            let mut out = root(*c, by)?;
            for (a, e) in t {
                out = out.times(&match a {
                    Atom::Raise(b, x) => raise(b, &x.scaled(e.times(by)?)?)?,
                    Atom::I if !by.is_whole() => return None,
                    // The root of a square is what is squared, without its sign.
                    _ if by.d % 2 == 0 && e.is_whole() && e.n % 2 == 0 && !matches!(a, Atom::Whole(_) | Atom::Pi | Atom::Euler) => {
                        let e = e.times(by)?;
                        if e.is_whole() && e.n % 2 == 0 {
                            settle(BTreeMap::from([(a.clone(), e)]), Q::ONE)?
                        } else {
                            settle(BTreeMap::from([(Atom::Fn("abs", Sum::atom(a.clone())), e)]), Q::ONE)?
                        }
                    }
                    _ => settle(BTreeMap::from([(a.clone(), e.times(by)?)]), Q::ONE)?,
                })?;
            }
            return Some(out);
        }
        if by.is_whole() && (2..=MOST).contains(&by.n) {
            return (1..by.n).try_fold(self.clone(), |s, _| s.times(self));
        }
        if by.is_whole() && by.n < 0 && !self.has_letters() {
            if let Some(s) = self.turned(0) {
                return s.power(by.minus());
            }
        }
        // What all parts have in common does not have to stay in there.
        let mut all = self.0.values().copied();
        let first = all.next()?;
        let mut out = all.try_fold(Q::new(first.n.abs(), first.d)?, |a, b| Q::new(shared(a.n, b.n), a.d.checked_mul(b.d)? / shared(a.d, b.d)))?;
        if by.is_whole() && self.0.iter().max_by_key(|t| order(t.0)).is_none_or(|t| t.1.n < 0) {
            out = out.minus();
        }
        let mut inner = self.scaled(Q::ONE.over(out)?)?;
        let mut whole = root(out, by)?;
        if by.is_whole() {
            for x in inner.letters() {
                let least = inner.0.keys().map(|t| t.iter().find(|a| a.0 == Atom::Var(x)).map_or(Q::ZERO, |a| a.1)).min()?;
                if least.n != 0 {
                    let part = |e: Q| Sum::one(vec![(Atom::Var(x), e)], Q::ONE);
                    inner = inner.times(&part(least.minus()))?;
                    whole = whole.times(&part(least.times(by)?))?;
                }
            }
        }
        whole.times(&Sum::one(vec![(Atom::Sum(inner), by)], Q::ONE))
    }
    /// One over it, without a root or an `i` below the bar.
    fn turned(&self, deep: u32) -> Option<Sum> {
        if self.0.len() == 1 {
            return self.power(Q::whole(-1));
        }
        let odd = |a: &(Atom, Q)| a.0 == Atom::I || matches!(a.0, Atom::Whole(_)) && a.1 == Q::HALF;
        let a = self.0.keys().flatten().find(|a| odd(a))?.clone();
        if deep > 8 || self.0.keys().flatten().any(|b| !odd(b)) {
            return None;
        }
        let other = Sum(self.0.iter().map(|(t, c)| (t.clone(), if t.contains(&a) { c.minus() } else { *c })).collect());
        self.times(&other)?.turned(deep + 1)?.times(&other)
    }
    pub fn letters(&self) -> BTreeSet<char> {
        let mut v = BTreeSet::new();
        self.see(&mut |a| {
            if let Atom::Var(c) = a {
                v.insert(*c);
            }
        });
        v
    }
    fn has_letters(&self) -> bool {
        !self.letters().is_empty()
    }
    /// Whether there is anything in it that is neither a number, a root, π nor e.
    pub fn plain(&self) -> bool {
        self.0.keys().flatten().all(|a| matches!(a.0, Atom::Whole(_) | Atom::Pi | Atom::Euler | Atom::I))
    }
    pub fn has(&self, what: &Atom) -> bool {
        let mut is = false;
        self.see(&mut |a| is |= a == what);
        is
    }
    fn see(&self, f: &mut impl FnMut(&Atom)) {
        for (a, _) in self.0.keys().flatten() {
            f(a);
            match a {
                Atom::Fn(_, s) | Atom::Sum(s) => s.see(f),
                Atom::Raise(a, b) => {
                    a.see(f);
                    b.see(f);
                }
                _ => {}
            }
        }
    }
    /// `sin² + cos²` of the same thing is one.
    pub fn tidy(mut self) -> Option<Sum> {
        for _ in 0..8 {
            let found = self.0.iter().find_map(|(t, c)| {
                let (i, of) = t.iter().enumerate().find_map(|(i, a)| match a {
                    (Atom::Fn("sin", u), e) if *e == Q::whole(2) => Some((i, u.clone())),
                    _ => None,
                })?;
                let mut other: BTreeMap<Atom, Q> = t.iter().enumerate().filter(|(k, _)| *k != i).map(|a| a.1.clone()).collect();
                let rest: Term = other.clone().into_iter().collect();
                if other.insert(Atom::Fn("cos", of), Q::whole(2)).is_some() {
                    return None;
                }
                let other: Term = other.into_iter().collect();
                (self.0.get(&other) == Some(c)).then(|| (t.clone(), other, rest, *c))
            });
            let Some((a, b, rest, c)) = found else { break };
            self.0.remove(&a);
            self.0.remove(&b);
            self.put(rest, c)?;
        }
        Some(self)
    }
    /// What goes with 1, x, x²…, if there is nothing else.
    pub fn poly(&self, x: char) -> Option<Vec<Q>> {
        let mut v = vec![Q::ZERO];
        for (t, c) in &self.0 {
            let n = match &t[..] {
                [] => 0,
                [(Atom::Var(y), e)] if *y == x && e.is_whole() && (1..=60).contains(&e.n) => e.n as usize,
                _ => return None,
            };
            if v.len() <= n {
                v.resize(n + 1, Q::ZERO);
            }
            v[n] = *c;
        }
        Some(v)
    }
    pub fn from_poly(v: &[Q], x: char) -> Sum {
        let mut s = Sum::zero();
        for (n, c) in v.iter().enumerate().filter(|c| c.1.n != 0) {
            s.0.insert(if n == 0 { vec![] } else { vec![(Atom::Var(x), Q::whole(n as i128))] }, *c);
        }
        s
    }
    /// Over one bar: what is above and what is below, with nothing in common.
    pub fn fraction(&self) -> Option<(Sum, Sum)> {
        let mut below: BTreeMap<Atom, Q> = BTreeMap::new();
        for (a, e) in self.0.keys().flatten().filter(|a| a.1.n < 0 && matches!(a.0, Atom::Var(_) | Atom::Sum(_) | Atom::Fn(..))) {
            let most = below.entry(a.clone()).or_insert(Q::ZERO);
            *most = (*most).max(e.minus());
        }
        let d = self.0.values().try_fold(1i128, |a, c| a.checked_mul(c.d / shared(a, c.d)))?;
        // As they stand, so that they cancel out, and not multiplied out first.
        let whole: Term = below.into_iter().collect();
        let mut above = Sum::zero();
        for (t, c) in &self.0 {
            above = above.plus(&product(t, &whole, c.times(Q::whole(d))?)?)?;
        }
        let above = above.tidy()?;
        let by = settle(whole.into_iter().collect(), Q::whole(d))?;
        let letters: BTreeSet<char> = above.letters().union(&by.letters()).copied().collect();
        if let (Some(x), 1) = (letters.first(), letters.len()) {
            if let (Some(a), Some(b)) = (above.poly(*x), by.poly(*x)) {
                let g = common(&a, &b)?;
                if g.len() > 1 {
                    return Some((Sum::from_poly(&divided(&a, &g)?.0, *x), Sum::from_poly(&divided(&b, &g)?.0, *x)));
                }
            }
        }
        Some((above, by))
    }
    pub fn value(&self, k: &Known) -> f64 {
        self.back().value(k)
    }
    /// The same as something that can be worked out.
    pub fn back(&self) -> E {
        let q = |q: Q| if q.is_whole() { num(q.n as f64) } else { two('/', num(q.n as f64), num(q.d as f64)) };
        let atom = |a: &Atom| match a {
            Atom::Whole(n) => num(*n as f64),
            Atom::Pi => num(std::f64::consts::PI),
            Atom::Euler => num(std::f64::consts::E),
            Atom::Var(c) => E::Var(*c),
            Atom::Fn(n, s) => E::Fn(n, s.back().into()),
            Atom::Sum(s) => s.back(),
            Atom::Raise(a, b) => two('^', a.back(), b.back()),
            Atom::I => num(f64::NAN),
        };
        self.0
            .iter()
            .map(|(t, c)| {
                t.iter().fold(q(*c), |v, (a, e)| {
                    let one = matches!(v, E::Num(1.0));
                    let (a, e) = (atom(a), *e);
                    match e {
                        Q::ONE if one => a,
                        Q::ONE => two('*', v, a),
                        Q { n: -1, d: 1 } => two('/', v, a),
                        e if one => two('^', a, q(e)),
                        e => two('*', v, two('^', a, q(e))),
                    }
                })
            })
            .reduce(|a, b| two('+', a, b))
            .unwrap_or(num(0.0))
    }
}

/// `c` to that power, with its primes under the root.
fn root(c: Q, by: Q) -> Option<Sum> {
    if by.is_whole() {
        return c.power(by.n).map(Sum::q);
    }
    let mut m: BTreeMap<Atom, Q> = BTreeMap::new();
    let mut sign = Q::ONE;
    if c.n < 0 {
        match by.d {
            2 => {
                m.insert(Atom::I, Q::whole(by.n));
            }
            d if d % 2 == 1 => sign = Q::whole(if by.n % 2 == 0 { 1 } else { -1 }),
            _ => return None,
        }
    }
    for (mut n, side) in [(c.n.abs(), by), (c.d, by.minus())] {
        let mut p = 2;
        while n > 1 {
            if p * p > n || p > 40_000 {
                p = n;
            }
            let mut k = 0;
            while n % p == 0 {
                n /= p;
                k += 1;
            }
            if k > 0 {
                let e = m.entry(Atom::Whole(p)).or_insert(Q::ZERO);
                *e = e.plus(side.times(Q::whole(k))?)?;
            }
            p += 1 + (p > 2) as i128;
        }
    }
    settle(m, sign)
}
fn product(a: &Term, b: &Term, c: Q) -> Option<Sum> {
    let mut m: BTreeMap<Atom, Q> = a.iter().cloned().collect();
    let mut more = vec![];
    for (x, e) in b {
        if let Atom::Raise(base, up) = x {
            let same = m.keys().find(|k| matches!(k, Atom::Raise(b, _) if b == base)).cloned();
            if let Some(Atom::Raise(_, other)) = &same {
                m.remove(same.as_ref()?);
                more.push(raise(base, &other.plus(up)?)?);
                continue;
            }
        }
        let v = m.entry(x.clone()).or_insert(Q::ZERO);
        *v = v.plus(*e)?;
    }
    more.iter().try_fold(settle(m, c)?, |s, m| s.times(m))
}
/// Whole powers of what is under a root come out, and `i²` is -1.
fn settle(m: BTreeMap<Atom, Q>, mut c: Q) -> Option<Sum> {
    let mut t: Term = vec![];
    let mut more = vec![];
    for (a, e) in m {
        match &a {
            _ if e.n == 0 => {}
            Atom::Whole(p) => {
                let whole = e.n.div_euclid(e.d);
                c = c.times(Q::whole(*p).power(whole)?)?;
                let left = e.plus(Q::whole(-whole))?;
                if left.n != 0 {
                    t.push((a, left));
                }
            }
            Atom::I => {
                let n = if e.is_whole() { e.n.rem_euclid(4) } else { return None };
                if n >= 2 {
                    c = c.minus();
                }
                if n % 2 == 1 {
                    t.push((a, Q::ONE));
                }
            }
            Atom::Sum(s) if e.is_whole() && (1..=MOST).contains(&e.n) => more.push(s.power(e)?),
            _ => t.push((a, e)),
        }
    }
    more.iter().try_fold(Sum::one(t, c), |s, m| s.times(m))
}
pub fn raise(base: &Sum, by: &Sum) -> Option<Sum> {
    if let Some(q) = by.rational() {
        return base.power(q);
    }
    if base.rational() == Some(Q::ONE) {
        return Some(base.clone());
    }
    if *base == Sum::atom(Atom::Euler) {
        // `e^(2 ln x)` is x².
        if let (1, Some((t, c))) = (by.0.len(), by.0.iter().next()) {
            if let [(Atom::Fn("ln", u), Q::ONE)] = &t[..] {
                return u.power(*c);
            }
        }
    }
    if base.0.len() == 1 {
        let (t, c) = base.0.iter().next()?;
        if let ([(Atom::Raise(b, x), Q::ONE)], &Q::ONE) = (&t[..], c) {
            return raise(b, &x.times(by)?);
        }
    }
    Some(Sum::atom(Atom::Raise(base.clone(), by.clone())))
}
/// The sine of `n` twelfths of half a turn.
fn sine(n: i128) -> Option<Sum> {
    let n = n.rem_euclid(24);
    let (n, sign) = if n >= 12 { (n - 12, -1) } else { (n, 1) };
    let half = |s: Sum| s.scaled(Q { n: sign, d: 2 });
    let of = |n: i128| root(Q::whole(n), Q::HALF);
    match n.min(12 - n) {
        0 => Some(Sum::zero()),
        1 => half(of(6)?.less(&of(2)?)?.scaled(Q::HALF)?),
        2 => half(Sum::whole(1)),
        3 => half(of(2)?),
        4 => half(of(3)?),
        5 => half(of(6)?.plus(&of(2)?)?.scaled(Q::HALF)?),
        _ => Some(Sum::whole(sign)),
    }
}
/// A function of something. What is known about it exactly is said exactly.
pub fn function(n: &'static str, u: &Sum) -> Option<Sum> {
    let over = |s: Sum| s.power(Q::whole(-1));
    match n {
        "%" => return u.scaled(Q { n: 1, d: 100 }),
        "sqrt" => return u.power(Q::HALF),
        "cbrt" => return u.power(Q { n: 1, d: 3 }),
        "exp" => return raise(&Sum::atom(Atom::Euler), u),
        "sec" => return over(function("cos", u)?),
        "csc" => return over(function("sin", u)?),
        "cot" => return function("cos", u)?.over(&function("sin", u)?),
        _ => {}
    }
    let twelfths = match (u.0.len(), u.0.iter().next()) {
        (0, _) => Some(0),
        (1, Some((t, c))) if t[..] == [(Atom::Pi, Q::ONE)] => c.times(Q::whole(12)).filter(|c| c.is_whole()).map(|c| c.n),
        _ => None,
    };
    if let Some(k) = twelfths {
        match n {
            "sin" => return sine(k),
            "cos" => return sine(k + 6),
            "tan" => return sine(k)?.over(&sine(k + 6)?),
            _ => {}
        }
    }
    let odd = matches!(n, "sin" | "tan" | "asin" | "atan" | "sinh" | "tanh" | "asinh" | "atanh");
    if (odd || matches!(n, "cos" | "cosh" | "abs")) && u.0.iter().max_by_key(|t| order(t.0)).is_some_and(|t| t.1.n < 0) {
        let s = function(n, &u.minus())?;
        return Some(if odd { s.minus() } else { s });
    }
    // Squares and what is added to them are never below nothing.
    let square = |t: &Term| t.iter().all(|a| matches!(a.0, Atom::Raise(..) | Atom::Pi | Atom::Euler | Atom::Whole(_)) || a.1.is_whole() && a.1.n % 2 == 0 && a.0 != Atom::I);
    if n == "abs" && u.0.iter().all(|(t, c)| c.n > 0 && square(t)) {
        return Some(u.clone());
    }
    if let Some(q) = u.rational() {
        match n {
            "abs" => return Some(Sum::q(Q { n: q.n.abs(), d: q.d })),
            "!" if q.is_whole() && (0..=33).contains(&q.n) => return Some(Sum::whole((1..=q.n).product())),
            "floor" => return Some(Sum::whole(q.n.div_euclid(q.d))),
            "ceil" => return Some(Sum::whole(-(-q.n).div_euclid(q.d))),
            "round" => return Some(Sum::whole(read::function("round", q.value()) as i128)),
            "ln" | "log" if q.n <= 0 => return None,
            "ln" if q == Q::ONE => return Some(Sum::zero()),
            "log" => {
                let v = q.value().log10().round();
                if v.abs() < 30.0 && Q::whole(10).power(v as i128) == Some(q) {
                    return Some(Sum::whole(v as i128));
                }
            }
            "asin" | "atan" | "sinh" | "tanh" | "asinh" | "atanh" if q.n == 0 => return Some(Sum::zero()),
            "cosh" if q.n == 0 => return Some(Sum::whole(1)),
            _ => {}
        }
    }
    if matches!(n, "asin" | "acos" | "atan") && !u.has_letters() {
        // Whose sine is known, that angle is known too.
        let v = read::function(n, u.value(&Known::default())) / std::f64::consts::PI;
        let q = Q::near(v)?;
        let back = Sum::one(vec![(Atom::Pi, Q::ONE)], q);
        let there = match n {
            "asin" => "sin",
            "acos" => "cos",
            _ => "tan",
        };
        if function(there, &back).as_ref() == Some(u) {
            return Some(back);
        }
    }
    if n == "ln" && u.0.len() == 1 {
        let (t, c) = u.0.iter().next()?;
        match (&t[..], *c) {
            ([(Atom::Euler, e)], Q::ONE) => return Some(Sum::q(*e)),
            ([(Atom::Raise(b, x), Q::ONE)], Q::ONE) if *b == Sum::atom(Atom::Euler) => return Some(x.clone()),
            _ => {}
        }
    }
    Some(Sum::atom(Atom::Fn(n, u.clone())))
}

/// The same, exactly. Nothing if there is no exact form, or if it would be too long.
pub fn of(e: &E, k: &Known) -> Option<Sum> {
    match e {
        E::Num(v) if *v == std::f64::consts::PI => Some(Sum::atom(Atom::Pi)),
        E::Num(v) if *v == std::f64::consts::E => Some(Sum::atom(Atom::Euler)),
        // The degree sign.
        E::Num(v) if *v == std::f64::consts::PI / 180.0 => Sum::atom(Atom::Pi).scaled(Q { n: 1, d: 180 }),
        E::Num(v) => Q::of(*v).map(Sum::q),
        E::Var(c) => match k.s.get(c) {
            Some(s) => Some(s.clone()),
            None if k.v.contains_key(c) => None,
            None if *c == 'i' => Some(Sum::atom(Atom::I)),
            None => Some(Sum::var(*c)),
        },
        E::Neg(a) => Some(of(a, k)?.minus()),
        E::Two(op, a, b) => {
            let (a, b) = (of(a, k)?, of(b, k)?);
            match op {
                '+' => a.plus(&b),
                '-' => a.less(&b),
                '*' => a.times(&b),
                '/' => a.over(&b),
                'm' => {
                    let (a, b) = (a.rational()?, b.rational()?);
                    let whole = a.over(b)?;
                    let whole = Q::whole(if b.n > 0 { whole.n.div_euclid(whole.d) } else { -(whole.minus()).n.div_euclid(whole.d) });
                    a.plus(b.times(whole)?.minus()).map(Sum::q)
                }
                _ => raise(&a, &b),
            }
        }
        E::Fn(n, a) => function(n, &of(a, k)?),
        E::Of("root", v) => of(&v[1], k)?.power(Q::ONE.over(of(&v[0], k)?.rational()?)?),
        E::Of("log", v) => {
            let (b, x) = (of(&v[0], k)?, of(&v[1], k)?);
            let as_power = Q::near(read::function("ln", x.value(k)) / read::function("ln", b.value(k))).filter(|q| q.d <= 12 && q.n.abs() <= 200);
            match as_power {
                Some(q) if b.power(q)? == x => Some(Sum::q(q)),
                _ => function("ln", &x)?.over(&function("ln", &b)?),
            }
        }
        E::Of("mean", v) => v.iter().try_fold(Sum::zero(), |s, e| s.plus(&of(e, k)?))?.scaled(Q { n: 1, d: v.len() as i128 }),
        E::Of(_, v) => {
            // Those are among whole numbers, or one of what is given.
            let all: Vec<Sum> = v.iter().map(|e| of(e, k)).collect::<Option<_>>()?;
            all.iter().all(|s| s.rational().is_some()).then(|| e.value(k)).and_then(Q::of).map(Sum::q)
        }
        E::Row(op, x, v) => {
            let (a, b) = (of(&v.0, k)?.rational()?, of(&v.1, k)?.rational()?);
            if !a.is_whole() || !b.is_whole() || b.n.checked_sub(a.n)? > 300 {
                return None;
            }
            let zero = if *op == '+' { Sum::zero() } else { Sum::whole(1) };
            (a.n..=b.n).try_fold(zero, |s, i| {
                super::calculus::spend().then_some(())?;
                let one = of(&v.2.with(*x, &num(i as f64))?, k)?;
                if *op == '+' {
                    s.plus(&one)
                } else {
                    s.times(&one)
                }
            })
        }
        _ => None,
    }
}

// Sums of powers of one letter, the lowest first.

fn trimmed(mut v: Vec<Q>) -> Vec<Q> {
    while v.len() > 1 && v[v.len() - 1].n == 0 {
        v.pop();
    }
    v
}
/// How often one goes into the other, and what is left.
pub fn divided(a: &[Q], b: &[Q]) -> Option<(Vec<Q>, Vec<Q>)> {
    let (mut a, b) = (trimmed(a.to_vec()), trimmed(b.to_vec()));
    let top = *b.last()?;
    if a.len() < b.len() {
        return Some((vec![Q::ZERO], a));
    }
    let mut out = vec![Q::ZERO; a.len() - b.len() + 1];
    for i in (0..out.len()).rev() {
        let c = a[i + b.len() - 1].over(top)?;
        out[i] = c;
        for (j, q) in b.iter().enumerate() {
            a[i + j] = a[i + j].plus(c.times(*q)?.minus())?;
        }
    }
    a.truncate((b.len() - 1).max(1));
    if b.len() == 1 {
        a = vec![Q::ZERO];
    }
    Some((out, trimmed(a)))
}
/// The longest that goes into both.
fn common(a: &[Q], b: &[Q]) -> Option<Vec<Q>> {
    let (mut a, mut b) = (trimmed(a.to_vec()), trimmed(b.to_vec()));
    while b.len() > 1 || b[0].n != 0 {
        let left = divided(&a, &b)?.1;
        (a, b) = (b, left);
        // Without this the numbers grow out of hand.
        if b[b.len() - 1].n != 0 {
            let top = b[b.len() - 1];
            b = b.iter().map(|c| c.over(top)).collect::<Option<_>>()?;
        }
    }
    let top = *a.last()?;
    if top.n == 0 {
        return Some(vec![Q::ONE]);
    }
    a.iter().map(|c| c.over(top)).collect()
}
fn at(p: &[Q], x: Q) -> Option<Q> {
    p.iter().rev().try_fold(Q::ZERO, |v, c| v.times(x)?.plus(*c))
}
/// Takes out every root that is a fraction, as often as it is one: the roots, and what is left.
pub fn rational_roots(p: &[Q]) -> Option<(Vec<Q>, Vec<Q>)> {
    let mut p = trimmed(p.to_vec());
    let mut out = vec![];
    let guess = super::solve::roots(&p.iter().map(|q| q.value()).collect::<Vec<_>>());
    for r in guess.iter().filter_map(|r| Q::near(*r)) {
        while p.len() > 1 && at(&p, r)?.n == 0 {
            p = divided(&p, &[r.minus(), Q::ONE])?.0;
            out.push(r);
        }
    }
    out.sort();
    Some((out, p))
}

// Written out.

/// How numbers are written: with a comma, and as decimals where the question had them.
#[derive(Clone, Copy, Debug, Default)]
pub struct How {
    pub comma: bool,
    pub decimal: bool,
}
pub fn raised(q: &str) -> String {
    q.chars()
        .map(|c| match c {
            '-' | '−' => '⁻',
            '0'..='9' => ['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹'][c as usize - '0' as usize],
            c => c,
        })
        .collect()
}
/// What comes first: the higher powers, and then the letters in their order. Numbers alone go last.
fn order(t: &Term) -> (i64, Vec<(i32, i64)>) {
    let e = |q: Q| (q.value() * 1000.0) as i64;
    let mut powers = 0;
    let mut v = vec![];
    for (a, q) in t {
        match a {
            Atom::Var(c) => {
                powers += e(*q);
                v.push((-(*c as i32), e(*q)));
            }
            Atom::Fn(..) | Atom::Raise(..) | Atom::Sum(_) => v.push((-0x20_0000, e(*q))),
            Atom::I => v.push((-0x40_0000, 0)),
            _ => v.push((-0x30_0000, e(*q))),
        }
    }
    (powers, v)
}
/// What stands next to each other in a product.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Number,
    Letter,
    Else,
}
impl How {
    /// Above and below the bar.
    pub fn number(self, q: Q) -> (String, String) {
        if self.decimal && !q.is_whole() {
            let mut d = q.d;
            for p in [2, 5] {
                while d % p == 0 {
                    d /= p;
                }
            }
            let s = format!("{}", q.value());
            if d == 1 && s.len() < 14 && Q::of(q.value()) == Some(q) {
                return (if self.comma { s.replace('.', ",") } else { s }, String::new());
            }
        }
        (q.n.to_string(), if q.is_whole() { String::new() } else { q.d.to_string() })
    }
}
fn join(parts: &[(String, Kind)]) -> String {
    let mut s = String::new();
    let mut last = None;
    for (p, k) in parts {
        let apart = match (last, k) {
            (None | Some(Kind::Number), Kind::Else) | (None, _) => false,
            (Some(Kind::Else), _) | (_, Kind::Else) => true,
            _ => false,
        };
        if apart {
            s.push('·');
        }
        s += p;
        last = Some(*k);
    }
    s
}
impl Sum {
    /// One of its parts, without its sign.
    fn part(t: &Term, c: Q, how: How) -> String {
        let (n, d) = how.number(Q { n: c.n.abs(), d: c.d });
        let (mut above, mut below) = (Vec::<(String, Kind)>::new(), Vec::<(String, Kind)>::new());
        // Numbers under the same root share it.
        let mut roots: BTreeMap<i128, i128> = BTreeMap::new();
        for (a, e) in t {
            if let Atom::Whole(p) = a {
                *roots.entry(e.d).or_insert(1) *= p.saturating_pow(e.n as u32);
            }
        }
        for (d, n) in roots {
            let sign = match d {
                2 => "√".to_string(),
                3 => "∛".to_string(),
                d => raised(&d.to_string()) + "√",
            };
            above.push((format!("{sign}{n}"), Kind::Else));
        }
        // Letters in their order, then what is longer.
        let rank = |a: &Atom| match a {
            Atom::I => 0,
            Atom::Pi => 1,
            Atom::Euler => 2,
            Atom::Var(_) => 3,
            Atom::Sum(_) => 4,
            Atom::Raise(..) => 5,
            _ => 6,
        };
        let mut all: Vec<&(Atom, Q)> = t.iter().filter(|a| !matches!(a.0, Atom::Whole(_))).collect();
        all.sort_by_key(|a| rank(&a.0));
        for (a, e) in all {
            let e_abs = Q { n: e.n.abs(), d: e.d };
            let simple = |s: String| (s, Kind::Letter);
            let (body, kind) = match a {
                Atom::Pi => simple("π".into()),
                Atom::Euler => simple("e".into()),
                Atom::I => simple("i".into()),
                Atom::Var(c) => simple(name(*c)),
                Atom::Fn("abs", s) => (format!("|{}|", s.write(how)), Kind::Else),
                Atom::Fn("!", s) => (format!("({})!", s.write(how)), Kind::Else),
                Atom::Fn(n, s) => {
                    let s = s.write(how);
                    let own = s.starts_with('|') && s.ends_with('|') && s.matches('|').count() == 2;
                    // `sin²(x)`, as it is written by hand.
                    if e_abs.is_whole() && e_abs.n > 1 && !matches!(*n, "ln" | "log") {
                        let p = raised(&e_abs.n.to_string());
                        let part = (format!("{n}{p}({s})"), Kind::Else);
                        if e.n < 0 { &mut below } else { &mut above }.push(part);
                        continue;
                    }
                    (if own { format!("{n}{s}") } else { format!("{n}({s})") }, Kind::Else)
                }
                Atom::Sum(s) => (format!("({})", s.write(how)), Kind::Else),
                Atom::Raise(b, x) => {
                    let single = |s: &Sum| s.0.len() == 1 && s.0.iter().all(|(t, c)| *c == Q::ONE && t.len() == 1 && t[0].1 == Q::ONE || t.is_empty() && c.n > 0 && c.is_whole());
                    let up = x.write(how);
                    let b = if single(b) { b.write(how) } else { format!("({})", b.write(how)) };
                    (if up.chars().count() == 1 { format!("{b}^{up}") } else { format!("{b}^({up})") }, Kind::Else)
                }
                Atom::Whole(_) => continue,
            };
            let part = match (e_abs.n, e_abs.d) {
                (1, 1) => (body, kind),
                (1, d @ (2 | 3)) => {
                    let sign = if d == 2 { "√" } else { "∛" };
                    // `√x`, but `√(2x)`.
                    (if body.chars().count() == 1 || body.starts_with('(') { format!("{sign}{body}") } else { format!("{sign}({body})") }, Kind::Else)
                }
                (n, 1) => (format!("{body}{}", raised(&n.to_string())), kind),
                (n, d) => (format!("{body}^({n}/{d})"), Kind::Else),
            };
            if e.n < 0 { &mut below } else { &mut above }.push(part);
        }
        if n != "1" || above.is_empty() {
            above.insert(0, (n, Kind::Number));
        }
        if !d.is_empty() {
            below.insert(0, (d, Kind::Number));
        }
        let above = join(&above);
        match below.len() {
            0 => above,
            1 => format!("{above}/{}", below[0].0),
            _ => format!("{above}/({})", join(&below)),
        }
    }
    /// The parts in the order in which one writes them.
    fn ordered(&self) -> Vec<(&Term, Q)> {
        let mut v: Vec<(&Term, Q)> = self.0.iter().map(|(t, c)| (t, *c)).collect();
        if self.0.keys().flatten().all(|a| matches!(a.0, Atom::Whole(_) | Atom::Pi | Atom::Euler | Atom::I)) {
            v.sort_by_key(|(t, _)| (t.iter().any(|a| a.0 == Atom::I), !t.is_empty()));
        } else {
            v.sort_by_key(|a| std::cmp::Reverse(order(a.0)));
        }
        // Nobody begins with a minus if there is another way.
        if v.len() == 2 && v[0].1.n < 0 && v[1].1.n > 0 && v[1].0.is_empty() && self.plain() {
            v.swap(0, 1);
        }
        v
    }
    pub fn write(&self, how: How) -> String {
        if self.is_zero() {
            return "0".into();
        }
        // `(1 + √5)/2` rather than two fractions.
        let below = self.0.values().map(|c| c.d).max().unwrap_or(1);
        if self.0.len() > 1 && below > 1 && self.plain() && self.0.values().all(|c| c.d == below) && self.0.values().any(|c| c.n != 0) {
            if let Some(s) = self.scaled(Q::whole(below)) {
                return format!("({})/{below}", s.write(how));
            }
        }
        let mut s = String::new();
        for (i, (t, c)) in self.ordered().into_iter().enumerate() {
            s += match (i, c.n < 0) {
                (0, true) => "−",
                (0, false) => "",
                (_, true) => " − ",
                _ => " + ",
            };
            s += &Sum::part(t, c, how);
        }
        s
    }
    /// As a product, if it is one: `(x − 2)(x − 3)`.
    pub fn factored(&self, how: How) -> Option<String> {
        let letters: Vec<char> = self.letters().into_iter().collect();
        if self.0.len() < 2 || self.0.keys().flatten().any(|a| !matches!(a.0, Atom::Var(_)) || !a.1.is_whole() || a.1.n < 0) {
            return None;
        }
        // What all parts have in common.
        let mut c = self.0.values().copied().reduce(|a, b| Q { n: shared(a.n, b.n), d: a.d / shared(a.d, b.d) * b.d })?;
        if self.ordered().first()?.1.n < 0 {
            c = c.minus();
        }
        let mut outer = Sum::q(c);
        let mut inner = self.scaled(Q::ONE.over(c)?)?;
        for x in &letters {
            let least = inner.0.keys().map(|t| t.iter().find(|a| a.0 == Atom::Var(*x)).map_or(Q::ZERO, |a| a.1)).min()?;
            if least.n > 0 {
                inner = inner.times(&Sum::one(vec![(Atom::Var(*x), least.minus())], Q::ONE))?;
                outer = outer.times(&Sum::one(vec![(Atom::Var(*x), least)], Q::ONE))?;
            }
        }
        // `a² − b²` is like `a² − 1`: with the second letter put back in the end.
        let left: Vec<char> = inner.letters().into_iter().collect();
        let degree = |t: &Term| t.iter().map(|a| a.1.n).sum::<i128>();
        let most = inner.0.keys().map(degree).max()?;
        let (x, second) = match left[..] {
            [x] => (x, None),
            [x, y] if inner.0.keys().all(|t| degree(t) == most) => (x, Some(y)),
            _ => (*letters.first()?, None),
        };
        let one = match second {
            Some(y) => {
                let mut s = Sum::zero();
                for (t, c) in &inner.0 {
                    s.put(t.iter().filter(|a| a.0 != Atom::Var(y)).cloned().collect(), *c)?;
                }
                s
            }
            None => inner.clone(),
        };
        let mut factors: Vec<(Sum, usize)> = vec![];
        let mut whole = Q::ONE;
        if let Some(p) = one.poly(x) {
            let (roots, rest) = rational_roots(&p)?;
            for r in &roots {
                // `2x − 1` for a half.
                let f = Sum::from_poly(&[Q::whole(-r.n), Q::whole(r.d)], x);
                whole = whole.over(Q::whole(r.d))?;
                match factors.iter_mut().find(|o| o.0 == f) {
                    Some(o) => o.1 += 1,
                    None => factors.push((f, 1)),
                }
            }
            if rest.len() == 1 {
                whole = whole.times(rest[0])?;
            } else {
                // The rest without a number in front of it.
                let c = rest.iter().copied().filter(|c| c.n != 0).reduce(|a, b| Q { n: shared(a.n, b.n), d: a.d / shared(a.d, b.d) * b.d })?;
                whole = whole.times(c)?;
                factors.push((Sum::from_poly(&rest.iter().map(|r| r.over(c)).collect::<Option<Vec<_>>>()?, x), 1));
            }
            if let Some(y) = second {
                for f in &mut factors {
                    let most = f.0 .0.keys().map(degree).max()?;
                    let mut s = Sum::zero();
                    for (t, c) in &f.0 .0 {
                        let mut t: BTreeMap<Atom, Q> = t.iter().cloned().collect();
                        let e = most - t.values().map(|e| e.n).sum::<i128>();
                        if e > 0 {
                            t.insert(Atom::Var(y), Q::whole(e));
                        }
                        s.put(t.into_iter().collect(), *c)?;
                    }
                    f.0 = s;
                }
            }
        } else {
            factors.push((inner, 1));
        }
        let outer = outer.scaled(whole)?;
        // What is below the bar goes to the end: `n(n + 1)/2`.
        let below = if how.decimal { 1 } else { outer.0.values().next()?.d };
        let outer = outer.scaled(Q::whole(below))?;
        let plain = outer.rational() == Some(Q::ONE);
        if factors.len() == 1 && factors[0].1 == 1 && plain && below == 1 {
            return None;
        }
        let front = match outer.write(how) {
            _ if plain => String::new(),
            s if s == "−1" => "−".into(),
            s => s,
        };
        // The shorter ones first, and those with the larger number last.
        factors.sort_by_key(|f| f.0 .0.keys().map(degree).max());
        Some(
            front
                + &factors.iter().map(|(f, n)| format!("({}){}", f.write(how), if *n > 1 { raised(&n.to_string()) } else { String::new() })).collect::<String>()
                + &if below > 1 { format!("/{below}") } else { String::new() },
        )
    }
}

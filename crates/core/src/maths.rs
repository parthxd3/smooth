//! What is written on the whiteboard, worked out: `1+2=`, `2x+3=7`, or a formula whose letters have values on the same page.
use crate::i18n::tr;
use std::collections::{BTreeMap, BTreeSet};

/// The longest line that is looked at, and how deep brackets can lie in each other.
const LONG: usize = 400;
const DEEP: u32 = 48;
/// The highest power of an unknown that is solved exactly, and not by trying.
const POWERS: usize = 12;

#[derive(Clone, Debug, PartialEq)]
enum E {
    Num(f64),
    Var(char),
    Neg(Box<E>),
    Two(char, Box<E>, Box<E>),
    Fn(&'static str, Box<E>),
}
type Known = BTreeMap<char, f64>;

const NAMES: [&str; 12] = ["asin", "acos", "atan", "sqrt", "sin", "cos", "tan", "log", "ln", "abs", "exp", "pi"];

struct P {
    c: Vec<char>,
    i: usize,
    depth: u32,
}
impl P {
    fn peek(&self) -> Option<char> {
        self.c.get(self.i).copied()
    }
    fn eat(&mut self, c: char) -> bool {
        let ok = self.peek() == Some(c);
        self.i += ok as usize;
        ok
    }
    fn name(&self) -> Option<&'static str> {
        let rest = &self.c[self.i..];
        NAMES.into_iter().find(|n| n.chars().enumerate().all(|(k, c)| rest.get(k).is_some_and(|r| r.eq_ignore_ascii_case(&c))))
    }
    fn deeper(&mut self) -> Option<()> {
        self.depth += 1;
        (self.depth <= DEEP).then_some(())
    }
    fn sum(&mut self) -> Option<E> {
        self.deeper()?;
        let mut v = self.product()?;
        while let Some(c @ ('+' | '-')) = self.peek() {
            self.i += 1;
            v = E::Two(c, v.into(), self.product()?.into());
        }
        self.depth -= 1;
        Some(v)
    }
    fn product(&mut self) -> Option<E> {
        let mut v = self.signed()?;
        loop {
            let c = match self.peek() {
                Some(c @ ('*' | '/')) => {
                    self.i += 1;
                    c
                }
                // Side by side is times.
                _ if self.begins() => '*',
                _ => return Some(v),
            };
            v = E::Two(c, v.into(), self.signed()?.into());
        }
    }
    /// Whether something starts here that can stand behind a factor without a sign.
    fn begins(&self) -> bool {
        // Two numbers in a row are a slip of the pen.
        let after_digit = self.i > 0 && matches!(self.c[self.i - 1], '0'..='9' | '.');
        self.peek().is_some_and(|c| c == '(' || c == 'π' || c.is_ascii_alphabetic() || c.is_ascii_digit() && !after_digit)
    }
    fn signed(&mut self) -> Option<E> {
        let mut neg = false;
        while let Some(c @ ('-' | '+')) = self.peek() {
            neg ^= c == '-';
            self.i += 1;
        }
        let v = self.power()?;
        Some(if neg { E::Neg(v.into()) } else { v })
    }
    fn power(&mut self) -> Option<E> {
        let mut v = self.atom()?;
        loop {
            v = match self.peek() {
                Some('!') => E::Fn("!", v.into()),
                Some('%') => E::Two('/', v.into(), E::Num(100.0).into()),
                Some('°') => E::Two('*', v.into(), E::Num(std::f64::consts::PI / 180.0).into()),
                _ => break,
            };
            self.i += 1;
        }
        if self.eat('^') {
            self.deeper()?;
            v = E::Two('^', v.into(), self.signed()?.into());
            self.depth -= 1;
        }
        Some(v)
    }
    fn atom(&mut self) -> Option<E> {
        if self.eat('(') {
            let v = self.sum()?;
            return self.eat(')').then_some(v);
        }
        let s = self.i;
        while self.peek().is_some_and(|c| c.is_ascii_digit() || c == '.') {
            self.i += 1;
        }
        if self.i > s {
            return self.c[s..self.i].iter().collect::<String>().parse().ok().map(E::Num);
        }
        if self.eat('π') {
            return Some(E::Num(std::f64::consts::PI));
        }
        if let Some(n) = self.name() {
            self.i += n.len();
            if n == "pi" {
                return Some(E::Num(std::f64::consts::PI));
            }
            self.deeper()?;
            // `sin²x`, and `sin 2x` without brackets.
            let raised = if self.eat('^') { Some(self.signed()?) } else { None };
            let mut of = self.power()?;
            let bracket = self.c.get(self.i - 1) == Some(&')');
            while !bracket && self.begins() && self.name().is_none_or(|n| n == "pi") {
                of = E::Two('*', of.into(), self.power()?.into());
            }
            self.depth -= 1;
            let v = E::Fn(n, of.into());
            return Some(match raised {
                Some(r) => E::Two('^', v.into(), r.into()),
                None => v,
            });
        }
        let c = self.peek().filter(|c| c.is_ascii_alphabetic())?;
        self.i += 1;
        Some(if c == 'e' { E::Num(std::f64::consts::E) } else { E::Var(c) })
    }
}

/// The signs people write, as the ones that are read here.
fn plain(s: &str, comma: bool) -> String {
    let s = if comma { s.to_string() } else { crate::calc::ungroup(s) };
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '×' | '·' | '⋅' | '∙' | '∗' => out.push('*'),
            '÷' | ':' => out.push('/'),
            '−' | '–' => out.push('-'),
            ',' => out.push('.'),
            '√' => out += "sqrt",
            '²' => out += "^2",
            '³' => out += "^3",
            '[' | '{' => out.push('('),
            ']' | '}' => out.push(')'),
            c if c.is_whitespace() => {}
            c => out.push(c),
        }
    }
    out
}
fn parse(s: &str) -> Option<E> {
    let mut p = P { c: s.chars().collect(), i: 0, depth: 0 };
    let e = p.sum()?;
    (p.i == p.c.len()).then_some(e)
}

/// A line with an equals sign in it.
#[derive(Debug)]
enum Said {
    /// `1+2=`
    Asks(E),
    /// Both sides are there.
    Is(E, E),
}
fn said(line: &str, comma: bool) -> Option<Said> {
    // Between two digits a space may be anything, so words of numbers are left alone.
    if line.chars().count() > LONG {
        return None;
    }
    let s = plain(line, comma);
    let parts: Vec<&str> = s.split('=').collect();
    match parts[..] {
        [l, ""] => Some(Said::Asks(parse(l)?)),
        // `1+2=3+4=`: the end of it counts.
        [l, m, ""] => {
            parse(l)?;
            Some(Said::Asks(parse(m)?))
        }
        [l, r] => Some(Said::Is(parse(l)?, parse(r)?)),
        _ => None,
    }
}
/// Whether a line can be understood at all.
pub fn makes_sense(line: &str) -> bool {
    said(line, true).is_some()
}

impl E {
    fn vars(&self, to: &mut BTreeSet<char>) {
        match self {
            E::Num(_) => {}
            E::Var(c) => {
                to.insert(*c);
            }
            E::Neg(a) | E::Fn(_, a) => a.vars(to),
            E::Two(_, a, b) => {
                a.vars(to);
                b.vars(to);
            }
        }
    }
    /// A number as it stands, perhaps with a sign.
    fn bare(&self) -> bool {
        match self {
            E::Num(_) => true,
            E::Neg(a) => a.bare(),
            _ => false,
        }
    }
    fn value(&self, k: &Known) -> f64 {
        match self {
            E::Num(v) => *v,
            E::Var(c) => k.get(c).copied().unwrap_or(f64::NAN),
            E::Neg(a) => -a.value(k),
            E::Two(op, a, b) => {
                let (a, b) = (a.value(k), b.value(k));
                match op {
                    '+' => a + b,
                    '-' => a - b,
                    '*' => a * b,
                    '/' if b == 0.0 => f64::NAN,
                    '/' => a / b,
                    _ => a.powf(b),
                }
            }
            E::Fn(n, a) => {
                let v = a.value(k);
                match *n {
                    "sqrt" => v.sqrt(),
                    // A hair next to nothing is nothing: `sin(π)`.
                    "sin" => near(v.sin()),
                    "cos" => near(v.cos()),
                    "tan" if near(v.cos()) == 0.0 => f64::NAN,
                    "tan" => near(v.tan()),
                    "asin" => v.asin(),
                    "acos" => v.acos(),
                    "atan" => v.atan(),
                    "ln" => v.ln(),
                    "log" => v.log10(),
                    "exp" => v.exp(),
                    "abs" => v.abs(),
                    // Of whole numbers, and 170 is the last whose result fits.
                    _ if v < 0.0 || v > 170.0 || v.fract() != 0.0 => f64::NAN,
                    _ => (1..=v as u32).map(f64::from).product(),
                }
            }
        }
    }
    /// As a sum of powers of `x`: what goes with 1, x, x²… Nothing if it is not one.
    fn poly(&self, x: char, k: &Known) -> Option<Vec<f64>> {
        let mut own = BTreeSet::new();
        self.vars(&mut own);
        if !own.contains(&x) {
            return Some(vec![self.value(k)]).filter(|v| v[0].is_finite());
        }
        let times = |a: &[f64], b: &[f64]| {
            let mut v = vec![0.0; a.len() + b.len() - 1];
            for (i, p) in a.iter().enumerate() {
                for (j, q) in b.iter().enumerate() {
                    v[i + j] += p * q;
                }
            }
            (v.len() <= POWERS + 1).then_some(v)
        };
        match self {
            E::Var(_) => Some(vec![0.0, 1.0]),
            E::Neg(a) => Some(a.poly(x, k)?.iter().map(|v| -v).collect()),
            E::Two(op @ ('+' | '-'), a, b) => {
                let (mut a, b) = (a.poly(x, k)?, b.poly(x, k)?);
                a.resize(a.len().max(b.len()), 0.0);
                b.iter().enumerate().for_each(|(i, v)| a[i] += if *op == '+' { *v } else { -v });
                Some(a)
            }
            E::Two('*', a, b) => times(&a.poly(x, k)?, &b.poly(x, k)?),
            E::Two('/', a, b) => match b.poly(x, k)?[..] {
                [by] if by != 0.0 => Some(a.poly(x, k)?.iter().map(|v| v / by).collect()),
                _ => None,
            },
            E::Two('^', a, b) => match b.poly(x, k)?[..] {
                [n] if n.fract() == 0.0 && (0.0..=POWERS as f64).contains(&n) => {
                    let a = a.poly(x, k)?;
                    (0..n as usize).try_fold(vec![1.0], |v, _| times(&v, &a))
                }
                _ => None,
            },
            _ => None,
        }
    }
}
fn near(v: f64) -> f64 {
    if v.abs() < 1e-15 {
        0.0
    } else {
        v
    }
}

/// Where `f` goes through nothing between two places on different sides of it.
fn between(f: &impl Fn(f64) -> f64, mut a: f64, mut b: f64) -> f64 {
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
fn roots(p: &[f64]) -> Vec<f64> {
    let n = p.len() - 1;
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
    let f = |x: f64| p.iter().rev().fold(0.0, |v, c| v * x + c);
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
            v.push(between(&f, w[0], w[1]));
        }
    }
    v.sort_by(f64::total_cmp);
    v.dedup_by(|a, b| (*a - *b).abs() <= 1e-7 * (1.0 + b.abs()));
    v
}
/// The same for anything else, by looking at many places. The nearest to nothing first; it may miss some.
fn found(f: impl Fn(f64) -> f64) -> Vec<f64> {
    let at = |i: i32| (i as f64 * 0.005 + 0.000_37).sinh();
    let mut v: Vec<f64> = vec![];
    let mut last = (at(-1801), f(at(-1801)));
    for i in -1800..=1800 {
        let now = (at(i), f(at(i)));
        if last.1.is_finite() && now.1.is_finite() && last.1 * now.1 < 0.0 {
            let x = between(&f, last.0, now.0);
            // Where it jumps from one side to the other there is no solution.
            if f(x).abs() <= 1e-6 * (last.1.abs() + now.1.abs()) {
                v.push(x);
            }
        }
        last = now;
    }
    v.sort_by(|a, b| a.abs().total_cmp(&b.abs()));
    v
}

/// The fraction a number is, if its bottom is small.
fn fraction(v: f64) -> Option<(i64, i64)> {
    (2..=999).find_map(|q| {
        let p = v * q as f64;
        ((p - p.round()).abs() < 1e-9 * p.abs().max(1.0) && p.abs() < 1e9).then_some((p.round() as i64, q))
    })
}
/// A number to be read: whole, with a few digits, or as a fraction and about how much that is.
fn show(v: f64, comma: bool) -> String {
    let dot = |s: String| if comma { s.replace('.', ",") } else { s };
    let v = if v.abs() < 1e-12 { 0.0 } else { v };
    let whole = v.round();
    if v.abs() < 1e15 && (v - whole).abs() <= 1e-9 * v.abs().max(1.0) && (whole != 0.0 || v == 0.0) {
        return format!("{}", whole as i64);
    }
    if !(1e-4..1e15).contains(&v.abs()) {
        let s = format!("{v:.5e}");
        let (a, b) = s.split_once('e').unwrap_or((&s, "0"));
        let up: String = b.chars().map(|c| if c == '-' { '⁻' } else { ['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹'][c as usize - '0' as usize] }).collect();
        return dot(format!("{} · 10{up}", a.trim_end_matches('0').trim_end_matches('.')));
    }
    // Six digits that count, and all in front of the point.
    let digits = (5 - v.abs().log10().floor() as i32).clamp(2, 9) as usize;
    let s = format!("{v:.digits$}");
    let s = dot(s.trim_end_matches('0').trim_end_matches('.').to_string());
    let exact = (v * 1e6 - (v * 1e6).round()).abs() < 1e-9 * (v * 1e6).abs().max(1.0) && digits >= 1 && {
        let k = 10f64.powi(digits as i32);
        (v * k - (v * k).round()).abs() < 1e-7
    };
    if exact {
        return s;
    }
    match fraction(v) {
        Some((p, q)) => format!("{p}/{q} ≈ {s}"),
        None => format!("≈ {s}"),
    }
}
/// `x = 2`, or `x ≈ 1.41421`.
fn equals(x: char, v: f64, comma: bool) -> String {
    let s = show(v, comma);
    match s.strip_prefix("≈ ") {
        Some(s) => format!("{x} ≈ {s}"),
        None => format!("{x} = {s}"),
    }
}

/// The unknown of an equation, if it is the only one.
fn alone(l: &E, r: &E, x: char, k: &Known, comma: bool) -> (Option<String>, Option<f64>) {
    let k = &{
        let mut k = k.clone();
        k.remove(&x);
        k
    };
    let all = if let (Some(mut p), Some(q)) = (l.poly(x, k), r.poly(x, k)) {
        let size = p.iter().chain(&q).fold(0.0f64, |m, c| m.max(c.abs()));
        p.resize(p.len().max(q.len()), 0.0);
        q.iter().enumerate().for_each(|(i, c)| p[i] -= c);
        while p.len() > 1 && p[p.len() - 1].abs() <= 1e-13 * size {
            p.pop();
        }
        if p.len() == 1 {
            let every = p[0].abs() <= 1e-12 * size;
            return (Some(tr(if every { "True for every number" } else { "No solution" }).into()), None);
        }
        let v = roots(&p);
        if v.is_empty() {
            return (Some(tr("No real solution").into()), None);
        }
        v
    } else {
        found(|v| {
            let mut k = k.clone();
            k.insert(x, v);
            l.value(&k) - r.value(&k)
        })
    };
    if all.is_empty() {
        return (None, None);
    }
    let only = (all.len() == 1).then(|| all[0]);
    let more = if all.len() > 4 { "; …" } else { "" };
    let mut all: Vec<f64> = all.into_iter().take(4).collect();
    all.sort_by(f64::total_cmp);
    if let [a, b] = all[..] {
        if (a + b).abs() < 1e-12 * b.abs() {
            let s = equals(x, b, comma);
            // A fraction and its value would need the sign twice.
            if !s.contains('/') {
                return (Some(s.replacen("= ", "= ±", 1).replacen("≈ ", "≈ ±", 1)), None);
            }
        }
    }
    (Some(all.iter().map(|v| equals(x, *v, comma)).collect::<Vec<_>>().join("; ") + more), only)
}

/// As many unknowns as equations, none of them raised or multiplied with another.
fn together(eqs: &[(&E, &E)], x: &[char], k: &Known) -> Option<Vec<f64>> {
    let n = x.len();
    let at = |e: &(&E, &E), v: &[f64]| {
        let mut k = k.clone();
        x.iter().zip(v).for_each(|(x, v)| {
            k.insert(*x, *v);
        });
        e.0.value(&k) - e.1.value(&k)
    };
    let mut m: Vec<Vec<f64>> = vec![];
    for e in eqs {
        let zero = at(e, &vec![0.0; n]);
        let mut row: Vec<f64> = (0..n).map(|i| at(e, &(0..n).map(|j| (i == j) as u8 as f64).collect::<Vec<_>>()) - zero).collect();
        // At some other place it has to be what these say.
        let v: Vec<f64> = (0..n).map(|i| 1.7 + 0.9 * i as f64).collect();
        let say: f64 = zero + row.iter().zip(&v).map(|(a, b)| a * b).sum::<f64>();
        let is = at(e, &v);
        if !is.is_finite() || (say - is).abs() > 1e-9 * (1.0 + is.abs()) {
            return None;
        }
        row.push(-zero);
        m.push(row);
    }
    for i in 0..n {
        let best = (i..m.len()).max_by(|a, b| m[*a][i].abs().total_cmp(&m[*b][i].abs()))?;
        m.swap(i, best);
        if m[i][i].abs() < 1e-10 {
            return None;
        }
        for j in (0..m.len()).filter(|j| *j != i) {
            let by = m[j][i] / m[i][i];
            for c in i..=n {
                m[j][c] -= by * m[i][c];
            }
        }
    }
    // Equations that are left over must not say anything else.
    if m[n..].iter().any(|r| r[n].abs() > 1e-9) {
        return None;
    }
    Some((0..n).map(|i| m[i][n] / m[i][i]).collect())
}

/// What belongs behind each of these lines of a page, if anything does. Letters that have a value in one of them have it in all.
pub fn answers(lines: &[String], comma: bool) -> Vec<Option<String>> {
    let said: Vec<Option<Said>> = lines.iter().map(|l| said(l, comma)).collect();
    let mut out = vec![None; lines.len()];
    let mut known = Known::new();
    // `a = 5`, `b = 2a`: in whatever order they were written.
    let mut given = vec![false; lines.len()];
    for _ in 0..said.len() {
        let before = known.len();
        for (n, s) in said.iter().enumerate().filter(|(n, _)| !given[*n]).collect::<Vec<_>>() {
            let Some(Said::Is(l, r)) = s else { continue };
            for (a, b) in [(l, r), (r, l)] {
                let mut vars = BTreeSet::new();
                b.vars(&mut vars);
                if let E::Var(x) = a {
                    let v = b.value(&known);
                    if !given[n] && !vars.contains(x) && !known.contains_key(x) && v.is_finite() {
                        known.insert(*x, v);
                        given[n] = true;
                        if !b.bare() {
                            out[n] = Some(equals(*x, v, comma));
                        }
                    }
                }
            }
        }
        if known.len() == before {
            break;
        }
    }
    let unknown = |l: &E, r: &E, k: &Known| {
        let mut v = BTreeSet::new();
        l.vars(&mut v);
        r.vars(&mut v);
        let all = v.len();
        v.retain(|c| all == 1 || !k.contains_key(c));
        v.into_iter().collect::<Vec<char>>()
    };
    // First what has one answer, for the equations with several unknowns may need it.
    for (n, s) in said.iter().enumerate().filter(|(n, _)| !given[*n]) {
        if let Some(Said::Is(l, r)) = s {
            match unknown(l, r, &known)[..] {
                [] if l.bare() && r.bare() => {}
                [] => {
                    let (a, b) = (l.value(&known), r.value(&known));
                    if a.is_finite() && b.is_finite() {
                        let same = (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0);
                        out[n] = Some(if same { "✓".into() } else { format!("✗  {}", show(a, comma)) });
                    }
                }
                [x] => {
                    let (text, only) = alone(l, r, x, &known, comma);
                    out[n] = text;
                    if let Some(v) = only {
                        known.entry(x).or_insert(v);
                    }
                }
                _ => {}
            }
        }
    }
    let mut left: Vec<usize> = (0..said.len()).filter(|n| !given[*n] && out[*n].is_none()).collect();
    while let Some(first) = left.first().copied() {
        // All that hang together with the first of them.
        let (mut group, mut x) = (vec![first], BTreeSet::new());
        loop {
            let of = |n: usize| if let Some(Said::Is(l, r)) = &said[n] { unknown(l, r, &known) } else { vec![] };
            group.iter().for_each(|n| x.extend(of(*n)));
            match left.iter().find(|n| !group.contains(n) && of(**n).iter().any(|c| x.contains(c))) {
                Some(n) => group.push(*n),
                None => break,
            }
        }
        left.retain(|n| !group.contains(n));
        let x: Vec<char> = x.into_iter().collect();
        let eqs: Vec<(&E, &E)> = group.iter().filter_map(|n| if let Some(Said::Is(l, r)) = &said[*n] { Some((l, r)) } else { None }).collect();
        if x.is_empty() || x.len() > 6 || eqs.len() < x.len() {
            continue;
        }
        if let Some(v) = together(&eqs, &x, &known) {
            let text: Vec<String> = x.iter().zip(&v).map(|(x, v)| equals(*x, *v, comma)).collect();
            out[group.into_iter().max().unwrap_or(first)] = Some(text.join("; "));
            known.extend(x.into_iter().zip(v));
        }
    }
    for (n, s) in said.iter().enumerate() {
        if let Some(Said::Asks(e)) = s {
            let mut vars = BTreeSet::new();
            e.vars(&mut vars);
            // `5=` asks nothing.
            if !e.bare() && vars.iter().all(|c| known.contains_key(c)) {
                let v = e.value(&known);
                out[n] = Some(if v.is_finite() { show(v, comma) } else { tr("Not defined").into() });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn english() -> std::sync::MutexGuard<'static, ()> {
        let g = crate::i18n::alone();
        crate::i18n::set_language("en");
        g
    }
    fn one(s: &str) -> String {
        answers(&[s.to_string()], false).remove(0).unwrap_or_default()
    }
    fn page(l: &[&str]) -> Vec<String> {
        answers(&l.iter().map(|s| s.to_string()).collect::<Vec<_>>(), false).into_iter().map(|a| a.unwrap_or_default()).collect()
    }
    #[test]
    fn sums() {
        let _g = english();
        for (s, a) in [
            ("1+2=", "3"),
            ("12×34=", "408"),
            ("7-10=", "-3"),
            ("2+3*4=", "14"),
            ("(2+3)4=", "20"),
            ("7÷2=", "3.5"),
            ("(1)/(2)+(1)/(3)=", "5/6 ≈ 0.833333"),
            ("0.1+0.2=", "0.3"),
            ("2^(10)=", "1024"),
            ("-3^2=", "-9"),
            ("sqrt(2)=", "≈ 1.41421"),
            ("√(16)+1=", "5"),
            ("5!=", "120"),
            ("15%*80=", "12"),
            ("2π=", "≈ 6.28319"),
            ("sin(π)=", "0"),
            ("sin30°=", "0.5"),
            ("cos(60°)+1=", "1.5"),
            ("sin^2(1)+cos^2(1)=", "1"),
            ("log1000=", "3"),
            ("ln(e)=", "1"),
            ("1+2=2+2=", "4"),
            ("2*10^20=", "2 · 10²⁰"),
            ("1,000+1=", "1001"),
            ("1/0=", "Not defined"),
            ("sqrt(-1)=", "Not defined"),
            ("200!=", "Not defined"),
            // Nothing to say.
            ("5=", ""),
            ("=", ""),
            ("a+1=", ""),
            ("1+=", ""),
            ("(1+2=", ""),
            ("1+2", ""),
            ("===", ""),
        ] {
            assert_eq!(one(s), a, "{s}");
        }
        assert_eq!(answers(&["1,5+1=".into()], true)[0].as_deref(), Some("2,5"));
    }
    #[test]
    fn equations() {
        let _g = english();
        for (s, a) in [
            ("2x+3=7", "x = 2"),
            ("3=x-4", "x = 7"),
            ("3x=1", "x = 1/3 ≈ 0.333333"),
            ("x^2=9", "x = ±3"),
            ("x²=2", "x ≈ ±1.41421"),
            ("x^2-5x+6=0", "x = 2; x = 3"),
            ("x^2-4x+4=0", "x = 2"),
            ("x^2+1=0", "No real solution"),
            ("x+1=x", "No solution"),
            ("2(x+1)=2x+2", "True for every number"),
            ("x^3-6x^2+11x-6=0", "x = 1; x = 2; x = 3"),
            ("(x-1)^3=0", "x = 1"),
            ("6/x=3", "x = 2"),
            ("sqrt(x)=5", "x = 25"),
            ("2^x=8", "x = 3"),
            ("(x)/(2)+1=4", "x = 6"),
            ("x=2+3", "x = 5"),
            ("x=5", ""),
            ("1+2=3", "✓"),
            ("1+2=4", "✗  3"),
            ("3=3", ""),
            ("F=ma", ""),
        ] {
            assert_eq!(one(s), a, "{s}");
        }
        assert!(one("sin(x)=0").contains("x = 0") && one("sin(x)=0").ends_with('…'));
    }
    #[test]
    fn letters_have_their_value_all_over_the_page() {
        assert_eq!(page(&["m=2", "a=9.5", "F=ma"]), ["", "", "F = 19"]);
        assert_eq!(page(&["A=πr^2", "r=2"]), ["A ≈ 12.5664", ""]);
        assert_eq!(page(&["a+b=", "a=5", "b=2a"]), ["15", "", "b = 10"]);
        // An unknown of a formula that is somewhere in the middle of it.
        assert_eq!(page(&["F=10", "m=4", "F=ma"]), ["", "", "a = 2.5"]);
        assert_eq!(page(&["a=3", "b=4", "a^2+b^2=c^2"]), ["", "", "c = ±5"]);
        // The answer somebody writes down does not change the question.
        assert_eq!(page(&["2x+3=7", "x=2"]), ["x = 2", ""]);
        assert_eq!(page(&["x+y=5", "x-y=1"]), ["", "x = 3; y = 2"]);
        assert_eq!(page(&["2x=4", "x+y=5", "xy="]), ["x = 2", "y = 3", "6"]);
        assert_eq!(page(&["x+y=5"]), [""]);
        assert_eq!(page(&["x+y=5", "x+y=6"]), ["", ""]);
        assert_eq!(page(&["x+y+z=6", "x-y=-1", "2z=x+5"]), ["", "", "x = 1; y = 2; z = 3"]);
    }
    #[test]
    fn nonsense_is_no_trouble() {
        for s in [
            "(".repeat(5000) + "=",
            "2^".repeat(180) + "2=",
            "sin".repeat(120) + "x=1",
            "x".repeat(300) + "=1",
            "-".repeat(390) + "1=",
            "9".repeat(390) + "=1x",
            "x^x^x=2".into(),
            "1/x=0".into(),
            "tan(x)=x^9".into(),
        ] {
            let _ = one(&s);
        }
        assert!(makes_sense("2x+1=") && !makes_sense("2x+") && !makes_sense("+=+"));
    }
}

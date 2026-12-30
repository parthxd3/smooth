//! What is written on the whiteboard, worked out: `1+2=`, `2x+3=7`, `∫ x² dx =`, or a formula whose letters have values on the same page.
//!
//! `read` makes something of a line, `algebra` keeps numbers and letters exactly, `calculus` knows slopes, areas and long sums, `solve` finds
//! what a letter has to be, `show` writes numbers, and `graph` draws.
use crate::i18n::tr;
use std::collections::{BTreeMap, BTreeSet};

mod algebra;
mod calculus;
mod graph;
mod read;
mod show;
mod solve;
mod steps;
pub use graph::{thinned, Graph};
pub use read::makes_sense;

use algebra::{of, Atom, How, Sum, Q};
use read::{Said, E};
use solve::Together;

/// The letters that have a value: how much, and the same exactly.
#[derive(Clone, Debug, Default)]
pub struct Known {
    v: BTreeMap<char, f64>,
    s: BTreeMap<char, Sum>,
}
impl Known {
    fn put(&mut self, x: char, v: f64, s: Option<Sum>) {
        self.v.insert(x, v);
        // What is not known exactly is at least known to its last digit.
        if let Some(s) = s.or_else(|| Q::of(v).map(Sum::q)) {
            self.s.insert(x, s);
        }
    }
    fn has(&self, x: char) -> bool {
        self.v.contains_key(&x)
    }
    fn without(&self, x: char) -> Known {
        let mut k = self.clone();
        k.v.remove(&x);
        k.s.remove(&x);
        k
    }
    fn with(&self, x: char, v: f64) -> Known {
        let mut k = self.without(x);
        k.v.insert(x, v);
        k
    }
}

/// What belongs behind a line.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Answer {
    pub text: Option<String>,
    pub graph: Option<Graph>,
    /// How one gets there, with the answer at the end; empty if there is nothing to explain.
    pub steps: Vec<String>,
}

/// Whether a line says something about numbers that is not so.
pub fn untrue(line: &str) -> bool {
    let Some(Said::Is(l, r)) = read::page(&[line.to_string()], true).pop().flatten() else { return false };
    let mut x = BTreeSet::new();
    l.vars(&mut x);
    r.vars(&mut x);
    let k = Known::default();
    let (a, b) = (l.value(&k), r.value(&k));
    x.is_empty() && a.is_finite() && b.is_finite() && (a - b).abs() > 1e-6 * a.abs().max(b.abs()).max(1.0)
}

/// Areas without limits, written out. Says whether there were any.
fn areas(e: &E, k: &Known) -> Option<(E, bool)> {
    if let E::Area(x, inside, None) = e {
        let s = calculus::whole(&of(inside, &k.without(*x))?.tidy()?, *x)?;
        return Some((s.back(), true));
    }
    let mut any = false;
    let e = e.each(&mut |e| {
        let (e, new) = areas(e, k)?;
        any |= new;
        Some(e)
    })?;
    Some((e, any))
}
/// Whether it is only a sum of products already, like `3x² + 2`: how many parts it has.
fn flat(e: &E) -> Option<usize> {
    fn single(e: &E, seen: &mut Vec<Option<char>>) -> bool {
        let mut new = |c: Option<char>| {
            let is = !seen.contains(&c);
            seen.push(c);
            is
        };
        match e {
            E::Num(_) => new(None),
            E::Var(c) => new(Some(*c)),
            E::Two('*', a, b) => single(a, seen) && single(b, seen),
            E::Two('^', a, b) => matches!(**a, E::Var(c) if new(Some(c))) && b.bare(),
            _ => false,
        }
    }
    match e {
        E::Two('+' | '-', a, b) => Some(flat(a)? + flat(b)?),
        E::Neg(a) => flat(a),
        e => single(e, &mut vec![]).then_some(1),
    }
}
/// A line that was read, as somebody would type it: `(1)/(2)x^(2)` is `1/2x²`, but for brackets that mean something.
pub fn written(line: &str) -> String {
    let c: Vec<char> = line.chars().collect();
    let close = |at: usize| {
        let mut deep = 0;
        (at..c.len()).find(|i| {
            deep += (c[*i] == '(') as i32 - (c[*i] == ')') as i32;
            deep == 0
        })
    };
    // One number, or one letter.
    let single = |s: &str| !s.is_empty() && (s.chars().all(|c| c.is_ascii_digit()) || s.chars().count() == 1 && s.chars().all(char::is_alphabetic));
    let small = |s: &str, from: &str, to: &str| s.chars().map(|c| from.chars().position(|f| f == c).and_then(|i| to.chars().nth(i))).collect::<Option<String>>();
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        let end = if c[i] == '(' { close(i) } else { None };
        let Some(end) = end else {
            match c[i] {
                '&' => out.push(' '),
                '*' => out.push('·'),
                '-' => out.push('−'),
                d => out.push(d),
            }
            i += 1;
            continue;
        };
        let inner: String = c[i + 1..end].iter().collect();
        let (before, after) = (out.chars().last(), c.get(end + 1).copied());
        i = end + 1;
        let plain = |d: Option<char>| !d.is_some_and(|d| d.is_alphanumeric() || matches!(d, '(' | ')' | '.' | ','));
        if let (Some('^'), Some(s)) = (before, small(&inner, "0123456789-nx", "⁰¹²³⁴⁵⁶⁷⁸⁹⁻ⁿˣ").filter(|s| !s.is_empty())) {
            out.pop();
            out += &s;
        } else if let (Some('_'), Some(s)) = (before, small(&inner, "0123456789", "₀₁₂₃₄₅₆₇₈₉").filter(|s| !s.is_empty())) {
            out.pop();
            out += &s;
        } else if single(&inner)
            && (before == Some('/') && plain(after) || after == Some('/') && plain(before) || before == Some('√') && plain(after) || matches!(before, Some('^' | '_')) && plain(after))
        {
            out += &inner;
        } else {
            out = format!("{out}({})", written(&inner));
        }
    }
    out
}
/// `Total =`: letters that are words, and no sum.
fn wordy(line: &str) -> bool {
    let mut s = line.to_lowercase();
    for n in ["arcsin", "arccos", "arctan", "sinh", "cosh", "tanh", "sqrt", "cbrt", "sin", "cos", "tan", "log", "exp", "abs", "lim"] {
        s = s.replace(n, " ");
    }
    let runs = s.split(|c: char| !c.is_alphabetic() || c == '·');
    let letters = line.chars().all(|c| c.is_alphabetic() || c.is_whitespace() || matches!(c, '=' | '?' | '.' | ','));
    letters || runs.into_iter().any(|r| r.chars().count() > 3)
}
/// What is asked about letters nobody knows: multiplied out, put together, or as a product.
fn letters(e: &E, line: &str, new: bool, k: &Known, how: How) -> Option<String> {
    if wordy(line) && !new {
        return None;
    }
    let (e, any) = areas(e, k)?;
    if let E::Row('+', x, v) = &e {
        let s = calculus::summed(*x, &v.0, &v.1, &v.2, k)?;
        return Some(s.factored(how).unwrap_or_else(|| s.write(how)));
    }
    let s = of(&e, k)?.tidy()?;
    if any {
        // Some number may stand behind it, which has no slope.
        return Some(format!("{} + C", s.write(how)));
    }
    let below = s.0.keys().flatten().any(|a| a.1.n < 0 && !matches!(a.0, Atom::Fn(..)));
    let text = if below && s.0.len() > 1 {
        let (a, b) = s.fraction()?;
        solve::ratio(&a, &b, how)
    } else {
        s.write(how)
    };
    let long = |s: &str| s.chars().count();
    if !new && (flat(&e) == Some(s.0.len()) || show::same(&text, line)) {
        // Nothing to put together, so the other way round.
        return s.factored(how).filter(|t| !show::same(t, line));
    }
    if s.0.len() > 4 {
        if let Some(t) = s.factored(how).filter(|t| long(t) < long(&text) && !show::same(t, line)) {
            return Some(t);
        }
    }
    (long(&text) <= 160 && !show::same(&text, line)).then_some(text)
}
/// The answer to `…=`.
fn asked(e: &E, line: &str, new: bool, k: &Known, how: How, (all, found): (&[Option<Said>], &BTreeMap<char, String>)) -> Option<String> {
    if e.bare() && !new {
        return None;
    }
    let mut left = BTreeSet::new();
    e.vars(&mut left);
    left.retain(|c| !k.has(*c));
    if let E::Var(x) = e {
        if left.is_empty() {
            return k.v[x].is_finite().then(|| show::show(k.v[x], k.s.get(x), how, line));
        }
        // An equation above has said it already, if it has several answers.
        if let Some(t) = found.get(x) {
            return Some(t.clone());
        }
        // `a=` asks for the formula with that letter, turned round.
        return all.iter().flatten().find_map(|s| match s {
            Said::Is(l, r) if l.has(*x) || r.has(*x) => solve::turned(l, r, *x, k, how),
            _ => None,
        });
    }
    let unreal = |s: &Sum| s.has(&Atom::I);
    if left.is_empty() || left.iter().eq([&'i']) {
        let v = e.value(k);
        let s = of(e, k).and_then(Sum::tidy);
        if let Some(s) = s.as_ref().filter(|s| unreal(s)) {
            // The root of -1 is only there for those who asked for it.
            let meant = !left.is_empty() || k.s.values().any(unreal);
            return Some(if meant { s.write(how) } else { tr("Not defined").into() });
        }
        let v = if left.is_empty() { v } else { s.as_ref()?.value(k) };
        let endless = v.is_infinite() && matches!(e, E::Goes(..));
        return Some(if v.is_finite() || endless { show::show(v, s.as_ref().filter(|s| s.plain()), how, line) } else { tr("Not defined").into() });
    }
    letters(e, line, new, k, how)
}

fn together(t: &Together, x: &[char], how: How) -> String {
    let write = |v: &[f64], apart: &str| x.iter().zip(v).map(|(x, v)| show::equals(*x, *v, None, how)).collect::<Vec<_>>().join(apart);
    match t {
        Together::One(v) => write(v, "; "),
        Together::Several(all, more) => all.iter().map(|v| write(v, ", ")).collect::<Vec<_>>().join("; ") + if *more { "; …" } else { "" },
        Together::Never => tr("No solution").into(),
    }
}
/// Several systems that share their letters: as many lines in a row as they have unknowns, first those that look alike.
fn apart(group: &[usize], said: &[Option<Said>], k: &Known, how: &impl Fn(usize) -> How, out: &mut [Answer]) {
    let is = |n: usize| if let Some(Said::Is(l, r)) = &said[n] { Some((l, r)) } else { None };
    let curve = |n: usize| is(n).is_some_and(|(l, _)| l == &E::Var('y'));
    let mut done = vec![false; group.len()];
    for alike in [true, false] {
        for from in 0..group.len() {
            for many in 2..=(group.len() - from).min(4) {
                let these = &group[from..from + many];
                if done[from..from + many].contains(&true) || alike && these.iter().any(|n| curve(*n) != curve(these[0])) {
                    break;
                }
                let eqs: Vec<(&E, &E)> = these.iter().filter_map(|n| is(*n)).collect();
                let mut x = BTreeSet::new();
                eqs.iter().for_each(|e| {
                    e.0.vars(&mut x);
                    e.1.vars(&mut x);
                });
                x.retain(|c| !k.has(*c));
                if x.len() != many {
                    continue;
                }
                let x: Vec<char> = x.into_iter().collect();
                calculus::begin();
                if let Some(t) = solve::together(&eqs, &x, k).filter(|t| alike || !matches!(t, Together::Never)) {
                    let last = these[many - 1];
                    out[last].text = Some(together(&t, &x, how(last)));
                    done[from..from + many].fill(true);
                }
                break;
            }
        }
    }
}

/// What belongs behind each of these lines of a page, if anything does. Letters that have a value in one of them have it in all.
pub fn answers(lines: &[String], comma: bool) -> Vec<Answer> {
    let said: Vec<Option<Said>> = read::page(lines, comma);
    let mut out = vec![Answer::default(); lines.len()];
    let mut known = Known::default();
    // Decimals where somebody writes decimals.
    let point = if comma { ',' } else { '.' };
    let how = |n: usize| How { comma, decimal: lines[n].contains(point) };
    // `a = 5`, `b = 2a`: in whatever order they were written.
    let mut given = vec![false; lines.len()];
    for _ in 0..said.len() {
        let before = known.v.len();
        for (n, s) in said.iter().enumerate().filter(|(n, _)| !given[*n]).collect::<Vec<_>>() {
            let Some(Said::Is(l, r)) = s else { continue };
            calculus::begin();
            for (a, b) in [(l, r), (r, l)] {
                let E::Var(x) = a else { continue };
                let mut vars = BTreeSet::new();
                b.vars(&mut vars);
                if given[n] || vars.contains(x) || known.has(*x) || b == &E::Var('i') {
                    continue;
                }
                vars.retain(|c| !known.has(*c));
                let s = of(b, &known).and_then(Sum::tidy);
                let v = b.value(&known);
                let twofold = s.as_ref().is_some_and(|s| s.has(&Atom::I) && s.plain()) && (vars.iter().eq([&'i']) || vars.is_empty() && known.s.values().any(|s| s.has(&Atom::I)));
                if v.is_finite() || twofold {
                    given[n] = true;
                    if twofold {
                        known.v.insert(*x, f64::NAN);
                        let s = s.unwrap_or_default();
                        let text = s.write(how(n));
                        if !show::same(&format!("{}={text}", read::name(*x)), &lines[n]) {
                            out[n].text = Some(format!("{} = {text}", read::name(*x)));
                        }
                        known.s.insert(*x, s);
                    } else {
                        if !b.bare() {
                            out[n].text = Some(show::equals(*x, v, s.as_ref().filter(|s| s.plain()), how(n)));
                        }
                        known.put(*x, v, s);
                    }
                }
            }
        }
        if known.v.len() == before {
            break;
        }
    }
    let unknown = |l: &E, r: &E, k: &Known| {
        let mut v = BTreeSet::new();
        l.vars(&mut v);
        r.vars(&mut v);
        let all = v.len();
        v.retain(|c| all == 1 || !k.has(*c));
        v.into_iter().collect::<Vec<char>>()
    };
    // Two exercises with the same letter: what comes out of the one is nothing the other lines should know.
    let mut once: BTreeMap<char, Option<f64>> = BTreeMap::new();
    for (n, s) in said.iter().enumerate().filter(|(n, _)| !given[*n]) {
        if let Some(Said::Is(l, r)) = s {
            if let [x] = unknown(l, r, &known)[..] {
                calculus::begin();
                let v = solve::alone(l, r, x, &known, how(n)).1.map(|v| v.v);
                let same = |o: &Option<f64>| matches!((o, v), (Some(a), Some(b)) if (a - b).abs() <= 1e-9 * a.abs().max(1.0));
                once.entry(x).and_modify(|o| *o = if same(o) { *o } else { None }).or_insert(v);
            }
        }
    }
    let mut found: BTreeMap<char, String> = BTreeMap::new();
    // First what has one answer, for the equations with several unknowns may need it.
    for (n, s) in said.iter().enumerate().filter(|(n, _)| !given[*n]) {
        if let Some(Said::Is(l, r)) = s {
            calculus::begin();
            match unknown(l, r, &known)[..] {
                [] if l.bare() && r.bare() => {}
                [] => {
                    let (a, b) = (l.value(&known), r.value(&known));
                    if a.is_finite() && b.is_finite() {
                        let same = (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0);
                        let s = of(l, &known);
                        out[n].text = Some(if same { "✓".into() } else { format!("✗  {}", show::show(a, s.as_ref().filter(|s| s.plain()), how(n), "")) });
                    }
                }
                [x] => {
                    let (text, only) = solve::alone(l, r, x, &known, how(n));
                    // One with one answer is nothing new to a line that has several.
                    let clear = once.get(&x).is_none_or(|o| o.zip(only.as_ref()).is_some_and(|(o, v)| (v.v - o).abs() <= 1e-9 * o.abs().max(1.0)));
                    let known_now = known.has(x);
                    match &text {
                        Some(t) if !known_now && t.starts_with(&format!("{} ", read::name(x))) => {
                            found.entry(x).or_insert(t.clone());
                        }
                        _ => {}
                    }
                    out[n].steps = text.as_ref().map_or(vec![], |t| steps::equation(l, r, &lines[n], x, &known, how(n), t));
                    out[n].text = text;
                    if let Some(v) = only.filter(|_| !known_now && clear) {
                        known.put(x, v.v, v.s);
                    }
                }
                _ => {}
            }
        }
    }
    let mut left: Vec<usize> = (0..said.len()).filter(|n| !given[*n] && out[*n].text.is_none()).collect();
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
        if eqs.is_empty() || x.is_empty() {
            continue;
        }
        for n in &group {
            // `(a+b)² = a² + 2ab + b²` is always so.
            if let Some(Said::Is(l, r)) = &said[*n] {
                let same = |k: &Known| of(l, k)?.less(&of(r, k)?)?.tidy()?.fraction().map(|f| f.0.is_zero());
                if same(&known) == Some(true) {
                    out[*n].text = Some("✓".into());
                }
            }
        }
        if x.len() > 6 || eqs.len() < x.len() {
            continue;
        }
        if eqs.len() > x.len() {
            // More than it takes. Unless it all fits together, these are several exercises, and lines next to each other belong together.
            calculus::begin();
            if !matches!(solve::together(&eqs, &x, &known), Some(Together::One(_))) {
                let mut group = group.clone();
                group.sort_unstable();
                apart(&group, &said, &known, &how, &mut out);
                continue;
            }
        }
        let last = group.into_iter().max().unwrap_or(first);
        calculus::begin();
        let all = solve::together(&eqs, &x, &known);
        let before = known.clone();
        if let Some(Together::One(v)) = &all {
            x.iter().zip(v).for_each(|(x, v)| known.put(*x, *v, show::guess(*v)));
        }
        // Curves that cross in several places are rather looked at.
        let curves = eqs.iter().all(|e| e.0 == &E::Var('y'));
        out[last].text = all.filter(|t| !curves || matches!(t, Together::One(_))).map(|t| together(&t, &x, how(last)));
        out[last].steps = out[last].text.as_ref().map_or(vec![], |t| steps::system(&eqs, &x, &before, how(last), t));
    }
    for (n, s) in said.iter().enumerate() {
        calculus::begin();
        match s {
            Some(Said::Asks(e, new)) => {
                out[n].text = asked(e, &lines[n], *new, &known, how(n), (&said, &found));
                calculus::begin();
                out[n].steps = out[n].text.as_ref().map_or(vec![], |t| steps::asked(read::slope(&lines[n], comma).as_ref().unwrap_or(e), &lines[n], &known, how(n), t));
            }
            Some(Said::Than(parts, signs)) => {
                let mut x = BTreeSet::new();
                parts.iter().for_each(|p| p.vars(&mut x));
                let whole = x.len();
                x.retain(|c| !known.has(*c));
                let x: Vec<char> = x.into_iter().collect();
                // `x < 5` says something, and asks nothing.
                let said = parts.iter().all(|p| p.bare() || matches!(p, E::Var(_))) && whole == 1 && x.len() == 1;
                if x.len() < 2 && !said {
                    out[n].text = solve::than(parts, signs, x.first().copied(), &known, how(n));
                    if let (Some(x), Some(t)) = (x.first(), &out[n].text) {
                        out[n].steps = steps::than(parts, signs, &lines[n], *x, &known, how(n), t);
                    }
                }
            }
            Some(Said::Means(_, x, e)) => {
                let mut v = BTreeSet::new();
                e.vars(&mut v);
                if v.iter().all(|c| c == x || known.has(*c)) && v.contains(x) {
                    out[n].graph = graph::graph(e, *x, &known.without(*x));
                }
            }
            Some(Said::Is(l, r)) if out[n].text.is_none() && !given[n] => {
                let ((E::Var('y'), e) | (e, E::Var('y'))) = (l, r) else { continue };
                let mut v = BTreeSet::new();
                e.vars(&mut v);
                v.retain(|c| !known.has(*c));
                if let (Some(x), 1, false) = (v.first().copied(), v.len(), known.has('y')) {
                    if x != 'y' {
                        out[n].graph = graph::graph(e, x, &known);
                    }
                }
            }
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_was_read_can_be_typed_too() {
        let _g = crate::i18n::alone();
        crate::i18n::set_language("en");
        for (read, typed) in [
            ("(1)/(2)+(3)/(4)=", "1/2+3/4="),
            ("x^(2)-5x+6=0", "x²−5x+6=0"),
            ("(x+1)/(2)=3", "(x+1)/2=3"),
            ("(1)/(2x)=4", "1/(2x)=4"),
            ("2(3)/(4)=", "2(3)/4="),
            ("1&(1)/(2)+1=", "1 1/2+1="),
            ("√(16)+2^(3)=", "√16+2³="),
            ("√(x+1)=3", "√(x+1)=3"),
            ("√((9)/(4))=", "√(9/4)="),
            ("2^(10)=", "2¹⁰="),
            ("2^(-1)=", "2⁻¹="),
            ("2^(0.5)=", "2^(0.5)="),
            ("x_(1)=3", "x₁=3"),
            ("sin(30°)=", "sin(30°)="),
            ("(1)/(2)(4)=", "1/(2)(4)="),
        ] {
            assert_eq!(written(read), typed);
            let ask = |s: &str| answers(&[s.to_string()], false).remove(0).text;
            assert!(ask(read).is_some() || read.contains('_'), "{read}");
            assert_eq!(ask(read), ask(typed), "{read}");
        }
        assert_eq!(written("(1"), "(1");
    }
    fn english() -> std::sync::MutexGuard<'static, ()> {
        let g = crate::i18n::alone();
        crate::i18n::set_language("en");
        g
    }
    fn page(l: &[&str]) -> Vec<String> {
        answers(&l.iter().map(|s| s.to_string()).collect::<Vec<_>>(), false).into_iter().map(|a| a.text.unwrap_or_default()).collect()
    }
    fn one(s: &str) -> String {
        page(&[s]).remove(0)
    }
    /// All of them at once, so that one run shows everything that is wrong.
    fn check(all: &[(&str, &str)]) {
        let _g = english();
        let wrong: Vec<String> = all.iter().map(|(s, a)| (s, a, one(s))).filter(|(_, a, is)| *a != is).map(|(s, a, is)| format!("{s}\n    is     {is}\n    not    {a}")).collect();
        assert!(wrong.is_empty(), "{} of {}:\n{}", wrong.len(), all.len(), wrong.join("\n"));
    }
    #[test]
    fn sums() {
        check(&[
            ("1+2=", "3"),
            ("12×34=", "408"),
            ("7-10=", "−3"),
            ("2+3*4=", "14"),
            ("(2+3)4=", "20"),
            ("7÷2=", "3.5"),
            ("(1)/(2)+(1)/(3)=", "5/6 ≈ 0.833333"),
            ("0.1+0.2=", "0.3"),
            ("2^(10)=", "1024"),
            ("-3^2=", "−9"),
            ("sqrt(2)=", "≈ 1.41421"),
            ("√(16)+1=", "5"),
            ("5!=", "120"),
            ("20!=", "2432902008176640000"),
            ("15%*80=", "12"),
            ("15% of 80=", "12"),
            ("80+15%=", "92"),
            ("50-20%=", "40"),
            ("5%+3%=", "0.08"),
            ("2π=", "≈ 6.28319"),
            ("sin(π)=", "0"),
            ("sin30°=", "0.5"),
            ("cos(60°)+1=", "1.5"),
            ("sin^2(1)+cos^2(1)=", "1"),
            ("log1000=", "3"),
            ("ln(e)=", "1"),
            ("1+2=2+2=", "4"),
            ("2*10^20=", "200000000000000000000"),
            ("2*10^30=", "2 · 10³⁰"),
            ("1,000+1=", "1001"),
            ("1/0=", "Not defined"),
            ("sqrt(-1)=", "Not defined"),
            ("200!=", "Not defined"),
            ("10 000+1=", "10001"),
            ("1 1/2=", "1.5"),
            ("2 1/2 + 1 1/4 =", "3.75"),
            // Nothing to say.
            ("5=", ""),
            ("=", ""),
            ("a+1=", ""),
            ("1+=", ""),
            ("(1+2=", ""),
            ("1+2", ""),
            ("===", ""),
            ("2 3=", ""),
        ]);
        assert_eq!(answers(&["1,5+1=".into()], true)[0].text.as_deref(), Some("2,5"));
        assert_eq!(answers(&["max(1,5; 2, 3)=".into()], true)[0].text.as_deref(), Some("3"));
    }
    #[test]
    fn roots_and_angles_stay_exact() {
        check(&[
            ("sqrt(8)=", "2√2 ≈ 2.82843"),
            ("√(2)+√(8)=", "3√2 ≈ 4.24264"),
            ("√2·√3=", "√6 ≈ 2.44949"),
            ("√(1/2)=", "√2/2 ≈ 0.707107"),
            ("1/(1+√2)=", "−1 + √2 ≈ 0.414214"),
            ("(1+√5)^2=", "6 + 2√5 ≈ 10.4721"),
            ("sin(60°)=", "√3/2 ≈ 0.866025"),
            ("cos(π/4)=", "√2/2 ≈ 0.707107"),
            ("tan(30°)=", "√3/3 ≈ 0.57735"),
            ("asin(1/2)=", "π/6 ≈ 0.523599"),
            ("sin⁻¹(1)=", "π/2 ≈ 1.5708"),
            ("∛27=", "3"),
            ("∛16=", "2∛2 ≈ 2.51984"),
            ("root(4;81)=", "3"),
            ("(-8)^(1/3)=", "−2"),
            ("π·3^2=", "9π ≈ 28.2743"),
            ("|3-7|=", "4"),
            ("|−2|·|5|=", "10"),
            ("log₂8=", "3"),
            ("log_2(1/8)=", "−3"),
            ("log2(10)=", "≈ 3.32193"),
            ("e^2=", "≈ 7.38906"),
        ]);
    }
    #[test]
    fn more_than_the_four_signs() {
        check(&[
            ("17 mod 5=", "2"),
            ("gcd(12, 18)=", "6"),
            ("lcm(4,6)=", "12"),
            ("max(3, 9, 4)=", "9"),
            ("mean(2, 4, 9)=", "5"),
            ("median(5, 1, 9, 3)=", "4"),
            ("5C2=", "10"),
            ("5P2=", "20"),
            ("ncr(49; 6)=", "13983816"),
            ("floor(2.7)+ceil(2.1)=", "5"),
            ("sinh(0)=", "0"),
            ("sec(60°)=", "2"),
            ("cot(45°)=", "1"),
            ("sum(1, 2, 3)=", "6"),
            ("(2+3i)(1-i)=", "5 + i"),
            ("i^2=", "−1"),
            ("1/(1+i)=", "(1 − i)/2"),
            ("sqrt(-4)+i=", "3i"),
        ]);
    }
    #[test]
    fn slopes_areas_and_long_sums() {
        check(&[
            ("d/dx x^3=", "3x²"),
            ("(d)/(dx)(x^(2)+3x)=", "2x + 3"),
            ("d/dx sin(x)·x^2=", "x²·cos(x) + 2x·sin(x)"),
            ("d/dx e^(2x)=", "2e^(2x)"),
            ("d/dx ln(x)=", "1/x"),
            ("d^2/dx^2 x^4=", "12x²"),
            ("d/dx sqrt(x)=", "1/(2√x)"),
            ("d/dx (x+1)^10=", "10(x + 1)⁹"),
            ("d/dx 1/x=", "−1/x²"),
            ("d/dt 5t^2=", "10t"),
            ("∫ x^2 dx=", "x³/3 + C"),
            ("∫ 2x+3 dx=", "x² + 3x + C"),
            ("∫ cos(x) dx=", "sin(x) + C"),
            ("∫ 1/x dx=", "ln|x| + C"),
            ("∫(dx)/(x)=", "ln|x| + C"),
            ("∫ x·e^x dx=", "x·e^x − e^x + C"),
            ("∫_0^1 x^2 dx=", "1/3 ≈ 0.333333"),
            ("∫_(0)^(π)sin(x)dx=", "2"),
            ("∫_(-∞)^∞ e^(-x²) dx=", "√π ≈ 1.77245"),
            ("∫_1^∞ 1/x dx=", "Not defined"),
            ("Σ_(k=1)^(10) k^2=", "385"),
            ("Σ_(k=1)^n k=", "n(n + 1)/2"),
            ("Σ_(n=1)^∞ 1/n²=", "π²/6 ≈ 1.64493"),
            ("Π_(k=1)^5 k=", "120"),
            ("lim x→0 sin(x)/x=", "1"),
            ("lim_(x→∞) (1+1/x)^x=", "e ≈ 2.71828"),
            ("lim_(x→∞) x^2=", "∞"),
            ("lim_(x→0) 1/x=", "Not defined"),
        ]);
    }
    #[test]
    fn letters_are_put_together() {
        check(&[
            ("2x+3x=", "5x"),
            ("(x+2)(x-3)=", "x² − x − 6"),
            ("(a+b)^2=", "a² + 2ab + b²"),
            ("x^2-5x+6=", "(x − 2)(x − 3)"),
            ("x^2-9=", "(x + 3)(x − 3)"),
            ("a^2-b^2=", "(a + b)(a − b)"),
            ("2x^2+4x=", "2x(x + 2)"),
            ("6x^2-x-1=", "(3x + 1)(2x − 1)"),
            ("(x^2-1)/(x-1)=", "x + 1"),
            ("1/x+1/y=", "(x + y)/(xy)"),
            ("x^3·x^2=", "x⁵"),
            ("sin(x)^2+cos(x)^2=", "1"),
            ("sqrt(x^2)=", "|x|"),
            ("x^2+1=", ""),
            ("x=", ""),
            ("abc=", ""),
            ("Summe=", ""),
            ("Total price=", ""),
            ("2 apples + 3 apples=", ""),
        ]);
    }
    #[test]
    fn equations() {
        check(&[
            ("2x+3=7", "x = 2"),
            ("3=x-4", "x = 7"),
            ("3x=1", "x = 1/3 ≈ 0.333333"),
            ("x^2=9", "x = ±3"),
            ("x²=2", "x = ±√2 ≈ ±1.41421"),
            ("x^2-5x+6=0", "x = 2; x = 3"),
            ("x^2-4x+4=0", "x = 2"),
            ("x^2-x-1=0", "x = (1 ± √5)/2 ≈ −0.618034; 1.61803"),
            ("x^2-2x-1=0", "x = 1 ± √2 ≈ −0.414214; 2.41421"),
            ("x^2+1=0", "No real solution; x = ±i"),
            ("x^2+2x+5=0", "No real solution; x = −1 ± 2i"),
            ("x+1=x", "No solution"),
            ("2(x+1)=2x+2", "True for every number"),
            ("x^3-6x^2+11x-6=0", "x = 1; x = 2; x = 3"),
            ("x^3=2", "x ≈ 1.25992"),
            ("(x-1)^3=0", "x = 1"),
            ("6/x=3", "x = 2"),
            ("1/x+1/(x+1)=1", "x = (1 ± √5)/2 ≈ −0.618034; 1.61803"),
            ("(x^2-1)/(x-1)=2", "No solution"),
            ("sqrt(x)=5", "x = 25"),
            ("2^x=8", "x = 3"),
            ("e^x=5", "x ≈ 1.60944"),
            ("ln(x)=2", "x ≈ 7.38906"),
            ("|x-2|=5", "x = −3; x = 7"),
            ("(x)/(2)+1=4", "x = 6"),
            ("x=2+3", "x = 5"),
            ("x=5", ""),
            ("sin(x)=2", "No solution"),
            ("1+2=3", "✓"),
            ("1+2=4", "✗  3"),
            ("√8=2√2", "✓"),
            ("(a+b)^2=a^2+2ab+b^2", "✓"),
            ("3=3", ""),
            ("F=ma", ""),
        ]);
        let _g = english();
        assert!(one("sin(x)=0").contains("x = 0") && one("sin(x)=0").ends_with('…') && one("sin(x)=0").contains("x = π ≈"), "{}", one("sin(x)=0"));
        assert!(one("sin(x)=1").contains("π/2"), "{}", one("sin(x)=1"));
    }
    #[test]
    fn more_or_less() {
        check(&[
            ("2x+3<7", "x < 2"),
            ("2x+3 ≥ 7", "x ≥ 2"),
            ("-x<3", "x > −3"),
            ("x^2<9", "−3 < x < 3"),
            ("x^2>=9", "x ≤ −3; x ≥ 3"),
            ("x^2<2", "−√2 < x < √2"),
            ("x^2+1>0", "True for every number"),
            ("x^2<0", "No solution"),
            ("(x-1)^2>0", "x ≠ 1"),
            ("(x-1)^2<=0", "x = 1"),
            ("1<2x+3<=7", "−1 < x ≤ 2"),
            ("1/x>2", "0 < x < 0.5"),
            ("sqrt(x)<2", "0 ≤ x < 4"),
            ("|x-1|<3", "−2 < x < 4"),
            ("3<5", "✓"),
            ("2^3>9", "✗"),
            ("x<5", ""),
            ("0<x<5", ""),
        ]);
    }
    #[test]
    fn exercises_on_one_page_stay_apart() {
        let _g = english();
        let page =
            |v: &[&str]| answers(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>(), false).into_iter().map(|a| a.graph.map_or(a.text.unwrap_or_default(), |_| "graph".into())).collect::<Vec<_>>();
        // What x is in the one is nothing to the other.
        assert_eq!(page(&["2x+3=11", "3x=9", "y=x+1"]), ["x = 4", "x = 3", "graph"]);
        assert_eq!(page(&["2x+3=11", "y=x+1"]), ["x = 4", "y = 5"]);
        assert_eq!(page(&["y=x^2-4", "x+y=10", "x-y=4"]), ["graph", "", "x = 7; y = 3"]);
        assert_eq!(page(&["y=x^2-4", "x^2-5x+6=0", "(x^3)'=", "2x+3<9"]), ["graph", "x = 2; x = 3", "3x²", "x < 3"]);
        // Three lines about the same two letters, if they fit together, and if they do not.
        assert_eq!(page(&["y=x^2-4", "y=2sin(x)"]), ["graph", "graph"]);
        assert_eq!(page(&["y=2x+1", "y=x+3"]), ["", "x = 2; y = 5"]);
        assert_eq!(page(&["x+y=3", "x-y=1", "2x+y=5"]), ["", "", "x = 2; y = 1"]);
        assert_eq!(page(&["x+y=3", "x-y=1", "2x+y=9"]), ["", "x = 2; y = 1", ""]);
        assert_eq!(page(&["x+y=3", "x+y=4"]), ["", "No solution"]);
        assert_eq!(page(&["a^2+b^2=c^2", "a=3", "b=4", "c="]), ["c = ±5", "", "", "c = ±5"]);
    }
    #[test]
    fn the_same_can_be_typed_in_many_ways() {
        let _g = english();
        for (q, a) in [
            ("(x³ + 2x)' =", "3x² + 2"),
            ("(sin x)'=", "cos(x)"),
            ("(x^4)''=", "12x²"),
            ("sum(k, k=1, 100)=", "5050"),
            ("sum(k², k, 1, 5)=", "55"),
            ("sum_(k=1)^(100) k=", "5050"),
            ("sum(1,2,3)=", "6"),
            ("prod(k, k, 1, 5)=", "120"),
            ("int(x^2, x=0, 2)=", "8/3 ≈ 2.66667"),
            ("int_0^2 x^2 dx=", "8/3 ≈ 2.66667"),
            ("3 choose 2=", "3"),
            ("det(1,2; 3,4)=", "−2"),
            ("det(2,0,1, 1,3,2, 1,1,4)=", "18"),
            ("20% von 50=", "10"),
        ] {
            assert_eq!(answers(&[q.to_string()], false)[0].text.as_deref(), Some(a), "{q}");
        }
    }
    #[test]
    fn letters_have_their_value_all_over_the_page() {
        let _g = english();
        assert_eq!(page(&["m=2", "a=9.5", "F=ma"]), ["", "", "F = 19"]);
        assert_eq!(page(&["A=πr^2", "r=2"]), ["A = 4π ≈ 12.5664", ""]);
        assert_eq!(page(&["a+b=", "a=5", "b=2a"]), ["15", "", "b = 10"]);
        // An unknown of a formula that is somewhere in the middle of it.
        assert_eq!(page(&["F=10", "m=4", "F=ma"]), ["", "", "a = 2.5"]);
        assert_eq!(page(&["a=3", "b=4", "a^2+b^2=c^2"]), ["", "", "c = ±5"]);
        // The answer somebody writes down does not change the question.
        assert_eq!(page(&["2x+3=7", "x=2"]), ["x = 2", ""]);
        assert_eq!(page(&["x+y=5", "x-y=1"]), ["", "x = 3; y = 2"]);
        assert_eq!(page(&["2x=4", "x+y=5", "xy="]), ["x = 2", "y = 3", "6"]);
        assert_eq!(page(&["x+y=5"]), [""]);
        assert_eq!(page(&["x+y=5", "x+y=6"]), ["", "No solution"]);
        assert_eq!(page(&["x+y+z=6", "x-y=-1", "2z=x+5"]), ["", "", "x = 1; y = 2; z = 3"]);
        // A letter with an index is one of its own, and so are those of the Greeks.
        assert_eq!(page(&["v_0=3", "v_1=2v_0", "v_0+v_1="]), ["", "v₁ = 6", "9"]);
        assert_eq!(page(&["α=30°", "sin(α)="]), ["α = π/6 ≈ 0.523599", "0.5"]);
        assert_eq!(page(&["z=2+3i", "z^2="]), ["", "−5 + 12i"]);
        assert_eq!(page(&["a=5", "x<a+1", "2x<a"]), ["", "x < 6", "x < 2.5"]);
        // Curved ones, too.
        assert_eq!(page(&["x^2+y^2=25", "x+y=7"]), ["", "x = 3, y = 4; x = 4, y = 3"]);
        assert_eq!(page(&["xy=6", "x+y=5"]), ["", "x = 2, y = 3; x = 3, y = 2"]);
    }
    #[test]
    fn functions_and_formulas_can_be_asked() {
        let _g = english();
        assert_eq!(page(&["f(x)=x^2+1", "f(3)=", "f'(x)=", "f'(2)=", "f(x)=5"]), ["", "10", "2x", "4", "x = ±2"]);
        assert_eq!(page(&["g(x)=f(x)+1", "f(x)=2x", "g(4)="]), ["", "", "9"]);
        assert_eq!(page(&["F=ma", "a="]), ["", "a = F/m"]);
        assert_eq!(page(&["E=mc^2", "c="]), ["", "c = ±√(E/m)"]);
        assert_eq!(page(&["1/f=1/a+1/b", "a="]), ["", "a = bf/(b − f)"]);
        assert_eq!(page(&["y=e^(2x)", "x="]), ["", "x = ln(y)/2"]);
    }
    #[test]
    fn a_formula_has_a_curve() {
        let _g = english();
        let of = |l: &[&str]| answers(&l.iter().map(|s| s.to_string()).collect::<Vec<_>>(), false).into_iter().map(|a| a.graph).collect::<Vec<_>>();
        let g = of(&["y=x^2-4"]).remove(0).unwrap();
        assert!(g.x == (-3.0, 3.0) && g.y.0 < -4.0 && g.y.0 > -6.0 && g.y.1 > 1.0, "{g:?}");
        assert!(g.lines.len() == 1 && g.marks.len() == 3 && g.lines[0].len() < 80);
        // Two halves, and nothing between them.
        let g = of(&["y=1/x"]).remove(0).unwrap();
        assert_eq!(g.lines.len(), 2, "{g:?}");
        let g = of(&["f(x)=sqrt(x)"]).remove(0).unwrap();
        assert!(g.lines.len() == 1 && (g.lines[0][0].0 - 0.5).abs() < 0.01, "{g:?}");
        assert!(of(&["y=tan(x)"])[0].as_ref().unwrap().lines.len() > 2);
        for s in ["y=sin(x)", "y=e^x", "y=ln(x)", "y=x^3-3x", "y=|x|", "y=5", "y=floor(x)", "y=100x", "y=x^2+1000", "y=0.001x"] {
            let g = of(&[s]).remove(0);
            assert_eq!(g.is_some(), s != "y=5", "{s}");
            for l in g.iter().flat_map(|g| &g.lines) {
                assert!(l.len() > 1 && l.iter().all(|p| (-0.001..=1.001).contains(&p.0) && (-0.001..=1.001).contains(&p.1)), "{s}: {l:?}");
            }
        }
        // As one of two equations it is no curve, and neither with two unknowns.
        assert!(of(&["y=2x+1", "x+y=7"]).iter().all(|g| g.is_none()));
        assert!(of(&["y=ax"])[0].is_none() && of(&["y=ax", "a=2"])[0].is_some());
    }
    #[test]
    fn nonsense_is_no_trouble() {
        let _g = english();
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
            "|".repeat(300) + "=",
            "∫".repeat(100) + "x dx=",
            "Σ_(k=1)^9".repeat(20) + "k=",
            "(a+b+c+d+e+f+g+h)^12=".into(),
            "((x+1)^12)^12=".into(),
            "d/dx".repeat(60) + "x=",
            "(1+x)^(1+x)^(1+x)<3".into(),
            "Σ_(k=1)^(10^9) k=".into(),
            "100000000000000000000000000000000000000000/3=".into(),
            "f(x)=f(x)+1".into(),
            "_".into(),
            "x_=".into(),
            "log_=".into(),
            "d/d".into(),
            "∫_^dx=".into(),
        ] {
            let _ = one(&s);
        }
        page(&["f(x)=g(x)", "g(x)=f(x)", "f(2)="]);
        page(&["f(x)=x^2+x", "g(x)=f(f(f(f(x))))", "h(x)=g(g(g(x)))", "h(x)=", "h'(2)="]);
        assert!(makes_sense("2x+1=") && !makes_sense("2x+") && !makes_sense("+=+"));
    }
}

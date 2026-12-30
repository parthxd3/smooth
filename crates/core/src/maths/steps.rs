//! How one gets to an answer, line by line. What has no way that is worth showing has none here.
use super::algebra::{of, raised, Atom, How, Sum, Q};
use super::read::{name, num, two, E};
use super::{calculus, show, Known};

/// More lines than that explain nothing.
const MOST: usize = 9;

/// Lines that follow one another, none of them twice.
#[derive(Default)]
struct Way(Vec<String>);
impl Way {
    fn put(&mut self, s: String, before: &str) {
        if !show::same(self.0.last().map_or(before, |l| l), &s) {
            self.0.push(s);
        }
    }
    /// With the answer at the end, if there is anything in front of it.
    fn end(mut self, answer: &str, equals: bool) -> Vec<String> {
        while self.0.last().is_some_and(|l| show::same(l, answer)) {
            self.0.pop();
        }
        if self.0.is_empty() || self.0.len() > MOST || self.0.iter().any(|l| l.chars().count() > 90) {
            return vec![];
        }
        let sign = if equals && !answer.starts_with('≈') { "= " } else { "" };
        self.0.push(format!("{sign}{answer}"));
        self.0
    }
}

/// An expression as it is written, and how tightly it holds together: 0 with a sign in front, 1 a sum, 2 a product, 4 a power, 5 one thing.
fn say(e: &E, how: How) -> Option<(String, u8)> {
    let within = |e: &E, least: u8| say(e, how).map(|(s, holds)| if holds < least { format!("({s})") } else { s });
    Some(match e {
        E::Num(v) if *v == std::f64::consts::PI => ("π".into(), 5),
        E::Num(v) => {
            let (s, all) = show::decimal(*v, how.comma);
            (all.then_some(s)?, if *v < 0.0 { 0 } else { 5 })
        }
        E::Var(c) => (name(*c), 5),
        E::Neg(a) => (format!("−{}", within(a, 2)?), 0),
        E::Two('+', a, b) => (format!("{} + {}", within(a, 0)?, within(b, 1)?), 1),
        E::Two('-', a, b) => (format!("{} − {}", within(a, 0)?, within(b, 2)?), 1),
        E::Two('*', a, b) => {
            let (l, r) = (within(a, 2)?, within(b, 2)?);
            let close = matches!(**a, E::Num(_)) && r.starts_with(|c: char| c.is_alphabetic() || c == '√');
            (format!("{l}{}{r}", if close { "" } else { "·" }), 2)
        }
        E::Two('/', a, b) => (format!("{}/{}", within(a, 2)?, within(b, 4)?), 2),
        E::Two('^', a, b) => {
            let up = say(b, how)?.0;
            let small = up.chars().all(|c| c.is_ascii_digit() || c == '−');
            (format!("{}{}", within(a, 5)?, if small { raised(&up.replace('−', "-")) } else { format!("^({up})") }), 4)
        }
        E::Fn("sqrt", a) => (format!("√{}", within(a, 5)?), 4),
        E::Fn("!", a) => (format!("{}!", within(a, 5)?), 4),
        E::Fn("%", a) => (format!("{}%", within(a, 5)?), 4),
        E::Fn("abs", a) => (format!("|{}|", within(a, 0)?), 5),
        E::Fn(n @ ("sin" | "cos" | "tan" | "ln" | "exp"), a) => (format!("{n}({})", within(a, 0)?), 5),
        _ => return None,
    })
}
/// A number, or a fraction that is as short as it gets.
fn done(e: &E) -> bool {
    match e {
        E::Num(_) => true,
        E::Neg(a) => matches!(**a, E::Num(_)),
        E::Two('/', a, b) => match (&**a, &**b) {
            (E::Num(a), E::Num(b)) => a.fract() == 0.0 && b.fract() == 0.0 && Q::of(*a).zip(Q::of(*b)).and_then(|(a, b)| a.over(b)).is_some_and(|q| q.d as f64 == *b && q.d > 1),
            _ => false,
        },
        _ => false,
    }
}
/// Everything that can be worked out at once, worked out.
fn shorter(e: &E, how: How) -> Option<E> {
    if done(e) {
        return Some(e.clone());
    }
    let mut all = true;
    let mut point = how.decimal;
    e.each(&mut |a| {
        all &= done(a);
        point |= matches!(a, E::Num(v) if v.fract() != 0.0);
        Some(a.clone())
    })?;
    if !all {
        return e.each(&mut |a| shorter(a, how));
    }
    let Some(q) = of(e, &Known::default()).and_then(Sum::tidy).and_then(|s| s.rational()) else { return Some(e.clone()) };
    let whole = q.d == 1 || point && show::decimal(q.value(), false).1;
    Some(if whole { num(q.value()) } else { two('/', num(q.n as f64), num(q.d as f64)) })
}
/// `2 + 3·4 =`: 2 + 12, and 14.
fn sum(e: &E, line: &str, k: &Known, how: How, answer: &str) -> Option<Vec<String>> {
    let own = say(e, how)?.0;
    // Whatever is not repeated as it was written would only confuse.
    if !show::same(&own, line) {
        return None;
    }
    let mut way = Way::default();
    let mut now = e.clone();
    let mut left = Default::default();
    e.vars(&mut left);
    for x in left {
        now = now.with(x, &num(*k.v.get(&x)?))?;
    }
    way.put(say(&now, how)?.0, line);
    for _ in 0..MOST {
        if done(&now) {
            break;
        }
        let next = shorter(&now, how)?;
        if next == now {
            break;
        }
        way.put(say(&next, how)?.0, line);
        now = next;
    }
    let exact = answer.split(" ≈ ").next().unwrap_or(answer);
    while way.0.last().is_some_and(|l| show::same(l, exact)) {
        way.0.pop();
    }
    Some(way.end(answer, true))
}
/// The parts of a sum.
fn parts(e: &E, minus: bool, out: &mut Vec<E>) {
    match e {
        E::Two(s @ ('+' | '-'), a, b) => {
            parts(a, minus, out);
            parts(b, minus != (*s == '-'), out);
        }
        E::Neg(a) => parts(a, !minus, out),
        e => out.push(if minus { E::Neg(e.clone().into()) } else { e.clone() }),
    }
}
/// `… =`
pub fn asked(e: &E, line: &str, k: &Known, how: How, answer: &str) -> Vec<String> {
    let way = || -> Option<Vec<String>> {
        let mut way = Way::default();
        match e {
            E::Area(x, inside, Some(ends)) => {
                let k = k.without(*x);
                let whole = calculus::whole(&of(inside, &k)?.tidy()?, *x)?;
                way.put(format!("F({}) = {}", name(*x), whole.write(how)), "");
                let at = |e: &E| of(&whole.back().with(*x, e)?, &k)?.tidy().filter(Sum::plain).map(|s| s.write(how));
                let bracket = |s: String| if s.contains([' ', '−']) { format!("({s})") } else { s };
                let (from, to) = (at(&ends.0)?, at(&ends.1)?);
                way.put(format!("F({}) − F({}) = {to} − {}", say(&ends.1, how)?.0, say(&ends.0, how)?.0, bracket(from)), "");
            }
            E::Slope(x, 1, inside) => {
                let k = k.without(*x);
                let steep = |e: &E| calculus::steep(&of(e, &k)?.tidy()?, *x)?.tidy().map(|s| s.write(how));
                let mut all = vec![];
                parts(inside, false, &mut all);
                match (&all[..], &**inside) {
                    ([_], E::Two('*', u, v)) if u.has(*x) && v.has(*x) => {
                        let (a, b) = (say(u, how)?.0, say(v, how)?.0);
                        way.put(format!("u = {a},  u′ = {}", steep(u)?), "");
                        way.put(format!("v = {b},  v′ = {}", steep(v)?), "");
                        way.put("u′·v + u·v′".into(), "");
                    }
                    ([_], _) => return None,
                    _ => {
                        for p in &all {
                            way.put(format!("({})′ = {}", say(p, how)?.0, steep(p)?), "");
                        }
                    }
                }
            }
            _ => return sum(e, line, k, how, answer),
        }
        Some(way.end(answer, true))
    };
    way().unwrap_or_default()
}

/// A number in the middle of others.
fn inner(q: Q, how: How) -> String {
    let s = Sum::q(q).write(how);
    if q.n < 0 || q.d > 1 {
        format!("({s})")
    } else {
        s
    }
}
/// An equation with one unknown.
pub fn equation(l: &E, r: &E, line: &str, x: char, k: &Known, how: How, answer: &str) -> Vec<String> {
    let way = || -> Option<Vec<String>> {
        let k = &k.without(x);
        let mut way = Way::default();
        let (a, b) = (of(l, k)?.tidy()?, of(r, k)?.tidy()?);
        let (above, _) = a.less(&b)?.tidy()?.fraction()?;
        let mut p = above.poly(x)?;
        if a.poly(x).is_some() && b.poly(x).is_some() {
            way.put(format!("{} = {}", a.write(how), b.write(how)), line);
        }
        if p.last()?.n < 0 {
            p.iter_mut().for_each(|q| *q = q.minus());
        }
        let nought = |s: String| format!("{s} = 0");
        let power = |c: Q, n: usize| Sum::from_poly(&(0..=n).map(|i| if i == n { c } else { Q::ZERO }).collect::<Vec<_>>(), x).write(how);
        let whole = Sum::from_poly(&p, x);
        match p[..] {
            [b, a] => way.put(format!("{} = {}", power(a, 1), Sum::q(b.minus()).write(how)), line),
            [c, b, a] if b.n == 0 && c.n != 0 => {
                way.put(format!("{} = {}", power(a, 2), Sum::q(c.minus()).write(how)), line);
                way.put(format!("{} = {}", power(Q::ONE, 2), Sum::q(c.minus().over(a)?).write(how)), line);
            }
            [c, b, a] => {
                way.put(nought(whole.write(how)), line);
                let four = Q::whole(-4).times(a)?.times(c)?;
                let d = b.times(b)?.plus(four)?;
                let root = Sum::q(d).power(Q { n: 1, d: 2 })?.rational();
                match whole.factored(how) {
                    Some(f) if d.n >= 0 && root.is_some() => way.put(nought(f), line),
                    _ => {
                        way.put(format!("D = b² − 4ac = {}² − 4·{}·{} = {}", inner(b, how), inner(a, how), inner(c, how), Sum::q(d).write(how)), "");
                        way.put(format!("x = (−b ± √D)/(2a) = ({} ± √{})/{}", Sum::q(b.minus()).write(how), inner(d, how), inner(a.times(Q::whole(2))?, how)).replace('x', &name(x)), "");
                    }
                }
            }
            [_, _, _, ..] => {
                way.put(nought(whole.write(how)), line);
                way.put(nought(whole.factored(how)?), line);
            }
            _ => return None,
        }
        Some(way.end(answer, false))
    };
    way().unwrap_or_default()
}
/// `a·x + b·y + c`, if it is no more than that.
fn straight(e: (&E, &E), x: [char; 2], k: &Known) -> Option<[Q; 3]> {
    let s = of(e.0, k)?.less(&of(e.1, k)?)?.tidy()?;
    let mut out = [Q::ZERO; 3];
    for (t, c) in &s.0 {
        let at = match &t[..] {
            [] => 2,
            [(Atom::Var(v), Q::ONE)] => x.iter().position(|x| x == v)?,
            _ => return None,
        };
        out[at] = *c;
    }
    Some(out)
}
/// Two equations with two unknowns: one of them put into the other.
pub fn system(eqs: &[(&E, &E)], x: &[char], k: &Known, how: How, answer: &str) -> Vec<String> {
    let way = || -> Option<Vec<String>> {
        let (&[a, b], &[x, y]) = (eqs, x) else { return None };
        let all = [straight(a, [x, y], k)?, straight(b, [x, y], k)?];
        // A letter that stands alone is the easiest to put somewhere else.
        let places = [(0, 0), (0, 1), (1, 0), (1, 1)];
        let one = places.into_iter().find(|(e, v)| all[*e][*v].n.abs() == 1 && all[*e][*v].d == 1);
        let (e, v) = one.or_else(|| places.into_iter().find(|(e, v)| all[*e][*v].n != 0))?;
        let (first, second, names) = (all[e], all[1 - e], [x, y]);
        let (u, w) = (names[v], names[1 - v]);
        let by = Q::ONE.over(first[v])?.minus();
        let line = |c: Q, n: Q| Sum::from_poly(&[n, c], w);
        let (c, n) = (first[1 - v].times(by)?, first[2].times(by)?);
        let put = line(c, n);
        // `10 − y` rather than `−y + 10`.
        let said = if c.n < 0 && n.n > 0 { format!("{} − {}", Sum::q(n).write(how), line(c.minus(), Q::ZERO).write(how)) } else { put.write(how) };
        if second[v].n == 0 || second[1 - v].n == 0 && put.poly(w)?.len() < 2 {
            return None;
        }
        let mut way = Way::default();
        way.put(format!("{} = {said}", name(u)), "");
        let times = match second[v] {
            Q::ONE => String::new(),
            c if c == Q::ONE.minus() => "−".into(),
            c => format!("{}·", Sum::q(c).write(how)),
        };
        let rest = line(second[1 - v], Q::ZERO).write(how);
        let rest = match rest.strip_prefix('−') {
            _ if second[1 - v].n == 0 => String::new(),
            Some(r) => format!(" − {r}"),
            None => format!(" + {rest}"),
        };
        way.put(format!("{times}({said}){rest} = {}", Sum::q(second[2].minus()).write(how)), "");
        let slope = second[1 - v].plus(second[v].times(first[1 - v].times(by)?)?)?;
        let right = second[2].plus(second[v].times(first[2].times(by)?)?)?.minus();
        way.put(format!("{} = {}", line(slope, Q::ZERO).write(how), Sum::q(right).write(how)), "");
        Some(way.end(answer, false))
    };
    way().unwrap_or_default()
}
/// `2x + 3 < 9`: with what has an x in it on one side.
pub fn than(parts: &[E], signs: &[char], line: &str, x: char, k: &Known, how: How, answer: &str) -> Vec<String> {
    let way = || -> Option<Vec<String>> {
        let ([l, r], [sign]) = (parts, signs) else { return None };
        let k = &k.without(x);
        let (a, b) = (of(l, k)?.tidy()?, of(r, k)?.tidy()?);
        let mut way = Way::default();
        way.put(format!("{} {sign} {}", a.write(how), b.write(how)), line);
        let p = a.less(&b)?.tidy()?.poly(x)?;
        match p[..] {
            [c, m] => way.put(format!("{} {sign} {}", Sum::from_poly(&[Q::ZERO, m], x).write(how), Sum::q(c.minus()).write(how)), line),
            [_, _, _, ..] => {
                let s = Sum::from_poly(&p, x);
                way.put(format!("{} {sign} 0", s.write(how)), line);
                way.put(format!("{} {sign} 0", s.factored(how)?), line);
            }
            _ => return None,
        }
        Some(way.end(answer, false))
    };
    way().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use crate::maths::answers;

    /// The steps of the last of these lines.
    fn way(lines: &[&str]) -> Vec<String> {
        let _alone = crate::i18n::alone();
        crate::i18n::set_language("en");
        answers(&lines.iter().map(|l| l.to_string()).collect::<Vec<_>>(), false).pop().unwrap().steps
    }
    /// Every line on the way, asked by itself, has the answer the first one has.
    #[test]
    fn no_step_leads_astray() {
        let _x = crate::i18n::alone();
        crate::i18n::set_language("en");
        let mut seed = 7u64;
        let mut dice = |n: u64| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) % n
        };
        let mut told = [0; 3];
        for n in 0..900 {
            let mut num = || {
                let v = dice(12) + 1;
                match dice(8) {
                    0 => format!("({v}/{})", dice(5) + 2),
                    1 => format!("(-{v})"),
                    2 => format!("{v}.5"),
                    _ => v.to_string(),
                }
            };
            let (a, b, c, d) = (num(), num(), num(), num());
            let (o, q) = (["+", "-", "*", "/"][dice(4) as usize], ["+", "-", "*", "/"][dice(4) as usize]);
            let sign = ["=", "<", ">="][dice(3) as usize];
            let (kind, line) = match n % 9 {
                0 => (0, format!("{a}{o}{b}{q}{c}=")),
                1 => (0, format!("({a}{o}{b}){q}({c}-{d})=")),
                2 => (0, format!("{a}^2{q}{b}-{c}=")),
                3 => (0, format!("{a}-({b}{o}{c}*{d})=")),
                4 => (1, format!("{a}x+{b}={c}-{d}x")),
                5 => (1, format!("{a}x^2+{b}x={c}")),
                6 => (1, format!("({a}x+{b})(x-{c})={d}")),
                7 => (1, format!("{a}/x+{b}={c}")),
                _ => (2, format!("{a}x+{b}{sign}{c}x-{d}").replace("=", if sign == "=" { "<" } else { "=" })),
            };
            let first = answers(std::slice::from_ref(&line), false).remove(0);
            if first.steps.len() < 2 {
                continue;
            }
            told[kind] += 1;
            for step in &first.steps[..first.steps.len() - 1] {
                // What only names something is no equation of its own.
                if step.starts_with("D = ") || step.contains('±') {
                    continue;
                }
                let ask = if kind == 0 { format!("{step}=") } else { step.clone() };
                let got = answers(&[ask], false).remove(0).text;
                assert_eq!(got, first.text, "{line}: {step} in {:?}", first.steps);
            }
        }
        assert!(told.iter().all(|t| *t > 40), "{told:?}");
    }
    #[test]
    fn sums_are_worked_out_one_after_the_other() {
        assert_eq!(way(&["2+3*4="]), ["2 + 12", "= 14"]);
        assert_eq!(way(&["(1+2)^2*4-6/2="]), ["3²·4 − 3", "9·4 − 3", "36 − 3", "= 33"]);
        assert_eq!(way(&["1/2+3/4+1="]), ["5/4 + 1", "9/4", "= 2.25"]);
        assert_eq!(way(&["a=3", "2a+1="]), ["2·3 + 1", "6 + 1", "= 7"]);
        // There is no way from here to there.
        assert!(way(&["1+2="]).is_empty() && way(&["sin(1)="]).is_empty());
    }
    #[test]
    fn equations_are_turned_step_by_step() {
        assert_eq!(way(&["2(x+1)=10"]), ["2x + 2 = 10", "2x = 8", "x = 4"]);
        assert_eq!(way(&["x^2-5x=-6"]), ["x² − 5x + 6 = 0", "(x − 2)(x − 3) = 0", "x = 2; x = 3"]);
        let d = way(&["x^2+3x+1=0"]);
        assert_eq!(d[..2], ["D = b² − 4ac = 3² − 4·1·1 = 5", "x = (−b ± √D)/(2a) = (−3 ± √5)/2"]);
        assert_eq!(way(&["3x^2=12"]), ["x² = 4", "x = ±2"]);
        assert!(way(&["x=4"]).is_empty() && way(&["sin(x)=1/2"]).is_empty());
    }
    #[test]
    fn several_unknowns_are_put_into_each_other() {
        assert_eq!(way(&["x+y=10", "x-y=4"]), ["x = 10 − y", "(10 − y) − y = 4", "−2y = −6", "x = 7; y = 3"]);
    }
    #[test]
    fn slopes_and_areas_say_where_they_come_from() {
        assert_eq!(way(&["d/dx (x^3+2x)="]), ["(x³)′ = 3x²", "(2x)′ = 2", "= 3x² + 2"]);
        assert_eq!(way(&["int(x^2, x=0, 2)="]), ["F(x) = x³/3", "F(2) − F(0) = 8/3 − 0", "= 8/3 ≈ 2.66667"]);
        assert_eq!(way(&["2x+3<9"]), ["2x < 6", "x < 3"]);
    }
}

//! Numbers as people read them: whole, with a few digits, as a fraction, or with a root or π in them.
use super::algebra::{raised, Atom, How, Sum, Q};
use super::read::name;

/// The fraction a number is, if its bottom is small.
fn fraction(v: f64) -> Option<(i64, i64)> {
    (2..=999).find_map(|q| {
        let p = v * q as f64;
        ((p - p.round()).abs() < 1e-9 * p.abs().max(1.0) && p.abs() < 1e9).then_some((p.round() as i64, q))
    })
}
/// What a number must be, if it was only worked out and looks like something with a root or π.
pub fn guess(v: f64) -> Option<Sum> {
    if !v.is_finite() || v.abs() < 1e-9 || v.abs() > 1e6 || Q::near(v).is_some() {
        return None;
    }
    let close = |a: f64, most: i128| Q::near(a).filter(|q| q.d <= most && q.n.abs() <= 2000 && (q.value() - a).abs() < 1e-11 * a.abs().max(1.0));
    let of = |a: Atom, e: Q, q: Q| Sum::atom(a).power(e)?.scaled(q);
    let pi = std::f64::consts::PI;
    if let Some(q) = close(v / pi, 60) {
        return of(Atom::Pi, Q::ONE, q);
    }
    if let Some(q) = close(v * v, 400) {
        let r = Sum::q(q).power(Q { n: 1, d: 2 })?;
        return if v < 0.0 { Some(r.minus()) } else { Some(r) };
    }
    if let Some(q) = close(v / (pi * pi), 90) {
        return of(Atom::Pi, Q::whole(2), q);
    }
    if let Some(q) = close(v / pi.sqrt(), 12) {
        return of(Atom::Pi, Q { n: 1, d: 2 }, q);
    }
    let q = close(v / std::f64::consts::E, 12)?;
    of(Atom::Euler, Q::ONE, q)
}
/// With a real minus.
fn signed(s: String) -> String {
    s.replace('-', "−")
}
/// Six digits that count, and all in front of the point; and whether that is all of it.
pub fn decimal(v: f64, comma: bool) -> (String, bool) {
    let dot = |s: String| signed(if comma { s.replace('.', ",") } else { s });
    if v.is_infinite() {
        return (if v > 0.0 { "∞" } else { "−∞" }.into(), true);
    }
    let v = if v.abs() < 1e-12 { 0.0 } else { v };
    let whole = v.round();
    if v.abs() < 1e15 && (v - whole).abs() <= 1e-9 * v.abs().max(1.0) && (whole != 0.0 || v == 0.0) {
        return (signed(format!("{}", whole as i64)), true);
    }
    if !(1e-4..1e15).contains(&v.abs()) {
        let s = format!("{v:.5e}");
        let (a, b) = s.split_once('e').unwrap_or((&s, "0"));
        return (dot(format!("{} · 10{}", a.trim_end_matches('0').trim_end_matches('.'), raised(b))), true);
    }
    let digits = (5 - v.abs().log10().floor() as i32).clamp(2, 9) as usize;
    let s = format!("{v:.digits$}");
    let s = dot(s.trim_end_matches('0').trim_end_matches('.').to_string());
    let k = 10f64.powi(digits as i32);
    let exact = (v * 1e6 - (v * 1e6).round()).abs() < 1e-9 * (v * 1e6).abs().max(1.0) && (v * k - (v * k).round()).abs() < 1e-7;
    (s, exact)
}
/// The exact form in front, if there is one worth reading. `sum` is what is known exactly.
fn exact(v: f64, sum: Option<&Sum>, how: How) -> Option<String> {
    let own;
    let s = match sum {
        Some(s) if s.rational().is_some() => return fraction(v).map(|(p, q)| signed(format!("{p}/{q}"))),
        Some(s) if s.plain() => s,
        _ => {
            if let Some((p, q)) = fraction(v) {
                return Some(signed(format!("{p}/{q}")));
            }
            own = guess(v)?;
            &own
        }
    };
    let s = signed(s.write(how));
    (s.chars().count() <= 26).then_some(s)
}
/// `5/6 ≈ 0.833333`, `3√2 ≈ 4.24264` or just `12`. Whatever the question says already is left out.
pub fn show(v: f64, sum: Option<&Sum>, how: How, question: &str) -> String {
    if let Some(q) = sum.and_then(Sum::rational).filter(|q| q.d == 1 && q.n.unsigned_abs() >= 1_000_000_000_000_000) {
        // Whole numbers are exact here, however long.
        let s = q.n.to_string();
        if s.len() <= 22 {
            return signed(s);
        }
    }
    let (s, all) = decimal(v, how.comma);
    if all {
        return s;
    }
    match exact(v, sum, how).filter(|e| !same(e, question)) {
        Some(e) => format!("{e} ≈ {s}"),
        None => format!("≈ {s}"),
    }
}
/// Only the number, exactly if that is short: for the ends of `−√2 < x < √2`.
pub fn brief(v: f64, sum: Option<&Sum>, how: How) -> String {
    let (s, all) = decimal(v, how.comma);
    if all {
        s
    } else {
        exact(v, sum, how).unwrap_or(s)
    }
}
/// `x = 2`, or `x ≈ 1.41421`.
pub fn equals(x: char, v: f64, sum: Option<&Sum>, how: How) -> String {
    let (s, x) = (show(v, sum, how, ""), name(x));
    match s.strip_prefix("≈ ") {
        Some(s) => format!("{x} ≈ {s}"),
        None => format!("{x} = {s}"),
    }
}
/// Whether two texts say the same, whatever their brackets and signs for times.
pub fn same(a: &str, b: &str) -> bool {
    let bare = |s: &str| {
        let s = s.to_lowercase().replace("sqrt", "√").replace("cbrt", "∛").replace("pi", "π");
        let digit = |c: char| "⁰¹²³⁴⁵⁶⁷⁸⁹".chars().position(|d| d == c).map(|n| (b'0' + n as u8) as char);
        s.chars()
            .filter(|c| !c.is_whitespace() && !matches!(c, '(' | ')' | '[' | ']' | '*' | '·' | '×' | '^' | '=' | '⋅'))
            .map(|c| match c {
                '−' | '–' | '⁻' => '-',
                '÷' | ':' => '/',
                c => digit(c).unwrap_or(c),
            })
            .collect::<String>()
    };
    bare(a) == bare(b)
}

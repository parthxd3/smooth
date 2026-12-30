//! Somebody's own hand: signs as they write them, learned from what they corrected.
use super::*;
use serde::{Deserialize, Serialize};

/// A sign as somebody wrote it: points in a box whose longer side is `BOX`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Own {
    pub sign: char,
    pub strokes: Vec<Vec<(u8, u8)>>,
}
/// What is kept in a file.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hand {
    pub signs: Vec<Own>,
    /// Lines that were corrected, by their strokes, and what they say.
    pub lines: Vec<(u64, String)>,
}
const BOX: f32 = 200.0;
/// How many ways to write one sign are kept, and how many lines. The oldest go first.
const WAYS: usize = 6;
const LINES: usize = 300;
/// What a sign costs that looks like nothing known.
const STRANGE: f32 = 0.22;
/// A line that fits worse than this on average is remembered as a whole, and teaches no signs.
const SURE: f32 = 0.15;
/// Signs that are as close to each other as that are the same.
const CLOSE: f32 = 0.05;
/// So close to a sign of one's own, everything else is less likely.
const OWN: f32 = 0.03;
/// How much of the difference counts, for a sign of one's own.
const PART: f32 = 0.9;

/// A sign of one's own, ready to be compared.
pub(super) struct Taught {
    pub own: Own,
    pub dots: Dots,
}
fn ready(own: Own) -> Taught {
    let v: Vec<Stroke> = own.strokes.iter().map(|s| s.iter().map(|p| (p.0 as f32 / BOX, p.1 as f32 / BOX)).collect()).collect();
    let dots = even(&v.iter().map(|s| s.as_slice()).collect::<Vec<_>>(), FINE);
    Taught { own, dots }
}
/// As it is drawn: some capitals are only higher.
fn drawn(c: char) -> char {
    if matches!(c, 'C' | 'S' | 'V' | 'W' | 'U' | 'P' | 'Z') {
        c.to_ascii_lowercase()
    } else {
        c
    }
}

/// The signs somebody has to write for this text, one after the other, and whether each can also be missing.
fn wanted(s: &str) -> Vec<(char, bool)> {
    let s = s.replace("sqrt", "√").replace("->", "→").replace("pi", "π");
    let small = |c: char| "⁰¹²³⁴⁵⁶⁷⁸⁹₀₁₂₃₄₅₆₇₈₉".chars().position(|d| d == c).map(|n| (b'0' + (n % 10) as u8) as char);
    s.chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '^' | '_' | '&' | '{' | '}'))
        .map(|c| match c {
            '(' | ')' | '[' | ']' => (if matches!(c, '(' | '[') { '(' } else { ')' }, true),
            '·' | '*' | '×' | '⋅' => ('x', true),
            '−' | '–' | '⁻' => ('-', false),
            '÷' | ':' => ('/', false),
            ',' | ';' => ('.', false),
            'ⁿ' => ('n', false),
            'ˣ' => ('x', false),
            c => (small(c).unwrap_or(c), false),
        })
        .collect()
}

/// Strokes that belong together already, and whether they are an equals sign.
struct Unit<'a> {
    strokes: Vec<&'a Stroke>,
    equal: bool,
}

impl Memory {
    pub fn with(hand: Hand) -> Memory {
        Memory { taught: hand.signs.into_iter().filter(|o| o.strokes.iter().any(|s| s.len() > 1)).map(ready).collect(), said: hand.lines, ..Memory::default() }
    }
    /// What there is to keep.
    pub fn hand(&self) -> Hand {
        Hand { signs: self.taught.iter().map(|t| t.own.clone()).collect(), lines: self.said.clone() }
    }
    /// What somebody said this line says.
    pub(super) fn told(&self, own: &[&Stroke]) -> Option<String> {
        if self.said.is_empty() {
            return None;
        }
        let key = Memory::key(own);
        self.said.iter().find(|l| l.0 == key).map(|l| l.1.clone())
    }
    /// What signs of one's own say about these strokes.
    pub(super) fn own_hand(&self, strokes: &[&[P]], ideas: &mut Ideas) {
        if self.taught.is_empty() {
            return;
        }
        let fine = even(strokes, FINE);
        let mut near: Ideas = vec![];
        for t in &self.taught {
            let d = unlike(&fine, &t.dots) + other_number(t.own.strokes.len(), strokes.len());
            match near.iter_mut().find(|n| n.0 == t.own.sign) {
                Some(n) => n.1 = n.1.min(d),
                None => near.push((t.own.sign, d)),
            }
        }
        let best = near.iter().map(|n| n.1).fold(f32::MAX, f32::min);
        if best < OWN {
            // The closer it is, the more it counts.
            let more = 0.04 * (1.0 - best / OWN);
            ideas.iter_mut().for_each(|i| i.1 += more);
        }
        for (c, d) in near.into_iter().filter(|n| n.1 < 0.1) {
            match ideas.iter_mut().find(|i| i.0 == c) {
                Some(i) => i.1 = i.1.min(d * PART),
                None => ideas.push((c, d * PART)),
            }
        }
        ideas.sort_by(|a, b| a.1.total_cmp(&b.1));
        ideas.truncate(8);
    }
    /// What it costs to take these strokes for that sign, and whether that is something to learn from.
    fn fits(&self, group: &[&Stroke], c: char, tall: f32, base: f32) -> Option<(f32, bool)> {
        let small = |s: &Stroke| high(s) < tall * 0.24 && !level(s);
        let one = if let [a] = group { Some(*a) } else { None };
        let plain = |yes: bool| yes.then_some((0.02, false));
        match c {
            '-' => return plain(one.is_some_and(|a| level(a))),
            '√' => return plain(one.is_some_and(|a| root(a).is_some())),
            '.' | '\'' => return plain(one.is_some_and(|a| high(a) < tall * 0.45)),
            '/' if one.is_some_and(|a| level(a)) => return plain(true),
            '|' => return plain(one.is_some_and(|a| around(a).w < around(a).h * 0.3)),
            '/' | '!' | 'i' | '%' | '°' | '≤' | '≥' | '→' | '(' | ')' => {
                let v = ideas(group, tall, base, self);
                return v.iter().find(|i| i.0 == c || c == '/' && i.0 == '÷').map(|i| (i.1, false));
            }
            _ => {}
        }
        if group.iter().any(|s| small(s)) || one.is_some_and(|a| level(a)) {
            return None;
        }
        let v: Vec<&[P]> = group.iter().map(|s| s.as_slice()).collect();
        let (fine, c) = (even(&v, FINE), drawn(c));
        let all = models().iter().filter(|m| m.c == c).map(|m| unlike(&fine, &m.fine) + other_number(m.strokes, v.len()));
        let own = self.taught.iter().filter(|t| t.own.sign == c).map(|t| unlike(&fine, &t.dots) + other_number(t.own.strokes.len(), v.len()));
        // Several strokes of one sign touch, or nearly do.
        let gap = |i: usize| (0..group.len()).filter(|j| *j != i).map(|j| apart(group[i], group[j])).fold(f32::MAX, f32::min);
        let loose = if group.len() > 1 { (0..group.len()).map(gap).fold(0.0, f32::max) / tall } else { 0.0 };
        Some((all.chain(own).fold(STRANGE, f32::min) + (loose - 0.05).max(0.0) * 0.5, true))
    }
    /// This line says that. Which strokes are which sign is found out by sharing them out for the text that is known now.
    /// Says how many signs were learned.
    pub fn teach(&mut self, strokes: &[Stroke], line: &Line, says: &str) -> usize {
        let own: Vec<&Stroke> = line.strokes.iter().filter_map(|i| strokes.get(*i)).collect();
        let key = Memory::key(&own);
        self.said.retain(|l| l.0 != key);
        self.said.push((key, says.trim().to_string()));
        let over = self.said.len().saturating_sub(LINES);
        self.said.drain(..over);
        let new = self.shared_out(&own, line.tall, says).unwrap_or_default();
        for o in &new {
            let t = ready(o.clone());
            // What was learned wrongly once is forgotten when it is put right.
            self.taught.retain(|old| old.own.sign == o.sign || unlike(&old.dots, &t.dots) > CLOSE);
            self.taught.push(t);
            while self.taught.iter().filter(|t| t.own.sign == o.sign).count() > WAYS {
                let first = self.taught.iter().position(|t| t.own.sign == o.sign).unwrap_or(0);
                self.taught.remove(first);
            }
        }
        // What was thought before may be different now.
        self.own.borrow_mut().clear();
        new.len()
    }
    fn shared_out(&self, own: &[&Stroke], tall: f32, says: &str) -> Option<Vec<Own>> {
        let signs = wanted(says);
        if own.len() > LONG || signs.len() > LONG || signs.is_empty() {
            return None;
        }
        let base = middle(own.iter().map(|s| around(s)).filter(|r| r.h > tall * 0.6 && r.h < tall * 1.3).map(|r| r.bottom()).collect());
        let copies: Vec<Stroke> = own.iter().map(|s| (*s).clone()).collect();
        let equal = pairs(&copies);
        let mut units: Vec<Unit> = vec![];
        for (i, s) in own.iter().enumerate() {
            match equal.iter().find(|(a, b)| *a == i || *b == i) {
                Some((a, b)) if *a.min(b) == i => units.push(Unit { strokes: vec![own[*a], own[*b]], equal: true }),
                Some(_) => {}
                None => units.push(Unit { strokes: vec![s], equal: false }),
            }
        }
        type Step = (f32, usize, usize, bool);
        let (n, m) = (units.len(), signs.len());
        let mut best: Vec<Vec<Option<Step>>> = vec![vec![None; m + 1]; n + 1];
        best[0][0] = Some((0.0, 0, 0, false));
        for j in 1..=m {
            let (c, may) = signs[j - 1];
            for i in 0..=n {
                let mut now: Option<Step> = None;
                let mut offer = |s: Step| {
                    if now.is_none_or(|b| s.0 < b.0) {
                        now = Some(s);
                    }
                };
                if let Some(b) = best[i][j - 1].filter(|_| may) {
                    offer((b.0 + 0.04, i, j - 1, false));
                }
                for k in 1..=MOST.min(i) {
                    let Some(b) = best[i - k][j - 1] else { continue };
                    let these = &units[i - k..i];
                    if c == '=' || these.iter().any(|u| u.equal) {
                        if c == '=' && k == 1 && these[0].equal {
                            offer((b.0, i - 1, j - 1, false));
                        }
                        continue;
                    }
                    let group: Vec<&Stroke> = these.iter().flat_map(|u| u.strokes.iter().copied()).collect();
                    let r = group.iter().map(|g| around(g)).reduce(join)?;
                    if k > 1 && (r.h > tall * 2.3 || r.w > tall * 2.0) {
                        continue;
                    }
                    // Strokes that cross are one sign.
                    let cut = i > k && !units[i - k - 1].equal && crossing(units[i - k - 1].strokes[0], group[0]);
                    if let Some((cost, learn)) = self.fits(&group, c, tall, base) {
                        offer((b.0 + cost + if cut { 0.15 } else { 0.0 }, i - k, j - 1, learn));
                    }
                }
                best[i][j] = now;
            }
        }
        let whole = best[n][m]?.0;
        if whole / m as f32 > SURE {
            return None;
        }
        let (mut i, mut j) = (n, m);
        let mut out = vec![];
        while j > 0 {
            let (_, from, before, learn) = best[i][j]?;
            if learn {
                let group: Vec<&Stroke> = units[from..i].iter().flat_map(|u| u.strokes.iter().copied()).collect();
                out.push(kept(&group, drawn(signs[j - 1].0)));
            }
            (i, j) = (from, before);
        }
        out.reverse();
        Some(out)
    }
}
/// These strokes as they are kept: no more points than it takes.
fn kept(group: &[&Stroke], sign: char) -> Own {
    let r = group.iter().map(|s| around(s)).reduce(join).unwrap_or_default();
    let k = BOX / r.w.max(r.h).max(1e-3);
    let strokes = group
        .iter()
        .map(|s| {
            let every = s.len().div_ceil(40).max(1);
            let mut v: Vec<(u8, u8)> =
                s.iter().enumerate().filter(|(i, _)| i % every == 0 || i + 1 == s.len()).map(|(_, p)| (((p.0 - r.x) * k).round() as u8, ((p.1 - r.y) * k).round() as u8)).collect();
            v.dedup();
            v
        })
        .collect();
    Own { sign, strokes }
}

#[cfg(test)]
mod tests {
    use super::super::sample::write;
    use super::*;

    /// Everything `write` can do, but with the sevens of somebody who writes them like nobody else.
    fn strange(s: &str, seed: u64) -> Vec<Stroke> {
        let mut out = vec![];
        let mut x = 100.0;
        for c in s.chars() {
            let v = if c == '7' {
                let by = seed as f32 * 0.4;
                let own = [(0.0, 20.0), (4.0, 2.0), (12.0, 14.0), (20.0, 2.0), (30.0 + by, 4.0), (22.0, 30.0), (30.0, 44.0), (18.0, 60.0 - by), (6.0, 48.0)];
                vec![soft(&own).iter().map(|p| (x + p.0, 200.0 + p.1)).collect()]
            } else {
                write(&c.to_string(), (x, 200.0), 60.0, 0.02, seed * 31 + c as u64)
            };
            x = v.iter().map(|s| around(s).right()).fold(x, f32::max) + 14.0;
            out.extend(v);
        }
        out
    }
    fn says(v: &[Stroke], know: &Memory) -> Option<String> {
        recall(v, lines(v).first()?, None, know)
    }
    #[test]
    fn a_correction_teaches_a_sign() {
        let first = strange("7+12=", 1);
        let mut know = Memory::default();
        assert_ne!(says(&first, &know).as_deref(), Some("7+12="));
        assert_eq!(know.teach(&first, &lines(&first)[0], "7 + 12 ="), 4);
        assert_eq!(says(&first, &know).as_deref(), Some("7 + 12 ="));
        // Others with the same sign are read now, also after everything was put away and opened again.
        let text = serde_json::to_string(&know.hand()).unwrap();
        let know = Memory::with(serde_json::from_str(&text).unwrap());
        for (n, s) in ["7+5=", "87-3=", "2+77=", "17+4="].iter().enumerate() {
            assert_eq!(says(&strange(s, n as u64 + 2), &know).as_deref(), Some(*s));
        }
        // Nothing else has become a seven.
        for (n, s) in ["1+2=", "94-35=", "60+18="].iter().enumerate() {
            assert_eq!(says(&strange(s, n as u64 + 2), &know).as_deref(), Some(*s));
        }
    }
    #[test]
    fn what_was_learned_wrongly_can_be_put_right() {
        let v = strange("7+12=", 1);
        let mut know = Memory::default();
        know.teach(&v, &lines(&v)[0], "9+12=");
        assert!(know.taught.iter().any(|t| t.own.sign == '9'));
        know.teach(&v, &lines(&v)[0], "7+12=");
        assert!(!know.taught.iter().any(|t| t.own.sign == '9') && know.hand().lines.len() == 1);
    }
    #[test]
    fn a_text_that_cannot_be_right_teaches_nothing() {
        let v = strange("3+12=", 1);
        let mut know = Memory::default();
        assert_eq!(know.teach(&v, &lines(&v)[0], "2x^2+17x-4=0"), 0);
        assert_eq!(know.hand().signs, []);
    }
    #[test]
    fn fractions_and_powers_teach_too() {
        let v = write("(1)/(2)+x^(2)=", (100.0, 200.0), 60.0, 0.02, 9);
        let mut know = Memory::default();
        assert!(know.teach(&v, &lines(&v)[0], "1/2+x²=") >= 4);
        for _ in 0..20 {
            know.teach(&v, &lines(&v)[0], "1/2+x²=");
        }
        assert!(know.hand().signs.iter().filter(|o| o.sign == '2').count() <= WAYS);
    }
}

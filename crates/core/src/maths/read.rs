//! From a line of text to what it means.
use super::{calculus, Known};
use std::collections::BTreeSet;

/// The longest line that is looked at, and how deep brackets can lie in each other.
const LONG: usize = 400;
const DEEP: u32 = 48;
/// Letters that stand for functions when a line says so: `f(x) = x²`.
const FUNCTIONS: &str = "fghFGHP";
/// The equals sign in `k=1` under a sum, which says something else than the one of an equation.
const FROM: char = '≔';

#[derive(Clone, Debug, PartialEq)]
pub enum E {
    Num(f64),
    Var(char),
    Neg(Box<E>),
    /// `+ - * / ^`, and `m` for what is left of a division.
    Two(char, Box<E>, Box<E>),
    Fn(&'static str, Box<E>),
    /// Functions of several things.
    Of(&'static str, Vec<E>),
    /// How steep something is: by which letter, and how many times over.
    Slope(char, u32, Box<E>),
    /// `f'(2)`: which one, how many strokes, and of what.
    Call(char, u32, Box<E>),
    /// The area below something, perhaps from one place to another.
    Area(char, Box<E>, Option<Box<(E, E)>>),
    /// All of something added up or multiplied (`*`): the letter, from, to, and what.
    Row(char, char, Box<(E, E, E)>),
    /// Where something goes when a letter goes somewhere: from the left (-1), the right (1) or both.
    Goes(char, i8, Box<(E, E)>),
}
pub fn num(v: f64) -> E {
    E::Num(v)
}
pub fn two(op: char, a: E, b: E) -> E {
    E::Two(op, a.into(), b.into())
}

/// How they are written, and what they are here. Longer names first.
const NAMES: [(&str, &str); 41] = [
    ("arcsin", "asin"),
    ("arccos", "acos"),
    ("arctan", "atan"),
    ("arsinh", "asinh"),
    ("arcosh", "acosh"),
    ("artanh", "atanh"),
    ("median", "median"),
    ("asinh", "asinh"),
    ("acosh", "acosh"),
    ("atanh", "atanh"),
    ("floor", "floor"),
    ("round", "round"),
    ("asin", "asin"),
    ("acos", "acos"),
    ("atan", "atan"),
    ("sinh", "sinh"),
    ("cosh", "cosh"),
    ("tanh", "tanh"),
    ("sqrt", "sqrt"),
    ("cbrt", "cbrt"),
    ("ceil", "ceil"),
    ("root", "root"),
    ("mean", "mean"),
    ("sin", "sin"),
    ("cos", "cos"),
    ("tan", "tan"),
    ("cot", "cot"),
    ("sec", "sec"),
    ("csc", "csc"),
    ("log", "log"),
    ("abs", "abs"),
    ("exp", "exp"),
    ("min", "min"),
    ("max", "max"),
    ("gcd", "gcd"),
    ("lcm", "lcm"),
    ("ncr", "ncr"),
    ("npr", "npr"),
    ("det", "det"),
    ("ln", "ln"),
    ("pi", "pi"),
];
/// Those that need brackets, as `max` could be three letters. They may have several things in them.
fn wants_brackets(n: &str) -> bool {
    matches!(n, "median" | "mean" | "floor" | "round" | "ceil" | "root" | "min" | "max" | "gcd" | "lcm" | "ncr" | "npr" | "det")
}
fn takes_many(n: &str) -> bool {
    wants_brackets(n) && !matches!(n, "floor" | "round" | "ceil")
}

/// Letters that can stand for a number. A letter with an index, like `x₁`, is one sign of its own here.
pub fn is_letter(c: char) -> bool {
    c.is_ascii_alphabetic() || ('α'..='ω').contains(&c) && c != 'π' || matches!(c, 'Δ' | 'Ω' | 'Φ' | 'Λ') || c as u32 >= INDEXED
}
const INDEXED: u32 = 0xF0000;
/// The one sign for a letter with this behind and below it: a number to 99, or a letter.
fn indexed(c: char, index: &str) -> Option<char> {
    let n = match index.parse::<u32>() {
        Ok(n) if n < 100 && index.len() < 3 => n,
        Ok(_) => return None,
        Err(_) => {
            let mut all = index.chars();
            let (l, None) = (all.next()?, all.next()) else { return None };
            100 + "abcdefghijklmnoprstuvwxyz".find(l)? as u32
        }
    };
    char::from_u32(INDEXED + c as u32 * 128 + n).filter(|_| (c as u32) < 0x400)
}
/// A letter as people read it.
pub fn name(c: char) -> String {
    let Some(n) = (c as u32).checked_sub(INDEXED) else { return c.into() };
    let own = char::from_u32(n / 128).unwrap_or('?');
    match n % 128 {
        i @ 0..=99 => format!("{own}{}", i.to_string().chars().map(|d| char::from_u32('₀' as u32 + d as u32 - '0' as u32).unwrap_or(d)).collect::<String>()),
        i => format!("{own}_{}", "abcdefghijklmnoprstuvwxyz".as_bytes().get(i as usize - 100).map_or('?', |b| *b as char)),
    }
}

/// The signs people write, as the ones that are read here.
fn plain(s: &str, comma: bool) -> String {
    let mut s = s.replace(" of ", "*").replace(" choose ", "C").replace("sum_", "Σ_").replace("prod_", "Π_").replace("int_", "∫_");
    // `20 % von 50`, as it is said elsewhere.
    for of in ["von", "de", "di", "z", "ze", "от", "из", "của", "の", "的"] {
        for p in ["% ", "%"] {
            s = s.replace(&format!("{p}{of} "), "%*").replace(&format!("{p}{of}1"), "%*1");
        }
    }
    let s = s.replace("->", "→").replace("<=", "≤").replace(">=", "≥").replace("..", ";");
    let s = if comma { s } else { crate::calc::ungroup(&s) };
    let c: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len() + 8);
    // For every open bracket, whether commas in it lie between several things.
    let mut open: Vec<bool> = vec![];
    let digit = |i: usize| c.get(i).is_some_and(char::is_ascii_digit);
    let mut i = 0;
    while i < c.len() {
        let d = c[i];
        i += 1;
        const SMALL: &str = "⁰¹²³⁴⁵⁶⁷⁸⁹";
        const LOW: &str = "₀₁₂₃₄₅₆₇₈₉";
        let high = |d: char| match d {
            '⁻' => Some('-'),
            'ⁿ' => Some('n'),
            'ˣ' => Some('x'),
            d => SMALL.chars().position(|s| s == d).map(|n| (b'0' + n as u8) as char),
        };
        let low = |d: char| LOW.chars().position(|s| s == d).map(|n| (b'0' + n as u8) as char);
        if let Some(h) = high(d) {
            out += "^(";
            out.push(h);
            while let Some(h) = c.get(i).and_then(|d| high(*d)) {
                out.push(h);
                i += 1;
            }
            out.push(')');
            continue;
        }
        if let Some(l) = low(d) {
            out += "_(";
            out.push(l);
            while let Some(l) = c.get(i).and_then(|d| low(*d)) {
                out.push(l);
                i += 1;
            }
            out.push(')');
            continue;
        }
        match d {
            '×' | '·' | '⋅' | '∙' | '∗' => out.push('*'),
            '÷' | ':' => out.push('/'),
            '−' | '–' => out.push('-'),
            '’' | '′' => out.push('\''),
            '″' => out += "''",
            '≦' => out.push('≤'),
            '≧' => out.push('≥'),
            '∑' => out.push('Σ'),
            '∏' => out.push('Π'),
            '²' => out += "^2",
            '³' => out += "^3",
            '√' => out += "sqrt",
            '∛' => out += "cbrt",
            ',' if open.last() == Some(&true) && (!comma || c.get(i) == Some(&' ')) => out.push(';'),
            ',' => out.push('.'),
            '(' | '[' | '{' => {
                let before = out.to_ascii_lowercase();
                let several = NAMES.iter().any(|n| takes_many(n.1) && before.ends_with(n.0)) || ["sum", "prod", "int", "Σ", "Π"].iter().any(|n| out.ends_with(n));
                open.push(several || open.last() == Some(&true) && before.ends_with(';'));
                out.push('(');
            }
            ')' | ']' | '}' => {
                open.pop();
                out.push(')');
            }
            '=' if !open.is_empty() => out.push(FROM),
            '?' => {}
            // `10 000` is one number, `1 1/2` is one and a half, and anything else is a slip.
            ' ' if i > 1 && digit(i - 2) && digit(i) => {
                let from = (0..i - 1).rev().find(|k| !digit(*k)).map_or(0, |k| k + 1);
                let before = c[..from].iter().rev().find(|c| **c != '-');
                if matches!(before, Some('^' | '_' | '→')) {
                    // `∫_0^1 1/x dx`: the end of the one, and then another.
                    out.push(' ');
                    continue;
                }
                let to = (i..c.len()).find(|k| !digit(*k)).unwrap_or(c.len());
                let below = c.get(to) == Some(&'/') && digit(to + 1);
                match (i - 1 - from, to - i) {
                    _ if below => out.push('&'),
                    (1..=3, 3) => {}
                    _ => out.push(' '),
                }
            }
            d if d.is_whitespace() => {}
            d => out.push(d),
        }
    }
    // `Σ_k=1^5`, without brackets.
    for sign in ["Σ_", "Π_"] {
        let mut from = 0;
        while let Some(at) = out[from..].find(sign).map(|a| a + from + sign.len()) {
            from = at;
            let mut next = out[at..].char_indices();
            if let (Some((_, l)), Some((e, '='))) = (next.next(), next.next()) {
                if is_letter(l) {
                    out.replace_range(at + e..at + e + 1, &FROM.to_string());
                }
            }
        }
    }
    out
}

struct P<'a> {
    c: Vec<char>,
    i: usize,
    depth: u32,
    /// Between the two lines of `|x|`.
    bars: bool,
    /// The letters that are functions on this page.
    own: &'a str,
}
impl P<'_> {
    fn peek(&self) -> Option<char> {
        self.c.get(self.i).copied()
    }
    fn eat(&mut self, c: char) -> bool {
        let ok = self.peek() == Some(c);
        self.i += ok as usize;
        ok
    }
    fn says(&self, at: usize, s: &str) -> bool {
        s.chars().enumerate().all(|(k, c)| self.c.get(at + k).is_some_and(|r| r.eq_ignore_ascii_case(&c)))
    }
    /// The function that starts here, and how long its name is.
    fn name(&self) -> Option<(&'static str, usize)> {
        let (s, n) = NAMES.into_iter().find(|n| self.says(self.i, n.0))?;
        (!wants_brackets(n) || self.c.get(self.i + s.len()) == Some(&'(')).then_some((n, s.len()))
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
            let next = self.product()?;
            let share = |e: &E| matches!(e, E::Fn("%", _));
            v = if share(&next) && !share(&v) {
                // `80 + 15 %` are fifteen percent more.
                two('*', v, two(c, num(1.0), next))
            } else {
                two(c, v, next)
            };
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
                _ if self.says(self.i, "mod") => {
                    self.i += 3;
                    'm'
                }
                // Side by side is times.
                _ if self.begins() => '*',
                _ => return Some(v),
            };
            v = two(c, v, self.signed()?);
        }
    }
    /// Whether something starts here that can stand behind a factor without a sign.
    fn begins(&self) -> bool {
        // Two numbers in a row are a slip of the pen.
        let after_digit = self.i > 0 && matches!(self.c[self.i - 1], '0'..='9' | '.');
        self.peek().is_some_and(|c| matches!(c, '(' | 'π' | '∫' | 'Σ' | 'Π') || c == '|' && !self.bars || is_letter(c) || c.is_ascii_digit() && !after_digit)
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
                Some('%') => E::Fn("%", v.into()),
                Some('°') => two('*', v, num(std::f64::consts::PI / 180.0)),
                // `5C2`: how many ways there are to choose two of five.
                Some(c @ ('C' | 'P')) if matches!(v, E::Num(_)) && self.c.get(self.i + 1).is_some_and(char::is_ascii_digit) => {
                    self.i += 1;
                    v = E::Of(if c == 'C' { "ncr" } else { "npr" }, vec![v, self.atom()?]);
                    continue;
                }
                _ => break,
            };
            self.i += 1;
        }
        if self.eat('^') {
            self.deeper()?;
            v = two('^', v, self.signed()?);
            self.depth -= 1;
        }
        Some(v)
    }
    /// All that is in brackets, one behind the other.
    fn list(&mut self) -> Option<Vec<E>> {
        let mut all = vec![];
        if !self.eat('(') {
            return None;
        }
        loop {
            all.push(self.sum()?);
            if !self.eat(';') {
                return self.eat(')').then_some(all);
            }
        }
    }
    /// `(k²; k; 1; 5)` or `(k²; k=1; 5)`: what, the letter, and from where to where.
    fn range(&mut self) -> Option<(E, char, E, E)> {
        let start = self.i;
        let all = |p: &mut Self| {
            p.eat('(').then_some(())?;
            let of = p.sum()?;
            p.eat(';').then_some(())?;
            let x = p.peek().filter(|c| is_letter(*c))?;
            p.i += 1;
            (p.eat(FROM) || p.eat(';')).then_some(())?;
            let from = p.sum()?;
            p.eat(';').then_some(())?;
            let to = p.sum()?;
            (p.eat(')') && of.has(x)).then_some((of, x, from, to))
        };
        let depth = self.depth;
        let found = all(self);
        if found.is_none() {
            (self.i, self.depth) = (start, depth);
        }
        found
    }
    /// `d/dx`, or `(d)/(dx)` as a fraction is written by hand: the letter, how often, and where it ends.
    fn slope(&self) -> Option<(char, u32, usize)> {
        let mut i = self.i;
        let c = |i: usize| self.c.get(i).copied().unwrap_or(' ');
        let eat = |i: &mut usize, s: char| {
            let ok = c(*i) == s;
            *i += ok as usize;
            ok
        };
        let often = |i: &mut usize| {
            if !eat(i, '^') {
                return 1;
            }
            let open = eat(i, '(');
            let n = c(*i).to_digit(10).unwrap_or(0);
            *i += 1;
            if open && !eat(i, ')') {
                return 0;
            }
            n
        };
        let open = eat(&mut i, '(');
        let n = eat(&mut i, 'd').then(|| often(&mut i))?;
        if open && !eat(&mut i, ')') || !eat(&mut i, '/') {
            return None;
        }
        let open = eat(&mut i, '(');
        if !eat(&mut i, 'd') {
            return None;
        }
        let x = c(i);
        i += 1;
        let m = often(&mut i);
        (is_letter(x) && (!open || eat(&mut i, ')')) && n == m && (1..=4).contains(&n)).then_some((x, n, i))
    }
    /// The part from here to there, read on its own.
    fn part(&mut self, c: Vec<char>) -> Option<E> {
        if c.is_empty() {
            return Some(num(1.0));
        }
        let mut p = P { c, i: 0, depth: self.depth + 1, bars: false, own: self.own };
        (p.depth <= DEEP).then_some(())?;
        let e = p.sum()?;
        (p.i == p.c.len()).then_some(e)
    }
    /// Behind `∫`: the limits if there are any, what, and `dx`.
    fn area(&mut self) -> Option<E> {
        let mut ends = [None, None];
        for _ in 0..2 {
            match self.peek() {
                Some('_') if ends[0].is_none() => {
                    self.i += 1;
                    ends[0] = Some(self.end()?);
                }
                Some('^') if ends[1].is_none() => {
                    self.i += 1;
                    ends[1] = Some(self.end()?);
                }
                _ => {}
            }
        }
        let mut deep = 0;
        let mut found = None;
        for k in self.i..self.c.len() {
            match self.c[k] {
                '(' => deep += 1,
                ')' => deep -= 1,
                'd' if deep <= 1 && self.c.get(k + 1).is_some_and(|c| is_letter(*c)) => {
                    let after = self.c.get(k + 2).copied();
                    if deep == 0 && after.is_none_or(|c| matches!(c, '+' | '-' | ')' | '*' | '/' | ';' | '<' | '>')) {
                        found = Some((k, k + 2, self.c[self.i..k].to_vec()));
                    } else if deep == 1 && after == Some(')') && self.c.get(k + 3) == Some(&'/') && self.c.get(k + 4) == Some(&'(') {
                        // `(dx)/(x)`: over the bar.
                        let end = (k + 4..self.c.len()).scan(0, |d, i| {
                            *d += (self.c[i] == '(') as i32 - (self.c[i] == ')') as i32;
                            Some((i, *d))
                        });
                        let end = end.into_iter().find(|e| e.1 == 0)?.0;
                        let mut c = self.c[self.i..k].to_vec();
                        if c.last() == Some(&'(') {
                            c.push('1');
                        }
                        c.extend(&self.c[k + 2..=end]);
                        found = Some((k, end + 1, c));
                    }
                    if found.is_some() {
                        break;
                    }
                }
                _ => {}
            }
            if deep < 0 {
                break;
            }
        }
        let (at, end, inside) = found?;
        let x = self.c[at + 1];
        let of = self.part(inside)?;
        self.i = end;
        match ends {
            [None, None] => Some(E::Area(x, of.into(), None)),
            [Some(a), Some(b)] => Some(E::Area(x, of.into(), Some(Box::new((a, b))))),
            _ => None,
        }
    }
    /// One end of something: `0`, `-1`, `∞` or anything in brackets.
    fn end(&mut self) -> Option<E> {
        let neg = self.eat('-');
        let v = self.atom()?;
        self.eat(' ');
        Some(if neg { E::Neg(v.into()) } else { v })
    }
    /// `k=1`, and what comes behind it.
    fn start(&mut self) -> Option<(char, E)> {
        let k = self.peek().filter(|c| is_letter(*c))?;
        self.i += 1;
        self.eat(FROM).then_some(())?;
        Some((k, self.sum()?))
    }
    /// Behind `Σ` or `Π`.
    fn row(&mut self, op: char) -> Option<E> {
        self.eat('_');
        if self.eat('(') {
            let (k, from) = self.start()?;
            if self.eat(';') {
                // `sum(k=1; 5; k²)`
                let to = self.sum()?;
                let of = self.eat(';').then(|| self.sum())??;
                return self.eat(')').then(|| E::Row(op, k, Box::new((from, to, of))));
            }
            self.eat(')').then_some(())?;
            self.eat('^').then_some(())?;
            let to = self.end()?;
            return Some(E::Row(op, k, Box::new((from, to, self.product()?))));
        }
        let k = self.peek().filter(|c| is_letter(*c))?;
        self.i += 1;
        self.eat(FROM).then_some(())?;
        let from = self.end()?;
        self.eat('^').then_some(())?;
        let to = self.end()?;
        Some(E::Row(op, k, Box::new((from, to, self.product()?))))
    }
    /// Behind `lim`.
    fn goes(&mut self) -> Option<E> {
        self.eat('_');
        let open = self.eat('(');
        let x = self.peek().filter(|c| is_letter(*c))?;
        self.i += 1;
        self.eat('→').then_some(())?;
        let to = self.end()?;
        let side = match self.peek() {
            Some(s @ ('+' | '-')) if open && self.c.get(self.i + 1) == Some(&')') => {
                self.i += 1;
                if s == '+' {
                    1
                } else {
                    -1
                }
            }
            _ => 0,
        };
        if open && !self.eat(')') {
            return None;
        }
        // What does not change with it does no harm in there.
        Some(E::Goes(x, side, Box::new((to, self.sum()?))))
    }
    fn atom(&mut self) -> Option<E> {
        if let Some((x, n, end)) = self.slope() {
            self.i = end;
            self.deeper()?;
            let of = self.sum()?;
            self.depth -= 1;
            return Some(E::Slope(x, n, of.into()));
        }
        if self.eat('(') {
            let bars = std::mem::take(&mut self.bars);
            let v = self.sum()?;
            self.bars = bars;
            self.eat(')').then_some(())?;
            // `(x³)'`: how it changes, if there is no doubt with what.
            let strokes = self.c[self.i..].iter().take_while(|c| **c == '\'').count() as u32;
            if strokes == 0 {
                return Some(v);
            }
            self.i += strokes as usize;
            let mut x = BTreeSet::new();
            v.vars(&mut x);
            let x = if x.len() == 1 { x.first().copied() } else { x.contains(&'x').then_some('x') };
            return x.filter(|_| strokes <= 4).map(|x| E::Slope(x, strokes, v.into()));
        }
        if !self.bars && self.eat('|') {
            self.bars = true;
            let v = self.sum()?;
            self.bars = false;
            return self.eat('|').then(|| E::Fn("abs", v.into()));
        }
        let s = self.i;
        while self.peek().is_some_and(|c| c.is_ascii_digit() || c == '.') {
            self.i += 1;
        }
        if self.i > s {
            let v: f64 = self.c[s..self.i].iter().collect::<String>().parse().ok()?;
            if self.eat('&') {
                // One and a half.
                let over = self.atom()?;
                self.eat('/').then_some(())?;
                return Some(two('+', num(v), two('/', over, self.atom()?)));
            }
            return Some(num(v));
        }
        for (sign, v) in [('π', std::f64::consts::PI), ('∞', f64::INFINITY)] {
            if self.eat(sign) {
                return Some(num(v));
            }
        }
        for (sign, word) in [('∫', "int("), ('Σ', "sum("), ('Π', "prod(")] {
            let typed = self.says(self.i, word);
            if typed && sign == '∫' {
                self.i += word.len() - 1;
                self.deeper()?;
                if let Some((of, x, a, b)) = self.range() {
                    self.depth -= 1;
                    return Some(E::Area(x, of.into(), Some(Box::new((a, b)))));
                }
                let mut all = self.list()?;
                self.depth -= 1;
                let first = all.remove(0);
                return match (all.pop(), all.pop(), all.pop()) {
                    (Some(E::Var(x)), None, _) => Some(E::Area(x, first.into(), None)),
                    (Some(b), Some(a), Some(E::Var(x))) => Some(E::Area(x, first.into(), Some(Box::new((a, b))))),
                    (Some(b), Some(a), None) => {
                        let mut v = BTreeSet::new();
                        first.vars(&mut v);
                        Some(E::Area(*v.first().unwrap_or(&'x'), first.into(), Some(Box::new((a, b)))))
                    }
                    _ => None,
                };
            }
            if typed && self.c.get(self.i + word.len() + 1) != Some(&FROM) {
                // Just some numbers.
                self.i += word.len() - 1;
                let op = if sign == 'Σ' { '+' } else { '*' };
                if let Some((of, x, a, b)) = self.range() {
                    return Some(E::Row(op, x, Box::new((a, b, of))));
                }
                let all = self.list()?;
                return all.into_iter().reduce(|a, b| two(op, a, b));
            }
            if typed || self.peek() == Some(sign) {
                self.i += if typed { word.len() - 1 } else { 1 };
                self.deeper()?;
                let v = match sign {
                    '∫' => self.area()?,
                    'Σ' => self.row('+')?,
                    _ => self.row('*')?,
                };
                self.depth -= 1;
                return Some(v);
            }
        }
        if self.says(self.i, "lim") {
            self.i += 3;
            self.deeper()?;
            let v = self.goes()?;
            self.depth -= 1;
            return Some(v);
        }
        if let Some((n, long)) = self.name() {
            self.i += long;
            if n == "pi" {
                return Some(num(std::f64::consts::PI));
            }
            self.deeper()?;
            let v = self.function(n)?;
            self.depth -= 1;
            return Some(v);
        }
        let c = self.peek().filter(|c| is_letter(*c))?;
        self.i += 1;
        if self.eat('_') {
            let open = self.eat('(');
            let s = self.i;
            while self.peek().is_some_and(|c| c.is_ascii_digit()) {
                self.i += 1;
            }
            if self.i == s {
                self.i += 1;
            }
            let index: String = self.c.get(s..self.i)?.iter().collect();
            if open && !self.eat(')') {
                return None;
            }
            return indexed(c, &index).map(E::Var);
        }
        let strokes = self.c[self.i..].iter().take_while(|c| **c == '\'').count();
        if FUNCTIONS.contains(c) && strokes > 0 || self.own.contains(c) && self.peek() == Some('(') {
            self.i += strokes;
            self.deeper()?;
            let of = self.list()?;
            self.depth -= 1;
            return (of.len() == 1 && strokes <= 4).then(|| E::Call(c, strokes as u32, of.into_iter().next().unwrap_or(num(0.0)).into()));
        }
        Some(if c == 'e' { num(std::f64::consts::E) } else { E::Var(c) })
    }
    /// What a function is of.
    fn function(&mut self, n: &'static str) -> Option<E> {
        if takes_many(n) {
            let all = self.list()?;
            if n == "det" {
                return det(&all);
            }
            let right = match n {
                "root" | "ncr" | "npr" => all.len() == 2,
                _ => !all.is_empty(),
            };
            return right.then_some(E::Of(n, all));
        }
        // `log₂8`, and `log2(8)`.
        let mut base = None;
        if n == "log" {
            if self.eat('_') {
                base = Some(self.atom()?);
            } else {
                for b in ["2", "10"] {
                    if self.says(self.i, b) && self.c.get(self.i + b.len()) == Some(&'(') {
                        self.i += b.len();
                        base = b.parse().ok().map(num);
                        break;
                    }
                }
            }
        }
        // `sin²x`, and `sin 2x` without brackets.
        let raised = if self.eat('^') { Some(self.signed()?) } else { None };
        // In brackets there is all of it: `sin(x)²` is the square of the sine.
        let closed = matches!(self.peek(), Some('(' | '|'));
        let mut of = if closed { self.atom()? } else { self.power()? };
        if closed && self.eat('°') {
            of = two('*', of, num(std::f64::consts::PI / 180.0));
        }
        while !closed && self.begins() && self.name().is_none_or(|n| n.0 == "pi") {
            of = two('*', of, self.power()?);
        }
        // `sin⁻¹` is the way back.
        let back = ["sin", "cos", "tan", "sinh", "cosh", "tanh"].iter().position(|s| *s == n).map(|i| ["asin", "acos", "atan", "asinh", "acosh", "atanh"][i]);
        if let (Some(b), Some(E::Neg(one))) = (back, &raised) {
            if **one == num(1.0) {
                return Some(E::Fn(b, of.into()));
            }
        }
        let v = match base {
            Some(b) => E::Of("log", vec![b, of]),
            None => E::Fn(n, of.into()),
        };
        Some(match raised {
            Some(r) => two('^', v, r),
            None => v,
        })
    }
}
/// The determinant of a square of two, three or four rows, one behind the other.
fn det(all: &[E]) -> Option<E> {
    let n = (2..=4).find(|n| n * n == all.len())?;
    if n == 2 {
        return Some(two('-', two('*', all[0].clone(), all[3].clone()), two('*', all[1].clone(), all[2].clone())));
    }
    let mut out = num(0.0);
    for k in 0..n {
        let rest: Vec<E> = (n..n * n).filter(|i| i % n != k).map(|i| all[i].clone()).collect();
        out = two(if k % 2 == 0 { '+' } else { '-' }, out, two('*', all[k].clone(), det(&rest)?));
    }
    Some(out)
}
fn parse(s: &str, own: &str) -> Option<E> {
    let mut p = P { c: s.chars().collect(), i: 0, depth: 0, bars: false, own };
    let e = p.sum()?;
    (p.i == p.c.len()).then_some(e)
}

/// A line that says something.
#[derive(Clone, Debug)]
pub enum Said {
    /// `1+2=`, and whether a function or a slope in it was written out.
    Asks(E, bool),
    /// Both sides are there.
    Is(E, E),
    /// `1 < x ≤ 5`: what, and the signs between.
    Than(Vec<E>, Vec<char>),
    /// `f(x) = x²`
    Means(char, char, E),
}
const SIGNS: [char; 5] = ['<', '>', '≤', '≥', '≠'];

/// `f(x)=…`: which letters, and what is behind it.
fn means(s: &str) -> Option<(char, char, &str)> {
    let mut c = s.chars();
    let (f, '(', x, ')', '=') = (c.next()?, c.next()?, c.next()?, c.next()?, c.next()?) else { return None };
    (FUNCTIONS.contains(f) && is_letter(x) && x != 'e' && !c.as_str().is_empty() && !c.as_str().contains('=')).then_some((f, x, c.as_str()))
}
/// `own`: the letters that are functions on this page.
fn said(line: &str, comma: bool, own: &str) -> Option<Said> {
    // Between two digits a space may be anything, so words of numbers are left alone.
    if line.chars().count() > LONG {
        return None;
    }
    let s = plain(line, comma);
    if s.contains(SIGNS) {
        let parts: Vec<&str> = s.split(SIGNS).collect();
        let signs: Vec<char> = s.chars().filter(|c| SIGNS.contains(c)).collect();
        return (parts.len() <= 3 && !s.contains('=')).then(|| Some(Said::Than(parts.into_iter().map(|p| parse(p, own)).collect::<Option<_>>()?, signs)))?;
    }
    if let Some((f, x, of)) = means(&s) {
        let of = parse(of, own)?;
        let mut v = BTreeSet::new();
        of.vars(&mut v);
        // With the function known already, `f(x) = 3` is a question about it.
        if !own.contains(f) || v.contains(&x) {
            return Some(Said::Means(f, x, of));
        }
    }
    let parts: Vec<&str> = s.split('=').collect();
    match parts[..] {
        [l, ""] => Some(Said::Asks(parse(l, own)?, false)),
        // `1+2=3+4=`: the end of it counts.
        [l, m, ""] => {
            parse(l, own)?;
            Some(Said::Asks(parse(m, own)?, false))
        }
        [l, r] => Some(Said::Is(parse(l, own)?, parse(r, own)?)),
        _ => None,
    }
}
/// Whether a line can be understood at all.
pub fn makes_sense(line: &str) -> bool {
    said(line, true, "").is_some()
}
/// `d/dx x³ =`, before it is worked out.
pub fn slope(line: &str, comma: bool) -> Option<E> {
    match said(line, comma, "")? {
        Said::Asks(e @ E::Slope(..), _) => Some(e),
        _ => None,
    }
}
/// What the lines of a page say, with every function in them written out.
pub fn page(lines: &[String], comma: bool) -> Vec<Option<Said>> {
    let mut own = String::new();
    for l in lines.iter().filter(|l| l.chars().count() <= LONG) {
        if let Some((f, x, of)) = means(&plain(l, comma)) {
            let mut v = BTreeSet::new();
            if let Some(e) = parse(of, "") {
                e.vars(&mut v);
            }
            if v.contains(&x) && !own.contains(f) {
                own.push(f);
            }
        }
    }
    let all: Vec<Option<Said>> = lines.iter().map(|l| said(l, comma, &own)).collect();
    let mut known: Vec<(char, char, E)> = vec![];
    // One may be made of others that come after it.
    for _ in 0..4 {
        for s in all.iter().flatten() {
            if let Said::Means(f, x, of) = s {
                if !known.iter().any(|k| k.0 == *f) {
                    known.extend(of.settled(&known, 0).map(|e| (*f, *x, e)));
                }
            }
        }
    }
    all.into_iter()
        .map(|s| {
            Some(match s? {
                Said::Asks(e, _) => {
                    let new = e.settled(&known, 0)?;
                    let is = new != e;
                    Said::Asks(new, is)
                }
                Said::Is(l, r) => Said::Is(l.settled(&known, 0)?, r.settled(&known, 0)?),
                Said::Than(v, s) => Said::Than(v.iter().map(|e| e.settled(&known, 0)).collect::<Option<_>>()?, s),
                Said::Means(f, x, of) => Said::Means(f, x, of.settled(&known, 0)?),
            })
        })
        .collect()
}

impl E {
    /// The same with this done to everything directly in it.
    pub fn each(&self, f: &mut impl FnMut(&E) -> Option<E>) -> Option<E> {
        let mut b = |e: &E| f(e).map(Box::new);
        Some(match self {
            E::Num(_) | E::Var(_) => self.clone(),
            E::Neg(a) => E::Neg(b(a)?),
            E::Two(o, x, y) => E::Two(*o, b(x)?, b(y)?),
            E::Fn(n, a) => E::Fn(n, b(a)?),
            E::Of(n, v) => E::Of(n, v.iter().map(f).collect::<Option<_>>()?),
            E::Slope(x, n, a) => E::Slope(*x, *n, b(a)?),
            E::Call(c, n, a) => E::Call(*c, *n, b(a)?),
            E::Area(x, a, ends) => {
                let a = b(a)?;
                E::Area(
                    *x,
                    a,
                    match ends {
                        Some(e) => Some(Box::new((f(&e.0)?, f(&e.1)?))),
                        None => None,
                    },
                )
            }
            E::Row(o, x, v) => E::Row(*o, *x, Box::new((f(&v.0)?, f(&v.1)?, f(&v.2)?))),
            E::Goes(x, s, v) => E::Goes(*x, *s, Box::new((f(&v.0)?, f(&v.1)?))),
        })
    }
    /// Something else in place of a letter.
    pub fn with(&self, x: char, to: &E) -> Option<E> {
        match self {
            E::Var(c) if *c == x => Some(to.clone()),
            // Its own letter is nobody else's.
            E::Row(_, c, _) | E::Area(c, _, _) | E::Goes(c, _, _) if *c == x => Some(self.clone()),
            _ => self.each(&mut |e| e.with(x, to)),
        }
    }
    /// How many parts it has, up to more than enough.
    fn size(&self) -> usize {
        let mut n = 1;
        let _ = self.each(&mut |e| {
            n += if n > 5000 { 0 } else { e.size() };
            Some(num(0.0))
        });
        n
    }
    /// With the functions of the page written out, and slopes worked out.
    fn settled(&self, known: &[(char, char, E)], deep: u32) -> Option<E> {
        if deep > 60 {
            return None;
        }
        let e = self.each(&mut |e| e.settled(known, deep + 1))?;
        match &e {
            E::Call(f, n, of) => {
                let (_, x, body) = known.iter().find(|k| k.0 == *f)?;
                let body = if *n > 0 { calculus::slope(body, *x, *n)? } else { body.clone() };
                let e = body.with(*x, of)?;
                (e.size() < 3000).then_some(e)
            }
            E::Slope(x, n, of) => calculus::slope(of, *x, *n),
            _ => Some(e),
        }
    }
    /// The letters in it that nobody has given a value.
    pub fn vars(&self, to: &mut BTreeSet<char>) {
        let own = match self {
            E::Var(c) => {
                to.insert(*c);
                return;
            }
            E::Row(_, c, v) => Some((*c, vec![&v.2], vec![&v.0, &v.1])),
            E::Goes(c, _, v) => Some((*c, vec![&v.1], vec![&v.0])),
            E::Area(c, a, Some(v)) => Some((*c, vec![&**a], vec![&v.0, &v.1])),
            _ => None,
        };
        if let Some((c, inside, outside)) = own {
            let mut v = BTreeSet::new();
            inside.iter().for_each(|e| e.vars(&mut v));
            v.remove(&c);
            to.extend(v);
            outside.iter().for_each(|e| e.vars(to));
            return;
        }
        let _ = self.each(&mut |e| {
            e.vars(to);
            Some(num(0.0))
        });
    }
    pub fn has(&self, x: char) -> bool {
        let mut v = BTreeSet::new();
        self.vars(&mut v);
        v.contains(&x)
    }
    /// A number as it stands, perhaps with a sign.
    pub fn bare(&self) -> bool {
        match self {
            E::Num(_) => true,
            E::Neg(a) => a.bare(),
            _ => false,
        }
    }
    pub fn value(&self, k: &Known) -> f64 {
        match self {
            E::Num(v) => *v,
            E::Var(c) => k.v.get(c).copied().unwrap_or(f64::NAN),
            E::Neg(a) => -a.value(k),
            E::Two(op, a, b) => {
                let (a, b) = (a.value(k), b.value(k));
                match op {
                    '+' => a + b,
                    '-' => a - b,
                    '*' => a * b,
                    '/' | 'm' if b == 0.0 => f64::NAN,
                    '/' => a / b,
                    'm' => a.rem_euclid(b),
                    // The third root of something below nothing is there, though computers say no.
                    _ if a < 0.0 && b.fract() != 0.0 => match (1.0 / b).round() {
                        n if (1.0 / b - n).abs() < 1e-12 && n.rem_euclid(2.0) == 1.0 => -(-a).powf(b),
                        _ => f64::NAN,
                    },
                    _ => a.powf(b),
                }
            }
            E::Fn(n, a) => function(n, a.value(k)),
            E::Of(n, v) => several(n, &v.iter().map(|e| e.value(k)).collect::<Vec<_>>()),
            E::Slope(..) | E::Call(..) | E::Area(_, _, None) => f64::NAN,
            E::Area(x, of, Some(ends)) => calculus::area(of, *x, ends.0.value(k), ends.1.value(k), k),
            E::Row(op, x, v) => calculus::row(*op, *x, v.0.value(k), v.1.value(k), &v.2, k),
            E::Goes(x, side, v) => calculus::goes(&v.1, *x, v.0.value(k), *side, k),
        }
    }
}

/// A hair next to nothing is nothing: `sin(π)`.
fn near(v: f64) -> f64 {
    if v.abs() < 1e-15 {
        0.0
    } else {
        v
    }
}
/// Whole numbers that only the rounding made something else.
fn snap(v: f64) -> f64 {
    if v.is_finite() && (v - v.round()).abs() < 1e-12 * v.abs().max(1.0) {
        v.round()
    } else {
        v
    }
}
pub fn function(n: &str, v: f64) -> f64 {
    match n {
        "%" => v / 100.0,
        "sqrt" => v.sqrt(),
        "cbrt" => v.cbrt(),
        "sin" => near(v.sin()),
        "cos" => near(v.cos()),
        "tan" | "sec" if near(v.cos()) == 0.0 => f64::NAN,
        "cot" | "csc" if near(v.sin()) == 0.0 => f64::NAN,
        "tan" => near(v.tan()),
        "sec" => 1.0 / v.cos(),
        "csc" => 1.0 / v.sin(),
        "cot" => near(v.cos()) / v.sin(),
        "asin" => v.asin(),
        "acos" => v.acos(),
        "atan" => v.atan(),
        "sinh" => v.sinh(),
        "cosh" => v.cosh(),
        "tanh" => v.tanh(),
        "asinh" => v.asinh(),
        "acosh" => v.acosh(),
        "atanh" => v.atanh(),
        "ln" if v <= 0.0 => f64::NAN,
        "log" if v <= 0.0 => f64::NAN,
        "ln" => v.ln(),
        "log" => v.log10(),
        "exp" => v.exp(),
        "abs" => v.abs(),
        "floor" => snap(v).floor(),
        "ceil" => snap(v).ceil(),
        "round" => v.round(),
        // Of whole numbers, and 170 is the last whose result fits.
        "!" if v < 0.0 || v > 170.0 || v.fract() != 0.0 => f64::NAN,
        "!" => (1..=v as u32).map(f64::from).product(),
        _ => f64::NAN,
    }
}
fn several(n: &str, v: &[f64]) -> f64 {
    if v.is_empty() || v.iter().any(|v| v.is_nan()) {
        return f64::NAN;
    }
    let whole = || v.iter().all(|v| v.fract() == 0.0 && v.abs() < 9e15);
    let shared = |a: f64, b: f64| {
        let (mut a, mut b) = (a.abs(), b.abs());
        while b > 0.0 {
            (a, b) = (b, a % b);
        }
        a
    };
    match n {
        "log" if v[0] <= 0.0 || v[0] == 1.0 || v[1] <= 0.0 => f64::NAN,
        "log" => snap(v[1].ln() / v[0].ln()),
        "root" if v[0] == 0.0 || v[1] < 0.0 && v[0].rem_euclid(2.0) != 1.0 => f64::NAN,
        "root" => snap(v[1].abs().powf(1.0 / v[0])).copysign(v[1]),
        "min" => v.iter().copied().fold(f64::INFINITY, f64::min),
        "max" => v.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        "mean" => v.iter().sum::<f64>() / v.len() as f64,
        "median" => {
            let mut v = v.to_vec();
            v.sort_by(f64::total_cmp);
            (v[(v.len() - 1) / 2] + v[v.len() / 2]) / 2.0
        }
        "gcd" if whole() => v.iter().copied().fold(0.0, shared),
        "lcm" if whole() && !v.contains(&0.0) => v.iter().copied().fold(1.0, |a: f64, b| (a / shared(a, b) * b).abs()),
        "ncr" | "npr" if whole() && v[1] >= 0.0 && v[0] >= v[1] && v[1] <= 1000.0 => {
            let few = if n == "ncr" { v[1].min(v[0] - v[1]) } else { v[1] };
            (0..few as u32).map(f64::from).fold(1.0, |r, i| if n == "ncr" { (r * (v[0] - i) / (i + 1.0)).round() } else { r * (v[0] - i) })
        }
        _ => f64::NAN,
    }
}

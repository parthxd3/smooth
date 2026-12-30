//! Notices the name of a text at hand while it is typed in any program: `;sig` becomes the text.
//!
//! Nothing is remembered but the word after a semicolon, and that only until it is longer than any name.

/// What a key did to the text in front of the caret.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stroke {
    Char(char),
    Back,
    /// The caret may be anywhere now.
    Else,
}

pub const SIGN: char = ';';
/// After so many milliseconds without a key it is a new beginning.
const PAUSE: u32 = 10_000;

#[derive(Debug, Default)]
pub struct Typed {
    /// The letters since the sign, if there was one.
    since: Option<String>,
    /// A letter or digit came last: then the sign ends a line of a program, and begins nothing.
    word: bool,
    at: u32,
}
impl Typed {
    pub fn forget(&mut self) {
        (self.since, self.word) = (None, false);
    }
    /// Which of the names (in small letters) is complete now, and how many characters in front of the caret make way for
    /// its text. The key itself has to be kept from the program then.
    pub fn step(&mut self, s: Stroke, now: u32, names: &[String]) -> Option<(usize, usize)> {
        if now.wrapping_sub(std::mem::replace(&mut self.at, now)) > PAUSE {
            self.forget();
        }
        let c = match s {
            Stroke::Else => {
                self.forget();
                return None;
            }
            Stroke::Back => {
                if self.since.as_mut().is_none_or(|t| t.pop().is_none()) {
                    self.forget();
                }
                return None;
            }
            Stroke::Char(c) => c,
        };
        let word = std::mem::replace(&mut self.word, c.is_alphanumeric());
        if c == SIGN {
            self.since = (!word).then(String::new);
            return None;
        }
        let t = self.since.as_mut()?;
        let before = t.chars().count() + 1;
        // Where a longer name begins the same way, a space says that the shorter one is meant.
        if c == ' ' {
            let n = names.iter().position(|n| n == t);
            self.forget();
            return n.map(|n| (n, before));
        }
        t.extend(c.to_lowercase());
        let mut like = names.iter().enumerate().filter(|(_, n)| n.starts_with(t.as_str()));
        match (like.next(), like.next()) {
            // Perhaps a slip, to be taken back.
            (None, _) if names.iter().any(|n| n.len() >= t.len()) => None,
            (None, _) => {
                self.since = None;
                None
            }
            (Some((n, name)), None) if name == t => {
                self.forget();
                Some((n, before))
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// What stands there after typing, and which name was found last.
    fn typed(text: &str, names: &[&str]) -> (String, Option<usize>) {
        let names: Vec<String> = names.iter().map(|n| n.to_string()).collect();
        let (mut t, mut there, mut found) = (Typed::default(), String::new(), None);
        for c in text.chars() {
            let s = if c == '<' { Stroke::Back } else { Stroke::Char(c) };
            match t.step(s, 0, &names) {
                Some((n, erase)) => {
                    there.truncate(there.len() - erase);
                    there.push('#');
                    found = Some(n);
                }
                None if c == '<' => _ = there.pop(),
                None => there.push(c),
            }
        }
        (there, found)
    }
    #[test]
    fn a_name_becomes_its_text() {
        assert_eq!(typed("Hi ;sig", &["addr", "sig"]), ("Hi #".into(), Some(1)));
        assert_eq!(typed(";SIG!", &["sig"]), ("#!".into(), Some(0)));
        assert_eq!(typed(";sog<<ig", &["sig"]), ("#".into(), Some(0)));
    }
    #[test]
    fn a_space_chooses_the_shorter_one() {
        assert_eq!(typed(";sig there", &["sig", "signature"]), ("#there".into(), Some(0)));
        assert_eq!(typed(";signature", &["sig", "signature"]), ("#".into(), Some(1)));
    }
    #[test]
    fn programs_and_sentences_stay_as_they_are() {
        for t in ["int a;sig", "x = 1;sig", ";sg ig", "; sig", "sig", ";;", ";sig<"] {
            let names: &[&str] = if t.ends_with('<') { &["sigx"] } else { &["sig"] };
            assert_eq!(typed(t, names).1, None, "{t}");
        }
        assert_eq!(typed(";;sig", &["sig"]), (";#".into(), Some(0)));
    }
    #[test]
    fn a_pause_or_an_arrow_begins_anew() {
        let names = ["sig".to_string()];
        let mut t = Typed::default();
        for c in ";si".chars() {
            t.step(Stroke::Char(c), 5, &names);
        }
        assert_eq!(t.step(Stroke::Char('g'), 5 + PAUSE + 1, &names), None);
        for c in ";si".chars() {
            t.step(Stroke::Char(c), 5, &names);
        }
        t.step(Stroke::Else, 5, &names);
        assert_eq!(t.step(Stroke::Char('g'), 5, &names), None);
    }
}

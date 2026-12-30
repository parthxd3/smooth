//! Small changes to a copied text: capitals, tidy JSON, addresses without what follows people around.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tidy {
    Upper,
    Lower,
    Title,
    Sentence,
    /// One line of it, with single spaces.
    Line,
    Json,
    Link,
}
impl Tidy {
    pub const ALL: [Tidy; 7] = [Tidy::Upper, Tidy::Lower, Tidy::Title, Tidy::Sentence, Tidy::Line, Tidy::Json, Tidy::Link];

    /// The text after the change. Nothing when it changes nothing or does not suit the text.
    pub fn of(self, s: &str) -> Option<String> {
        let new = match self {
            Tidy::Upper => s.to_uppercase(),
            Tidy::Lower => s.to_lowercase(),
            Tidy::Title => capitals(s, |before| before.is_none_or(|b| !b.is_alphanumeric() && b != '\'' && b != '’')),
            Tidy::Sentence => {
                let mut open = true;
                let mut out = String::with_capacity(s.len());
                for c in s.chars() {
                    if open && c.is_alphanumeric() {
                        out.extend(c.to_uppercase());
                        open = false;
                    } else {
                        out.extend(c.to_lowercase());
                        open = open || matches!(c, '.' | '!' | '?' | '\n');
                    }
                }
                out
            }
            Tidy::Line => s.split_whitespace().collect::<Vec<_>>().join(" "),
            Tidy::Json => json(s)?,
            Tidy::Link => link(s)?,
        };
        (new != s).then_some(new)
    }
}

fn capitals(s: &str, begins: impl Fn(Option<char>) -> bool) -> String {
    let (mut out, mut before) = (String::with_capacity(s.len()), None);
    for c in s.chars() {
        if begins(before) {
            out.extend(c.to_uppercase());
        } else {
            out.extend(c.to_lowercase());
        }
        before = Some(c);
    }
    out
}

/// JSON with a line for each value. The numbers and texts stay exactly as they were written.
pub fn json(s: &str) -> Option<String> {
    let s = s.trim();
    if !s.starts_with(['{', '[']) || serde_json::from_str::<serde::de::IgnoredAny>(s).is_err() {
        return None;
    }
    let mut out = String::with_capacity(s.len() * 2);
    let (mut depth, mut quoted, mut escaped) = (0usize, false, false);
    let line = |out: &mut String, depth: usize| {
        out.push('\n');
        out.extend(std::iter::repeat_n("  ", depth));
    };
    let mut rest = s.chars().peekable();
    while let Some(c) = rest.next() {
        if quoted {
            out.push(c);
            quoted = escaped || c != '"';
            escaped = !escaped && c == '\\';
            continue;
        }
        match c {
            '"' => {
                quoted = true;
                out.push(c);
            }
            '{' | '[' => {
                out.push(c);
                while rest.next_if(|c| c.is_whitespace()).is_some() {}
                // An empty one stays in one piece.
                match rest.next_if(|c| matches!(c, '}' | ']')) {
                    Some(end) => out.push(end),
                    None => {
                        depth += 1;
                        line(&mut out, depth);
                    }
                }
            }
            '}' | ']' => {
                depth = depth.saturating_sub(1);
                line(&mut out, depth);
                out.push(c);
            }
            ',' => {
                out.push(c);
                line(&mut out, depth);
            }
            ':' => out.push_str(": "),
            c if c.is_whitespace() => {}
            c => out.push(c),
        }
    }
    Some(out)
}

/// What only tells a site where its visitors come from.
const TRACKS: [&str; 24] = [
    "fbclid",
    "gclid",
    "gclsrc",
    "dclid",
    "wbraid",
    "gbraid",
    "msclkid",
    "yclid",
    "twclid",
    "ttclid",
    "igshid",
    "igsh",
    "mc_cid",
    "mc_eid",
    "mkt_tok",
    "_hsenc",
    "_hsmi",
    "vero_id",
    "oly_enc_id",
    "oly_anon_id",
    "ref_src",
    "ref_url",
    "srsltid",
    "_openstat",
];
fn tracks(name: &str, host: &str) -> bool {
    let n = name.to_ascii_lowercase();
    // `si` means something elsewhere.
    n.starts_with("utm_")
        || TRACKS.contains(&n.as_str())
        || n == "si" && ["youtube.com", "youtu.be", "spotify.com"].iter().any(|h| host == *h || host.strip_suffix(h).is_some_and(|x| x.ends_with('.')))
}

/// An address without its tracking. Nothing if it is no address, or has none.
pub fn link(s: &str) -> Option<String> {
    let s = s.trim();
    let rest = s.strip_prefix("https://").or(s.strip_prefix("http://"))?;
    if s.contains(char::is_whitespace) {
        return None;
    }
    let host = rest.split(['/', '?', '#']).next()?.to_ascii_lowercase();
    let (whole, end) = s.split_once('#').map_or((s, None), |x| (x.0, Some(x.1)));
    let (base, query) = whole.split_once('?')?;
    let kept: Vec<_> = query.split('&').filter(|p| !tracks(p.split('=').next().unwrap_or(p), &host)).collect();
    if kept.len() == query.split('&').count() {
        return None;
    }
    let mut out = base.to_string();
    if !kept.is_empty() {
        out = out + "?" + &kept.join("&");
    }
    if let Some(e) = end {
        out = out + "#" + e;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn changes_capitals() {
        assert_eq!(Tidy::Title.of("don't PANIC, élan").as_deref(), Some("Don't Panic, Élan"));
        assert_eq!(Tidy::Sentence.of("HELLO there. HOW are you?\nfine").as_deref(), Some("Hello there. How are you?\nFine"));
        assert_eq!(Tidy::Upper.of("straße").as_deref(), Some("STRASSE"));
        assert_eq!(Tidy::Lower.of("same"), None, "nothing to change");
        assert_eq!(Tidy::Line.of(" a\r\n  b\tc ").as_deref(), Some("a b c"));
    }
    #[test]
    fn json_keeps_its_values() {
        let t = r#"{"b":1.0000000000000000001,"a":[1, 2,{}],"t":"x, \"y\": [z]","e":[ ]}"#;
        let tidy = json(t).unwrap();
        assert_eq!(tidy, "{\n  \"b\": 1.0000000000000000001,\n  \"a\": [\n    1,\n    2,\n    {}\n  ],\n  \"t\": \"x, \\\"y\\\": [z]\",\n  \"e\": []\n}");
        assert_eq!(json(&tidy).as_deref(), Some(tidy.as_str()), "tidy stays tidy");
        for not in ["{a:1}", "12", "", "{\"a\":1} x"] {
            assert_eq!(json(not), None, "{not}");
        }
    }
    #[test]
    fn addresses_lose_only_their_tracking() {
        assert_eq!(link("https://a.com/x?utm_source=n&id=5&fbclid=z#part").as_deref(), Some("https://a.com/x?id=5#part"));
        assert_eq!(link("https://youtu.be/abc?si=xyz").as_deref(), Some("https://youtu.be/abc"));
        for same in ["https://a.com/?si=1", "https://a.com/x", "https://notyoutube.com/?si=1", "hello?utm_source=1", "https://a.com/?utm_x=1 and more"] {
            assert_eq!(link(same), None, "{same}");
        }
    }
}

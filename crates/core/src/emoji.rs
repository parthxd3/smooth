//! Emoji by name, for Start: `:heart` finds ❤️. English names, because that is how people look for them.
use crate::search::score;

const ALL: &[(&str, &str)] = &[
    ("😀", "grin smile happy"),
    ("😂", "joy laugh tears lol"),
    ("🙂", "smile slight"),
    ("😉", "wink"),
    ("😊", "blush smile happy"),
    ("😍", "love heart eyes"),
    ("😘", "kiss"),
    ("😎", "cool sunglasses"),
    ("🤔", "thinking hmm"),
    ("😐", "neutral"),
    ("🙄", "eye roll"),
    ("😴", "sleep tired"),
    ("😢", "cry sad tear"),
    ("😭", "sob cry"),
    ("😡", "angry mad"),
    ("😱", "scream shock"),
    ("🤯", "mind blown"),
    ("🥳", "party celebrate"),
    ("🤗", "hug"),
    ("🤝", "handshake deal"),
    ("👍", "thumbs up yes ok"),
    ("👎", "thumbs down no"),
    ("👏", "clap applause"),
    ("🙏", "pray thanks please"),
    ("💪", "muscle strong"),
    ("👋", "wave hello bye"),
    ("👀", "eyes look"),
    ("❤️", "heart love red"),
    ("💔", "broken heart"),
    ("🔥", "fire hot"),
    ("✨", "sparkles"),
    ("⭐", "star"),
    ("🎉", "tada party celebrate"),
    ("🎂", "cake birthday"),
    ("🎁", "gift present"),
    ("✅", "check done yes"),
    ("❌", "cross no wrong"),
    ("⚠️", "warning"),
    ("❓", "question"),
    ("❗", "exclamation"),
    ("💡", "idea bulb"),
    ("📌", "pin"),
    ("📎", "paperclip attach"),
    ("📅", "calendar date"),
    ("⏰", "alarm clock time"),
    ("📧", "email mail"),
    ("📞", "phone call"),
    ("💻", "laptop computer"),
    ("🖥️", "desktop computer screen"),
    ("📱", "phone mobile"),
    ("🔒", "lock"),
    ("🔑", "key"),
    ("🔍", "search magnifier"),
    ("🚀", "rocket launch"),
    ("🐛", "bug"),
    ("☕", "coffee"),
    ("🍕", "pizza"),
    ("🍺", "beer"),
    ("🌍", "earth world globe"),
    ("☀️", "sun sunny"),
    ("🌙", "moon night"),
    ("🌧️", "rain"),
    ("❄️", "snow cold"),
    ("🐶", "dog"),
    ("🐱", "cat"),
    ("💰", "money"),
    ("📈", "chart up growth"),
    ("📉", "chart down"),
    ("🏠", "home house"),
    ("🚗", "car"),
    ("✈️", "plane flight"),
    ("🎵", "music note"),
    ("👉", "point right"),
    ("👈", "point left"),
    ("➡️", "arrow right"),
    ("⬅️", "arrow left"),
    ("💯", "hundred perfect"),
    ("🤷", "shrug"),
    ("🙌", "raised hands hooray"),
    ("😅", "sweat smile phew"),
];

/// The best of them for what was typed after the colon, at most `most`: the sign and its names. The first name
/// of each is what it is; the others are what it may be used for, and count for a little less.
pub fn find(query: &str, most: usize) -> Vec<(&'static str, &'static str)> {
    let Some(q) = query.trim().strip_prefix(':').map(str::trim).filter(|q| !q.is_empty()) else { return vec![] };
    let mut v: Vec<_> = ALL.iter().filter_map(|(e, names)| names.split(' ').enumerate().filter_map(|(k, n)| score(q, n).map(|s| s - 8 * k as i32)).max().map(|s| (s, *e, *names))).collect();
    v.sort_by_key(|a| std::cmp::Reverse(a.0));
    v.into_iter().take(most).map(|(_, e, n)| (e, n)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn emoji_are_found_by_name_after_a_colon() {
        assert_eq!(find(":heart", 1).first().map(|e| e.0), Some("❤️"));
        assert_eq!(find(": rocket", 3).first().map(|e| e.0), Some("🚀"));
        assert!(find(":thumbs", 5).iter().any(|e| e.0 == "👍") && find(":thumbs", 5).iter().any(|e| e.0 == "👎"));
        assert!(find(":smile", 2).len() == 2);
        // Without the colon it is a search like any other.
        assert!(find("heart", 5).is_empty());
        assert!(find(":", 5).is_empty());
        assert!(find(":zzzzqq", 5).is_empty());
    }
    #[test]
    fn every_emoji_has_a_name_and_is_there_once() {
        let mut seen = std::collections::HashSet::new();
        for (e, names) in ALL {
            assert!(!names.is_empty() && seen.insert(e), "{e}");
        }
    }
}

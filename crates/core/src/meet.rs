//! Finds the way into a video meeting in what a calendar says about it.

/// Who holds meetings, and what the address of one has to contain. Other addresses of theirs lead to a help page or the
/// settings of the invitation.
const HOSTS: [(&str, &str); 11] = [
    ("teams.microsoft.com", "/l/meetup-join/"),
    ("teams.microsoft.com", "/meet/"),
    ("teams.live.com", "/meet/"),
    ("meet.google.com", "/"),
    ("zoom.us", "/j/"),
    ("zoom.us", "/my/"),
    ("webex.com", "/"),
    ("whereby.com", "/"),
    ("meet.jit.si", "/"),
    ("gotomeeting.com", "/join/"),
    ("app.slack.com", "/huddle/"),
];
/// Longer than any of them.
const LONG: usize = 2000;

fn joins(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else { return false };
    let at = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (host, path) = rest.split_at(at);
    let host = host.to_ascii_lowercase();
    // With a name in front of it, `zoom.us` is still theirs. `notzoom.us` is not.
    HOSTS.iter().any(|(h, p)| (host == *h || host.strip_suffix(h).is_some_and(|x| x.ends_with('.'))) && path.contains(p) && path.len() > p.len())
}

/// The first address in a text that leads into a meeting.
pub fn link(text: &str) -> Option<&str> {
    text.match_indices("https://").map(|(i, _)| &text[i..]).find_map(|t| {
        let end = t.find(|c: char| c.is_whitespace() || "<>\"'\\|)]}".contains(c)).unwrap_or(t.len());
        let url = t[..end].trim_end_matches(['.', ',', ';', ':']);
        (url.len() <= LONG && joins(url)).then_some(url)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds_the_way_in() {
        assert_eq!(link("Join: https://meet.google.com/abc-defg-hij."), Some("https://meet.google.com/abc-defg-hij"));
        assert_eq!(link("<https://teams.microsoft.com/l/meetup-join/19%3a/0?context=x>"), Some("https://teams.microsoft.com/l/meetup-join/19%3a/0?context=x"));
        assert_eq!(link("see https://example.com and https://us02web.zoom.us/j/123?pwd=a"), Some("https://us02web.zoom.us/j/123?pwd=a"));
        for not in ["Room 4", "https://notzoom.us/j/1", "https://zoom.us/pricing", "http://zoom.us/j/1", "https://meet.google.com/", "https://evil.example/?https=zoom.us/j/1"] {
            assert_eq!(link(not), None, "{not}");
        }
    }
}

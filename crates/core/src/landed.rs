//! Tells from the names in a folder when a download is complete. Browsers write to a file of another name, and give it its
//! own when everything is there.

/// What the names of unfinished files end with.
const PARTS: [&str; 6] = [".crdownload", ".part", ".partial", ".download", ".opdownload", ".tmp"];

fn unfinished(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    PARTS.iter().any(|p| n.ends_with(p))
}

/// A file was renamed: is it a finished download?
pub fn landed(old: &str, new: &str) -> bool {
    unfinished(old) && !unfinished(new) && !new.starts_with(['.', '~'])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_download_is_there_when_it_gets_its_name() {
        assert!(landed("Unconfirmed 4711.crdownload", "report.pdf"));
        assert!(landed("aB3x.zip.part", "photos.zip"));
        assert!(!landed("b1f0.tmp", "Unconfirmed 4711.crdownload"), "it has only begun");
        assert!(!landed("report.pdf", "report 2026.pdf"), "renamed by hand");
    }
}

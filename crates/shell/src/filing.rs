//! What can be done with a file that was found, and texts that are written for the user.
use crate::app::App;
use crate::jobs;
use crate::state::*;
use crate::ui::bytes;
use crate::views::topic;
use smooth_core::edit::TextBox;
use smooth_core::filename;
use smooth_core::i18n::tr;
use smooth_platform::fileops::{self, Job};
use smooth_platform::{clipboard, keys, wins};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

fn name(p: &str) -> String {
    Path::new(p).file_name().unwrap_or_default().to_string_lossy().into_owned()
}
/// The beginning of a file, if it is text, and its size.
fn glance(p: &str) -> (Option<String>, String) {
    use std::io::Read;
    const MOST: u64 = 16 << 10;
    let Ok(m) = std::fs::metadata(p) else { return (None, tr("It is no longer there").into()) };
    if m.is_dir() {
        return (None, tr("Folder").into());
    }
    let mut b = vec![];
    let read = std::fs::File::open(p).and_then(|f| f.take(MOST).read_to_end(&mut b));
    (read.ok().and_then(|_| filename::text(&b, m.len() <= MOST)), bytes(m.len()))
}

impl App {
    /// Get ready what the preview shows.
    pub fn look_at(&mut self, p: &str) {
        self.st.glance = None;
        self.st.drafts.insert(Field::Rename, TextBox::new(&name(p)));
        let (one, two) = (p.to_string(), p.to_string());
        jobs::work(
            &self.link,
            "look",
            move || glance(&one),
            move |a, l| {
                if a.panel() == Some(&What::Look(two)) {
                    a.st.glance = Some(l);
                    a.dirty |= topic::VIEW;
                }
            },
        );
    }
    pub fn begin_rename(&mut self, p: String) {
        self.open(What::Look(p), Some(self.here()), None);
        self.set_field(Some(Field::Rename));
    }
    pub fn rename(&mut self, new: &str) {
        let Some(What::Look(old)) = self.panel().cloned() else { return };
        if name(&old) == new {
            return self.set_field(None);
        }
        if filename::wrong(new) {
            return self.say(tr("A file cannot have this name"), new);
        }
        self.set_field(None);
        let to = Path::new(&old).with_file_name(new).to_string_lossy().into_owned();
        self.file_job(vec![old.into()], Job::Rename(new.into()), move |a| {
            if matches!(a.panel(), Some(What::Look(_))) {
                a.open(What::Look(to), Some(a.here()), None);
            }
        });
    }
    pub fn copy_file(&mut self, p: String) {
        if self.run.hands_off || clipboard::write(self.link_host(), &clipboard::Clip::Files(vec![p.clone()])) {
            self.close(true);
            self.say(tr("Copied"), &name(&p));
        }
    }
    pub fn recycle_file(&mut self, p: String) {
        self.close(true);
        let said = name(&p);
        self.file_job(vec![p.into()], Job::Recycle, move |a| a.say(tr("Moved to the Recycle Bin"), &said));
    }
    /// Ask where to, and copy or move it there.
    pub fn carry_file(&mut self, p: String, job: fn(PathBuf) -> Job) {
        self.expect();
        self.close(false);
        let copy = matches!(job(PathBuf::new()), Job::CopyTo(_));
        let (title, button) = if copy { (tr("Copy to…"), tr("Copy")) } else { (tr("Move to…"), tr("Move")) };
        jobs::work(
            &self.link,
            "folder",
            move || fileops::choose_folder(title, button),
            move |a, to| {
                let Some(to) = to else { return };
                let said = format!("{} → {}", name(&p), to.display());
                a.file_job(vec![p.into()], job(to), move |a| a.say(if copy { tr("Copied") } else { tr("Moved") }, &said));
            },
        );
    }
    pub fn zip_file(&mut self, p: String) {
        self.close(true);
        jobs::work(
            &self.link,
            "zip",
            move || fileops::zip(Path::new(&p)),
            |a, done| match done {
                Ok(z) => a.say_file(tr("Packed"), &z.to_string_lossy()),
                Err(e) => a.say(tr("That did not work"), &e),
            },
        );
    }
    fn file_job(&mut self, files: Vec<PathBuf>, job: Job, then: impl FnOnce(&mut App) + Send + 'static) {
        jobs::work(
            &self.link,
            "files",
            move || fileops::run(&files, &job),
            move |a, done| match done {
                Ok(true) => {
                    a.st.recent.retain(|r| Path::new(&r.1).exists());
                    then(a)
                }
                // The user said no to a question of Windows.
                Ok(false) => {}
                Err(e) => a.say(tr("That did not work"), &e.message()),
            },
        );
    }

    /// The name of a text at hand was typed: the text takes its place.
    pub fn expand(&mut self, n: usize, erase: usize) {
        let Some(text) = self.st.cfg.search.text(n) else { return };
        if self.run.hands_off {
            return;
        }
        // Enter would send a message in many a chat, so several lines are pasted. So is what would take long to type.
        if text.contains('\n') || text.encode_utf16().count() > 400 {
            keys::write_over(erase, "");
            self.put_in(text, wins::foreground());
        } else {
            keys::write_over(erase, &text);
        }
    }
    /// Paste a text into a window, once its keys are free.
    pub fn put_in(&mut self, text: String, to: isize) {
        self.pasting = Some(crate::clips::Pasting { what: Some(smooth_core::stash::StashKind::Text(text)), to, since: Instant::now(), there: None });
        self.later(crate::app::Tick::Paste, 0);
    }
    /// Say something about a file; a click opens it.
    pub fn say_file(&mut self, title: &str, path: &str) {
        self.say(title, &name(path));
        if let Some(t) = &mut self.st.toast {
            (t.to, t.until) = (To::File(path.into()), Instant::now() + Duration::from_secs(self.st.cfg.alerts.seconds as u64));
        }
        self.dirty |= topic::NOTES;
    }
}

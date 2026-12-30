//! Sums on the board are worked out on a thread of their own, a moment after the last stroke. It starts with the first of them.
use crate::win;
use smooth_core::board::{Page, Thing, P};
use smooth_core::rect;
use smooth_core::sums::{self, Read, Solver, Sum};
use smooth_core::{hand, store};
use smooth_platform::ink::Reader;
use smooth_platform::util::{self, hwnd};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

/// How long nothing has to happen before a line counts as finished.
pub const PAUSE: Duration = Duration::from_millis(900);

enum Job {
    Sums {
        things: Vec<Arc<Thing>>,
        mark: usize,
        old: bool,
    },
    /// What do these say?
    Text(Vec<Arc<Thing>>),
    /// Somebody says what a line says.
    Learn(u64, String),
}
pub struct Done {
    pub sums: Vec<Sum>,
    /// The lines that were read, or should have been.
    pub reads: Vec<Read>,
    mark: usize,
    old: bool,
}
/// What comes back.
pub enum Said {
    Sums(Done),
    Text(Vec<Arc<Thing>>, String),
}
impl Done {
    /// Whether the page is still the one that was asked about.
    pub fn fits(&self, p: &Page) -> bool {
        p.mark_of() == self.mark
    }
}
pub struct Desk {
    win: isize,
    line: Option<(Sender<Job>, Receiver<Said>)>,
    /// When to look at the page.
    pub due: Option<Instant>,
    /// The page as it was looked at last.
    last: Option<usize>,
}
impl Desk {
    pub fn new(win: isize) -> Desk {
        Desk { win, line: None, due: Some(Instant::now()), last: None }
    }
    /// Look at the page once more, now.
    pub fn again(&mut self) {
        (self.last, self.due) = (None, Some(Instant::now()));
    }
    pub fn ask(&mut self, p: &mut Page) {
        let (mark, old) = (p.mark_of(), std::mem::take(&mut p.old));
        if self.last.replace(mark) == Some(mark) || p.things.is_empty() {
            return;
        }
        let job = Job::Sums { things: sums::asking(p), mark, old };
        if !self.send(job) {
            // The next change tries it again.
            self.last = None;
        }
    }
    /// Have these read out.
    pub fn read(&mut self, these: Vec<Arc<Thing>>) -> bool {
        self.send(Job::Text(these))
    }
    /// That line says this. The next look at the page knows it.
    pub fn learn(&mut self, of: u64, says: String) -> bool {
        let ok = self.send(Job::Learn(of, says));
        self.again();
        ok
    }
    fn send(&mut self, job: Job) -> bool {
        let win = self.win;
        let (tx, _) = self.line.get_or_insert_with(|| start(win));
        let ok = tx.send(job).is_ok();
        if !ok {
            // The thread is gone; the next one starts another.
            self.line = None;
        }
        ok
    }
    pub fn done(&mut self) -> Option<Said> {
        self.line.as_ref()?.1.try_recv().ok()
    }
    /// An answer that came too late.
    pub fn missed(&mut self, p: &mut Page, d: Done) {
        if d.old {
            p.seen.extend(d.sums.iter().map(|s| s.of));
        }
        self.last = None;
        self.due.get_or_insert(Instant::now() + PAUSE);
    }
    pub fn write(&mut self, p: &mut Page, d: &Done, room: impl Fn(&str, f32) -> P) -> bool {
        let new = sums::write(p, &d.sums, d.old, room);
        // Its own answers are nothing to look at again.
        self.last = Some(p.mark_of());
        new
    }
}

fn start(win: isize) -> (Sender<Job>, Receiver<Said>) {
    let (tx, jobs) = channel::<Job>();
    let (done, rx) = channel();
    util::thread("sums", move || {
        let file = util::data_dir().join("whiteboard-hand.json");
        let mut solver = Solver::with(store::load::<hand::Hand>(&file));
        // Windows takes a moment to load what it needs for this, so only when there is something to read.
        let mut reader: Option<Option<Reader>> = None;
        while let Ok(first) = jobs.recv() {
            let mut all = vec![first];
            all.extend(jobs.try_iter());
            // Of the sums only the newest count, but whether the page has just been opened must not get lost.
            let newest = all.iter().rposition(|j| matches!(j, Job::Sums { .. }));
            let reader = reader.get_or_insert_with(Reader::new).as_ref();
            let signs = |s: &[&Vec<P>]| reader.map_or_else(Vec::new, |r| r.signs(s));
            let second: Option<smooth_core::hand::Second> = if reader.is_some() { Some(&signs) } else { None };
            for (n, j) in all.into_iter().enumerate() {
                let said = match j {
                    Job::Sums { old: false, .. } if Some(n) != newest => continue,
                    Job::Sums { things, mark, old } => {
                        let sums = solver.solve(&things, util::decimal_comma(), second);
                        Said::Sums(Done { sums, reads: solver.lines(), mark, old })
                    }
                    Job::Learn(of, says) => {
                        // The other window may have learned something meanwhile.
                        solver.knows(store::load::<hand::Hand>(&file));
                        if let Some(e) = solver.teach(of, &says).and_then(|h| store::save(&file, &h).err()) {
                            eprintln!("whiteboard: {e}");
                        }
                        continue;
                    }
                    Job::Text(things) => {
                        let words = |s: &[Vec<P>]| reader.map_or_else(Vec::new, |r| r.words(s)).into_iter().map(|(t, r)| (t, rect(r.0, r.1, r.2, r.3))).collect();
                        let text = solver.text(&things, second, words);
                        Said::Text(things, text)
                    }
                };
                if done.send(said).is_err() {
                    return;
                }
            }
            let _ = unsafe { PostMessageW(Some(hwnd(win)), win::WAKE, WPARAM(0), LPARAM(0)) };
        }
    });
    (tx, rx)
}

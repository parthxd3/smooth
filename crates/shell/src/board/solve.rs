//! Sums on the board are worked out on a thread of their own, a moment after the last stroke. It starts with the first of them.
use crate::win;
use smooth_core::board::{Item, Page, P};
use smooth_core::sums::{self, Solver, Sum};
use smooth_platform::ink::Reader;
use smooth_platform::util::{self, hwnd};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

/// How long nothing has to happen before a line counts as finished.
pub const PAUSE: Duration = Duration::from_millis(900);

struct Job {
    items: Vec<Item>,
    mark: usize,
    old: bool,
}
pub struct Done {
    sums: Vec<Sum>,
    mark: usize,
    old: bool,
}
impl Done {
    /// Whether the page is still the one that was asked about.
    pub fn fits(&self, p: &Page) -> bool {
        p.mark_of() == self.mark
    }
}
pub struct Desk {
    win: isize,
    line: Option<(Sender<Job>, Receiver<Done>)>,
    /// When to look at the page.
    pub due: Option<Instant>,
    /// The page as it was looked at last.
    last: Option<usize>,
}
impl Desk {
    pub fn new(win: isize) -> Desk {
        Desk { win, line: None, due: Some(Instant::now() + PAUSE), last: None }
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
        let job = Job { items: sums::asking(p), mark, old };
        let win = self.win;
        let (tx, _) = self.line.get_or_insert_with(|| start(win));
        if tx.send(job).is_err() {
            // The thread is gone; the next change starts another.
            (self.line, self.last) = (None, None);
        }
    }
    pub fn done(&mut self) -> Option<Done> {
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

fn start(win: isize) -> (Sender<Job>, Receiver<Done>) {
    let (tx, jobs) = channel::<Job>();
    let (done, rx) = channel();
    util::thread("sums", move || {
        let mut solver = Solver::default();
        // Windows takes a moment to load what it needs for this, so only when there is something to read.
        let mut reader: Option<Option<Reader>> = None;
        while let Ok(mut j) = jobs.recv() {
            // Only the newest counts, but whether the page has just been opened must not get lost.
            while !j.old {
                let Ok(next) = jobs.try_recv() else { break };
                j = next;
            }
            let reader = reader.get_or_insert_with(Reader::new);
            let sums = match reader {
                Some(r) => solver.solve(&j.items, util::decimal_comma(), Some(&|s| r.signs(s))),
                None => solver.solve(&j.items, util::decimal_comma(), None),
            };
            if done.send(Done { sums, mark: j.mark, old: j.old }).is_err() {
                return;
            }
            let _ = unsafe { PostMessageW(Some(hwnd(win)), win::WAKE, WPARAM(0), LPARAM(0)) };
        }
    });
    (tx, rx)
}

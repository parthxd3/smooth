//! The panels that reach beyond this computer: a text that Claude changes, and the phone on the same network. Both are
//! there only while somebody uses them.
use crate::app::{file, App, Tick};
use crate::jobs::{self, Copied, Msg};
use crate::state::*;
use crate::ui::g;
use crate::views::topic;
use smooth_core::ask::{self, Fail, Wish};
use smooth_core::i18n::{find, language_code, tr};
use smooth_core::stash::StashKind;
use smooth_platform::{keys, net, phone, secret, util, web, wins};
use std::time::{Duration, Instant};

/// A text that is being changed.
#[derive(Clone, Debug)]
pub struct Asking {
    pub text: String,
    /// The window it came from.
    pub to: isize,
    pub stage: Stage,
    /// Tells an answer nobody waits for any more from the one that is expected.
    turn: u64,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Stage {
    Choose,
    Waiting(Wish),
    Done(String),
    Failed(String),
}
impl Asking {
    pub fn new(text: String, to: isize, stage: Stage) -> Asking {
        Asking { text, to, stage, turn: 0 }
    }
}
/// The selection of another program on its way here: the window, since when, and whether Ctrl+C was pressed.
pub type Fetching = (isize, Instant, bool);

pub fn key_file() -> std::path::PathBuf {
    file("claude.key")
}
pub fn wish_name(w: Wish) -> (char, &'static str) {
    match w {
        Wish::Summary => (g::TODO, tr("Summarise")),
        Wish::Fix => (g::CHECK, tr("Correct")),
        Wish::Rewrite => (g::EDIT, tr("Rewrite")),
        Wish::Shorten => (g::TEXT, tr("Shorten")),
        Wish::Translate => (g::GLOBE, tr("Translate")),
    }
}
/// The language to translate into.
pub fn into(st: &State) -> String {
    let own = st.cfg.words.into.trim();
    if own.is_empty() {
        find(language_code()).map_or("English", |l| l.name()).into()
    } else {
        own.into()
    }
}

impl App {
    /// Take what is selected in the window in front, and ask what to do with it.
    pub fn change_selection(&mut self) {
        if !self.may_ask() {
            return;
        }
        let to = wins::foreground();
        if to == 0 || wins::is_shell(wins::pid(util::hwnd(to))) {
            return self.say(tr("No text is selected"), "");
        }
        self.fetching = Some((to, Instant::now(), false));
        self.later(Tick::Fetch, 0);
    }
    fn may_ask(&mut self) -> bool {
        if self.run.hands_off {
            return false;
        }
        let ready = self.st.cfg.words.on && key_file().exists();
        if !ready {
            self.open(What::Settings(Page::Ai), Some(self.here()), None);
        }
        ready
    }
    /// The keys of the shortcut have to be up before Ctrl+C means that.
    pub fn go_on_fetching(&mut self) {
        let Some((to, since, pressed)) = self.fetching else { return };
        if since.elapsed() > Duration::from_secs(2) || wins::foreground() != to {
            self.fetching = None;
            return self.say(tr("No text is selected"), "");
        }
        if !pressed && !keys::busy() {
            keys::copy();
            self.fetching = Some((to, Instant::now() - Duration::from_millis(1200), true));
        }
        self.after(Tick::Fetch, if pressed { 100 } else { 12 });
    }
    /// Something was copied. If that is what was asked for, open the panel with it.
    pub fn fetched(&mut self, c: &Copied) {
        if let (Some((to, _, true)), StashKind::Text(t)) = (self.fetching, &c.kind) {
            self.fetching = None;
            self.cancel(Tick::Fetch);
            self.change_text(t.clone(), to);
        }
    }
    pub fn change_text(&mut self, text: String, to: isize) {
        if !self.may_ask() {
            return;
        }
        let stage = if text.chars().count() > ask::MOST { Stage::Failed(tr("The text is too long").into()) } else { Stage::Choose };
        // Closing forgets the text of the one before.
        self.close(false);
        self.st.ask = Some(Asking::new(text, to, stage));
        self.open(What::Ask, Some(self.here()), None);
    }
    /// Send it. This is the only place where a text leaves the computer.
    pub fn ask(&mut self, wish: Wish) {
        if !self.may_ask() {
            return;
        }
        let (model, into) = (self.st.cfg.words.model.clone(), into(&self.st));
        let Some(a) = self.st.ask.as_mut().filter(|a| !matches!(a.stage, Stage::Waiting(_)) && a.text.chars().count() <= ask::MOST) else { return };
        a.stage = Stage::Waiting(wish);
        a.turn += 1;
        let (text, turn) = (a.text.clone(), a.turn);
        self.dirty |= topic::VIEW;
        let slow = move || {
            let key = secret::read(&key_file()).ok_or(Fail::Key)?;
            let (code, said) = web::post(ask::URL, &ask::headers(&model, &key), ask::body(&model, wish, &into, &text).as_bytes()).map_err(|e| Fail::Said(e.message()))?;
            ask::answer(code, &said)
        };
        jobs::work(&self.link, "ask", slow, move |a, said| {
            let Some(x) = a.st.ask.as_mut().filter(|x| x.turn == turn && matches!(x.stage, Stage::Waiting(_))) else { return };
            x.stage = match said {
                Ok(t) => Stage::Done(t),
                Err(e) => Stage::Failed(match e {
                    Fail::Key => tr("The key is not accepted").into(),
                    Fail::Busy => tr("Too much is going on there. Try again in a moment").into(),
                    Fail::Refused => tr("Claude did not want to do that").into(),
                    Fail::Long => tr("The answer became too long").into(),
                    Fail::Said(s) => s,
                }),
            };
            a.dirty |= topic::VIEW;
        });
    }
    /// Put the answer where the text was.
    pub fn replace_text(&mut self) {
        let Some(Asking { to, stage: Stage::Done(t), .. }) = self.st.ask.take() else { return };
        self.close(false);
        self.keep(StashKind::Text(t.clone()));
        self.put_in(t, to);
    }
    /// Keep the key the way Windows keeps passwords, or forget it.
    pub fn keep_key(&mut self, key: &str) {
        if !key.is_empty() && !ask::is_key(key) {
            return self.say(tr("This does not look like a key"), "");
        }
        if let Err(e) = secret::keep(&key_file(), key) {
            self.say(tr("That did not work"), &e);
        }
        self.st.has_key = key_file().exists();
        self.dirty |= topic::VIEW;
    }

    /// Show the code that opens the page on the phone, with this to fetch there.
    pub fn open_phone(&mut self, offer: phone::Offer) {
        if self.run.hands_off {
            return;
        }
        let texts = phone::Texts {
            language: language_code().into(),
            title: format!("{} · {}", smooth_core::APP, self.st.user),
            send_files: tr("Send files to the computer").into(),
            send_text: tr("Send text to the computer").into(),
            copy: tr("Copy").into(),
            sent: tr("It has arrived").into(),
            failed: tr("That did not work").into(),
        };
        let post = self.link.post(Msg::Phone);
        let served = net::local_ip().parse().ok().and_then(|ip| phone::serve(ip, offer.clone(), texts, util::downloads(), move |e| post(e)).ok());
        let Some((s, qr)) = served.and_then(|s| Some((smooth_core::qr::code(&s.url)?, s)).map(|(q, s)| (s, q))) else {
            return self.say(tr("No network"), tr("The phone and the computer have to be in the same network"));
        };
        self.close(false);
        self.st.phone = Some(PhonePage { qr, offer });
        self.open(What::Phone, Some(self.here()), None);
        self.phone = Some(s);
    }
    /// What was copied last goes to the phone.
    pub fn offer_clip(&mut self, id: u64) {
        let offer = match self.st.stash.get(id).map(|i| i.kind.clone()) {
            Some(StashKind::Text(t) | StashKind::Code { code: t, .. }) => phone::Offer { text: Some(t), ..Default::default() },
            Some(StashKind::Files(f)) => phone::Offer { files: f.into_iter().filter(|f| std::path::Path::new(f).is_file()).collect(), ..Default::default() },
            Some(StashKind::Image(p)) => phone::Offer { files: vec![p], ..Default::default() },
            None => Default::default(),
        };
        self.open_phone(offer);
    }
    pub fn phoned(&mut self, e: phone::Event) {
        match e {
            // Whoever listens for downloads has seen it too.
            phone::Event::File(p) if self.landing.is_none() => self.say_file(tr("From the phone"), &p.to_string_lossy()),
            phone::Event::File(_) => {}
            phone::Event::Text(t) => {
                let k = StashKind::Text(t.clone());
                if self.put(&k) {
                    if self.st.cfg.feeds.clipboard {
                        self.keep(k);
                    }
                    self.say(tr("Copied from the phone"), &smooth_core::layout::first_line(&t, 60));
                }
            }
        }
    }
}

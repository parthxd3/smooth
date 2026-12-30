//! What the window of the connections looks like. Nothing here changes anything.
use super::model::*;
use crate::ui::{bytes, g, Kind as Look, Role, Ui};
use smooth_compose::{Align, Grid, Painter, TextStyle};
use smooth_core::color::{Color, Palette};
use smooth_core::hosts::{Flow, Host, Parity, Way};
use smooth_core::i18n::tr;
use smooth_core::terminal::{self as vt, Caret, Ink};
use smooth_core::{rect, Rect};
use smooth_platform::util;

const SIDE: f32 = 256.0;
const STRIP: f32 = 46.0;
/// Around the text of a terminal.
const PAD: f32 = 10.0;
pub const ROW: f32 = 34.0;
const USB: char = '\u{E88E}';
const PANEL: char = '\u{E700}';

/// The ground of the window, and the paper of a terminal, which nothing shines through.
pub fn ground(c: &Palette) -> Color {
    c.solid
}
pub fn paper(c: &Palette) -> Color {
    if c.dark {
        c.solid.mix(Color::BLACK, 0.35)
    } else {
        c.solid.mix(Color::WHITE, 0.6)
    }
}
pub fn glyph(w: Way) -> char {
    match w {
        Way::Ssh => g::CODE,
        Way::Sftp | Way::Ftp => g::FOLDER,
        Way::Telnet | Way::Raw => g::LINK,
        Way::Serial => USB,
        Way::Local => g::SCREEN,
    }
}

/// Where the big parts are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plan {
    pub side: Rect,
    pub strip: Rect,
    pub content: Rect,
}
pub fn plan(m: &Model, w: f32, h: f32) -> Plan {
    let side = if m.side { SIDE.min(w * 0.5) } else { 0.0 };
    Plan { side: rect(0.0, 0.0, side, h), strip: rect(side, 0.0, w - side, STRIP), content: rect(side, STRIP, w - side, (h - STRIP).max(0.0)) }
}
/// Where the text of a terminal begins, exactly on a pixel, and how much of it there is.
pub fn cells(p: &Plan, g: &Grid, scale: f32) -> (f32, f32, usize, usize) {
    let snap = |v: f32| (v * scale).round() / scale;
    let (x, y) = (snap(p.content.x + PAD), snap(p.content.y + 4.0));
    let (cols, rows) = ((p.content.right() - PAD - x) / g.w + 0.01, (p.content.bottom() - 6.0 - y) / g.h + 0.01);
    (x, y, (cols.max(2.0) as usize).min(1000), (rows.max(1.0) as usize).min(500))
}

pub struct Spot {
    pub r: Rect,
    pub act: Do,
    pub label: String,
    pub role: Role,
    /// Right of the pointer after a while; also said to those who cannot see.
    pub tip: bool,
    /// Where the text of a field begins, how wide it is there, and its size.
    pub edit: Option<(Rect, f32)>,
}
pub struct Board<'a, 'p> {
    pub p: &'a mut Painter<'p>,
    pub m: &'a Model,
    pub c: Palette,
    pub spots: Vec<Spot>,
    pub caret: Option<Rect>,
    /// How tall what is scrolled would like to be: the side, the form, the files.
    pub tall: [f32; 3],
    within: Option<Rect>,
}

impl<'a, 'p> Board<'a, 'p> {
    pub fn new(p: &'a mut Painter<'p>, m: &'a Model) -> Self {
        Board { p, m, c: m.pal, spots: vec![], caret: None, tall: [0.0; 3], within: None }
    }
    fn text(&self, s: &str, r: Rect, size: f32, weight: u16, color: Color) {
        self.p.text(s, r, Ui::style(size, weight, color, Align::Left));
    }
    fn center(&self, s: &str, r: Rect, size: f32, weight: u16, color: Color) {
        self.p.text(s, r, Ui::style(size, weight, color, Align::Center));
    }
    fn right(&self, s: &str, r: Rect, size: f32, color: Color) {
        self.p.text(s, r, Ui::style(size, 400, color, Align::Right));
    }
    fn para(&self, s: &str, r: Rect, size: f32, color: Color) -> f32 {
        let h = self.p.height(s, size, 400, r.w);
        self.p.text(s, rect(r.x, r.y, r.w, h + 1.0), TextStyle { size, weight: 400, align: Align::Left, color, wrap: true });
        h
    }
    fn hot(&self, act: &Do) -> bool {
        self.m.hot.as_ref() == Some(act)
    }
    fn spot(&mut self, r: Rect, label: &str, radius: f32, role: Role, act: Do) -> &mut Spot {
        // Of what is scrolled only the part that shows can be clicked.
        let r = match self.within {
            Some(w) => {
                let (y, b) = (r.y.max(w.y), r.bottom().min(w.bottom()));
                rect(r.x, y, r.w, (b - y).max(0.0))
            }
            None => r,
        };
        if self.hot(&act) && role != Role::Field {
            self.p.fill(r, radius, self.c.glow);
        }
        if self.m.ring && self.m.focus.as_ref() == Some(&act) && role != Role::Field {
            self.p.stroke(r, radius, 1.6, self.c.accent);
        }
        self.spots.push(Spot { r, act, label: label.into(), role, tip: false, edit: None });
        self.spots.last_mut().unwrap()
    }
    fn icon_button(&mut self, r: Rect, glyph: char, label: &str, act: Do) {
        let col = if self.hot(&act) { self.c.text } else { self.c.dim };
        self.p.icon(glyph, r, 14.0, col);
        self.spot(r, label, 8.0, Role::Button, act).tip = true;
    }
    fn button(&mut self, r: Rect, label: &str, look: Look, act: Do) {
        let (bg, fg) = match look {
            Look::Primary => (self.c.accent, self.c.on_accent),
            Look::Normal => (self.c.track, self.c.text),
            Look::Quiet => (Color::BLACK.alpha(0.0), self.c.dim),
        };
        self.p.fill(r, 10.0, bg);
        self.center(label, r.inset(8.0, 0.0), 13.0, 600, fg);
        self.spot(r, label, 10.0, Role::Button, act);
    }
    /// A button as wide as its text, at the right end of `row`, which it takes its place from.
    fn button_at(&mut self, row: &mut Rect, label: &str, look: Look, act: Do) {
        let w = (self.p.measure(label, 13.0, 600) + 32.0).max(84.0).min(row.w);
        let r = rect(row.right() - w, row.y, w, row.h);
        row.w -= w + 8.0;
        self.button(r, label, look, act);
    }
    fn segments(&mut self, r: Rect, items: &[(&str, bool, Do)]) {
        self.p.fill(r, 10.0, self.c.well);
        for ((label, on, act), cell) in items.iter().zip(r.inset(3.0, 3.0).columns(items.len(), 3.0)) {
            if *on {
                self.p.fill(cell, 7.5, self.c.raised);
            }
            self.center(label, cell.inset(3.0, 0.0), 12.5, if *on { 600 } else { 400 }, if *on { self.c.text } else { self.c.dim });
            self.spot(cell, label, 7.5, Role::Radio(*on), act.clone());
        }
    }
    fn field(&mut self, r: Rect, f: Field, label: &str, hint: &str, secret: bool) {
        let on = self.m.field() == Some(f);
        self.p.fill(r, 10.0, if on { self.c.raised } else { self.c.well });
        if on {
            self.p.stroke(r, 10.0, 1.4, self.c.accent);
        }
        let empty = Default::default();
        let t = self.m.draft(f).unwrap_or(&empty);
        let a = r.inset(12.0, 0.0);
        let shown = if secret { "•".repeat(t.len()) } else { t.text.clone() };
        if shown.is_empty() {
            self.text(hint, a, 13.0, 400, self.c.faint);
        }
        let x = |at: usize| self.p.measure(&shown.chars().take(at).collect::<String>(), 13.0, 400);
        let caret = x(t.caret);
        let shift = if on { (caret - a.w + 4.0).max(0.0) } else { 0.0 };
        let (from, to) = t.selection();
        let marked = (on && from != to).then(|| (x(from), x(to)));
        let place = rect(a.x - shift, a.y, a.w + shift, a.h);
        self.p.clip(a.inset(-1.0, 0.0));
        if let Some((l, r)) = marked {
            self.p.fill(rect(a.x + l - shift, a.cy() - 10.0, r - l, 20.0), 4.0, self.c.accent.alpha(0.35));
        }
        if !shown.is_empty() {
            let wide = if on { rect(place.x, place.y, place.w + 2000.0, place.h) } else { place };
            self.text(&shown, wide, 13.0, 400, self.c.text);
        }
        if on && self.m.active {
            let c = rect(a.x + caret - shift, a.cy() - 9.0, 1.6, 18.0);
            self.p.fill(c, 0.8, self.c.accent);
            self.caret = Some(c);
        }
        self.p.unclip();
        self.spot(r, label, 10.0, Role::Field, Do::Field(f)).edit = Some((place, 13.0));
    }
    /// Draw something that may be taller than its place. `draw` says how tall it was.
    fn scrolled(&mut self, r: Rect, by: f32, which: usize, draw: impl FnOnce(&mut Self, Rect) -> f32) {
        self.p.clip(r);
        self.within = Some(r);
        let h = draw(self, rect(r.x, r.y - by, r.w, r.h));
        self.within = None;
        self.p.unclip();
        self.tall[which] = h;
        if h > r.h + 1.0 {
            let long = (r.h * r.h / h).max(28.0);
            self.p.fill(rect(r.right() - 5.0, r.y + (r.h - long) * (by / (h - r.h)).clamp(0.0, 1.0), 3.0, long), 1.5, self.c.track);
        }
    }
}

/// All of it. `text` paints the lines of a terminal, which also has to be possible without the rest.
pub fn draw(b: &mut Board, pl: &Plan, text: &dyn Fn(&mut Painter)) {
    let all = b.p.area();
    b.p.block(all, ground(&b.c));
    if b.m.asking {
        return question(b, all);
    }
    match b.m.tab().map(|t| &t.kind) {
        Some(Kind::Screen(_)) => {
            b.p.block(pl.content, paper(&b.c));
            text(b.p);
        }
        Some(Kind::Form(f)) => form(b, f, pl.content),
        Some(Kind::Files(f)) => files(b, f, b.m.tab().is_some_and(|t| t.state == State::Open), pl.content),
        None => {}
    }
    strip(b, pl.strip);
    if pl.side.w > 0.0 {
        side(b, pl.side);
    }
    if let Some(t) = b.m.tab() {
        ended(b, t, pl.content);
    }
    if let Some(n) = &b.m.note {
        let w = (b.p.measure(n, 12.5, 600) + 32.0).min(pl.content.w - 24.0);
        let r = rect(pl.content.cx() - w / 2.0, pl.content.bottom() - 46.0, w, 32.0);
        b.p.fill(r, 16.0, b.c.text);
        b.center(n, r.inset(14.0, 0.0), 12.5, 600, ground(&b.c));
    }
    if b.m.question.is_some() {
        // What lies below cannot be reached meanwhile.
        b.spots.clear();
        b.caret = None;
        b.p.block(all, Color::BLACK.alpha(if b.c.dark { 0.5 } else { 0.28 }));
        question(b, all);
    }
}

fn side(b: &mut Board, r: Rect) {
    let m = b.m;
    b.p.block(r, b.c.glow);
    b.p.block(rect(r.right() - 1.0, r.y, 1.0, r.h), b.c.line);
    let mut a = r.inset(12.0, 0.0);
    a.cut_top(9.0);
    let row = a.cut_top(30.0);
    b.icon_button(rect(row.x - 4.0, row.y, 30.0, 30.0), PANEL, tr("Hide the list"), Do::Side);
    b.text(tr("Connections"), rect(row.x + 34.0, row.y, row.w - 34.0, row.h), 14.0, 600, b.c.text);
    a.cut_top(8.0);
    let q = a.cut_top(34.0);
    b.field(q, Field::Quick, tr("Quick connect"), "ssh user@host", false);
    a.cut_top(8.0);
    a.h -= 8.0;
    b.scrolled(rect(r.x, a.y, r.w - 1.0, a.h), m.side_scroll, 0, |b, view| {
        let mut y = view.y;
        let head = |b: &mut Board, y: &mut f32, s: &str| {
            b.text(s, rect(view.x + 14.0, *y + 6.0, view.w - 28.0, 20.0), 11.5, 600, b.c.faint);
            *y += 28.0;
        };
        if !m.hosts.hosts.is_empty() {
            head(b, &mut y, tr("Saved"));
        }
        for (i, h) in m.hosts.hosts.iter().enumerate() {
            host_row(b, rect(view.x + 8.0, y, view.w - 16.0, 42.0), h, &h.address(), Some(i));
            y += 44.0;
        }
        if !m.putty.is_empty() {
            let r = rect(view.x + 8.0, y + 2.0, view.w - 16.0, 34.0);
            b.p.icon(g::DOWNLOAD, rect(r.x + 6.0, r.y, 24.0, r.h), 14.0, b.c.accent);
            let label = tr("Import {} from PuTTY").replace("{}", &m.putty.len().to_string());
            b.text(&label, rect(r.x + 38.0, r.y, r.w - 44.0, r.h), 12.5, 600, b.c.accent);
            b.spot(r, &label, 9.0, Role::Button, Do::Import);
            y += 40.0;
        }
        head(b, &mut y, tr("This computer"));
        for h in &m.shells {
            host_row(b, rect(view.x + 8.0, y, view.w - 16.0, 34.0), h, "", None);
            y += 36.0;
        }
        if !m.ports.is_empty() {
            head(b, &mut y, tr("Serial ports"));
        }
        for (port, what) in &m.ports {
            let mut h = Host { way: Way::Serial, name: port.clone(), ..Default::default() };
            h.line.port = port.clone();
            host_row(b, rect(view.x + 8.0, y, view.w - 16.0, 42.0), &h, what, None);
            y += 44.0;
        }
        y - view.y + 8.0
    });
}
fn host_row(b: &mut Board, r: Rect, h: &Host, sub: &str, saved: Option<usize>) {
    let act = Do::Connect(h.clone());
    let edit = saved.map(Do::Edit);
    let over = b.hot(&act) || edit.as_ref().is_some_and(|e| b.hot(e) || (b.m.ring && b.m.focus.as_ref() == Some(e)));
    b.p.icon(glyph(h.way), rect(r.x + 6.0, r.y, 24.0, r.h), 15.0, b.c.dim);
    let mut t = rect(r.x + 38.0, r.y, r.w - 44.0, r.h);
    if over && saved.is_some() {
        t.w -= 28.0;
    }
    let title = h.title();
    if sub.is_empty() || sub == title {
        b.text(&title, t, 13.0, 400, b.c.text);
    } else {
        b.text(&title, rect(t.x, t.y + 4.0, t.w, 18.0), 13.0, 400, b.c.text);
        b.text(sub, rect(t.x, t.y + 21.0, t.w, 16.0), 11.5, 400, b.c.faint);
    }
    b.spot(r, &format!("{title}, {}", h.way.name()), 9.0, Role::Button, act);
    if let Some(e) = edit {
        let place = rect(r.right() - 32.0, r.cy() - 14.0, 28.0, 28.0);
        if over {
            b.icon_button(place, g::EDIT, tr("Edit connection"), e);
        } else {
            b.spot(place, tr("Edit connection"), 8.0, Role::Button, e);
        }
    }
}

fn strip(b: &mut Board, r: Rect) {
    let m = b.m;
    let mut a = rect(r.x + 8.0, r.y + 7.0, r.w - 16.0, 32.0);
    if !m.side {
        let i = a.cut_left(32.0);
        b.icon_button(i, PANEL, tr("Show the list"), Do::Side);
        a.cut_left(4.0);
    }
    // What can be done with this tab, on the right.
    let mut tools: Vec<(char, &str, Do)> = vec![];
    if let Some(t) = m.tab() {
        if let Kind::Screen(s) = &t.kind {
            if t.host.way == Way::Ssh {
                tools.push((g::FOLDER, tr("Browse files (SFTP)"), Do::Beside));
            }
            tools.push((if s.log.is_some() { g::STOP } else { g::RECORD }, if s.log.is_some() { tr("Stop saving this session") } else { tr("Save this session to a file") }, Do::Record));
            tools.push((g::DELETE, tr("Clear the screen"), Do::Clear));
        }
    }
    for (gl, label, act) in tools.into_iter().rev() {
        let on = act == Do::Record && gl == g::STOP;
        let i = rect(a.right() - 32.0, a.y, 32.0, 32.0);
        a.w -= 34.0;
        b.icon_button(i, gl, label, act);
        if on {
            b.p.circle(i.right() - 7.0, i.y + 7.0, 3.0, b.c.bad);
        }
    }
    a.w -= 8.0 + 34.0;
    let n = m.tabs.len().max(1) as f32;
    let w = ((a.w - (n - 1.0) * 4.0) / n).clamp(40.0, 210.0);
    let mut x = a.x;
    for (i, t) in m.tabs.iter().enumerate() {
        if x + 30.0 > a.right() {
            break;
        }
        let cell = rect(x, a.y, w, a.h);
        let (on, act, close) = (i == m.now, Do::Tab(t.id), Do::Close(t.id));
        if on {
            b.p.fill(cell, 9.0, b.c.raised);
        }
        let over = b.hot(&act) || b.hot(&close);
        let mut row = cell.inset(10.0, 0.0);
        let dot = match (&t.kind, &t.state) {
            (Kind::Form(_), _) => None,
            (_, State::Opening) => Some(b.c.warn),
            (_, State::Open) => Some(b.c.good),
            (_, State::Ended(e)) => Some(if e.is_empty() { b.c.faint } else { b.c.bad }),
        };
        if let Some(d) = dot {
            let c = row.cut_left(8.0);
            b.p.circle(c.cx() - 1.0, c.cy(), 3.0, d);
            row.cut_left(6.0);
        }
        if (on || over) && w > 70.0 {
            row.w -= 20.0;
        }
        let title = t.title();
        b.text(&title, row, 12.5, if on { 600 } else { 400 }, if on { b.c.text } else { b.c.dim });
        b.spot(cell, &title, 9.0, Role::Radio(on), act).tip = true;
        if (on || over) && w > 70.0 {
            b.icon_button(rect(cell.right() - 28.0, cell.cy() - 12.0, 24.0, 24.0), g::CLOSE, tr("Close"), close);
        }
        x += w + 4.0;
    }
    b.icon_button(rect(x, a.y, 32.0, 32.0), g::ADD, tr("New connection"), Do::New);
}

/// The line that says how a connection stands, at the bottom of its tab.
fn ended(b: &mut Board, t: &Tab, r: Rect) {
    let (text, sub, again) = match (&t.kind, &t.state) {
        (Kind::Form(_), _) | (_, State::Open) => return,
        (_, State::Opening) => (tr("Connecting…"), String::new(), false),
        (_, State::Ended(e)) if e.is_empty() => (tr("The connection has ended"), String::new(), true),
        (_, State::Ended(e)) => (tr("Connection lost"), e.clone(), true),
    };
    let tall = if sub.is_empty() { 50.0 } else { 60.0 };
    let bar = rect(r.x + 12.0, r.bottom() - tall - 12.0, r.w - 24.0, tall);
    b.p.fill(bar, 14.0, ground(&b.c).mix(b.c.text, 0.1));
    let mut row = bar.inset(12.0, (tall - 32.0) / 2.0);
    if again {
        b.button_at(&mut row, tr("Connect again"), Look::Primary, Do::Again);
    }
    b.button_at(&mut row, if again { tr("Close") } else { tr("Cancel") }, Look::Normal, Do::Close(t.id));
    let t = rect(bar.x + 16.0, bar.y, row.right() - bar.x - 20.0, bar.h);
    if sub.is_empty() {
        b.text(text, t, 13.0, 600, b.c.text);
    } else {
        b.text(text, rect(t.x, t.y + 11.0, t.w, 18.0), 13.0, 600, b.c.text);
        b.text(&sub, rect(t.x, t.y + 30.0, t.w, 18.0), 12.0, 400, b.c.dim);
    }
}

fn form(b: &mut Board, f: &Form, r: Rect) {
    b.scrolled(r, b.m.form_scroll, 1, |b, view| {
        let w = (view.w - 48.0).min(560.0);
        let x = view.x + ((view.w - w) / 2.0).max(24.0);
        let mut y = view.y + 26.0;
        let title = if f.saved.is_some() { tr("Change the connection") } else { tr("New connection") };
        b.text(title, rect(x, y, w, 28.0), 20.0, 600, b.c.text);
        y += 42.0;
        // Two rows, so that they also fit into a narrow window.
        let way = |w: Way| (if w == Way::Serial { tr("Serial") } else { w.name() }, f.host.way == w, Do::Way(w));
        b.segments(rect(x, y, w, 36.0), &[way(Way::Ssh), way(Way::Sftp), way(Way::Ftp), way(Way::Telnet), way(Way::Raw), way(Way::Serial)]);
        y += 50.0;
        let label = |b: &Board, x: f32, y: f32, w: f32, s: &str| b.text(s, rect(x + 2.0, y, w, 18.0), 12.0, 400, b.c.dim);
        let gap = 12.0;
        let half = (w - gap) / 2.0;
        match f.host.way {
            Way::Serial => {
                label(b, x, y, half, tr("Serial port"));
                label(b, x + half + gap, y, half, tr("Speed"));
                y += 20.0;
                b.field(rect(x, y, half, 36.0), Field::Com, tr("Serial port"), "COM3", false);
                b.field(rect(x + half + gap, y, half, 36.0), Field::Speed, tr("Speed"), "115200", false);
                y += 44.0;
                if !b.m.ports.is_empty() {
                    let now = f.drafts.get(&Field::Com).map(|t| t.text.trim().to_uppercase()).unwrap_or_default();
                    let ports: Vec<(&str, bool, Do)> = b.m.ports.iter().take(6).map(|p| (p.0.as_str(), p.0 == now, Do::Com(p.0.clone()))).collect();
                    b.segments(rect(x, y, half, 32.0), &ports);
                }
                let speed = f.drafts.get(&Field::Speed).map(|t| t.text.trim().to_string()).unwrap_or_default();
                let speeds: Vec<(&str, bool, Do)> = [("9600", 9600), ("57600", 57600), ("115200", 115_200)].map(|(s, n)| (s, s == speed, Do::Baud(n))).to_vec();
                b.segments(rect(x + half + gap, y, half, 32.0), &speeds);
                y += 46.0;
                let l = &f.host.line;
                label(b, x, y, half, tr("Data bits"));
                label(b, x + half + gap, y, half, tr("Stop bits"));
                y += 20.0;
                b.segments(rect(x, y, half, 32.0), &[("7", l.bits == 7, Do::Bits(7)), ("8", l.bits == 8, Do::Bits(8))]);
                b.segments(rect(x + half + gap, y, half, 32.0), &[("1", l.stop == 1, Do::Stop(1)), ("2", l.stop == 2, Do::Stop(2))]);
                y += 46.0;
                label(b, x, y, half, tr("Parity"));
                label(b, x + half + gap, y, half, tr("Flow control"));
                y += 20.0;
                let par = |p: Parity, s| (s, l.parity == p, Do::Parity(p));
                let flow = |p: Flow, s| (s, l.flow == p, Do::Flow(p));
                b.segments(rect(x, y, half, 32.0), &[par(Parity::None, tr("None")), par(Parity::Odd, tr("Odd")), par(Parity::Even, tr("Even"))]);
                b.segments(rect(x + half + gap, y, half, 32.0), &[flow(Flow::None, tr("None")), flow(Flow::Wires, "RTS/CTS"), flow(Flow::Signs, "XON/XOFF")]);
                y += 46.0;
            }
            way => {
                let small = 110.0;
                label(b, x, y, w, tr("Address"));
                label(b, x + w - small, y, small, tr("Port"));
                y += 20.0;
                b.field(rect(x, y, w - small - gap, 36.0), Field::Address, tr("Address"), "example.com", false);
                let port = if way.port() == 0 { String::new() } else { way.port().to_string() };
                b.field(rect(x + w - small, y, small, 36.0), Field::Port, tr("Port"), &port, false);
                y += 50.0;
                if !matches!(way, Way::Telnet | Way::Raw) {
                    label(b, x, y, w, tr("User"));
                    y += 20.0;
                    b.field(rect(x, y, w, 36.0), Field::User, tr("User"), if way == Way::Ftp { "anonymous" } else { "" }, false);
                    y += 50.0;
                }
            }
        }
        label(b, x, y, w, tr("Name, to save it"));
        y += 20.0;
        b.field(rect(x, y, w, 36.0), Field::Name, tr("Name"), "", false);
        y += 50.0;
        if matches!(f.host.way, Way::Raw | Way::Serial) {
            let row = rect(x, y, w, 36.0);
            b.text(tr("Show what I type (local echo)"), rect(x + 2.0, y, w - 60.0, 36.0), 13.0, 400, b.c.text);
            let t = rect(row.right() - 42.0, row.cy() - 12.0, 42.0, 24.0);
            let on = f.host.echo;
            b.p.fill(t, 12.0, if on { b.c.accent } else { b.c.track });
            b.p.circle(if on { t.right() - 12.0 } else { t.x + 12.0 }, t.cy(), 8.5, if on { b.c.on_accent } else { b.c.dim });
            b.spot(row, tr("Show what I type (local echo)"), 10.0, Role::Toggle(on), Do::Echo);
            y += 44.0;
        }
        if matches!(f.host.way, Way::Ssh | Way::Sftp) {
            let r = rect(x - 6.0, y, b.p.measure(tr("More"), 13.0, 600) + 40.0, 30.0);
            b.p.icon(if f.more { g::DOWN } else { g::RIGHT }, rect(r.x + 4.0, r.y, 20.0, r.h), 11.0, b.c.dim);
            b.text(tr("More"), rect(r.x + 28.0, r.y, r.w, r.h), 13.0, 600, b.c.dim);
            b.spot(r, tr("More"), 8.0, Role::Toggle(f.more), Do::More);
            y += 38.0;
            if f.more {
                label(b, x, y, w, tr("Private key file"));
                y += 20.0;
                b.field(rect(x, y, w - 44.0, 36.0), Field::Key, tr("Private key file"), r"C:\Users\…\.ssh\id_ed25519", false);
                b.icon_button(rect(x + w - 36.0, y, 36.0, 36.0), g::FOLDER, tr("Choose"), Do::Browse);
                y += 50.0;
                label(b, x, y, w, tr("Through another computer (jump host)"));
                y += 20.0;
                b.field(rect(x, y, w, 36.0), Field::Jump, tr("Through another computer (jump host)"), "user@gateway:22", false);
                y += 50.0;
                if f.host.way == Way::Ssh {
                    label(b, x, y, w, tr("Tunnels (L local, R remote, D proxy)"));
                    y += 20.0;
                    b.field(rect(x, y, w, 36.0), Field::Tunnels, tr("Tunnels"), "L8080:localhost:80, D1080", false);
                    y += 50.0;
                }
            }
        }
        if f.host.way.open() {
            b.p.icon(g::INFO, rect(x, y, 18.0, 18.0), 14.0, b.c.warn);
            y += b.para(tr("This is not encrypted. Anyone on the network can read it, passwords too."), rect(x + 26.0, y, w - 26.0, 60.0), 12.5, b.c.dim) + 16.0;
        }
        y += 4.0;
        let ready = f.read().is_some();
        let mut row = rect(x, y, w, 36.0);
        if ready {
            b.button_at(&mut row, tr("Connect"), Look::Primary, Do::Go);
            b.button_at(&mut row, tr("Save"), Look::Normal, Do::Save);
        } else {
            // Not yet, but it is to be seen where the way goes on.
            let w = (b.p.measure(tr("Connect"), 13.0, 600) + 32.0).max(84.0);
            let r = rect(row.right() - w, row.y, w, row.h);
            b.p.fill(r, 10.0, b.c.track);
            b.center(tr("Connect"), r, 13.0, 600, b.c.faint);
        }
        if f.saved.is_some() {
            let w = b.p.measure(tr("Delete"), 13.0, 600) + 24.0;
            let r = rect(x, y, w, 36.0);
            b.center(tr("Delete"), r, 13.0, 600, b.c.bad);
            b.spot(r, tr("Delete"), 10.0, Role::Button, Do::Forget);
        }
        y + 36.0 + 24.0 - view.y
    });
}

/// Where the list of the files is, for the wheel and for keeping a chosen one in sight.
pub fn list_place(content: Rect) -> Rect {
    rect(content.x, content.y + 50.0, content.w, (content.h - 50.0 - 52.0).max(0.0))
}
/// Something is never shown as nothing.
fn size(n: u64) -> String {
    bytes(if n == 0 { 0 } else { n.max(1024) })
}
fn files(b: &mut Board, f: &Folder, open: bool, r: Rect) {
    b.p.block(r, paper(&b.c));
    let ready = open && !f.path.is_empty();
    let mut row = rect(r.x + 12.0, r.y + 8.0, r.w - 24.0, 34.0);
    if ready {
        b.icon_button(rect(row.x, row.y, 34.0, 34.0), g::UP, tr("Folder above"), Do::Up);
        for (gl, label, act) in [(g::DOWNLOAD, tr("Download"), Do::Download), (g::EDIT, tr("Rename"), Do::Rename), (g::DELETE, tr("Delete"), Do::Remove)].into_iter().rev() {
            let can = !f.chosen.is_empty() && (act != Do::Rename || f.chosen.len() == 1);
            let i = rect(row.right() - 34.0, row.y, 34.0, 34.0);
            row.w -= 36.0;
            if can {
                b.icon_button(i, gl, label, act);
            } else {
                b.p.icon(gl, i, 14.0, b.c.track);
            }
        }
        row.w -= 10.0;
        b.p.block(rect(row.right() + 4.0, row.y + 8.0, 1.0, 18.0), b.c.line);
        for (gl, label, act) in [(UPLOAD, tr("Upload, or drop files here"), Do::Upload), (g::ADD, tr("New folder"), Do::Make), (g::REFRESH, tr("Refresh"), Do::Refresh)].into_iter().rev() {
            let i = rect(row.right() - 34.0, row.y, 34.0, 34.0);
            row.w -= 36.0;
            b.icon_button(i, gl, label, act);
        }
        let path = rect(row.x + 42.0, row.y, row.w - 50.0, row.h);
        // Its end says more than its beginning.
        let (mut shown, mut from) = (f.path.clone(), 0);
        while b.p.measure(&shown, 13.0, 600) > path.w && from < f.path.len() {
            from = f.path[from + 1..].find('/').map_or(f.path.len(), |i| from + 1 + i);
            shown = format!("…{}", &f.path[from..]);
        }
        b.text(&shown, path, 13.0, 600, b.c.text);
    }
    b.p.block(rect(r.x, r.y + 49.0, r.w, 1.0), b.c.line);
    let list = list_place(r);
    if ready && f.list.is_empty() && f.busy.is_none() {
        let a = list.center(list.w - 40.0, 60.0);
        b.p.icon(g::FOLDER, rect(a.x, a.y, a.w, 26.0), 22.0, b.c.faint);
        b.center(tr("This folder is empty"), rect(a.x, a.y + 32.0, a.w, 20.0), 13.0, 600, b.c.dim);
    }
    b.scrolled(list, f.scroll, 2, |b, view| {
        let from = (f.scroll / ROW) as usize;
        for (i, e) in f.list.iter().enumerate().skip(from).take((view.h / ROW) as usize + 2) {
            let row = rect(view.x + 8.0, view.y + i as f32 * ROW + 1.0, view.w - 18.0, ROW - 2.0);
            let on = f.chosen.contains(&i);
            if on {
                b.p.fill(row, 8.0, b.c.accent.alpha(0.28));
            }
            b.p.icon(if e.link { g::LINK } else { [g::FILE, g::FOLDER][e.folder as usize] }, rect(row.x + 6.0, row.y, 24.0, row.h), 15.0, if e.folder { b.c.accent } else { b.c.dim });
            // On a narrow place the name is what counts.
            let mut a = rect(row.x + 38.0, row.y, row.w - 48.0, row.h);
            if row.w > 520.0 && e.time != 0 {
                b.right(&moment(e.time), rect(a.right() - 120.0, a.y, 120.0, a.h), 12.0, b.c.faint);
            }
            if row.w > 520.0 {
                a.w -= 136.0;
            }
            if row.w > 340.0 {
                if !e.folder {
                    b.right(&size(e.size), rect(a.right() - 80.0, a.y, 80.0, a.h), 12.0, b.c.dim);
                }
                a.w -= 92.0;
            }
            b.text(&e.name, a, 13.0, 400, b.c.text);
            b.spot(row, &e.name, 8.0, Role::Radio(on), Do::Entry(i));
        }
        f.list.len() as f32 * ROW + 8.0
    });
    let foot = rect(r.x, r.bottom() - 52.0, r.w, 52.0);
    b.p.block(rect(foot.x, foot.y, foot.w, 1.0), b.c.line);
    let mut a = foot.inset(16.0, 10.0);
    if let Some((name, done, all)) = &f.going {
        b.button_at(&mut a, tr("Stop"), Look::Normal, Do::Enough);
        let part = if *all > 0 { format!("{} / {}", size(*done), size(*all)) } else { size(*done) };
        let w = b.p.measure(&part, 12.0, 400) + 12.0;
        b.right(&part, rect(a.right() - w, a.y - 2.0, w, 20.0), 12.0, b.c.dim);
        b.text(name, rect(a.x, a.y - 2.0, a.w - w, 20.0), 12.5, 600, b.c.text);
        let track = rect(a.x, a.y + 23.0, a.w, 4.0);
        b.p.fill(track, 2.0, b.c.track);
        if *all > 0 {
            b.p.fill(rect(track.x, track.y, track.w * (*done as f32 / *all as f32).clamp(0.0, 1.0), 4.0), 2.0, b.c.accent);
        }
    } else if let Some(e) = &f.trouble {
        b.p.icon(g::INFO, rect(a.x, a.y, 20.0, a.h), 14.0, b.c.bad);
        b.text(if e.is_empty() { tr("That did not work") } else { e }, rect(a.x + 28.0, a.y, a.w - 28.0, a.h), 12.5, 400, b.c.text);
    } else if let Some(d) = &f.done {
        b.button_at(&mut a, tr("Show in folder"), Look::Normal, Do::Show(d.clone()));
        b.p.icon(g::CHECK, rect(a.x, a.y, 20.0, a.h), 14.0, b.c.good);
        let name = d.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        b.text(&name, rect(a.x + 28.0, a.y, a.w - 28.0, a.h), 12.5, 400, b.c.text);
    } else if ready {
        let size: u64 = f.chosen.iter().filter_map(|i| f.list.get(*i)).map(|e| e.size).sum();
        let s = match f.chosen.len() {
            0 => f.list.len().to_string(),
            n if size > 0 => format!("{n} / {}, {}", f.list.len(), self::size(size)),
            n => format!("{n} / {}", f.list.len()),
        };
        b.text(&s, a, 12.0, 400, b.c.dim);
    }
}
const UPLOAD: char = '\u{E898}';
fn moment(utc: i64) -> String {
    let t = util::to_local(utc);
    let d = smooth_core::date::Date::of(t);
    let s = t.rem_euclid(86400);
    format!("{:04}-{:02}-{:02} {:02}:{:02}", d.y, d.m, d.d, s / 3600, s / 60 % 60)
}

fn question(b: &mut Board, all: Rect) {
    let Some(q) = &b.m.question else { return };
    let w = if b.m.asking { all.w - 48.0 } else { 440.0f32.min(all.w - 48.0) };
    let text = if q.text.is_empty() { 0.0 } else { b.p.height(&q.text, 13.0, 400, w - if b.m.asking { 0.0 } else { 48.0 }) + 10.0 };
    let field = if q.field.is_some() { 50.0 } else { 0.0 };
    let tall = 24.0 + 28.0 + 6.0 + text + field + 10.0 + 36.0 + 24.0;
    let r = if b.m.asking { rect(all.x, all.y, all.w, all.h.max(tall)) } else { all.center(w, tall) };
    let mut a = r.inset(24.0, 24.0);
    if !b.m.asking {
        b.p.fill(r, 18.0, ground(&b.c).mix(b.c.text, 0.05));
        b.p.stroke(r, 18.0, 1.0, b.c.line);
    }
    let t = a.cut_top(28.0);
    b.text(&q.title, t, 16.0, 600, b.c.text);
    a.cut_top(6.0);
    if text > 0.0 {
        b.para(&q.text, rect(a.x, a.y, a.w, text), 13.0, b.c.dim);
        a.cut_top(text);
    }
    if q.field.is_some() {
        let f = a.cut_top(38.0);
        b.field(f, Field::Answer, &q.title, "", q.secret);
    }
    let mut row = rect(a.x, r.bottom() - 24.0 - 36.0, a.w, 36.0);
    b.button_at(&mut row, &q.yes, Look::Primary, Do::Yes);
    if q.bad {
        // Red instead, so that nobody takes it for a simple yes.
        let r = b.spots.last().unwrap().r;
        b.p.fill(r, 10.0, b.c.bad);
        b.center(&q.yes, r, 13.0, 600, if b.c.dark { Color::BLACK } else { Color::WHITE });
    }
    b.button_at(&mut row, &q.no, Look::Normal, Do::No);
}
/// How high a window has to be that only asks.
pub fn question_height(p: &smooth_compose::painter::Shared, q: &Question, w: f32) -> f32 {
    24.0 + 28.0 + 6.0 + p.measure(&q.text, 13.0, 400, Some(w - 48.0)).1 + 10.0 + if q.field.is_some() { 50.0 } else { 0.0 } + 10.0 + 36.0 + 24.0
}

fn ink(c: &Palette, i: Ink, plain: Color) -> Color {
    let rgb = |v: [u8; 3]| Color { r: v[0] as f32 / 255.0, g: v[1] as f32 / 255.0, b: v[2] as f32 / 255.0, a: 1.0 };
    match i {
        Ink::Plain => plain,
        Ink::Index(n) => rgb(vt::colour(n, c.dark)),
        Ink::Rgb(v) => rgb(v),
    }
}
/// Signs that are exactly one cell wide in the typeface itself, so that many of them can be drawn at once.
fn common(c: char) -> bool {
    matches!(c as u32, 0x20..=0x7E | 0xA0..=0x17F | 0x370..=0x3FF | 0x400..=0x45F | 0x2500..=0x259F)
}
/// One line of a terminal, with its ground.
pub fn row(p: &mut Painter, c: &Palette, g: &Grid, at: (f32, f32), wide: Rect, line: &Row) {
    let ground = paper(c);
    let place = rect(wide.x, at.1, wide.w, g.h);
    p.clip(place);
    p.block(place, ground);
    let cells = &line.line.cells;
    let x = |i: usize| at.0 + i as f32 * g.w;
    let look = |i: usize| {
        let pen = cells[i].pen;
        let (mut fg, mut bg) = (ink(c, pen.fg, c.text), ink(c, pen.bg, ground));
        if pen.marks & vt::DIM != 0 {
            fg = fg.mix(bg, 0.45);
        }
        if pen.marks & vt::SWAPPED != 0 {
            (fg, bg) = (bg, fg);
        }
        if line.marked.is_some_and(|(a, b)| (a..=b).contains(&i)) {
            bg = bg.mix(c.accent, 0.42);
        }
        if let Some((_, true, Caret::Block)) = line.caret.filter(|k| k.0 == i) {
            (fg, bg) = (c.on_accent, c.accent);
        }
        (fg, bg, pen.marks)
    };
    let looks: Vec<_> = (0..cells.len()).map(look).collect();
    let mut i = 0;
    while i < cells.len() {
        let bg = looks[i].1;
        let n = looks[i..].iter().take_while(|l| l.1 == bg).count();
        if bg != ground {
            p.block(rect(x(i), at.1, n as f32 * g.w, g.h), bg);
        }
        i += n;
    }
    let mut i = 0;
    while i < cells.len() {
        let (fg, _, marks) = looks[i];
        let plain = |k: usize| common(cells[k].c) && cells[k].over == '\0' && cells[k].w == 1;
        let n = if plain(i) { (i..cells.len()).take_while(|k| plain(*k) && looks[*k].0 == fg && looks[*k].2 == marks).count() } else { 1 };
        let mut s: String = cells[i..i + n].iter().filter(|k| k.w > 0).map(|k| k.c).collect();
        if cells[i].over != '\0' {
            s.push(cells[i].over);
        }
        let span = n as f32 * g.w * if cells[i].w == 2 { 2.0 } else { 1.0 };
        if marks & vt::HIDDEN == 0 {
            let s = s.trim_end();
            if !s.is_empty() {
                p.cells(s, (x(i), at.1), g, marks & vt::BOLD != 0, marks & vt::ITALIC != 0, fg);
            }
            let thick = (g.h / 16.0).max(1.0);
            if marks & vt::UNDER != 0 && cells[i].w > 0 {
                p.block(rect(x(i), at.1 + g.h - thick * 2.0, span, thick), fg);
            }
            if marks & vt::STRUCK != 0 && cells[i].w > 0 {
                p.block(rect(x(i), at.1 + g.h * 0.55, span, thick), fg);
            }
        }
        i += n;
    }
    if let Some((i, on, kind)) = line.caret {
        let w = if cells.get(i).is_some_and(|k| k.w == 2) { g.w * 2.0 } else { g.w };
        let r = rect(x(i), at.1, w, g.h);
        match (on, kind) {
            (false, _) => p.stroke(r, 0.0, 1.0, c.accent),
            (_, Caret::Block) => {}
            (_, Caret::Under) => p.block(rect(r.x, r.bottom() - 2.0, r.w, 2.0), c.accent),
            (_, Caret::Bar) => p.block(rect(r.x, r.y, 2.0, r.h), c.accent),
        }
    }
    p.unclip();
}
/// Where in what is kept the terminal shows, as a thin bar on the right: its place and that of the handle.
pub fn thumb(s: &Screen, content: Rect) -> Option<(Rect, Rect)> {
    let above = s.term.above();
    if above == 0 {
        return None;
    }
    let track = rect(content.right() - 8.0, content.y + 4.0, 6.0, content.h - 8.0);
    let all = (above + s.term.rows) as f32;
    let h = (track.h * s.term.rows as f32 / all).max(24.0);
    let y = track.y + (track.h - h) * (above - (s.term.first() - s.first())) as f32 / above as f32;
    Some((track, rect(track.x, y, track.w, h)))
}

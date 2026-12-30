//! A text and what Claude can do with it, and the code for the phone.
use crate::ask::{into, wish_name, Stage};
use crate::state::*;
use crate::ui::*;
use smooth_core::ask::Wish;
use smooth_core::color::Color;
use smooth_core::i18n::tr;
use smooth_core::rect;

const PAD: f32 = 22.0;
const CODE: f32 = 264.0;

pub fn size(ctx: Ctx) -> (f32, f32) {
    (620.0f32.min(ctx.w - 24.0), 500.0f32.min(ctx.h - 24.0))
}
pub fn phone_size(st: &State) -> (f32, f32) {
    (PAD * 2.0 + 340.0, if offered(st).is_empty() { 490.0 } else { 456.0 })
}
fn head(ui: &mut Ui, a: &mut smooth_core::Rect, title: &str) {
    let mut h = a.cut_top(32.0);
    ui.icon_button(h.cut_right(32.0), g::CLOSE, tr("Close"), Act::Close);
    ui.text(title, h, 17.0, 600, ui.c.text);
    a.cut_top(12.0);
}
pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let Some(x) = &st.ask else { return };
    let mut a = ui.p.area().inset(PAD, 18.0);
    head(ui, &mut a, tr("Change the text"));

    let waiting = matches!(x.stage, Stage::Waiting(_));
    let mut row = a.cut_top(58.0);
    let w = (row.w - 4.0 * 8.0) / 5.0;
    for wish in Wish::ALL {
        let (gl, name) = wish_name(wish);
        let r = row.cut_left(w);
        row.cut_left(8.0);
        let on = x.stage == Stage::Waiting(wish);
        ui.p.fill(r, 16.0, if on { c.accent } else { c.card });
        ui.spot(r, name, 16.0, if waiting { Act::None } else { deed(move |a| a.ask(wish)) }).detail = if wish == Wish::Translate { into(st) } else { String::new() };
        let ink = if on { c.on_accent } else { c.text };
        ui.p.icon(gl, rect(r.x, r.y + 9.0, r.w, 20.0), 16.0, ink);
        ui.center(name, rect(r.x + 4.0, r.y + 32.0, r.w - 8.0, 18.0), 12.0, 400, ink);
    }
    a.cut_top(12.0);
    let foot = a.cut_bottom(50.0);
    ui.p.fill(a, 18.0, c.well);
    ui.out.body = Some((a.inset(16.0, 12.0), height(ui, a.w - 32.0)));

    let mut r = rect(foot.x, foot.y + 14.0, foot.w, 36.0);
    if let Stage::Done(t) = &x.stage {
        for (label, kind, act) in [(tr("Replace the text"), Kind::Primary, deed(|a| a.replace_text())), (tr("Copy"), Kind::Normal, Act::Copy(t.clone()))] {
            let w = ui.p.measure(label, 13.0, 600) + 36.0;
            ui.button(r.cut_right(w), None, label, kind, act);
            r.cut_right(8.0);
        }
    }
    let note = match &x.stage {
        Stage::Waiting(_) => tr("Waiting for an answer…"),
        Stage::Done(_) => "",
        _ => tr("A click sends the text to Anthropic"),
    };
    ui.text(note, r, 12.5, 400, c.dim);
}
fn said(st: &State) -> (&str, bool) {
    match st.ask.as_ref().map(|x| (&x.stage, &x.text)) {
        Some((Stage::Done(t), _)) => (t, false),
        Some((Stage::Failed(t), _)) => (t, true),
        // Someone may have selected a book, and only its beginning is looked at.
        Some((_, t)) => (t.char_indices().nth(6000).map_or(t, |(i, _)| &t[..i]), false),
        None => ("", false),
    }
}
fn height(ui: &Ui, w: f32) -> f32 {
    ui.p.shared().measure(said(ui.st).0, 13.5, 400, Some(w)).1 + 8.0
}
pub fn body(ui: &mut Ui) {
    let (t, bad) = said(ui.st);
    let dim = !ui.st.ask.as_ref().is_some_and(|x| matches!(x.stage, Stage::Done(_)));
    let c = ui.c;
    ui.para(
        t,
        ui.p.area(),
        13.5,
        if bad {
            c.bad
        } else if dim {
            c.dim
        } else {
            c.text
        },
    );
}

/// What the phone can fetch, in a few words.
fn offered(st: &State) -> String {
    let Some(p) = &st.phone else { return String::new() };
    let mut v: Vec<String> = p.offer.files.iter().map(|f| f.rsplit('\\').next().unwrap_or(f).to_string()).collect();
    v.extend(p.offer.text.as_ref().map(|t| format!("“{}”", smooth_core::layout::first_line(t, 40))));
    v.join(", ")
}
pub fn phone(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let Some(p) = &st.phone else { return };
    let mut a = ui.p.area().inset(PAD, 18.0);
    head(ui, &mut a, tr("Phone"));
    // Black on white in every theme, with the empty border the readers need.
    let r = a.cut_top(CODE).center(CODE, CODE);
    let white = Color::parse("#ffffff").unwrap_or(c.text);
    let black = Color::parse("#000000").unwrap_or(c.text);
    ui.p.fill(r, 18.0, white);
    let n = p.qr.size;
    // Whole pixels, or there would be hairlines between the squares.
    let one = (CODE / (n as f32 + 8.0)).floor();
    let q = r.center(one * n as f32, one * n as f32);
    let (x0, y0) = (q.x.round(), q.y.round());
    for y in 0..n {
        let mut x = 0;
        while x < n {
            let run = (x..n).take_while(|x| p.qr.at(*x, y)).count();
            if run > 0 {
                ui.p.fill(rect(x0 + x as f32 * one, y0 + y as f32 * one, run as f32 * one, one), 0.0, black);
            }
            x += run.max(1);
        }
    }
    a.cut_top(14.0);
    let what = offered(st);
    if !what.is_empty() {
        ui.center(&what, a.cut_top(20.0), 13.0, 600, c.text);
        a.cut_top(6.0);
    }
    let foot = if what.is_empty() { a.cut_bottom(36.0) } else { a };
    ui.para(tr("Point the camera of your phone at the code to send files and text both ways. Both have to be in the same network, one you trust. The page works while this is open."), a, 12.5, c.dim);
    if let Some(id) = st.stash.items.first().map(|i| i.id).filter(|_| what.is_empty()) {
        ui.button(foot, Some(g::PASTE), tr("Offer what was copied last"), Kind::Normal, deed(move |a| a.offer_clip(id)));
    }
}

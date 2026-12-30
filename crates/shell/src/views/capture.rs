//! Films and pictures of the screen, at its left edge.
use crate::state::*;
use crate::ui::*;
use smooth_core::config::Config;
use smooth_core::i18n::{percent, tr};
use smooth_core::{rect, Rect};

const W: f32 = 372.0;
const PAD: f32 = 16.0;
const ROW: f32 = 60.0;
const THUMB: f32 = 64.0;

/// Where films and pictures go.
pub fn folder(c: &Config) -> String {
    let own = c.capture.folder.trim();
    if own.is_empty() {
        smooth_platform::apps::videos().join(smooth_core::APP).to_string_lossy().into_owned()
    } else {
        own.into()
    }
}
pub fn size(ctx: Ctx) -> (f32, f32) {
    let h = PAD * 2.0 + 44.0 + 4.0 * (ROW + 8.0) + 8.0 + 30.0 + THUMB + 14.0 + 26.0 + 2.0 * 50.0 + 8.0;
    (W, h.min(ctx.h - 24.0))
}

/// One thing that can be done: a click anywhere does it.
fn row(ui: &mut Ui, a: &mut Rect, glyph: char, lit: Option<smooth_core::color::Color>, title: &str, sub: &str, act: Act) -> Rect {
    let r = a.cut_top(ROW);
    a.cut_top(8.0);
    let c = ui.c;
    ui.card(r);
    let mut q = r.inset(12.0, 0.0);
    let i = q.cut_left(36.0).center(36.0, 36.0);
    ui.p.circle(i.cx(), i.cy(), 18.0, lit.unwrap_or(c.track));
    ui.p.icon(glyph, i, 16.0, if lit.is_some() { c.on_accent } else { c.text });
    q.cut_left(12.0);
    let words = rect(q.x, q.y, q.w - 52.0, q.h);
    ui.text(title, rect(words.x, r.cy() - 19.0, words.w, 20.0), 13.5, 600, c.text);
    ui.text(sub, rect(words.x, r.cy() + 1.0, words.w, 17.0), 12.0, 400, c.dim);
    ui.spot(r, title, 16.0, act).detail = sub.into();
    q
}
fn switch(ui: &mut Ui, r: Rect, on: bool) {
    // The whole row is the switch; this only shows how it stands.
    let t = rect(r.right() - 42.0, r.cy() - 12.0, 42.0, 24.0);
    ui.p.fill(t, 12.0, if on { ui.c.accent } else { ui.c.track });
    ui.p.circle(if on { t.right() - 12.0 } else { t.x + 12.0 }, t.cy(), 8.5, if on { ui.c.on_accent } else { ui.c.dim });
    if let Some(s) = ui.out.spots.last_mut() {
        s.role = Role::Toggle(on);
    }
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let cfg = &st.cfg.capture;
    let mut a = ui.p.area().inset(PAD, PAD);
    let mut head = a.cut_top(36.0);
    a.cut_top(8.0);
    ui.icon_button(head.cut_right(34.0).center(32.0, 32.0), g::CLOSE, tr("Close"), Act::Close);
    ui.icon_button(head.cut_right(34.0).center(32.0, 32.0), g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::Capture)));
    head.cut_left(4.0);
    ui.text(tr("Capture"), head, 17.0, 600, c.text);
    if cfg.alt_z || cfg.keys {
        head.cut_left(ui.p.measure(tr("Capture"), 17.0, 600) + 10.0);
        let keys = if cfg.alt_z { "Alt + Z" } else { "Win + Alt + C" };
        let chip = head.cut_left(ui.p.measure(keys, 11.5, 600) + 16.0).center(ui.p.measure(keys, 11.5, 600) + 16.0, 22.0);
        ui.p.fill(chip, 7.0, c.track);
        ui.center(keys, chip, 11.5, 600, c.dim);
    }

    let with = |keys: &str, words: String| if cfg.keys { format!("Win + Alt + {keys} · {words}") } else { words };
    match st.capture.since {
        Some(t) => {
            let q = row(ui, &mut a, g::RECORD, Some(c.bad), tr("Recording"), &with("R", tr("End").into()), Act::Record);
            ui.right(&smooth_core::date::countdown(t.elapsed().as_secs() as i64), q, 15.0, 600, c.text);
        }
        None => {
            let size = if cfg.height == 0 { tr("Original").to_string() } else { format!("{}p", cfg.height) };
            let q = row(ui, &mut a, g::RECORD, None, tr("Record"), &with("R", format!("{size}, {} fps", cfg.fps)), Act::Record);
            ui.p.icon(g::PLAY, rect(q.right() - 24.0, q.y, 24.0, q.h), 15.0, c.dim);
        }
    }
    let last = tr("the last {}").replace("{}", &smooth_core::i18n::exact(cfg.keep_seconds as i64));
    let q = row(ui, &mut a, g::REPLAY, cfg.keep.then_some(c.accent), tr("Instant replay"), &if cfg.keep { with("G", last) } else { tr("Off").into() }, Act::KeepReplay);
    switch(ui, q, cfg.keep);
    if cfg.keep {
        let b = rect(q.right() - 42.0 - 44.0, q.cy() - 17.0, 34.0, 34.0);
        ui.icon_button(b, g::DOWNLOAD, tr("Save the replay"), Act::SaveReplay).tip = Some(tr("Save the replay").into());
    }
    let q = row(ui, &mut a, g::PICTURE, None, tr("Screenshot"), &with("PrtScn", tr("the whole screen").into()), Act::Picture);
    ui.p.icon(g::CAMERA, rect(q.right() - 24.0, q.y, 24.0, q.h), 16.0, c.dim);
    let q = row(ui, &mut a, g::MIC, cfg.mic.then_some(c.accent), tr("Microphone"), &with("M", if cfg.mic { tr("On") } else { tr("Off") }.into()), Act::CaptureMic);
    switch(ui, q, cfg.mic);
    a.cut_top(8.0);

    let mut h = a.cut_top(30.0);
    h.cut_left(4.0);
    ui.icon_button(h.cut_right(32.0).center(30.0, 30.0), g::FOLDER, tr("Open the folder"), Act::CaptureFolder).tip = Some(tr("Open the folder").into());
    ui.text(tr("Gallery"), h, 12.5, 600, c.dim);
    let r = a.cut_top(THUMB);
    if st.capture.films.is_empty() {
        ui.p.fill(r, 12.0, c.card);
        ui.center(tr("Recordings and screenshots appear here"), r, 12.5, 400, c.faint);
    } else {
        for (f, r) in st.capture.films.iter().zip(r.columns(3, 8.0)) {
            ui.p.fill(r, 12.0, c.card);
            if let Some(b) = st.icon(&format!("preview:{f}")) {
                ui.p.image(&b, r, 12.0, 1.0);
            }
            if f.to_lowercase().ends_with(".mp4") {
                ui.p.circle(r.cx(), r.cy(), 13.0, smooth_core::color::Color::BLACK.alpha(0.5));
                ui.p.icon(g::PLAY, r, 11.0, smooth_core::color::Color::WHITE);
            }
            let name = smooth_platform::util::file_stem(f);
            ui.spot(r, &name, 12.0, Act::Url(f.clone())).tip = Some(name.clone());
        }
    }
    a.cut_top(14.0);

    ui.text(tr("Statistics"), a.cut_top(26.0).inset(4.0, 0.0), 12.5, 600, c.dim);
    let s = &st.stats;
    let part = |a: u64, b: u64| if b > 0 { a as f32 / b as f32 } else { 0.0 };
    let card = s.gpu.unwrap_or_default();
    let gauges = [
        (tr("Processor"), s.cpu, percent((s.cpu * 100.0).round() as u8)),
        (tr("Graphics"), card.load, if s.gpu.is_some() { percent((card.load * 100.0).round() as u8) } else { "–".into() }),
        (tr("Memory"), part(s.mem_used, s.mem_total), bytes(s.mem_used)),
        (tr("Video memory"), part(card.used, card.total), if s.gpu.is_some() { bytes(card.used) } else { "–".into() }),
    ];
    for two in gauges.chunks(2) {
        for ((name, v, words), r) in two.iter().zip(a.cut_top(42.0).columns(2, 8.0)) {
            ui.p.fill(r, 12.0, c.card);
            let q = r.inset(11.0, 0.0);
            let line = rect(q.x, r.y + 7.0, q.w, 18.0);
            let w = ui.p.measure(words, 12.5, 600);
            ui.text(name, rect(line.x, line.y, line.w - w - 6.0, line.h), 12.0, 400, c.dim);
            ui.right(words, line, 12.5, 600, c.text);
            let bar = rect(q.x, r.bottom() - 11.0, q.w, 4.0);
            ui.p.fill(bar, 2.0, c.track);
            ui.p.fill(rect(bar.x, bar.y, (bar.w * v.clamp(0.0, 1.0)).max(4.0), 4.0), 2.0, if *v > 0.9 { c.warn } else { c.accent });
        }
        a.cut_top(8.0);
    }
}

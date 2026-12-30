//! A file seen from up close, and what can be done with it.
use crate::icons::BIG;
use crate::state::*;
use crate::ui::*;
use smooth_core::i18n::tr;
use smooth_core::rect;

const PAD: f32 = 20.0;
const LINE: f32 = 36.0;

pub fn size(ctx: Ctx) -> (f32, f32) {
    (860.0f32.min(ctx.w - 24.0), 560.0f32.min(ctx.h - 24.0))
}
pub fn draw(ui: &mut Ui, path: &str) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    let mut side = a.cut_right(236.0);
    a.cut_right(18.0);
    ui.p.fill(a, 18.0, c.well);
    let inner = a.inset(16.0, 14.0);
    let empty = (None, String::new());
    let (text, about) = st.glance.as_ref().unwrap_or(&empty);
    match text {
        Some(t) => {
            ui.p.clip(inner);
            ui.para(t, inner, 12.5, c.text);
            ui.p.unclip();
        }
        None => {
            if let Some(b) = st.icon(&format!("{BIG}{path}")) {
                let (w, h) = (b.w as f32, b.h as f32);
                let k = (inner.w / w).min(inner.h / h).min(1.5);
                ui.p.image(&b, inner.center((w * k).round(), (h * k).round()), 6.0, 1.0);
            }
        }
    }
    let mut head = side.cut_top(32.0);
    ui.icon_button(head.cut_right(32.0), g::CLOSE, tr("Close"), Act::Close);
    ui.text(about, head, 12.5, 400, c.dim);
    side.cut_top(8.0);
    ui.field(side.cut_top(38.0), Field::Rename, tr("Name"), None, 13.5);
    side.cut_top(10.0);
    let changed = path.rsplit('\\').next() != Some(st.draft(Field::Rename).trim());
    let r = side.cut_top(38.0);
    if changed {
        ui.button(r, Some(g::EDIT), tr("Rename"), Kind::Primary, Act::Submit(Field::Rename));
    } else {
        ui.button(r, None, tr("Open"), Kind::Primary, Act::Url(path.into()));
    }
    side.cut_top(8.0);
    for (gl, l, act) in crate::search::with_file(path) {
        if matches!(act, Act::Open(_)) || l == tr("Rename") || side.h < LINE {
            continue;
        }
        let mut r = side.cut_top(LINE).inset(0.0, 1.0);
        let bad = gl == g::DELETE;
        ui.spot(r, l, 10.0, act);
        r.cut_left(10.0);
        ui.p.icon(gl, r.cut_left(18.0), 14.0, if bad { c.bad } else { c.dim });
        r.cut_left(10.0);
        ui.text(l, rect(r.x, r.y, r.w, r.h), 13.0, 400, if bad { c.bad } else { c.text });
    }
}

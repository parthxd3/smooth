//! The panels that open above the smaller islands.
use super::bar::*;
use crate::state::*;
use crate::ui::*;
use smooth_core::config::{Count, Island, Seat};
use smooth_core::date::{Date, DAY};
use smooth_core::i18n::{capital, plural, span, tr, weekday, weekday_short};
use smooth_core::usage::{seats, Plan, Window};
use smooth_core::{rect, Rect};
use smooth_platform::media::{Button, Cmd, Player};
use smooth_platform::wins::Win;

const PAD: f32 = 18.0;
const TOP: usize = 6;
const TRANSPORT: f32 = 44.0;
/// Days of the forecast.
const DAYS: usize = 7;
/// One drive in the list of disks.
const DISK: f32 = 86.0;
/// One window among those of an app.
pub const PREVIEW: (f32, f32) = (230.0, 170.0);

pub fn size(st: &State, ctx: Ctx, w: &What) -> (f32, f32) {
    let max = ctx.h - 90.0;
    match w {
        What::Weather => {
            let w = st.weather.as_ref();
            let days = w.map_or(5, |w| w.days.len().clamp(1, DAYS)) as f32;
            let more = w.is_some_and(|w| w.sun.is_some() || w.uv.is_some());
            (400.0, 241.0 + days * 27.0 + if more { 24.0 } else { 0.0 })
        }
        What::Windows(id) => {
            let n = st.windows_on(id, ctx.monitor).len().max(1);
            let cols = n.min(4) as f32;
            let keys = if preview_player(st, id).is_some() { TRANSPORT } else { 0.0 };
            (cols * 236.0 + 20.0, (n.div_ceil(4) as f32 * 176.0 + 20.0 + keys).min(max))
        }
        What::Widget(i) => match i {
            // Six rows while the list is on its way, so the panel does not jump twice.
            Island::Memory | Island::Cpu => {
                let n = if st.top.is_empty() { TOP } else { hungry(st, *i == Island::Memory).count().max(1) };
                let cores = if *i == Island::Cpu { core_rows(cores(st)) as f32 * CORE + 22.0 } else { 0.0 };
                (340.0, PAD * 2.0 + 30.0 + 92.0 + cores + 34.0 + n as f32 * 38.0)
            }
            Island::Network => (340.0, PAD * 2.0 + 30.0 + 150.0 + 66.0 + 44.0 + if st.ip.is_empty() { 0.0 } else { 44.0 }),
            Island::Disk => (340.0, PAD * 2.0 + 34.0 + st.stats.disks.len().max(1) as f32 * DISK + 40.0),
            Island::Ai => (404.0, (PAD * 2.0 + 34.0 + if plans(st).next().is_none() { 210.0 } else { plans_height(st) - 10.0 }).min(max).min(620.0)),
            Island::Github => (400.0, 286.0),
            Island::ScreenTime => {
                let n = st.screen.top(st.today().add(st.screen_day), 6).len().max(1);
                (350.0, PAD * 2.0 + 40.0 + 60.0 + 118.0 + 8.0 + n as f32 * 38.0)
            }
            Island::Wallpaper => (440.0, 460.0f32.min(max)),
            Island::Agenda => {
                let list = st.upcoming();
                let days = [false, true].iter().filter(|l| list.iter().any(|e| e.0 == **l)).count();
                (340.0, PAD * 2.0 + 30.0 + if list.is_empty() { 130.0 } else { days as f32 * 28.0 + list.len() as f32 * 46.0 })
            }
            Island::Battery => (
                380.0,
                PAD * 2.0
                    + 30.0
                    + if st.battery.is_some() { 76.0 + 108.0 } else { 76.0 }
                    + if st.busiest.is_empty() { 0.0 } else { 40.0 + st.busiest.len() as f32 * 28.0 }
                    + if st.mode.is_some() { 28.0 + 40.0 + 12.0 } else { 0.0 }
                    + 36.0,
            ),
            Island::Apps => {
                let n = st.tasks_on(ctx.monitor).len().saturating_sub(ctx.apps).max(1);
                (n.min(5) as f32 * 84.0 + 24.0, (n.div_ceil(5) as f32 * 86.0 + 24.0).min(max))
            }
            Island::Board => (376.0, (PAD * 2.0 + 30.0 + BOARD_TALL).min(max)),
            _ => (300.0, 200.0),
        },
        _ => (300.0, 200.0),
    }
}

/// What is under the heading of the whiteboard's panel.
const BOARD_TALL: f32 = 2.0 * 46.0 + 8.0 + 2.0 * 40.0 + 2.0 * 42.0 + 66.0 + 4.0 * 38.0;
/// The whiteboard: open it, and choose what it draws with and on.
fn board(ui: &mut Ui, mut a: Rect) {
    use crate::board::*;
    use smooth_core::board::{ink, Ground, Options, Paper, Style, Tool, INKS, WIDTHS};
    let (o, c) = (ui.st.board.clone(), ui.c);
    let with = |f: &dyn Fn(&mut Options)| {
        let mut o = o.clone();
        f(&mut o);
        Act::Draw(o)
    };
    title(ui, &mut a, tr("Whiteboard"), "", Some(Page::Bar));
    ui.button(a.cut_top(46.0).inset(0.0, 4.0), Some(g::BOARD), tr("Open the whiteboard"), Kind::Primary, Act::Board(false));
    ui.button(a.cut_top(46.0).inset(0.0, 4.0), Some(g::EDIT), tr("Draw on the screen"), Kind::Normal, Act::Board(true));
    a.cut_top(8.0);
    // Without words on them, they say what they are when pointed at.
    let pick = |ui: &mut Ui, r: Rect, on: bool, label: &str, act: Act| {
        let s = ui.spot(r, label, 10.0, act);
        s.role = Role::Radio(on);
        s.tip = Some(label.to_string());
    };
    let half = Tool::ALL.len().div_ceil(2);
    let rows: Vec<Rect> = (0..2).flat_map(|_| a.cut_top(40.0).inset(0.0, 2.0).columns(half, 0.0)).collect();
    for (t, r) in Tool::ALL.into_iter().zip(rows) {
        let (on, r) = (o.tool == t, r.inset(1.0, 1.0));
        if on {
            ui.p.fill(r, 10.0, c.accent);
        }
        tool_icon(ui.p, t, r, if on { c.on_accent } else { c.text });
        pick(ui, r, on, tool_name(t), with(&|o| o.tool = t));
    }
    let mut row = a.cut_top(42.0).inset(0.0, 5.0);
    let widths = row.cut_right(5.0 * 26.0);
    for (n, r) in (0..INKS).zip(row.columns(INKS as usize, 0.0)) {
        let dark = o.ground.dark();
        ink_icon(ui.p, &c, ink(n, dark), o.ink == n, r);
        pick(ui, r, o.ink == n, ink_name(n, dark), with(&|o| o.ink = n));
    }
    for (n, r) in (0u8..).zip(widths.columns(WIDTHS.len(), 0.0)) {
        let on = o.width == n;
        if on {
            ui.p.fill(r.inset(0.5, 0.5), 9.0, c.accent);
        }
        width_icon(ui.p, n, r, if on { c.on_accent } else { c.text });
        pick(ui, r, on, &format!("{} {}", tr("Thickness"), n + 1), with(&|o| o.width = n));
    }
    let mut row = a.cut_top(42.0).inset(0.0, 5.0);
    let styles = row.cut_right(4.0 * 34.0);
    let sign = |ui: &mut Ui, r: Rect, on: bool| {
        if on {
            ui.p.fill(r.inset(0.5, 0.5), 9.0, c.accent);
        }
        if on {
            c.on_accent
        } else {
            c.text
        }
    };
    for (n, r) in Paper::ALL.into_iter().zip(row.columns(Paper::ALL.len(), 0.0)) {
        let r = r.center(32.0, 32.0);
        let col = sign(ui, r, o.paper == n);
        paper_icon(ui.p, n, r, col);
        pick(ui, r, o.paper == n, &format!("{}: {}", tr("Paper"), paper_name(n)), with(&|o| o.paper = n));
    }
    for (n, r) in Style::ALL.into_iter().zip(styles.columns(Style::ALL.len(), 0.0)) {
        let col = sign(ui, r, o.style == n);
        style_icon(ui.p, n, r, col);
        pick(ui, r, o.style == n, style_name(n), with(&|o| o.style = n));
    }
    let ground: Vec<_> = Ground::ALL.into_iter().map(|g| (ground_name(g).to_string(), o.ground == g, with(&|o| o.ground = g))).collect();
    let mut r = a.cut_top(66.0);
    ui.text(tr("Board"), r.cut_top(24.0), 12.5, 400, c.dim);
    ui.segments(r.cut_top(36.0), &ground);
    let all = [
        (tr("Neat shapes"), o.neat, with(&|o| o.neat ^= true)),
        (tr("Steady hand"), o.steady, with(&|o| o.steady ^= true)),
        (tr("Fill shapes"), o.fill, with(&|o| o.fill ^= true)),
        (tr("Solve maths"), o.maths, with(&|o| o.maths ^= true)),
    ];
    for (label, on, act) in all {
        let r = a.cut_top(38.0);
        ui.text(label, r, 13.0, 400, c.text);
        ui.toggle(r, 0.0, 10.0, on, label, act);
    }
}

/// How wide the text of a quick note is: the panel without its edges, the edges of the card and the cross.
const JOT_W: f32 = 340.0 - 2.0 * PAD - 52.0;
/// The height a quick note takes with the gap under it.
fn jot_height(sh: &smooth_compose::painter::Shared, s: &str) -> f32 {
    sh.measure(s, 12.5, 400, Some(JOT_W)).1.ceil() + 24.0
}
/// The panel of the quick notes. It is as tall as what is written, so it measures the notes.
pub fn jots_size(st: &State, sh: &smooth_compose::painter::Shared, ctx: Ctx) -> (f32, f32) {
    let notes = if st.jots.is_empty() { 130.0 } else { st.jots.iter().map(|s| jot_height(sh, s)).sum() };
    (340.0, (PAD * 2.0 + 30.0 + 46.0 + notes).min(ctx.h - 90.0).min(560.0))
}

/// The height of a row of processors.
const CORE: f32 = 40.0;
/// How many logical processors there are bars for. Known before the first measurement, so the panel opens in its size.
fn cores(st: &State) -> usize {
    if st.stats.cores.is_empty() {
        std::thread::available_parallelism().map_or(1, |n| n.get()).min(64)
    } else {
        st.stats.cores.len()
    }
}
fn core_rows(n: usize) -> usize {
    n.div_ceil(32).max(1)
}

/// The heading of a panel. With a page, a gear leads to the settings of what the panel shows.
/// Returns where the text on the right begins.
fn title(ui: &mut Ui, a: &mut Rect, s: &str, right: &str, page: Option<Page>) -> f32 {
    let mut h = a.cut_top(24.0);
    a.cut_top(6.0);
    if let Some(p) = page {
        let gear = h.cut_right(26.0);
        ui.icon_button(rect(gear.x, gear.y - 3.0, 30.0, 30.0), g::SETTINGS, tr("Settings"), Act::Open(What::Settings(p)));
        h.cut_right(4.0);
    }
    let w = ui.p.measure(right, 12.5, 400) + 4.0;
    let r = h.cut_right(w);
    ui.right(right, r, 12.5, 400, ui.c.dim);
    ui.text(s, h, 15.0, 600, ui.c.text);
    r.x
}

pub fn draw(ui: &mut Ui, w: &What) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    let i = match w {
        What::Weather => return weather(ui, a),
        What::Windows(id) => return app_windows(ui, id),
        What::Carried(h) => {
            if let Some(w) = st.wins.iter().find(|w| w.hwnd == *h) {
                preview(ui, w, ui.p.area(), false, None);
            }
            return;
        }
        What::Widget(i) => *i,
        _ => return,
    };
    match i {
        Island::Memory => {
            let s = &st.stats;
            let v = if s.mem_total > 0 { s.mem_used as f32 / s.mem_total as f32 } else { 0.0 };
            title(ui, &mut a, tr("Memory"), &format!("{} / {}", bytes(s.mem_used), bytes(s.mem_total)), Some(Page::Bar));
            big(ui, &mut a, v, tr("in use"));
            top(ui, a, true);
        }
        Island::Cpu => {
            let threads = std::thread::available_parallelism().map_or(String::new(), |n| tr("Threads: {}").replace("{}", &n.to_string()));
            title(ui, &mut a, tr("Processor"), &threads, Some(Page::Bar));
            let mut r = a.cut_top(80.0);
            a.cut_top(12.0);
            ui.card(r);
            r = r.inset(14.0, 12.0);
            ui.text(&percent(st.stats.cpu), r.cut_left(86.0), 26.0, 600, c.text);
            let mut h: Vec<f32> = st.cpu.iter().copied().collect();
            while h.len() < 60 {
                h.insert(0, 0.0);
            }
            ui.p.chart(r, &h, 2.0, load_color(&c, st.stats.cpu), true);
            // Each logical processor: one busy core does not show in the average of twenty.
            let n = cores(st);
            let rows = core_rows(n);
            let mut card = a.cut_top(rows as f32 * CORE + 10.0);
            a.cut_top(12.0);
            ui.card(card);
            card = card.inset(12.0, 5.0);
            let per = n.div_ceil(rows);
            for row in 0..rows {
                let line = card.cut_top(CORE).inset(0.0, 5.0);
                let step = line.w / per as f32;
                let w = (step - 3.0).clamp(2.0, 14.0);
                for k in 0..per.min(n - row * per) {
                    let load = st.stats.cores.get(row * per + k).copied().unwrap_or(0.0).clamp(0.0, 1.0);
                    let bar = rect(line.x + step * k as f32 + (step - w) / 2.0, line.y, w, line.h);
                    ui.p.fill(bar, w / 2.0, c.track);
                    // Never less than a dot, so an idle core is still a core.
                    let h = (bar.h * load).max(w);
                    ui.p.fill(rect(bar.x, bar.bottom() - h, w, h), w / 2.0, if load < 0.02 { c.faint } else { load_color(&c, load) });
                }
            }
            top(ui, a, false);
        }
        Island::Network => {
            let x = title(ui, &mut a, tr("Network"), if st.net.name.is_empty() { tr("Not connected") } else { &st.net.name }, Some(Page::Bar));
            // How good the connection is, beside its name.
            ui.p.icon(net_glyph(st), rect(x - 22.0, a.y - 30.0, 18.0, 24.0), 13.0, c.dim);
            let r = a.cut_top(138.0);
            a.cut_top(12.0);
            ui.card(r);
            let peak = st.traffic.iter().flat_map(|t| [t.0, t.1]).fold(64.0 * 1024.0, f32::max);
            for (k, col) in [(0, c.accent), (1, c.good)] {
                let mut h: Vec<f32> = st.traffic.iter().map(|t| if k == 0 { t.0 } else { t.1 } / peak).collect();
                while h.len() < 60 {
                    h.insert(0, 0.0);
                }
                ui.p.chart(r.inset(12.0, 16.0), &h, 2.0, col, k == 0);
            }
            ui.right(&speed(peak as f64), rect(r.x, r.y + 5.0, r.w - 10.0, 14.0), 10.5, 400, c.faint);
            for (r, (l, v, col)) in a.cut_top(54.0).columns(2, 10.0).into_iter().zip([(tr("Download"), st.stats.down, c.accent), (tr("Upload"), st.stats.up, c.good)]) {
                ui.card(r);
                ui.p.circle(r.x + 17.0, r.y + 21.0, 4.0, col);
                ui.text(l, rect(r.x + 28.0, r.y + 11.0, r.w - 34.0, 18.0), 12.0, 400, c.dim);
                ui.text(&speed(v), rect(r.x + 14.0, r.y + 31.0, r.w - 20.0, 22.0), 15.0, 600, c.text);
            }
            // What went through since Smooth started: Windows counts on while nobody looks.
            a.cut_top(10.0);
            let r = a.cut_top(34.0);
            ui.card(r);
            let total = format!("↓ {}   ↑ {}", bytes(st.stats.down_total), bytes(st.stats.up_total));
            let w = ui.p.measure(&total, 12.5, 600) + 4.0;
            ui.right(&total, rect(r.right() - 14.0 - w, r.y, w, r.h), 12.5, 600, c.text);
            ui.text(tr("This session"), rect(r.x + 14.0, r.y, r.w - 34.0 - w, r.h), 12.0, 400, c.dim);
            if !st.ip.is_empty() {
                let r = rect(a.x, a.bottom() - 34.0, a.w, 34.0);
                ui.card(r);
                ui.text(tr("IP address"), rect(r.x + 14.0, r.y, r.w / 2.0, r.h), 12.0, 400, c.dim);
                ui.right(&st.ip, rect(r.x + r.w / 2.0, r.y, r.w / 2.0 - 38.0, r.h), 12.5, 600, c.text);
                ui.p.icon(g::COPY, rect(r.right() - 34.0, r.y, 26.0, r.h), 13.0, c.faint);
                ui.spot(r, tr("IP address"), 16.0, Act::Copy(st.ip.clone())).detail = st.ip.clone();
            }
        }
        Island::Disk => {
            title(ui, &mut a, tr("Disks"), "", Some(Page::Bar));
            a.cut_top(4.0);
            for d in &st.stats.disks {
                let r = a.cut_top(DISK).inset(0.0, 4.0);
                ui.card(r);
                let mut q = r.inset(14.0, 11.0);
                let name = if d.label.is_empty() { format!("{} {}:", tr("Disk"), d.letter) } else { format!("{} ({}:)", d.label, d.letter) };
                let mut t = q.cut_top(20.0);
                if st.drives.iter().any(|x| x.letters.contains(&d.letter)) {
                    t.cut_left(26.0);
                }
                // How much is free, and of how much.
                let free = format!("{} / {}", tr("{} free").replace("{}", &bytes(d.free)), bytes(d.total));
                let w = ui.p.measure(&free, 12.0, 400) + 6.0;
                ui.right(&free, t.cut_right(w.min(t.w - 40.0)), 12.0, 400, c.dim);
                ui.text(&name, t, 13.0, 600, c.text);
                let v = 1.0 - d.free as f32 / d.total.max(1) as f32;
                let mut foot = rect(q.x, q.bottom() - 15.0, q.w, 16.0);
                ui.right(&percent(v), foot.cut_right(40.0), 11.5, 600, if v > 0.8 { load_color(&c, v) } else { c.dim });
                ui.text(&tr("{} active").replace("{}", &percent(d.busy)), foot, 11.5, 400, c.faint);
                let b = rect(q.x, q.y + 6.0, q.w, 7.0);
                ui.p.fill(b, 3.5, load_track(&c, v));
                ui.p.fill(rect(b.x, b.y, (b.w * v).max(7.0), b.h), 3.5, load_color(&c, v));
                ui.spot(r, &name, 16.0, Act::Url(format!("{}:\\", d.letter)));
                if let Some(x) = st.drives.iter().find(|x| x.letters.contains(&d.letter)).cloned() {
                    ui.icon_button(rect(r.x + 8.0, r.y + 5.0, 28.0, 28.0), g::EJECT, tr("Unplug safely"), deed(move |a| a.eject(x.clone()))).tip = Some(tr("Unplug safely").into());
                }
            }
            a.cut_top(6.0);
            ui.button(a.cut_top(34.0), None, tr("Free up space"), Kind::Normal, Act::Url("ms-settings:storagesense".into()));
        }
        Island::Agenda => {
            title(ui, &mut a, tr("Agenda"), &smooth_core::i18n::long_date(st.today()), Some(Page::Feeds));
            let list = st.upcoming();
            if list.is_empty() {
                ui.empty(a, g::CALENDAR, tr("Nothing planned"), "");
            }
            for later in [false, true] {
                if !list.iter().any(|e| e.0 == later) {
                    continue;
                }
                ui.text(if later { tr("Tomorrow") } else { tr("Today") }, a.cut_top(28.0).inset(4.0, 0.0), 12.5, 600, c.dim);
                for (_, at, whole, what, place) in list.iter().filter(|e| e.0 == later) {
                    let r = a.cut_top(46.0).inset(0.0, 3.0);
                    ui.card(r);
                    let mut q = r.inset(14.0, 0.0);
                    let when = if *whole { tr("All day").to_string() } else { st.clock(smooth_core::date::minutes(*at)) };
                    let w = (ui.p.measure(&when, 12.5, 600) + 14.0).max(70.0);
                    ui.text(&when, q.cut_left(w), 12.5, 600, c.accent);
                    if place.is_empty() {
                        ui.text(what, q, 13.0, 600, c.text);
                    } else {
                        ui.text(what, rect(q.x, q.cy() - 17.0, q.w, 18.0), 13.0, 600, c.text);
                        ui.text(place, rect(q.x, q.cy() + 1.0, q.w, 16.0), 11.5, 400, c.dim);
                    }
                    // The day itself, with all of it, is in the home panel.
                    ui.spot(r, what, 16.0, Act::Open(What::Home)).detail = when;
                }
            }
        }
        Island::Battery => {
            title(ui, &mut a, tr("Battery"), "", None);
            match &st.battery {
                Some(b) => {
                    let mut r = a.cut_top(64.0);
                    a.cut_top(12.0);
                    ui.card(r);
                    r = r.inset(16.0, 0.0);
                    let ring = r.cut_left(44.0);
                    let col = if b.percent <= 15 && !b.plugged { c.bad } else { c.good };
                    ui.p.ring(ring.cx(), ring.cy(), 18.0, 4.5, b.percent as f32 / 100.0, col, c.track);
                    r.cut_left(12.0);
                    ui.text(&smooth_core::i18n::percent(b.percent), rect(r.x, r.cy() - 21.0, r.w, 22.0), 17.0, 600, c.text);
                    let sub = if b.charging {
                        tr("Charging").to_string()
                    } else if b.plugged {
                        tr("Plugged in").to_string()
                    } else {
                        b.minutes.map_or(tr("On battery").to_string(), |m| tr("{} left").replace("{}", &span(m as i64 * 60)))
                    };
                    ui.text(&sub, rect(r.x, r.cy() + 2.0, r.w, 18.0), 12.5, 400, c.dim);
                    // How the charge went, from when Smooth first saw it until now.
                    let r = a.cut_top(96.0);
                    a.cut_top(12.0);
                    ui.card(r);
                    let (levels, from) = st.charge_history();
                    ui.p.chart(rect(r.x + 12.0, r.y + 12.0, r.w - 24.0, r.h - 38.0), &levels, 2.0, col, true);
                    let foot = rect(r.x + 14.0, r.bottom() - 22.0, r.w - 28.0, 16.0);
                    ui.text(&st.clock(smooth_core::date::minutes(from)), foot, 10.5, 400, c.faint);
                    ui.right(&st.clock(smooth_core::date::minutes(st.now)), foot, 10.5, 400, c.faint);
                }
                None => {
                    let r = a.cut_top(64.0);
                    a.cut_top(12.0);
                    ui.card(r);
                    ui.center(tr("This computer has no battery"), r, 13.0, 400, c.dim);
                }
            }
            if !st.busiest.is_empty() {
                ui.text(tr("Busiest since unplugged"), a.cut_top(28.0).inset(4.0, 0.0), 12.5, 600, c.dim);
                for (exe, part) in &st.busiest {
                    let mut r = a.cut_top(28.0).inset(4.0, 0.0);
                    ui.picture(&IconRef::App(exe.clone()), r.cut_left(24.0).center(20.0, 20.0));
                    r.cut_left(10.0);
                    ui.right(&percent(*part), r.cut_right(48.0), 12.5, 600, c.dim);
                    ui.text(&st.app_name(exe), r, 13.0, 400, c.text);
                }
                a.cut_top(12.0);
            }
            if let Some(m) = st.mode {
                use smooth_platform::power::Mode;
                ui.text(tr("Mode"), a.cut_top(28.0).inset(4.0, 0.0), 12.5, 600, c.dim);
                let items: Vec<_> = [Mode::Efficiency, Mode::Balanced, Mode::Performance].into_iter().map(|x| (super::quick::mode_name(x).to_string(), x == m, Act::Mode(x))).collect();
                ui.segments(a.cut_top(40.0), &items);
                a.cut_top(12.0);
            }
            ui.button(a.cut_top(36.0), None, tr("Power settings"), Kind::Normal, Act::Url("ms-settings:powersleep".into()));
        }
        Island::Board => board(ui, a),
        Island::Jots => {
            title(ui, &mut a, tr("Quick notes"), &if st.jots.is_empty() { String::new() } else { st.jots.len().to_string() }, None);
            ui.field(a.cut_top(36.0), Field::Jot, tr("Write a note"), Some(g::ADD), 13.0);
            a.cut_top(10.0);
            if st.jots.is_empty() {
                ui.empty(a, g::EDIT, tr("Nothing here yet"), "");
            } else {
                let sh = ui.p.shared();
                ui.out.body = Some((a, st.jots.iter().map(|s| jot_height(sh, s)).sum()));
            }
        }
        Island::Ai => limits(ui, a),
        Island::Github => github(ui, a),
        Island::ScreenTime => screen(ui, a),
        Island::Wallpaper => {
            title(ui, &mut a, tr("Wallpaper"), "", None);
            a.cut_top(4.0);
            let foot = a.cut_bottom(34.0);
            a.cut_bottom(10.0);
            ui.button(foot, None, tr("Personalisation"), Kind::Normal, Act::Url("ms-settings:personalization-background".into()));
            ui.out.body = Some((a, st.wallpapers.len().div_ceil(3) as f32 * 88.0));
        }
        Island::Apps => {
            let tasks = st.tasks_on(ui.ctx.monitor);
            let rest = &tasks[ui.ctx.apps.min(tasks.len())..];
            for (n, t) in rest.iter().enumerate() {
                let r = rect(12.0 + (n % 5) as f32 * 84.0, 12.0 + (n / 5) as f32 * 86.0, 84.0, 86.0).inset(2.0, 2.0);
                let name = st.app_name(&t.id);
                let s = ui.spot(r, &name, 14.0, Act::App(t.id.clone()));
                s.alt = Act::Open(What::Menu(Menu::App(t.id.clone())));
                ui.picture(&IconRef::App(t.id.clone()), rect(r.cx() - 18.0, r.y + 12.0, 36.0, 36.0));
                ui.center(&name, rect(r.x + 4.0, r.bottom() - 26.0, r.w - 8.0, 18.0), 11.5, 400, c.text);
                if !t.windows.is_empty() {
                    let col = if st.alert(t) { c.warn } else { c.accent };
                    ui.p.fill(rect(r.cx() - 3.0, r.y + 51.0, 6.0, 3.0), 1.5, col);
                }
            }
        }
        _ => {}
    }
}

fn big(ui: &mut Ui, a: &mut Rect, v: f32, what: &str) {
    let c = ui.c;
    let r = a.cut_top(80.0);
    a.cut_top(12.0);
    ui.card(r);
    let mut q = r.inset(16.0, 0.0);
    let ring = q.cut_left(56.0);
    ui.p.ring(ring.cx(), ring.cy(), 24.0, 6.0, v, load_color(&c, v), c.track);
    q.cut_left(16.0);
    ui.text(&percent(v), rect(q.x, q.cy() - 25.0, q.w, 32.0), 26.0, 600, c.text);
    ui.text(what, rect(q.x, q.cy() + 7.0, q.w, 18.0), 12.5, 400, c.dim);
}

/// Small loads with a digit after the point, or everything would be 0%.
fn share(v: f32) -> String {
    let p = v * 100.0;
    let s = if p < 0.95 { format!("{p:.1}") } else { format!("{p:.0}") };
    smooth_core::i18n::percent(if smooth_core::i18n::decimal_comma() { s.replace('.', ",") } else { s })
}
/// Memory of a program: whole megabytes say enough, `80.0 MB` beside `900 MB` only looks uneven.
fn memory_of(n: u64) -> String {
    if n < 1 << 30 {
        format!("{} {}", n >> 20, tr("MB"))
    } else {
        bytes(n)
    }
}
/// The programs worth a row. One that does nothing at all is not among those that work the hardest.
fn hungry(st: &State, memory: bool) -> impl Iterator<Item = &smooth_platform::stats::Process> {
    st.top.iter().filter(move |p| memory || p.cpu >= 0.0005).take(TOP)
}
fn top(ui: &mut Ui, mut a: Rect, memory: bool) {
    let (st, c) = (ui.st, ui.c);
    ui.text(if memory { tr("Takes the most memory") } else { tr("Works the hardest") }, a.cut_top(28.0), 12.5, 600, c.dim);
    a.cut_top(6.0);
    for p in hungry(st, memory) {
        let row = a.cut_top(38.0);
        let mut r = row;
        ui.picture(&IconRef::App(p.exe.clone()), r.cut_left(26.0).center(24.0, 24.0));
        r.cut_left(10.0);
        let value = if memory { memory_of(p.memory) } else { share(p.cpu) };
        ui.right(&value, r.cut_right(74.0), 12.5, 600, c.text);
        let name = st.app_name(&p.exe);
        ui.text(&name, r, 13.0, 400, c.text);
        // Where it is, and a way to end it.
        let menu = Act::Open(What::Menu(Menu::Process(p.exe.clone())));
        let s = ui.spot(rect(row.x - 8.0, row.y + 1.0, row.w + 16.0, row.h - 2.0), &name, 10.0, menu.clone());
        s.alt = menu;
        s.detail = value;
    }
}

fn weather(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let Some(w) = &st.weather else { return };
    let town = st.cfg.weather.town.as_ref().map_or("", |t| t.name.as_str());
    let mut h = a.cut_top(64.0);
    ui.p.text(sky_glyph(w.sky, w.day), h.cut_left(60.0), Ui::style(42.0, 400, c.text, smooth_compose::Align::Left));
    h.cut_left(8.0);
    ui.text(&degrees(st, w.temp), h.cut_left(84.0), 38.0, 600, c.text);
    ui.right(town, rect(h.x, h.y + 10.0, h.w, 22.0), 15.0, 600, c.text);
    ui.right(sky_name(w.sky), rect(h.x, h.y + 32.0, h.w, 18.0), 12.5, 400, c.dim);
    // The town is where to choose another one.
    let tw = ui.p.measure(town, 15.0, 600).max(ui.p.measure(sky_name(w.sky), 12.5, 400)) + 16.0;
    ui.spot(rect(h.right() - tw + 8.0, h.y + 6.0, tw, 48.0), tr("Settings"), 12.0, Act::Open(What::Settings(Page::Feeds)));
    a.cut_top(8.0);
    // Two rows of facts in three columns. A column is as wide as its longer fact, so that long words of one
    // language do not take the place of the value.
    let mut facts = vec![[(tr("Feels like"), degrees(st, w.feels)), (tr("Wind"), format!("{:.0} {}", w.wind, tr("km/h"))), (tr("Humidity"), smooth_core::i18n::percent(w.humidity.round()))]];
    if w.sun.is_some() || w.uv.is_some() {
        let (up, down) = w.sun.map_or((String::new(), String::new()), |s| (st.clock(s.0), st.clock(s.1)));
        facts.push([(tr("Sunrise"), up), (tr("Sunset"), down), (tr("UV index"), w.uv.map_or(String::new(), |u| format!("{:.0}", u.max(0.0))))]);
    }
    let wide = |ui: &Ui, f: &(&str, String)| ui.p.measure(f.0, 12.0, 400) + 5.0 + ui.p.measure(&f.1, 12.0, 600) + 2.0;
    let cols: Vec<f32> = (0..3).map(|i| facts.iter().map(|row| wide(ui, &row[i])).fold(0.0, f32::max)).collect();
    let gap = ((a.w - cols.iter().sum::<f32>()) / 2.0).max(4.0);
    for row in &facts {
        let mut r = a.cut_top(24.0);
        for (i, (l, v)) in row.iter().enumerate() {
            let q = r.cut_left(cols[i]);
            r.cut_left(gap);
            if v.is_empty() {
                continue;
            }
            let lw = ui.p.measure(l, 12.0, 400) + 5.0;
            ui.text(l, q, 12.0, 400, c.faint);
            ui.text(v, rect(q.x + lw, q.y, q.w - lw + 2.0, q.h), 12.0, 600, c.dim);
        }
    }
    a.cut_top(10.0);
    let hours = a.cut_top(92.0);
    ui.card(hours);
    for (r, (h, t, s, rain)) in hours.inset(8.0, 8.0).columns(7, 0.0).into_iter().zip(w.hours.iter().step_by(2)) {
        ui.center(&st.clock(*h as i64 * 60), rect(r.x, r.y, r.w, 16.0), 10.8, 400, c.faint);
        ui.p.text(sky_glyph(*s, (6..21).contains(h)), rect(r.x, r.y + 18.0, r.w, 24.0), Ui::style(17.0, 400, c.text, smooth_compose::Align::Center));
        ui.center(&degrees(st, *t), rect(r.x, r.y + 43.0, r.w, 18.0), 13.0, 600, c.text);
        ui.center(&if *rain >= 10.0 { smooth_core::i18n::percent(rain.round()) } else { String::new() }, rect(r.x, r.y + 61.0, r.w, 14.0), 10.5, 400, c.accent);
    }
    a.cut_top(10.0);
    let (lo, hi) = w.days.iter().take(DAYS).fold((f32::MAX, f32::MIN), |m, d| (m.0.min(d.1), m.1.max(d.2)));
    for (n, (d, l, h, s)) in w.days.iter().take(DAYS).enumerate() {
        let mut r = a.cut_top(27.0);
        let name = if n == 0 { tr("Today").to_string() } else { capital(weekday(d.weekday())) };
        ui.text(&name, r.cut_left(108.0), 13.0, 400, c.text);
        ui.p.text(sky_glyph(*s, true), r.cut_left(34.0), Ui::style(15.0, 400, c.text, smooth_compose::Align::Center));
        ui.right(&degrees(st, *l), r.cut_left(38.0), 12.5, 400, c.dim);
        ui.right(&degrees(st, *h), r.cut_right(36.0), 12.5, 600, c.text);
        let b = rect(r.x + 10.0, r.cy() - 2.5, r.w - 14.0, 5.0);
        let k = (hi - lo).max(1.0);
        ui.p.fill(b, 2.5, c.track);
        ui.p.fill_gradient(rect(b.x + b.w * (l - lo) / k, b.y, (b.w * (h - l) / k).max(5.0), 5.0), 2.5, &[(0.0, c.accent), (1.0, c.warn)], true);
    }
}
fn sky_name(s: smooth_core::feeds::Sky) -> &'static str {
    use smooth_core::feeds::Sky::*;
    match s {
        Clear => tr("Clear"),
        Partly => tr("Partly cloudy"),
        Cloudy => tr("Cloudy"),
        Fog => tr("Fog"),
        Rain => tr("Rain"),
        Snow => tr("Snow"),
        Storm => tr("Storm"),
    }
}

/// What a limit is on, in words.
pub fn window_name(w: &Window) -> String {
    match w.length / DAY {
        _ if !w.label.is_empty() => &w.label,
        _ if w.length == 0 => tr("Limit"),
        0 | 1 => tr("Session"),
        2..=10 => tr("Week"),
        _ => tr("Month"),
    }
    .to_string()
}
/// The accounts of the panel.
fn plans(st: &State) -> impl Iterator<Item = &Plan> {
    st.accounts.iter().zip(seats(&st.cfg.ai, &st.accounts)).filter(|x| x.1 != Seat::Hidden).map(|x| x.0)
}
const HEAD: f32 = 30.0;
const LIMIT: f32 = 44.0;
const LINE: f32 = 20.0;
/// The worst that is about to happen to an account.
fn trouble(p: &Plan, now: i64) -> Option<String> {
    let soon = p.windows.iter().filter(|w| w.used < 99.5).filter_map(|w| Some((w.runs_out(now)?, w)));
    soon.min_by_key(|s| s.0).map(|(s, w)| format!("{}: {}", window_name(w), tr("at this pace runs out in {}").replace("{}", &span(s))))
}
fn plan_height(p: &Plan, now: i64) -> f32 {
    let lines = trouble(p, now).is_some() as u8 + (p.spare > 0) as u8;
    26.0 + HEAD + p.windows.len() as f32 * LIMIT + lines as f32 * LINE + 10.0
}
fn plans_height(st: &State) -> f32 {
    plans(st).map(|p| plan_height(p, utc(st))).sum()
}

fn limits(ui: &mut Ui, mut a: Rect) {
    let st = ui.st;
    let gear = rect(a.right() - 26.0, a.y - 3.0, 30.0, 30.0);
    let what = if st.cfg.ai.count == Count::Left { tr("what is left") } else { tr("what is used") };
    let w = ui.p.measure(tr("AI limits"), 15.0, 600) + 9.0;
    ui.text(what, rect(a.x + w, a.y + 1.0, a.w - w - 30.0, 24.0), 12.5, 400, ui.c.faint);
    title(ui, &mut a, tr("AI limits"), "", None);
    ui.icon_button(gear, g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::Ai)));
    a.cut_top(4.0);
    if plans(st).next().is_none() {
        let foot = a.cut_bottom(36.0);
        ui.empty(a, g::BOLT, tr("No numbers yet"), tr("Choose where they should come from"));
        ui.button(foot, None, tr("Choose sources"), Kind::Normal, Act::Open(What::Settings(Page::Ai)));
        return;
    }
    ui.out.body = Some((a, plans_height(st)));
}
/// Two letters where there is no icon: with one, Claude and Codex would look the same.
fn badge(ui: &Ui, name: &str, r: Rect) {
    ui.p.fill(r, r.h * 0.26, ui.c.track);
    let mut l = name.chars().filter(|c| c.is_alphanumeric());
    let s: String = l.next().into_iter().flat_map(|c| c.to_uppercase()).chain(l.next().into_iter().flat_map(|c| c.to_lowercase())).collect();
    ui.center(if s.is_empty() { "?" } else { &s }, r, r.h * 0.44, 600, ui.c.dim);
}
fn plan(ui: &mut Ui, r: Rect, p: &Plan) {
    let (st, c, now) = (ui.st, ui.c, utc(ui.st));
    ui.card(r);
    let mut q = r.inset(15.0, 13.0);
    let mut h = q.cut_top(HEAD).inset(0.0, 1.0);
    h.h = 22.0;
    // The program of that service lends its icon, if it is here.
    let app = st.apps.iter().find(|a| a.name.eq_ignore_ascii_case(&p.maker)).or_else(|| st.apps.iter().find(|a| a.name.starts_with(&p.maker)));
    let icon = h.cut_left(22.0);
    match app {
        Some(a) => ui.picture(&IconRef::App(a.id.clone()), icon),
        None => badge(ui, &p.maker, icon),
    }
    h.cut_left(9.0);
    if now - p.seen > 1800 {
        let old = tr("Last seen {} ago").replace("{}", &span(now - p.seen));
        let w = ui.p.measure(&old, 11.5, 400) + 4.0;
        ui.right(&old, h.cut_right(w), 11.5, 400, c.faint);
    }
    let w = ui.p.measure(&p.name, 14.0, 600).min(h.w) + 7.0;
    ui.text(&p.name, h.cut_left(w), 14.0, 600, c.text);
    if p.name != p.maker {
        ui.text(&p.maker, h, 12.0, 400, c.faint);
    }
    for w in &p.windows {
        let mut l = q.cut_top(LIMIT);
        let w = w.current(now);
        let v = w.used / 100.0;
        let shown = st.cfg.ai.shown(v);
        let mut t = l.cut_top(20.0);
        ui.right(&percent(shown), t.cut_right(42.0), 13.0, 600, if v > 0.8 { load_color(&c, v) } else { c.text });
        let left = w.resets_at - now;
        let when = match left {
            _ if w.resets_at == 0 => String::new(),
            1.. => tr("resets in {}").replace("{}", &span(left)),
            _ => tr("just reset").into(),
        };
        let long = ui.p.measure(&when, 12.0, 400) + 6.0;
        ui.right(&when, t.cut_right(long), 12.0, 400, c.faint);
        ui.text(&window_name(&w), t, 13.0, 400, c.dim);
        let bar = rect(l.x, l.y + 5.0, l.w, 7.0);
        ui.p.fill(bar, 3.5, load_track(&c, v));
        if shown > 0.0 {
            ui.p.fill(rect(bar.x, bar.y, (bar.w * shown.min(1.0)).max(7.0), 7.0), 3.5, load_color(&c, v));
        }
        // Where an even pace would be by now.
        if let Some(g) = w.gone(now) {
            let x = bar.x + bar.w * st.cfg.ai.shown(g);
            ui.p.fill(rect(x.clamp(bar.x + 1.0, bar.right() - 3.0), bar.y - 2.0, 2.0, 11.0), 1.0, c.text.alpha(0.55));
            // Nothing else says what the mark is.
            let s = ui.spot(rect(bar.x, bar.y - 6.0, bar.w, 19.0), &window_name(&w), 6.0, Act::None);
            s.glow = None;
            s.tip = Some(tr("The mark shows an even pace").into());
        }
    }
    if let Some(t) = trouble(p, now) {
        ui.text(&t, q.cut_top(LINE), 12.0, 400, c.warn);
    }
    if p.spare > 0 {
        ui.text(&plural(p.spare as u64, "reset left to use", "resets left to use"), q.cut_top(LINE), 12.0, 400, c.dim);
    }
}

fn github(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let user = &st.cfg.feeds.github;
    title(ui, &mut a, "GitHub", user, Some(Page::Feeds));
    if user.is_empty() || st.github.is_empty() {
        ui.empty(rect(a.x, a.y, a.w, a.h - 46.0), g::CODE, if user.is_empty() { tr("Whose contributions?") } else { tr("Nothing to show yet") }, tr("Enter a user name in settings"));
        ui.button(a.cut_bottom(36.0), None, tr("Open settings"), Kind::Normal, Act::Open(What::Settings(Page::Feeds)));
        return;
    }
    let today = st.today();
    let sum = |n: i64| st.github.iter().filter(|d| d.0 > today.add(-n) && d.0 <= today).map(|d| d.2 as u64).sum::<u64>();
    let row = a.cut_top(56.0).columns(3, 8.0);
    for (r, (l, v)) in row.into_iter().zip([(tr("Today"), sum(1)), (tr("Week"), sum(7)), (tr("Streak"), streak(st, today))]) {
        ui.card(r);
        ui.text(&v.to_string(), rect(r.x + 13.0, r.y + 7.0, r.w - 20.0, 24.0), 18.0, 600, c.text);
        ui.text(l, rect(r.x + 13.0, r.y + 31.0, r.w - 20.0, 16.0), 11.5, 400, c.dim);
    }
    a.cut_top(12.0);
    let weeks = 24;
    let first = today.week_start(st.cfg.general.week_starts_monday).add(-(weeks - 1) * 7);
    // Months above, days on the left, as on the profile itself.
    let months = a.cut_top(16.0);
    let days = a.cut_left(30.0);
    let cell = (a.w + 3.0) / weeks as f32;
    for k in 0..weeks {
        let d = first.add(k * 7);
        if d.m != first.add(k * 7 - 7).m && k < weeks - 1 {
            let name: String = smooth_core::i18n::month(d.m).chars().take(3).collect();
            ui.text(&capital(&name), rect(a.x + k as f32 * cell, months.y, cell * 4.0, 14.0), 10.5, 400, c.faint);
        }
    }
    for row in [0, 2, 4, 6] {
        ui.text(weekday_short(first.add(row).weekday()).trim_end_matches('.'), rect(days.x, a.y + row as f32 * cell - 1.5, days.w, cell), 10.0, 400, c.faint);
    }
    for d in &st.github {
        let n = d.0.days() - first.days();
        if n >= 0 && d.0 <= today {
            ui.p.fill(rect(a.x + (n / 7) as f32 * cell, a.y + (n % 7) as f32 * cell, cell - 3.0, cell - 3.0), 3.4, level_color(&c, d.1));
        }
    }
    let area = rect(a.x, a.y, a.w, 7.0 * cell);
    ui.spot(area, tr("Open profile"), 6.0, Act::Url(format!("https://github.com/{user}"))).glow = None;
    // What the shades mean.
    let mut key = rect(a.x, area.bottom() + 6.0, a.w - 3.0, 14.0);
    let more = tr("More");
    let w = ui.p.measure(more, 10.5, 400) + 2.0;
    ui.right(more, key.cut_right(w), 10.5, 400, c.faint);
    key.cut_right(5.0);
    for level in (0..5u8).rev() {
        let r = key.cut_right(11.0);
        ui.p.fill(rect(r.x, r.cy() - 5.5, 11.0, 11.0), 3.0, level_color(&c, level));
        key.cut_right(3.0);
    }
    key.cut_right(2.0);
    ui.right(tr("Less"), key, 10.5, 400, c.faint);
}
fn streak(st: &State, today: Date) -> u64 {
    let n = |d: Date| st.github.iter().find(|x| x.0 == d).map_or(0, |x| x.2);
    // Today does not break the streak until it is over.
    let start = if n(today) > 0 { 0 } else { 1 };
    (start..400i64).take_while(|i| n(today.add(-i)) > 0).count() as u64
}

fn screen(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let today = st.today();
    let day = today.add(st.screen_day);
    let mut h = a.cut_top(34.0);
    a.cut_top(6.0);
    if st.screen_day < 0 {
        ui.icon_button(h.cut_right(30.0).center(28.0, 28.0), g::RIGHT, tr("Next day"), Act::ScreenDay(st.screen_day + 1));
    } else {
        h.cut_right(30.0);
    }
    ui.icon_button(h.cut_right(30.0).center(28.0, 28.0), g::LEFT, tr("Previous day"), Act::ScreenDay(st.screen_day - 1));
    ui.icon_button(h.cut_right(30.0).center(28.0, 28.0), g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::Bar)));
    let name = match st.screen_day {
        0 => tr("Today").to_string(),
        -1 => tr("Yesterday").to_string(),
        _ => smooth_core::i18n::long_date(day),
    };
    ui.text(tr("Screen time"), h, 15.0, 600, c.text);
    let mut t = a.cut_top(60.0);
    ui.text(&span(st.screen.total(day)), rect(t.x, t.y, t.w, 34.0), 28.0, 600, c.text);
    ui.text(&name, rect(t.x, t.y + 35.0, t.w, 18.0), 12.5, 400, c.dim);
    let first = day.week_start(st.cfg.general.week_starts_monday);
    let week: Vec<_> = (0..7).map(|i| first.add(i)).collect();
    // What a day of this week comes to, counting only the days that have been.
    let been = week.iter().filter(|d| **d <= today).count().max(1) as i64;
    let sum: i64 = week.iter().map(|d| st.screen.total(*d)).sum();
    if sum > 0 {
        ui.right(&span(sum / been), rect(t.x, t.y + 8.0, t.w, 24.0), 16.0, 600, c.text);
        ui.right(tr("Daily average"), rect(t.x, t.y + 35.0, t.w, 18.0), 12.5, 400, c.dim);
    }
    t = a.cut_top(118.0);
    a.cut_top(8.0);
    let max = week.iter().map(|d| st.screen.total(*d)).max().unwrap_or(0).max(3600) as f32;
    for (d, r) in week.into_iter().zip(t.columns(7, 8.0)) {
        let v = st.screen.total(d) as f32 / max;
        let bar = rect(r.x + 4.0, r.y, r.w - 8.0, r.h - 24.0);
        ui.p.fill(bar, 8.0, c.card);
        let q = rect(bar.x, bar.bottom() - (bar.h * v).max(if v > 0.0 { 8.0 } else { 0.0 }), bar.w, (bar.h * v).max(8.0));
        if v > 0.0 {
            ui.p.fill(q, 8.0, if d == day { c.accent } else { c.accent.alpha(0.38) });
        }
        ui.center(
            weekday_short(d.weekday()).trim_end_matches('.'),
            rect(r.x - 4.0, r.bottom() - 19.0, r.w + 8.0, 16.0),
            11.0,
            if d == day { 600 } else { 400 },
            if d == day { c.text } else { c.faint },
        );
        if d <= today {
            let s = ui.spot(r, &format!("{}: {}", weekday(d.weekday()), span(st.screen.total(d))), 9.0, Act::ScreenDay(d.days() - today.days()));
            s.role = Role::Radio(d == day);
            // The bars have no numbers on them.
            s.tip = Some(span(st.screen.total(d)));
        }
    }
    let top = st.screen.top(day, 6);
    if top.is_empty() {
        ui.text(tr("Nothing recorded that day"), a.cut_top(38.0), 13.0, 400, c.faint);
    }
    let whole = st.screen.total(day).max(1) as f32;
    for (id, s) in top {
        let row = a.cut_top(38.0);
        let mut r = row;
        ui.picture(&IconRef::App(id.clone()), r.cut_left(26.0).center(24.0, 24.0));
        r.cut_left(10.0);
        ui.right(&span(s), r.cut_right(74.0), 12.5, 600, c.text);
        let name = st.app_name(&id);
        ui.text(&name, rect(r.x, r.y + 3.0, r.w, 20.0), 13.0, 400, c.text);
        // Its part of the day.
        let b = rect(r.x, r.bottom() - 9.0, r.w - 8.0, 3.0);
        ui.p.fill(b, 1.5, c.track);
        ui.p.fill(rect(b.x, b.y, (b.w * s as f32 / whole).max(3.0), 3.0), 1.5, c.accent.alpha(0.7));
        let menu = Act::Open(What::Menu(Menu::App(id.clone())));
        let spot = ui.spot(rect(row.x - 8.0, row.y + 1.0, row.w + 16.0, row.h - 2.0), &name, 10.0, menu.clone());
        spot.alt = menu;
        spot.detail = span(s);
    }
}

/// A preview represents the whole app. Never guess between two sessions or use the current player as a fallback.
fn preview_player<'a>(st: &'a State, id: &str) -> Option<&'a Player> {
    if !st.cfg.home.media || st.players.is_empty() {
        return None;
    }
    let windows = st.wins.iter().filter_map(|w| Some((st.owner.get(&w.hwnd)?.as_str(), w.aumid.as_str(), w.exe.as_str())));
    let mut matches = st.players.iter().filter(|p| smooth_core::tasks::media_owner(&p.app, windows.clone()) == Some(id));
    let p = matches.next()?;
    (matches.next().is_none() && (p.can_prev || p.can_play_pause || p.can_next)).then_some(p)
}

/// All windows of one app, as live pictures.
fn app_windows(ui: &mut Ui, id: &str) {
    let (st, c) = (ui.st, ui.c);
    let list = st.windows_on(id, ui.ctx.monitor);
    let mut area = ui.p.area();
    let player = preview_player(st, id);
    if let Some(p) = player {
        let keys = area.cut_bottom(TRANSPORT).offset(0.0, -10.0);
        let cmd = |b| Cmd::Preview(p.key, b);
        let toggle = if p.playing { Button::Pause } else { Button::Play };
        super::home::transport_keys(ui, keys, p.playing, p.can_prev.then(|| cmd(Button::Previous)), p.can_play_pause.then(|| cmd(toggle)), p.can_next.then(|| cmd(Button::Next)));
    }
    let rows = list.len().div_ceil(4).max(1);
    let step = ((area.h - 20.0) / rows as f32).min(176.0);
    for (n, w) in list.iter().enumerate() {
        let r = rect(13.0 + (n % 4) as f32 * 236.0, 13.0 + (n / 4) as f32 * step, PREVIEW.0, step - 6.0);
        let on = w.hwnd == st.active;
        if on {
            ui.p.fill(r, 15.0, c.accent.alpha(0.18));
        }
        let s = ui.spot(r, &w.title, 15.0, Act::Window(w.hwnd));
        s.role = Role::Radio(on);
        s.alt = Act::Open(What::Menu(Menu::Window(w.hwnd)));
        preview(ui, w, r, true, player);
    }
}
/// The name of a window and what it looks like now. `closes`: with a button for that.
fn preview(ui: &mut Ui, w: &Win, r: Rect, closes: bool, player: Option<&Player>) {
    let mut h = rect(r.x + 10.0, r.y + 4.0, r.w - 14.0, 28.0);
    let x = h.cut_right(26.0);
    if closes {
        ui.icon_button(x.center(24.0, 24.0), g::CLOSE, &format!("{} {}", tr("Close"), w.title), Act::CloseWindow(w.hwnd));
    }
    ui.text(&w.title, h, 12.0, 400, ui.c.text);
    let shot = rect(r.x + 8.0, r.y + 34.0, r.w - 16.0, r.h - 42.0);
    if shot.h <= 0.0 {
        return;
    }
    ui.p.fill(shot, 9.0, ui.c.card);
    if !w.minimized {
        ui.out.thumbs.push((w.hwnd, shot));
    } else if let Some(id) = ui.st.owner.get(&w.hwnd) {
        if let (Some(p), Some(t), Some(cover)) = (player, &ui.st.track, &ui.st.cover) {
            if shot.h > 24.0 && p.app.eq_ignore_ascii_case(&t.app) {
                let side = (shot.h - 16.0).min(104.0);
                let tint = music_color(ui.st);
                ui.p.fill_gradient(shot, 9.0, &[(0.0, tint.alpha(0.26)), (1.0, tint.alpha(0.08))], true);
                ui.p.image(&cover.1, shot.center(side, side), 10.0, 1.0);
                return;
            }
        }
        ui.picture(&IconRef::App(id.clone()), shot.center(40.0, 40.0));
    }
}

pub fn body(ui: &mut Ui, w: &What) {
    let st = ui.st;
    let mut a = ui.p.area();
    if *w == What::Widget(Island::Ai) {
        let all: Vec<_> = plans(st).cloned().collect();
        for p in &all {
            let r = a.cut_top(plan_height(p, utc(st)));
            plan(ui, rect(r.x, r.y, r.w, r.h - 10.0), p);
        }
        return;
    }
    if *w == What::Widget(Island::Jots) {
        let c = ui.c;
        for (n, s) in st.jots.iter().enumerate() {
            let r = a.cut_top(jot_height(ui.p.shared(), s));
            let r = rect(r.x, r.y, r.w, r.h - 6.0);
            ui.card(r);
            // A click takes the note along; the cross throws it away.
            ui.spot(r, s, 16.0, Act::Copy(s.clone())).tip = Some(tr("Copy").into());
            ui.para(s, rect(r.x + 14.0, r.y + 8.0, JOT_W, r.h - 14.0), 12.5, c.text);
            ui.icon_button(rect(r.right() - 34.0, r.cy() - 14.0, 28.0, 28.0), g::CLOSE, tr("Remove"), Act::Jot(n));
        }
        return;
    }
    if *w != What::Widget(Island::Wallpaper) {
        return;
    }
    for row in st.wallpapers.chunks(3) {
        for (p, r) in row.iter().zip(a.cut_top(88.0).columns(3, 8.0)) {
            let r = rect(r.x, r.y, r.w, r.h - 8.0);
            match st.icon(&format!("wall:{p}")) {
                Some(b) => ui.p.image(&b, r, 12.0, 1.0),
                None => ui.p.fill(r, 12.0, ui.c.card),
            }
            let name = smooth_platform::util::file_stem(p);
            ui.spot(r, &name, 12.0, Act::Wallpaper(p.clone()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example() -> State {
        let mut st = State::new(Default::default(), smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        st.owner.insert(1, "Player".into());
        st.wins.push(Win { hwnd: 1, title: "Other.exe".into(), aumid: "Player.Id".into(), exe: r"C:\Apps\Player.exe".into(), pid: 1, minimized: false, monitor: 1 });
        for (key, app) in [(1, "Other.exe"), (2, "player.EXE")] {
            st.players.push(Player { key, app: app.into(), playing: key == 1, can_play_pause: true, can_prev: false, can_next: false });
        }
        st
    }

    #[test]
    fn shared_executable_does_not_target_another_profile() {
        let mut st = example();
        st.owner.insert(2, "Work".into());
        st.wins.push(Win { hwnd: 2, aumid: "Work.Id".into(), ..st.wins[0].clone() });
        assert!(preview_player(&st, "Player").is_none());
        assert!(preview_player(&st, "Work").is_none());
        st.players[1].app = "Work.Id".into();
        assert!(preview_player(&st, "Player").is_none());
        assert_eq!(preview_player(&st, "Work").unwrap().key, 2);
    }

    #[test]
    fn preview_targets_the_owner_even_when_paused() {
        let mut st = example();
        assert_eq!(preview_player(&st, "Player").unwrap().key, 2);
        assert!(preview_player(&st, "Unrelated").is_none());
        for name in ["PLAYER.ID", "player", r"C:\Apps\Player.exe"] {
            st.players[1].app = name.into();
            assert_eq!(preview_player(&st, "Player").unwrap().key, 2);
        }
        st.players.pop();
        assert!(preview_player(&st, "Player").is_none());
    }

    #[test]
    fn preview_has_no_controls_for_ambiguous_disabled_or_read_only_sessions() {
        let mut st = example();
        st.players[0].app = "Player.exe".into();
        assert!(preview_player(&st, "Player").is_none());
        st.players.pop();
        st.cfg.home.media = false;
        assert!(preview_player(&st, "Player").is_none());
        st.cfg.home.media = true;
        st.players[0].can_play_pause = false;
        assert!(preview_player(&st, "Player").is_none());
        st.players[0].can_next = true;
        assert!(preview_player(&st, "Player").is_some());
    }

    #[test]
    fn preview_reserves_one_row_per_app_and_respects_screen_height() {
        let mut st = example();
        let mut ctx = Ctx { w: 1366.0, h: 768.0, monitor: 1, apps: 1 };
        let what = What::Windows("Player".into());
        let height = size(&st, ctx, &what).1;
        st.cfg.home.media = false;
        assert_eq!(height, size(&st, ctx, &what).1 + TRANSPORT);
        st.cfg.home.media = true;
        ctx.h = 300.0;
        assert_eq!(size(&st, ctx, &what).1, 210.0);
    }
}

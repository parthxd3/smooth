//! Settings. Each page is a list of rows; every change applies at once.
use super::bar::{limit, utc};
use super::welcome::mark;
use crate::state::*;
use crate::ui::*;
use smooth_core::color::Color;
use smooth_core::config::*;
use smooth_core::date::minutes;
use smooth_core::i18n::{plural, tr};
use smooth_core::light::{self, Effect, Family};
use smooth_core::release::Version;
use smooth_core::usage::seats;
use smooth_core::{rect, Rect};
use smooth_platform::lights::{Device, Kind as Light};
use smooth_platform::tweaks::{Level, Tweak};
use std::rc::Rc;

pub const W: f32 = 880.0;
pub const H: f32 = 660.0;
const NAV: f32 = 216.0;
const ROW_PAD: f32 = 16.0;
const ROW_RADIUS: f32 = 14.0;

fn page(p: Page) -> (char, &'static str) {
    match p {
        Page::General => (g::SETTINGS, tr("General")),
        Page::Look => (g::BRUSH, tr("Appearance")),
        Page::Bar => (g::APPS, tr("Bar")),
        Page::Home => (g::HOME, tr("Home panel")),
        Page::Search => (g::SEARCH, tr("Start and search")),
        Page::Alerts => (g::BELL, tr("Notifications")),
        Page::Keys => (g::KEYBOARD, tr("Shortcuts")),
        Page::Ai => (g::SPEED, tr("AI")),
        Page::Feeds => (g::GLOBE, tr("Weather and accounts")),
        Page::Privacy => (g::SHIELD, tr("Privacy")),
        Page::About => (g::INFO, tr("About")),
        Page::Desktop => (g::SCREEN, tr("Desktop widgets")),
        Page::Capture => (g::VIDEO, tr("Capture")),
        Page::Windows => (g::TUNE, tr("Windows options")),
        Page::Startup => (g::POWER, tr("Startup apps")),
        Page::Lights => (g::LAMP, tr("Lights")),
        Page::Spaces => (g::WINDOW, tr("Workspaces")),
        Page::Auto => (g::BOLT, tr("Automations")),
        Page::Clean => (g::DISK, tr("Free up space")),
    }
}

/// An option of Windows, in words that need no explanation.
pub fn tweak_name(t: Tweak) -> &'static str {
    match t {
        Tweak::DarkApps => tr("Dark apps"),
        Tweak::DarkSystem => tr("Dark menus and panels of Windows"),
        Tweak::Transparency => tr("Transparency"),
        Tweak::AccentTitles => tr("Accent colour on title bars"),
        Tweak::Animations => tr("Animations"),
        Tweak::Extensions => tr("Show file extensions"),
        Tweak::Hidden => tr("Show hidden files"),
        Tweak::ThisPc => tr("Open at This PC"),
        Tweak::Compact => tr("Narrow rows"),
        Tweak::Ticks => tr("Tick boxes on files"),
        Tweak::Follow => tr("Side list follows the open folder"),
        Tweak::Recent => tr("Recent files on the first page"),
        Tweak::Frequent => tr("Frequent folders on the first page"),
        Tweak::FullMenu => tr("Full right-click menu"),
        Tweak::IconPc => tr("This PC on the desktop"),
        Tweak::IconBin => tr("Recycle Bin on the desktop"),
        Tweak::IconUser => tr("Your folder on the desktop"),
        Tweak::Snap => tr("Snap windows at the edges"),
        Tweak::SnapLayouts => tr("Layouts on the maximise button"),
        Tweak::SnapSuggest => tr("Suggest a window for the other half"),
        Tweak::Shake => tr("Shake a window to minimise the others"),
        Tweak::DragContent => tr("Show windows while dragging them"),
        Tweak::Precision => tr("Pointer acceleration"),
        Tweak::HidePointer => tr("Hide the pointer while typing"),
        Tweak::FindPointer => tr("Ctrl shows where the pointer is"),
        Tweak::PointToActivate => tr("Pointing at a window activates it"),
        Tweak::PrintScreen => tr("Print Screen opens the Snipping Tool"),
        Tweak::StickyKeys => tr("Sticky keys after Shift five times"),
        Tweak::Tips => tr("Tips and suggestions"),
        Tweak::Ads => tr("Personalised ads"),
        Tweak::Reminders => tr("Reminders to finish setting up"),
    }
}

pub fn when_name(w: smooth_core::config::When) -> &'static str {
    use smooth_core::config::When;
    match w {
        When::Never => tr("Only when chosen"),
        When::OnBattery => tr("On battery"),
        When::PluggedIn => tr("Plugged in"),
        When::QuietHours => tr("In the quiet hours"),
        When::Daytime => tr("Outside the quiet hours"),
    }
}
pub fn corner_name(c: smooth_core::config::Corner) -> &'static str {
    use smooth_core::config::Corner;
    match c {
        Corner::Nothing => tr("Nothing"),
        Corner::Desktop => tr("Show desktop"),
        Corner::Start => tr("Start"),
        Corner::Home => tr("Home"),
        Corner::Quick => tr("Quick settings"),
        Corner::Windows => tr("All windows"),
        Corner::Lock => tr("Lock"),
    }
}
pub fn corner_place(k: usize) -> &'static str {
    [tr("Top left"), tr("Top right"), tr("Bottom left"), tr("Bottom right")][k.min(3)]
}

pub fn draw(ui: &mut Ui, p: Page) {
    let c = ui.c;
    let mut a = ui.p.area();
    let mut nav = a.cut_left(NAV).inset(12.0, 14.0);
    let mut top = nav.cut_top(46.0);
    top.cut_left(8.0);
    mark(ui, top.cut_left(22.0).center(20.0, 20.0));
    top.cut_left(10.0);
    ui.text(smooth_core::APP, top, 15.0, 600, c.text);
    nav.cut_top(6.0);
    let row = (nav.h / Page::ALL.len() as f32).min(40.0);
    for x in Page::ALL {
        let r = nav.cut_top(row).inset(0.0, 1.5);
        let on = x == p;
        let (gl, name) = page(x);
        if on {
            ui.out.ring = Some((r, 12.0));
        }
        ui.spot(r, name, 12.0, Act::Open(What::Settings(x))).role = Role::Radio(on);
        let mut q = r.inset(11.0, 0.0);
        ui.p.icon(gl, q.cut_left(18.0), 15.0, if on { c.accent } else { c.dim });
        q.cut_left(11.0);
        ui.text(name, q, 13.0, if on { 600 } else { 400 }, c.text);
        if x == Page::About && ui.st.update.newer().is_some() {
            ui.p.circle(r.right() - 14.0, r.cy(), 3.5, c.accent);
        }
    }
    ui.p.fill(rect(a.x, a.y + 16.0, 1.0, a.h - 32.0), 0.0, c.line);
    let mut a = a.inset(26.0, 16.0);
    let mut head = a.cut_top(42.0);
    ui.icon_button(head.cut_right(34.0).center(32.0, 32.0), g::CLOSE, tr("Close"), Act::Close);
    ui.text(page(p).1, head, 20.0, 600, c.text);
    a.cut_top(8.0);
    // Measure the page by laying it out without painting.
    let h = {
        let mut l = List { ui, a: rect(0.0, 0.0, a.w, 1e5), dry: true };
        rows(&mut l, p);
        1e5 - l.a.h
    };
    ui.out.body = Some((a, h + 12.0));
}

pub fn body(ui: &mut Ui, p: Page) {
    let a = ui.p.area();
    rows(&mut List { ui, a, dry: false }, p);
}

struct List<'u, 'a, 'p> {
    ui: &'u mut Ui<'a, 'p>,
    a: Rect,
    dry: bool,
}

type Pick<'x> = (&'x str, bool, Change);

impl List<'_, '_, '_> {
    fn section(&mut self, s: &str) {
        self.a.cut_top(8.0);
        let r = self.a.cut_top(28.0);
        if !self.dry {
            self.ui.text(s, r.inset(4.0, 0.0), 12.5, 600, self.ui.c.dim);
        }
    }
    /// Inline controls use the padded content area. A switch uses the entire card.
    fn row(&mut self, title: &str, sub: &str, ctl: f32) -> Option<Rect> {
        self.card(title, sub, ctl).map(|r| r.inset(ROW_PAD, 0.0))
    }
    fn card(&mut self, title: &str, sub: &str, ctl: f32) -> Option<Rect> {
        let r = self.a.cut_top(if sub.is_empty() { 50.0 } else { 62.0 }).inset(0.0, 3.0);
        if self.dry {
            return None;
        }
        let c = self.ui.c;
        self.ui.p.fill(r, ROW_RADIUS, c.card);
        let q = r.inset(ROW_PAD, 0.0);
        let w = q.w - ctl - 14.0;
        if sub.is_empty() {
            self.ui.text(title, rect(q.x, q.y, w, q.h), 13.5, 400, c.text);
        } else {
            self.ui.text(title, rect(q.x, q.y + 9.0, w, 20.0), 13.5, 400, c.text);
            self.ui.text(sub, rect(q.x, q.y + 29.0, w, 18.0), 12.0, 400, c.faint);
        }
        Some(r)
    }
    fn toggle(&mut self, title: &str, sub: &str, on: bool, f: fn(&mut Config)) {
        self.switch(title, sub, on, Act::Set(Rc::new(f)));
    }
    fn switch(&mut self, title: &str, sub: &str, on: bool, act: Act) {
        if let Some(r) = self.card(title, sub, 44.0) {
            self.ui.toggle(r, ROW_PAD, ROW_RADIUS, on, title, act);
        }
    }
    fn pick(&mut self, title: &str, sub: &str, items: &[Pick]) {
        self.choose(title, sub, &items.iter().map(|(l, on, f)| (l.to_string(), *on, Act::Set(f.clone()))).collect::<Vec<_>>());
    }
    fn choose(&mut self, title: &str, sub: &str, items: &[(String, bool, Act)]) {
        let w = items.iter().map(|i| self.ui.p.measure(&i.0, 12.5, 600)).fold(0.0, f32::max) + 26.0;
        let w = (w * items.len() as f32).min((self.a.w - 2.0 * ROW_PAD) * 0.62);
        let Some(q) = self.row(title, sub, w) else { return };
        let r = rect(q.right() - w, q.cy() - 17.0, w, 34.0);
        let from = self.ui.out.spots.len();
        self.ui.segments(r, items);
        // Whoever cannot see the row hears which one it is.
        self.ui.out.spots[from..].iter_mut().for_each(|s| s.detail = title.into());
    }
    /// A choice among many, which opens as a menu under the pointer.
    fn select(&mut self, title: &str, sub: &str, label: &str, widest: f32, menu: Menu) {
        let w = (widest + 64.0).min((self.a.w - 2.0 * ROW_PAD) * 0.5);
        let Some(q) = self.row(title, sub, w) else { return };
        let r = rect(q.right() - w, q.cy() - 16.0, w, 32.0);
        self.ui.p.icon(g::DOWN, rect(r.right() - 30.0, r.y, 20.0, r.h), 12.0, self.ui.c.dim);
        self.ui.button(r.inset(0.0, 0.0), None, label, Kind::Normal, Act::Open(What::Menu(menu))).detail = title.into();
    }
    fn button(&mut self, title: &str, sub: &str, label: &str, act: Act) {
        let w = self.ui.p.measure(label, 13.0, 600) + 32.0;
        if let Some(q) = self.row(title, sub, w) {
            self.ui.button(rect(q.right() - w, q.cy() - 16.0, w, 32.0), None, label, Kind::Normal, act).detail =
                [title, sub].iter().filter(|s| !s.is_empty()).map(|s| s.to_string()).collect::<Vec<_>>().join(", ");
        }
    }
    /// A time of day, moved by half an hour with the arrows on its sides.
    fn stepper(&mut self, title: &str, value: &str, f: fn(&mut Config, i32)) {
        self.steps(title, value, [-30, 30].map(|by| Act::Set(Rc::new(move |c| f(c, by)))));
    }
    /// Something that starts with Windows.
    fn startup(&mut self, n: usize, i: &smooth_platform::startup::Item) {
        use smooth_platform::startup::Place;
        let app = i.key.split('\\').next().filter(|_| i.place == Place::Package).and_then(|family| self.ui.st.apps.iter().find(|a| a.id.split('!').next() == Some(family) && a.id.contains('!')));
        let name = app.map_or(i.name.as_str(), |a| a.name.as_str());
        let mut sub = vec![];
        if i.gone {
            sub.push(tr("The program is no longer there").to_string());
        } else if let Some((memory, time)) = i.running {
            sub.push(tr("Running, with {} of memory").replace("{}", &bytes(memory)));
            if time > 0 {
                sub.push(tr("{} of processor time").replace("{}", &smooth_core::i18n::exact(time as i64)));
            }
        }
        if i.place.shared() {
            sub.push(tr("For everyone").into());
        }
        let r = self.a.cut_top(62.0).inset(0.0, 3.0);
        if self.dry {
            return;
        }
        let c = self.ui.c;
        self.ui.p.fill(r, ROW_RADIUS, c.card);
        let mut q = r.inset(ROW_PAD, 0.0);
        let icon = q.cut_left(28.0).center(28.0, 28.0);
        self.ui.picture(&if i.gone { IconRef::Glyph(g::APPS) } else { app.map_or(IconRef::File(i.program.clone()), |a| IconRef::App(a.id.clone())) }, icon);
        q.cut_left(12.0);
        let w = q.w - 58.0;
        let sub = sub.join(" · ");
        if sub.is_empty() {
            self.ui.text(name, rect(q.x, q.y, w, q.h), 13.5, 400, c.text);
        } else {
            self.ui.text(name, rect(q.x, q.y + 9.0, w, 20.0), 13.5, 400, c.text);
            self.ui.text(&sub, rect(q.x, q.y + 29.0, w, 18.0), 12.0, 400, c.faint);
        }
        self.ui.toggle(r, ROW_PAD, ROW_RADIUS, i.on, name, Act::Startup(n, !i.on));
    }
    fn tweak(&mut self, t: Tweak, sub: &str) {
        let on = self.ui.st.windows.on.contains(&t);
        self.switch(tweak_name(t), sub, on, Act::Tweak(t, Some(!on)));
    }
    fn level(&mut self, title: &str, l: Level) {
        let Some(n) = self.ui.st.windows.levels.iter().find(|x| x.0 == l).map(|x| x.1) else { return };
        let by = if l == Level::KeyRepeat { 4 } else { 1 };
        self.steps(title, &n.to_string(), [-by, by].map(|by| Act::Level(l, n + by)));
    }
    fn steps(&mut self, title: &str, value: &str, [less, more]: [Act; 2]) {
        let Some(q) = self.row(title, "", 150.0) else { return };
        let mut r = rect(q.right() - 150.0, q.cy() - 16.0, 150.0, 32.0);
        self.ui.p.fill(r, 16.0, self.ui.c.track);
        for (side, glyph, act, sign) in [(r.cut_left(32.0), g::LEFT, less, "−"), (r.cut_right(32.0), g::RIGHT, more, "+")] {
            self.ui.icon_button(side, glyph, &format!("{title} {sign}"), act);
        }
        self.ui.center(value, r, 13.0, 600, self.ui.c.text);
    }
    /// A shortcut and what it does.
    fn keys(&mut self, k: &str, t: &str) {
        if let Some(q) = self.row(t, "", 190.0) {
            let w = self.ui.p.measure(k, 12.5, 600) + 20.0;
            let r = rect(q.right() - w, q.cy() - 13.0, w, 26.0);
            self.ui.p.fill(r, 8.0, self.ui.c.track);
            self.ui.center(k, r, 12.5, 600, self.ui.c.dim);
        }
    }
    fn field(&mut self, title: &str, sub: &str, f: Field, hint: &str) {
        let w = (self.a.w - 2.0 * ROW_PAD) * 0.36;
        if let Some(q) = self.row(title, sub, w) {
            self.ui.field(rect(q.right() - w, q.cy() - 17.0, w, 34.0), f, hint, None, 13.0);
            if let Some(s) = self.ui.out.spots.last_mut() {
                s.detail = title.into();
            }
        }
    }
    fn note(&mut self, s: &str) {
        let w = self.a.w - 8.0;
        let h = self.ui.p.shared().measure(s, 12.5, 400, Some(w)).1;
        let r = self.a.cut_top(h + 12.0);
        if !self.dry {
            self.ui.para(s, rect(r.x + 4.0, r.y + 4.0, w, h), 12.5, self.ui.c.dim);
        }
    }
}

macro_rules! picks {
    ($cur:expr, $a:ident . $b:ident; $($label:expr => $val:expr),+ $(,)?) => {
        &[$(($label, $cur == $val, Rc::new(|c: &mut Config| c.$a.$b = $val) as Change)),+]
    };
}

pub fn island_name(i: Island) -> &'static str {
    match i {
        Island::Status => tr("Clock and status"),
        Island::Tray => tr("Tray icons"),
        Island::Pill => tr("Pill"),
        Island::Apps => tr("Apps"),
        Island::Memory => tr("Memory"),
        Island::Cpu => tr("Processor"),
        Island::Disk => tr("Disks"),
        Island::Network => tr("Network"),
        Island::Ai => tr("AI limits"),
        Island::Github => "GitHub",
        Island::ScreenTime => tr("Screen time"),
        Island::Wallpaper => tr("Wallpaper"),
        Island::Agenda => tr("Agenda"),
        Island::Battery => tr("Battery"),
        Island::Jots => tr("Quick notes"),
        Island::Script => tr("Your command"),
        Island::Plugins => tr("Plugins"),
        Island::Board => tr("Whiteboard"),
        Island::ShowDesktop => tr("Show desktop"),
    }
}

fn rows(l: &mut List, p: Page) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    match p {
        Page::General => {
            l.section(tr("Basics"));
            let all = smooth_core::i18n::locales();
            let label = smooth_core::i18n::find(&cfg.general.language).map_or(tr("Auto"), |l| l.name());
            let widest = all.iter().map(|l| l.name()).chain([tr("Auto")]).map(|n| l.ui.p.measure(n, 13.0, 600)).fold(0.0, f32::max);
            l.select(tr("Language"), "", label, widest, Menu::Language);
            l.field(tr("What to call you"), "", Field::Name, st.user.split(' ').next().unwrap_or(""));
            l.pick(tr("Size"), "", picks!(cfg.general.size, general.size; tr("Small") => Size::Small, tr("Normal") => Size::Normal, tr("Large") => Size::Large, tr("Larger") => Size::Larger));
            l.pick(tr("Clock"), "", picks!(cfg.general.clock, general.clock; tr("Automatic") => Clock::Auto, tr("24 h") => Clock::H24, tr("12 h") => Clock::H12));
            l.toggle(tr("Week starts on Monday"), "", cfg.general.week_starts_monday, |c| c.general.week_starts_monday ^= true);
            l.section(tr("Corners of the screen"));
            let widest = smooth_core::config::Corner::ALL.iter().map(|c| l.ui.p.measure(corner_name(*c), 13.0, 600)).fold(0.0, f32::max);
            for (k, does) in cfg.general.corners.iter().enumerate() {
                l.select(corner_place(k), "", corner_name(*does), widest, Menu::Corner(k));
            }
            l.note(tr("Rest the pointer in a corner for a moment. Nothing happens over a game or a video in full screen."));
            l.section("Windows");
            if !st.installed {
                l.button(tr("Install Smooth"), tr("In a fixed place, where Windows and updates find it"), tr("Install"), Act::Install);
            }
            l.switch(tr("Start with Windows"), "", st.autostart, Act::Autostart(!st.autostart));
            l.toggle(tr("Replace the taskbar"), tr("The Windows taskbar hides while this runs"), cfg.general.replace_taskbar, |c| c.general.replace_taskbar ^= true);
            l.toggle(tr("Step aside for games"), tr("Hides the bar in full-screen games. Win and Alt+Tab follow your shortcut settings"), cfg.games.step_aside, |c| c.games.step_aside ^= true);
        }
        Page::Look => {
            l.section(tr("Glass"));
            l.pick(tr("Theme"), "", picks!(cfg.look.theme, look.theme; tr("Dark") => Theme::Dark, tr("Light") => Theme::Light, tr("Like Windows") => Theme::Auto));
            l.pick(
                tr("Background"),
                tr("Live blurs what is behind; wallpaper costs less"),
                picks!(cfg.look.glass, look.glass; tr("Live") => Glass::Live, tr("Wallpaper") => Glass::Wallpaper, tr("Solid") => Glass::Solid),
            );
            if let Some(q) = l.row(tr("Tint"), tr("How strongly the glass is coloured"), 230.0) {
                let r = rect(q.right() - 220.0, q.cy() - 15.0, 220.0, 30.0);
                l.ui.slider(r, (cfg.look.tint - 0.3) / 0.65, None, tr("Tint"), Slide::Tint);
            }
            accent(l);
            l.field(tr("Your own colour"), "", Field::Accent, "#7aa2f7");
            l.field(tr("Typeface"), tr("Name of an installed font; empty for the system one"), Field::Font, "Segoe UI");
            l.section(tr("Shape"));
            {
                use smooth_core::config::{Corners, Shadows};
                l.pick(tr("Corners"), "", picks!(cfg.look.corners, look.corners; tr("Round") => Corners::Round, tr("Soft") => Corners::Soft, tr("Square") => Corners::Square));
                l.pick(tr("Shadows"), "", picks!(cfg.look.shadows, look.shadows; tr("None") => Shadows::None, tr("Light") => Shadows::Soft, tr("Deep") => Shadows::Deep));
            }
            l.section(tr("Motion"));
            l.pick(tr("Character"), "", picks!(cfg.look.style, look.style; tr("Springy") => MotionStyle::Springy, tr("Calm") => MotionStyle::Calm));
            l.pick(tr("Speed"), "", picks!(cfg.look.speed, look.speed; tr("Relaxed") => MotionSpeed::Relaxed, tr("Normal") => MotionSpeed::Normal, tr("Snappy") => MotionSpeed::Snappy));
            l.toggle(tr("Scroll long titles"), "", cfg.look.marquee, |c| c.look.marquee ^= true);
            l.toggle(tr("Colour from the album cover"), "", cfg.look.album_colour, |c| c.look.album_colour ^= true);
            if !st.look.animations {
                l.note(tr("Animation effects are switched off in Windows, so everything appears at once here too."));
            }
        }
        Page::Bar => {
            l.section(tr("Profiles"));
            for (n, p) in cfg.bar.profiles.iter().enumerate() {
                let (use_it, on) = (tr("Use"), p.order == cfg.bar.order);
                let w = l.ui.p.measure(use_it, 13.0, 600) + 32.0;
                let when = when_name(p.when);
                let ww = (l.ui.p.measure(when, 12.5, 600) + 44.0).min(210.0);
                if let Some(q) = l.row(&p.name, "", w + 48.0 + ww) {
                    // When the bar becomes this one by itself.
                    let r = rect(q.right() - 48.0 - w - ww, q.cy() - 16.0, ww, 32.0);
                    l.ui.p.icon(g::DOWN, rect(r.right() - 26.0, r.y, 20.0, r.h), 11.0, l.ui.c.dim);
                    l.ui.button(rect(r.x, r.y, r.w, r.h), None, when, Kind::Quiet, Act::Open(What::Menu(Menu::When(n)))).detail = p.name.clone();
                    let name = p.name.clone();
                    l.ui.icon_button(
                        rect(q.right() - 32.0, q.cy() - 16.0, 32.0, 32.0),
                        g::DELETE,
                        &format!("{}: {}", tr("Remove"), p.name),
                        Act::Set(Rc::new(move |c| c.bar.profiles.retain(|x| x.name != name))),
                    );
                    let r = rect(q.right() - 40.0 - w, q.cy() - 16.0, w, 32.0);
                    if on {
                        l.ui.p.icon(g::CHECK, r, 14.0, l.ui.c.accent);
                    } else {
                        l.ui.button(r, None, use_it, Kind::Normal, Act::Profile(n)).detail = p.name.clone();
                    }
                }
            }
            l.field(tr("Save this bar as"), tr("A name, such as Work or Games"), Field::Profile, "");
            l.section(tr("Your command"));
            l.field(tr("Command"), tr("Its first line of output is shown on the bar"), Field::Script, "echo hello");
            l.stepper(tr("Runs every"), &smooth_core::i18n::exact(cfg.bar.script_every as i64), |c, by| {
                let step = if c.bar.script_every as i32 + by > 60 || (c.bar.script_every == 60 && by > 0) { 60 } else { 5 };
                c.bar.script_every = (c.bar.script_every as i32 + by * step).clamp(5, 3600) as u32
            });
            l.section(tr("Position"));
            l.pick(tr("Place on the screen"), "", picks!(cfg.bar.edge, bar.edge; tr("Bottom") => Edge::Bottom, tr("Top") => Edge::Top));
            l.toggle(tr("On every screen"), "", cfg.bar.all_screens, |c| c.bar.all_screens ^= true);
            if cfg.bar.all_screens {
                l.pick(
                    tr("Open apps"),
                    tr("On the bar of each screen"),
                    picks!(cfg.bar.apps_on, bar.apps_on; tr("All") => AppsOn::Everywhere, tr("All on main") => AppsOn::MainAndOwn, tr("Only its own") => AppsOn::Own),
                );
            }
            l.toggle(tr("Floating panels"), tr("Open panels without moving the icons on the bar"), cfg.bar.floating_panels, |c| c.bar.floating_panels ^= true);
            l.pick(
                tr("Hide by itself"),
                tr("Touch the screen edge to bring it back"),
                picks!(cfg.bar.hide, bar.hide; tr("Never") => Hide::Never, tr("When in the way") => Hide::Covered, tr("Always") => Hide::Always),
            );
            match cfg.bar.hide {
                Hide::Never => l.toggle(tr("Keep space for the bar"), tr("Maximised windows end above it"), cfg.bar.reserve_space, |c| c.bar.reserve_space ^= true),
                Hide::Covered => l.note(tr("The bar leaves while a window reaches it. The pill still comes out for notifications, codes and the volume.")),
                Hide::Always => l.note(tr("The pill still comes out for notifications, codes and the volume.")),
            }
            l.section(tr("Islands"));
            l.note(tr("Drag islands along the bar to arrange them."));
            l.button(tr("Tray icons"), "", tr("Choose"), Act::Open(What::Quick(Quick::Tray)));
            for i in Island::ALL.iter().copied().filter(|i| !i.fixed() && *i != Island::Tray) {
                let on = cfg.bar.order.contains(&i);
                l.switch(island_name(i), "", on, Act::Set(Rc::new(move |c| if on { c.bar.order.retain(|x| *x != i) } else { c.bar.order.push(i) })));
            }
            if cfg.bar.order.contains(&Island::Disk) {
                l.pick(tr("On the disk island"), "", picks!(cfg.bar.disk, bar.disk; tr("Free space") => DiskShows::Free, tr("Activity") => DiskShows::Activity));
            }
            l.section(tr("Apps"));
            l.toggle(tr("Middle-click to close an app"), tr("Closes all its windows instead of opening a new one"), cfg.bar.middle_click_closes, |c| c.bar.middle_click_closes ^= true);
            if let Some(q) = l.row(tr("App icon size"), "", 250.0) {
                let size = cfg.bar.icon_size;
                let slider = rect(q.right() - 198.0, q.cy() - 14.0, 132.0, 28.0);
                let range = Bar::ICON_SIZE_MAX - Bar::ICON_SIZE_MIN;
                l.ui.slider(slider, (size - Bar::ICON_SIZE_MIN) / range, None, tr("App icon size"), Slide::IconSize);
                let color = l.ui.c.text;
                l.ui.right(&format!("{} px", size as u32), rect(q.right() - 58.0, q.y, 58.0, q.h), 12.5, 400, color);
            }
            l.toggle(tr("Magnify icons"), "", cfg.bar.magnify, |c| c.bar.magnify ^= true);
            l.toggle(tr("Show names while pointing"), "", cfg.bar.labels, |c| c.bar.labels ^= true);
            for id in &cfg.bar.hidden_apps {
                let k = id.clone();
                l.button(&st.app_name(id), tr("Hidden from the bar"), tr("Show again"), Act::Set(Rc::new(move |c| c.bar.hidden_apps.retain(|x| *x != k))));
            }
        }
        Page::Desktop => {
            l.section(tr("On the desktop"));
            for gadget in smooth_core::config::Gadget::ALL {
                let on = cfg.desk.widgets.iter().any(|p| p.gadget == *gadget);
                l.switch(super::desk::name(*gadget), "", on, Act::Gadget(*gadget));
            }
            l.note(tr("They lie on the main screen, under your windows. Drag one to move it; a right-click takes it away."));
        }
        Page::Home => {
            l.section(tr("What the pill opens"));
            l.toggle(tr("Music"), "", cfg.home.media, |c| c.home.media ^= true);
            l.toggle(tr("Timer and focus"), "", cfg.home.timer, |c| c.home.timer ^= true);
            l.toggle(tr("Stash"), tr("Remembers what you copied"), cfg.home.stash, |c| c.home.stash ^= true);
            l.toggle(tr("To do"), "", cfg.home.todo, |c| c.home.todo ^= true);
            l.toggle(tr("Notifications"), "", cfg.home.notifications, |c| c.home.notifications ^= true);
            l.toggle(tr("Calendar"), "", cfg.home.calendar, |c| c.home.calendar ^= true);
            l.section(tr("Focus"));
            l.pick(tr("Length"), "", picks!(cfg.home.focus_minutes, home.focus_minutes; "15" => 15, "25" => 25, "45" => 45, "60" => 60, "90" => 90));
        }
        Page::Spaces => {
            l.section(tr("Workspaces"));
            for (n, s) in st.spaces.iter().enumerate() {
                let apps: std::collections::BTreeSet<String> = s.windows.iter().map(|w| st.app_name(&w.app)).chain(s.links.iter().map(|l| short_url(l))).collect();
                l.button(&s.name, &apps.into_iter().collect::<Vec<_>>().join(", "), tr("Open…"), Act::Open(What::Menu(Menu::Space(n))));
            }
            l.field(tr("Remember what is open now"), tr("Under a name, with the place of every window"), Field::Space, tr("Name"));
            l.field(tr("Add a file or a site"), tr("The workspace, an equals sign, and what to open with it"), Field::SpaceLink, "Work = https://…");
            l.section(tr("Zones"));
            let same = |set: &[&str]| cfg.spaces.zones.iter().map(|z| z.as_str()).eq(set.iter().copied());
            let mut sets: Vec<(String, bool, Act)> = vec![(tr("None").into(), cfg.spaces.zones.is_empty(), Act::Set(Rc::new(|c| c.spaces.zones.clear())))];
            for ((_, set), name) in smooth_core::spaces::READY.iter().zip([tr("Columns"), tr("Wide"), tr("One large"), tr("Grid")]) {
                sets.push((name.into(), same(set), Act::Set(Rc::new(move |c| c.spaces.zones = set.iter().map(|z| z.to_string()).collect()))));
            }
            l.choose(tr("Ready sets"), "", &sets);
            for line in &cfg.spaces.zones {
                let Some((name, part)) = line.split_once('=') else { continue };
                let gone = line.clone();
                l.button(name.trim(), &format!("{} %", part.trim()), tr("Remove"), Act::Set(Rc::new(move |c| c.spaces.zones.retain(|x| *x != gone))));
            }
            l.field(tr("Add a zone"), tr("A name, then left, top, width and height in percent"), Field::Zone, "Notes = 0 0 30 100");
            l.note(tr("Hold Win and drag a window, then press Shift: the zones appear, and the window goes into the one under the pointer."));
            l.section(tr("Always for an app"));
            for r in &cfg.spaces.rules {
                let mut what = vec![];
                if r.top {
                    what.push(tr("Stay on top").to_string());
                }
                if r.large {
                    what.push(tr("Open maximised").into());
                }
                if r.screen > 0 {
                    what.push(tr("Open on screen {}").replace("{}", &r.screen.to_string()));
                }
                if !r.zone.is_empty() {
                    what.push(tr("Open in zone {}").replace("{}", &r.zone));
                }
                let app = r.app.clone();
                l.button(&st.app_name(&r.app), &what.join(" · "), tr("Remove"), Act::Set(Rc::new(move |c| c.spaces.rules.retain(|x| x.app != app))));
            }
            l.note(tr("Right-click an app on the bar and choose what its windows always do."));
        }
        Page::Auto => {
            l.section(tr("When something happens"));
            for line in &cfg.auto.rules {
                let Some((when, what)) = line.split_once('=') else { continue };
                let gone = line.clone();
                l.button(when.trim(), what.trim(), tr("Remove"), Act::Set(Rc::new(move |c| c.auto.rules.retain(|x| *x != gone))));
            }
            l.field(tr("Add an automation"), tr("When, then an equals sign and what to do"), Field::Auto, "headphones = volume 30");
            l.section(tr("Ready to use"));
            for r in smooth_core::auto::READY.into_iter().filter(|r| !cfg.auto.rules.iter().any(|x| x == r)) {
                l.button(r, "", tr("Add"), Act::Set(Rc::new(move |c| c.auto.rules.push(r.into()))));
            }
            l.section(tr("Plugins"));
            for p in &st.plugins {
                let id = p.id.clone();
                l.switch(&p.name, &p.about, cfg.plugins.on.contains(&p.id), deed(move |a| a.switch_plugin(&id)));
            }
            for (id, why) in &st.plugin_trouble {
                l.row(id, why, 0.0);
            }
            l.button(
                tr("Folder for plugins"),
                tr("Each has a folder of its own with a plugin.toml in it"),
                tr("Open"),
                deed(|a| {
                    let _ = std::fs::create_dir_all(crate::plugs::folder());
                    a.act(Act::Url(crate::plugs::folder().to_string_lossy().into_owned()), a.keyboard());
                }),
            );
            l.button(tr("Example of such a file"), tr("Any program or script can write one"), tr("Copy"), Act::Copy(smooth_core::plug::EXAMPLE.into()));
            l.note(tr("A plugin starts programs, and they can do everything you can. Switch on only what you trust."));
            l.section(tr("Good to know"));
            l.note(&format!("{} {}.", tr("Before the equals sign:"), smooth_core::auto::NAMES));
            l.note(&format!("{} {}.", tr("After it, a program, a file, an address, or one of these:"), smooth_core::binds::NAMES));
        }
        Page::Clean => {
            let Some(r) = &st.room else {
                l.section(tr("Looking…"));
                return;
            };
            l.section(tr("Nobody needs these any more"));
            let files = |n: u64, size: u64| format!("{} · {}", plural(n, "file", "files"), bytes(size));
            if r.temp.0 > 0 {
                l.button(tr("Old temporary files"), &files(r.temp.0, r.temp.1), tr("Delete…"), Act::Open(What::Menu(Menu::ClearTemp)));
            } else {
                l.row(tr("Old temporary files"), tr("None"), 0.0);
            }
            if r.bin.0 > 0 {
                l.button(tr("Recycle Bin"), &files(r.bin.0, r.bin.1), tr("Empty…"), deed(|a| a.empty_bin()));
            } else {
                l.row(tr("Recycle Bin"), tr("None"), 0.0);
            }
            l.section(tr("Large files in your folders"));
            if r.large.is_empty() {
                l.row(tr("None"), "", 0.0);
            }
            for (path, size) in &r.large {
                let p = std::path::Path::new(path);
                let name = |p: Option<&std::ffi::OsStr>| p.map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                l.button(&name(p.file_name()), &format!("{} · {}", bytes(*size), name(p.parent().and_then(|p| p.file_name()))), tr("More…"), Act::Open(What::Menu(Menu::File(path.clone()))));
            }
            let idle = crate::auto::idle_apps(st);
            if !idle.is_empty() {
                l.section(tr("Apps not opened for three months"));
                for (id, t) in idle {
                    l.button(&st.app_name(&id), &smooth_core::i18n::long_date(smooth_core::date::Date::of(t)), tr("Uninstall…"), Act::Open(What::Menu(Menu::Uninstall(id.clone()))));
                }
            }
            l.section(tr("More"));
            l.button(tr("Windows cleans up by itself"), "", tr("Open settings"), Act::Url("ms-settings:storagesense".into()));
        }
        Page::Search => {
            l.section(tr("Search"));
            l.pick(
                tr("Search the web with"),
                "",
                picks!(cfg.search.engine, search.engine; "Google" => Engine::Google, "DuckDuckGo" => Engine::DuckDuckGo, "Bing" => Engine::Bing, "Brave" => Engine::Brave),
            );
            l.toggle(tr("Find files"), tr("Uses the index Windows already keeps"), cfg.search.files, |c| c.search.files ^= true);
            l.section(tr("Start"));
            l.toggle(tr("Show recent files"), "", cfg.search.recent, |c| c.search.recent ^= true);
            l.toggle(tr("Show all apps"), tr("Without them only the pinned ones; search still finds everything"), cfg.search.all_apps, |c| c.search.all_apps ^= true);
            l.section(tr("Texts at hand"));
            for line in &cfg.search.snippets {
                let Some((name, text)) = smooth_core::config::snippet(line) else { continue };
                let gone = line.clone();
                l.button(name, text, tr("Remove"), Act::Set(Rc::new(move |c| c.search.snippets.retain(|x| *x != gone))));
            }
            l.toggle(tr("Write them anywhere"), tr("A semicolon and the name, as in ;sig, become the text in any app"), cfg.search.expand, |c| c.search.expand ^= true);
            l.field(tr("Add a text"), tr("A name of one word, an equals sign, and the text"), Field::Snippet, "sig = Kind regards");
            l.section(tr("Good to know"));
            l.note(tr("Type a sum to calculate it, “timer 10” to start a timer, “yt”, “gh”, “wiki” or “maps” and a few words to search there."));
            l.note(tr("“10 km in mi” converts units, a colon and a word finds an emoji, and the name of a text at hand copies it."));
        }
        Page::Capture => {
            l.section(tr("Video"));
            l.pick(tr("Frames per second"), "", picks!(cfg.capture.fps, capture.fps; "30" => 30, "60" => 60, "120" => 120));
            l.pick(tr("Size"), "", picks!(cfg.capture.height, capture.height; tr("Original") => 0, "1440p" => 1440, "1080p" => 1080, "720p" => 720));
            l.pick(tr("Quality"), tr("Better video takes more space"), picks!(cfg.capture.quality, capture.quality; tr("Small") => 0, tr("Good") => 1, tr("Best") => 2));
            l.toggle(tr("Show the pointer"), "", cfg.capture.cursor, |c| c.capture.cursor ^= true);
            l.section(tr("Sound"));
            l.toggle(tr("What the computer plays"), "", cfg.capture.sound, |c| c.capture.sound ^= true);
            l.toggle(tr("Microphone"), "", cfg.capture.mic, |c| c.capture.mic ^= true);
            l.section(tr("Instant replay"));
            l.toggle(tr("Keep the last seconds"), tr("Only in memory, until you save them"), cfg.capture.keep, |c| c.capture.keep ^= true);
            l.pick(tr("How long"), "", picks!(cfg.capture.keep_seconds, capture.keep_seconds; "15 s" => 15, "30 s" => 30, "1 min" => 60, "2 min" => 120, "5 min" => 300));
            l.section(tr("Shortcuts"));
            l.toggle(tr("Open with Alt + Z"), tr("Some editors use it to wrap lines"), cfg.capture.alt_z, |c| c.capture.alt_z ^= true);
            l.toggle(tr("Take the keys of the Game Bar"), tr("Also in games"), cfg.capture.keys, |c| c.capture.keys ^= true);
            for (k, t) in [
                ("Win + Alt + C", tr("Capture")),
                ("Win + Alt + R", tr("Begin or end a recording")),
                ("Win + Alt + G", tr("Save the replay")),
                ("Win + Alt + PrtScn", tr("Take a screenshot")),
                ("Win + Alt + M", tr("Microphone on or off")),
            ] {
                l.keys(k, t);
            }
            l.section(tr("Folder"));
            l.button(tr("Recordings and screenshots"), &super::capture::folder(cfg), tr("Open"), Act::CaptureFolder);
            l.field(tr("Another folder"), "", Field::CaptureFolder, "D:\\Videos");
        }
        Page::Windows => {
            l.note(tr("These belong to Windows itself. They stay as they are when Smooth is gone."));
            l.section(tr("Appearance"));
            for t in [Tweak::DarkApps, Tweak::DarkSystem, Tweak::Transparency, Tweak::AccentTitles, Tweak::Animations] {
                l.tweak(t, "");
            }
            l.section(tr("File Explorer"));
            l.tweak(Tweak::FullMenu, tr("Without “Show more options”, once Explorer has restarted"));
            for t in [Tweak::Extensions, Tweak::Hidden, Tweak::ThisPc, Tweak::Compact, Tweak::Ticks, Tweak::Follow, Tweak::Recent, Tweak::Frequent] {
                l.tweak(t, "");
            }
            l.section(tr("Desktop icons"));
            for t in [Tweak::IconPc, Tweak::IconBin, Tweak::IconUser] {
                l.tweak(t, "");
            }
            l.section(tr("Moving windows"));
            for t in [Tweak::Snap, Tweak::SnapLayouts, Tweak::SnapSuggest, Tweak::Shake, Tweak::DragContent] {
                l.tweak(t, "");
            }
            l.section(tr("Mouse and keyboard"));
            l.level(tr("Pointer speed"), Level::Pointer);
            l.level(tr("Lines for each turn of the wheel"), Level::Wheel);
            l.level(tr("How fast a held key repeats"), Level::KeyRepeat);
            for t in [Tweak::Precision, Tweak::HidePointer, Tweak::FindPointer, Tweak::PointToActivate, Tweak::PrintScreen, Tweak::StickyKeys] {
                l.tweak(t, "");
            }
            l.section(tr("Less noise"));
            l.tweak(Tweak::Tips, tr("In Start, in Settings, in Explorer and on the lock screen"));
            l.tweak(Tweak::Ads, "");
            l.tweak(Tweak::Reminders, "");
            l.section(tr("More in Windows"));
            l.button(tr("Restart Explorer"), tr("Closes its folder windows. Some of these need it"), tr("Restart"), Act::RestartExplorer);
            for (name, page) in [
                (tr("Display"), "display"),
                (tr("Sound"), "sound"),
                (tr("Startup apps"), "startupapps"),
                (tr("Default apps"), "defaultapps"),
                (tr("Installed apps"), "appsfeatures"),
                (tr("Windows Update"), "windowsupdate"),
            ] {
                l.button(name, "", tr("Open"), Act::Url(format!("ms-settings:{page}")));
            }
        }
        Page::Lights => lights(l),
        Page::Startup => {
            l.note(tr("Each of these makes signing in a little slower. Switching one off removes nothing; you can still open it yourself."));
            let Some(all) = &st.startup else { return };
            for on in [true, false] {
                let some: Vec<_> = all.iter().enumerate().filter(|(_, i)| i.on == on).collect();
                if !some.is_empty() {
                    l.section(&format!("{} · {}", if on { tr("Starts with Windows") } else { tr("Switched off") }, some.len()));
                }
                for (n, i) in some {
                    l.startup(n, i);
                }
            }
            l.note(tr("Services and scheduled tasks are not listed. For what starts for everyone, Windows asks for an administrator."));
        }
        Page::Alerts => {
            l.section(tr("Notifications"));
            l.toggle(tr("Do not disturb"), tr("New ones wait quietly in the home panel"), cfg.alerts.do_not_disturb, |c| c.alerts.do_not_disturb ^= true);
            l.toggle(tr("Quiet hours"), tr("Do not disturb switches on by itself"), cfg.alerts.quiet_hours, |c| c.alerts.quiet_hours ^= true);
            if cfg.alerts.quiet_hours {
                l.stepper(tr("From"), &st.clock(cfg.alerts.quiet_from as i64), |c, by| c.alerts.quiet_from = (c.alerts.quiet_from as i32 + by).rem_euclid(1440) as u32);
                l.stepper(tr("Until"), &st.clock(cfg.alerts.quiet_to as i64), |c, by| c.alerts.quiet_to = (c.alerts.quiet_to as i32 + by).rem_euclid(1440) as u32);
            }
            l.toggle(tr("Show in the pill"), "", cfg.alerts.in_pill, |c| c.alerts.in_pill ^= true);
            l.pick(tr("For how long"), "", picks!(cfg.alerts.seconds, alerts.seconds; tr("4 s") => 4, tr("6 s") => 6, tr("10 s") => 10, tr("20 s") => 20));
            l.toggle(tr("Offer login codes"), tr("A code from a message is one click from the clipboard"), cfg.alerts.codes, |c| c.alerts.codes ^= true);
            l.toggle(tr("Screenshots"), tr("They wait in the pill for a moment, to be dragged where you need them"), cfg.alerts.shots, |c| c.alerts.shots ^= true);
            l.toggle(tr("Finished downloads"), tr("They wait there in the same way"), cfg.alerts.downloads, |c| c.alerts.downloads ^= true);
            if st.battery.is_some() {
                l.section(tr("Battery"));
                l.pick(
                    tr("Charged enough"),
                    tr("A battery that is not always full lasts for more years"),
                    picks!(cfg.alerts.battery_high, alerts.battery_high; tr("Off") => 0, "70 %" => 70, "80 %" => 80, "90 %" => 90),
                );
                l.pick(tr("Nearly empty"), "", picks!(cfg.alerts.battery_low, alerts.battery_low; tr("Off") => 0, "10 %" => 10, "20 %" => 20, "30 %" => 30));
            }
            l.section("T3 Code");
            l.pick(
                tr("Agents"),
                if st.found.t3.is_some() { tr("The pill tells, a click opens the thread") } else { tr("T3 Code is not on this computer") },
                picks!(cfg.alerts.agents, alerts.agents; tr("Off") => Agents::Off, tr("When needed") => Agents::Needed, tr("Also when done") => Agents::All),
            );
            l.section(tr("From other programs"));
            for id in &cfg.alerts.muted {
                let k = id.clone();
                l.button(&st.app_name(id), tr("Muted"), tr("Unmute"), Act::Set(Rc::new(move |c| c.alerts.muted.retain(|x| *x != k))));
            }
            if st.notes_denied {
                l.button(tr("Windows is not sharing notifications"), tr("Allow access in Windows settings"), tr("Open settings"), Act::Url("ms-settings:privacy-notifications".into()));
            }
            l.button(tr("Windows shows its own banners too"), tr("You can switch them off there"), tr("Open settings"), Act::Url("ms-settings:notifications".into()));
        }
        Page::Keys => {
            l.section(tr("Taken over from Windows"));
            l.toggle(tr("Windows key"), tr("Start, Win+1–9, Win+A, Win+N, Win+B, Win+S"), cfg.general.win_key, |c| c.general.win_key ^= true);
            l.toggle("Alt+Tab", tr("Live window switcher; type to filter, Del closes"), cfg.general.alt_tab, |c| c.general.alt_tab ^= true);
            l.toggle(tr("Volume keys"), tr("The pill shows the volume instead of the Windows bubble"), cfg.general.media_keys, |c| c.general.media_keys ^= true);
            l.toggle(
                "Win+V",
                if cfg.feeds.clipboard { tr("What you copied, with pictures and a search") } else { tr("Needs “Remember what I copy”, under Privacy") },
                cfg.general.clips_key,
                |c| c.general.clips_key ^= true,
            );
            l.toggle(tr("More shortcuts"), "Win+C, W, J, Y, Win+Shift+C, T, F, A, Win+Alt+0…9", cfg.general.more_keys, |c| c.general.more_keys ^= true);
            l.section(tr("Mouse"));
            l.toggle(tr("Drag windows from anywhere"), tr("Hold Win: the left button moves, the right one resizes"), cfg.mouse.drag, |c| c.mouse.drag ^= true);
            l.toggle(tr("Win and the wheel change the volume"), "", cfg.mouse.win_wheel, |c| c.mouse.win_wheel ^= true);
            l.pick(
                tr("Wheel over the bar"),
                "",
                picks!(cfg.mouse.bar_wheel, mouse.bar_wheel; tr("Volume") => BarWheel::Volume, tr("Desktops") => BarWheel::Desktops, tr("Nothing") => BarWheel::Nothing),
            );
            l.section(tr("Your own shortcuts"));
            for line in &cfg.general.shortcuts {
                let Some(b) = smooth_core::binds::parse(line) else { continue };
                let gone = line.clone();
                l.button(&b.keys, &b.target, tr("Remove"), Act::Set(Rc::new(move |c| c.general.shortcuts.retain(|x| *x != gone))));
            }
            l.field(tr("Add a shortcut"), tr("Keys with Win, an equals sign, and what to open"), Field::Shortcut, "Win+Alt+T = wt.exe");
            l.note(tr("A program, a file, a folder or an address opens. These names do what Smooth does itself:"));
            l.note(smooth_core::binds::NAMES);
            l.section(tr("All shortcuts"));
            for (k, t) in [
                ("Win", tr("Start and search")),
                ("Win + 1…9", tr("Open or switch to an app on the bar")),
                ("Win + Shift + 1…9", tr("New window of that app")),
                ("Win + A", tr("Quick settings")),
                ("Win + N", tr("Notifications")),
                ("Win + B", tr("Apps in the background")),
                ("Win + V", tr("What you copied")),
                ("Win + Ctrl + V", tr("Sound")),
                ("Win + C", tr("Home panel")),
                ("Win + J", tr("To do")),
                ("Win + W", tr("Weather")),
                ("Win + Y", tr("Screen time")),
                ("Win + Shift + C", tr("Colour picker")),
                ("Win + Shift + T", tr("Keep on top")),
                ("Win + Shift + F", tr("Focus")),
                ("Win + Shift + A", tr("Microphone on or off")),
                ("Win + Alt + 1 2 3", tr("Snap to a third")),
                ("Win + Alt + 4 5 6 7", tr("Snap to a quarter")),
                ("Win + Alt + 8 9", tr("Snap to two thirds")),
                ("Win + Alt + 0", tr("Snap to the centre")),
                ("Alt + Tab", tr("Switch windows")),
                ("Ctrl + ↵", tr("Open a result as administrator")),
                ("Esc", tr("Close")),
            ] {
                l.keys(k, t);
            }
            l.note(tr("While a window that runs as administrator is in front, Windows keeps these keys to itself."));
        }
        Page::Ai => {
            l.section(tr("Change a selected text with Claude"));
            l.toggle(tr("Summarise, correct, rewrite, translate"), tr("Off, nothing is ever sent. On, a text goes to Anthropic when you click what to do with it"), cfg.words.on, |c| {
                c.words.on ^= true
            });
            if cfg.words.on {
                if st.has_key {
                    l.button(tr("Key for the Claude API"), tr("Kept the way Windows keeps passwords"), tr("Forget"), deed(|a| a.keep_key("")));
                } else {
                    l.field(tr("Key for the Claude API"), tr("From platform.claude.com. Every request is billed to its account"), Field::Key, "sk-ant-…");
                }
                let models: Vec<Pick> = smooth_core::ask::MODELS.iter().map(|&(n, id)| (n, cfg.words.model == id, Rc::new(move |c: &mut Config| c.words.model = id.into()) as Change)).collect();
                l.pick(tr("Model"), tr("The first is the most able, the last the cheapest"), &models);
                let own = crate::ask::into(st);
                l.field(tr("Translate into"), "", Field::Into, &own);
                let key = "Win+Alt+C = change text";
                if !cfg.general.shortcuts.iter().any(|s| s.ends_with("= change text")) {
                    l.button(tr("Keys for the selected text"), "Win + Alt + C", tr("Add"), Act::Set(Rc::new(move |c| c.general.shortcuts.push(key.into()))));
                }
            }
            l.section(tr("Where the numbers come from"));
            match st.found.t3 {
                Some(n) => {
                    let sub = format!("{} {}", tr("Found:"), plural(n as u64, "account with limits", "accounts with limits"));
                    l.toggle("T3 Code", &sub, cfg.ai.t3, |c| c.ai.t3 ^= true)
                }
                None => {
                    l.row("T3 Code", tr("Not on this PC. It knows the limits of all accounts you use in it"), 0.0);
                }
            }
            let (now, sub) = match (cfg.ai.claude, st.claude_ready, st.found.claude) {
                (true, true, _) => (Claude::Code, tr("Connected: limits update while you use it")),
                (true, _, true) => (Claude::App, tr("Claude Code also tells when limits start over")),
                (false, _, true) => (Claude::Off, tr("Nothing is read")),
                _ => (Claude::Off, tr("Reads your limits from Claude Code, never your account")),
            };
            let mut ways = vec![(tr("Off"), Claude::Off), (tr("App"), Claude::App), ("Claude Code", Claude::Code)];
            ways.retain(|w| w.1 != Claude::App || st.found.claude);
            l.choose("Claude", sub, &ways.into_iter().map(|(n, c)| (n.to_string(), now == c, Act::Claude(c))).collect::<Vec<_>>());
            l.toggle("Codex", tr("Reads what it writes down on this PC"), cfg.ai.codex, |c| c.ai.codex ^= true);
            for (i, s) in cfg.ai.sources.iter().enumerate() {
                let name = if s.starts_with("https://") { short_url(s) } else { smooth_platform::util::file_stem(s) };
                let sub = match st.found.own.get(i) {
                    Some(0) => tr("No limits in there").to_string(),
                    Some(n) => plural(*n as u64, "account with limits", "accounts with limits"),
                    None => String::new(),
                };
                let gone = s.clone();
                l.button(&name, &sub, tr("Remove"), Act::Set(Rc::new(move |c| c.ai.sources.retain(|x| *x != gone))));
            }
            l.field(tr("Something else"), tr("A JSON file or an https:// address"), Field::Limits, "C:\\…\\limits.json");
            l.button(tr("Example of such a file"), tr("Any program or script can write one"), tr("Copy"), Act::Copy(EXAMPLE.into()));
            if !st.accounts.is_empty() {
                l.section(tr("Accounts"));
                for (p, seat) in st.accounts.iter().zip(seats(&cfg.ai, &st.accounts)) {
                    let used = p.main(cfg.ai.number, utc(st)).map_or(String::new(), |w| limit(&cfg.ai, w.used));
                    let sub = if p.maker == p.name { used } else { format!("{}, {used}", p.maker) };
                    let to = |s: Seat| -> Change {
                        let id = p.id.clone();
                        Rc::new(move |c: &mut Config| {
                            c.ai.accounts.insert(id.clone(), s);
                        })
                    };
                    l.pick(&p.name, &sub, &[(tr("On the bar"), Seat::Bar), (tr("In the panel"), Seat::Panel), (tr("Hidden"), Seat::Hidden)].map(|(n, s)| (n, seat == s, to(s))));
                }
            }
            l.section(tr("On the bar"));
            l.pick(
                tr("How much to show"),
                tr("A click always shows everything"),
                picks!(cfg.ai.detail, ai.detail; tr("Only rings") => Detail::Rings, tr("Numbers") => Detail::Numbers, tr("Names too") => Detail::Names),
            );
            l.pick(tr("Numbers and rings show"), "", picks!(cfg.ai.count, ai.count; tr("What is left") => Count::Left, tr("What is used") => Count::Used));
            l.pick(tr("Which limit"), "", picks!(cfg.ai.number, ai.number; tr("The most used") => Number::Fullest, tr("Session") => Number::Session, tr("Week") => Number::Week));
            let on = cfg.bar.order.contains(&Island::Ai);
            l.switch(tr("Show this island"), "", on, Act::Set(Rc::new(move |c| if on { c.bar.order.retain(|x| *x != Island::Ai) } else { c.bar.order.push(Island::Ai) })));
            l.section(tr("Notifications"));
            l.toggle(tr("Tell me about my limits"), tr("When one is nearly used up, and when it is back"), cfg.ai.warn, |c| c.ai.warn ^= true);
        }
        Page::Feeds => {
            l.section(tr("Weather"));
            match &cfg.weather.town {
                Some(t) => l.button(&t.name, &t.region, tr("Remove"), Act::Set(Rc::new(|c| c.weather.town = None))),
                None => {
                    l.field(tr("Town"), tr("Weather comes from Open-Meteo once you choose one"), Field::Town, tr("Search for a town"));
                    for t in st.towns.iter().take(6) {
                        l.button(&t.name, &t.region, tr("Choose"), Act::Town(t.clone()));
                    }
                }
            }
            l.pick(tr("Units"), "", picks!(cfg.weather.units, weather.units; "°C" => Units::Celsius, "°F" => Units::Fahrenheit));
            l.section(tr("Calendars"));
            for (i, u) in cfg.feeds.calendars.iter().enumerate() {
                l.button(
                    &short_url(u),
                    tr("Refreshes every half hour"),
                    tr("Remove"),
                    Act::Set(Rc::new(move |c| {
                        if i < c.feeds.calendars.len() {
                            c.feeds.calendars.remove(i);
                        }
                    })),
                );
            }
            l.field(tr("Add a calendar"), tr("Private .ics address from Google, Outlook or Apple"), Field::Calendar, "https://…");
            l.section(tr("Accounts"));
            l.field("GitHub", tr("Shows public contributions of this user"), Field::Github, tr("User name"));
        }
        Page::Privacy => {
            l.section(tr("What stays here"));
            l.note(tr("There is no account and no tracking. Notes, clipboard and screen time live in one folder on this PC and are never sent anywhere."));
            l.note(tr("Login codes are forgotten when Smooth closes, unless you pin one. Notifications are only read while the home panel, the pill or login codes need them."));
            l.toggle(tr("Remember what I copy"), tr("Passwords from password managers are always skipped"), cfg.feeds.clipboard, |c| c.feeds.clipboard ^= true);
            l.toggle(tr("Take the tracking out of links"), tr("Copied addresses lose what only tells where you came from"), cfg.feeds.clean_links, |c| c.feeds.clean_links ^= true);
            l.section(tr("What goes online"));
            l.note(tr("GitHub is asked for new versions, unless you switch that off. The rest only if you switch it on: weather (Open-Meteo), calendars at the addresses you add, public contributions from GitHub. Web searches open in your browser."));
            l.button(tr("Your data"), "", tr("Open folder"), Act::Url(smooth_platform::util::data_dir().to_string_lossy().into_owned()));
        }
        Page::About => {
            l.section(smooth_core::APP);
            let u = &st.update;
            let title = format!("{} {}", tr("Version"), Version::own());
            let last = || u.looked.map_or(String::new(), |t| tr("looked at {}").replace("{}", &st.clock(minutes(t))));
            match (&u.stage, u.newer()) {
                (Stage::Fetching(_) | Stage::Ready, _) => drop(l.row(&title, tr("Fetching the new version"), 0.0)),
                (_, Some(r)) => l.button(&title, &tr("Smooth {} is here").replace("{}", &r.version.to_string()), tr("See what is new"), Act::Open(What::Update)),
                (Stage::Looking, _) => drop(l.row(&title, tr("Looking for a new version…"), 0.0)),
                (Stage::Failed(e), _) => l.button(&title, e, tr("Look again"), Act::LookForUpdate),
                (Stage::Rest, None) if u.looked.is_some() => l.button(&title, &format!("{} · {}", tr("This is the newest version"), last()), tr("Look again"), Act::LookForUpdate),
                (Stage::Rest, None) => l.button(&title, "", tr("Look for a new one"), Act::LookForUpdate),
            }
            l.toggle(tr("Look for new versions"), tr("Asks GitHub a few times a day"), cfg.general.updates, |c| c.general.updates ^= true);
            if cfg.general.updates {
                let about = if st.installed { tr("While you are away. It is checked first, and taken back if it does not start") } else { tr("Only the installed copy does this") };
                l.toggle(tr("Install them by itself"), about, cfg.general.auto_update, |c| c.general.auto_update ^= true);
            }
            l.note(tr("Free software under the GPL 3.0 licence. An independent project, not connected with Microsoft."));
            l.button(tr("Quit"), tr("The Windows taskbar comes back at once"), tr("Quit"), Act::Quit);
        }
    }
}

/// Limits from anywhere, in the format of `usage::own`.
const EXAMPLE: &str = r#"{"name": "Budget", "windows": [{"label": "Tokens", "used": 40, "of": 200, "resets_at": "2027-02-01", "minutes": 43200}]}"#;

/// A colour to choose: what is kept, a letter on it, how it looks, and its name.
type Swatch<'x> = (&'x str, &'x str, Color, &'x str);
fn swatches(l: &mut List, title: &str, sub: &str, cur: &str, choices: &[Swatch], set: impl Fn(&mut Config, String) + Clone + 'static) {
    let Some(q) = l.row(title, sub, 11.0 + 31.0 * choices.len() as f32) else { return };
    let c = l.ui.c;
    let mut x = q.right();
    for (value, letter, colour, name) in choices.iter().rev() {
        let r = rect(x - 28.0, q.cy() - 13.0, 26.0, 26.0);
        x -= 31.0;
        l.ui.p.circle(r.cx(), r.cy(), 10.0, *colour);
        if !letter.is_empty() {
            l.ui.center(letter, r, 11.0, 600, smooth_core::color::rgb(0x101014));
        }
        let on = *value == cur;
        if on {
            l.ui.p.ring(r.cx(), r.cy(), 12.6, 1.8, 1.0, c.text, c.text);
        }
        let (set, v) = (set.clone(), value.to_string());
        let s = l.ui.spot(r, name, 13.0, Act::Set(Rc::new(move |c| set(c, v.clone()))));
        s.role = Role::Radio(on);
        s.detail = title.into();
    }
}
fn accent(l: &mut List) {
    let st = l.ui.st;
    let windows = st.look.accent.map_or(st.accent, |c| smooth_core::color::readable(smooth_core::color::rgb(c)));
    let mut v = vec![("", "A", st.accent, tr("Automatic")), ("windows", "W", windows, tr("As in Windows"))];
    v.extend(["#7aa2f7", "#a78bfa", "#f472b6", "#fb7185", "#fb923c", "#facc15", "#4ade80", "#2dd4bf"].map(|h| (h, "", Color::parse(h).unwrap_or(st.accent), h)));
    swatches(l, tr("Accent"), tr("Automatic follows the wallpaper"), &st.cfg.look.accent, &v, |c, v| c.look.accent = v);
}

fn family_name(f: Family) -> &'static str {
    match f {
        Family::Colours => tr("Colours"),
        Family::Nature => tr("Nature"),
        Family::Motion => tr("Moving"),
        Family::Music => tr("Music"),
        Family::Live => tr("Reactive"),
    }
}
pub fn effect_name(e: Effect) -> &'static str {
    match e {
        Effect::Static => tr("One colour"),
        Effect::Breathing => tr("Breathing"),
        Effect::Cycle => tr("Colour cycle"),
        Effect::Wave => tr("Rainbow"),
        Effect::Gradient => tr("Two colours"),
        Effect::Plasma => tr("Plasma"),
        Effect::Kaleidoscope => tr("Kaleidoscope"),
        Effect::Neon => tr("Neon sign"),
        Effect::Aurora => tr("Northern lights"),
        Effect::Ocean => tr("Waves"),
        Effect::Lava => tr("Lava lamp"),
        Effect::Fire => tr("Fire"),
        Effect::Storm => tr("Thunderstorm"),
        Effect::Rain => tr("Raindrops"),
        Effect::Galaxy => tr("Galaxy"),
        Effect::Twinkle => tr("Stars"),
        Effect::Fireflies => tr("Fireflies"),
        Effect::Candles => tr("Candles"),
        Effect::Snow => tr("Snowfall"),
        Effect::Comet => tr("Comet"),
        Effect::Meteors => tr("Shooting stars"),
        Effect::Scanner => tr("Scanner"),
        Effect::Fireworks => tr("Fireworks"),
        Effect::Digits => tr("Digital rain"),
        Effect::Radar => tr("Radar"),
        Effect::Marching => tr("Marching lights"),
        Effect::Balls => tr("Bouncing balls"),
        Effect::Music => tr("With the music"),
        Effect::Spectrum => tr("Equaliser"),
        Effect::Shock => tr("On the beat"),
        Effect::Album => tr("Album cover"),
        Effect::Level => tr("Level meter"),
        Effect::Dance => tr("Dance floor"),
        Effect::Load => tr("Processor load"),
        Effect::Heartbeat => tr("Heartbeat"),
        Effect::Screen => tr("Like the screen"),
        Effect::Typing => tr("With every key"),
        Effect::Daylight => tr("Daylight"),
        Effect::Weather => tr("Weather"),
        Effect::Clock => tr("Clock"),
    }
}
/// What is worth knowing about an effect.
fn about_effect(st: &State, e: Effect) -> &'static str {
    match e {
        Effect::Music => tr("While something is playing"),
        Effect::Spectrum => tr("Low notes on one side, high ones on the other, while something is playing."),
        Effect::Shock => tr("Every beat sends a ring of light from the middle to both ends."),
        Effect::Album => tr("The colours of the album cover flow by while something is playing."),
        Effect::Level => tr("The louder the music, the longer the bar."),
        Effect::Dance => tr("Every beat gives the tiles new colours."),
        Effect::Load => tr("Green at rest, red when it is busy"),
        Effect::Heartbeat => tr("The busier the processor, the faster it beats."),
        Effect::Screen => tr("Looks at the screen ten times a second"),
        Effect::Typing => tr("Every key press sends out a ring, and fast typing makes it glow. The lights only learn the moment, never which key it was."),
        Effect::Daylight => tr("The sky from dawn to night, with the sun where it stands right now."),
        Effect::Weather if st.cfg.weather.town.is_none() => tr("Choose a town for the weather first. Until then the sun shines."),
        Effect::Weather => tr("Sun, clouds, rain, snow or a thunderstorm, as it is outside right now."),
        Effect::Clock => tr("The first colour is the hour, the second one the minute. From one end to the other is once round the dial."),
        _ => "",
    }
}
/// The names of `light::SCENES`.
pub fn scene_names() -> [&'static str; light::SCENES.len()] {
    [
        tr("Like the desktop"),
        tr("Calm breath"),
        tr("Ocean"),
        tr("Sunset"),
        tr("Forest"),
        tr("Fireplace"),
        tr("Night sky"),
        tr("Neon"),
        tr("Rainbow"),
        tr("White"),
        tr("Polar night"),
        tr("Big city"),
        tr("Candy"),
        tr("Concert"),
        tr("Candlelight"),
        tr("Theatre"),
        tr("Winter"),
        tr("Old computer"),
    ]
}
/// What a light does compared to the others.
pub fn light_ways() -> [&'static str; 3] {
    [tr("Like the others"), tr("A look of its own"), tr("Left alone")]
}
pub fn light_way(c: &Config, id: &str) -> usize {
    if c.lights.alone.iter().any(|x| x == id) {
        2
    } else {
        c.lights.own.contains_key(id) as usize
    }
}
fn light_name(d: &Device) -> (String, &'static str) {
    let kind = match d.kind {
        Light::Board => tr("Motherboard"),
        Light::Header(_) => tr("Fans, strips and lights of the case"),
        Light::Card => tr("Graphics card"),
        Light::Memory => tr("Memory"),
        Light::Cooler => tr("Cooler"),
        Light::Strip => tr("Light strip"),
        Light::Keyboard => tr("Keyboard"),
        Light::Mouse => tr("Mouse"),
        Light::Headset => tr("Headset"),
        Light::Case => tr("Case"),
        Light::Other => tr("Accessory"),
    };
    match d.kind {
        Light::Header(n) => (tr("Strip header {}").replace("{}", &n.to_string()), kind),
        _ => (d.name.clone(), kind),
    }
}

fn lights(l: &mut List) {
    let st = l.ui.st;
    let c = &st.cfg.lights;
    l.toggle(tr("Lights in step with the desktop"), tr("Motherboard, graphics card, memory, case, mouse and keyboard"), c.on, |c| c.lights.on ^= true);
    if !c.on {
        l.note(tr("While this is off, nothing touches your lights. Switched on, it takes over from the programs that came with them. Nothing is stored in the hardware."));
        return;
    }
    light_look(l, None);
    let all = &st.lights.devices;
    if all.len() > 1 {
        l.toggle(tr("One picture across all devices"), tr("It goes from the case to the keyboard and the mouse"), c.flow, |c| c.lights.flow ^= true);
    }
    l.section(tr("Devices"));
    let ways = light_ways();
    let widest = ways.iter().map(|w| l.ui.p.measure(w, 13.0, 600)).fold(0.0, f32::max);
    for d in all {
        let (name, kind) = light_name(d);
        l.select(&name, kind, ways[light_way(&st.cfg, &d.id)], widest, Menu::Light(d.id.clone()));
    }
    l.button(if all.is_empty() { tr("No lights were found yet") } else { tr("Something is missing?") }, "", tr("Search again"), Act::FindLights);
    for d in all {
        if let Light::Header(n) = d.kind {
            let k = (n as usize - 1).min(1);
            l.steps(
                &tr("Lamps on header {}").replace("{}", &n.to_string()),
                &c.strips[k].to_string(),
                [-6, 6].map(|by: isize| Act::Set(Rc::new(move |c| c.lights.strips[k] = c.lights.strips[k].saturating_add_signed(by).max(6)))),
            );
        }
    }
    // Windows lets nobody but a driver reach the memory.
    if c.openrgb && !all.iter().any(|d| d.kind == Light::Memory) {
        l.section(tr("Memory"));
        if !st.lights.pawnio {
            l.button(tr("Get PawnIO"), tr("First this: the signed driver that reaches the memory"), tr("Open website"), Act::Url("https://pawnio.eu".into()));
        }
        if !st.lights.openrgb {
            l.button(tr("Get OpenRGB"), tr("Free. Choose “Install System Service” while it installs"), tr("Open website"), Act::Url("https://openrgb.org/releases.html".into()));
        } else if st.lights.pawnio {
            l.note(tr("OpenRGB runs, but it finds no memory with lights. It has to be installed as a system service."));
        }
    }
    for d in all.iter().filter(|d| light_way(&st.cfg, &d.id) == 1) {
        light_look(l, Some(d));
    }
    l.section(tr("In step with you"));
    l.toggle(tr("Dark when you are away"), tr("While the computer is locked or its screen is off"), c.dark_away, |c| c.lights.dark_away ^= true);
    l.toggle(tr("Dark in quiet hours"), tr("The hours are under Notifications"), c.dark_quiet, |c| c.lights.dark_quiet ^= true);
    l.toggle(tr("Flash for a notification"), "", c.flash, |c| c.lights.flash ^= true);
    l.section(tr("Other programs"));
    l.toggle("Razer", tr("Directly over USB, or through Synapse while it runs"), c.razer, |c| c.lights.razer ^= true);
    l.toggle("OpenRGB", if st.lights.openrgb { tr("Connected") } else { tr("Not running. It reaches memory, coolers and hundreds of devices") }, c.openrgb, |c| c.lights.openrgb ^= true);
    l.button(tr("Dynamic Lighting"), tr("What Windows itself does with lights"), tr("Open settings"), Act::Url("ms-settings:personalization-lighting".into()));
    l.note(tr("If a light does not follow or flickers, the program of its maker still has it too. Switch the lighting off there."));
}
/// The effects of one family, each with a few lamps that show what it does.
fn effects(l: &mut List, id: &Option<String>, c: &Lamps, family: Family) {
    const HIGH: f32 = 58.0;
    const GAP: f32 = 6.0;
    let st = l.ui.st;
    for row in family.effects().chunks(3) {
        let line = l.a.cut_top(HIGH + GAP);
        if l.dry {
            continue;
        }
        for (e, cell) in row.iter().zip(rect(line.x, line.y, line.w, HIGH).columns(3, GAP)) {
            let (e, on) = (*e, *e == c.effect);
            l.ui.p.fill(cell, ROW_RADIUS, if on { l.ui.c.raised } else { l.ui.c.card });
            if on {
                l.ui.p.stroke(cell, ROW_RADIUS, 1.6, l.ui.c.accent);
            }
            let mut q = cell.inset(12.0, 9.0);
            // As bright as it can be, so that one sees something.
            let look = Lamps { brightness: 100, ..Lamps::clone(c).with(e) }.look(st.pal.accent);
            l.ui.lamps(q.cut_top(16.0), 16, 4.0, look);
            let name = effect_name(e);
            l.ui.center(name, q, 12.5, if on { 600 } else { 400 }, l.ui.c.text);
            let to = id.clone();
            let s = l.ui.spot(cell, name, ROW_RADIUS, Act::Set(Rc::new(move |c| c.lights.of(to.as_deref()).turn_to(e))));
            s.role = Role::Radio(on);
            s.detail = tr("Effect").into();
        }
    }
    l.a.cut_top(2.0);
}
/// How all of them look, or one that has a look of its own.
fn light_look(l: &mut List, d: Option<&Device>) {
    let st = l.ui.st;
    let id = d.map(|d| d.id.clone());
    let c = match &id {
        Some(id) => st.cfg.lights.own.get(id),
        None => Some(&st.cfg.lights.all),
    };
    let Some(c) = c else { return };
    let look = c.look(st.pal.accent);
    l.section(&d.map_or(tr("All lights").to_string(), |d| light_name(d).0));
    // How it looks at a moment.
    let r = l.a.cut_top(46.0).inset(0.0, 3.0);
    if !l.dry {
        l.ui.p.fill(r, ROW_RADIUS, l.ui.c.card);
        l.ui.lamps(r.inset(ROW_PAD, 0.0), 32, 6.5, look);
    }
    let names = scene_names();
    let widest = |l: &List, v: &[&str]| v.iter().map(|w| l.ui.p.measure(w, 13.0, 600)).fold(0.0, f32::max);
    let w = widest(l, &names);
    l.select(tr("Ready-made"), "", light::SCENES.iter().position(|s| c.is(s)).map_or(tr("Your own"), |n| names[n]), w, Menu::Scene(id.clone()));
    let family = st.effects.as_ref().filter(|e| e.0 == id).map_or(c.effect.family(), |e| e.1);
    let r = l.a.cut_top(44.0).inset(0.0, 4.0);
    if !l.dry {
        let from = l.ui.out.spots.len();
        l.ui.segments(r, &Family::ALL.map(|f| (family_name(f).to_string(), f == family, Act::Effects(id.clone(), f))));
        l.ui.out.spots[from..].iter_mut().for_each(|s| s.detail = tr("Effect").into());
    }
    effects(l, &id, c, family);
    let about = about_effect(st, c.effect);
    if !about.is_empty() && family == c.effect.family() {
        l.note(about);
    }
    let accent = |rgb: light::Rgb| Color { r: rgb[0] as f32 / 255.0, g: rgb[1] as f32 / 255.0, b: rgb[2] as f32 / 255.0, a: 1.0 };
    let ready = ["#ffffff", "#ff0000", "#ff6a00", "#ffc800", "#00ff3c", "#00ffc8", "#0040ff", "#8c00ff", "#ff0078"].map(|h| (h, "", Color::parse(h).unwrap_or(st.accent), h));
    for n in 0..c.effect.colours() {
        // What it would be if nobody had chosen anything.
        let auto = |own: Lamps| own.look(st.pal.accent);
        let suits = c.effect.natural().is_some();
        let (title, sub, cur, auto) = if n == 0 {
            (tr("Colour"), if suits { tr("Automatic is what suits the effect") } else { tr("Automatic follows the accent") }, &c.first, auto(Lamps { first: String::new(), ..c.clone() }).first)
        } else {
            let sub = if suits && c.first.is_empty() { tr("Automatic is what suits the effect") } else { tr("Automatic goes with the first") };
            (tr("Second colour"), sub, &c.second, auto(Lamps { second: String::new(), ..c.clone() }).second)
        };
        let mut v = vec![("", "A", accent(auto), tr("Automatic"))];
        v.extend(ready);
        let to = id.clone();
        swatches(l, title, sub, cur, &v, move |c, v| {
            let l = c.lights.of(to.as_deref());
            *(if n == 0 { &mut l.first } else { &mut l.second }) = v;
        });
        if d.is_none() {
            l.field(if n == 0 { tr("Your own colour") } else { tr("Your own second colour") }, "", if n == 0 { Field::Lamp } else { Field::Lamp2 }, "#00c8ff");
        }
    }
    if c.effect.has_speed() {
        let to = id.clone();
        l.steps(
            tr("Speed"),
            &c.speed.to_string(),
            [-1i8, 1].map(|by| {
                let to = to.clone();
                Act::Set(Rc::new(move |c| {
                    let l = c.lights.of(to.as_deref());
                    l.speed = l.speed.saturating_add_signed(by);
                }))
            }),
        );
    }
    if let Some(q) = l.row(tr("Brightness"), "", 230.0) {
        l.ui.slider(rect(q.right() - 220.0, q.cy() - 15.0, 220.0, 30.0), c.brightness as f32 / 100.0, None, tr("Brightness"), Slide::Lights(id.clone()));
    }
    if c.effect.has_direction() {
        let to = id.clone();
        l.switch(tr("The other way round"), "", c.reverse, Act::Set(Rc::new(move |c| c.lights.of(to.as_deref()).reverse ^= true)));
    }
}

fn short_url(u: &str) -> String {
    let host = u.split("//").nth(1).unwrap_or(u).split('/').next().unwrap_or(u);
    format!("{host}/…")
}

//! Right-click menus.
use crate::search;
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_core::i18n::tr;
use smooth_core::rect;
use smooth_core::removal::{self, Remove};
use smooth_core::stash::StashKind;

struct Item {
    glyph: char,
    label: String,
    act: Act,
    bad: bool,
}
const ROW: f32 = 34.0;
const GAP: f32 = 9.0;
/// Marks a line that only says something.
const QUESTION: char = ' ';
/// Leaves the place of the icon empty.
const NONE: char = '\0';

/// Names what the uninstaller belongs to, which may be more than the app that was clicked.
pub fn question(st: &State, id: &str) -> String {
    let name = match st.app(id).map(|a| &a.remove) {
        Some(Remove::Entry(e)) => removal::title(&st.app_name(id), e),
        _ => st.app_name(id),
    };
    tr("Uninstall {}?").replace("{}", &name)
}
/// What can be done with one window.
fn window(h: isize, minimized: bool) -> Vec<Option<Item>> {
    use smooth_platform::wins;
    let i = |glyph, label: &str, act| Some(Item { glyph, label: label.into(), act, bad: false });
    let zoomed = wins::zoomed(h);
    vec![
        if minimized { i(g::WINDOW, tr("Open"), Act::Window(h)) } else { i(g::DOWN, tr("Minimise"), Act::Minimize(h)) },
        i(if zoomed { g::BACK } else { g::UP }, if zoomed && !minimized { tr("Restore") } else { tr("Maximise") }, Act::Zoom(h)),
        i(if wins::topmost(h) { g::CHECK } else { NONE }, tr("Keep on top"), Act::OnTop(h)),
        i(g::APPS, tr("Snap"), Act::Open(What::Menu(Menu::Snap(h)))),
        i(g::HIDE, tr("Opacity"), Act::Open(What::Menu(Menu::Opacity(h)))),
        i(g::DOWN, tr("Minimise the others"), Act::MinimizeOthers(h)),
    ]
}
fn items(st: &State, monitor: isize, m: &Menu) -> Vec<Option<Item>> {
    let i = |glyph, label: &str, act| Some(Item { glyph, label: label.into(), act, bad: false });
    let bad = |glyph, label: &str, act| Some(Item { glyph, label: label.into(), act, bad: true });
    match m {
        Menu::App(id) => {
            let t = st.tasks.iter().find(|t| t.id == *id);
            let windows = st.windows_on(id, monitor).len();
            let open = windows > 0;
            let game = id.starts_with("steam:");
            let mut v = vec![];
            for task in [false, true] {
                v.extend(st.jumps.iter().filter(|j| j.task == task).map(|j| i(if task { g::BOLT } else { g::FILE }, &j.title, Act::Run(j.path.clone(), j.args.clone()))));
                if v.last().is_some_and(|l: &Option<Item>| l.is_some()) {
                    v.push(None);
                }
            }
            if open && !game {
                v.push(i(g::ADD, tr("New window"), Act::NewWindow(id.clone())));
            } else if !open {
                v.push(i(g::WINDOW, tr("Open"), Act::Launch(id.clone())));
            }
            if !game {
                v.push(i(g::SHIELD, tr("Run as administrator"), Act::Admin(id.clone())));
            }
            v.extend(search::place(st, id).map(|(glyph, label, act)| i(glyph, label, act)));
            if windows > 1 {
                // The way to them without a mouse to hover with.
                v.push(i(g::APPS, tr("All windows"), Act::Windows(id.clone())));
            }
            v.push(None);
            v.push(if t.is_some_and(|t| t.pinned) { i(g::UNPIN, tr("Unpin from the bar"), Act::Unpin(id.clone())) } else { i(g::PIN, tr("Pin to the bar"), Act::Pin(id.clone())) });
            v.push(if st.cfg.bar.icons.contains_key(id) { i(g::RESTART, tr("Original icon"), Act::ResetIcon(id.clone())) } else { i(g::PICTURE, tr("Change icon…"), Act::ChooseIcon(id.clone())) });
            v.push(i(g::HIDE, tr("Hide from the bar"), Act::HideApp(id.clone())));
            if !game {
                v.push(i(g::WINDOW, tr("Its windows always…"), Act::Open(What::Menu(Menu::Rule(id.clone())))));
            }
            // With one window, what its title bar offers is right here.
            if let [w] = st.windows_on(id, monitor)[..] {
                v.push(None);
                v.extend(window(w.hwnd, w.minimized));
            }
            if open {
                v.push(None);
                v.push(i(g::CLOSE, if windows > 1 { tr("Close all windows") } else { tr("Close") }, Act::CloseApp(id.clone())));
                // Explorer is also the desktop.
                if !id.eq_ignore_ascii_case(smooth_core::tasks::EXPLORER) {
                    v.push(bad(g::STOP, tr("End task"), Act::EndTask(id.clone())));
                }
            }
            v
        }
        Menu::StartApp(id) => {
            let [run, pins, gone] = search::with_app(st, id);
            let mut v = vec![i(g::WINDOW, tr("Open"), Act::Launch(id.clone()))];
            v.extend(run.into_iter().map(|(glyph, label, act)| i(glyph, label, act)));
            v.push(None);
            v.extend(pins.into_iter().map(|(glyph, label, act)| i(glyph, label, act)));
            if !gone.is_empty() {
                v.push(None);
                v.extend(gone.into_iter().map(|(glyph, label, act)| bad(glyph, label, act)));
            }
            v
        }
        Menu::Uninstall(id) => {
            // The question comes first, right under the pointer, so a second click hits nothing.
            let first = Item { glyph: QUESTION, label: question(st, id), act: Act::None, bad: false };
            vec![Some(first), None, bad(g::DELETE, tr("Uninstall"), Act::Uninstall(id.clone())), i(g::CLOSE, tr("Cancel"), Act::None)]
        }
        Menu::File(path) => {
            let mut v = vec![i(g::WINDOW, tr("Open"), Act::Url(path.clone()))];
            v.extend(
                search::with_file(path)
                    .into_iter()
                    .filter(|x| !matches!(x.2, Act::Open(What::Menu(_))))
                    .map(|(glyph, label, act)| Some(Item { glyph, label: label.into(), act, bad: glyph == g::DELETE })),
            );
            v.insert(v.len() - 1, None);
            v
        }
        Menu::Window(h) => {
            let Some(w) = st.wins.iter().find(|w| w.hwnd == *h) else { return vec![] };
            let mut v = window(*h, w.minimized);
            if smooth_platform::wins::screens() > 1 {
                v.push(i(g::SCREEN, tr("Move to next screen"), Act::NextScreen(*h)));
            }
            v.push(None);
            v.push(i(g::COPY, tr("Copy the title"), Act::Copy(w.title.clone())));
            if w.exe.contains(":\\") {
                v.push(i(g::FOLDER, tr("Show in folder"), Act::Reveal(w.exe.clone())));
            }
            v.push(None);
            v.push(i(g::CLOSE, tr("Close"), Act::CloseWindow(*h)));
            if !smooth_platform::wins::is_shell(w.pid) {
                v.push(bad(g::STOP, tr("End task"), Act::EndProcess(w.pid)));
            }
            v
        }
        Menu::Desk(gadget) => {
            // Take this one away, or put any of the others next to it.
            let mut v = vec![i(g::CLOSE, tr("Remove from desktop"), Act::Gadget(*gadget)), None];
            let shown = |x: &smooth_core::config::Gadget| st.cfg.desk.widgets.iter().any(|p| p.gadget == *x);
            v.extend(smooth_core::config::Gadget::ALL.iter().filter(|x| *x != gadget).map(|x| i(if shown(x) { g::CHECK } else { NONE }, super::desk::name(*x), Act::Gadget(*x))));
            if smooth_platform::wins::screens() > 1 {
                v.extend([None, i(g::RIGHT, tr("Move to next screen"), Act::GadgetScreen(*gadget))]);
            }
            v.extend([None, i(g::SCREEN, tr("Desktop widgets"), Act::Open(What::Settings(Page::Desktop)))]);
            v
        }
        Menu::When(n) => {
            use smooth_core::config::When;
            let now = st.cfg.bar.profiles.get(*n).map(|p| p.when);
            let n = *n;
            When::ALL
                .iter()
                .map(|w| {
                    let w = *w;
                    let set = Act::Set(std::rc::Rc::new(move |c: &mut smooth_core::config::Config| {
                        if let Some(p) = c.bar.profiles.get_mut(n) {
                            p.when = w;
                        }
                    }));
                    i(if now == Some(w) { g::CHECK } else { NONE }, super::settings::when_name(w), set)
                })
                .collect()
        }
        Menu::Effect(d) => smooth_core::light::Effect::ALL
            .iter()
            .map(|x| {
                let (x, d) = (*x, d.clone());
                let now = match &d {
                    Some(d) => st.cfg.lights.own.get(d).map(|l| l.effect),
                    None => Some(st.cfg.lights.all.effect),
                };
                i(if now == Some(x) { g::CHECK } else { NONE }, super::settings::effect_name(x), Act::Set(std::rc::Rc::new(move |c| c.lights.of(d.as_deref()).effect = x)))
            })
            .collect(),
        Menu::Scene(d) => {
            let now = match d {
                Some(d) => st.cfg.lights.own.get(d),
                None => Some(&st.cfg.lights.all),
            };
            let all = smooth_core::light::SCENES.iter().zip(super::settings::scene_names());
            all.map(|(s, name)| {
                let d = d.clone();
                i(if now.is_some_and(|l| l.is(s)) { g::CHECK } else { NONE }, name, Act::Set(std::rc::Rc::new(move |c| c.lights.of(d.as_deref()).take(s))))
            })
            .collect()
        }
        Menu::Light(id) => {
            let now = super::settings::light_way(&st.cfg, id);
            let ways = super::settings::light_ways().into_iter().enumerate();
            ways.map(|(n, name)| {
                let id = id.clone();
                let set = Act::Set(std::rc::Rc::new(move |c| {
                    let l = &mut c.lights;
                    l.alone.retain(|x| *x != id);
                    match n {
                        // It starts with what it does now.
                        1 => _ = l.own.entry(id.clone()).or_insert_with(|| l.all.clone()),
                        2 => l.alone.push(id.clone()),
                        _ => _ = l.own.remove(&id),
                    }
                }));
                i(if now == n { g::CHECK } else { NONE }, name, set)
            })
            .collect()
        }
        Menu::Corner(k) => {
            use smooth_core::config::Corner;
            let k = (*k).min(3);
            let now = st.cfg.general.corners[k];
            Corner::ALL
                .iter()
                .map(|x| {
                    let x = *x;
                    i(if now == x { g::CHECK } else { NONE }, super::settings::corner_name(x), Act::Set(std::rc::Rc::new(move |c: &mut smooth_core::config::Config| c.general.corners[k] = x)))
                })
                .collect()
        }
        Menu::Profiles => {
            let mut v: Vec<_> = st.cfg.bar.profiles.iter().enumerate().map(|(n, p)| i(if p.order == st.cfg.bar.order { g::CHECK } else { NONE }, &p.name, Act::Profile(n))).collect();
            if !v.is_empty() {
                v.push(None);
            }
            v.push(i(g::ADD, tr("Save this bar…"), Act::Open(What::Settings(Page::Bar))));
            v
        }
        Menu::Spaces => {
            let mut v: Vec<_> = st.spaces.iter().enumerate().map(|(n, s)| i(g::WINDOW, &s.name, deed(move |a| a.open_space(n, false)))).collect();
            if !v.is_empty() {
                v.push(None);
            }
            v.push(i(g::ADD, tr("Workspaces…"), Act::Open(What::Settings(Page::Spaces))));
            v
        }
        Menu::Space(n) => {
            let n = *n;
            let Some(s) = st.spaces.get(n) else { return vec![] };
            let name = s.name.clone();
            let mut v = vec![
                i(g::WINDOW, tr("Open"), deed(move |a| a.open_space(n, false))),
                i(g::DOWN, tr("Open and minimise the others"), deed(move |a| a.open_space(n, true))),
                None,
                i(g::REFRESH, tr("Remember what is open now"), deed(move |a| a.save_space(&name))),
            ];
            v.extend(s.links.iter().enumerate().map(|(k, l)| i(g::CLOSE, l, deed(move |a| a.change_space(n, |s| _ = s[n].links.remove(k))))));
            v.push(None);
            v.push(bad(g::DELETE, tr("Remove"), deed(move |a| a.change_space(n, |s| _ = s.remove(n)))));
            v
        }
        Menu::ClearTemp => {
            let much = st.room.as_ref().map_or(0, |r| r.temp.1);
            let first = Item { glyph: QUESTION, label: tr("Delete {} of old temporary files?").replace("{}", &bytes(much)), act: Act::None, bad: false };
            vec![Some(first), None, bad(g::DELETE, tr("Delete"), deed(|a| a.clear_temp())), i(g::CLOSE, tr("Cancel"), Act::None)]
        }
        Menu::Output(exe) => {
            let now = st.sound.sessions.iter().find(|s| s.exe == *exe).map_or("", |s| s.device.as_str());
            let line = |id: &str, label: &str| {
                let (exe, id) = (exe.clone(), id.to_string());
                let act = deed(move |a| {
                    let _ = a.to.audio.send(smooth_platform::audio::Cmd::Route(exe.clone(), id.clone()));
                });
                (label.to_string(), act)
            };
            let mut v = vec![(now.is_empty(), line("", tr("Same as the others"))), (false, (String::new(), Act::None))];
            v.extend(st.sound.devices.iter().map(|d| (d.id.eq_ignore_ascii_case(now), line(&d.id, &d.name))));
            v.into_iter().map(|(on, (label, act))| if label.is_empty() { None } else { i(if on { g::CHECK } else { NONE }, &label, act) }).collect()
        }
        Menu::Tidy(id) => {
            use smooth_core::tidy::Tidy;
            let Some(StashKind::Text(t)) = st.stash.get(*id).map(|i| &i.kind) else { return vec![] };
            let name = |t: Tidy| match t {
                Tidy::Upper => tr("CAPITALS"),
                Tidy::Lower => tr("small letters"),
                Tidy::Title => tr("Every Word Like This"),
                Tidy::Sentence => tr("Like a sentence"),
                Tidy::Line => tr("In one line"),
                Tidy::Json => tr("Tidy JSON"),
                Tidy::Link => tr("Link without tracking"),
            };
            // Someone may have copied a book.
            let ways = Tidy::ALL.into_iter().rev().filter(|w| t.len() < 200_000 && w.of(t).is_some());
            let mut v: Vec<_> = ways
                .map(|w| {
                    let t = t.clone();
                    i(g::PASTE, name(w), deed(move |a| a.paste_kind(StashKind::Text(w.of(&t).unwrap_or_default()))))
                })
                .collect();
            if v.is_empty() {
                v.push(i(NONE, tr("Nothing to change"), Act::None));
            }
            v
        }
        Menu::Rule(app) => {
            use smooth_core::spaces::Rule;
            let now = st.cfg.spaces.rules.iter().find(|r| r.app == *app).cloned().unwrap_or_default();
            let line = |label: &str, on: bool, f: Box<dyn Fn(&mut Rule)>| {
                let app = app.clone();
                i(if on { g::CHECK } else { NONE }, label, deed(move |a| a.rule(&app, |r| f(r))))
            };
            let mut v = vec![line(tr("Stay on top"), now.top, Box::new(|r| r.top ^= true)), line(tr("Open maximised"), now.large, Box::new(|r| (r.large, r.zone) = (!r.large, String::new())))];
            let screens = smooth_platform::wins::screens();
            if screens > 1 {
                v.push(None);
                v.extend((1..=screens).map(|n| line(&tr("Open on screen {}").replace("{}", &n.to_string()), now.screen == n, Box::new(move |r| r.screen = if r.screen == n { 0 } else { n }))));
            }
            let zones = st.cfg.spaces.zones();
            if !zones.is_empty() {
                v.push(None);
                v.extend(zones.into_iter().map(|z| {
                    let on = now.zone.eq_ignore_ascii_case(&z.name);
                    line(&tr("Open in zone {}").replace("{}", &z.name), on, Box::new(move |r| (r.zone, r.large) = (if on { String::new() } else { z.name.clone() }, false)))
                }));
            }
            v
        }
        Menu::Snap(h) => {
            use smooth_core::layout::Snap::*;
            let to = |label: &str, s| i(NONE, label, Act::Snap(*h, s));
            let zones = st.cfg.spaces.zones();
            let mut v: Vec<Option<Item>> = zones
                .iter()
                .map(|z| {
                    let (h, name) = (*h, z.name.clone());
                    i(g::APPS, &z.name, deed(move |a| a.place_in_zone(h, &name)))
                })
                .collect();
            if !v.is_empty() {
                v.push(None);
            }
            v.extend([
                to(tr("Left half"), Left),
                to(tr("Right half"), Right),
                None,
                to(tr("Top left"), TopLeft),
                to(tr("Top right"), TopRight),
                to(tr("Bottom left"), BottomLeft),
                to(tr("Bottom right"), BottomRight),
                None,
                to(tr("Left third"), ThirdLeft),
                to(tr("Middle third"), ThirdMiddle),
                to(tr("Right third"), ThirdRight),
                to(tr("Left two thirds"), TwoThirdsLeft),
                to(tr("Right two thirds"), TwoThirdsRight),
                None,
                to(tr("Centre"), Centre),
            ]);
            v
        }
        Menu::Opacity(h) => {
            let now = smooth_platform::wins::opacity(*h);
            // The nearest of the choices is the one that is on.
            let choices = [100u8, 90, 80, 65, 50, 35];
            let on = choices.iter().copied().min_by_key(|c| c.abs_diff(now));
            choices.iter().map(|p| i(if Some(*p) == on { g::CHECK } else { NONE }, &smooth_core::i18n::percent(*p), Act::Opacity(*h, *p))).collect()
        }
        Menu::Process(path) => {
            let mut v = vec![
                i(g::FOLDER, tr("Show in folder"), Act::Reveal(path.clone())),
                i(g::COPY, tr("Copy the path"), Act::Copy(path.clone())),
                i(g::SPEED, tr("Task Manager"), Act::Url("taskmgr.exe".into())),
            ];
            // Explorer is also the desktop, and ending ourselves is what Quit is for.
            let own = std::env::current_exe().is_ok_and(|e| e.to_string_lossy().eq_ignore_ascii_case(path));
            if !own && !smooth_platform::util::file_stem(path).eq_ignore_ascii_case("explorer") {
                v.push(None);
                v.push(bad(g::STOP, tr("End task"), Act::EndExe(path.clone())));
            }
            v
        }
        Menu::Bar => {
            let mut v = vec![];
            if st.update.newer().is_some() {
                v = vec![i(g::DOWNLOAD, tr("Update Smooth"), Act::Open(What::Update)), None];
            }
            v.extend([
                i(g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::General))),
                i(g::APPS, tr("What is on the bar"), Act::Open(What::Settings(Page::Bar))),
                i(g::KEYBOARD, tr("Shortcuts"), Act::Open(What::Settings(Page::Keys))),
                i(g::SCREEN, tr("Desktop widgets"), Act::Open(What::Settings(Page::Desktop))),
                i(g::PIN, tr("Profiles"), Act::Open(What::Menu(Menu::Profiles))),
                None,
                i(g::SCREEN, tr("Show desktop"), Act::ShowDesktop),
                i(g::APPS, tr("Workspaces"), Act::Open(What::Menu(Menu::Spaces))),
                i(g::WINDOW, tr("Remember window layout"), Act::SaveLayout),
                i(g::REFRESH, tr("Restore window layout"), Act::RestoreLayout),
                i(g::CAMERA, tr("Screenshot"), Act::Url("ms-screenclip:".into())),
                i(g::VIDEO, tr("Capture"), Act::Open(What::Capture)),
                i(g::PICKER, tr("Colour picker"), Act::ColorPicker),
                i(g::EDIT, tr("Draw on the screen"), Act::Board(true)),
                None,
                i(g::SPEED, tr("Task Manager"), Act::Url("taskmgr.exe".into())),
                i(g::CODE, "Terminal", Act::Url("wt.exe".into())),
                i(g::LINK, tr("Connections"), Act::Reach(String::new())),
                i(g::WINDOW, tr("Run…"), Act::RunDialog),
                i(g::SETTINGS, tr("Windows settings"), Act::Url("ms-settings:".into())),
                i(g::RESTART, tr("Restart Explorer"), Act::RestartExplorer),
                None,
                i(g::POWER, tr("Power"), Act::Open(What::Menu(Menu::Power))),
                i(g::CLOSE, tr("Quit"), Act::Quit),
            ]);
            v
        }
        Menu::Language => {
            let now = st.cfg.general.language.as_str();
            let line = |code: &str, label: &str| {
                let chosen = code.to_string();
                let act = Act::Set(std::rc::Rc::new(move |c: &mut smooth_core::config::Config| c.general.language = chosen.clone()));
                i(if now == code { g::CHECK } else { NONE }, label, act)
            };
            let mut v = vec![line(smooth_core::i18n::AUTO, tr("Auto"))];
            v.extend(smooth_core::i18n::locales().iter().map(|l| line(l.code, l.name())));
            v
        }
        Menu::Power => vec![
            i(g::LOCK, tr("Lock"), Act::Session(Session::Lock)),
            i(g::MOON, tr("Sleep"), Act::Session(Session::Sleep)),
            i(g::SIGN_OUT, tr("Sign out"), Act::Session(Session::SignOut)),
            None,
            i(g::RESTART, tr("Restart"), Act::Session(Session::Restart)),
            i(g::POWER, tr("Shut down"), Act::Session(Session::ShutDown)),
        ],
        Menu::Tray(pid, key) => {
            let (glyph, label) = if st.cfg.bar.tray_pins.contains(key) { (g::UNPIN, tr("Unpin from the bar")) } else { (g::PIN, tr("Pin to the bar")) };
            let mut rows = vec![i(glyph, label, super::quick::toggle_pin(key.clone()))];
            if let Some(pid) = pid {
                rows.push(bad(g::STOP, tr("End task"), Act::EndProcess(*pid)));
            }
            rows
        }
        Menu::Stash(id) => {
            let Some(x) = st.stash.items.iter().find(|i| i.id == *id) else { return vec![] };
            let mut v = vec![
                i(g::PASTE, tr("Paste"), Act::Paste(*id)),
                i(g::COPY, tr("Copy"), Act::StashCopy(*id)),
                {
                    let id = *id;
                    i(
                        g::ADD,
                        if st.marks.contains(&id) { tr("Leave out again") } else { tr("Paste together with others") },
                        deed(move |a| {
                            a.close_menu();
                            a.mark_clip(id)
                        }),
                    )
                },
                i(if x.pinned { g::UNPIN } else { g::PIN }, if x.pinned { tr("Unpin") } else { tr("Keep") }, Act::StashPin(*id)),
                None,
            ];
            v.push(i(g::PHONE, tr("Send to the phone"), {
                let id = *id;
                deed(move |a| a.offer_clip(id))
            }));
            if let (StashKind::Text(t), true) = (&x.kind, st.cfg.words.on) {
                let t = t.clone();
                v.insert(2, i(g::EDIT, tr("Change with Claude…"), deed(move |a| a.change_text(t.clone(), a.before()))));
            }
            if matches!(x.kind, StashKind::Text(_)) {
                v.insert(2, i(g::TEXT, tr("Paste changed…"), Act::Open(What::Menu(Menu::Tidy(*id)))));
            }
            match &x.kind {
                StashKind::Files(f) => {
                    if let Some(f) = f.first() {
                        v.push(i(g::WINDOW, tr("Open"), Act::Url(f.clone())));
                        v.push(i(g::FOLDER, tr("Show in folder"), Act::Reveal(f.clone())));
                    }
                }
                StashKind::Text(_) if x.link().is_some() => v.extend(x.link().map(|l| i(g::GLOBE, tr("Open link"), Act::Url(l.into())))),
                StashKind::Image(p) => {
                    v.extend([i(g::WINDOW, tr("Open"), Act::Url(p.clone())), i(g::EDIT, tr("Draw on it"), Act::Edit(p.clone())), i(g::FOLDER, tr("Show in folder"), Act::Reveal(p.clone()))])
                }
                _ => {}
            }
            if v.last().is_some_and(|l| l.is_some()) {
                v.push(None);
            }
            v.push(bad(g::DELETE, tr("Delete"), Act::StashDelete(*id)));
            v
        }
    }
}

pub fn size(st: &State, sh: &Shared, ctx: Ctx, m: &Menu) -> (f32, f32) {
    let v = items(st, ctx.monitor, m);
    let w = v.iter().flatten().map(|i| sh.measure(&i.label, 13.0, if i.glyph == QUESTION { 600 } else { 400 }, None).0 - if i.glyph == QUESTION { 28.0 } else { 0.0 });
    let w = w.fold(120.0, f32::max).min(320.0);
    (w.ceil() + 68.0, v.iter().map(|i| if i.is_some() { ROW } else { GAP }).sum::<f32>() + 14.0)
}

pub fn draw(ui: &mut Ui, m: &Menu) {
    let c = ui.c;
    let mut a = ui.p.area().inset(7.0, 7.0);
    for i in items(ui.st, ui.ctx.monitor, m) {
        let Some(i) = i else {
            let r = a.cut_top(GAP);
            ui.p.fill(rect(r.x + 8.0, r.cy() - 0.5, r.w - 16.0, 1.0), 0.0, c.line);
            continue;
        };
        let r = a.cut_top(ROW);
        if i.glyph == QUESTION {
            ui.text(&i.label, r.inset(11.0, 0.0), 13.0, 600, c.text);
            continue;
        }
        ui.spot(r, &i.label, 11.0, i.act);
        let mut q = r.inset(11.0, 0.0);
        let col = if i.bad { c.bad } else { c.text };
        let place = q.cut_left(16.0);
        if i.glyph != NONE {
            ui.p.icon(i.glyph, place, 14.0, if i.bad { c.bad } else { c.dim });
        }
        q.cut_left(12.0);
        ui.text(&i.label, q, 13.0, 400, col);
    }
}

//! What typing in Start finds.
use crate::state::*;
use crate::ui::g;
use smooth_core::hosts::Way;
use smooth_core::i18n::tr;
use smooth_core::removal::Remove;
use smooth_core::{calc, quickadd, search};

/// Pages of Windows settings people look for, with words they might type.
const PAGES: &[(&str, &str, char)] = &[
    ("Display", "ms-settings:display", g::SCREEN),
    ("Sound", "ms-settings:sound", g::SPEAKER),
    ("Bluetooth and devices", "ms-settings:bluetooth", g::BLUETOOTH),
    ("Wi-Fi", "ms-settings:network-wifi", g::WIFI[4]),
    ("Network and internet", "ms-settings:network", g::NETWORK),
    ("Wallpaper", "ms-settings:personalization-background", g::PICTURE),
    ("Colours", "ms-settings:personalization-colors", g::BRUSH),
    ("Installed apps", "ms-settings:appsfeatures", g::APPS),
    ("Default apps", "ms-settings:defaultapps", g::APPS),
    ("Startup apps", "ms-settings:startupapps", g::APPS),
    ("Windows Update", "ms-settings:windowsupdate", g::RESTART),
    ("Power and sleep", "ms-settings:powersleep", g::POWER),
    ("Storage", "ms-settings:storagesense", g::DISK),
    ("Mouse", "ms-settings:mousetouchpad", g::SETTINGS),
    ("Keyboard", "ms-settings:easeofaccess-keyboard", g::KEYBOARD),
    ("Language and region", "ms-settings:regionlanguage", g::GLOBE),
    ("Date and time", "ms-settings:dateandtime", g::CLOCK),
    ("Printers and scanners", "ms-settings:printers", g::FILE),
    ("Accounts", "ms-settings:yourinfo", g::PERSON),
    ("Privacy and security", "ms-settings:privacy", g::SHIELD),
    ("Windows Security", "windowsdefender:", g::SHIELD),
    ("Night light", "ms-settings:nightlight", g::NIGHT),
    ("Taskbar", "ms-settings:taskbar", g::APPS),
    ("About this PC", "ms-settings:about", g::INFO),
];

fn hit(title: &str, sub: &str, icon: IconRef, kind: &'static str, act: Act, score: i32) -> Hit {
    Hit { title: title.into(), sub: sub.into(), icon, act, kind, more: vec![], score }
}

pub fn app_hit(st: &State, id: &str, score: i32) -> Hit {
    let key = st.cfg.bar.icons.get(id).cloned().unwrap_or(id.into());
    let game = id.starts_with("steam:");
    let mut h = hit(&st.app_name(id), "", IconRef::App(key), if game { tr("Game") } else { tr("App") }, Act::Launch(id.into()), score);
    h.more = with_app(st, id).concat();
    h
}
/// Where the program of an app is.
pub fn place(st: &State, id: &str) -> Option<(char, &'static str, Act)> {
    let a = st.app(id);
    let act = match a {
        // A pinned program goes by its path.
        None if id.contains(":\\") => Act::Reveal(id.into()),
        Some(a) if a.target.contains(":\\") => Act::Reveal(a.target.clone()),
        Some(a) if !a.place.is_empty() => Act::Url(a.place.clone()),
        _ => return None,
    };
    Some((g::FOLDER, tr("Open file location"), act))
}
/// What else can be done with an app: to run it, to have it at hand, to be rid of it.
pub fn with_app(st: &State, id: &str) -> [Vec<(char, &'static str, Act)>; 3] {
    let mut run = vec![];
    if !id.starts_with("steam:") {
        run.push((g::SHIELD, tr("Run as administrator"), Act::Admin(id.into())));
    }
    run.extend(place(st, id));
    if let Some((family, _)) = id.split_once('!') {
        run.push((g::SETTINGS, tr("App settings"), Act::Url(format!("ms-settings:appsfeatures-app?{family}"))));
    }
    let mut v = vec![];
    let start = crate::views::start::pinned(st).iter().any(|p| p == id);
    v.push(if start { (g::UNPIN, tr("Unpin from Start"), Act::StartPin(id.into(), false)) } else { (g::PIN, tr("Pin to Start"), Act::StartPin(id.into(), true)) });
    let bar = st.pins().iter().any(|p| p == id);
    v.push(if bar { (g::UNPIN, tr("Unpin from the bar"), Act::Unpin(id.into())) } else { (g::PIN, tr("Pin to the bar"), Act::Pin(id.into())) });
    let gone = match st.app(id).map_or(&Remove::No, |a| &a.remove) {
        Remove::No => vec![],
        // Steam asks by itself, and the list of Windows has a button of its own.
        Remove::Steam(_) => vec![(g::DELETE, tr("Uninstall…"), Act::Uninstall(id.into()))],
        Remove::List => vec![(g::DELETE, tr("Uninstall…"), Act::Url("ms-settings:appsfeatures".into()))],
        Remove::Package(_) | Remove::Entry(_) => vec![(g::DELETE, tr("Uninstall…"), Act::Open(What::Menu(Menu::Uninstall(id.into()))))],
    };
    [run, v, gone]
}
/// After something was pinned or unpinned, with the results still on the screen.
pub fn pins_changed(st: &mut State) {
    let more: Vec<_> = st.results.iter().map(|h| if let Act::Launch(id) = &h.act { Some(with_app(st, id).concat()) } else { None }).collect();
    for (h, more) in st.results.iter_mut().zip(more) {
        h.more = more.unwrap_or(std::mem::take(&mut h.more));
    }
}
/// What can be done with a file, the most likely first.
pub fn with_file(path: &str) -> Vec<(char, &'static str, Act)> {
    let p = path.to_string();
    let with = |f: fn(&mut crate::app::App, String)| {
        let p = p.clone();
        deed(move |a| f(a, p.clone()))
    };
    use crate::app::App;
    use smooth_platform::fileops::{self, Job};
    let mut v = vec![
        (g::SEARCH, tr("Preview"), Act::Open(What::Look(p.clone()))),
        (g::FOLDER, tr("Show in folder"), Act::Reveal(p.clone())),
        (g::COPY, tr("Copy"), with(App::copy_file)),
        (g::EDIT, tr("Rename"), with(App::begin_rename)),
        (g::APPS, tr("More…"), Act::Open(What::Menu(Menu::File(p.clone())))),
        (g::COPY, tr("Copy to…"), with(|a, p| a.carry_file(p, Job::CopyTo))),
        (g::RIGHT, tr("Move to…"), with(|a, p| a.carry_file(p, Job::MoveTo))),
        (g::DOWNLOAD, tr("Pack as ZIP"), with(App::zip_file)),
        (g::PASTE, tr("Copy the path"), Act::Copy(p.clone())),
        (g::PHONE, tr("Send to the phone"), with(|a, p| a.open_phone(smooth_platform::phone::Offer { files: vec![p], text: None }))),
        (g::DELETE, tr("Move to the Recycle Bin"), with(App::recycle_file)),
    ];
    if std::path::Path::new(path).is_dir() {
        v.retain(|x| x.0 != g::PHONE);
    }
    if !std::path::Path::new(path).is_dir() {
        v.insert(
            5,
            (
                g::WINDOW,
                tr("Open with…"),
                deed(move |a| {
                    a.expect();
                    a.close(false);
                    fileops::open_with(&p);
                }),
            ),
        );
    }
    v
}
pub fn file_hit(f: &smooth_platform::files::Hit) -> Hit {
    let dir = std::path::Path::new(&f.path).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let mut h = hit(&f.name, &dir, IconRef::File(f.path.clone()), if f.folder { tr("Folder") } else { tr("File") }, Act::Url(f.path.clone()), 60);
    h.more = with_file(&f.path).into_iter().take(5).collect();
    h
}

/// Everything that can be answered at once. Files arrive later, from `file_hit`.
pub fn results(st: &State, query: &str) -> Vec<Hit> {
    let q = query.trim();
    if q.is_empty() {
        return vec![];
    }
    let mut v = vec![];
    if let Some(x) = calc::eval(q, smooth_platform::util::decimal_comma()) {
        let s = calc::show(x);
        v.push(hit(&s, q, IconRef::Glyph(g::CALC), tr("Result"), Act::Copy(s.replace(' ', "")), 1000));
    }
    let comma = smooth_platform::util::decimal_comma();
    if let Some((x, unit)) = smooth_core::convert::convert(q, comma) {
        let number = smooth_core::convert::show(x);
        let number = if comma { number.replace('.', ",") } else { number };
        v.push(hit(&format!("{number} {unit}"), q, IconRef::Glyph(g::CALC), tr("Result"), Act::Copy(number), 1000));
    }
    for (n, (sign, names)) in smooth_core::emoji::find(q, 6).into_iter().enumerate() {
        v.push(hit(sign, names, IconRef::Glyph(g::TEXT), tr("Emoji"), Act::Copy(sign.to_string()), 995 - n as i32));
    }
    for line in &st.cfg.search.snippets {
        let Some((name, text)) = smooth_core::config::snippet(line) else { continue };
        if let Some(s) = search::score(q, name) {
            v.push(hit(name, text, IconRef::Glyph(g::PASTE), tr("Text at hand"), Act::Copy(text.to_string()), s + 60));
        }
    }
    for (n, x) in st.spaces.iter().enumerate() {
        if let Some(s) = search::score(q, &x.name) {
            let mut h = hit(&x.name, "", IconRef::Glyph(g::APPS), tr("Workspace"), deed(move |a| a.open_space(n, false)), s + 70);
            h.more = vec![(g::DOWN, tr("Open and minimise the others"), deed(move |a| a.open_space(n, true)))];
            v.push(h);
        }
    }
    for d in &st.drives {
        let name = crate::handy::drive_name(d);
        if let Some(s) = search::score(q, &name).or_else(|| search::score(q, tr("Unplug safely"))).or_else(|| search::score(q, "eject usb")) {
            let d = d.clone();
            v.push(hit(&name, tr("Unplug safely"), IconRef::Glyph(g::EJECT), tr("Command"), deed(move |a| a.eject(d.clone())), s + 60));
        }
    }
    if let Some((e, s)) = st.meeting(3600).and_then(|e| Some((e, search::score(q, &e.title).or_else(|| search::score(q, tr("Join")))?))) {
        v.push(hit(&e.title, tr("Join"), IconRef::Glyph(g::VIDEO), tr("Agenda"), deed(|a| a.join()), s + 60));
    }
    for p in st.plugins.iter().filter(|p| st.cfg.plugins.on.contains(&p.id)) {
        for (n, c) in p.command.iter().enumerate() {
            if let Some((s, rest)) = smooth_core::plug::asked(c, q) {
                let (id, rest) = (p.id.clone(), rest.to_string());
                let title = if rest.is_empty() { c.name.clone() } else { format!("{}: {rest}", c.name) };
                v.push(hit(&title, &p.name, IconRef::Glyph(g::CODE), tr("Plugin"), deed(move |a| a.run_plugin(&id, n, &rest)), s));
            }
        }
    }
    let words: Vec<&str> = q.split_whitespace().collect();
    if let Some(s) = quickadd::timer(q) {
        v.push(hit(&format!("{} {}", tr("Timer"), smooth_core::i18n::exact(s)), "", IconRef::Glyph(g::TIMER), tr("Command"), Act::Timer(s), 990));
    }
    // `ssh anna@nas`, as one would type it into a terminal. Without the first word it could be anything.
    let way = q.split(|c: char| c.is_whitespace() || c == ':').next().unwrap_or("").to_lowercase();
    if words.len() > 1 && smooth_core::hosts::read(q).is_some_and(|h| h.ready() && (h.way == Way::Serial || h.way.name().to_lowercase() == way)) {
        v.push(hit(q, "", IconRef::Glyph(g::LINK), tr("Connect"), Act::Reach(q.into()), 980));
    }
    for h in &st.hosts {
        let (name, address) = (h.title(), h.address());
        // The name is what one looks for. The address helps those who only know that.
        if let Some(s) = search::score(q, &name).max(search::score(q, &address).map(|s| s - 30)) {
            let more = if address == name { String::new() } else { address };
            v.push(hit(&name, &more, IconRef::Glyph(crate::term::glyph(h.way)), tr("Connection"), Act::Reach(name.clone()), s + 30));
        }
    }
    if let Some((name, url)) = search::shortcut(q) {
        v.push(hit(&format!("{}: {}", name, words[1..].join(" ")), "", IconRef::Glyph(g::GLOBE), tr("Web"), Act::Url(url), 950));
    }
    for t in smooth_platform::tweaks::Tweak::ALL {
        let name = crate::views::settings::tweak_name(t);
        if let Some(s) = search::score(q, name) {
            v.push(hit(name, tr("Windows options"), IconRef::Glyph(g::TUNE), tr("On or off"), Act::Tweak(t, None), s - 10));
        }
    }
    for a in &st.apps {
        if let Some(s) = search::score(q, &a.name) {
            // Something already open or pinned is more likely to be meant.
            let known = st.tasks.iter().any(|t| t.id == a.id) as i32 * 25;
            v.push(app_hit(st, &a.id, s + known));
        }
    }
    let commands: [(&'static str, char, Act); 34] = [
        ("Phone", g::PHONE, deed(|a| a.open_phone(Default::default()))),
        ("Settings", g::SETTINGS, Act::Open(What::Settings(Page::General))),
        ("Lock", g::LOCK, Act::Session(Session::Lock)),
        ("Sleep", g::MOON, Act::Session(Session::Sleep)),
        ("Restart", g::RESTART, Act::Session(Session::Restart)),
        ("Shut down", g::POWER, Act::Session(Session::ShutDown)),
        ("Sign out", g::SIGN_OUT, Act::Session(Session::SignOut)),
        ("Focus", g::FOCUS, Act::Focus),
        ("Microphone on or off", g::MIC, Act::MicOff),
        ("Quick settings", g::SETTINGS, Act::Open(What::Quick(Quick::Main))),
        ("Screenshot", g::PICTURE, Act::Url("ms-screenclip:".into())),
        ("Clipboard", g::STASH, Act::Open(What::Clips)),
        ("Colour picker", g::PICKER, Act::ColorPicker),
        ("Task Manager", g::SPEED, Act::Url("taskmgr.exe".into())),
        ("Weather", g::SUN, Act::Open(What::Weather)),
        ("Startup apps", g::POWER, Act::Open(What::Settings(Page::Startup))),
        ("Lights", g::LAMP, Act::Open(What::Settings(Page::Lights))),
        ("Lights on or off", g::LAMP, Act::Set(std::rc::Rc::new(|c| c.lights.on ^= true))),
        ("Connections", g::LINK, Act::Reach(String::new())),
        ("Whiteboard", g::BOARD, Act::Board(false)),
        ("Draw on the screen", g::EDIT, Act::Board(true)),
        ("Windows options", g::TUNE, Act::Open(What::Settings(Page::Windows))),
        ("Desktop widgets", g::SCREEN, Act::Open(What::Settings(Page::Desktop))),
        ("Remember window layout", g::WINDOW, Act::SaveLayout),
        ("Restore window layout", g::REFRESH, Act::RestoreLayout),
        ("Record the screen", g::RECORD, Act::Record),
        ("Capture", g::VIDEO, Act::Open(What::Capture)),
        ("Copy text from the screen", g::TEXT, Act::Does(smooth_platform::keys::Does::ReadText)),
        ("Next desktop", g::RIGHT, Act::Does(smooth_platform::keys::Does::NextDesktop)),
        ("Previous desktop", g::LEFT, Act::Does(smooth_platform::keys::Does::PreviousDesktop)),
        ("New desktop", g::ADD, Act::Does(smooth_platform::keys::Does::NewDesktop)),
        ("All windows", g::APPS, Act::Does(smooth_platform::keys::Does::TaskView)),
        ("Keep awake", g::SUN, Act::Awake),
        ("Desktop icons", g::PICTURE, Act::DesktopIcons),
    ];
    for (name, glyph, act) in commands {
        if name == "Weather" && st.weather.is_none() {
            continue;
        }
        let also = if name == "Connections" { search::score(q, "SSH SFTP FTP Telnet Serial PuTTY") } else { None };
        if let Some(s) = search::score(q, tr(name)).max(search::score(q, name)).max(also) {
            v.push(hit(tr(name), smooth_core::APP, IconRef::Glyph(glyph), tr("Command"), act, s - 30));
        }
    }
    for (name, url, glyph) in PAGES {
        if let Some(s) = search::score(q, tr(name)).max(search::score(q, name)) {
            v.push(hit(tr(name), tr("Windows settings"), IconRef::Glyph(*glyph), tr("Settings"), Act::Url(url.to_string()), s - 45));
        }
    }
    for w in &st.wins {
        if q.chars().count() >= 3 {
            if let Some(s) = search::score(q, &w.title).filter(|s| *s > 100) {
                let id = st.owner.get(&w.hwnd).cloned().unwrap_or_default();
                v.push(hit(&w.title, &st.app_name(&id), IconRef::App(id), tr("Open window"), Act::Window(w.hwnd), s - 70));
            }
        }
    }
    if let Some(u) = search::as_url(q) {
        v.push(hit(q, tr("Open in the browser"), IconRef::Glyph(g::GLOBE), tr("Web"), Act::Url(u), 940));
    }
    let e = st.cfg.search.engine;
    v.push(hit(q, &tr("Search with {}").replace("{}", e.name()), IconRef::Glyph(g::GLOBE), tr("Web"), Act::Url(e.url(q)), 40));
    sort(&mut v);
    v
}
pub fn sort(v: &mut [Hit]) {
    v.sort_by(|a, b| b.score.cmp(&a.score).then(a.title.len().cmp(&b.title.len())));
}
/// Recompute search results after the app list changed, keeping file hits that arrived earlier.
pub fn refresh(st: &State, query: &str, previous: &[Hit]) -> Vec<Hit> {
    let mut v = results(st, query);
    if !v.is_empty() {
        v.extend(previous.iter().filter(|h| matches!(h.icon, IconRef::File(_))).cloned());
        sort(&mut v);
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    fn state() -> State {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        let mut st = State::new(Default::default(), look);
        st.apps = ["Notepad", "Notion", "Steam", "Calculator"].iter().map(|n| smooth_platform::apps::App { id: n.to_lowercase(), name: n.to_string(), ..Default::default() }).collect();
        st
    }
    #[test]
    fn connections_are_found() {
        use smooth_core::hosts::Host;
        let mut st = state();
        st.hosts = vec![Host { name: "Web server".into(), host: "web.example.com".into(), user: "deploy".into(), ..Default::default() }];
        let first = |q: &str| {
            let h = results(&st, q).swap_remove(0);
            let Act::Reach(to) = h.act else { panic!("{q} finds {}", h.title) };
            to
        };
        assert_eq!(first("web s"), "Web server");
        assert_eq!(first("deploy@web"), "Web server");
        assert_eq!(first("ssh anna@nas.local"), "ssh anna@nas.local");
        assert_eq!(first("com3 9600"), "com3 9600");
        assert_eq!((first("putty"), first("ssh")), (String::new(), String::new()));
        assert!(!results(&st, "anna nas").iter().any(|h| matches!(h.act, Act::Reach(_))));
    }
    #[test]
    fn the_obvious_answer_comes_first() {
        let st = state();
        let first = |q: &str| results(&st, q)[0].title.clone();
        assert_eq!(first("notep"), "Notepad");
        assert_eq!(first("2+2*3"), "8");
        assert_eq!(first("timer 10"), "Timer 10m");
        assert_eq!(first("таймер 10"), "Timer 10m");
        assert_eq!(first("таймер 1ч 30м"), "Timer 1h 30m");
        assert_eq!(first("yt lofi beats"), "YouTube: lofi beats");
        assert_eq!(first("rust-lang.org"), "rust-lang.org");
        assert_eq!(first("shut"), "Shut down");
        assert_eq!(first("how tall is the eiffel tower"), "how tall is the eiffel tower");
        assert!(results(&st, "  ").is_empty());
    }
    #[test]
    fn pinning_from_the_results_can_be_taken_back() {
        let mut st = state();
        st.results = results(&st, "notep");
        let can = |st: &State, on: bool| st.results[0].more.iter().any(|m| matches!(&m.2, Act::StartPin(id, x) if id == "notepad" && *x == on));
        assert!(can(&st, true) && !can(&st, false));
        st.cfg.bar.start_pins = Some(vec!["notepad".into()]);
        pins_changed(&mut st);
        assert!(can(&st, false) && !can(&st, true));
        assert!(st.results.iter().filter(|h| !matches!(h.act, Act::Launch(_))).all(|h| h.more.is_empty()));
    }
    #[test]
    fn an_app_can_be_found_and_removed() {
        let mut st = state();
        let what = |st: &State, id: &str| with_app(st, id).concat().iter().map(|m| m.1).collect::<Vec<_>>();
        let (at, off) = ("Open file location", "Uninstall…");
        assert!(![at, off].iter().any(|t| what(&st, "notepad").contains(t)));
        (st.apps[0].target, st.apps[0].remove) = (r"C:\Notes\n.exe".into(), Remove::Entry(Default::default()));
        assert!([at, off].iter().all(|t| what(&st, "notepad").contains(t)));
        // Nothing goes without a question.
        assert!(with_app(&st, "notepad")[2].iter().all(|m| matches!(&m.2, Act::Open(What::Menu(Menu::Uninstall(id))) if id == "notepad")));
        (st.apps[1].id, st.apps[1].place) = ("Notion_x!App".into(), r"C:\Apps\Notion".into());
        assert!([at, "App settings"].iter().all(|t| what(&st, "Notion_x!App").contains(t)));
        assert!(what(&st, r"D:\tool.exe").contains(&at));
    }
    /// Reads the sources, so that no text of the interface is forgotten.
    #[test]
    fn everything_has_a_translation() {
        fn walk(dir: &std::path::Path, out: &mut Vec<String>) {
            for f in std::fs::read_dir(dir).unwrap().flatten() {
                if f.path().is_dir() {
                    walk(&f.path(), out);
                } else if f.path().extension().is_some_and(|e| e == "rs") {
                    let s = std::fs::read_to_string(f.path()).unwrap();
                    out.extend(s.split("tr(\"").skip(1).filter_map(|t| Some(t[..t.find("\")")?].to_string())));
                }
            }
        }
        let mut all: Vec<String> = PAGES.iter().map(|p| p.0.to_string()).collect();
        walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut all);
        all.retain(|t| !t.contains("\").skip"));
        assert!(all.len() > 300);
        let missing: Vec<_> = all.iter().filter(|t| !smooth_core::i18n::known(t)).collect();
        assert!(missing.is_empty(), "{missing:?}");
    }
    #[test]
    fn the_web_is_always_an_option() {
        assert!(results(&state(), "zzzz").iter().any(|h| matches!(&h.act, Act::Url(u) if u.contains("zzzz"))));
    }
    #[test]
    fn refresh_drops_uninstalled_apps_and_keeps_files() {
        let mut st = state();
        let mut prev = results(&st, "notep");
        prev.push(file_hit(&smooth_platform::files::Hit { name: "notes.txt".into(), path: r"C:\notes.txt".into(), folder: false }));
        st.apps.retain(|a| a.id != "notepad");
        let after = refresh(&st, "notep", &prev);
        assert!(!after.iter().any(|h| matches!(&h.act, Act::Launch(id) if id == "notepad")));
        assert!(after.iter().any(|h| matches!(&h.icon, IconRef::File(p) if p == r"C:\notes.txt")));
    }
}

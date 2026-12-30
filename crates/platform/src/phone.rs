//! A small page for the phone, on the same network, while a panel is open: it takes files and text from there and hands out
//! what was chosen here. Whoever does not know the long secret in the address gets nothing.
use smooth_core::filename;
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Result, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::Arc;
use std::time::Duration;

/// What the phone can fetch.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Offer {
    pub files: Vec<String>,
    pub text: Option<String>,
}
#[derive(Debug, PartialEq)]
pub enum Event {
    File(PathBuf),
    Text(String),
}
/// What stands on the page.
#[derive(Clone, Debug, Default)]
pub struct Texts {
    pub language: String,
    pub title: String,
    pub send_files: String,
    pub send_text: String,
    pub copy: String,
    pub sent: String,
    pub failed: String,
}

struct Desk {
    secret: String,
    host: String,
    offer: Offer,
    texts: Texts,
    into: PathBuf,
    over: AtomicBool,
    busy: AtomicUsize,
    post: Box<dyn Fn(Event) + Send + Sync>,
}
/// Takes requests until it is dropped. What is on its way then still arrives.
pub struct Server {
    pub url: String,
    at: SocketAddr,
    desk: Arc<Desk>,
}
impl Drop for Server {
    fn drop(&mut self) {
        self.desk.over.store(true, SeqCst);
        // Wakes the thread that waits for somebody.
        let _ = TcpStream::connect_timeout(&self.at, Duration::from_millis(300));
    }
}

const HEAD: usize = 16 << 10;
const TEXT: u64 = 1 << 20;
/// Phones ask for several things at once; more than this is somebody else.
const GUESTS: usize = 8;
const PATIENCE: Duration = Duration::from_secs(20);

pub fn serve(ip: IpAddr, offer: Offer, texts: Texts, into: PathBuf, post: impl Fn(Event) + Send + Sync + 'static) -> Result<Server> {
    let secret = crate::secret::chance(22).ok_or(std::io::ErrorKind::Other)?;
    // Only on the network the phone is in, not on every one there is.
    let l = TcpListener::bind((ip, 0))?;
    let at = l.local_addr()?;
    let desk = Arc::new(Desk { host: at.to_string(), secret, offer, texts, into, over: false.into(), busy: 0.into(), post: Box::new(post) });
    let url = format!("http://{at}/{}", desk.secret);
    let d = desk.clone();
    std::thread::Builder::new().name("phone".into()).spawn(move || {
        for s in l.incoming() {
            if d.over.load(SeqCst) {
                break;
            }
            let Ok(s) = s else { continue };
            if d.busy.fetch_add(1, SeqCst) >= GUESTS {
                d.busy.fetch_sub(1, SeqCst);
                continue;
            }
            let g = Guest(d.clone());
            let _ = std::thread::Builder::new().name("phone guest".into()).spawn(move || {
                let _ = g.0.talk(s);
                drop(g);
            });
        }
    })?;
    Ok(Server { url, at, desk })
}
/// Counts itself out, whatever happens.
struct Guest(Arc<Desk>);
impl Drop for Guest {
    fn drop(&mut self) {
        self.0.busy.fetch_sub(1, SeqCst);
    }
}

struct Asked {
    method: String,
    path: String,
    query: String,
    head: HashMap<String, String>,
    /// The beginning of what follows the head.
    rest: Vec<u8>,
}
fn head(s: &mut impl Read) -> Option<Asked> {
    let mut b = vec![];
    let mut part = [0; 2048];
    let end = loop {
        if let Some(i) = b.windows(4).position(|w| w == b"\r\n\r\n") {
            break i;
        }
        let n = s.read(&mut part).ok().filter(|n| *n > 0 && b.len() + n <= HEAD)?;
        b.extend_from_slice(&part[..n]);
    };
    let rest = b[end + 4..].to_vec();
    let text = std::str::from_utf8(&b[..end]).ok()?;
    let mut lines = text.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let (method, target) = (first.next()?.to_string(), first.next()?);
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let head = lines.filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim().to_lowercase(), v.trim().to_string())).collect();
    Some(Asked { method, path: path.into(), query: query.into(), head, rest })
}
/// `%20` and the like.
fn plain(s: &str) -> String {
    let b = s.as_bytes();
    let (mut out, mut i) = (vec![], 0);
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| b.get(i + 1..i + 3)).flatten().and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok());
        out.push(hex.unwrap_or(b[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}
fn escaped(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}
/// The name a file from the phone gets: never a path, never one Windows gives a meaning.
fn safe(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let clean: String = last.chars().map(|c| if c.is_control() || r#"<>:"|?*"#.contains(c) { '_' } else { c }).take(150).collect();
    let clean = clean.trim().trim_end_matches(['.', ' ']).to_string();
    if clean.is_empty() || filename::wrong(&clean) {
        format!("Phone_{}", clean.replace('.', "_"))
    } else {
        clean
    }
}

impl Desk {
    fn talk(&self, mut s: TcpStream) -> Result<()> {
        s.set_read_timeout(Some(PATIENCE))?;
        s.set_write_timeout(Some(PATIENCE))?;
        let Some(a) = head(&mut s) else { return Ok(()) };
        let inside = a.path.strip_prefix('/').and_then(|p| p.strip_prefix(self.secret.as_str())).filter(|p| p.is_empty() || p.starts_with('/'));
        // Another name in front of the address would be a page elsewhere that points here.
        let (Some(p), true) = (inside, a.head.get("host") == Some(&self.host)) else { return say(&mut s, 404, "text/plain", b"") };
        match (a.method.as_str(), p.trim_matches('/')) {
            ("GET", "") => say(&mut s, 200, "text/html; charset=utf-8", self.page().as_bytes()),
            ("GET", p) => match p.strip_prefix("file/").and_then(|n| self.offer.files.get(n.parse::<usize>().ok()?)) {
                Some(f) => hand_out(&mut s, Path::new(f)),
                None => say(&mut s, 404, "text/plain", b""),
            },
            ("POST", what @ ("file" | "text")) => {
                let Some(n) = a.head.get("content-length").and_then(|n| n.parse::<u64>().ok()) else { return say(&mut s, 411, "text/plain", b"") };
                if a.head.get("expect").is_some_and(|e| e.eq_ignore_ascii_case("100-continue")) {
                    s.write_all(b"HTTP/1.1 100 Continue\r\n\r\n")?;
                }
                let mut from = a.rest.as_slice().chain(s.try_clone()?).take(n);
                let done = if what == "text" {
                    let mut b = vec![];
                    if n > TEXT || from.read_to_end(&mut b)? as u64 != n {
                        None
                    } else {
                        String::from_utf8(b).ok().filter(|t| !t.trim().is_empty()).map(Event::Text)
                    }
                } else {
                    self.receive(&safe(&plain(a.query.strip_prefix("name=").unwrap_or_default())), &mut from, n).map(Event::File)
                };
                let code = if done.is_some() { 200 } else { 400 };
                if let Some(e) = done {
                    (self.post)(e);
                }
                say(&mut s, code, "text/plain", b"")
            }
            _ => say(&mut s, 405, "text/plain", b""),
        }
    }
    /// Under another name until all of it is there.
    fn receive(&self, name: &str, from: &mut impl Read, n: u64) -> Option<PathBuf> {
        let part = self.into.join(format!("{name}.{}.part", crate::secret::chance(6)?));
        let whole = File::create_new(&part).and_then(|mut f| std::io::copy(from, &mut f)).is_ok_and(|m| m == n);
        let done = whole.then(|| {
            let (stem, ext) = name.rsplit_once('.').filter(|x| !x.0.is_empty()).unwrap_or((name, ""));
            // Two of the same name may finish at the same moment.
            (0..5).find_map(|_| {
                let to = self.into.join(filename::free(stem, ext, |n| self.into.join(n).exists()));
                rename_new(&part, &to).ok().map(|_| to)
            })
        });
        let done = done.flatten();
        if done.is_none() {
            let _ = std::fs::remove_file(&part);
        }
        done
    }
    fn page(&self) -> String {
        let t = &self.texts;
        let e = |s: &str| escaped(s);
        let mut offer = String::new();
        for (i, f) in self.offer.files.iter().enumerate() {
            let name = Path::new(f).file_name().unwrap_or_default().to_string_lossy();
            offer += &format!("<a class=b href=\"/{}/file/{i}\" download>{}</a>", self.secret, e(&name));
        }
        if let Some(x) = &self.offer.text {
            offer += &format!("<textarea id=x readonly rows=5>{}</textarea><button id=c>{}</button>", e(x), e(&t.copy));
        }
        PAGE.replace("{lang}", &e(&t.language))
            .replace("{title}", &e(&t.title))
            .replace("{files}", &e(&t.send_files))
            .replace("{text}", &e(&t.send_text))
            .replace("{sent}", &e(&t.sent))
            .replace("{failed}", &e(&t.failed))
            .replace("{base}", &self.secret)
            // Last, because it holds what others have written.
            .replace("{offer}", &offer)
    }
}
/// Fails if something is there already.
fn rename_new(from: &Path, to: &Path) -> windows::core::Result<()> {
    use windows::core::HSTRING;
    use windows::Win32::Storage::FileSystem::*;
    unsafe { MoveFileExW(&HSTRING::from(from), &HSTRING::from(to), MOVE_FILE_FLAGS(0)) }
}

const COMMON: &str = "Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n";
fn say(s: &mut TcpStream, code: u32, kind: &str, b: &[u8]) -> Result<()> {
    let csp = "default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; connect-src 'self'; frame-ancestors 'none'";
    write!(s, "HTTP/1.1 {code} .\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nContent-Security-Policy: {csp}\r\n{COMMON}\r\n", b.len())?;
    s.write_all(b)
}
fn hand_out(s: &mut TcpStream, p: &Path) -> Result<()> {
    let Ok(f) = File::open(p) else { return say(s, 404, "text/plain", b"") };
    let n = f.metadata()?.len();
    let name: String =
        p.file_name().unwrap_or_default().to_string_lossy().bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
    write!(s, "HTTP/1.1 200 .\r\nContent-Type: application/octet-stream\r\nContent-Length: {n}\r\nContent-Disposition: attachment; filename*=UTF-8''{name}\r\n{COMMON}\r\n")?;
    std::io::copy(&mut f.take(n), s).map(|_| ())
}

const PAGE: &str = r#"<!doctype html><html lang="{lang}"><meta charset=utf-8><meta name=viewport content="width=device-width,initial-scale=1"><title>{title}</title>
<style>:root{color-scheme:light dark;font:17px system-ui}body{max-width:30rem;margin:0 auto;padding:1.5rem 1rem;display:grid;gap:.8rem}h1{font-size:1.3rem;margin:.2rem}
textarea{font:inherit;padding:.8rem;border-radius:1rem;border:1px solid #8886;background:#8881;color:inherit;width:100%;box-sizing:border-box}
button,.b{font:inherit;font-weight:600;padding:.9rem;border:0;border-radius:1rem;background:#2f6fed;color:#fff;text-align:center;text-decoration:none;overflow-wrap:anywhere;display:block}
button:disabled{opacity:.5}hr{width:100%;border:0;border-top:1px solid #8884}p{margin:0;text-align:center;min-height:1.5em}</style>
<h1>{title}</h1>{offer}<hr><input id=f type=file multiple hidden><button id=s>{files}</button><textarea id=t rows=3></textarea><button id=u>{text}</button><p id=p role=status></p>
<script>const $=i=>document.getElementById(i),say=t=>$('p').textContent=t;
async function put(u,b){const r=await fetch('/{base}/'+u,{method:'POST',body:b});if(!r.ok)throw 0}
$('s').onclick=()=>$('f').click();
$('f').onchange=async()=>{const a=[...$('f').files];$('s').disabled=true;try{for(let i=0;i<a.length;i++){say((i+1)+' / '+a.length);await put('file?name='+encodeURIComponent(a[i].name),a[i])}say("{sent}")}catch{say("{failed}")}$('s').disabled=false;$('f').value=''};
$('u').onclick=async()=>{const t=$('t').value;if(!t.trim())return;try{await put('text',t);$('t').value='';say("{sent}")}catch{say("{failed}")}};
if($('c'))$('c').onclick=()=>{$('x').select();document.execCommand('copy')}</script></html>"#;

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;
    use std::sync::mpsc::channel;
    fn ask(at: SocketAddr, s: &[u8]) -> String {
        let mut c = TcpStream::connect(at).unwrap();
        c.write_all(s).unwrap();
        let mut b = vec![];
        let _ = c.read_to_end(&mut b);
        String::from_utf8_lossy(&b).into_owned()
    }
    #[test]
    fn there_and_back_again() {
        let dir = std::env::temp_dir().join(format!("smooth-phone-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Übung 1.txt"), "from here").unwrap();
        let offer = Offer { files: vec![dir.join("Übung 1.txt").to_string_lossy().into_owned()], text: Some("</textarea><script>{sent}".into()) };
        let (tx, rx) = channel();
        let tx = std::sync::Mutex::new(tx);
        let texts = Texts { sent: "Sent".into(), ..Default::default() };
        let s = serve(Ipv4Addr::LOCALHOST.into(), offer, texts, dir.clone(), move |e| tx.lock().unwrap().send(e).unwrap()).unwrap();
        let (at, host) = (s.at, format!("Host: {}\r\n", s.at));
        let key = s.url.rsplit('/').next().unwrap().to_string();
        let get = |p: &str| ask(at, format!("GET {p} HTTP/1.1\r\n{host}\r\n").as_bytes());
        let page = get(&format!("/{key}"));
        assert!(page.starts_with("HTTP/1.1 200") && page.contains("&lt;/textarea&gt;&lt;script&gt;{sent}"), "{page}");
        // Without the secret, with a wrong one, and under another name there is nothing.
        for bad in ["/".to_string(), "/file/0".into(), format!("/{}x", key), format!("/{}", &key[1..])] {
            assert!(get(&bad).starts_with("HTTP/1.1 404"), "{bad}");
        }
        assert!(ask(at, format!("GET /{key} HTTP/1.1\r\nHost: evil.example\r\n\r\n").as_bytes()).starts_with("HTTP/1.1 404"));
        assert!(get(&format!("/{key}/file/0")).ends_with("from here"));
        assert!(get(&format!("/{key}/file/1")).starts_with("HTTP/1.1 404"));

        let post = |p: &str, b: &str, n: usize| ask(at, format!("POST /{key}/{p} HTTP/1.1\r\n{host}Content-Length: {n}\r\n\r\n{b}").as_bytes());
        assert!(post("text", "héllo", 6).starts_with("HTTP/1.1 200"));
        assert_eq!(rx.recv().unwrap(), Event::Text("héllo".into()));
        // A name that wants to go elsewhere stays here, and the second of a name gets another one.
        for want in ["evil.txt", "evil (2).txt"] {
            assert!(post("file?name=..%2F..%5Cevil.txt", "data", 4).starts_with("HTTP/1.1 200"));
            assert_eq!(rx.recv().unwrap(), Event::File(dir.join(want)));
            assert_eq!(std::fs::read(dir.join(want)).unwrap(), b"data");
        }
        // The phone went away in the middle: nothing half done stays.
        let mut c = TcpStream::connect(at).unwrap();
        write!(c, "POST /{key}/file?name=half.bin HTTP/1.1\r\n{host}Content-Length: 100\r\n\r\nabc").unwrap();
        c.shutdown(std::net::Shutdown::Write).unwrap();
        let _ = c.read_to_end(&mut vec![]);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 3);
        drop(s);
        std::thread::sleep(Duration::from_millis(100));
        assert!(TcpStream::connect_timeout(&at, Duration::from_millis(500)).is_err(), "closed with the panel");
        std::fs::remove_dir_all(&dir).unwrap();
    }
    #[test]
    fn names_from_the_phone() {
        assert_eq!(safe("a/b\\IMG 1.jpg"), "IMG 1.jpg");
        assert_eq!(safe("x:y?.png. "), "x_y_.png");
        assert!(safe("CON").starts_with("Phone_") && safe("").starts_with("Phone_") && safe("..").starts_with("Phone_"));
        assert_eq!(plain("a%20b%C3%A9%zz%"), "a bé%zz%");
    }
}

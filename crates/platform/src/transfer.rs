//! Files on another computer, over SFTP or FTP. Everything happens on one thread per connection, in the order it was asked for.
use crate::remote::{openssh, reach};
use crate::util::thread;
use crate::Post;
use smooth_core::date::Date;
use smooth_core::hosts::{Host, Way};
use smooth_core::sftp::packet::{self as pk, In, Out};
use smooth_core::sftp::{ftp, join, safe_name, Entry};
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::TcpStream;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub enum Cmd {
    /// Show a folder; an empty name is the one it begins with.
    List(String),
    /// Bring something here, into that folder.
    Get {
        from: String,
        folder: bool,
        to: PathBuf,
    },
    /// Take something there, into that folder.
    Put {
        from: PathBuf,
        to: String,
    },
    Remove {
        path: String,
        folder: bool,
    },
    Make(String),
    Rename(String, String),
}
#[derive(Clone, Debug, PartialEq)]
pub enum Told {
    Folder(String, Vec<Entry>),
    /// What is on its way, how much of it is done, and how much there is.
    Going {
        name: String,
        done: u64,
        all: u64,
    },
    /// One of the things asked for is done. Something that came here says where it is.
    Done(Option<PathBuf>),
    /// It did not work, but the connection is still there.
    Failed(String),
    Ended(String),
}
type Res<T> = std::result::Result<T, Trouble>;
#[derive(Debug)]
enum Trouble {
    /// This one thing did not work.
    No(String),
    /// The connection is gone.
    Gone(String),
}
impl From<std::io::Error> for Trouble {
    fn from(e: std::io::Error) -> Self {
        Trouble::Gone(e.to_string())
    }
}
/// Something with a disk here, which has nothing to do with the connection.
fn here<T>(r: std::io::Result<T>) -> Res<T> {
    r.map_err(|e| Trouble::No(e.to_string()))
}

/// Dropping it hangs up.
pub struct Files {
    to: Sender<Cmd>,
    enough: Arc<AtomicBool>,
    child: Arc<Mutex<Option<Child>>>,
    line: Arc<Mutex<Option<TcpStream>>>,
}
impl Files {
    pub fn ask(&self, c: Cmd) {
        let _ = self.to.send(c);
    }
    /// Stop what is on its way.
    pub fn stop(&self) {
        self.enough.store(true, Ordering::Release);
    }
}
impl Drop for Files {
    fn drop(&mut self) {
        self.stop();
        if let Some(mut c) = self.child.lock().unwrap().take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        if let Some(l) = self.line.lock().unwrap().take() {
            let _ = l.shutdown(std::net::Shutdown::Both);
        }
    }
}

/// The name under which a copy of this program knows that it is to ask something.
pub const ASKING: &str = "SMOOTH_ASK";
/// Let this program ask for a password. It is not kept anywhere.
fn ask(what: &str) -> Option<String> {
    let out = Command::new(std::env::current_exe().ok()?).arg(what).env(ASKING, "1").stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim_end_matches(['\r', '\n']).to_string())
}

pub fn open(h: &Host, post: Post<Told>) -> Files {
    let (to, cmds) = channel();
    let enough = Arc::new(AtomicBool::new(false));
    let child: Arc<Mutex<Option<Child>>> = Default::default();
    let line: Arc<Mutex<Option<TcpStream>>> = Default::default();
    let f = Files { to, enough: enough.clone(), child: child.clone(), line: line.clone() };
    let h = h.clone();
    thread("files", move || {
        let far: Res<Box<dyn Far>> = if h.way == Way::Sftp { ssh(&h, &child).map(|s| Box::new(s) as _) } else { Ftp::open(&h, &line, ask).map(|s| Box::new(s) as _) };
        let mut far = match far {
            Ok(f) => f,
            Err(Trouble::No(e) | Trouble::Gone(e)) => return post(Told::Ended(e)),
        };
        for c in cmds {
            // Whoever stopped something did not mean what came after it.
            enough.store(false, Ordering::Release);
            let mut w = Work { far: &mut *far, enough: &enough, post: &post, told: Instant::now() };
            match w.run(c) {
                Ok(t) => post(t),
                Err(Trouble::No(e)) => post(Told::Failed(e)),
                Err(Trouble::Gone(e)) => return post(Told::Ended(e)),
            }
        }
    });
    f
}

/// Told how much of a file has gone by; says whether to go on.
type Pace<'a> = &'a mut dyn FnMut(u64) -> bool;
/// Another computer with files.
trait Far {
    fn home(&mut self) -> Res<String>;
    fn list(&mut self, path: &str) -> Res<Vec<Entry>>;
    fn get(&mut self, path: &str, to: &mut File, pace: Pace) -> Res<()>;
    fn put(&mut self, from: &mut File, path: &str, pace: Pace) -> Res<()>;
    fn remove(&mut self, path: &str, folder: bool) -> Res<()>;
    fn make(&mut self, path: &str) -> Res<()>;
    fn rename(&mut self, a: &str, b: &str) -> Res<()>;
}
struct Work<'a> {
    far: &'a mut dyn Far,
    enough: &'a AtomicBool,
    post: &'a Post<Told>,
    told: Instant,
}
/// Folders in folders in folders: more than this is a circle.
const DEEP: usize = 40;
fn stopped<T>() -> Res<T> {
    Err(Trouble::No(String::new()))
}
impl Work<'_> {
    fn run(&mut self, c: Cmd) -> Res<Told> {
        Ok(match c {
            Cmd::List(p) => {
                let p = if p.is_empty() { self.far.home()? } else { p };
                let mut v = self.far.list(&p)?;
                Entry::sort(&mut v);
                Told::Folder(p, v)
            }
            Cmd::Get { from, folder, to } => {
                let name = safe_name(from.rsplit('/').next().unwrap_or("")).ok_or(Trouble::No(from.clone()))?;
                let to = free(&to, &name);
                if folder {
                    self.bring(&from, &to, 0)?;
                } else {
                    self.get(&from, 0, &to)?;
                }
                Told::Done(Some(to))
            }
            Cmd::Put { from, to } => {
                let name = from.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                self.take(&from, &join(&to, &name), 0)?;
                Told::Done(None)
            }
            Cmd::Remove { path, folder } => {
                self.remove(&path, folder, 0)?;
                Told::Done(None)
            }
            Cmd::Make(p) => {
                self.far.make(&p)?;
                Told::Done(None)
            }
            Cmd::Rename(a, b) => {
                self.far.rename(&a, &b)?;
                Told::Done(None)
            }
        })
    }
    fn bring(&mut self, from: &str, to: &Path, deep: usize) -> Res<()> {
        here(std::fs::create_dir_all(to))?;
        let mut used: Vec<String> = vec![];
        for e in self.far.list(from)? {
            // Links could lead in circles, and out of the folder.
            if self.enough.load(Ordering::Acquire) || deep > DEEP {
                return stopped();
            }
            let Some(name) = safe_name(&e.name).filter(|_| !e.link) else { continue };
            // Two names that differ only in case are one name here.
            if used.contains(&name.to_lowercase()) {
                continue;
            }
            used.push(name.to_lowercase());
            let (a, b) = (join(from, &e.name), to.join(&name));
            if e.folder {
                self.bring(&a, &b, deep + 1)?;
            } else {
                self.get(&a, e.size, &b)?;
            }
        }
        Ok(())
    }
    fn get(&mut self, from: &str, all: u64, to: &Path) -> Res<()> {
        // Half a file must not look like a whole one.
        let mut part = to.as_os_str().to_owned();
        part.push(".part");
        let part = PathBuf::from(part);
        let name = to.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let r = here(File::create(&part)).and_then(|mut f| {
            let (enough, post, told) = (self.enough, self.post, &mut self.told);
            self.far.get(from, &mut f, &mut |done| pace(enough, post, told, &name, done, all))?;
            here(f.sync_all())
        });
        match r {
            Ok(()) => here(std::fs::rename(&part, to)),
            Err(e) => {
                let _ = std::fs::remove_file(&part);
                Err(e)
            }
        }
    }
    fn take(&mut self, from: &Path, to: &str, deep: usize) -> Res<()> {
        if deep > DEEP {
            return stopped();
        }
        let about = here(std::fs::symlink_metadata(from))?;
        if about.is_dir() {
            // It may be there already.
            if let Err(Trouble::Gone(e)) = self.far.make(to) {
                return Err(Trouble::Gone(e));
            }
            for e in here(std::fs::read_dir(from))?.flatten() {
                if self.enough.load(Ordering::Acquire) {
                    return stopped();
                }
                self.take(&e.path(), &join(to, &e.file_name().to_string_lossy()), deep + 1)?;
            }
            return Ok(());
        }
        if deep > 0 && about.is_symlink() {
            return Ok(());
        }
        let mut f = here(File::open(from))?;
        let all = here(f.metadata())?.len();
        let name = to.rsplit('/').next().unwrap_or("").to_string();
        let (enough, post, told) = (self.enough, self.post, &mut self.told);
        self.far.put(&mut f, to, &mut |done| pace(enough, post, told, &name, done, all))
    }
    fn remove(&mut self, path: &str, folder: bool, deep: usize) -> Res<()> {
        if folder {
            for e in self.far.list(path)? {
                if self.enough.load(Ordering::Acquire) || deep > DEEP {
                    return stopped();
                }
                // Of a link only the link goes, never what it points to.
                self.remove(&join(path, &e.name), e.folder && !e.link, deep + 1)?;
            }
        }
        self.far.remove(path, folder)
    }
}
fn pace(enough: &AtomicBool, post: &Post<Told>, told: &mut Instant, name: &str, done: u64, all: u64) -> bool {
    if told.elapsed() > Duration::from_millis(100) {
        *told = Instant::now();
        post(Told::Going { name: name.into(), done, all });
    }
    !enough.load(Ordering::Acquire)
}
/// A name in a folder that nothing has yet: `a.txt`, `a (2).txt`.
fn free(dir: &Path, name: &str) -> PathBuf {
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => name.split_at(i),
        _ => (name, ""),
    };
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    (2..10_000).map(|n| dir.join(format!("{stem} ({n}){ext}"))).find(|p| !p.exists()).unwrap_or(first)
}

/// How much is asked for at once, and how many of these are on their way. One at a time would wait for the line each time.
const PIECE: usize = 32 << 10;
const FLIGHT: usize = 32;
struct Sftp {
    to: ChildStdin,
    from: BufReader<ChildStdout>,
    /// What `ssh` had to say, for when it does not work.
    words: Arc<Mutex<String>>,
    next: u32,
}
fn ssh(h: &Host, keep: &Mutex<Option<Child>>) -> Res<Sftp> {
    let program = openssh("ssh.exe").ok_or(Trouble::Gone("ssh.exe".into()))?;
    let args = h.ssh().ok_or(Trouble::Gone("ssh".into()))?;
    let me = std::env::current_exe()?;
    let mut c = Command::new(program);
    // Passwords and questions about the other computer are asked for in a window of ours.
    c.args(args).env("SSH_ASKPASS", me).env("SSH_ASKPASS_REQUIRE", "force").env(ASKING, "1");
    Sftp::start(c, keep)
}
impl Sftp {
    fn start(mut c: Command, keep: &Mutex<Option<Child>>) -> Res<Sftp> {
        const NO_WINDOW: u32 = 0x0800_0000;
        let mut child = c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).creation_flags(NO_WINDOW).spawn()?;
        let (to, from, err) = (child.stdin.take().unwrap(), child.stdout.take().unwrap(), child.stderr.take().unwrap());
        *keep.lock().unwrap() = Some(child);
        let words: Arc<Mutex<String>> = Default::default();
        let heard = words.clone();
        thread("files words", move || {
            for l in BufReader::new(err).split(b'\n').map_while(|l| l.ok()) {
                let l = String::from_utf8_lossy(&l).trim().to_string();
                if !l.is_empty() {
                    let mut w = heard.lock().unwrap();
                    // The last line says it best.
                    *w = l.chars().take(300).collect();
                }
            }
        });
        let mut s = Sftp { to, from: BufReader::new(from), words, next: 0 };
        let hello = [0, 0, 0, 5, pk::HELLO, 0, 0, 0, 3];
        if s.to.write_all(&hello).is_err() {
            return Err(s.gone());
        }
        match s.hear()? {
            (pk::VERSION, ..) => Ok(s),
            _ => Err(s.gone()),
        }
    }
    fn gone(&self) -> Trouble {
        // It may still be saying it.
        std::thread::sleep(Duration::from_millis(150));
        Trouble::Gone(self.words.lock().unwrap().clone())
    }
    fn id(&mut self) -> u32 {
        self.next = self.next.wrapping_add(1);
        self.next
    }
    fn say(&mut self, b: Vec<u8>) -> Res<()> {
        self.to.write_all(&b).and_then(|_| self.to.flush()).map_err(|_| self.gone())
    }
    /// The next packet: its kind, its number, the rest.
    fn hear(&mut self) -> Res<(u8, u32, Vec<u8>)> {
        let mut n = [0u8; 4];
        if self.from.read_exact(&mut n).is_err() {
            return Err(self.gone());
        }
        let n = u32::from_be_bytes(n) as usize;
        if !(5..=pk::LONGEST).contains(&n) {
            return Err(self.gone());
        }
        let mut b = vec![0; n];
        if self.from.read_exact(&mut b).is_err() {
            return Err(self.gone());
        }
        let id = u32::from_be_bytes(b[1..5].try_into().unwrap());
        Ok((b[0], id, b.split_off(5)))
    }
    fn status(b: &[u8]) -> Res<()> {
        let mut r = In(b);
        match r.long() {
            Some(pk::OK) => Ok(()),
            _ => Err(Trouble::No(r.text().unwrap_or_default())),
        }
    }
    /// Ask one thing, and wait for the answer to it.
    fn ask(&mut self, kind: u8, build: impl FnOnce(Out) -> Out) -> Res<(u8, Vec<u8>)> {
        let id = self.id();
        self.say(build(Out::new(kind, id)).done())?;
        loop {
            let (k, i, b) = self.hear()?;
            if i == id {
                return Ok((k, b));
            }
        }
    }
    fn done(&mut self, kind: u8, build: impl FnOnce(Out) -> Out) -> Res<()> {
        let (k, b) = self.ask(kind, build)?;
        if k == pk::STATUS {
            Self::status(&b)
        } else {
            Err(self.gone())
        }
    }
    fn handle(&mut self, kind: u8, build: impl FnOnce(Out) -> Out) -> Res<Vec<u8>> {
        match self.ask(kind, build)? {
            (pk::HANDLE, b) => Ok(In(&b).bytes().unwrap_or_default().to_vec()),
            (_, b) => Err(Self::status(&b).err().unwrap_or(Trouble::No(String::new()))),
        }
    }
    fn close(&mut self, h: &[u8]) -> Res<()> {
        self.done(pk::CLOSE, |o| o.bytes(h))
    }
}
impl Far for Sftp {
    fn home(&mut self) -> Res<String> {
        let (k, b) = self.ask(pk::REAL_PATH, |o| o.text("."))?;
        let v = if k == pk::NAMES { In(&b).names() } else { None };
        Ok(v.and_then(|v| v.into_iter().next()).map_or("/".into(), |e| e.name))
    }
    fn list(&mut self, path: &str) -> Res<Vec<Entry>> {
        let h = self.handle(pk::OPEN_FOLDER, |o| o.text(path))?;
        let mut all = vec![];
        let r = loop {
            match self.ask(pk::READ_FOLDER, |o| o.bytes(&h))? {
                (pk::NAMES, b) => match In(&b).names() {
                    Some(v) => all.extend(v.into_iter().filter(|e| e.name != "." && e.name != ".." && !e.name.contains('/'))),
                    None => break Err(Trouble::No(String::new())),
                },
                (_, b) if In(&b).long() == Some(pk::END) => break Ok(()),
                (_, b) => break Self::status(&b),
            }
        };
        self.close(&h)?;
        r.map(|_| all)
    }
    fn get(&mut self, path: &str, to: &mut File, pace: Pace) -> Res<()> {
        let h = self.handle(pk::OPEN, |o| o.text(path).long(pk::FOR_READING).long(0))?;
        let mut flight: HashMap<u32, (u64, usize)> = HashMap::new();
        let (mut at, mut got, mut end) = (0u64, 0u64, false);
        let mut trouble = None;
        loop {
            while !end && trouble.is_none() && flight.len() < FLIGHT {
                let id = self.id();
                self.say(Out::new(pk::READ, id).bytes(&h).huge(at).long(PIECE as u32).done())?;
                flight.insert(id, (at, PIECE));
                at += PIECE as u64;
            }
            if flight.is_empty() {
                break;
            }
            let (k, id, b) = self.hear()?;
            let Some((from, want)) = flight.remove(&id) else { continue };
            if k != pk::DATA {
                if In(&b).long() == Some(pk::END) {
                    end = true;
                } else {
                    trouble = trouble.or(Self::status(&b).err());
                }
                continue;
            }
            let d = In(&b).bytes().unwrap_or_default();
            if let Err(e) = to.seek(SeekFrom::Start(from)).and_then(|_| to.write_all(d)) {
                trouble = trouble.or(Some(Trouble::No(e.to_string())));
            }
            got += d.len() as u64;
            // Less than asked for is not the end: the rest is asked for again.
            if d.len() < want && !d.is_empty() && trouble.is_none() {
                let id = self.id();
                let (from, want) = (from + d.len() as u64, want - d.len());
                self.say(Out::new(pk::READ, id).bytes(&h).huge(from).long(want as u32).done())?;
                flight.insert(id, (from, want));
            }
            if !pace(got) && trouble.is_none() {
                trouble = Some(Trouble::No(String::new()));
            }
        }
        self.close(&h)?;
        trouble.map_or(Ok(()), Err)
    }
    fn put(&mut self, from: &mut File, path: &str, pace: Pace) -> Res<()> {
        let h = self.handle(pk::OPEN, |o| o.text(path).long(pk::FOR_WRITING).long(0))?;
        let (mut at, mut there, mut flight, mut end) = (0u64, 0u64, 0, false);
        let mut sizes: HashMap<u32, usize> = HashMap::new();
        let mut trouble = None;
        let mut b = vec![0; PIECE];
        loop {
            while !end && trouble.is_none() && flight < FLIGHT {
                match from.read(&mut b) {
                    Ok(0) => end = true,
                    Ok(n) => {
                        let id = self.id();
                        self.say(Out::new(pk::WRITE, id).bytes(&h).huge(at).bytes(&b[..n]).done())?;
                        sizes.insert(id, n);
                        at += n as u64;
                        flight += 1;
                    }
                    Err(e) => trouble = Some(Trouble::No(e.to_string())),
                }
            }
            if flight == 0 {
                break;
            }
            let (_, id, r) = self.hear()?;
            let Some(n) = sizes.remove(&id) else { continue };
            flight -= 1;
            there += n as u64;
            trouble = trouble.or(Self::status(&r).err());
            if !pace(there) && trouble.is_none() {
                trouble = Some(Trouble::No(String::new()));
            }
        }
        // Some only notice now that there is no room.
        let closed = self.close(&h);
        trouble.map_or(closed, Err)
    }
    fn remove(&mut self, path: &str, folder: bool) -> Res<()> {
        self.done(if folder { pk::REMOVE_FOLDER } else { pk::REMOVE }, |o| o.text(path))
    }
    fn make(&mut self, path: &str) -> Res<()> {
        self.done(pk::MAKE_FOLDER, |o| o.text(path).long(0))
    }
    fn rename(&mut self, a: &str, b: &str) -> Res<()> {
        self.done(pk::RENAME, |o| o.text(a).text(b))
    }
}

struct Ftp {
    to: TcpStream,
    from: BufReader<TcpStream>,
    /// What it can do, learned by trying.
    machine: bool,
    new_ports: bool,
}
impl Ftp {
    fn open(h: &Host, keep: &Mutex<Option<TcpStream>>, ask: impl Fn(&str) -> Option<String>) -> Res<Ftp> {
        let s = reach(&h.host, h.port())?;
        // Asking for a password takes as long as it takes, but an answer does not.
        s.set_read_timeout(Some(Duration::from_secs(60)))?;
        s.set_write_timeout(Some(Duration::from_secs(60)))?;
        *keep.lock().unwrap() = Some(s.try_clone()?);
        let mut f = Ftp { from: BufReader::new(s.try_clone()?), to: s, machine: true, new_ports: true };
        f.hear()?;
        let user = if h.user.is_empty() { "anonymous" } else { &h.user };
        let (n, _) = f.say(&format!("USER {user}"))?;
        if n == 331 || n == 332 {
            let pass = if h.user.is_empty() { Some("anonymous@".into()) } else { ask(&format!("{user}@{}", h.host)) };
            let pass = pass.ok_or(Trouble::Gone(String::new()))?;
            let (n, line) = f.say(&format!("PASS {pass}"))?;
            if n / 100 != 2 {
                return Err(Trouble::Gone(line));
            }
        }
        // Without it, names with other letters than English ones come out wrong. Whoever does not know it says so.
        f.say("OPTS UTF8 ON")?;
        f.must("TYPE I")?;
        Ok(f)
    }
    fn line(&mut self) -> Res<String> {
        let mut b = vec![];
        (&mut self.from).take(64 << 10).read_until(b'\n', &mut b)?;
        if b.is_empty() {
            return Err(Trouble::Gone(String::new()));
        }
        Ok(String::from_utf8_lossy(&b).trim_end().to_string())
    }
    fn hear(&mut self) -> Res<(u16, String)> {
        let first = self.line()?;
        let (n, more) = ftp::answer(&first).ok_or(Trouble::Gone(first.clone()))?;
        let mut last = first;
        while more && ftp::answer(&last) != Some((n, false)) {
            last = self.line()?;
        }
        if n == 421 {
            return Err(Trouble::Gone(last));
        }
        Ok((n, last))
    }
    fn say(&mut self, order: &str) -> Res<(u16, String)> {
        if !ftp::fits(order) {
            return Err(Trouble::No(String::new()));
        }
        self.to.write_all(format!("{order}\r\n").as_bytes())?;
        self.hear()
    }
    fn must(&mut self, order: &str) -> Res<String> {
        let (n, line) = self.say(order)?;
        if n / 100 == 2 {
            Ok(line)
        } else {
            Err(Trouble::No(line))
        }
    }
    /// A second line, for what is in a file or a folder. It always goes to where the first one goes.
    fn second(&mut self, order: &str) -> Res<TcpStream> {
        let mut port = None;
        if self.new_ports {
            let (n, l) = self.say("EPSV")?;
            port = (n == 229).then(|| ftp::port(&l)).flatten();
            self.new_ports = port.is_some();
        }
        if port.is_none() {
            let l = self.must("PASV")?;
            port = ftp::old_port(&l);
        }
        let to = std::net::SocketAddr::new(self.to.peer_addr()?.ip(), port.ok_or(Trouble::No(String::new()))?);
        let s = here(TcpStream::connect_timeout(&to, Duration::from_secs(10)))?;
        here(s.set_read_timeout(Some(Duration::from_secs(60))))?;
        let (n, l) = self.say(order)?;
        if n / 100 != 1 {
            return Err(Trouble::No(l));
        }
        Ok(s)
    }
    fn after(&mut self) -> Res<()> {
        let (n, l) = self.hear()?;
        if n / 100 == 2 {
            Ok(())
        } else {
            Err(Trouble::No(l))
        }
    }
    fn text(&mut self, order: &str) -> Res<String> {
        let mut s = self.second(order)?;
        let mut b = vec![];
        let r = (&mut s).take(64 << 20).read_to_end(&mut b);
        drop(s);
        self.after()?;
        here(r)?;
        Ok(String::from_utf8_lossy(&b).into_owned())
    }
}
/// From one to the other, until it ends or somebody has had enough.
fn flow(mut from: impl Read, mut to: impl Write, pace: Pace) -> Res<()> {
    let mut b = vec![0; 64 << 10];
    let mut all = 0;
    loop {
        let n = here(from.read(&mut b))?;
        if n == 0 {
            return Ok(());
        }
        here(to.write_all(&b[..n]))?;
        all += n as u64;
        if !pace(all) {
            return stopped();
        }
    }
}
impl Far for Ftp {
    fn home(&mut self) -> Res<String> {
        let l = self.must("PWD")?;
        Ok(ftp::folder(&l).filter(|f| f.starts_with('/')).unwrap_or("/".into()))
    }
    fn list(&mut self, path: &str) -> Res<Vec<Entry>> {
        self.must(&format!("CWD {path}"))?;
        if self.machine {
            match self.text("MLSD") {
                Ok(t) => return Ok(t.lines().filter_map(ftp::machine).filter(|e| !e.name.contains('/')).collect()),
                Err(Trouble::No(_)) => self.machine = false,
                Err(e) => return Err(e),
            }
        }
        let today = Date::of(crate::util::local_now());
        let t = match self.text("LIST -a") {
            Ok(t) => t,
            Err(Trouble::No(_)) => self.text("LIST")?,
            Err(e) => return Err(e),
        };
        Ok(t.lines().filter_map(|l| ftp::line(l, today)).filter(|e| !e.name.contains('/')).collect())
    }
    fn get(&mut self, path: &str, to: &mut File, pace: Pace) -> Res<()> {
        let s = self.second(&format!("RETR {path}"))?;
        let r = flow(&s, to, pace);
        drop(s);
        // Whether it was all of it is what the other side says.
        let said = self.after();
        r.and(said)
    }
    fn put(&mut self, from: &mut File, path: &str, pace: Pace) -> Res<()> {
        let s = self.second(&format!("STOR {path}"))?;
        let r = flow(from, &s, pace);
        let _ = s.shutdown(std::net::Shutdown::Write);
        drop(s);
        let said = self.after();
        r.and(said)
    }
    fn remove(&mut self, path: &str, folder: bool) -> Res<()> {
        self.must(&format!("{} {path}", if folder { "RMD" } else { "DELE" })).map(|_| ())
    }
    fn make(&mut self, path: &str) -> Res<()> {
        self.must(&format!("MKD {path}")).map(|_| ())
    }
    fn rename(&mut self, a: &str, b: &str) -> Res<()> {
        let (n, l) = self.say(&format!("RNFR {a}"))?;
        if n != 350 {
            return Err(Trouble::No(l));
        }
        self.must(&format!("RNTO {b}")).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{Ipv4Addr, TcpListener};

    /// A folder of its own for a test, gone afterwards.
    struct Dir(PathBuf);
    impl Dir {
        fn new(name: &str) -> Dir {
            let d = std::env::temp_dir().join(format!("smooth-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            Dir(d)
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn nobody() -> Post<Told> {
        Arc::new(|_| {})
    }
    /// Everything there is to do with files, there and back.
    fn round(far: &mut dyn Far, base: &str, dir: &Path) {
        let (enough, post) = (AtomicBool::new(false), nobody());
        let mut w = Work { far, enough: &enough, post: &post, told: Instant::now() };
        // Longer than all that is on its way at once, and not a round number.
        let big: Vec<u8> = (0..3_000_017u32).map(|n| (n * 7 / 3) as u8).collect();
        let from = dir.join("out");
        std::fs::create_dir_all(from.join("in ner")).unwrap();
        std::fs::write(from.join("big.bin"), &big).unwrap();
        std::fs::write(from.join("empty"), b"").unwrap();
        std::fs::write(from.join("in ner").join("ünï.txt"), b"hello").unwrap();
        w.run(Cmd::Put { from: from.clone(), to: base.into() }).unwrap();
        let there = join(base, "out");
        let Told::Folder(p, v) = w.run(Cmd::List(there.clone())).unwrap() else { panic!() };
        assert_eq!((p, v.iter().map(|e| (e.name.as_str(), e.folder, e.size)).filter(|e| !e.1).collect::<Vec<_>>()), (there.clone(), vec![("big.bin", false, big.len() as u64), ("empty", false, 0)]));
        assert!(v[0].folder && v[0].name == "in ner" && v[1].time > 1_700_000_000);
        let back = dir.join("back");
        std::fs::create_dir_all(&back).unwrap();
        let Told::Done(Some(p)) = w.run(Cmd::Get { from: there.clone(), folder: true, to: back.clone() }).unwrap() else { panic!() };
        assert!(std::fs::read(p.join("big.bin")).unwrap() == big);
        assert_eq!(std::fs::read(p.join("in ner").join("ünï.txt")).unwrap(), b"hello");
        // The second one does not replace the first.
        let get = Cmd::Get { from: join(&there, "big.bin"), folder: false, to: back.clone() };
        assert_eq!(w.run(get.clone()).unwrap(), Told::Done(Some(back.join("big.bin"))));
        assert_eq!(w.run(get.clone()).unwrap(), Told::Done(Some(back.join("big (2).bin"))));
        // What was stopped leaves nothing behind, and the connection goes on.
        enough.store(true, Ordering::Release);
        assert!(matches!(w.run(get), Err(Trouble::No(e)) if e.is_empty()));
        enough.store(false, Ordering::Release);
        assert_eq!(std::fs::read_dir(&back).unwrap().count(), 3);
        assert!(matches!(w.run(Cmd::List(join(base, "nothing"))), Err(Trouble::No(_))));
        w.run(Cmd::Rename(join(&there, "empty"), join(&there, "full"))).unwrap();
        w.run(Cmd::Make(join(&there, "new"))).unwrap();
        w.run(Cmd::Remove { path: join(&there, "big.bin"), folder: false }).unwrap();
        let Told::Folder(_, v) = w.run(Cmd::List(there.clone())).unwrap() else { panic!() };
        assert_eq!(v.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["in ner", "new", "full"]);
        w.run(Cmd::Remove { path: there.clone(), folder: true }).unwrap();
        assert!(w.run(Cmd::List(there)).is_err());
    }

    /// With the real other side of SFTP, which Git for Windows brings along, only without a network between.
    #[test]
    fn files_go_there_and_back_over_sftp() {
        let server = Path::new(r"C:\Program Files\Git\usr\lib\ssh\sftp-server.exe");
        if !server.exists() {
            eprintln!("no sftp-server here");
            return;
        }
        let (d, far) = (Dir::new("sftp"), Dir::new("sftp-far"));
        let keep = Mutex::new(None);
        let mut c = Command::new(server);
        c.current_dir(&far.0);
        let mut s = Sftp::start(c, &keep).unwrap();
        let home = s.home().unwrap();
        assert!(home.starts_with('/') && home.contains("smooth-sftp"), "{home}");
        round(&mut s, &home, &d.0);
        drop(s);
        let _ = keep.lock().unwrap().take().unwrap().wait();
        // Somebody who does not speak it.
        let mut c = Command::new("cmd.exe");
        c.args(["/c", "echo no such door 1>&2"]);
        assert!(matches!(Sftp::start(c, &Mutex::new(None)), Err(Trouble::Gone(e)) if e.contains("no such door")));
    }

    /// A small FTP server for one visitor. `old`: one that knows neither `EPSV` nor `MLSD`.
    fn server(root: PathBuf, old: bool) -> u16 {
        let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut second: Option<TcpListener> = None;
            let (mut cwd, mut from) = (String::from("/"), PathBuf::new());
            let local = |p: &str| root.join(p.trim_start_matches('/'));
            s.write_all(b"220-Welcome\r\n220 to nothing\r\n").unwrap();
            loop {
                let mut line = String::new();
                if r.read_line(&mut line).unwrap_or(0) == 0 {
                    return;
                }
                let line = line.trim_end();
                let (order, arg) = line.split_once(' ').unwrap_or((line, ""));
                let ok = |r: std::io::Result<()>| if r.is_ok() { "250 ok".to_string() } else { "550 no".into() };
                let answer = match order {
                    "USER" => "331 and?".into(),
                    "PASS" if arg == "right" => "230 in".into(),
                    "PASS" => "530 wrong".into(),
                    "TYPE" => "200 ok".into(),
                    "PWD" => "257 \"/\" here".into(),
                    "CWD" if local(arg).is_dir() => {
                        cwd = arg.into();
                        "250 ok".into()
                    }
                    "EPSV" | "PASV" if !(old && order == "EPSV") => {
                        let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
                        let p = l.local_addr().unwrap().port();
                        second = Some(l);
                        if order == "EPSV" {
                            format!("229 ok (|||{p}|)")
                        } else {
                            // An address that is somebody else's.
                            format!("227 ok (10,9,8,7,{},{})", p >> 8, p & 255)
                        }
                    }
                    "MLSD" | "LIST" if !(old && order == "MLSD") => {
                        s.write_all(b"150 now\r\n").unwrap();
                        let (mut d, _) = second.take().unwrap().accept().unwrap();
                        for e in std::fs::read_dir(local(&cwd)).unwrap().flatten() {
                            let (m, n) = (e.metadata().unwrap(), e.file_name().into_string().unwrap());
                            let l = if order == "MLSD" {
                                format!("type={};size={};modify=20260102030405; {n}\r\n", if m.is_dir() { "dir" } else { "file" }, m.len())
                            } else {
                                format!("{}rwxr-xr-x 1 a b {} Jan  2 2026 {n}\r\n", if m.is_dir() { 'd' } else { '-' }, m.len())
                            };
                            d.write_all(l.as_bytes()).unwrap();
                        }
                        "226 done".into()
                    }
                    "RETR" | "STOR" => {
                        let f = if order == "RETR" { File::open(local(arg)) } else { File::create(local(arg)) };
                        match f {
                            Ok(mut f) => {
                                s.write_all(b"150 now\r\n").unwrap();
                                let (mut d, _) = second.take().unwrap().accept().unwrap();
                                let r = if order == "RETR" { std::io::copy(&mut f, &mut d) } else { std::io::copy(&mut d, &mut f) };
                                if r.is_ok() {
                                    "226 done".into()
                                } else {
                                    "426 broken".into()
                                }
                            }
                            Err(_) => "550 no".into(),
                        }
                    }
                    "MKD" => ok(std::fs::create_dir(local(arg))),
                    "RMD" => ok(std::fs::remove_dir(local(arg))),
                    "DELE" => ok(std::fs::remove_file(local(arg))),
                    "RNFR" => {
                        from = local(arg);
                        "350 to?".into()
                    }
                    "RNTO" => ok(std::fs::rename(&from, local(arg))),
                    _ => "500 what?".into(),
                };
                if s.write_all(format!("{answer}\r\n").as_bytes()).is_err() {
                    return;
                }
            }
        });
        port
    }
    #[test]
    fn files_go_there_and_back_over_ftp() {
        for old in [false, true] {
            let (d, root) = (Dir::new(if old { "ftp-old" } else { "ftp" }), Dir::new(if old { "root-old" } else { "root" }));
            let host = |port| Host { way: Way::Ftp, host: "127.0.0.1".into(), user: "me".into(), port, ..Default::default() };
            let mut f = Ftp::open(&host(server(root.0.clone(), old)), &Mutex::new(None), |_| Some("right".into())).unwrap();
            assert_eq!(f.home().unwrap(), "/");
            round(&mut f, "/", &d.0);
            assert_eq!((f.machine, f.new_ports), (!old, !old));
            // One order stays one order.
            assert!(matches!(f.remove("/a\r\nDELE /b", false), Err(Trouble::No(_))));
            let wrong = Ftp::open(&host(server(root.0.clone(), old)), &Mutex::new(None), |_| Some("wrong".into()));
            assert!(matches!(wrong, Err(Trouble::Gone(e)) if e == "530 wrong"));
        }
    }
}

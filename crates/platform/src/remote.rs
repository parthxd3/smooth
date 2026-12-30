//! Lines to something that writes text: a program on this computer, one far away, a device on a serial port.
use crate::util::thread;
use crate::Post;
use smooth_core::hosts::{self, Flow, Host, Parity, Way};
use smooth_core::telnet::Telnet;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpStream, ToSocketAddrs};
use std::os::windows::io::{FromRawHandle, OwnedHandle};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::core::*;
use windows::Win32::Devices::Communication::*;
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Console::*;
use windows::Win32::System::Pipes::CreatePipe;
use windows::Win32::System::Threading::*;
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};

#[derive(Clone, Debug, PartialEq)]
pub enum Heard {
    /// It is there. Until then nothing that is typed arrives.
    Open,
    Text(Vec<u8>),
    /// Whether the other side shows what is typed.
    Echo(bool),
    /// It is over, with the number a program ended with, or what went wrong.
    Ended(std::result::Result<u32, String>),
}
enum Say {
    Text(Vec<u8>),
    Size(usize, usize),
}
/// Dropping it hangs up.
pub struct Wire {
    say: Sender<Say>,
    stop: Arc<dyn Fn() + Send + Sync>,
}
impl Wire {
    pub fn write(&self, b: Vec<u8>) {
        if !b.is_empty() {
            let _ = self.say.send(Say::Text(b));
        }
    }
    pub fn resize(&self, cols: usize, rows: usize) {
        let _ = self.say.send(Say::Size(cols, rows));
    }
}
impl Drop for Wire {
    fn drop(&mut self) {
        (self.stop)();
    }
}
struct Sent<T>(T);
unsafe impl<T> Send for Sent<T> {}
unsafe impl<T> Sync for Sent<T> {}

/// A part of OpenSSH, which comes with Windows. Taken from its own place, not from wherever a `ssh` is found first.
pub fn openssh(name: &str) -> Option<PathBuf> {
    let root = PathBuf::from(std::env::var_os("SystemRoot")?);
    let p = root.join("System32").join("OpenSSH").join(name);
    p.is_file().then_some(p)
}

/// Open a line. What it says arrives through `post`, from other threads.
pub fn open(h: &Host, size: (usize, usize), post: Post<Heard>) -> std::result::Result<Wire, String> {
    match h.way {
        Way::Ssh => {
            let ssh = openssh("ssh.exe").ok_or("ssh.exe")?;
            let args = h.ssh().ok_or("ssh")?;
            console(&hosts::command(&ssh.to_string_lossy(), &args), None, size, post).map_err(|e| e.message())
        }
        Way::Local => console(&h.run, std::env::var("USERPROFILE").ok(), size, post).map_err(|e| e.message()),
        Way::Telnet | Way::Raw => Ok(network(h.clone(), size, post)),
        Way::Serial => serial(h, post).map_err(|e| e.message()),
        Way::Sftp | Way::Ftp => Err(String::new()),
    }
}

/// A program that believes to be in a console, whose console is us.
fn console(command: &str, folder: Option<String>, size: (usize, usize), post: Post<Heard>) -> Result<Wire> {
    let coord = |(c, r): (usize, usize)| COORD { X: c.clamp(2, 1000) as i16, Y: r.clamp(1, 1000) as i16 };
    unsafe {
        let (mut hear, mut told, mut to, mut out) = Default::default();
        CreatePipe(&mut hear, &mut to, None, 0)?;
        let (hear, to) = (OwnedHandle::from_raw_handle(hear.0), OwnedHandle::from_raw_handle(to.0));
        CreatePipe(&mut out, &mut told, None, 0)?;
        let (told, out) = (OwnedHandle::from_raw_handle(told.0), OwnedHandle::from_raw_handle(out.0));
        let raw = |h: &OwnedHandle| HANDLE(std::os::windows::io::AsRawHandle::as_raw_handle(h));
        let con = CreatePseudoConsole(coord(size), raw(&hear), raw(&told), 0)?;
        // It has copies of its own.
        drop((hear, told));

        let mut room = 0;
        let _ = InitializeProcThreadAttributeList(None, 1, None, &mut room);
        let mut list = vec![0u8; room];
        let list = LPPROC_THREAD_ATTRIBUTE_LIST(list.as_mut_ptr() as _);
        let mut p = PROCESS_INFORMATION::default();
        let started = InitializeProcThreadAttributeList(Some(list), 1, None, &mut room).and_then(|_| {
            let r = UpdateProcThreadAttribute(list, 0, PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE as usize, Some(con.0 as _), size_of::<HPCON>(), None, None).and_then(|_| {
                let mut s = STARTUPINFOEXW { lpAttributeList: list, ..Default::default() };
                s.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
                // Or it would get those of whoever started us.
                s.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
                let mut line: Vec<u16> = command.encode_utf16().chain([0]).collect();
                let env = environment(&[("TERM", "xterm-256color"), ("COLORTERM", "truecolor")]);
                let dir = folder.map(HSTRING::from);
                CreateProcessW(
                    None,
                    Some(PWSTR(line.as_mut_ptr())),
                    None,
                    None,
                    false,
                    EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT,
                    Some(env.as_ptr() as _),
                    dir.as_ref().map_or(PCWSTR::null(), |d| PCWSTR(d.as_ptr())),
                    &s.StartupInfo,
                    &mut p,
                )
            });
            DeleteProcThreadAttributeList(list);
            r
        });
        if let Err(e) = started {
            ClosePseudoConsole(con);
            return Err(e);
        }
        let _ = CloseHandle(p.hThread);
        let process = OwnedHandle::from_raw_handle(p.hProcess.0);
        let con = Arc::new(Mutex::new(Some(Sent(con))));
        let hang_up: Arc<dyn Fn() + Send + Sync> = {
            let con = con.clone();
            Arc::new(move || {
                let Some(c) = con.lock().unwrap().take() else { return };
                // On older Windows this waits until everything was read.
                thread("hang up", move || ClosePseudoConsole({ c }.0));
            })
        };
        post(Heard::Open);
        let (say, said) = channel();
        {
            let con = con.clone();
            let mut to = std::fs::File::from(to);
            thread("terminal keys", move || {
                for s in said {
                    match s {
                        Say::Text(b) => {
                            if to.write_all(&b).is_err() {
                                return;
                            }
                        }
                        Say::Size(c, r) => {
                            if let Some(con) = con.lock().unwrap().as_ref() {
                                let _ = ResizePseudoConsole(con.0, coord((c, r)));
                            }
                        }
                    }
                }
            });
        }
        let (over, ended) = channel();
        {
            let hang_up = hang_up.clone();
            thread("terminal end", move || {
                let h = raw(&process);
                WaitForSingleObject(h, INFINITE);
                let mut code = 0;
                let _ = GetExitCodeProcess(h, &mut code);
                let _ = over.send(code);
                hang_up();
            });
        }
        thread("terminal", move || {
            listen(std::fs::File::from(out), |b| post(Heard::Text(b)));
            post(Heard::Ended(Ok(ended.recv().unwrap_or(0))));
        });
        Ok(Wire { say, stop: hang_up })
    }
}
fn listen(mut from: impl Read, mut f: impl FnMut(Vec<u8>)) {
    let mut b = vec![0; 64 << 10];
    while let Ok(n) = from.read(&mut b) {
        if n == 0 {
            return;
        }
        f(b[..n].to_vec());
    }
}
/// Ours, with some more, as Windows wants it.
fn environment(more: &[(&str, &str)]) -> Vec<u16> {
    let mut all: Vec<(String, String)> =
        std::env::vars_os().map(|(k, v)| (k.to_string_lossy().into_owned(), v.to_string_lossy().into_owned())).filter(|(k, _)| !more.iter().any(|m| k.eq_ignore_ascii_case(m.0))).collect();
    all.extend(more.iter().map(|(k, v)| (k.to_string(), v.to_string())));
    all.sort_by_key(|(k, _)| k.to_uppercase());
    all.iter().flat_map(|(k, v)| format!("{k}={v}\0").encode_utf16().collect::<Vec<_>>()).chain([0]).collect()
}

/// The first of its addresses that answers.
pub fn reach(host: &str, port: u16) -> std::io::Result<TcpStream> {
    let mut last = std::io::ErrorKind::NotFound.into();
    for a in (host, port).to_socket_addrs()? {
        match TcpStream::connect_timeout(&a, Duration::from_secs(10)) {
            Ok(s) => {
                let _ = s.set_nodelay(true);
                return Ok(s);
            }
            Err(e) => last = e,
        }
    }
    Err(last)
}
fn network(h: Host, size: (usize, usize), post: Post<Heard>) -> Wire {
    let (say, said) = channel();
    let line: Arc<Mutex<Option<TcpStream>>> = Default::default();
    let gone = Arc::new(AtomicBool::new(false));
    let stop = {
        let (line, gone) = (line.clone(), gone.clone());
        Arc::new(move || {
            gone.store(true, Ordering::Release);
            if let Some(s) = line.lock().unwrap().take() {
                let _ = s.shutdown(Shutdown::Both);
            }
        })
    };
    let again = say.clone();
    thread("terminal", move || {
        let s = match reach(&h.host, h.port()) {
            Ok(s) => s,
            Err(e) => return post(Heard::Ended(Err(e.to_string()))),
        };
        let (Ok(mine), Ok(theirs)) = (s.try_clone(), s.try_clone()) else { return };
        *line.lock().unwrap() = Some(mine);
        if gone.load(Ordering::Acquire) {
            return;
        }
        post(Heard::Open);
        let telnet = (h.way == Way::Telnet).then(|| Arc::new(Mutex::new(Telnet::new(size.0, size.1))));
        {
            let telnet = telnet.clone();
            let mut to = theirs;
            thread("terminal keys", move || {
                for s in said {
                    let b = match (s, &telnet) {
                        (Say::Text(b), _) => b,
                        (Say::Size(c, r), Some(t)) => t.lock().unwrap().resize(c, r),
                        _ => continue,
                    };
                    if to.write_all(&b).is_err() {
                        return;
                    }
                }
            });
        }
        let mut echo = None;
        listen(&s, |b| match &telnet {
            None => post(Heard::Text(b)),
            Some(t) => {
                let (text, back, e) = {
                    let mut t = t.lock().unwrap();
                    let (text, back) = t.read(&b);
                    (text, back, t.echoes())
                };
                if !back.is_empty() {
                    let _ = again.send(Say::Text(back));
                }
                if echo != Some(e) {
                    echo = Some(e);
                    post(Heard::Echo(e));
                }
                if !text.is_empty() {
                    post(Heard::Text(text));
                }
            }
        });
        post(Heard::Ended(Ok(0)));
    });
    Wire { say, stop }
}

/// The serial ports there are, with what is behind them: `COM6`, `Silicon Labs CP210x USB to UART Bridge`.
pub fn ports() -> Vec<(String, String)> {
    let mut out = vec![];
    unsafe {
        let Ok(set) = SetupDiGetClassDevsW(Some(&GUID_DEVCLASS_PORTS), None, None, DIGCF_PRESENT) else { return out };
        let mut d = SP_DEVINFO_DATA { cbSize: size_of::<SP_DEVINFO_DATA>() as u32, ..Default::default() };
        for i in 0..256 {
            if SetupDiEnumDeviceInfo(set, i, &mut d).is_err() {
                break;
            }
            let mut b = [0u8; 512];
            if SetupDiGetDeviceRegistryPropertyW(set, &d, SPDRP_FRIENDLYNAME, None, Some(&mut b), None).is_err() {
                continue;
            }
            let name: Vec<u16> = b.chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
            let name = String::from_utf16_lossy(&name);
            // Printers are in the same class.
            if let Some((what, port)) = name.rsplit_once('(').and_then(|(a, b)| Some((a.trim().to_string(), b.strip_suffix(')')?.to_string()))).filter(|p| hosts::com(&p.1).is_some()) {
                out.push((port, what));
            }
        }
        let _ = SetupDiDestroyDeviceInfoList(set);
    }
    out.sort_by_key(|p| hosts::com(&p.0));
    out
}
fn settings(l: &hosts::Line) -> DCB {
    // `DTR_CONTROL_ENABLE`, which is also `RTS_CONTROL_ENABLE`, and `RTS_CONTROL_HANDSHAKE`.
    const ON: u32 = 1;
    const SHAKE: u32 = 2;
    // Bytes as they are; the lines that say “I am here” are on, as every terminal does it.
    let mut bits = 1 | (ON << 4);
    if l.parity != Parity::None {
        bits |= 1 << 1;
    }
    bits |= match l.flow {
        Flow::Wires => 1 << 2 | SHAKE << 12,
        Flow::Signs => 1 << 8 | 1 << 9 | ON << 12,
        Flow::None => ON << 12,
    };
    DCB {
        DCBlength: size_of::<DCB>() as u32,
        BaudRate: l.speed,
        _bitfield: bits,
        XonLim: 2048,
        XoffLim: 512,
        ByteSize: l.bits.clamp(5, 8),
        Parity: match l.parity {
            Parity::None => NOPARITY,
            Parity::Odd => ODDPARITY,
            Parity::Even => EVENPARITY,
        },
        StopBits: if l.stop == 2 { TWOSTOPBITS } else { ONESTOPBIT },
        XonChar: 17,
        XoffChar: 19,
        ..Default::default()
    }
}
struct Port(HANDLE);
unsafe impl Send for Port {}
unsafe impl Sync for Port {}
impl Drop for Port {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}
impl Port {
    /// Reading and writing at the same time needs a clock of its own for each.
    fn wait(&self, start: impl FnOnce(*mut OVERLAPPED) -> Result<()>) -> Result<usize> {
        unsafe {
            let ev = Port(CreateEventW(None, true, false, None)?);
            let mut o = OVERLAPPED { hEvent: ev.0, ..Default::default() };
            if let Err(e) = start(&mut o) {
                if e.code() != ERROR_IO_PENDING.to_hresult() {
                    return Err(e);
                }
            }
            let mut n = 0;
            GetOverlappedResult(self.0, &o, &mut n, true)?;
            Ok(n as usize)
        }
    }
}
fn serial(h: &Host, post: Post<Heard>) -> Result<Wire> {
    let n = hosts::com(&h.line.port).ok_or(Error::from(ERROR_FILE_NOT_FOUND))?;
    unsafe {
        let port = Port(CreateFileW(&HSTRING::from(format!(r"\\.\COM{n}")), (GENERIC_READ | GENERIC_WRITE).0, FILE_SHARE_NONE, None, OPEN_EXISTING, FILE_FLAG_OVERLAPPED, None)?);
        SetCommState(port.0, &settings(&h.line))?;
        // Come back with whatever is there, or wait until something is.
        SetCommTimeouts(
            port.0,
            &COMMTIMEOUTS { ReadIntervalTimeout: u32::MAX, ReadTotalTimeoutMultiplier: u32::MAX, ReadTotalTimeoutConstant: u32::MAX - 1, WriteTotalTimeoutMultiplier: 0, WriteTotalTimeoutConstant: 0 },
        )?;
        let port = Arc::new(port);
        let gone = Arc::new(AtomicBool::new(false));
        let stop = {
            let (port, gone) = (port.clone(), gone.clone());
            Arc::new(move || {
                gone.store(true, Ordering::Release);
                let _ = CancelIoEx(port.0, None);
            })
        };
        post(Heard::Open);
        let (say, said) = channel();
        {
            let port = port.clone();
            thread("terminal keys", move || {
                for s in said {
                    let Say::Text(b) = s else { continue };
                    if port.wait(|o| WriteFile(port.0, Some(&b), None, Some(o))).is_err() {
                        return;
                    }
                }
            });
        }
        thread("terminal", move || {
            let mut b = vec![0u8; 4096];
            loop {
                let at = b.as_mut_ptr();
                match port.wait(|o| ReadFile(port.0, Some(std::slice::from_raw_parts_mut(at, 4096)), None, Some(o))) {
                    _ if gone.load(Ordering::Acquire) => break,
                    Ok(0) => {}
                    Ok(n) => post(Heard::Text(b[..n].to_vec())),
                    // Pulled out.
                    Err(e) => return post(Heard::Ended(Err(e.message()))),
                }
            }
            post(Heard::Ended(Ok(0)));
        });
        Ok(Wire { say, stop })
    }
}

/// The connections somebody has saved in PuTTY.
pub fn putty() -> Vec<Host> {
    use crate::util::{reg_keys, reg_text, reg_u32};
    use windows::Win32::System::Registry::HKEY_CURRENT_USER;
    const P: &str = r"Software\SimonTatham\PuTTY\Sessions";
    reg_keys(HKEY_CURRENT_USER, P)
        .iter()
        .filter_map(|k| {
            let path = format!(r"{P}\{k}");
            hosts::from_putty(k, |v| reg_text(HKEY_CURRENT_USER, &path, v).or_else(|| reg_u32(HKEY_CURRENT_USER, &path, v).map(|n| n.to_string())))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{Ipv4Addr, TcpListener};
    use std::time::Instant;
    type Ear = Arc<Mutex<Vec<Heard>>>;
    fn ear() -> (Ear, Post<Heard>) {
        let v: Ear = Default::default();
        let w = v.clone();
        (v, Arc::new(move |h| w.lock().unwrap().push(h)))
    }
    fn text(v: &Ear) -> String {
        let b: Vec<u8> = v.lock().unwrap().iter().flat_map(|h| if let Heard::Text(b) = h { b.clone() } else { vec![] }).collect();
        String::from_utf8_lossy(&b).into_owned()
    }
    fn until(what: &str, f: impl Fn() -> bool) {
        let t = Instant::now();
        while !f() {
            assert!(t.elapsed() < Duration::from_secs(15), "{what}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    fn local(run: &str) -> Host {
        Host { way: Way::Local, run: run.into(), ..Default::default() }
    }

    #[test]
    fn a_program_runs_in_it() {
        let (v, post) = ear();
        let w = open(&local("cmd.exe /q /k prompt $g"), (90, 20), post).unwrap();
        until("prompt", || text(&v).contains('>'));
        w.write(b"echo %TERM%-%COLORTERM%\r".to_vec());
        until("answer", || text(&v).contains("xterm-256color-truecolor"));
        w.resize(50, 10);
        w.write(b"mode con\r".to_vec());
        until("size", || text(&v).contains("50") && text(&v).contains("10"));
        w.write(b"exit 7\r".to_vec());
        until("end", || v.lock().unwrap().last() == Some(&Heard::Ended(Ok(7))));
    }
    #[test]
    fn hanging_up_ends_it() {
        let (v, post) = ear();
        let w = open(&local("cmd.exe"), (80, 24), post).unwrap();
        until("prompt", || text(&v).contains('>'));
        drop(w);
        until("end", || matches!(v.lock().unwrap().last(), Some(Heard::Ended(_))));
        assert!(open(&local("no-such-program.exe"), (80, 24), ear().1).is_err());
    }
    #[test]
    fn telnet_agrees_and_talks() {
        let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = l.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            s.write_all(&[255, 251, 1, 255, 253, 31, b'h', b'i']).unwrap();
            let mut b = vec![0; 3 + 3 + 9 + 2];
            s.read_exact(&mut b).unwrap();
            b
        });
        let (v, post) = ear();
        let h = Host { way: Way::Telnet, host: "127.0.0.1".into(), port, ..Default::default() };
        let w = open(&h, (80, 24), post).unwrap();
        until("text", || text(&v) == "hi");
        w.write(b"ok".to_vec());
        assert_eq!(server.join().unwrap(), [&[255, 253, 1, 255, 251, 31, 255, 250, 31, 0, 80, 0, 24, 255, 240][..], b"ok"].concat());
        until("end", || v.lock().unwrap().last() == Some(&Heard::Ended(Ok(0))));
        assert!(v.lock().unwrap().contains(&Heard::Echo(true)));
        // Nobody there any more.
        let (v, post) = ear();
        let _w = open(&h, (80, 24), post).unwrap();
        until("nobody", || matches!(v.lock().unwrap().last(), Some(Heard::Ended(Err(_)))));
    }
    #[test]
    fn serial_ports_are_set_as_asked() {
        let l = hosts::Line { port: "COM1".into(), speed: 9600, bits: 7, stop: 2, parity: Parity::Even, flow: Flow::Wires };
        let d = settings(&l);
        assert_eq!((d.BaudRate, d.ByteSize, d.StopBits, d.Parity), (9600, 7, TWOSTOPBITS, EVENPARITY));
        assert_eq!(d._bitfield, 1 | 2 | 4 | 1 << 4 | 2 << 12);
        assert_eq!(settings(&hosts::Line::default())._bitfield, 1 | 1 << 4 | 1 << 12);
        // The list can be read, whatever is in it.
        assert!(ports().iter().all(|p| hosts::com(&p.0).is_some()));
        let none = Host { way: Way::Serial, line: hosts::Line { port: "COM250".into(), ..Default::default() }, ..Default::default() };
        assert!(open(&none, (80, 24), ear().1).is_err());
    }
}

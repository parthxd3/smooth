//! Connections that are kept: where to, as whom, and how.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Way {
    #[default]
    Ssh,
    Sftp,
    Ftp,
    Telnet,
    Raw,
    Serial,
    /// A program on this computer.
    Local,
}
impl Way {
    pub const ALL: [Way; 7] = [Way::Ssh, Way::Sftp, Way::Ftp, Way::Telnet, Way::Raw, Way::Serial, Way::Local];
    pub fn name(self) -> &'static str {
        ["SSH", "SFTP", "FTP", "Telnet", "TCP", "Serial", "This computer"][self as usize]
    }
    pub fn port(self) -> u16 {
        match self {
            Way::Ssh | Way::Sftp => 22,
            Way::Ftp => 21,
            Way::Telnet => 23,
            _ => 0,
        }
    }
    /// It shows files, not a terminal.
    pub fn files(self) -> bool {
        matches!(self, Way::Sftp | Way::Ftp)
    }
    pub fn network(self) -> bool {
        !matches!(self, Way::Serial | Way::Local)
    }
    /// Everybody on the way can read along.
    pub fn open(self) -> bool {
        matches!(self, Way::Ftp | Way::Telnet | Way::Raw)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Parity {
    #[default]
    None,
    Odd,
    Even,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Flow {
    #[default]
    None,
    /// RTS and CTS.
    Wires,
    /// XON and XOFF.
    Signs,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Line {
    pub port: String,
    pub speed: u32,
    pub bits: u8,
    pub stop: u8,
    pub parity: Parity,
    pub flow: Flow,
}
impl Default for Line {
    fn default() -> Self {
        Line { port: String::new(), speed: 115_200, bits: 8, stop: 1, parity: Parity::None, flow: Flow::None }
    }
}
impl Line {
    /// `115200 8N1`
    pub fn short(&self) -> String {
        format!("{} {}{}{}", self.speed, self.bits, ["N", "O", "E"][self.parity as usize], self.stop)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Host {
    pub name: String,
    pub way: Way,
    pub host: String,
    /// 0: the usual one.
    pub port: u16,
    pub user: String,
    /// A file with a private key.
    pub key: String,
    /// Another computer to go through, as `user@host:port`.
    pub jump: String,
    /// Doors through the connection: `L8080:localhost:80`, `R…`, `D1080`.
    pub tunnels: Vec<String>,
    pub line: Line,
    /// What to start, for [`Way::Local`].
    pub run: String,
    /// Show what is typed, for devices that do not.
    pub echo: bool,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hosts {
    pub hosts: Vec<Host>,
    /// Size of the text in the terminal.
    pub size: f32,
}

/// Neither an option nor a way out of the line it is put in. Programs read what begins with a dash as an order.
fn harmless(s: &str) -> bool {
    !s.starts_with('-') && !s.chars().any(|c| c.is_control() || c.is_whitespace() || "\"'`$;&|<>(){}\\,%^!*".contains(c))
}

impl Host {
    pub fn port(&self) -> u16 {
        if self.port == 0 {
            self.way.port()
        } else {
            self.port
        }
    }
    pub fn title(&self) -> String {
        if !self.name.is_empty() {
            return self.name.clone();
        }
        self.address()
    }
    /// Where it goes, in one line.
    pub fn address(&self) -> String {
        match self.way {
            Way::Serial => format!("{} {}", self.line.port, self.line.short()),
            Way::Local => self.run.clone(),
            _ => {
                let user = if self.user.is_empty() { String::new() } else { format!("{}@", self.user) };
                let host = if self.host.contains(':') { format!("[{}]", self.host) } else { self.host.clone() };
                let port = if self.port() == self.way.port() { String::new() } else { format!(":{}", self.port()) };
                format!("{user}{host}{port}")
            }
        }
    }
    /// Whether it can be tried like this.
    pub fn ready(&self) -> bool {
        match self.way {
            Way::Serial => com(&self.line.port).is_some() && self.line.speed > 0,
            Way::Local => !self.run.trim().is_empty(),
            _ => {
                let user = self.user.is_empty() || harmless(&self.user) || self.way == Way::Ftp;
                !self.host.is_empty() && harmless(&self.host) && user && (self.jump.is_empty() || jump(&self.jump)) && self.port() > 0
            }
        }
    }
    /// What `ssh` is told. Nothing of it can be taken for another option.
    pub fn ssh(&self) -> Option<Vec<String>> {
        if !matches!(self.way, Way::Ssh | Way::Sftp) || !self.ready() {
            return None;
        }
        let mut v: Vec<String> = ["-o", "ServerAliveInterval=30", "-o", "ServerAliveCountMax=4", "-p"].map(String::from).to_vec();
        v.push(self.port().to_string());
        if !self.user.is_empty() {
            v.extend(["-l".into(), self.user.clone()]);
        }
        if !self.key.is_empty() {
            v.extend(["-i".into(), self.key.clone(), "-o".into(), "IdentitiesOnly=yes".into()]);
        }
        if !self.jump.is_empty() {
            v.extend(["-J".into(), self.jump.clone()]);
        }
        if self.way == Way::Sftp {
            v.push("-s".into());
        } else {
            for t in &self.tunnels {
                let (kind, rest) = tunnel(t)?;
                v.extend([format!("-{kind}"), rest]);
            }
        }
        v.extend(["--".into(), self.host.clone()]);
        if self.way == Way::Sftp {
            v.push("sftp".into());
        }
        Some(v)
    }
}
/// `COM3`, and nothing else that Windows would open under such a name.
pub fn com(s: &str) -> Option<u32> {
    let n = s.trim().to_uppercase().strip_prefix("COM")?.parse().ok()?;
    (1..=256).contains(&n).then_some(n)
}
fn jump(s: &str) -> bool {
    s.split(',').all(|p| !p.is_empty() && harmless(p))
}
/// `L8080:localhost:80` as option and value.
pub fn tunnel(s: &str) -> Option<(char, String)> {
    let s = s.trim();
    let kind = s.chars().next()?.to_ascii_uppercase();
    let rest = s[kind.len_utf8()..].trim();
    let parts: Vec<&str> = rest.split(':').collect();
    let port = |s: &str| s.parse::<u16>().is_ok_and(|n| n > 0);
    let good = harmless(rest)
        && match (kind, &parts[..]) {
            ('D', [p]) | ('D', [_, p]) => port(p),
            ('L' | 'R', [p, h, q]) | ('L' | 'R', [_, p, h, q]) => port(p) && !h.is_empty() && port(q),
            _ => false,
        };
    good.then(|| (kind, rest.to_string()))
}

/// What somebody types to connect at once: `ssh root@10.0.0.1:2222`, `ssh -p 2222 root@host`, `ftp://host`, `com3 9600`.
pub fn read(s: &str) -> Option<Host> {
    let s = s.trim();
    let mut h = Host::default();
    let (first, rest) = s.split_once("://").or_else(|| s.split_once(char::is_whitespace)).map_or((s, ""), |(a, b)| (a, b.trim()));
    if com(first).is_some() {
        h.way = Way::Serial;
        h.line.port = first.to_uppercase();
        if !rest.is_empty() {
            h.line.speed = rest.parse().ok()?;
        }
        return Some(h);
    }
    let mut to = rest;
    h.way = match first.to_lowercase().as_str() {
        "ssh" => Way::Ssh,
        "sftp" => Way::Sftp,
        "ftp" => Way::Ftp,
        "telnet" => Way::Telnet,
        "tcp" | "raw" => Way::Raw,
        _ => {
            to = s;
            Way::Ssh
        }
    };
    let mut place = None;
    let mut words = to.split_whitespace();
    while let Some(w) = words.next() {
        match w {
            "-p" | "-P" => h.port = words.next()?.parse().ok()?,
            "-l" => h.user = words.next()?.into(),
            "-i" => h.key = words.next()?.into(),
            _ if w.starts_with('-') => return None,
            _ if place.is_none() => place = Some(w),
            // `telnet host 2323`
            _ if h.way != Way::Ssh => h.port = w.parse().ok()?,
            _ => return None,
        }
    }
    let place = place?.trim_end_matches('/');
    let at = match place.rsplit_once('@') {
        Some((u, a)) => {
            // A password in an address would stay on the screen and in the file.
            h.user = u.split(':').next()?.into();
            a
        }
        None => place,
    };
    let (host, port) = match at.strip_prefix('[') {
        Some(a) => a.split_once(']').map(|(h, p)| (h, p.strip_prefix(':')))?,
        None if at.matches(':').count() == 1 => at.split_once(':').map(|(h, p)| (h, Some(p)))?,
        None => (at, None),
    };
    h.host = host.into();
    if let Some(p) = port {
        h.port = p.parse().ok()?;
    }
    h.ready().then_some(h)
}

/// A connection saved by PuTTY. `get` gives its values, numbers as text. `None` for what cannot be used here.
pub fn from_putty(name: &str, get: impl Fn(&str) -> Option<String>) -> Option<Host> {
    let text = |k: &str| get(k).unwrap_or_default().trim().to_string();
    let num = |k: &str| get(k).and_then(|v| v.parse::<u32>().ok());
    let mut h = Host { name: percent(name), ..Default::default() };
    h.way = match text("Protocol").as_str() {
        "ssh" | "" => Way::Ssh,
        "telnet" => Way::Telnet,
        "raw" => Way::Raw,
        "serial" => Way::Serial,
        _ => return None,
    };
    if h.way == Way::Serial {
        h.line = Line {
            port: text("SerialLine").to_uppercase(),
            speed: num("SerialSpeed").unwrap_or(9600),
            bits: num("SerialDataBits").filter(|n| (5..=8).contains(n)).unwrap_or(8) as u8,
            // Kept in halves.
            stop: if num("SerialStopHalfbits").unwrap_or(2) > 2 { 2 } else { 1 },
            parity: match num("SerialParity") {
                Some(1) => Parity::Odd,
                Some(2) => Parity::Even,
                _ => Parity::None,
            },
            flow: match num("SerialFlowControl") {
                Some(1) => Flow::Signs,
                Some(2) => Flow::Wires,
                _ => Flow::None,
            },
        };
    } else {
        let host = text("HostName");
        let (user, host) = host.rsplit_once('@').map_or((text("UserName"), host.clone()), |(u, h)| (u.into(), h.into()));
        (h.user, h.host) = (user, host);
        h.port = num("PortNumber").and_then(|n| u16::try_from(n).ok()).filter(|p| *p != h.way.port()).unwrap_or(0);
        // The kind of file PuTTY has for keys is read by nobody else.
        h.key = Some(text("PublicKeyFile")).filter(|k| !k.to_lowercase().ends_with(".ppk")).unwrap_or_default();
    }
    h.ready().then_some(h)
}
fn percent(s: &str) -> String {
    let b = s.as_bytes();
    let (mut out, mut i) = (vec![], 0);
    while i < b.len() {
        match b.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok()).filter(|_| b[i] == b'%') {
            Some(v) => {
                out.push(v);
                i += 3;
            }
            None => {
                out.push(b[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Arguments as one line, the way Windows programs take it apart again.
pub fn command(program: &str, args: &[String]) -> String {
    let mut out = format!("\"{program}\"");
    for a in args {
        out.push(' ');
        if !a.is_empty() && !a.contains([' ', '\t', '"']) {
            out += a;
            continue;
        }
        out.push('"');
        let mut slashes = 0;
        for c in a.chars() {
            match c {
                '\\' => slashes += 1,
                '"' => {
                    out.extend(std::iter::repeat_n('\\', slashes * 2 + 1));
                    out.push('"');
                    slashes = 0;
                    continue;
                }
                _ => {
                    out.extend(std::iter::repeat_n('\\', slashes));
                    slashes = 0;
                    out.push(c);
                    continue;
                }
            }
        }
        out.extend(std::iter::repeat_n('\\', slashes * 2));
        out.push('"');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn addr(s: &str) -> Option<(Way, String)> {
        read(s).map(|h| (h.way, h.address()))
    }
    #[test]
    fn what_is_typed_is_understood() {
        let is = |s: &str, w: Way, a: &str| assert_eq!(addr(s), Some((w, a.into())), "{s}");
        is("root@10.0.0.1", Way::Ssh, "root@10.0.0.1");
        is("ssh -p 2222 root@host", Way::Ssh, "root@host:2222");
        is("ssh root@host:22", Way::Ssh, "root@host");
        is("ftp://me:secret@files.example/", Way::Ftp, "me@files.example");
        is("telnet host 2323", Way::Telnet, "host:2323");
        is("sftp a@[fe80::1]:23", Way::Sftp, "a@[fe80::1]:23");
        is("com3 9600", Way::Serial, "COM3 9600 8N1");
        is("COM12", Way::Serial, "COM12 115200 8N1");
        for s in ["", "ssh", "ssh -oProxyCommand=calc host", "raw host", "com3 fast", "host two", "a@-oProxyCommand=calc", "host;calc"] {
            assert_eq!(addr(s), None, "{s}");
        }
    }
    #[test]
    fn ssh_is_told_nothing_else() {
        let mut h = read("ssh root@host:2222").unwrap();
        h.key = r"C:\Users\Jo Doe\.ssh\id".into();
        h.tunnels = vec!["L8080:localhost:80".into(), "d 1080".into()];
        let v = h.ssh().unwrap();
        assert_eq!(v[4..], ["-p", "2222", "-l", "root", "-i", r"C:\Users\Jo Doe\.ssh\id", "-o", "IdentitiesOnly=yes", "-L", "8080:localhost:80", "-D", "1080", "--", "host"].map(String::from));
        h.way = Way::Sftp;
        assert!(h.ssh().unwrap().ends_with(&["-s", "--", "host", "sftp"].map(String::from)));
        // A name must not become an order, wherever it came from.
        for bad in ["-oProxyCommand=calc", "a b", "a\"b", "$(x)", "a\nb"] {
            assert_eq!(Host { host: bad.into(), ..h.clone() }.ssh(), None);
            assert_eq!(Host { user: bad.into(), ..h.clone() }.ssh(), None);
            assert_eq!(Host { jump: bad.into(), ..h.clone() }.ssh(), None);
        }
        assert_eq!(["L80:a:0", "X1:a:1", "L1:-oX:1:2:3", "", "L", "é"].map(tunnel), [None, None, None, None, None, None]);
    }
    #[test]
    fn putty_comes_along() {
        let from = |v: &[(&str, &str)]| {
            let m: std::collections::HashMap<String, String> = v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
            from_putty("My%20server", move |k| m.get(k).cloned())
        };
        let h = from(&[("Protocol", "ssh"), ("HostName", "root@10.0.0.5"), ("PortNumber", "2222"), ("PublicKeyFile", r"C:\k.ppk")]).unwrap();
        assert_eq!((h.title().as_str(), h.address().as_str(), h.key.as_str()), ("My server", "root@10.0.0.5:2222", ""));
        let h = from(&[("Protocol", "serial"), ("SerialLine", "com6"), ("SerialSpeed", "9600"), ("SerialStopHalfbits", "4"), ("SerialParity", "2"), ("SerialFlowControl", "1")]).unwrap();
        assert_eq!((h.address().as_str(), h.line.flow), ("COM6 9600 8E2", Flow::Signs));
        assert_eq!(from(&[("Protocol", "ssh"), ("HostName", "")]), None);
        assert_eq!(from(&[("Protocol", "rlogin"), ("HostName", "x")]), None);
    }
    #[test]
    fn arguments_survive_the_way() {
        let v = [r"a", r"b c", r#"d"e"#, r"f g\", r"h\i", ""].map(String::from);
        assert_eq!(command(r"C:\x y\ssh.exe", &v), r#""C:\x y\ssh.exe" a "b c" "d\"e" "f g\\" h\i """#);
    }
    #[test]
    fn a_file_from_before_still_works() {
        let h: Hosts = serde_json::from_str(r#"{"hosts":[{"name":"x","way":"serial","line":{"port":"COM4"}}]}"#).unwrap();
        assert_eq!(h.hosts[0].address(), "COM4 115200 8N1");
    }
}

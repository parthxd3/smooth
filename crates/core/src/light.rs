//! The lights of the computer: what colour each of them has at a moment, and the words the hardware understands.
//! The formats were learned from the documentation of OpenRGB and its drivers (GPL-2.0-or-later) and from Razer's own.
use serde::{Deserialize, Serialize};

pub type Rgb = [u8; 3];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Effect {
    #[default]
    Static,
    Breathing,
    /// All of it through the colours of the rainbow.
    Cycle,
    /// The rainbow moves along.
    Wave,
    /// From one colour to the other and back, moving along.
    Gradient,
    Comet,
    Twinkle,
    Fire,
    /// With the sound of the player.
    Music,
    /// Green while the processor rests, red when it is busy.
    Load,
    /// What is on the screen.
    Screen,
}
impl Effect {
    pub const ALL: [Effect; 11] =
        [Effect::Static, Effect::Breathing, Effect::Cycle, Effect::Wave, Effect::Gradient, Effect::Comet, Effect::Twinkle, Effect::Fire, Effect::Music, Effect::Load, Effect::Screen];
    /// Does it change by itself?
    pub fn moves(self) -> bool {
        self != Effect::Static
    }
    /// Which of the two colours it uses.
    pub fn colours(self) -> usize {
        match self {
            Effect::Static | Effect::Breathing => 1,
            Effect::Gradient | Effect::Comet | Effect::Twinkle | Effect::Music => 2,
            Effect::Cycle | Effect::Wave | Effect::Fire | Effect::Load | Effect::Screen => 0,
        }
    }
    pub fn has_speed(self) -> bool {
        !matches!(self, Effect::Static | Effect::Music | Effect::Load | Effect::Screen)
    }
    /// The time in milliseconds after which it looks different.
    pub fn pace(self) -> u64 {
        match self {
            Effect::Load => 500,
            Effect::Screen => 100,
            _ => 50,
        }
    }
    pub fn has_direction(self) -> bool {
        matches!(self, Effect::Wave | Effect::Gradient | Effect::Comet)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub effect: Effect,
    pub first: Rgb,
    pub second: Rgb,
    /// 1 to 10.
    pub speed: u8,
    /// 0 to 100.
    pub brightness: u8,
    pub reverse: bool,
}
impl Look {
    /// How often it goes round in a second.
    pub fn rate(&self) -> f32 {
        0.03 * 1.35f32.powi(self.speed.clamp(1, 10) as i32 - 1)
    }
}
/// A look that is ready to be used. Colours as `#rrggbb`; an empty one is that of the desktop.
pub struct Scene {
    pub effect: Effect,
    pub first: &'static str,
    pub second: &'static str,
    pub speed: u8,
}
const fn scene(effect: Effect, first: &'static str, second: &'static str, speed: u8) -> Scene {
    Scene { effect, first, second, speed }
}
/// Like the desktop, calm, sea, sunset, forest, fireplace, night, neon, rainbow, white.
pub const SCENES: [Scene; 10] = [
    scene(Effect::Static, "", "", 4),
    scene(Effect::Breathing, "", "", 2),
    scene(Effect::Gradient, "#0040ff", "#00ffc8", 3),
    scene(Effect::Gradient, "#ff3c00", "#ff0078", 3),
    scene(Effect::Gradient, "#00ff3c", "#8cff00", 2),
    scene(Effect::Fire, "", "", 4),
    scene(Effect::Twinkle, "#1e3cff", "#8c5aff", 3),
    scene(Effect::Comet, "#ff00c8", "#00c8ff", 6),
    scene(Effect::Wave, "", "", 4),
    scene(Effect::Static, "#ffffff", "", 4),
];
/// What the effects feel of the computer.
#[derive(Clone, Debug, Default)]
pub struct Feel {
    /// How often it has gone round.
    pub turns: f64,
    /// Both from 0 to 1.
    pub sound: f32,
    pub load: f32,
    /// From left to right.
    pub screen: Vec<Rgb>,
    /// How much of a notification is still to be seen.
    pub flash: f32,
}

/// A colour of the rainbow, where 1 is all the way round.
pub fn hue(h: f32) -> Rgb {
    let part = |o: f32| {
        let k = (o + h.rem_euclid(1.0) * 6.0).rem_euclid(6.0);
        ((1.0 - k.min(4.0 - k).clamp(0.0, 1.0)) * 255.0).round() as u8
    };
    [part(5.0), part(3.0), part(1.0)]
}
fn scale(c: Rgb, k: f32) -> Rgb {
    c.map(|v| (v as f32 * k.clamp(0.0, 1.0)).round() as u8)
}
pub fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    std::array::from_fn(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).round() as u8)
}
/// Colours made for a screen look washed out on a lamp. The same hue, as strong as it gets.
pub fn vivid(c: Rgb) -> Rgb {
    let (low, high) = (c.iter().copied().min().unwrap_or(0) as f32, c.iter().copied().max().unwrap_or(0) as f32);
    if high - low < 12.0 {
        // A grey has no hue. It becomes white.
        return if high < 1.0 { c } else { [255; 3] };
    }
    c.map(|v| ((v as f32 - low * 0.85) / (high - low * 0.85) * 255.0).round() as u8)
}
/// The next hue but one, for those who chose only one colour. White goes with blue.
pub fn partner(c: Rgb) -> Rgb {
    if c.iter().max() == c.iter().min() {
        return [0, 80, 255];
    }
    vivid(mix(c, [c[2], c[0], c[1]], 0.5))
}
/// A number from 0 to 1 that looks like chance and is always the same.
fn chance(a: u32, b: u32) -> f32 {
    let mut x = a.wrapping_mul(0x9E37_79B1) ^ b.wrapping_mul(0x85EB_CA77);
    x = (x ^ x >> 15).wrapping_mul(0x2C1B_3C6D);
    x = (x ^ x >> 12).wrapping_mul(0x297A_2D39);
    ((x ^ x >> 15) & 0xFFFF) as f32 / 65535.0
}
fn round(t: f32) -> f32 {
    0.5 - 0.5 * (t * std::f32::consts::TAU).cos()
}

/// The colour of lamp `n`, which is at `at` between the left end, 0, and the right end, 1.
pub fn colour(l: &Look, f: &Feel, n: u32, at: f32) -> Rgb {
    let turn = f.turns.fract() as f32;
    let whole = (f.turns.max(0.0) as u64 & 0xFFFF_FFFF) as u32;
    let way = if l.reverse { at } else { 1.0 - at };
    let c = match l.effect {
        Effect::Static => l.first,
        Effect::Breathing => scale(l.first, 0.04 + 0.96 * round(turn).powf(1.6)),
        Effect::Cycle => hue(turn),
        Effect::Wave => hue(turn + way),
        Effect::Gradient => mix(l.first, l.second, round(turn + way * 0.75)),
        Effect::Comet => {
            // It leaves on one side before it comes back on the other.
            let behind = (turn * 1.5 - (1.0 - way)).rem_euclid(1.5);
            mix(scale(l.second, 0.12), l.first, (1.0 - behind / 0.45).max(0.0).powf(1.8))
        }
        Effect::Twinkle => {
            // Each lamp has a time of its own, and every time it lights up it is another one's turn.
            let own = turn + chance(n, 1);
            let time = whole.wrapping_add(own as u32);
            let bright = round((own.fract() * 1.6).min(1.0)).powi(2) * if chance(n, time.wrapping_add(7)) > 0.35 { 1.0 } else { 0.15 };
            scale(if chance(time, n.wrapping_add(3)) > 0.5 { l.first } else { l.second }, 0.06 + 0.94 * bright)
        }
        Effect::Fire => {
            // Two flickers of different length on top of each other.
            let flicker = |fast: f64, seed: u32| {
                let t = f.turns * fast;
                let (i, k) = ((t.max(0.0) as u64 & 0xFFFF_FFFF) as u32, t.fract() as f32);
                let (a, b) = (chance(i, n * 31 + seed), chance(i.wrapping_add(1), n * 31 + seed));
                a + (b - a) * k
            };
            let heat = flicker(17.0, 1) * 0.6 + flicker(41.0, 2) * 0.4;
            scale(mix([255, 30, 0], [255, 140, 10], heat), 0.35 + 0.65 * heat)
        }
        Effect::Music => scale(mix(l.second, l.first, f.sound), 0.08 + 0.92 * f.sound.clamp(0.0, 1.0)),
        Effect::Load => {
            let x = f.load.clamp(0.0, 1.0);
            if x < 0.5 {
                mix([0, 255, 60], [255, 190, 0], x * 2.0)
            } else {
                mix([255, 190, 0], [255, 0, 0], x * 2.0 - 1.0)
            }
        }
        Effect::Screen => match f.screen.len() {
            0 => [0; 3],
            len => f.screen[((at.clamp(0.0, 1.0) * len as f32) as usize).min(len - 1)],
        },
    };
    let c = scale(c, l.brightness.min(100) as f32 / 100.0);
    if f.flash > 0.0 {
        mix(c, [255; 3], round(f.flash * 2.0) * 0.9)
    } else {
        c
    }
}
/// Where `n` lamps in a row are.
pub fn row(n: usize) -> Vec<f32> {
    (0..n).map(|i| (i as f32 + 0.5) / n.max(1) as f32).collect()
}

/// Lights on motherboards by Gigabyte, spoken to in reports of 64 bytes.
pub mod board {
    use super::Rgb;
    pub const REPORT: u8 = 0xCC;
    pub type Packet = [u8; 64];
    /// As many lamps as fit into one packet.
    pub const PER_PACKET: usize = 19;

    pub fn short(a: u8, b: u8, c: u8) -> Packet {
        let mut p = [0; 64];
        p[..4].copy_from_slice(&[REPORT, a, b, c]);
        p
    }
    /// One zone in one colour. It shows once it is applied.
    pub fn zone(n: u8, c: Rgb) -> Packet {
        let mut p = short(0x20 + n, 0, 0);
        p[2..6].copy_from_slice(&(1u32 << n).to_le_bytes());
        p[11] = 1;
        p[12] = 0xFF;
        p[14..17].copy_from_slice(&[c[2], c[1], c[0]]);
        p
    }
    pub fn apply(zones: u32) -> Packet {
        let mut p = short(0x28, 0, 0);
        p[2..6].copy_from_slice(&zones.to_le_bytes());
        p
    }
    /// Which of the two strips are given their colours lamp by lamp, one bit for each.
    pub fn by_lamp(strips: u8) -> Packet {
        short(0x32, strips & 3, 0)
    }
    /// How long the strips may be, in steps of the chip.
    pub fn lengths(n: [usize; 2]) -> Packet {
        let step = |n: usize| match n {
            0..=32 => 0u8,
            33..=64 => 1,
            _ => 2,
        };
        short(0x34, step(n[1]) << 4 | step(n[0]), 0)
    }
    /// All lamps of a strip, `order` being where red, green and blue go.
    pub fn strip(n: usize, colours: &[Rgb], order: [usize; 3]) -> Vec<Packet> {
        colours
            .chunks(PER_PACKET)
            .enumerate()
            .map(|(i, part)| {
                let mut p = [0; 64];
                p[..2].copy_from_slice(&[REPORT, 0x58 + n as u8]);
                p[2..4].copy_from_slice(&((i * PER_PACKET * 3) as u16).to_le_bytes());
                p[4] = part.len() as u8 * 3;
                for (k, c) in part.iter().enumerate() {
                    for (at, v) in order.iter().zip(c) {
                        p[5 + k * 3 + at] = *v;
                    }
                }
                p
            })
            .collect()
    }
    #[derive(Clone, Debug, PartialEq)]
    pub struct Info {
        pub chip: String,
        pub orders: [[usize; 3]; 2],
        /// It also listens to the lighting of Windows, and has to be told not to.
        pub lamp_array: bool,
    }
    /// What the chip says about itself. `None` if that is not what this is.
    pub fn info(p: &[u8]) -> Option<Info> {
        if p.len() < 64 || p[0] != REPORT || p[1..].iter().all(|b| *b == 0) {
            return None;
        }
        let chip: String = p[12..40].iter().take_while(|b| **b != 0).filter(|b| (0x20..0x7F).contains(*b)).map(|b| *b as char).collect();
        let order = |at: usize| {
            let o = [p[at + 2], p[at + 1], p[at]].map(usize::from);
            let mut s = o;
            s.sort();
            // Most strips there are take green first.
            if s == [0, 1, 2] {
                o
            } else {
                [1, 0, 2]
            }
        };
        Some(Info { chip, orders: [order(44), order(48)], lamp_array: p[11] & 2 != 0 })
    }
}

/// Lights on graphics cards by Gigabyte, eight bytes at a time.
pub mod card {
    use super::{Effect, Rgb};
    pub const ADDRESS: u8 = 0x71;
    pub const ZONES: usize = 5;
    /// The question whether there is such a thing at that address.
    pub const ASK: [u8; 8] = [0xAB, 0, 0, 0, 0, 0, 0, 0];
    /// Some buses only repeat what they hear.
    pub fn is_it(answer: &[u8]) -> bool {
        answer.len() >= 4 && answer[0] == 0xAB && answer[1..4] != [0xAB; 3] && answer[1..4] != [0; 3]
    }
    /// Cards that are known to have it, as device and subsystem. Nothing is sent to any other.
    const KNOWN: [(u16, u16); 34] = [
        (0x2684, 0x40BF),
        (0x2684, 0x40C0),
        (0x2684, 0x40E4),
        (0x2704, 0x40BC),
        (0x2704, 0x40BD),
        (0x2704, 0x40BE),
        (0x2704, 0x40C5),
        (0x2705, 0x4136),
        (0x2705, 0x413C),
        (0x2705, 0x414E),
        (0x2709, 0x412B),
        (0x2782, 0x40BB),
        (0x2782, 0x40C6),
        (0x2782, 0x40C9),
        (0x2782, 0x40CA),
        (0x2782, 0x40D2),
        (0x2782, 0x40DF),
        (0x2782, 0x40EC),
        (0x2782, 0x4100),
        (0x2783, 0x4138),
        (0x2783, 0x4139),
        (0x2783, 0x413A),
        (0x2783, 0x4148),
        (0x2786, 0x40C6),
        (0x2786, 0x40E6),
        (0x2786, 0x40ED),
        (0x2786, 0x412B),
        (0x2B85, 0x416E),
        (0x2B85, 0x4199),
        (0x2B87, 0x416F),
        (0x2B87, 0x4188),
        (0x2C02, 0x4176),
        (0x2C02, 0x4178),
        (0x2C02, 0x418C),
    ];
    /// `device` and `sub` as the driver gives them: the number above, the maker below.
    pub fn known(device: u32, sub: u32) -> bool {
        device & 0xFFFF == 0x10DE && sub & 0xFFFF == 0x1458 && KNOWN.contains(&((device >> 16) as u16, (sub >> 16) as u16))
    }
    /// What the card can do by itself, so that nobody has to talk to it all the time.
    pub fn own(e: Effect) -> Option<u8> {
        match e {
            Effect::Static => Some(1),
            Effect::Breathing => Some(2),
            Effect::Cycle => Some(3),
            _ => None,
        }
    }
    pub fn packets(mode: u8, speed: u8, c: Rgb) -> Vec<[u8; 8]> {
        let speed = (speed.clamp(1, 10) - 1) * 5 / 9;
        let mut out = vec![];
        for z in 0..ZONES as u8 {
            out.push([0x88, mode, speed, 0x63, 0, z + 1, 0, 0]);
            let [r, g, b] = c;
            match z {
                // The colours of the first two go together.
                _ if mode == 3 => {}
                0 | 1 => out.push([0xB0, mode, r, g, b, r, g, b]),
                2 => out.push([0xB1, mode, r, g, b, 0, 0, 0]),
                _ => out.push([0x40, r, g, b, z + 1, 0, 0, 0]),
            }
        }
        out
    }
}

/// Razer's service on this computer, which is spoken to as if it were a web page.
pub mod chroma {
    use super::Rgb;
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Part {
        Keyboard,
        Mouse,
        Mousepad,
        Headset,
        Keypad,
        /// Everything else.
        Link,
    }
    impl Part {
        pub fn path(self) -> &'static str {
            match self {
                Part::Keyboard => "keyboard",
                Part::Mouse => "mouse",
                Part::Mousepad => "mousepad",
                Part::Headset => "headset",
                Part::Keypad => "keypad",
                Part::Link => "chromalink",
            }
        }
        /// Rows and columns of its lamps.
        fn grid(self) -> (usize, usize) {
            match self {
                Part::Keyboard => (6, 22),
                Part::Mouse => (9, 7),
                Part::Mousepad => (1, 15),
                Part::Keypad => (4, 5),
                Part::Headset | Part::Link => (1, 5),
            }
        }
        /// A mouse is longer than wide, so there it goes from the front to the back.
        pub fn places(self) -> Vec<f32> {
            let (rows, columns) = self.grid();
            (0..rows * columns).map(|i| if self == Part::Mouse { (i / columns) as f32 / (rows - 1) as f32 } else { (i % columns) as f32 / (columns - 1) as f32 }).collect()
        }
        /// By the name the device gives itself.
        pub fn of(name: &str) -> Part {
            let n = name.to_lowercase();
            let any = |v: &[&str]| v.iter().any(|x| n.contains(x));
            if any(&["blackwidow", "huntsman", "ornata", "cynosa", "deathstalker", "anansi", "keyboard", "blade"]) {
                Part::Keyboard
            } else if any(&["basilisk", "deathadder", "viper", "naga", "mamba", "cobra", "orochi", "lancehead", "diamondback", "mouse dock", "mouse"]) && !n.contains("dock") {
                Part::Mouse
            } else if any(&["goliathus", "firefly", "strider"]) {
                Part::Mousepad
            } else if any(&["kraken", "blackshark", "barracuda", "nari", "tiamat", "manowar", "headset"]) {
                Part::Headset
            } else if any(&["tartarus", "orbweaver"]) {
                Part::Keypad
            } else {
                Part::Link
            }
        }
    }
    fn number(c: Rgb) -> u32 {
        (c[2] as u32) << 16 | (c[1] as u32) << 8 | c[0] as u32
    }
    /// One colour if that is all there is, else each lamp.
    pub fn effect(p: Part, colours: &[Rgb]) -> String {
        if colours.windows(2).all(|w| w[0] == w[1]) {
            let c = number(colours.first().copied().unwrap_or_default());
            return format!(r#"{{"effect":"CHROMA_STATIC","param":{{"color":{c}}}}}"#);
        }
        let (rows, columns) = p.grid();
        let list = |v: &[Rgb]| format!("[{}]", v.iter().map(|c| number(*c).to_string()).collect::<Vec<_>>().join(","));
        let param = if rows == 1 { list(colours) } else { format!("[{}]", colours.chunks(columns).map(list).collect::<Vec<_>>().join(",")) };
        format!(r#"{{"effect":"{}","param":{param}}}"#, if p == Part::Mouse { "CHROMA_CUSTOM2" } else { "CHROMA_CUSTOM" })
    }
    /// The address of our session from the first answer: port and path. Only ever on this computer.
    pub fn session(answer: &str) -> Option<(u16, String)> {
        let at = answer.find("\"uri\"")?;
        let uri = answer[at + 5..].split('"').nth(1)?.replace("\\/", "/");
        let rest = uri.strip_prefix("http://localhost:").or_else(|| uri.strip_prefix("http://127.0.0.1:"))?;
        let (port, path) = rest.split_once('/')?;
        Some((port.parse().ok()?, format!("/{path}")))
    }
    /// It says yes to everything, and then in small print whether it was done.
    pub fn done(answer: &str) -> bool {
        answer.split("\"result\"").nth(1).is_none_or(|r| r.trim_start_matches([':', ' ']).split(|c: char| !c.is_ascii_digit() && c != '-').next() == Some("0"))
    }
    /// How long the answer of a web server is as a whole, once its head is there.
    pub fn whole(answer: &[u8]) -> Option<(u16, usize, usize)> {
        let head = answer.windows(4).position(|w| w == b"\r\n\r\n")? + 4;
        let text = String::from_utf8_lossy(&answer[..head]).to_lowercase();
        let status = text.split_whitespace().nth(1)?.parse().ok()?;
        let length = text.lines().find_map(|l| l.strip_prefix("content-length:")).and_then(|v| v.trim().parse().ok()).unwrap_or(0);
        Some((status, head, length))
    }
}

/// Razer's devices themselves, spoken to in reports of 90 bytes after their number.
pub mod razer {
    use super::chroma::Part;
    use super::Rgb;
    pub type Packet = [u8; 91];
    /// What each device is, the number it answers to, rows and columns of its lamps, and its names on USB.
    #[rustfmt::skip]
    const KNOWN: &[(Part, u8, u8, u8, &[u16])] = &[
        (Part::Headset, 0x1F, 1, 4, &[0x0F19]),
        (Part::Headset, 0x1F, 1, 8, &[0x0F20]),
        (Part::Headset, 0x3F, 1, 15, &[0x0F08]),
        (Part::Keyboard, 0x1F, 1, 1, &[0x0294, 0x02A2]),
        (Part::Keyboard, 0x1F, 1, 8, &[0x02A3]),
        (Part::Keyboard, 0x1F, 1, 10, &[0x028F, 0x02A1]),
        (Part::Keyboard, 0x1F, 5, 15, &[0x0282]),
        (Part::Keyboard, 0x1F, 5, 16, &[0x0258]),
        (Part::Keyboard, 0x1F, 6, 17, &[0x0298]),
        (Part::Keyboard, 0x1F, 6, 18, &[0x02A5, 0x02B3, 0x02B4, 0x02D4, 0x02D7]),
        (Part::Keyboard, 0x1F, 6, 22, &[0x0228, 0x0241, 0x025D, 0x025E, 0x0293, 0x0295]),
        (Part::Keyboard, 0x3F, 1, 1, &[0x023F]),
        (Part::Keyboard, 0x3F, 5, 15, &[0x0257]),
        (Part::Keyboard, 0x3F, 6, 17, &[0x026B]),
        (Part::Keyboard, 0x3F, 6, 18, &[0x0243, 0x0A24]),
        (Part::Keyboard, 0x3F, 6, 19, &[0x02A7]),
        (Part::Keyboard, 0x3F, 6, 22, &[0x021E, 0x0227, 0x022A, 0x024E, 0x025A, 0x025B, 0x025C, 0x026C, 0x02A6, 0x02E4]),
        (Part::Keyboard, 0x3F, 9, 22, &[0x0226, 0x0266]),
        (Part::Keyboard, 0x9F, 5, 16, &[0x0271]),
        (Part::Keyboard, 0x9F, 6, 17, &[0x0296]),
        (Part::Keyboard, 0x9F, 6, 18, &[0x02D2, 0x02D5]),
        (Part::Keyboard, 0x9F, 6, 22, &[0x0290, 0x0292]),
        (Part::Keypad, 0x1F, 1, 21, &[0x0244]),
        (Part::Keypad, 0x1F, 4, 6, &[0x022B]),
        (Part::Link, 0x1F, 1, 12, &[0x0F28]),
        (Part::Link, 0x1F, 1, 15, &[0x0F0D, 0x0F2B]),
        (Part::Link, 0x1F, 4, 16, &[0x0F13]),
        (Part::Link, 0x3F, 1, 1, &[0x007E]),
        (Part::Link, 0x3F, 1, 12, &[0x0F21, 0x0F52]),
        (Part::Link, 0x3F, 1, 16, &[0x0F1A]),
        (Part::Link, 0x3F, 2, 8, &[0x0518]),
        (Part::Link, 0x3F, 2, 16, &[0x0F0E]),
        (Part::Link, 0x3F, 2, 24, &[0x0517]),
        (Part::Link, 0x3F, 4, 16, &[0x0F09, 0x0F1B]),
        (Part::Link, 0xFF, 1, 8, &[0x00F1]),
        (Part::Link, 0xFF, 1, 9, &[0x00A4]),
        (Part::Mouse, 0x1F, 1, 1, &[0x008C, 0x0091, 0x00A3, 0x00B9]),
        (Part::Mouse, 0x1F, 1, 2, &[0x0084, 0x0098, 0x00A7, 0x00A8]),
        (Part::Mouse, 0x1F, 1, 3, &[0x008D, 0x008F, 0x0090, 0x0093, 0x00E7, 0x00E8]),
        (Part::Mouse, 0x1F, 1, 8, &[0x0F1D]),
        (Part::Mouse, 0x1F, 1, 11, &[0x0099, 0x00AF, 0x00B0, 0x00CB]),
        (Part::Mouse, 0x1F, 1, 13, &[0x00AA, 0x00AB, 0x00AC, 0x00CC, 0x00CD, 0x00D6, 0x00D7, 0x00E2, 0x00E3]),
        (Part::Mouse, 0x1F, 1, 14, &[0x0086, 0x0088]),
        (Part::Mouse, 0x1F, 1, 20, &[0x006C]),
        (Part::Mouse, 0x3F, 1, 1, &[0x0065, 0x006A, 0x006B, 0x0078, 0x007A, 0x007B, 0x007C, 0x007D, 0x008A]),
        (Part::Mouse, 0x3F, 1, 2, &[0x005C, 0x0064, 0x0069, 0x006E, 0x0071, 0x0072, 0x0073, 0x0085]),
        (Part::Mouse, 0x3F, 1, 3, &[0x0067]),
        (Part::Mouse, 0x3F, 1, 16, &[0x0059, 0x005A, 0x0060, 0x006F, 0x0070]),
        (Part::Mousepad, 0x1F, 1, 1, &[0x0C06]),
        (Part::Mousepad, 0x1F, 1, 17, &[0x0C08]),
        (Part::Mousepad, 0x3F, 1, 1, &[0x0C01, 0x0C02]),
        (Part::Mousepad, 0x3F, 1, 19, &[0x0C04, 0x0C05]),
    ];
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Model {
        pub part: Part,
        id: u8,
        rows: u8,
        columns: u8,
    }
    pub fn model(usb: u16) -> Option<Model> {
        KNOWN.iter().find(|k| k.4.contains(&usb)).map(|k| Model { part: k.0, id: k.1, rows: k.2, columns: k.3 })
    }
    impl Model {
        fn packet(&self, class: u8, what: u8, size: u8, data: &[u8]) -> Packet {
            let mut p = [0; 91];
            p[2] = self.id;
            p[6..9].copy_from_slice(&[size, class, what]);
            p[9..9 + data.len()].copy_from_slice(data);
            p[89] = p[3..89].iter().fold(0, |a, b| a ^ b);
            p
        }
        /// Asks for its version. That changes nothing.
        pub fn ask(&self) -> Packet {
            self.packet(0, 0x81, 2, &[])
        }
        /// All lamps, row by row, and that they are to be shown. Nothing of it is kept.
        pub fn picture(&self, colours: &[Rgb]) -> Vec<Packet> {
            let last = self.columns - 1;
            let rows = colours.chunks(self.columns as usize).enumerate().map(|(row, c)| {
                let data: Vec<u8> = [0, 0, row as u8, 0, last].into_iter().chain(c.iter().flatten().copied()).collect();
                self.packet(0x0F, 3, data.len() as u8, &data)
            });
            rows.chain([self.packet(0x0F, 2, 12, &[0, 0, 8])]).collect()
        }
        pub fn places(&self) -> Vec<f32> {
            let row = super::row(self.columns as usize);
            (0..self.rows).flat_map(|_| row.clone()).collect()
        }
        /// What it says to a message: `None` as long as it is still busy with it.
        pub fn answer(&self, sent: &Packet, p: &Packet) -> Option<bool> {
            let same = p[7..9] == sent[7..9];
            match p[1] {
                2 => Some(same),
                0 | 1 => None,
                _ => Some(false),
            }
        }
    }
}

/// OpenRGB, a program that knows the lights of hundreds of devices and lets others use it.
pub mod openrgb {
    use super::Rgb;
    pub const PORT: u16 = 6742;
    /// The newest way of speaking that is understood here.
    pub const VERSION: u32 = 4;
    pub const COUNT: u32 = 0;
    pub const DATA: u32 = 1;
    pub const SPEAK: u32 = 40;
    pub const NAME: u32 = 50;
    pub const CHANGED: u32 = 100;
    pub const LAMPS: u32 = 1050;
    pub const BY_LAMP: u32 = 1100;
    /// No answer is longer.
    pub const LARGEST: usize = 4 << 20;

    pub fn packet(device: u32, what: u32, data: &[u8]) -> Vec<u8> {
        let mut p = b"ORGB".to_vec();
        for n in [device, what, data.len() as u32] {
            p.extend(n.to_le_bytes());
        }
        p.extend(data);
        p
    }
    /// The device, what it is about, and how much follows.
    pub fn head(p: &[u8; 16]) -> Option<(u32, u32, usize)> {
        let n = |at: usize| u32::from_le_bytes([p[at], p[at + 1], p[at + 2], p[at + 3]]);
        (&p[..4] == b"ORGB" && n(12) as usize <= LARGEST).then(|| (n(4), n(8), n(12) as usize))
    }
    pub fn lamps(colours: &[Rgb]) -> Vec<u8> {
        let mut p = ((6 + colours.len() * 4) as u32).to_le_bytes().to_vec();
        p.extend((colours.len() as u16).to_le_bytes());
        for c in colours {
            p.extend([c[0], c[1], c[2], 0]);
        }
        p
    }

    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct Device {
        pub kind: u32,
        pub name: String,
        pub maker: String,
        /// Each zone with its lamps.
        pub zones: Vec<(String, usize)>,
        pub lamps: usize,
        /// It can be given colours lamp by lamp.
        pub direct: bool,
    }
    impl Device {
        /// Whether one of our own drivers looks after it already: two at the same light would only fight.
        /// A board is called by its model alone, so the maker counts too.
        pub fn doubled(&self, board: bool, card: bool, razer: bool) -> bool {
            let by = |m: &str| [&self.name, &self.maker].iter().any(|s| s.to_lowercase().contains(m));
            match self.kind {
                0 => board && (by("gigabyte") || self.zones.iter().any(|z| z.0.starts_with("D_LED"))),
                2 => card && by("gigabyte"),
                _ => razer && by("razer"),
            }
        }
    }
    struct Reader<'a>(&'a [u8]);
    impl<'a> Reader<'a> {
        fn take(&mut self, n: usize) -> Option<&'a [u8]> {
            let (a, b) = self.0.split_at_checked(n)?;
            self.0 = b;
            Some(a)
        }
        fn short(&mut self) -> Option<usize> {
            self.take(2).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize)
        }
        fn long(&mut self) -> Option<u32> {
            self.take(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        }
        fn text(&mut self) -> Option<String> {
            let n = self.short()?;
            Some(String::from_utf8_lossy(self.take(n)?).trim_end_matches('\0').trim().to_string())
        }
    }
    /// What it says about one device, in the way of speaking `version`.
    pub fn device(data: &[u8], version: u32) -> Option<Device> {
        let mut r = Reader(data);
        r.long()?;
        let kind = r.long()?;
        let mut d = Device { kind, name: r.text()?, ..Default::default() };
        if version >= 1 {
            d.maker = r.text()?;
        }
        // Description, version, number, place.
        for _ in 0..4 {
            r.text()?;
        }
        let modes = r.short()?;
        r.long()?;
        for _ in 0..modes {
            let name = r.text()?;
            d.direct |= matches!(name.to_lowercase().as_str(), "direct" | "custom" | "static");
            r.take(if version >= 3 { 12 * 4 } else { 9 * 4 })?;
            let n = r.short()?;
            r.take(n * 4)?;
        }
        for _ in 0..r.short()? {
            let name = r.text()?;
            r.take(12)?;
            let n = r.long()? as usize;
            let map = r.short()?;
            r.take(map)?;
            if version >= 4 {
                for _ in 0..r.short()? {
                    r.text()?;
                    r.take(12)?;
                }
            }
            d.zones.push((name, n));
        }
        d.lamps = r.short()?;
        Some(d)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn look(effect: Effect) -> Look {
        Look { effect, first: [255, 0, 0], second: [0, 0, 255], speed: 5, brightness: 100, reverse: false }
    }
    fn at(turns: f64) -> Feel {
        Feel { turns, ..Default::default() }
    }

    #[test]
    fn the_rainbow_goes_round() {
        assert_eq!([0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0, -1.0 / 3.0].map(hue), [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 0, 0], [0, 0, 255]]);
        assert_eq!(hue(1.0 / 6.0), [255, 255, 0]);
    }
    #[test]
    fn effects_do_what_they_are_called() {
        assert_eq!(colour(&look(Effect::Static), &at(0.3), 0, 0.5), [255, 0, 0]);
        let b = look(Effect::Breathing);
        assert_eq!(colour(&b, &at(0.5), 0, 0.5), [255, 0, 0]);
        assert_eq!(colour(&b, &at(7.0), 0, 0.5), [10, 0, 0]);
        // A wave moves to the right, and the other way when turned round.
        let mut w = look(Effect::Wave);
        assert_eq!(colour(&w, &at(0.1), 0, 0.5), colour(&w, &at(0.2), 0, 0.6));
        w.reverse = true;
        assert_eq!(colour(&w, &at(0.1), 0, 0.5), colour(&w, &at(0.2), 0, 0.4));
        // The head of the comet is where it should be, and what is in front of it is dark.
        let c = look(Effect::Comet);
        assert_eq!(colour(&c, &at(1.0 / 3.0), 0, 0.5), [255, 0, 0]);
        assert_eq!(colour(&c, &at(1.0 / 3.0), 0, 0.6), [0, 0, 31]);
        let l = look(Effect::Load);
        assert_eq!([0.0, 1.0].map(|load| colour(&l, &Feel { load, ..at(0.0) }, 0, 0.0)), [[0, 255, 60], [255, 0, 0]]);
        let s = Feel { screen: vec![[1, 2, 3], [4, 5, 6]], ..at(0.0) };
        assert_eq!([0.0, 0.49, 0.5, 1.0].map(|x| colour(&look(Effect::Screen), &s, 0, x)[0]), [1, 1, 4, 4]);
        assert_eq!(colour(&look(Effect::Screen), &at(0.0), 0, 0.5), [0; 3]);
    }
    #[test]
    fn nothing_jumps_from_one_picture_to_the_next() {
        for e in [Effect::Breathing, Effect::Cycle, Effect::Wave, Effect::Gradient, Effect::Fire] {
            let l = look(e);
            let step = l.rate() as f64 / 20.0;
            for i in 0..2000 {
                let (a, b) = (colour(&l, &at(i as f64 * step), 3, 0.4), colour(&l, &at((i + 1) as f64 * step), 3, 0.4));
                let far = a.iter().zip(b).map(|(a, b)| a.abs_diff(b)).max().unwrap();
                assert!(far <= 60, "{e:?} {i}: {a:?} {b:?}");
            }
        }
    }
    #[test]
    fn brightness_is_for_all_and_a_notification_shines_through() {
        for effect in Effect::ALL {
            let l = Look { brightness: 0, ..look(effect) };
            assert_eq!(colour(&l, &at(0.4), 1, 0.3), [0; 3], "{effect:?}");
            assert_ne!(colour(&l, &Feel { flash: 0.25, ..at(0.4) }, 1, 0.3), [0; 3]);
        }
    }
    #[test]
    fn colours_of_the_screen_become_colours_of_lamps() {
        let c = vivid([0x7a, 0xa2, 0xf7]);
        assert_eq!(c[2], 255);
        assert!(c[0] < 60 && c[1] < 130, "{c:?}");
        assert_eq!(vivid([128, 130, 127]), [255; 3]);
        assert_eq!(vivid([0; 3]), [0; 3]);
        assert_eq!([[255, 0, 0], [0, 255, 0], [0, 0, 255], [255; 3]].map(partner), [[255, 255, 0], [0, 255, 255], [255, 0, 255], [0, 80, 255]]);
    }
    #[test]
    fn packets_of_the_board() {
        let p = board::zone(4, [1, 2, 3]);
        assert_eq!(p[..18], [0xCC, 0x24, 0x10, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0xFF, 0, 3, 2, 1, 0]);
        assert_eq!(board::apply(0x9F)[..6], [0xCC, 0x28, 0x9F, 0, 0, 0]);
        assert_eq!(board::lengths([30, 100])[..3], [0xCC, 0x34, 0x20]);
        // Twenty lamps take two packets, the second one starts after the first nineteen.
        let v = board::strip(1, &[[1, 2, 3]; 20], [1, 0, 2]);
        assert_eq!(v.len(), 2);
        assert_eq!(v[0][..8], [0xCC, 0x59, 0, 0, 57, 2, 1, 3]);
        assert_eq!(v[1][..9], [0xCC, 0x59, 57, 0, 3, 2, 1, 3, 0]);
        // The chip about itself: strips that take blue first, and none that is known.
        let mut p = [0u8; 64];
        p[0] = 0xCC;
        assert_eq!(board::info(&p), None);
        p[12..18].copy_from_slice(b"IT5702");
        p[44..47].copy_from_slice(&[0, 1, 2]);
        let i = board::info(&p).unwrap();
        assert_eq!((i.chip.as_str(), i.orders, i.lamp_array), ("IT5702", [[2, 1, 0], [1, 0, 2]], false));
    }
    #[test]
    fn only_known_cards_are_spoken_to() {
        assert!(card::known(0x2782_10DE, 0x40C6_1458));
        // Another maker, another card.
        assert!(!card::known(0x2782_10DE, 0x40C6_1043) && !card::known(0x2782_10DE, 0x1234_1458) && !card::known(0x2782_1002, 0x40C6_1458));
        assert!(card::is_it(&[0xAB, 0x10, 0x52, 7]));
        assert!(!card::is_it(&[0xAB; 4]) && !card::is_it(&[0; 4]) && !card::is_it(&[0xAB, 0, 0, 0]) && !card::is_it(&[0xAB]));
        let p = card::packets(1, 10, [9, 8, 7]);
        assert_eq!((p[0], p[1], p[9]), ([0x88, 1, 5, 0x63, 0, 1, 0, 0], [0xB0, 1, 9, 8, 7, 9, 8, 7], [0x40, 9, 8, 7, 5, 0, 0, 0]));
        // Neither of these is written into the card for good.
        assert!(p.iter().chain(&card::packets(3, 1, [0; 3])).all(|x| x[0] != 0xAA));
    }
    #[test]
    fn razer_is_told_in_its_words() {
        use chroma::*;
        assert_eq!(effect(Part::Mouse, &[[255, 0, 0]; 63]), r#"{"effect":"CHROMA_STATIC","param":{"color":255}}"#);
        let mut c = vec![[0; 3]; 5];
        c[1] = [0, 0, 1];
        assert_eq!(effect(Part::Headset, &c), r#"{"effect":"CHROMA_CUSTOM","param":[0,65536,0,0,0]}"#);
        let mut c = vec![[0; 3]; 63];
        c[7] = [1, 0, 0];
        assert!(effect(Part::Mouse, &c).starts_with(r#"{"effect":"CHROMA_CUSTOM2","param":[[0,0,0,0,0,0,0],[1,0,0,0,0,0,0],"#));
        assert_eq!([Part::of("Razer Basilisk V3"), Part::of("Razer Huntsman Mini"), Part::of("Razer Mouse Dock Pro"), Part::of("")], [Part::Mouse, Part::Keyboard, Part::Link, Part::Link]);
        assert_eq!(session(r#"{"sessionid":60100,"uri":"http://localhost:60100/chromasdk"}"#), Some((60100, "/chromasdk".into())));
        // It does not send us anywhere else.
        assert_eq!(session(r#"{"uri":"http://example.com:80/x"}"#), None);
        assert_eq!(whole(b"HTTP/1.1 200 OK\r\nContent-Length: 12\r\n\r\n{"), Some((200, 39, 12)));
        assert_eq!(whole(b"HTTP/1.1 200 OK\r\n"), None);
        for p in [Part::Keyboard, Part::Mouse, Part::Mousepad, Part::Headset, Part::Keypad, Part::Link] {
            assert!(p.places().iter().all(|x| (0.0..=1.0).contains(x)));
        }
    }
    #[test]
    fn razer_says_whether_it_was_done() {
        // The second one came from a service whose program was not running.
        assert_eq!([r#"{"result":0}"#, r#"{"result":126}"#, r#"{"result": 0}"#, r#"{"result":-1}"#, r#"{"tick":3}"#].map(chroma::done), [true, false, true, false, true]);
    }
    #[test]
    fn razer_devices_are_told_directly() {
        use razer::*;
        assert_eq!(model(0x0001), None);
        let m = model(0x0099).unwrap();
        assert_eq!((m.part, m.places().len()), (chroma::Part::Mouse, 11));
        let v = m.picture(&[[1, 2, 3]; 11]);
        assert_eq!(v.len(), 2);
        assert_eq!(v[0][..17], [0, 0, 0x1F, 0, 0, 0, 38, 0x0F, 3, 0, 0, 0, 0, 10, 1, 2, 3]);
        assert_eq!(v[1][..12], [0, 0, 0x1F, 0, 0, 0, 12, 0x0F, 2, 0, 0, 8]);
        assert_eq!(v[1][89], 12 ^ 0x0F ^ 2 ^ 8);
        let q = m.ask();
        let mut a = q;
        assert_eq!(
            [0, 1, 2, 3, 5].map(|s| {
                a[1] = s;
                m.answer(&q, &a)
            }),
            [None, None, Some(true), Some(false), Some(false)]
        );
    }
    /// A device as OpenRGB would send it.
    fn sent(version: u32) -> Vec<u8> {
        let text = |s: &str| [&((s.len() + 1) as u16).to_le_bytes()[..], s.as_bytes(), &[0]].concat();
        let mut p = vec![0, 0, 0, 0, 1, 0, 0, 0];
        p.extend(text("Trident Z5"));
        for s in ["G.Skill", "RAM", "1", "2", "I2C"].iter().skip(if version >= 1 { 0 } else { 1 }) {
            p.extend(text(s));
        }
        p.extend([1, 0, 0, 0, 0, 0]);
        p.extend(text("Direct"));
        p.extend(vec![0; if version >= 3 { 48 } else { 36 }]);
        p.extend([1, 0, 9, 9, 9, 0]);
        p.extend([1, 0]);
        p.extend(text("DRAM"));
        p.extend([0; 12]);
        p.extend([8, 0, 0, 0, 0, 0]);
        if version >= 4 {
            p.extend([1, 0]);
            p.extend(text("Half"));
            p.extend([0; 12]);
        }
        p.extend([8, 0]);
        p
    }
    #[test]
    fn nobody_drives_a_light_twice() {
        let d = |kind, name: &str, maker: &str| openrgb::Device { kind, name: name.into(), maker: maker.into(), ..Default::default() };
        let board = d(0, "Z690 AORUS PRO", "Gigabyte");
        assert!(board.doubled(true, false, false) && !board.doubled(false, true, true));
        assert!(d(2, "GeForce RTX 4070 Ti", "Gigabyte").doubled(false, true, false));
        assert!(d(6, "Razer Basilisk V3", "").doubled(false, false, true));
        // Memory is never ours, whoever made it.
        assert!(!d(1, "ENE DRAM", "ENE").doubled(true, true, true) && !d(1, "AORUS RGB", "Gigabyte").doubled(true, true, true));
        assert!(!d(0, "PRIME Z690", "ASUS").doubled(true, true, true));
    }
    #[test]
    fn openrgb_is_understood_and_nonsense_is_not() {
        use openrgb::*;
        let d = Device { kind: 1, name: "Trident Z5".into(), zones: vec![("DRAM".into(), 8)], lamps: 8, direct: true, ..Default::default() };
        for v in 0..=4 {
            let p = sent(v);
            let d = Device { maker: if v > 0 { "G.Skill".into() } else { String::new() }, ..d.clone() };
            assert_eq!(device(&p, v), Some(d), "{v}");
            // However much is missing, it only says no.
            assert!((0..p.len()).all(|n| device(&p[..n], v).is_none()));
        }
        let p = packet(2, LAMPS, &lamps(&[[1, 2, 3]]));
        assert_eq!(head(p[..16].try_into().unwrap()), Some((2, 1050, 10)));
        assert_eq!(p[16..], [10, 0, 0, 0, 1, 0, 1, 2, 3, 0]);
        assert_eq!(head(b"HTTP/1.1 200 OK "), None);
    }
}

//! The lights of the computer: what colour each of them has at a moment, and the words the hardware understands.
//! The formats were learned from the documentation of OpenRGB and its drivers (GPL-2.0-or-later) and from Razer's own.
use crate::feeds::Sky;
use serde::{Deserialize, Serialize};

mod paint;
pub use paint::colour;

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
    /// Waves of all colours that run through each other.
    Plasma,
    /// Colours that are mirrored again and again.
    Kaleidoscope,
    /// Tubes of light, one of which does not always want to.
    Neon,
    Aurora,
    Ocean,
    Lava,
    Fire,
    /// Rain at night, and lightning.
    Storm,
    /// Drops that leave rings.
    Rain,
    Galaxy,
    Twinkle,
    Fireflies,
    Candles,
    Snow,
    Comet,
    Meteors,
    Scanner,
    Fireworks,
    /// Signs that run down a dark screen.
    Digits,
    /// A beam that finds something now and then.
    Radar,
    /// Bulbs that run one after the other, as round the sign of a theatre.
    Marching,
    /// Balls that jump lower every time.
    Balls,
    /// With the sound of the player.
    Music,
    /// Low notes on one side, high ones on the other.
    Spectrum,
    /// A ring of light for every beat.
    Shock,
    /// The colours of the cover.
    Album,
    /// The louder, the longer.
    Level,
    /// Tiles that get new colours on every beat.
    Dance,
    /// Green while the processor rests, red when it is busy.
    Load,
    /// Beats faster the busier the processor is.
    Heartbeat,
    /// What is on the screen.
    Screen,
    /// A ring of light for every key.
    Typing,
    /// The sky at this time of the day.
    Daylight,
    /// The sky outside.
    Weather,
    /// The hour and the minute, on a dial laid out along the lamps.
    Clock,
}
/// Effects that belong together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    Colours,
    Nature,
    Motion,
    Music,
    /// They show what goes on in the computer and around it.
    Live,
}
impl Family {
    pub const ALL: [Family; 5] = [Family::Colours, Family::Nature, Family::Motion, Family::Music, Family::Live];
    pub fn effects(self) -> &'static [Effect] {
        use Effect::*;
        match self {
            Family::Colours => &[Static, Breathing, Cycle, Wave, Gradient, Plasma, Kaleidoscope, Neon],
            Family::Nature => &[Aurora, Ocean, Lava, Fire, Storm, Rain, Galaxy, Twinkle, Fireflies, Candles, Snow],
            Family::Motion => &[Comet, Meteors, Scanner, Fireworks, Digits, Radar, Marching, Balls],
            Family::Music => &[Music, Spectrum, Shock, Album, Level, Dance],
            Family::Live => &[Load, Heartbeat, Screen, Typing, Daylight, Weather, Clock],
        }
    }
}
impl Effect {
    pub const ALL: [Effect; 40] = {
        use Effect::*;
        [
            Static,
            Breathing,
            Cycle,
            Wave,
            Gradient,
            Plasma,
            Kaleidoscope,
            Neon,
            Aurora,
            Ocean,
            Lava,
            Fire,
            Storm,
            Rain,
            Galaxy,
            Twinkle,
            Fireflies,
            Candles,
            Snow,
            Comet,
            Meteors,
            Scanner,
            Fireworks,
            Digits,
            Radar,
            Marching,
            Balls,
            Music,
            Spectrum,
            Shock,
            Album,
            Level,
            Dance,
            Load,
            Heartbeat,
            Screen,
            Typing,
            Daylight,
            Weather,
            Clock,
        ]
    };
    pub fn family(self) -> Family {
        Family::ALL.into_iter().find(|f| f.effects().contains(&self)).unwrap_or(Family::Colours)
    }
    /// Does it change by itself?
    pub fn moves(self) -> bool {
        self != Effect::Static
    }
    /// Which of the two colours it uses.
    pub fn colours(self) -> usize {
        use Effect::*;
        match self {
            Static | Breathing | Heartbeat => 1,
            Gradient | Aurora | Ocean | Lava | Rain | Galaxy | Twinkle | Fireflies | Comet | Meteors | Scanner | Music | Spectrum | Shock | Typing | Neon | Candles | Snow | Digits | Radar
            | Marching | Balls | Level | Clock => 2,
            Cycle | Wave | Plasma | Fire | Storm | Fireworks | Album | Load | Screen | Daylight | Weather | Kaleidoscope | Dance => 0,
        }
    }
    /// The colours one expects of it, where others take those of the desktop.
    pub fn natural(self) -> Option<[Rgb; 2]> {
        Some(match self {
            Effect::Aurora => [[0, 255, 110], [130, 40, 255]],
            Effect::Ocean => [[0, 185, 215], [0, 22, 120]],
            Effect::Lava => [[255, 80, 0], [170, 0, 30]],
            Effect::Rain => [[0, 130, 255], [0, 255, 200]],
            Effect::Galaxy => [[150, 40, 255], [0, 50, 210]],
            Effect::Fireflies => [[190, 255, 30], [0, 50, 70]],
            Effect::Meteors => [[205, 228, 255], [40, 70, 255]],
            Effect::Scanner => [[255, 0, 0], [120, 0, 0]],
            Effect::Spectrum => [[255, 0, 95], [0, 170, 255]],
            Effect::Heartbeat => [[255, 0, 45], [255, 0, 45]],
            Effect::Typing => [[0, 190, 255], [255, 30, 90]],
            Effect::Neon => [[255, 0, 140], [0, 200, 255]],
            Effect::Candles => [[255, 150, 30], [255, 45, 0]],
            Effect::Snow => [[225, 238, 255], [20, 60, 170]],
            Effect::Digits => [[0, 255, 70], [0, 90, 20]],
            Effect::Radar => [[0, 255, 90], [255, 60, 0]],
            Effect::Marching => [[255, 170, 40], [255, 40, 0]],
            Effect::Level => [[0, 255, 80], [255, 0, 30]],
            Effect::Clock => [[255, 120, 0], [0, 150, 255]],
            _ => return None,
        })
    }
    pub fn has_speed(self) -> bool {
        use Effect::*;
        !matches!(self, Static | Music | Spectrum | Shock | Level | Dance | Load | Heartbeat | Screen | Typing | Daylight | Clock)
    }
    /// The time in milliseconds after which it looks different.
    pub fn pace(self, outside: &Outside) -> u64 {
        match self {
            Effect::Load => 500,
            Effect::Daylight => 5000,
            Effect::Clock => 1000,
            Effect::Weather if !matches!(outside.sky, Sky::Rain | Sky::Snow | Sky::Storm) => 150,
            _ => 50,
        }
    }
    pub fn has_direction(self) -> bool {
        use Effect::*;
        matches!(self, Wave | Gradient | Ocean | Comet | Meteors | Digits | Radar | Marching | Balls | Spectrum | Album | Level | Clock)
    }
    /// It follows the music.
    pub fn hears(self) -> bool {
        self.family() == Family::Music
    }
    /// It is still as long as nobody plays or presses anything.
    pub fn waits(self) -> bool {
        matches!(self, Effect::Music | Effect::Spectrum | Effect::Shock | Effect::Level | Effect::Dance | Effect::Typing)
    }
    /// It has to know what time it is.
    pub fn tells_time(self) -> bool {
        matches!(self, Effect::Daylight | Effect::Clock)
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
/// Like the desktop, calm, sea, sunset, forest, fireplace, night, neon, rainbow, white, polar night, big city, sweets, concert,
/// candlelight, theatre, winter, old computer.
pub const SCENES: [Scene; 18] = [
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
    scene(Effect::Aurora, "#00c8ff", "#b4dcff", 3),
    scene(Effect::Meteors, "#ff00c8", "#00f0ff", 6),
    scene(Effect::Lava, "#ff3c96", "#5a00ff", 3),
    scene(Effect::Shock, "#ff0078", "#00c8ff", 4),
    scene(Effect::Candles, "", "", 4),
    scene(Effect::Marching, "", "", 4),
    scene(Effect::Snow, "", "", 3),
    scene(Effect::Digits, "", "", 5),
];
/// What it is like outside.
#[derive(Clone, Debug, PartialEq)]
pub struct Outside {
    pub sky: Sky,
    pub day: bool,
    /// When the sun rises and sets, in minutes after midnight.
    pub sun: (f32, f32),
}
impl Default for Outside {
    fn default() -> Outside {
        Outside { sky: Sky::Clear, day: true, sun: (390.0, 1110.0) }
    }
}
/// What the effects feel of the computer.
#[derive(Clone, Debug, Default)]
pub struct Feel {
    /// How often it has gone round.
    pub turns: f64,
    /// Both from 0 to 1.
    pub sound: f32,
    pub load: f32,
    /// The sound from the low notes to the high ones.
    pub bands: [f32; 5],
    /// Beats that can still be seen: for how many seconds, and a number for each.
    pub beats: Vec<(f32, u32)>,
    /// Keys, likewise. Which ones they were is not known here.
    pub taps: Vec<(f32, u32)>,
    /// How busily someone types, from 0 to 1.
    pub heat: f32,
    /// How often the heart has beaten.
    pub heart: f64,
    /// From left to right.
    pub screen: Vec<Rgb>,
    /// The colours of what is being played.
    pub cover: Vec<Rgb>,
    /// Since midnight.
    pub minute: f32,
    pub outside: Outside,
    /// How much of a notification is still to be seen.
    pub flash: f32,
}
impl Feel {
    /// Something to show an effect with, `time` being the seconds since it began: a song, somebody who types, a day
    /// that takes half a minute.
    pub fn sample(l: &Look, time: f64, outside: &Outside) -> Feel {
        const BEAT: f64 = 0.52;
        let beat = (time / BEAT) as u32;
        let since = (time % BEAT) as f32;
        let sing = |speed: f64, from: f64| (0.5 + 0.5 * (time * speed + from).sin()) as f32;
        let low = 0.25 + 0.75 * (-since * 5.0).exp();
        let bands = [low, 0.25 + 0.5 * sing(2.3, 0.0), 0.2 + 0.7 * sing(3.1, 1.0) * sing(0.9, 0.0), 0.15 + 0.7 * sing(4.3, 2.0) * sing(1.3, 0.0), 0.1 + 0.6 * sing(7.1, 4.0) * low];
        let past = |every: f64, n: u32| (0..n).filter_map(move |b| Some((((time / every).fract() + b as f64) * every, ((time / every) as u32).checked_sub(b)?))).map(|(age, n)| (age as f32, n));
        // Now and then nobody types.
        let taps: Vec<_> = past(0.17, 14).filter(|(_, n)| n % 40 < 27 && n % 5 != 3).collect();
        Feel {
            turns: time * l.rate() as f64,
            sound: low * 0.8,
            load: sing(0.5, 0.0),
            bands,
            beats: past(BEAT, 4.min(beat + 1)).collect(),
            heat: heat(&taps),
            taps,
            heart: time * 1.1,
            screen: (0..12).map(|i| hue(0.5 + i as f32 / 24.0 + time as f32 * 0.03)).collect(),
            cover: vec![[255, 50, 110], [110, 50, 255], [0, 190, 255], [255, 160, 30]],
            minute: ((time * 45.0 + 600.0) % 1440.0) as f32,
            outside: outside.clone(),
            flash: 0.0,
        }
    }
}
/// How busily someone types, from the keys of the last seconds.
pub fn heat(taps: &[(f32, u32)]) -> f32 {
    1.0 - (-taps.iter().map(|t| (-t.0 / 1.5).exp()).sum::<f32>() / 4.0).exp()
}
/// Hears the beat in what the lows and the bass are doing, which it is told about 30 times a second.
#[derive(Default)]
pub struct Ear {
    usual: f32,
    last: f32,
    /// A beat is over before the next one begins.
    rest: u32,
}
impl Ear {
    pub fn beat(&mut self, bands: &[f32; 5]) -> bool {
        let low = bands[0] * 0.75 + bands[1] * 0.25;
        let hit = self.rest == 0 && low > self.usual + 0.12 && low > self.last + 0.05;
        self.rest = if hit { 8 } else { self.rest.saturating_sub(1) };
        self.usual += (low - self.usual) * 0.12;
        self.last = low;
        hit
    }
}

/// A colour of the rainbow, where 1 is all the way round.
pub fn hue(h: f32) -> Rgb {
    let part = |o: f32| {
        let k = (o + h.rem_euclid(1.0) * 6.0).rem_euclid(6.0);
        ((1.0 - k.min(4.0 - k).clamp(0.0, 1.0)) * 255.0).round() as u8
    };
    [part(5.0), part(3.0), part(1.0)]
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
    fn at_rest() -> Feel {
        at(0.0)
    }
    fn ring_of(age: f32, n: u32) -> Feel {
        Feel { beats: vec![(age, n)], ..at(0.0) }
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
        // Between two parts of the screen it is something in between.
        let s = Feel { screen: vec![[10, 2, 3], [40, 5, 6]], ..at(0.0) };
        assert_eq!([0.0, 0.25, 0.5, 0.75, 1.0].map(|x| colour(&look(Effect::Screen), &s, 0, x)[0]), [10, 10, 25, 40, 40]);
        assert_eq!(colour(&look(Effect::Screen), &at(0.0), 0, 0.5), [0; 3]);
    }
    #[test]
    fn nothing_jumps_from_one_picture_to_the_next() {
        use Effect::*;
        for e in [Breathing, Cycle, Wave, Gradient, Plasma, Kaleidoscope, Candles, Aurora, Ocean, Lava, Fire, Galaxy, Fireflies, Album, Weather] {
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
    /// All pictures of 20 seconds, on a strip of 60 lamps.
    fn film(l: &Look, outside: &Outside) -> Vec<Vec<Rgb>> {
        let places = row(60);
        (0..400).map(|i| Feel::sample(l, 3.0 + i as f64 * 0.05, outside)).map(|f| places.iter().enumerate().map(|(n, at)| colour(l, &f, n as u32, *at)).collect()).collect()
    }
    fn bright(picture: &[Rgb]) -> f32 {
        picture.iter().map(|c| (c[0] as f32 * 0.2126 + c[1] as f32 * 0.7152 + c[2] as f32 * 0.0722) / 255.0).sum::<f32>() / picture.len() as f32
    }
    #[test]
    fn every_effect_belongs_somewhere_and_shows_something() {
        let all: Vec<Effect> = Family::ALL.into_iter().flat_map(|f| f.effects()).copied().collect();
        assert_eq!(all.len(), Effect::ALL.len());
        assert!(Effect::ALL.iter().all(|e| all.contains(e)));
        for e in Effect::ALL {
            let [first, second] = e.natural().unwrap_or([[255, 0, 0], [0, 0, 255]]);
            let film = film(&Look { first, second, ..look(e) }, &Outside::default());
            assert!(film.iter().flatten().flatten().any(|v| *v > 150), "{e:?} is always dark");
            assert_eq!(film.iter().any(|p| *p != film[0]), e.moves(), "{e:?}");
        }
    }
    /// More than three flashes a second can harm people. Counted as pairs of a rise and a fall by a tenth, as the rules for
    /// web pages and films have it.
    #[test]
    fn no_effect_flashes_faster_than_is_safe() {
        let skies = [Sky::Clear, Sky::Partly, Sky::Cloudy, Sky::Fog, Sky::Rain, Sky::Snow, Sky::Storm].map(|sky| Outside { sky, ..Default::default() });
        for e in Effect::ALL {
            for speed in [1, 4, 7, 10] {
                for outside in &skies[..if e == Effect::Weather { skies.len() } else { 1 }] {
                    let film: Vec<f32> = film(&Look { first: [255; 3], second: [0, 90, 255], speed, ..look(e) }, outside).iter().map(|p| bright(p)).collect();
                    let (mut turns, mut end, mut up) = (vec![], film[0], true);
                    for (i, v) in film.iter().enumerate() {
                        if (*v > end) == up {
                            end = *v;
                        } else if (v - end).abs() > 0.1 {
                            turns.push(i);
                            (end, up) = (*v, !up);
                        }
                    }
                    let most = turns.iter().map(|a| turns.iter().filter(|b| (*a..a + 20).contains(b)).count()).max().unwrap_or(0);
                    assert!(most <= 6, "{e:?} at {speed}, {:?}: {most} changes in a second", outside.sky);
                }
            }
        }
    }
    #[test]
    fn effects_follow_what_they_feel() {
        let mean = |e, f: &Feel| bright(&row(60).iter().map(|at| colour(&look(e), f, 0, *at)).collect::<Vec<_>>());
        // The low notes are on the left, or on the right when turned round.
        let f = Feel { bands: [1.0, 0.0, 0.0, 0.0, 0.0], ..at(0.0) };
        let mut l = look(Effect::Spectrum);
        assert!(colour(&l, &f, 0, 0.1)[0] > 200 && colour(&l, &f, 0, 0.9)[2] < 30);
        l.reverse = true;
        assert!(colour(&l, &f, 0, 0.9)[0] > 200);
        // A beat runs outwards.
        let ring = |age| Feel { beats: vec![(age, 0)], ..at(0.0) };
        let s = look(Effect::Shock);
        assert!(colour(&s, &ring(0.0), 0, 0.5)[0] > 200 && colour(&s, &ring(0.0), 0, 0.95)[0] < 10);
        assert!(colour(&s, &ring(0.5), 0, 0.9)[0] > 80 && colour(&s, &ring(0.5), 0, 0.5)[0] < 10);
        // Without a cover it takes the colours it has.
        assert_ne!(mean(Effect::Album, &at(0.0)), mean(Effect::Album, &Feel { cover: vec![[0, 255, 0]], ..at(0.0) }));
        // A key can be seen, and many of them make it warm.
        let busy: Vec<_> = (0..16).map(|i| (i as f32 * 0.15, i)).collect();
        assert!(mean(Effect::Typing, &Feel { taps: vec![(0.1, 3)], ..at(0.0) }) > mean(Effect::Typing, &at(0.0)));
        assert_eq!(heat(&[]), 0.0);
        // The louder, the longer.
        let v = look(Effect::Level);
        let long = |sound| row(60).iter().filter(|at| colour(&v, &Feel { sound, ..at_rest() }, 0, **at).iter().any(|c| *c > 60)).count();
        assert_eq!([0.0, 0.48, 1.0].map(long), [0, 30, 60]);
        // A beat changes the tiles, and between two beats they stay as they are.
        let tiles = |age, n| row(60).iter().map(|at| colour(&look(Effect::Dance), &ring_of(age, n), 0, *at)).collect::<Vec<_>>();
        assert_eq!(tiles(0.4, 5), tiles(0.5, 5));
        assert_ne!(tiles(0.4, 5), tiles(0.4, 6));
        assert_eq!(tiles(0.0, 6), tiles(0.5, 5));
        // Half past three: the short hand is a bit after a quarter of the dial, the long one in the middle.
        let c = Look { first: [255, 0, 0], second: [0, 0, 255], ..look(Effect::Clock) };
        let half = Feel { minute: 15.5 * 60.0, ..at(0.0) };
        assert!(colour(&c, &half, 0, 3.5 / 12.0)[0] > 200 && colour(&c, &half, 0, 0.5)[2] > 200);
        assert!(colour(&c, &half, 0, 0.8).iter().all(|v| *v < 40));
        assert!(heat(&busy) > 0.7 && heat(&[(4.0, 1)]) < 0.05);
    }
    #[test]
    fn the_sky_goes_with_the_clock_and_the_weather() {
        let now = |minute| colour(&look(Effect::Daylight), &Feel { minute, ..at(0.0) }, 0, 0.5);
        let (night, evening, noon) = (now(60.0), now(1110.0), now(750.0));
        assert!(night.iter().all(|v| *v < 40) && night[2] > night[0], "{night:?}");
        assert!(evening[0] > 150 && evening[2] < 90, "{evening:?}");
        assert!(noon.iter().all(|v| *v > 180), "{noon:?}");
        let mean = |sky, day| bright(&film(&look(Effect::Weather), &Outside { sky, day, ..Default::default() }).concat());
        assert!(mean(Sky::Clear, true) > mean(Sky::Clear, false) && mean(Sky::Cloudy, true) > mean(Sky::Cloudy, false));
        assert!(mean(Sky::Cloudy, true) > mean(Sky::Storm, true));
    }
    #[test]
    fn the_beat_is_heard() {
        let beats = |level: &dyn Fn(u32) -> f32| {
            let mut ear = Ear::default();
            (0..300).filter(|i| ear.beat(&[level(*i), 0.3, 0.0, 0.0, 0.0])).collect::<Vec<_>>()
        };
        // Two in a second, for ten seconds.
        let drum = beats(&|i| 0.2 + 0.8 * 0.75f32.powi(i as i32 % 15));
        assert_eq!(drum.len(), 20, "{drum:?}");
        assert!(drum.windows(2).all(|w| w[1] - w[0] == 15));
        assert!(beats(&|_| 0.0).is_empty());
        assert!(beats(&|_| 0.9).len() <= 1);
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

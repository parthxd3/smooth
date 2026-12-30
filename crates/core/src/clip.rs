//! What a recording is made of before it is a file: the last seconds kept in memory, the sound of several
//! devices laid over each other, and how much room it all takes. Times are in 100 ns, as Windows counts them.
use std::collections::VecDeque;
use std::sync::Arc;

pub const SECOND: i64 = 10_000_000;
/// Frames of sound in a second, two channels of 16 bits each.
pub const RATE: i64 = 48_000;
/// Frames of sound in one piece: 50 ms.
pub const BLOCK: usize = 2_400;

/// A picture as the encoder made it, or a piece of sound. Silence has no data.
#[derive(Clone, Debug, PartialEq)]
pub struct Chunk {
    pub t: i64,
    /// A picture that needs none before it.
    pub key: bool,
    pub data: Arc<[u8]>,
}

/// The last seconds, ready to be kept. It always begins with a picture that stands on its own.
#[derive(Default)]
pub struct Ring {
    video: VecDeque<Chunk>,
    sound: VecDeque<Chunk>,
    /// How much is kept.
    pub span: i64,
}
impl Ring {
    pub fn new(span: i64) -> Ring {
        Ring { span, ..Default::default() }
    }
    pub fn video(&mut self, c: Chunk) {
        if self.video.is_empty() && !c.key {
            return;
        }
        let (key, t) = (c.key, c.t);
        self.video.push_back(c);
        if !key {
            return;
        }
        // Only a whole group can go, and only when the one after it is old enough on its own.
        let from = self.video.iter().enumerate().skip(1).filter(|(_, c)| c.key && c.t <= t - self.span).map(|(i, _)| i).next_back();
        if let Some(i) = from {
            self.video.drain(..i);
            let first = self.video[0].t;
            while self.sound.front().is_some_and(|s| s.t + BLOCK as i64 * SECOND / RATE <= first) {
                self.sound.pop_front();
            }
        }
    }
    pub fn sound(&mut self, c: Chunk) {
        if self.video.front().is_some_and(|v| v.t <= c.t + BLOCK as i64 * SECOND / RATE) {
            self.sound.push_back(c);
        }
    }
    pub fn is_empty(&self) -> bool {
        self.video.is_empty()
    }
    pub fn bytes(&self) -> usize {
        self.video.iter().chain(&self.sound).map(|c| c.data.len()).sum()
    }
    /// All of it as it is now. The pictures themselves are shared, not copied.
    pub fn clip(&self) -> (Vec<Chunk>, Vec<Chunk>) {
        (self.video.iter().cloned().collect(), self.sound.iter().cloned().collect())
    }
    pub fn clear(&mut self) {
        self.video.clear();
        self.sound.clear();
    }
}

/// The sound of one device, waiting to be mixed. Devices send nothing while nothing plays, and their clocks are not
/// quite ours, so each piece is put where its time says.
#[derive(Default)]
pub struct Track {
    /// The number of the first frame that waits.
    start: i64,
    data: VecDeque<i16>,
}
/// What two clocks may differ by before it is taken for a gap: 30 ms.
const SLACK: i64 = RATE * 30 / 1000;
impl Track {
    /// Begin with this frame.
    pub fn skip_to(&mut self, at: i64) {
        self.start = at;
        self.data.clear();
    }
    /// `at` is the number of the first frame, and `s` has two samples for each.
    pub fn put(&mut self, at: i64, s: &[i16]) {
        let next = self.start + self.data.len() as i64 / 2;
        let mut skip = 0;
        if at > next + SLACK || (self.data.is_empty() && at > next) {
            // More than ten seconds ahead is a clock gone wrong.
            let gap = at - next;
            if gap > 10 * RATE {
                return;
            }
            self.data.extend(std::iter::repeat_n(0, gap as usize * 2));
        } else if at < next - SLACK || (self.data.is_empty() && at < next) {
            skip = ((next - at) as usize * 2).min(s.len());
        }
        self.data.extend(&s[skip..]);
    }
    /// Add the next `out.len() / 2` frames to what is there.
    pub fn mix(&mut self, out: &mut [i16]) {
        let n = out.len().min(self.data.len());
        for (o, s) in out.iter_mut().zip(self.data.drain(..n)) {
            *o = o.saturating_add(s);
        }
        self.start += out.len() as i64 / 2;
    }
}

/// The parts of a stream that say how to read it (SPS and PPS), taken from the first picture. A file needs them in front.
pub fn header(annex_b: &[u8]) -> Option<Vec<u8>> {
    let mut starts = vec![];
    let mut i = 0;
    while i + 3 <= annex_b.len() {
        if annex_b[i..i + 3] == [0, 0, 1] {
            starts.push(i + 3);
            i += 3;
        } else {
            i += 1;
        }
    }
    let mut out = vec![];
    let (mut sps, mut pps) = (false, false);
    for (n, s) in starts.iter().enumerate() {
        let end = starts.get(n + 1).map_or(annex_b.len(), |e| e - 3);
        let mut unit = &annex_b[*s..end];
        while let Some((0, rest)) = unit.split_last() {
            unit = rest;
        }
        let Some(first) = unit.first() else { continue };
        match first & 31 {
            7 => sps = true,
            8 => pps = true,
            _ => continue,
        }
        out.extend([0, 0, 0, 1]);
        out.extend(unit);
    }
    (sps && pps).then_some(out)
}

/// The size of the film for a screen: as large as the screen or as high as `most`, never wider than what every
/// encoder can do, and even, because colours are kept for two by two dots.
pub fn film_size(w: u32, h: u32, most: u32) -> (u32, u32) {
    let mut k = 1.0f64;
    let short = w.min(h);
    if most > 0 && short > most {
        k = most as f64 / short as f64;
    }
    k = k.min(4096.0 / w.max(h).max(1) as f64);
    let even = |v: u32| (((v as f64 * k).round() as u32) & !1).max(2);
    (even(w), even(h))
}
/// Bits per second for a film. `quality`: 0 small, 1 good, 2 best.
pub fn bitrate(w: u32, h: u32, fps: u32, quality: u8) -> u32 {
    let per_dot = [0.06, 0.1, 0.18][quality.min(2) as usize];
    // Twice the pictures need less than twice the room: they differ less.
    let rate = w as f64 * h as f64 * 60.0 * (fps.max(1) as f64 / 60.0).powf(0.7) * per_dot;
    (rate as u32).clamp(2_000_000, 80_000_000)
}

/// How busy the graphics card is, from what Windows counts for each program and each of its parts: the busiest part,
/// with all programs added up. Names are like `pid_12_luid_0x0_0x1_phys_0_eng_3_engtype_3D`.
pub fn gpu_load<'a>(all: impl Iterator<Item = (&'a str, f64)>) -> f32 {
    let mut parts: std::collections::HashMap<&str, f64> = Default::default();
    for (name, v) in all {
        let part = name.find("luid_").map_or(name, |i| &name[i..]);
        *parts.entry(part).or_default() += v;
    }
    (parts.values().copied().fold(0.0, f64::max) / 100.0).clamp(0.0, 1.0) as f32
}

/// A name for a file from what is in front and the local time: `Chrome 2026-12-28 21.04.09`.
pub fn file_name(app: &str, local: i64) -> String {
    let app: String = app.chars().filter(|c| !c.is_control() && !r#"<>:"/\|?*"#.contains(*c)).take(60).collect();
    let app = app.trim().trim_end_matches('.');
    let (d, s) = (crate::date::Date::of(local), local.rem_euclid(86_400));
    let at = format!("{:04}-{:02}-{:02} {:02}.{:02}.{:02}", d.y, d.m, d.d, s / 3600, s / 60 % 60, s % 60);
    if app.is_empty() {
        at
    } else {
        format!("{app} {at}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pic(s: f64, key: bool) -> Chunk {
        Chunk { t: (s * SECOND as f64) as i64, key, data: vec![1; 10].into() }
    }
    #[test]
    fn the_last_seconds_begin_with_a_whole_picture() {
        let mut r = Ring::new(10 * SECOND);
        r.video(pic(0.0, false));
        assert!(r.is_empty());
        for n in 0..600 {
            r.sound(pic(n as f64 / 10.0, true));
            r.video(pic(n as f64 / 10.0, n % 20 == 0));
        }
        let (v, s) = r.clip();
        assert!(v[0].key);
        let kept = v.last().unwrap().t - v[0].t;
        assert!((10 * SECOND..=14 * SECOND).contains(&kept), "{kept}");
        assert!(s[0].t + SECOND / 20 > v[0].t && s[0].t <= v[0].t + SECOND / 10);
        assert_eq!(r.bytes(), (v.len() + s.len()) * 10);
    }
    #[test]
    fn a_still_screen_keeps_what_it_shows() {
        let mut r = Ring::new(10 * SECOND);
        r.video(pic(0.0, true));
        r.video(pic(100.0, false));
        // Without a newer whole picture the old one is all there is to begin with.
        assert_eq!(r.clip().0.len(), 2);
        r.video(pic(101.0, true));
        r.video(pic(120.0, true));
        assert_eq!(r.clip().0.iter().map(|c| c.t / SECOND).collect::<Vec<_>>(), [101, 120]);
    }
    #[test]
    fn sound_is_put_where_its_time_says() {
        let mut t = Track::default();
        // Late by 100 frames at the start: silence before it.
        t.put(100, &[5; 200]);
        let mut out = [0i16; 400];
        t.mix(&mut out);
        assert_eq!((out[199], out[200], out[399]), (0, 5, 5));
        // A few frames off is the clock of the device, not a gap.
        t.put(210, &[7; 20]);
        t.put(230, &[8; 20]);
        let mut out = [1i16; 60];
        t.mix(&mut out);
        assert_eq!((out[19], out[20], out[39], out[40], out[59]), (1, 8, 8, 9, 9));
        // What comes too late is gone.
        t.put(0, &[9; 20]);
        let mut out = [0i16; 20];
        t.mix(&mut out);
        assert_eq!(out, [0; 20]);
    }
    #[test]
    fn loud_sounds_do_not_wrap() {
        let (mut a, mut b, mut out) = (Track::default(), Track::default(), [0i16; 2]);
        a.put(0, &[30_000, -30_000]);
        b.put(0, &[30_000, -30_000]);
        a.mix(&mut out);
        b.mix(&mut out);
        assert_eq!(out, [i16::MAX, i16::MIN]);
    }
    #[test]
    fn the_head_of_a_stream() {
        let s = [0, 0, 0, 1, 9, 16, 0, 0, 0, 1, 0x67, 1, 2, 0, 0, 1, 0x68, 3, 0, 0, 0, 1, 0x65, 4, 5];
        assert_eq!(header(&s).unwrap(), [0, 0, 0, 1, 0x67, 1, 2, 0, 0, 0, 1, 0x68, 3]);
        assert_eq!(header(&[0, 0, 1, 0x65, 1]), None);
        assert_eq!(header(&[]), None);
    }
    #[test]
    fn films_have_a_size_every_encoder_takes() {
        assert_eq!(film_size(2560, 1440, 0), (2560, 1440));
        assert_eq!(film_size(2560, 1440, 1080), (1920, 1080));
        assert_eq!(film_size(1440, 2560, 1080), (1080, 1920));
        assert_eq!(film_size(5120, 1440, 0), (4096, 1152));
        assert_eq!(film_size(1367, 769, 0), (1366, 768));
        assert!(bitrate(1920, 1080, 60, 1) > bitrate(1920, 1080, 30, 1));
        assert_eq!(bitrate(320, 200, 30, 0), 2_000_000);
    }
    #[test]
    fn the_busiest_part_of_the_graphics_card() {
        let all = [("pid_1_luid_0x0_0x1_phys_0_eng_0_engtype_3D", 30.0), ("pid_2_luid_0x0_0x1_phys_0_eng_0_engtype_3D", 25.0), ("pid_2_luid_0x0_0x1_phys_0_eng_5_engtype_VideoEncode", 40.0)];
        assert!((gpu_load(all.into_iter()) - 0.55).abs() < 1e-6);
        assert_eq!(gpu_load([].into_iter()), 0.0);
    }
    #[test]
    fn files_have_names_windows_takes() {
        assert_eq!(file_name("A: B/C?", 0), "A BC 1970-01-01 00.00.00");
        assert_eq!(file_name("", 3661), "1970-01-01 01.01.01");
    }
}

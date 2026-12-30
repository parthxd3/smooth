//! QR codes for short addresses: bytes, error correction M, versions 1 to 6 (up to 106 bytes).

/// Per version: blocks, data and correction bytes in each, and the middle of the second alignment pattern.
const VERSIONS: [(usize, usize, usize, usize); 6] = [(1, 16, 10, 0), (1, 28, 16, 18), (1, 44, 26, 22), (2, 32, 18, 26), (2, 43, 24, 30), (4, 27, 16, 34)];

/// Whether each square is dark, row by row, and how many there are in a row.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Qr {
    pub size: usize,
    pub dark: Vec<bool>,
}
impl Qr {
    pub fn at(&self, x: usize, y: usize) -> bool {
        self.dark[y * self.size + x]
    }
}

fn times(mut a: u8, mut b: u8) -> u8 {
    let mut r = 0;
    while b > 0 {
        if b & 1 == 1 {
            r ^= a;
        }
        a = (a << 1) ^ if a & 0x80 != 0 { 0x1D } else { 0 };
        b >>= 1;
    }
    r
}
/// The bytes that let a reader repair the others (Reed and Solomon).
fn correction(data: &[u8], n: usize) -> Vec<u8> {
    // The product of (x - 2^i), without its first coefficient, which is 1.
    let mut g = vec![0u8; n];
    g[n - 1] = 1;
    let mut root = 1;
    for _ in 0..n {
        for i in 0..n {
            g[i] = times(g[i], root) ^ g.get(i + 1).copied().unwrap_or(0);
        }
        root = times(root, 2);
    }
    let mut rest = vec![0u8; n];
    for d in data {
        let f = d ^ rest[0];
        rest.rotate_left(1);
        rest[n - 1] = 0;
        rest.iter_mut().zip(&g).for_each(|(r, g)| *r ^= times(*g, f));
    }
    rest
}
/// Everything that is drawn as data, in the order it is drawn.
fn stream(text: &[u8], (blocks, data, fix, _): (usize, usize, usize, usize)) -> Vec<u8> {
    let room = blocks * data;
    // Four bits that say "bytes", eight for how many, and the bytes, all moved by half a byte.
    let mut all = vec![0x40 | (text.len() >> 4) as u8];
    let mut left = (text.len() as u8) << 4;
    for b in text {
        all.push(left | b >> 4);
        left = b << 4;
    }
    all.push(left);
    all.extend([0xEC, 0x11].into_iter().cycle().take(room - all.len()));
    let parts: Vec<&[u8]> = all.chunks(data).collect();
    let fixes: Vec<Vec<u8>> = parts.iter().map(|p| correction(p, fix)).collect();
    let data = (0..data).flat_map(|i| parts.iter().map(move |p| p[i]));
    let fix = (0..fix).flat_map(|i| fixes.iter().map(move |p| p[i]));
    data.chain(fix).collect()
}
/// What tells the reader the level of correction and the mask.
fn format(mask: u32) -> u32 {
    // Level M is 00.
    let mut rest = mask << 10;
    for i in (10..15).rev() {
        if rest >> i & 1 == 1 {
            rest ^= 0x537 << (i - 10);
        }
    }
    (mask << 10 | rest) ^ 0x5412
}
fn masked(mask: u32, x: usize, y: usize) -> bool {
    0 == match mask {
        0 => (x + y) % 2,
        1 => y % 2,
        2 => x % 3,
        3 => (x + y) % 3,
        4 => (y / 2 + x / 3) % 2,
        5 => x * y % 2 + x * y % 3,
        6 => (x * y % 2 + x * y % 3) % 2,
        _ => ((x + y) % 2 + x * y % 3) % 2,
    }
}
/// How hard it is to read: long runs, blocks, what looks like a corner, and too much of one colour.
fn trouble(q: &Qr) -> usize {
    let n = q.size;
    let mut p = 0;
    for turned in [false, true] {
        let at = |a: usize, b: usize| if turned { q.at(a, b) } else { q.at(b, a) };
        for a in 0..n {
            let mut run = 1;
            for b in 1..=n {
                if b < n && at(a, b) == at(a, b - 1) {
                    run += 1;
                } else {
                    p += if run >= 5 { run - 2 } else { 0 };
                    run = 1;
                }
            }
            for b in 0..=n - 11 {
                let bits = (0..11).fold(0, |v, i| v << 1 | at(a, b + i) as u32);
                p += if matches!(bits, 0b10111010000 | 0b00001011101) { 40 } else { 0 };
            }
        }
    }
    for y in 1..n {
        for x in 1..n {
            let c = q.at(x, y);
            p += if c == q.at(x - 1, y) && c == q.at(x, y - 1) && c == q.at(x - 1, y - 1) { 3 } else { 0 };
        }
    }
    let share = q.dark.iter().filter(|d| **d).count() * 100 / (n * n);
    p + share.abs_diff(50) / 5 * 10
}

/// `None` when it is too long.
pub fn code(text: &str) -> Option<Qr> {
    let v = VERSIONS.iter().position(|v| text.len() + 2 <= v.0 * v.1)?;
    let n = 21 + 4 * v;
    let mut q = Qr { size: n, dark: vec![false; n * n] };
    // Squares that are not data.
    let mut fixed = vec![false; n * n];
    let mut set = |x: usize, y: usize, on: bool| (q.dark[y * n + x], fixed[y * n + x]) = (on, true);
    for i in 0..n {
        set(i, 6, i % 2 == 0);
        set(6, i, i % 2 == 0);
    }
    for (cx, cy) in [(3, 3), (n - 4, 3), (3, n - 4)] {
        for y in 0..n {
            for x in 0..n {
                let far = x.abs_diff(cx).max(y.abs_diff(cy));
                if far <= 4 {
                    set(x, y, far != 2 && far != 4);
                }
            }
        }
    }
    let a = VERSIONS[v].3;
    for (x, y) in (0..25).map(|i| (i % 5, i / 5)).filter(|_| a > 0) {
        set(a + x - 2, a + y - 2, x.abs_diff(2).max(y.abs_diff(2)) != 1);
    }
    // Where the format goes, twice; the first bit first.
    let first = |i: usize| match i {
        0..=5 => (8, i),
        6 | 7 => (8, i + 1),
        8 => (7, 8),
        _ => (14 - i, 8),
    };
    let second = |i: usize| if i < 8 { (n - 1 - i, 8) } else { (8, n - 15 + i) };
    for (x, y) in (0..15).flat_map(|i| [first(i), second(i)]) {
        set(x, y, false);
    }
    set(8, n - 8, true);

    let bytes = stream(text.as_bytes(), VERSIONS[v]);
    let mut bits = bytes.iter().flat_map(|b| (0..8).rev().map(move |i| b >> i & 1 == 1));
    // In pairs of columns from the right, up and down in turns, and past the one with the timing.
    for (k, right) in (1..n).rev().step_by(2).map(|r| if r <= 6 { r - 1 } else { r }).enumerate() {
        for i in 0..n {
            let y = if k % 2 == 0 { n - 1 - i } else { i };
            for x in [right, right.wrapping_sub(1)] {
                if x < n && !fixed[y * n + x] {
                    q.dark[y * n + x] = bits.next().unwrap_or(false);
                }
            }
        }
    }
    (0..8)
        .map(|mask| {
            let mut m = q.clone();
            for i in (0..n * n).filter(|i| !fixed[*i]) {
                m.dark[i] ^= masked(mask, i % n, i / n);
            }
            let f = format(mask);
            for i in 0..15 {
                for (x, y) in [first(i), second(i)] {
                    m.dark[y * n + x] = f >> i & 1 == 1;
                }
            }
            m
        })
        .min_by_key(trouble)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Read it again the way a phone does, knowing nothing of how it was made but the size.
    fn read(q: &Qr) -> String {
        let n = q.size;
        let v = (n - 21) / 4;
        let mut f = 0;
        for (i, (x, y)) in [(0, 8), (1, 8), (2, 8), (3, 8), (4, 8), (5, 8), (7, 8), (8, 8), (8, 7), (8, 5), (8, 4), (8, 3), (8, 2), (8, 1), (8, 0)].into_iter().enumerate() {
            f |= (q.at(x, y) as u32) << (14 - i);
        }
        let mask = (0..8).find(|m| format(*m) == f).expect("a format");
        let a = [6, 18, 22, 26, 30, 34][v];
        let plain = |x: usize, y: usize| {
            let corner = x < 9 && (y < 9 || y >= n - 8) || y < 9 && x >= n - 8;
            let align = v > 0 && x.abs_diff(a) <= 2 && y.abs_diff(a) <= 2;
            !(corner || align || x == 6 || y == 6)
        };
        let (mut bits, mut x, mut up) = (vec![], n as i32 - 1, true);
        while x > 0 {
            if x == 6 {
                x -= 1;
            }
            for i in 0..n {
                let y = if up { n - 1 - i } else { i };
                for x in [x as usize, x as usize - 1] {
                    if plain(x, y) {
                        bits.push(q.at(x, y) ^ masked(mask, x, y));
                    }
                }
            }
            up = !up;
            x -= 2;
        }
        let bytes: Vec<u8> = bits.as_chunks::<8>().0.iter().map(|b| b.iter().fold(0, |v, x| v << 1 | *x as u8)).collect();
        let (blocks, data, fix, _) = VERSIONS[v];
        assert_eq!(bytes.len(), blocks * (data + fix));
        let mut all = vec![];
        for b in 0..blocks {
            let d: Vec<u8> = (0..data).map(|i| bytes[i * blocks + b]).collect();
            let c: Vec<u8> = (0..fix).map(|i| bytes[blocks * data + i * blocks + b]).collect();
            assert_eq!(correction(&d, fix), c);
            all.extend(d);
        }
        assert_eq!(all[0] >> 4, 4, "bytes");
        let len = ((all[0] & 15) << 4 | all[1] >> 4) as usize;
        String::from_utf8((0..len).map(|i| all[i + 1] << 4 | all[i + 2] >> 4).collect()).unwrap()
    }
    #[test]
    fn the_numbers_of_the_standard() {
        // The example every explanation of QR codes uses: HELLO WORLD in version 1, level M.
        let d = [32, 91, 11, 120, 209, 114, 220, 77, 67, 64, 236, 17, 236, 17, 236, 17];
        assert_eq!(correction(&d, 10), [196, 35, 39, 119, 235, 215, 231, 226, 93, 23]);
        // From the table of formats: level M with masks 0, 5 and 7.
        assert_eq!([format(0), format(5), format(7)], [0b101010000010010, 0b100000011001110, 0b100101010100000]);
    }
    #[test]
    fn can_be_read_again() {
        for len in [1, 14, 15, 26, 42, 51, 62, 63, 84, 85, 106] {
            let text: String = "http://192.168.178.121:51234/".chars().chain("Ab3_".chars().cycle()).take(len).collect();
            let q = code(&text).unwrap();
            assert_eq!(read(&q), text);
            // The square next to the lower left corner is always dark, and the corners are where they belong.
            assert!(q.at(8, q.size - 8) && q.at(0, 0) && q.at(q.size - 1, 0) && q.at(0, q.size - 1) && !q.at(q.size - 8, 0));
        }
        assert_eq!(code(&"x".repeat(107)), None);
    }
}

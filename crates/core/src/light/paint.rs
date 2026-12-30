//! What the effects look like. A colour depends on nothing but the moment and the place, so all devices show the same
//! picture without talking to each other, and nothing has to be remembered from one picture to the next.
use super::{hue, mix, Effect, Feel, Look, Rgb};
use crate::feeds::Sky;
use std::f64::consts::TAU;

/// Red, green and blue from 0 to 1. Lights add up, and what is too much is cut off at the end.
type Light = [f32; 3];
const WHITE: Light = [1.0; 3];

fn lit(c: Rgb) -> Light {
    c.map(|v| v as f32 / 255.0)
}
fn times(c: Light, k: f32) -> Light {
    c.map(|v| v * k)
}
fn add(to: &mut Light, c: Light, k: f32) {
    to.iter_mut().zip(c).for_each(|(t, v)| *t += v * k);
}
fn blend(a: Light, b: Light, t: f32) -> Light {
    let t = t.clamp(0.0, 1.0);
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}
/// 0 below `from`, 1 above `to`, and a gentle slope in between.
fn slope(from: f32, to: f32, v: f32) -> f32 {
    let t = ((v - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
/// A hill of the height 1 around 0.
fn hill(d: f32, width: f32) -> f32 {
    (-(d / width).powi(2)).exp()
}
fn wave(t: f64) -> f32 {
    (t.fract() * TAU).sin() as f32
}
/// From 0 up to 1 and back.
fn round(t: f32) -> f32 {
    0.5 - 0.5 * (t * std::f32::consts::TAU).cos()
}
/// The number of a moment and how much of it is over.
fn split(t: f64) -> (u32, f32) {
    let whole = t.floor();
    (whole as i64 as u32, (t - whole) as f32)
}
/// A number from 0 to 1 that looks like chance and is always the same.
fn chance(a: u32, b: u32) -> f32 {
    let mut x = a.wrapping_mul(0x9E37_79B1) ^ b.wrapping_mul(0x85EB_CA77);
    x = (x ^ x >> 15).wrapping_mul(0x2C1B_3C6D);
    x = (x ^ x >> 12).wrapping_mul(0x297A_2D39);
    ((x ^ x >> 15) & 0xFFFF) as f32 / 65535.0
}
/// Clouds: chance without edges, along the lamps and in time.
fn cloud(x: f64, t: f64, seed: u32) -> f32 {
    let ((x, i), (t, k)) = (split(x), split(t));
    let soft = |v: f32| v * v * (3.0 - 2.0 * v);
    let (i, k) = (soft(i), soft(k));
    let at = |dx: u32, dt: u32| chance(x.wrapping_add(dx).wrapping_mul(31).wrapping_add(seed), t.wrapping_add(dt));
    let (a, b) = (at(0, 0) + (at(1, 0) - at(0, 0)) * i, at(0, 1) + (at(1, 1) - at(0, 1)) * i);
    a + (b - a) * k
}

/// Curtains of light that fold over each other.
fn aurora(l: &Look, t: f64, x: f64) -> Light {
    let folds = cloud(x * 3.6 + t * 1.6, t * 4.0, 1) * 0.6 + cloud(x * 7.5 - t * 2.4, t * 6.0, 2) * 0.4;
    let rays = 0.78 + 0.22 * cloud(x * 16.0 + t * 3.0, t * 20.0, 3);
    let colour = blend(lit(l.first), lit(l.second), slope(0.3, 0.7, cloud(x * 1.6 - t, t * 3.0, 4)));
    times(colour, 0.08 + 0.92 * slope(0.26, 0.62, folds) * rays)
}
/// Swell of two lengths, with foam where the two meet.
fn ocean(l: &Look, t: f64, x: f64, way: f64) -> Light {
    let high = 0.5 + 0.27 * wave(way * 1.2 + t * 3.0) + 0.14 * wave(way * 2.9 + t * 5.0 + 0.3) + 0.2 * (cloud(x * 6.0, t * 10.0, 5) - 0.5);
    let mut c = times(blend(lit(l.second), lit(l.first), slope(0.15, 0.8, high)), 0.3 + 0.7 * high.clamp(0.0, 1.0));
    add(&mut c, WHITE, 0.7 * slope(0.74, 0.95, high));
    c
}
/// Warm drops that rise, meet and part again.
fn lava(l: &Look, t: f64, x: f64) -> Light {
    let drops = cloud(x * 4.2 + t * 0.9, t * 3.4, 6) * 0.7 + cloud(x * 8.0 - t, t * 5.0, 7) * 0.3;
    let mut c = blend(times(lit(l.second), 0.4), lit(l.first), slope(0.36, 0.56, drops));
    add(&mut c, WHITE, 0.3 * slope(0.58, 0.82, drops));
    c
}
/// How long ago lightning struck, in seconds, and where. Never more than three flashes in a second, whatever the speed:
/// more than that can harm people.
fn strikes(l: &Look, t: f64) -> impl Iterator<Item = (f32, f32)> {
    let rate = l.rate() as f64;
    let often = (1.0 / (rate * 1.5)).min(2.4);
    let (now, over) = split(t * often);
    [1u32, 0].into_iter().filter_map(move |back| {
        let n = now.wrapping_sub(back);
        let age = (over + back as f32 - chance(n, 92) * 0.35) / (often * rate) as f32;
        (chance(n, 91) < 0.75 && age >= 0.0).then(|| (age, chance(n, 93)))
    })
}
fn storm(l: &Look, t: f64, n: u32, x: f64) -> Light {
    let mut c = blend([0.01, 0.015, 0.07], [0.09, 0.12, 0.3], cloud(x * 2.0 + t * 1.5, t * 4.0, 8));
    add(&mut c, [0.25, 0.5, 1.0], 0.22 * slope(0.7, 0.95, cloud(n as f64 * 7.0, t * 50.0, 9)));
    for (age, place) in strikes(l, t) {
        // It strikes twice, the second time with an afterglow.
        let bright = (-age * 14.0).exp() + if age > 0.22 { 0.8 * (-(age - 0.22) * 5.0).exp() } else { 0.0 };
        add(&mut c, [0.78, 0.86, 1.0], bright * (0.35 + 0.65 * hill(x as f32 - place, 0.3)));
    }
    c
}
/// Drops that fall here and there, and the rings they leave.
fn rain(l: &Look, t: f64, at: f32) -> Light {
    let mut c = times(lit(l.second), 0.05);
    let (now, over) = split(t * 18.0);
    for back in 0..7u32 {
        let n = now.wrapping_sub(back);
        let age = over + back as f32 - chance(n, 12) * 0.8;
        if age < 0.0 {
            continue;
        }
        let far = (at - chance(n, 11)).abs();
        let drop = hill(far, 0.03) * (-age * 2.5).exp() + 0.8 * hill(far - age * 0.075, 0.035) * (-age * 0.55).exp();
        add(&mut c, lit(if chance(n, 13) < 0.5 { l.first } else { l.second }), drop * (1.0 - age / 7.0).max(0.0));
    }
    c
}
/// Glowing dust with stars in front of it.
fn galaxy(l: &Look, t: f64, n: u32, x: f64) -> Light {
    let dust = cloud(x * 2.2 - t * 1.4, t * 2.0, 14) * 0.6 + cloud(x * 5.5 + t * 0.8, t * 3.0, 15) * 0.4;
    let colour = blend(lit(l.second), lit(l.first), slope(0.3, 0.7, cloud(x * 1.8 + t, t * 2.4, 16)));
    let mut c = times(colour, 0.05 + 0.5 * slope(0.3, 0.75, dust));
    let (turn, over) = split(t * 5.0 + chance(n, 17) as f64);
    if chance(n, turn.wrapping_add(18)) > 0.84 {
        add(&mut c, [0.95, 0.97, 1.0], round(over).powi(3));
    }
    c
}
/// Little lamps that wander about in the dark.
fn fireflies(l: &Look, t: f64, at: f32) -> Light {
    let mut c = times(lit(l.second), 0.05 + 0.12 * cloud(at as f64 * 3.0, t * 2.0, 19));
    for k in 0..8u32 {
        let place = 0.5 + (cloud(k as f64 * 13.0, t + k as f64 * 0.37, 20 + k) - 0.5) * 1.6;
        let (_, over) = split(t * (2.6 + 2.0 * chance(k, 28)) as f64 + chance(k, 29) as f64);
        add(&mut c, lit(l.first), hill(at - place, 0.045) * round(over).powi(2));
    }
    c
}
/// Waves of colour that run through each other.
fn plasma(t: f64, x: f64) -> Light {
    let v = wave(x * 0.9 + t * 1.7) + wave(x * 0.55 - t * 1.1 + 0.2) + wave(cloud(x * 2.0, t * 2.0, 30) as f64 * 0.6 + t * 0.7);
    times(lit(hue(v * 0.16 + (t * 0.4).fract() as f32)), 0.72 + 0.28 * wave(x * 1.4 - t * 2.3))
}
/// Shooting stars, each as fast and as long as it likes.
fn meteors(l: &Look, t: f64, n: u32, along: f32) -> Light {
    let mut c = times(lit(l.second), 0.03);
    for k in 0..6u32 {
        let (turn, over) = split(t * (3.0 + 2.5 * chance(k, 31)) as f64 + 7.0 * chance(k, 32) as f64);
        if chance(turn, k + 33) > 0.7 {
            continue;
        }
        let tail = 0.22 + 0.3 * chance(turn, k + 41);
        let behind = over * 1.7 - 0.05 - along;
        let bright = match behind {
            b if b > tail || b < -0.03 => continue,
            b if b < 0.0 => 1.0 + b / 0.03,
            // What it leaves behind glitters.
            b => (1.0 - b / tail).powf(2.2) * if b < 0.03 { 1.0 } else { 0.6 + 0.4 * cloud(n as f64 * 5.0, t * 90.0, k) },
        };
        add(&mut c, blend(lit(l.first), lit(l.second), behind / tail), bright);
    }
    c
}
/// An eye that looks from one end to the other.
fn scanner(l: &Look, t: f64, at: f32) -> Light {
    let eye = (0..12).map(|i| hill(at - (0.05 + 0.9 * round((t * 4.0 - i as f64 * 0.017).rem_euclid(1.0) as f32)), 0.05) * (-0.27 * i as f32).exp()).fold(0.0, f32::max);
    blend(times(lit(l.second), 0.1), lit(l.first), eye)
}
fn fireworks(l: &Look, t: f64, n: u32, at: f32) -> Light {
    const RISE: f32 = 0.28;
    // Fewer than three of them burst in a second, whatever the speed.
    let often = (1.0 / (l.rate() as f64 * 1.1)).min(3.6);
    let mut c = [0.004, 0.006, 0.03];
    for k in 0..3u32 {
        let (turn, over) = split(t * often + k as f64 / 3.0 + 0.2 * chance(k, 51) as f64);
        let place = 0.12 + 0.76 * chance(turn, k + 52);
        if over < RISE {
            // From the end that is nearer, and slower the higher it gets.
            let (start, way) = (if place < 0.5 { 0.0 } else { 1.0 }, 1.0 - (1.0 - over / RISE).powi(2));
            add(&mut c, [1.0, 0.62, 0.25], 0.65 * hill(at - (start + (place - start) * way), 0.02));
            continue;
        }
        let age = (over - RISE) / (1.0 - RISE);
        let (wide, far) = (0.27 * (1.0 - (-age * 5.0).exp()), (at - place).abs());
        let first = chance(turn, k + 56);
        add(&mut c, WHITE, (-age * 20.0).exp() * hill(far, 0.08));
        add(&mut c, lit(hue(first)), 1.1 * hill(far - wide, 0.035) * (-age * 2.6).exp() * (1.0 - age));
        // The sparks fall behind and go out one by one.
        let spark = cloud(n as f64 * 3.0, t * 110.0, k + 60);
        add(&mut c, lit(hue(first + 0.12 + 0.3 * chance(turn, k + 58))), slope(wide, wide * 0.7, far) * (-age * 3.4).exp() * slope(0.25, 0.8, spark) * (1.0 - age));
    }
    c
}
/// Folded twice, so that all of it is there four times and more. The folds move.
fn kaleidoscope(t: f64, x: f64) -> Light {
    let fold = |v: f64| (v.rem_euclid(2.0) - 1.0).abs();
    let once = fold((x - 0.5).abs() * 2.4 + t * 0.9);
    let twice = fold(once * (2.2 + 0.7 * wave(t * 0.7) as f64) + t * 0.6);
    let glass = slope(0.0, 0.3, twice as f32) * (0.75 + 0.25 * wave(once * 1.5 + t));
    times(lit(hue((twice * 0.45 + once * 0.3 + t * 0.7).rem_euclid(1.0) as f32)), 0.12 + 0.88 * glass)
}
/// Five tubes. One of them has a loose contact, and only every other second at most.
fn neon(l: &Look, t: f64, n: u32, at: f32) -> Light {
    let tube = (at * 5.0).clamp(0.0, 4.99);
    let (which, inside) = (tube as u32, tube.fract());
    let rate = l.rate() as f64;
    let often = (1.0 / (rate * 2.2)).min(1.8);
    let (now, over) = split(t * often);
    let age = over / (often * rate) as f32 - 0.5 * chance(now, 101);
    let gone = |from: f32, long: f32| slope(from, from + 0.04, age) * slope(from + long, from + long - 0.04, age);
    let on = if chance(now, 102) < 0.7 && which == (chance(now, 103) * 4.99) as u32 { 1.0 - 0.9 * gone(0.1, 0.13).max(gone(0.35, 0.5)) } else { 1.0 };
    let ends = slope(0.0, 0.16, inside) * slope(1.0, 0.84, inside);
    let hum = 0.94 + 0.06 * cloud(n as f64 * 0.7, t * 30.0, 104);
    let own = lit(if which % 2 == 0 { l.first } else { l.second });
    let mut c = times(own, (0.06 + 0.94 * ends * on) * hum);
    add(&mut c, WHITE, 0.16 * ends * on);
    c
}
/// Four flames that flicker in a draught, each in its own way.
fn candles(l: &Look, t: f64, at: f32) -> Light {
    let mut c = times(lit(l.second), 0.05);
    for k in 0..4u32 {
        let own = |fast: f64, seed: u32| cloud(k as f64 * 9.0, t * fast, seed + k);
        let high = 0.62 + 0.38 * (0.6 * own(11.0, 111) + 0.4 * own(23.0, 121));
        let place = (k as f32 + 0.5) / 4.0 + 0.035 * (own(6.0, 131) - 0.5);
        let far = at - place;
        add(&mut c, lit(l.second), 0.75 * high * hill(far, 0.085));
        add(&mut c, lit(l.first), high * hill(far, 0.045));
        add(&mut c, WHITE, 0.22 * high.powi(2) * hill(far, 0.018));
    }
    c
}
/// Flakes that drift to and fro until they have melted.
fn snow(l: &Look, t: f64, at: f32) -> Light {
    let mut c = times(lit(l.second), 0.16 + 0.14 * cloud(at as f64 * 2.5, t * 1.5, 141));
    for k in 0..11u32 {
        let (turn, over) = split(t * (1.6 + 1.4 * chance(k, 142)) as f64 + 5.0 * chance(k, 143) as f64);
        let drift = 0.07 * wave(over as f64 * 1.4 + chance(turn, k + 144) as f64);
        let place = chance(turn, k + 156) + drift;
        add(&mut c, lit(l.first), 0.9 * hill(at - place, 0.02) * slope(0.0, 0.25, over) * slope(1.0, 0.55, over));
    }
    c
}
/// They go down in steps, and what they leave behind keeps changing for a while.
fn digits(l: &Look, t: f64, along: f32) -> Light {
    const SIGNS: f32 = 40.0;
    let sign = (along * SIGNS).floor();
    let mut c = times(lit(l.second), 0.1);
    for k in 0..6u32 {
        let (turn, over) = split(t * (3.0 + 3.0 * chance(k, 161)) as f64 + 7.0 * chance(k, 162) as f64);
        let tail = 0.25 + 0.3 * chance(turn, k + 163);
        let behind = ((over * 1.6 * SIGNS).floor() - sign) / SIGNS;
        if behind < 0.0 || behind > tail || chance(turn, k + 170) > 0.8 {
            continue;
        }
        let left = 1.0 - behind / tail;
        let shine = 0.35 + 0.65 * cloud(sign as f64 * 3.0, t * 45.0, k + 180);
        add(&mut c, blend(lit(l.second), lit(l.first), left * 1.4), left * shine);
        if behind < 0.5 / SIGNS {
            add(&mut c, WHITE, 0.75);
        }
    }
    c
}
/// The beam goes round, and what it has met glows on.
fn radar(l: &Look, t: f64, along: f32) -> Light {
    let beam = t * 2.6;
    let behind = split(beam - along as f64).1;
    let mut c = times(lit(l.first), 0.06 + 0.94 * (1.0 - behind).powi(5));
    for k in 0..4u32 {
        let place = 0.08 + 0.84 * cloud(k as f64 * 11.0, t * 0.2, 191 + k);
        let (met, since) = split(beam - place as f64);
        if chance(met / 3, k + 196) > 0.45 {
            add(&mut c, lit(l.second), 1.2 * hill(along - place, 0.028) * (1.0 - since).powf(1.5));
        }
    }
    c
}
/// Bulbs of both colours by turns.
fn marching(l: &Look, t: f64, along: f32) -> Light {
    let (bulb, inside) = split(along as f64 * 9.0 - t * 7.0);
    let own = lit(if bulb % 2 == 0 { l.first } else { l.second });
    let on = round(inside).powi(2);
    let mut c = times(own, 0.04 + 0.96 * on);
    add(&mut c, WHITE, 0.2 * on.powi(3));
    c
}
/// Every jump is as high as physics has it, and after six of them the ball is thrown again.
fn balls(l: &Look, t: f64, along: f32) -> Light {
    const KEEPS: f32 = 0.78;
    const JUMPS: i32 = 6;
    let mut c = times(lit(l.second), 0.03);
    for k in 0..3u32 {
        let (turn, over) = split(t * (1.5 + 0.35 * k as f64) + k as f64 * 0.37);
        // How long a jump takes goes with the speed at which it begins, and how high it is with the square of that.
        let all = (1.0 - KEEPS.powi(JUMPS)) / (1.0 - KEEPS);
        let (mut left, mut speed) = (over * all, 1.0f32);
        while left > speed && speed > KEEPS.powi(JUMPS) {
            left -= speed;
            speed *= KEEPS;
        }
        let part = (left / speed).clamp(0.0, 1.0);
        let top = 0.7 + 0.26 * chance(turn, k + 201);
        let high = 0.03 + top * speed * speed * 4.0 * part * (1.0 - part);
        let own = match k {
            0 => lit(l.first),
            1 => lit(l.second),
            _ => blend(blend(lit(l.first), lit(l.second), 0.5), WHITE, 0.35),
        };
        // It comes and goes softly, for a ball that is thrown again is another one.
        let there = slope(0.0, 0.03, over) * slope(1.0, 0.93, over);
        add(&mut c, own, there * hill(along - high, 0.035));
    }
    c
}
/// A bar that is as long as the sound is loud.
fn level(l: &Look, f: &Feel, along: f32) -> Light {
    let own = blend(lit(l.first), lit(l.second), slope(0.4, 0.95, along));
    let loud = f.sound.clamp(0.0, 1.0);
    let bar = slope(loud + 0.02, loud - 0.02, along) * slope(0.0, 0.04, loud);
    let mut c = times(own, 0.05 + 0.95 * bar);
    add(&mut c, WHITE, 0.45 * hill(along - loud, 0.025) * slope(0.05, 0.2, loud));
    c
}
/// Every beat gives the tiles new colours. When there has been none for a while, they go out.
fn dance(f: &Feel, at: f32) -> Light {
    let tile = (at * 8.0).clamp(0.0, 7.99);
    let (which, inside) = (tile as u32, tile.fract());
    let rest = times(lit(hue(at)), 0.08);
    let Some((age, n)) = f.beats.first() else { return rest };
    let own = |n: u32| lit(hue((chance(which, n) * 6.0).floor() / 6.0));
    let edge = slope(0.0, 0.1, inside) * slope(1.0, 0.9, inside);
    let c = times(blend(own(n.wrapping_sub(1)), own(*n), slope(0.0, 0.22, *age)), 0.25 + 0.75 * edge);
    blend(rest, c, slope(2.9, 1.6, *age))
}
/// The short hand is wide and has the first colour, the long one the second. A little light marks every hour.
fn clock(l: &Look, f: &Feel, along: f32) -> Light {
    // The dial goes round: what leaves it at the end comes back at the beginning.
    let hand = |place: f32, width: f32| {
        let far = (along - place).rem_euclid(1.0);
        hill(far.min(1.0 - far), width)
    };
    let mark = (along * 12.0).fract();
    let mut c = times(WHITE, 0.05 * hill(mark.min(1.0 - mark), 0.12));
    add(&mut c, lit(l.first), hand((f.minute / 720.0).fract(), 0.05));
    add(&mut c, lit(l.second), hand((f.minute / 60.0).fract(), 0.022));
    c
}
/// Two beats and a rest, as felt from the middle outwards.
fn heartbeat(l: &Look, f: &Feel, at: f32) -> Light {
    let now = (f.heart - (at - 0.5).abs() as f64 * 0.12).rem_euclid(1.0) as f32;
    times(lit(l.first), 0.05 + 0.95 * (hill(now - 0.16, 0.07) + 0.6 * hill(now - 0.42, 0.09)).min(1.0))
}
/// The low notes on one side, the high ones on the other.
fn spectrum(l: &Look, f: &Feel, along: f32) -> Light {
    let last = f.bands.len() - 1;
    let x = (along * f.bands.len() as f32 - 0.5).clamp(0.0, last as f32);
    let i = x as usize;
    let loud = f.bands[i] + (f.bands[(i + 1).min(last)] - f.bands[i]) * (x - i as f32);
    let mut c = times(blend(lit(l.first), lit(l.second), along), 0.05 + 0.95 * loud.clamp(0.0, 1.0).powf(1.5));
    add(&mut c, WHITE, 0.3 * slope(0.85, 1.0, loud));
    c
}
/// Every beat runs from the middle to both ends.
fn shock(l: &Look, f: &Feel, at: f32) -> Light {
    let mut c = times(lit(l.second), 0.05 + 0.2 * f.sound);
    for (age, n) in &f.beats {
        let colour = if n % 2 == 0 { l.first } else { mix(l.first, l.second, 0.65) };
        add(&mut c, lit(colour), hill((at - 0.5).abs() - age * 0.8, 0.09) * (-age * 1.7).exp());
    }
    c
}
/// The colours of the cover flow by.
fn album(l: &Look, f: &Feel, t: f64, way: f64) -> Light {
    let own = [l.first, l.second];
    let all = if f.cover.is_empty() { &own[..] } else { &f.cover[..] };
    let x = (way * 0.8 + t * 1.6).rem_euclid(1.0) * all.len() as f64;
    let i = (x as usize).min(all.len() - 1);
    times(blend(lit(all[i]), lit(all[(i + 1) % all.len()]), slope(0.2, 0.8, x.fract() as f32)), 0.55 + 0.45 * f.sound)
}
/// Every key makes a ring somewhere. The more there are, the hotter it gets.
fn typing(l: &Look, f: &Feel, at: f32) -> Light {
    let warm = blend(lit(l.first), lit(l.second), f.heat);
    let mut c = times(warm, 0.06 + 0.3 * f.heat);
    for (age, n) in &f.taps {
        add(&mut c, blend(warm, WHITE, 0.3), hill((at - chance(*n, 81)).abs() - age * 0.5, 0.05) * (-age * 2.4).exp());
    }
    c
}
/// The colours of the sky at this time of the day, with the sun where it is.
fn daylight(f: &Feel, at: f32) -> Light {
    // By how many minutes the sun is up, or gone if below 0.
    const SKY: [(f32, Light); 8] = [
        (-100.0, [0.01, 0.02, 0.13]),
        (-45.0, [0.13, 0.05, 0.36]),
        (-15.0, [0.62, 0.12, 0.38]),
        (5.0, [1.0, 0.27, 0.08]),
        (40.0, [1.0, 0.53, 0.18]),
        (110.0, [1.0, 0.82, 0.55]),
        (220.0, [1.0, 0.95, 0.86]),
        (330.0, [0.86, 0.94, 1.0]),
    ];
    let (rise, set) = f.outside.sun;
    let up = (f.minute - rise).min(set - f.minute);
    let sun = ((f.minute - rise) / (set - rise).max(1.0)).clamp(0.0, 1.0);
    // Where the sun is it is still day when night comes from the other side.
    let up = up + 25.0 - (at - sun).abs() * 50.0;
    let i = SKY.iter().rposition(|s| s.0 <= up).unwrap_or(0).min(SKY.len() - 2);
    let (a, b) = (SKY[i], SKY[i + 1]);
    let near = if up > 0.0 { 0.65 + 0.35 * hill(at - sun, 0.4) } else { 1.0 };
    times(blend(a.1, b.1, (up - a.0) / (b.0 - a.0)), near)
}
/// What one would see outside.
fn weather(l: &Look, f: &Feel, t: f64, n: u32, at: f32) -> Light {
    let (x, day) = (at as f64, f.outside.day);
    let sky = |clouds: f32| {
        let clear = if day {
            blend([0.06, 0.36, 1.0], [1.0, 0.72, 0.2], 1.3 * hill(at - 0.5 - 0.3 * wave(t * 0.6), 0.28))
        } else {
            galaxy(&Look { first: [50, 70, 200], second: [10, 20, 110], ..*l }, t, n, x)
        };
        let grey = times([0.62, 0.7, 0.82], if day { 0.8 } else { 0.25 });
        blend(clear, grey, clouds * slope(0.35, 0.65, cloud(x * 2.4 - t * 2.0, t * 2.0, 85)))
    };
    let water = Look { first: [70, 150, 255], second: [0, 90, 255], ..*l };
    match f.outside.sky {
        Sky::Clear => sky(0.0),
        Sky::Partly => sky(0.9),
        Sky::Cloudy | Sky::Fog => {
            let (low, high) = if f.outside.sky == Sky::Fog { ([0.42, 0.46, 0.5], [0.6, 0.63, 0.66]) } else { ([0.16, 0.2, 0.3], [0.55, 0.63, 0.76]) };
            times(blend(low, high, cloud(x * 2.0 - t * 1.6, t * 2.4, 86)), if day { 1.0 } else { 0.4 })
        }
        Sky::Rain => rain(&water, t, at),
        Sky::Snow => {
            let mut c = if day { [0.1, 0.18, 0.36] } else { [0.03, 0.06, 0.17] };
            let (turn, over) = split(t * 5.0 + chance(n, 87) as f64);
            if chance(n, turn.wrapping_add(88)) > 0.55 {
                add(&mut c, WHITE, 0.85 * round(over).powi(2));
            }
            c
        }
        Sky::Storm => storm(l, t, n, x),
    }
}

/// The colour of lamp `n`, which is at `at` between the left end, 0, and the right end, 1.
pub fn colour(l: &Look, f: &Feel, n: u32, at: f32) -> Rgb {
    let t = f.turns;
    let turn = t.fract() as f32;
    let whole = split(t).0;
    let way = if l.reverse { at } else { 1.0 - at };
    let (first, second, x) = (lit(l.first), lit(l.second), at as f64);
    let c = match l.effect {
        Effect::Static => first,
        Effect::Breathing => times(first, 0.04 + 0.96 * round(turn).powf(1.6)),
        Effect::Cycle => lit(hue(turn)),
        Effect::Wave => lit(hue(turn + way)),
        Effect::Gradient => blend(first, second, round(turn + way * 0.75)),
        Effect::Plasma => plasma(t, x),
        Effect::Kaleidoscope => kaleidoscope(t, x),
        Effect::Neon => neon(l, t, n, at),
        Effect::Aurora => aurora(l, t, x),
        Effect::Ocean => ocean(l, t, x, way as f64),
        Effect::Lava => lava(l, t, x),
        Effect::Fire => {
            // Two flickers of different length on top of each other.
            let flicker = |fast: f64, seed: u32| {
                let (i, k) = split(t * fast);
                let (a, b) = (chance(i, n * 31 + seed), chance(i.wrapping_add(1), n * 31 + seed));
                a + (b - a) * k
            };
            let heat = flicker(17.0, 1) * 0.6 + flicker(41.0, 2) * 0.4;
            times(blend([1.0, 0.118, 0.0], [1.0, 0.55, 0.04], heat), 0.35 + 0.65 * heat)
        }
        Effect::Storm => storm(l, t, n, x),
        Effect::Rain => rain(l, t, at),
        Effect::Galaxy => galaxy(l, t, n, x),
        Effect::Twinkle => {
            // Each lamp has a time of its own, and every time it lights up it is another one's turn.
            let own = turn + chance(n, 1);
            let time = whole.wrapping_add(own as u32);
            let bright = round((own.fract() * 1.6).min(1.0)).powi(2) * if chance(n, time.wrapping_add(7)) > 0.35 { 1.0 } else { 0.15 };
            times(if chance(time, n.wrapping_add(3)) > 0.5 { first } else { second }, 0.06 + 0.94 * bright)
        }
        Effect::Fireflies => fireflies(l, t, at),
        Effect::Candles => candles(l, t, at),
        Effect::Snow => snow(l, t, at),
        Effect::Comet => {
            // It leaves on one side before it comes back on the other.
            let behind = (turn * 1.5 - (1.0 - way)).rem_euclid(1.5);
            blend(times(second, 0.12), first, (1.0 - behind / 0.45).max(0.0).powf(1.8))
        }
        Effect::Meteors => meteors(l, t, n, 1.0 - way),
        Effect::Scanner => scanner(l, t, at),
        Effect::Fireworks => fireworks(l, t, n, at),
        Effect::Digits => digits(l, t, 1.0 - way),
        Effect::Radar => radar(l, t, 1.0 - way),
        Effect::Marching => marching(l, t, 1.0 - way),
        Effect::Balls => balls(l, t, 1.0 - way),
        Effect::Music => times(blend(second, first, f.sound), 0.08 + 0.92 * f.sound.clamp(0.0, 1.0)),
        Effect::Spectrum => spectrum(l, f, 1.0 - way),
        Effect::Shock => shock(l, f, at),
        Effect::Album => album(l, f, t, way as f64),
        Effect::Level => level(l, f, 1.0 - way),
        Effect::Dance => dance(f, at),
        Effect::Load => {
            let x = f.load.clamp(0.0, 1.0);
            let (green, amber, red) = ([0.0, 1.0, 0.235], [1.0, 0.745, 0.0], [1.0, 0.0, 0.0]);
            if x < 0.5 {
                blend(green, amber, x * 2.0)
            } else {
                blend(amber, red, x * 2.0 - 1.0)
            }
        }
        Effect::Heartbeat => heartbeat(l, f, at),
        Effect::Screen => match f.screen.len() {
            0 => [0.0; 3],
            len => {
                // Each colour is that of the middle of its part.
                let x = (at * len as f32 - 0.5).clamp(0.0, (len - 1) as f32);
                blend(lit(f.screen[x as usize]), lit(f.screen[(x as usize + 1).min(len - 1)]), x.fract())
            }
        },
        Effect::Typing => typing(l, f, at),
        Effect::Daylight => daylight(f, at),
        Effect::Weather => weather(l, f, t, n, at),
        Effect::Clock => clock(l, f, 1.0 - way),
    };
    let bright = l.brightness.min(100) as f32 / 100.0;
    let c = c.map(|v| (v.clamp(0.0, 1.0) * bright * 255.0).round() as u8);
    if f.flash > 0.0 {
        mix(c, [255; 3], round(f.flash * 2.0) * 0.9)
    } else {
        c
    }
}

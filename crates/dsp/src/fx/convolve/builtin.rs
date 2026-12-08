//! Impulse responses the module ships, generated here (deterministically, at the engine rate) so
//! nothing recorded or third-party is needed:
//! - Room: a shoebox by the image-source method (J. B. Allen and D. A. Berkley, "Image method for
//!   efficiently simulating small-room acoustics", JASA 65(4), 1979) for the first 80 ms, then
//!   exponentially decaying noise (J. A. Moorer, "About this reverberation business", CMJ 3(2),
//!   1979) at the Sabine reverberation time of the same room, high frequencies dying first.
//! - Hall: sparse early reflections and decorrelated decaying noise per side (Moorer), with a
//!   reverberation time that falls with frequency.
//! - Plate: the impulse response of the rack's plate, the figure-eight tank of J. Dattorro, "Effect
//!   design part 1: reverberator and other filters", JAES 45(9), 1997.
//! - Spring: two waveguide loops whose chains of first-order allpass filters delay low frequencies
//!   more than high ones, the dispersive chirps of a spring (J. Abel, D. Berners, S. Costello and
//!   J. O. Smith, "Spring reverb emulation using dispersive allpass filters in a waveguide
//!   structure", AES 121, 2006; V. Valimaki, J. Parker and J. Abel, "Parametric spring
//!   reverberation effect", JAES 58(7), 2010), band-limited and decaying in the loop.

use super::prepare::frequency_decay;
use crate::fx::reverb::{SpaceIn, SpaceReverb};

pub const BUILTIN_NAMES: [&str; 4] = ["Room", "Hall", "Plate", "Spring"];
pub const BUILTINS: usize = BUILTIN_NAMES.len();
pub const ROOM: usize = 0;
pub const HALL: usize = 1;
pub const PLATE: usize = 2;
pub const SPRING: usize = 3;

const SPEED_OF_SOUND: f32 = 343.0;

/// Stereo impulse of built-in `index` (wrapped into range) at `sr`.
pub fn generate(index: usize, sr: f32) -> Vec<Vec<f32>> {
    let sr = sr.max(8000.0);
    match index % BUILTINS {
        ROOM => room(sr),
        HALL => hall(sr),
        PLATE => plate(sr),
        _ => spring(sr),
    }
}

/// Built-in to play in place of an imported impulse that is not on this device: by the words in its
/// name, else by its length.
pub fn fallback_for(name: &str, seconds: f32) -> usize {
    let n = name.to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| n.contains(w));
    if has(&["spring"]) {
        SPRING
    } else if has(&["plate", "emt"]) {
        PLATE
    } else if has(&["room", "booth", "studio", "small", "cab", "closet", "box"]) {
        ROOM
    } else if has(&["hall", "church", "cathedral", "chamber", "arena", "large", "stadium"]) {
        HALL
    } else if seconds < 1.0 {
        ROOM
    } else {
        HALL
    }
}

/// Deterministic white noise, -1..1.
struct Noise(u32);

impl Noise {
    fn next(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x as f32 / u32::MAX as f32) * 2.0 - 1.0
    }

    /// Roughly Gaussian (sum of four uniforms).
    fn gauss(&mut self) -> f32 {
        (self.next() + self.next() + self.next() + self.next()) * 0.866
    }
}

/// Adds `amp` at fractional sample `t` split linearly between its two neighbours.
fn splat(buf: &mut [f32], t: f32, amp: f32) {
    let i = t.floor() as usize;
    let f = t - i as f32;
    if i + 1 < buf.len() {
        buf[i] += amp * (1.0 - f);
        buf[i + 1] += amp * f;
    }
}

fn room(sr: f32) -> Vec<Vec<f32>> {
    let dims = [6.2_f32, 4.7, 3.1];
    let src = [2.1_f32, 1.6, 1.4];
    let ears = [[4.21_f32, 3.1, 1.5], [4.39, 3.1, 1.5]];
    let beta = 0.8_f32;
    let volume = dims[0] * dims[1] * dims[2];
    let surface = 2.0 * (dims[0] * dims[1] + dims[0] * dims[2] + dims[1] * dims[2]);
    let rt60 = 0.161 * volume / (surface * (1.0 - beta * beta));
    let er_s = 0.08_f32;
    let len = ((er_s + rt60 * 1.3) * sr) as usize;
    let reach = er_s * SPEED_OF_SOUND;
    let order = (reach / dims[2]).ceil() as i32 + 1;
    let mut out = vec![vec![0.0_f32; len]; 2];
    for (ch, ear) in ears.iter().enumerate() {
        for nx in -order..=order {
            for ny in -order..=order {
                for nz in -order..=order {
                    for mask in 0..8u32 {
                        let n = [nx, ny, nz];
                        let mut pos = [0.0_f32; 3];
                        let mut hits = 0u32;
                        for a in 0..3 {
                            let mirrored = mask & (1 << a) != 0;
                            let s = if mirrored { -src[a] } else { src[a] };
                            pos[a] = s + 2.0 * n[a] as f32 * dims[a];
                            hits += if mirrored {
                                (n[a] - 1).unsigned_abs() + n[a].unsigned_abs()
                            } else {
                                2 * n[a].unsigned_abs()
                            };
                        }
                        let d = ((pos[0] - ear[0]).powi(2) + (pos[1] - ear[1]).powi(2) + (pos[2] - ear[2]).powi(2))
                            .sqrt()
                            .max(0.1);
                        if d > reach {
                            continue;
                        }
                        let amp = beta.powi(hits as i32) / d;
                        splat(&mut out[ch], d / SPEED_OF_SOUND * sr, amp);
                    }
                }
            }
        }
    }
    // Late field: decaying noise matched to the reflections' level where it takes over.
    let start = (0.05 * sr) as usize;
    let er_end = (er_s * sr) as usize;
    for (ch, o) in out.iter_mut().enumerate() {
        let er_rms = (o[start..er_end].iter().map(|v| v * v).sum::<f32>() / (er_end - start) as f32).sqrt();
        let mut noise = Noise(0x9E37_79B9 ^ (ch as u32 + 1));
        let decay_at_er = 10.0_f32.powf(-3.0 * er_s / rt60);
        let scale = er_rms / decay_at_er.max(1e-9);
        let fade = (0.03 * sr) as usize;
        for (i, v) in o.iter_mut().enumerate().skip(start) {
            let t = i as f32 / sr;
            let w = ((i - start) as f32 / fade as f32).min(1.0);
            *v = *v * (1.0 - w) + w * scale * noise.gauss() * 10.0_f32.powf(-3.0 * t / rt60);
        }
        frequency_decay(o, sr, |hz| 60.0 / rt60 * (hz / 6000.0) * (hz / 6000.0));
    }
    out
}

fn hall(sr: f32) -> Vec<Vec<f32>> {
    let rt60 = 2.4_f32;
    let len = (rt60 * 1.25 * sr) as usize;
    let pre = (0.012 * sr) as usize;
    let mut out = vec![vec![0.0_f32; len]; 2];
    for (ch, o) in out.iter_mut().enumerate() {
        let mut noise = Noise(0x85EB_CA6B ^ (0x1000 * (ch as u32 + 1)));
        // Early reflections: denser and weaker as they come later.
        for k in 0..18 {
            let t = 0.012 + 0.07 * ((k as f32 + 0.5 + 0.4 * noise.next()) / 18.0).powf(1.4);
            let amp = 0.55 * (1.0 - t / 0.09) * if noise.next() > 0.0 { 1.0 } else { -1.0 };
            splat(o, t * sr, amp);
        }
        let swell = (0.06 * sr) as usize;
        for (i, v) in o.iter_mut().enumerate().skip(pre) {
            let t = i as f32 / sr;
            let rise = ((i - pre) as f32 / swell as f32).min(1.0);
            *v += 0.12 * rise * noise.gauss() * 10.0_f32.powf(-3.0 * t / rt60);
        }
        frequency_decay(o, sr, |hz| 60.0 / rt60 * (hz / 4500.0) * (hz / 4500.0));
    }
    out
}

fn plate(sr: f32) -> Vec<Vec<f32>> {
    let len = (2.2 * sr) as usize;
    let mut rev = SpaceReverb::new(sr);
    let c = SpaceIn {
        pre_ms: 0.0,
        size: 0.6,
        decay_s: 1.8,
        damp: 0.3,
    };
    let mut out = vec![vec![0.0_f32; len]; 2];
    for i in 0..len {
        let x = if i == 0 { 1.0 } else { 0.0 };
        let (l, r) = rev.process(false, x, x, &c);
        out[0][i] = l;
        out[1][i] = r;
    }
    out
}

fn spring(sr: f32) -> Vec<Vec<f32>> {
    let rt60 = 2.6_f32;
    let len = (rt60 * 1.1 * sr) as usize;
    let mut out = vec![vec![0.0_f32; len]; 2];
    for (ch, o) in out.iter_mut().enumerate() {
        let loop_s = [0.043_f32, 0.051][ch];
        let a = [-0.7_f32, -0.68][ch];
        const SECTIONS: usize = 160;
        let delay = ((loop_s * sr) as usize).max(1);
        // Round trip: the loop delay plus the chain's delay at low frequency.
        let trip = delay as f32 / sr + SECTIONS as f32 * (1.0 - a) / (1.0 + a) / sr;
        let g = 10.0_f32.powf(-3.0 * trip / rt60);
        let lp = 1.0 - (-std::f32::consts::TAU * 4500.0 / sr).exp();
        let hp = 1.0 - (-std::f32::consts::TAU * 80.0 / sr).exp();
        let mut line = vec![0.0_f32; delay];
        let mut w = 0usize;
        let (mut x1, mut y1) = ([0.0_f32; SECTIONS], [0.0_f32; SECTIONS]);
        let (mut lp_s, mut hp_s) = (0.0_f32, 0.0_f32);
        for (i, v) in o.iter_mut().enumerate() {
            let input = if i == 0 { 1.0 } else { 0.0 };
            let mut s = line[w];
            for k in 0..SECTIONS {
                let y = a * s + x1[k] - a * y1[k];
                x1[k] = s;
                y1[k] = y;
                s = y;
            }
            lp_s += lp * (s - lp_s);
            line[w] = input + g * lp_s;
            w = (w + 1) % delay;
            hp_s += hp * (lp_s - hp_s);
            *v = lp_s - hp_s;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rt60(x: &[f32], sr: f32) -> f32 {
        // Schroeder backward integration, slope between -5 and -25 dB.
        let mut e: Vec<f64> = x.iter().map(|v| (*v as f64).powi(2)).collect();
        for i in (0..e.len() - 1).rev() {
            e[i] += e[i + 1];
        }
        let db = |i: usize| 10.0 * (e[i] / e[0]).log10();
        let a = (0..e.len()).find(|&i| db(i) < -5.0).unwrap();
        let b = (0..e.len()).find(|&i| db(i) < -25.0).unwrap();
        (60.0 / 20.0 * (b - a) as f64 / sr as f64) as f32
    }

    #[test]
    fn built_in_impulses_are_deterministic_finite_stereo_and_decay_as_designed() {
        let sr = 48_000.0;
        for (i, want) in [(ROOM, 0.33_f32), (HALL, 2.4), (PLATE, 1.8), (SPRING, 2.6)] {
            let a = generate(i, sr);
            assert_eq!(a.len(), 2, "{}", BUILTIN_NAMES[i]);
            assert!(a.iter().flatten().all(|v| v.is_finite()), "{}", BUILTIN_NAMES[i]);
            assert_eq!(a, generate(i, sr), "{} is the same every time", BUILTIN_NAMES[i]);
            assert!(a[0] != a[1], "{} has two different sides", BUILTIN_NAMES[i]);
            let t = rt60(&a[0], sr);
            assert!(
                t > want * 0.5 && t < want * 1.6,
                "{}: RT60 {t} s, designed {want} s",
                BUILTIN_NAMES[i]
            );
        }
    }

    #[test]
    fn a_missing_impulse_falls_back_by_name_then_length() {
        assert_eq!(fallback_for("Old Spring Tank", 3.0), SPRING);
        assert_eq!(fallback_for("EMT 140", 4.0), PLATE);
        assert_eq!(fallback_for("Vocal Booth", 0.4), ROOM);
        assert_eq!(fallback_for("St Mary Church", 5.0), HALL);
        assert_eq!(fallback_for("IR 07", 0.3), ROOM);
        assert_eq!(fallback_for("IR 08", 2.5), HALL);
    }
}

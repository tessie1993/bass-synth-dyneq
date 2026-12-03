// Ported from SoundCraft (MIT OR Apache-2.0), crates/dsp/src/plugins/freq_shifter.rs
//! 90-degree phase splitter from two 10-section f64 allpass chains, accurate from 20 Hz to 20 Hz
//! below Nyquist (elliptic half-band design moved by a quarter of the sample rate).

use std::f64::consts::PI;

pub const SECTIONS: usize = 10;
const QUADRATURE_LOW_HZ: f64 = 20.0;

fn agm(mut a: f64, mut b: f64) -> f64 {
    for _ in 0..64 {
        let (m, g) = (0.5 * (a + b), (a * b).sqrt());
        a = m;
        b = g;
        if (a - b).abs() <= 1.0e-15 * a {
            break;
        }
    }
    a
}

/// Allpass coefficients for the network at `sr`, or None when the rate is unusable.
pub fn design_quadrature(sr: f64) -> Option<[f64; 2 * SECTIONS]> {
    let tb = 2.0 * QUADRATURE_LOW_HZ / sr;
    if !tb.is_finite() || tb <= 0.0 || tb >= 0.25 {
        return None;
    }
    let k = ((1.0 - 2.0 * tb) * PI / 4.0).tan().powi(2);
    let kc = ((1.0 - k) * (1.0 + k)).sqrt();
    let q = (-PI * agm(1.0, kc) / agm(1.0, k)).exp();
    let order = (4 * SECTIONS + 1) as f64;
    let mut coefs = [0.0f64; 2 * SECTIONS];
    for (idx, coef) in coefs.iter_mut().enumerate() {
        let i = (idx + 1) as f64;
        let mut num = 0.0;
        for m in 0..64i32 {
            let sign = if m % 2 == 0 { 1.0 } else { -1.0 };
            let term = sign * q.powi(m * (m + 1)) * ((2 * m + 1) as f64 * i * PI / order).sin();
            num += term;
            if term.abs() < 1.0e-30 {
                break;
            }
        }
        let mut den = 0.5;
        for m in 1..64i32 {
            let sign = if m % 2 == 0 { 1.0 } else { -1.0 };
            let term = sign * q.powi(m * m) * (2.0 * f64::from(m) * i * PI / order).cos();
            den += term;
            if term.abs() < 1.0e-30 {
                break;
            }
        }
        let w = q.powf(0.25) * num / den;
        let w2 = w * w;
        let x = ((1.0 - w2 * k) * (1.0 - w2 / k)).max(0.0).sqrt() / (1.0 + w2);
        *coef = (1.0 - x) / (1.0 + x);
    }
    coefs.iter().all(|a| a.is_finite() && (0.0..1.0).contains(a)).then_some(coefs)
}

#[inline]
fn flush64(x: f64) -> f64 {
    if x.abs() > 1.0e-30 && x.is_finite() {
        x
    } else {
        0.0
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct Section {
    x1: f64,
    x2: f64,
    y1: f64,
    y2: f64,
}

impl Section {
    #[inline]
    fn tick(&mut self, a: f64, x: f64) -> f64 {
        let y = flush64(a * (x + self.y2) - self.x2);
        self.x2 = self.x1;
        self.x1 = x;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
}

/// One channel of the splitter: `tick(x)` gives the in-phase and the quadrature (90 degrees behind) parts.
#[derive(Debug, Clone, Copy)]
pub struct HqHilbert {
    a_i: [f64; SECTIONS],
    a_q: [f64; SECTIONS],
    s_i: [Section; SECTIONS],
    s_q: [Section; SECTIONS],
    delayed: f64,
}

impl HqHilbert {
    pub fn new(sample_rate: f32) -> Self {
        let mut h = Self { a_i: [0.0; SECTIONS], a_q: [0.0; SECTIONS], s_i: [Section::default(); SECTIONS], s_q: [Section::default(); SECTIONS], delayed: 0.0 };
        h.set_sample_rate(sample_rate);
        h
    }

    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        let coefs = design_quadrature(f64::from(super::sane_sr(sample_rate))).or_else(|| design_quadrature(48_000.0)).unwrap_or([0.0; 2 * SECTIONS]);
        for (i, a) in coefs.iter().enumerate() {
            if i % 2 == 0 {
                self.a_i[i / 2] = *a;
            } else {
                self.a_q[i / 2] = *a;
            }
        }
        self.reset();
    }

    pub fn reset(&mut self) {
        self.s_i = [Section::default(); SECTIONS];
        self.s_q = [Section::default(); SECTIONS];
        self.delayed = 0.0;
    }

    #[inline]
    pub fn tick(&mut self, x: f32) -> (f32, f32) {
        let x = if x.is_finite() { f64::from(x) } else { 0.0 };
        let i = self.s_i.iter_mut().zip(self.a_i.iter()).fold(x, |v, (s, &a)| s.tick(a, v));
        let q = self.s_q.iter_mut().zip(self.a_q.iter()).fold(self.delayed, |v, (s, &a)| s.tick(a, v));
        self.delayed = x;
        (i as f32, q as f32)
    }
}

/// Single-sideband shift of one sample: `up` 1 keeps the upper sideband, -1 the lower, 0 both at half level.
#[inline]
pub fn ssb(i: f32, q: f32, sin: f32, cos: f32, up: f32) -> f32 {
    i * cos - up * q * sin
}

// Ported from SoundCraft (MIT OR Apache-2.0), crates/dsp/src/offline.rs
//! Kaiser-windowed sinc sample-rate conversion, polyphase for rational rate pairs. Offline only.

use std::f64::consts::PI;

const SINC_ZC: f64 = 32.0;
const SINC_RES: usize = 512;
const MAX_POLYPHASE_WEIGHTS: usize = 1 << 22;
pub const MAX_RESAMPLE_FRAMES: usize = 1 << 28;

fn bessel_i0(x: f64) -> f64 {
    let mut sum = 1.0;
    let mut term = 1.0;
    let y = x * x / 4.0;
    for k in 1..64 {
        term *= y / (k as f64 * k as f64);
        sum += term;
        if term < sum * 1e-12 {
            break;
        }
    }
    sum
}

struct SincTable {
    table: Vec<f32>,
    half_width: f64,
}

impl SincTable {
    fn new(cutoff: f64) -> Self {
        let cutoff = cutoff.clamp(0.01, 1.0);
        let half_width = SINC_ZC / cutoff;
        let n = (half_width * SINC_RES as f64).ceil() as usize + 2;
        let beta = 9.0;
        let i0b = bessel_i0(beta);
        let table = (0..n)
            .map(|i| {
                let t = i as f64 / SINC_RES as f64;
                let x = t / half_width;
                if x >= 1.0 {
                    return 0.0;
                }
                let arg = PI * cutoff * t;
                let sinc = if arg.abs() < 1e-12 { 1.0 } else { arg.sin() / arg };
                let w = bessel_i0(beta * (1.0 - x * x).max(0.0).sqrt()) / i0b;
                (cutoff * sinc * w) as f32
            })
            .collect();
        Self { table, half_width }
    }

    #[inline]
    fn at(&self, t: f64) -> f32 {
        let pos = t.abs() * SINC_RES as f64;
        let i = pos as usize;
        let f = (pos - i as f64) as f32;
        match (self.table.get(i), self.table.get(i + 1)) {
            (Some(a), Some(b)) => a + (b - a) * f,
            (Some(a), None) => *a,
            _ => 0.0,
        }
    }
}

fn resample_channel(x: &[f32], ratio: f64, out_len: usize, table: &SincTable) -> Vec<f32> {
    let len = x.len() as i64;
    let hw = table.half_width;
    (0..out_len)
        .map(|n| {
            let t = n as f64 / ratio;
            let lo = (t - hw).ceil().max(0.0) as i64;
            let hi = ((t + hw).floor() as i64).min(len - 1);
            let mut acc = 0.0f32;
            let mut j = lo;
            while j <= hi {
                acc += x[j as usize] * table.at(t - j as f64);
                j += 1;
            }
            acc
        })
        .collect()
}

struct Polyphase {
    phases: u64,
    step: u64,
    first: i64,
    taps: usize,
    weights: Vec<f32>,
}

impl Polyphase {
    fn new(from: u32, to: u32, table: &SincTable) -> Option<Polyphase> {
        let g = gcd(from, to);
        let (step, phases) = (u64::from(from / g), u64::from(to / g));
        let hw = table.half_width;
        let first = (-hw).floor() as i64;
        let last = hw.ceil() as i64 + 1;
        let taps = usize::try_from(last - first + 1).ok()?;
        if usize::try_from(phases).ok()?.checked_mul(taps)? > MAX_POLYPHASE_WEIGHTS {
            return None;
        }
        let mut weights = Vec::with_capacity(taps * phases as usize);
        for p in 0..phases {
            let frac = p as f64 / phases as f64;
            for k in first..first + taps as i64 {
                let d = frac - k as f64;
                weights.push(if d.abs() <= hw { table.at(d) } else { 0.0 });
            }
        }
        Some(Polyphase { phases, step, first, taps, weights })
    }

    fn run(&self, x: &[f32], out_len: usize) -> Vec<f32> {
        let len = x.len() as i64;
        let mut out = Vec::with_capacity(out_len);
        for n in 0..out_len as u64 {
            let Some(pos) = n.checked_mul(self.step) else { break };
            let (i, p) = ((pos / self.phases) as i64, (pos % self.phases) as usize);
            let w = &self.weights[p * self.taps..(p + 1) * self.taps];
            let start = i + self.first;
            let acc = match usize::try_from(start).ok().and_then(|s| x.get(s..s + self.taps)) {
                Some(xs) => xs.iter().zip(w).fold(0.0f32, |a, (v, k)| a + v * k),
                None => (0..self.taps as i64).filter(|k| (0..len).contains(&(start + k))).fold(0.0f32, |a, k| a + x[(start + k) as usize] * w[k as usize]),
            };
            out.push(acc);
        }
        out.resize(out_len, 0.0);
        out
    }
}

fn gcd(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a.max(1)
}

/// Frames `resample` gives for `len` frames converted from `from` to `to` Hz.
pub fn resampled_len(len: usize, from: u32, to: u32) -> usize {
    if from == 0 || to == 0 || from == to {
        return len;
    }
    ((len as f64 * (f64::from(to) / f64::from(from))).round() as usize).min(MAX_RESAMPLE_FRAMES)
}

/// Windowed-sinc sample-rate conversion of planar audio from `from` Hz to `to` Hz.
pub fn resample(ch: &[&[f32]], from: u32, to: u32) -> Vec<Vec<f32>> {
    if from == 0 || to == 0 || from == to {
        return ch.iter().map(|c| c.to_vec()).collect();
    }
    let ratio = f64::from(to) / f64::from(from);
    let cutoff = if ratio < 1.0 { ratio * 0.94 } else { 0.97 };
    let table = SincTable::new(cutoff);
    let bank = Polyphase::new(from, to, &table);
    ch.iter()
        .map(|c| {
            let out_len = resampled_len(c.len(), from, to);
            match &bank {
                Some(b) => b.run(c, out_len),
                None => resample_channel(c, ratio, out_len, &table),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    fn sine(f: f32, a: f32, sr: f32, n: usize) -> Vec<f32> {
        (0..n).map(|i| a * (TAU * f * i as f32 / sr).sin()).collect()
    }

    fn peak(x: &[f32]) -> f32 {
        x.iter().fold(0.0f32, |m, v| m.max(v.abs()))
    }

    fn zero_cross_hz(x: &[f32], sr: f32) -> f32 {
        let c: Vec<usize> = (1..x.len()).filter(|&i| x[i - 1] < 0.0 && x[i] >= 0.0).collect();
        let (a, b) = (c[0], c[c.len() - 1]);
        (c.len() - 1) as f32 * sr / (b - a) as f32
    }

    #[test]
    fn resample_preserves_frequency_and_length() {
        let x = sine(1000.0, 0.5, 48_000.0, 48_000);
        let out = resample(&[&x], 48_000, 44_100);
        assert_eq!(out[0].len(), 44_100);
        let f = zero_cross_hz(&out[0][1000..43_000], 44_100.0);
        assert!((f - 1000.0).abs() < 1.0, "{f}");
        assert!((peak(&out[0][1000..43_000]) - 0.5).abs() < 0.01);
        let up = resample(&[&out[0]], 44_100, 96_000);
        assert_eq!(up[0].len(), 96_000);
        assert!((zero_cross_hz(&up[0][2000..94_000], 96_000.0) - 1000.0).abs() < 1.0);
        let hi = sine(23_000.0, 0.5, 48_000.0, 48_000);
        let down = resample(&[&hi], 48_000, 22_050);
        assert!(peak(&down[0][1000..20_000]) < 0.01, "alias {}", peak(&down[0][1000..20_000]));
        assert_eq!(resample(&[&[1.0; 10]], 0, 48_000)[0].len(), 10);
    }

    #[test]
    fn polyphase_matches_direct_kernel() {
        let x = sine(440.0, 0.7, 48_000.0, 4000);
        let ratio = 44_100.0 / 48_000.0;
        let table = SincTable::new(ratio * 0.94);
        let n = resampled_len(x.len(), 48_000, 44_100);
        let direct = resample_channel(&x, ratio, n, &table);
        let poly = resample(&[&x], 48_000, 44_100);
        let err = direct.iter().zip(&poly[0]).fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
        assert!(err < 1e-4, "{err}");
    }

    #[test]
    fn odd_rate_pairs_and_stereo() {
        let l = sine(300.0, 0.5, 44_100.0, 10_000);
        let r: Vec<f32> = l.iter().map(|v| -v).collect();
        let out = resample(&[&l, &r], 44_100, 47_999);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].len(), resampled_len(10_000, 44_100, 47_999));
        assert!(out[0].iter().zip(&out[1]).all(|(a, b)| (a + b).abs() < 1e-6));
        assert!(out[0].iter().all(|v| v.is_finite()));
    }
}

// Ported from SoundCraft (MIT OR Apache-2.0), craft-libs crates/audio-dsp/src/offline.rs
//! Whole-buffer sample-rate conversion with a Kaiser-windowed sinc filter, for files and
//! exports rather than live streams (see [`crate::craft::resample`] for those).
//!
//! The filter has 32 zero crossings either side at the cutoff and a Kaiser window with
//! beta 9. Its cutoff sits at 0.97 of the input's Nyquist frequency when converting up and at
//! 0.94 of the output's when converting down, so content above the new Nyquist frequency is
//! removed. For rates with a small common ratio (44.1 and 48 kHz and their multiples) the
//! kernel is precomputed for every phase, which makes each output sample one dot product over
//! contiguous input; other pairs evaluate the kernel per tap. Both give the same samples.

use std::f64::consts::PI;

use crate::craft::{MAX_CHANNELS, MAX_SAMPLE_RATE, MIN_SAMPLE_RATE};

/// Most frames [`resample`] writes per channel (about 93 minutes at 48 kHz).
pub const MAX_OFFLINE_FRAMES: usize = 1 << 28;

/// Zero crossings of the kernel either side of its center, at the cutoff.
const SINC_ZC: f64 = 32.0;
/// Kernel table entries per zero crossing.
const SINC_RES: usize = 512;
/// Most kernel weights a [`Polyphase`] bank may hold (16 MiB of f32).
const MAX_POLYPHASE_WEIGHTS: usize = 1 << 22;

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

/// One side of the windowed-sinc kernel for a cutoff (a fraction of the input's Nyquist
/// frequency), tabulated at [`SINC_RES`] points per zero crossing, so the table has the same
/// size at every cutoff.
struct SincTable {
    table: Vec<f32>,
    cutoff: f64,
    half_width: f64,
}

impl SincTable {
    fn new(cutoff: f64) -> Self {
        // The lowest cutoff `resample` asks for is 1 kHz from 1.536 MHz: 0.94 / 1536.
        let cutoff = if cutoff.is_finite() { cutoff.clamp(1e-4, 1.0) } else { 1.0 };
        let half_width = SINC_ZC / cutoff;
        let n = SINC_ZC as usize * SINC_RES + 2;
        let beta = 9.0;
        let i0b = bessel_i0(beta);
        let table = (0..n)
            .map(|i| {
                // `u` is the distance from the center in zero crossings: input samples × cutoff.
                let u = i as f64 / SINC_RES as f64;
                let x = u / SINC_ZC;
                if x >= 1.0 {
                    return 0.0;
                }
                let arg = PI * u;
                let sinc = if arg.abs() < 1e-12 { 1.0 } else { arg.sin() / arg };
                let w = bessel_i0(beta * (1.0 - x * x).max(0.0).sqrt()) / i0b;
                (cutoff * sinc * w) as f32
            })
            .collect();
        SincTable { table, cutoff, half_width }
    }

    /// The kernel at `t` input samples from its center.
    #[inline]
    fn at(&self, t: f64) -> f32 {
        let pos = t.abs() * self.cutoff * SINC_RES as f64;
        let i = pos as usize;
        let f = (pos - i as f64) as f32;
        match (self.table.get(i), self.table.get(i + 1)) {
            (Some(a), Some(b)) => a + (b - a) * f,
            (Some(a), None) => *a,
            _ => 0.0,
        }
    }
}

/// Input sample `j`, with a non-finite sample read as 0 (one NaN would otherwise spread to
/// every output within the kernel's reach).
#[inline]
fn sample(x: &[f32], j: usize) -> f32 {
    x.get(j).copied().filter(|v| v.is_finite()).unwrap_or(0.0)
}

/// One channel resampled to exactly `out_len` samples; output sample `n` is read at input time
/// `n / ratio`.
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
                acc += sample(x, j as usize) * table.at(t - j as f64);
                j += 1;
            }
            acc
        })
        .collect()
}

/// The kernel of [`resample_channel`] precomputed for every phase of a rational rate change
/// `from` to `to` (reduced to `step / phases`). Output sample `n` reads input time
/// `n * step / phases`: whole part `i`, phase `p`. Its taps are input samples `i + first ..`, one
/// weight each. The weights are the ones `resample_channel` computes, taps beyond the kernel's
/// half width weigh 0, and taps are summed in the same order.
struct Polyphase {
    phases: u64,
    step: u64,
    /// Offset of the first tap from `i`.
    first: i64,
    taps: usize,
    /// `phases * taps` weights, phase-major.
    weights: Vec<f32>,
}

impl Polyphase {
    /// `None` when the bank would be too large (rates with no small common ratio); the caller
    /// then uses [`resample_channel`].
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
        let clean = x.iter().all(|v| v.is_finite());
        let mut out = Vec::with_capacity(out_len);
        for n in 0..out_len as u64 {
            let Some(pos) = n.checked_mul(self.step) else { break };
            let (i, p) = ((pos / self.phases) as i64, (pos % self.phases) as usize);
            let w = self.weights.get(p * self.taps..(p + 1) * self.taps).unwrap_or_default();
            let start = i + self.first;
            let inside = usize::try_from(start).ok().and_then(|s| x.get(s..s + self.taps));
            let acc = match inside {
                // Inside a finite signal: a plain dot product.
                Some(xs) if clean => xs.iter().zip(w).fold(0.0f32, |a, (v, k)| a + v * k),
                // At the edges taps outside the signal are skipped, as in `resample_channel`.
                _ => (0..self.taps as i64)
                    .filter(|k| (0..len).contains(&(start + k)))
                    .fold(0.0f32, |a, k| a + sample(x, (start + k) as usize) * w.get(k as usize).copied().unwrap_or(0.0)),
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

fn usable_rate(rate: u32) -> bool {
    (MIN_SAMPLE_RATE as u32..=MAX_SAMPLE_RATE as u32).contains(&rate)
}

/// Converts planar audio from `from` Hz to `to` Hz. Each output channel has
/// `round(len * to / from)` samples, capped at [`MAX_OFFLINE_FRAMES`]; at most
/// [`crate::craft::MAX_CHANNELS`] channels are converted. Equal rates return a copy. `None` when a rate
/// is outside [`crate::craft::MIN_SAMPLE_RATE`] ..= [`crate::craft::MAX_SAMPLE_RATE`]. Non-finite input samples
/// are read as 0.
pub fn resample(channels: &[&[f32]], from: u32, to: u32) -> Option<Vec<Vec<f32>>> {
    if !usable_rate(from) || !usable_rate(to) {
        return None;
    }
    let channels = channels.get(..channels.len().min(MAX_CHANNELS)).unwrap_or_default();
    if from == to {
        let copy = |c: &&[f32]| c.iter().take(MAX_OFFLINE_FRAMES).map(|&v| if v.is_finite() { v } else { 0.0 }).collect();
        return Some(channels.iter().map(copy).collect());
    }
    let ratio = f64::from(to) / f64::from(from);
    let cutoff = if ratio < 1.0 { ratio * 0.94 } else { 0.97 };
    let table = SincTable::new(cutoff);
    let bank = Polyphase::new(from, to, &table);
    Some(
        channels
            .iter()
            .map(|c| {
                let out_len = ((c.len() as f64 * ratio).round() as usize).min(MAX_OFFLINE_FRAMES);
                match &bank {
                    Some(b) => b.run(c, out_len),
                    None => resample_channel(c, ratio, out_len, &table),
                }
            })
            .collect(),
    )
}


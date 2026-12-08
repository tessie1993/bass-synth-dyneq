//! Impulse response preparation, run off the audio thread: rate conversion and SIZE stretch in one
//! band-limited resampling pass (`crate::resample`), the minimum-phase option, DAMP, ATTACK and
//! DECAY, the length cap, trimming of the silent tail and loudness normalisation.
//!
//! Normalisation rule: the IR is scaled to unit energy per channel (the sum of the squared taps,
//! averaged over its channels, is 1), so white noise leaves the wet path at the level it went in
//! and IRs of any length or recording level land at comparable loudness; IR GAIN trims from there.

use super::fft::Plan;
use super::kernel::MAX_TAPS;
use crate::resample;

/// Longest impulse kept, in seconds (fewer at rates where `MAX_TAPS` is reached first: 2.05 s at
/// 96 kHz). At 48 kHz a stereo kernel of this length holds 3.15 MB of spectra.
pub const MAX_SECONDS: f32 = 4.0;
/// SIZE range as a stretch factor (10 % .. 1000 %).
pub const SIZE_MIN: f32 = 0.1;
pub const SIZE_MAX: f32 = 10.0;
/// DECAY at its lowest: the impulse reaches -60 dB at 1/99 of its length.
pub const DECAY_MIN: f32 = 0.01;
/// DAMP at full: extra decay of 120 dB per second at 8 kHz, growing with the square of frequency
/// as air absorption does, so the top shortens first.
pub const DAMP_DB_PER_S: f32 = 120.0;
pub const DAMP_REF_HZ: f32 = 8000.0;
/// Fade at the end of an impulse cut at the cap.
const CUT_FADE_S: f32 = 0.01;
/// Tail below this (relative to the peak) is trimmed.
const TRIM_DB: f32 = -100.0;
const STFT: usize = 1024;

/// The controls that change the impulse itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    /// Stretch factor, `SIZE_MIN..=SIZE_MAX`.
    pub size: f32,
    pub min_phase: bool,
    /// Fade-in over this fraction of the impulse (0..1).
    pub attack: f32,
    /// 1 leaves the impulse whole; lower values fade it out sooner (`DECAY_MIN..=1`).
    pub decay: f32,
    /// 0..1 of `DAMP_DB_PER_S`.
    pub damp: f32,
}

impl Default for Shape {
    fn default() -> Self {
        Self {
            size: 1.0,
            min_phase: false,
            attack: 0.0,
            decay: 1.0,
            damp: 0.0,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    pub channels: usize,
    /// Length played, in seconds at the engine rate.
    pub seconds: f32,
    /// Length the stretched impulse would have had when the cap cut it.
    pub cut_from_s: Option<f32>,
    /// Gain the normalisation applied.
    pub gain_db: f32,
    /// The impulse is silent (nothing to normalise).
    pub silent: bool,
}

/// Taps the cap allows at engine rate `sr`.
pub fn max_taps(sr: f32) -> usize {
    ((MAX_SECONDS * sr.max(1.0)).ceil() as usize).clamp(1, MAX_TAPS)
}

/// Prepares `src` (one or two channels at `src_rate`) for an engine running at `sr`.
pub fn prepare(src: &[Vec<f32>], src_rate: f32, sr: f32, shape: &Shape) -> (Vec<Vec<f32>>, Report) {
    let mut chans: Vec<&[f32]> = src.iter().take(2).map(|c| c.as_slice()).collect();
    if chans.len() == 2 && chans[0] == chans[1] {
        chans.truncate(1);
    }
    if chans.is_empty() || chans.iter().all(|c| c.is_empty()) {
        return (
            vec![vec![0.0]],
            Report {
                channels: 1,
                silent: true,
                ..Report::default()
            },
        );
    }
    let len = chans.iter().map(|c| c.len()).max().unwrap_or(0);
    let size = shape.size.clamp(SIZE_MIN, SIZE_MAX);
    let ratio = sr.max(1.0) as f64 * size as f64 / src_rate.max(1.0) as f64;
    let full = ((len as f64 * ratio).ceil() as usize).max(1);
    let cap = max_taps(sr);
    let n = full.min(cap);
    let mut ir: Vec<Vec<f32>> = chans.iter().map(|c| stretch(c, ratio, n)).collect();
    if shape.min_phase {
        for c in &mut ir {
            *c = minimum_phase(c);
        }
    }
    if shape.damp > 0.0 {
        let rate = shape.damp.clamp(0.0, 1.0) * DAMP_DB_PER_S;
        for c in &mut ir {
            frequency_decay(c, sr, |hz| rate * (hz / DAMP_REF_HZ) * (hz / DAMP_REF_HZ));
        }
    }
    for c in &mut ir {
        envelope(c, shape.attack, shape.decay);
    }
    trim(&mut ir);
    let cut = full > cap;
    if cut && ir[0].len() == n {
        // Cut while still sounding: a short fade instead of a step at the end.
        let fade = ((CUT_FADE_S * sr) as usize).clamp(1, n);
        for c in &mut ir {
            for i in 0..fade {
                c[n - 1 - i] *= 0.5 - 0.5 * (std::f32::consts::PI * (i + 1) as f32 / (fade + 1) as f32).cos();
            }
        }
    }
    let energy = ir
        .iter()
        .map(|c| c.iter().map(|&v| v as f64 * v as f64).sum::<f64>())
        .sum::<f64>()
        / ir.len() as f64;
    let silent = !(energy > 1e-20);
    let gain = if silent { 1.0 } else { (1.0 / energy.sqrt()) as f32 };
    if gain != 1.0 {
        for c in &mut ir {
            for v in c.iter_mut() {
                *v *= gain;
            }
        }
    }
    let taps = ir.iter().map(Vec::len).max().unwrap_or(1);
    let report = Report {
        channels: ir.len(),
        seconds: taps as f32 / sr.max(1.0),
        cut_from_s: cut.then(|| full as f32 / sr.max(1.0)),
        gain_db: 20.0 * gain.log10(),
        silent,
    };
    (ir, report)
}

/// `n` samples of `src` read at `1 / ratio` input samples per output sample; exact copy at ratio 1.
fn stretch(src: &[f32], ratio: f64, n: usize) -> Vec<f32> {
    if (ratio - 1.0).abs() < 1e-12 {
        let mut out = src[..src.len().min(n)].to_vec();
        out.resize(n, 0.0);
        return out;
    }
    let fc = resample::cutoff_for(ratio);
    // Silence around the impulse: the resampler holds its edge samples, an impulse has none.
    let pad = (16.0 / (2.0 * fc).clamp(1e-3, 1.0)).ceil() as usize + 2;
    let mut padded = vec![0.0_f32; src.len() + 2 * pad];
    padded[pad..pad + src.len()].copy_from_slice(src);
    (0..n)
        .map(|i| resample::read(&padded, pad as f64 + i as f64 / ratio, fc))
        .collect()
}

/// Same magnitude response, minimum phase: the real cepstrum folded onto positive quefrencies
/// (Oppenheim and Schafer, "Discrete-Time Signal Processing", homomorphic deconvolution; J. O. Smith,
/// "Spectral Audio Signal Processing", minimum-phase filter design). The FFT is at least four times
/// the impulse so the cepstrum barely aliases.
pub fn minimum_phase(h: &[f32]) -> Vec<f32> {
    let len = h.len();
    if len < 2 {
        return h.to_vec();
    }
    let n = (4 * len).next_power_of_two().clamp(64, 1 << 21);
    let plan = Plan::new(n);
    let (mut re, mut im) = (vec![0.0_f32; n], vec![0.0_f32; n]);
    re[..len.min(n)].copy_from_slice(&h[..len.min(n)]);
    plan.transform(&mut re, &mut im, false);
    let peak = re
        .iter()
        .zip(&im)
        .fold(0.0_f32, |m, (a, b)| m.max((a * a + b * b).sqrt()));
    if peak <= 0.0 {
        return vec![0.0; len];
    }
    let floor = peak * 1e-6;
    for k in 0..n {
        let mag = (re[k] * re[k] + im[k] * im[k]).sqrt().max(floor);
        re[k] = mag.ln();
        im[k] = 0.0;
    }
    plan.transform(&mut re, &mut im, true);
    let inv = 1.0 / n as f32;
    for k in 0..n {
        let c = re[k] * inv;
        re[k] = match k {
            0 => c,
            _ if k < n / 2 => 2.0 * c,
            _ if k == n / 2 => c,
            _ => 0.0,
        };
        im[k] = 0.0;
    }
    plan.transform(&mut re, &mut im, false);
    for k in 0..n {
        let (a, b) = (re[k].exp(), im[k]);
        re[k] = a * b.cos();
        im[k] = a * b.sin();
    }
    plan.transform(&mut re, &mut im, true);
    re.truncate(len);
    for v in &mut re {
        *v *= inv;
    }
    re
}

/// Extra decay of `db_per_s(hz)` dB per second applied frame by frame (short-time Fourier transform,
/// sine window both ways, half overlap: the squared windows sum to one).
pub fn frequency_decay(h: &mut [f32], sr: f32, db_per_s: impl Fn(f32) -> f32) {
    let len = h.len();
    if len == 0 {
        return;
    }
    let hop = STFT / 2;
    let plan = Plan::new(STFT);
    let win: Vec<f32> = (0..STFT)
        .map(|i| (std::f32::consts::PI * i as f32 / STFT as f32).sin())
        .collect();
    let gain_slope: Vec<f32> = (0..=STFT / 2)
        .map(|k| db_per_s(k as f32 * sr / STFT as f32).max(0.0))
        .collect();
    let mut out = vec![0.0_f32; len];
    let (mut re, mut im) = (vec![0.0_f32; STFT], vec![0.0_f32; STFT]);
    let mut start = -(hop as i64);
    while start < len as i64 {
        for i in 0..STFT {
            let at = start + i as i64;
            re[i] = if (0..len as i64).contains(&at) {
                h[at as usize] * win[i]
            } else {
                0.0
            };
            im[i] = 0.0;
        }
        plan.transform(&mut re, &mut im, false);
        let t = (start as f32 + STFT as f32 * 0.5).max(0.0) / sr.max(1.0);
        for k in 0..STFT {
            let kk = if k <= STFT / 2 { k } else { STFT - k };
            let g = 10.0_f32.powf(-gain_slope[kk] * t / 20.0);
            re[k] *= g;
            im[k] *= g;
        }
        plan.transform(&mut re, &mut im, true);
        for i in 0..STFT {
            let at = start + i as i64;
            if (0..len as i64).contains(&at) {
                out[at as usize] += re[i] / STFT as f32 * win[i];
            }
        }
        start += hop as i64;
    }
    h.copy_from_slice(&out);
}

/// ATTACK as a raised-cosine fade-in over `attack` of the length; DECAY as an exponential that is
/// 1 at the start and reaches -60 dB at `decay / (1 - decay)` of the length (none at 1).
fn envelope(h: &mut [f32], attack: f32, decay: f32) {
    let len = h.len();
    let na = (attack.clamp(0.0, 1.0) * len as f32) as usize;
    for (i, v) in h.iter_mut().enumerate().take(na) {
        *v *= 0.5 - 0.5 * (std::f32::consts::PI * i as f32 / na as f32).cos();
    }
    let d = decay.clamp(DECAY_MIN, 1.0);
    if d < 1.0 {
        let per = -3.0 * (1.0 / d - 1.0) / len as f32;
        for (i, v) in h.iter_mut().enumerate() {
            *v *= 10.0_f32.powf(per * i as f32);
        }
    }
}

/// Drops the tail below `TRIM_DB` of the peak, keeping both channels the same length.
fn trim(ir: &mut [Vec<f32>]) {
    let peak = ir.iter().flatten().fold(0.0_f32, |m, v| m.max(v.abs()));
    let floor = peak * 10.0_f32.powf(TRIM_DB / 20.0);
    let keep = ir
        .iter()
        .map(|c| c.iter().rposition(|v| v.abs() > floor).map_or(0, |i| i + 1))
        .max()
        .unwrap_or(0)
        .max(1);
    for c in ir.iter_mut() {
        c.resize(keep, 0.0);
    }
}

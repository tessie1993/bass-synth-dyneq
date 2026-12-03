// Ported from SoundCraft (MIT OR Apache-2.0), craft-libs crates/audio-dsp/src/generator.rs
//! Test signals: band-limited sine, square and saw (PolyBLEP) and triangle (PolyBLAMP)
//! oscillators, and white and pink noise.
//!
//! [`Oscillator`] produces one sample per call and never allocates, for real-time use (the
//! `signal_generator` effect). [`signal`] renders a whole buffer offline.

use std::f32::consts::TAU;

use crate::craft::{MAX_CHANNELS, db_to_gain, sane_sample_rate};

/// Most samples [`signal`] renders over all channels (256 MiB of `f32`; about 11 minutes of
/// stereo at 48 kHz).
pub const MAX_SIGNAL_SAMPLES: usize = 1 << 26;

/// Test-signal waveforms.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Waveform {
    Sine,
    Square,
    Saw,
    Triangle,
    WhiteNoise,
    PinkNoise,
}

impl Waveform {
    pub const ALL: [Waveform; 6] = [Waveform::Sine, Waveform::Square, Waveform::Saw, Waveform::Triangle, Waveform::WhiteNoise, Waveform::PinkNoise];

    /// The waveform for a choice index; an index out of range gives [`Waveform::Sine`].
    pub fn from_index(i: usize) -> Waveform {
        Self::ALL.get(i).copied().unwrap_or(Waveform::Sine)
    }
}

#[inline]
fn poly_blep(t: f32, dt: f32) -> f32 {
    if dt <= 0.0 {
        0.0
    } else if t < dt {
        let t = t / dt;
        2.0 * t - t * t - 1.0
    } else if t > 1.0 - dt {
        let t = (t - 1.0) / dt;
        t * t + 2.0 * t + 1.0
    } else {
        0.0
    }
}

/// PolyBLAMP residual of a unit change of slope per sample at phase 0: `t` is the phase since the
/// corner (0..1), `dt` the phase step per sample.
#[inline]
fn poly_blamp(t: f32, dt: f32) -> f32 {
    let cube = |x: f32| x * x * x / 6.0;
    if dt <= 0.0 {
        0.0
    } else if t < dt {
        cube(1.0 - t / dt)
    } else if t > 1.0 - dt {
        cube(1.0 - (1.0 - t) / dt)
    } else {
        0.0
    }
}

/// Xorshift32 noise source: deterministic for a seed, and it does not allocate.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Noise(u32);

impl Noise {
    pub(crate) fn new(seed: u32) -> Self {
        Noise(if seed == 0 { 0x9E37_79B9 } else { seed })
    }

    #[inline]
    fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }

    /// Uniform white noise in -1..1.
    #[inline]
    pub(crate) fn bipolar(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 * (2.0 / 16_777_216.0) - 1.0
    }
}

/// Pink noise: white noise through a sum of first-order low-passes (the "economy" pinking
/// filter), within about 0.5 dB of a -3 dB per octave slope from 10 Hz to 20 kHz at 48 kHz.
#[derive(Clone, Copy, Debug, Default)]
struct Pinking {
    b: [f32; 7],
}

impl Pinking {
    #[inline]
    fn next(&mut self, white: f32) -> f32 {
        let b = &mut self.b;
        b[0] = 0.99886 * b[0] + white * 0.055_517_9;
        b[1] = 0.99332 * b[1] + white * 0.075_075_9;
        b[2] = 0.96900 * b[2] + white * 0.153_852;
        b[3] = 0.86650 * b[3] + white * 0.310_485_6;
        b[4] = 0.55000 * b[4] + white * 0.532_952_2;
        b[5] = -0.7616 * b[5] - white * 0.016_898;
        let out = b[0] + b[1] + b[2] + b[3] + b[4] + b[5] + b[6] + white * 0.5362;
        b[6] = white * 0.115_926;
        out * 0.11
    }
}

/// Phase-accumulator oscillator. Periodic waveforms peak at 1; white noise is uniform in -1..1
/// and pink noise stays within -1..1.
#[derive(Clone, Copy, Debug)]
pub struct Oscillator {
    phase: f32,
    seed: u32,
    noise: Noise,
    pink: Pinking,
}

impl Oscillator {
    /// An oscillator at phase 0. `seed` picks the noise sequence.
    pub fn new(seed: u32) -> Self {
        Oscillator { phase: 0.0, seed, noise: Noise::new(seed), pink: Pinking::default() }
    }

    /// Back to phase 0 and the start of the noise sequence.
    pub fn reset(&mut self) {
        *self = Oscillator::new(self.seed);
    }

    /// One sample of `wave`; `step` is frequency divided by sample rate, clamped to 0..0.49
    /// (a non-finite step holds the phase).
    #[inline]
    pub fn next(&mut self, wave: Waveform, step: f32) -> f32 {
        let dt = if step.is_finite() { step.clamp(0.0, 0.49) } else { 0.0 };
        let t = self.phase;
        let out = match wave {
            Waveform::Sine => (t * TAU).sin(),
            Waveform::Saw => 2.0 * t - 1.0 - poly_blep(t, dt),
            Waveform::Square => {
                let naive = if t < 0.5 { 1.0 } else { -1.0 };
                let t2 = if t + 0.5 >= 1.0 { t - 0.5 } else { t + 0.5 };
                naive + poly_blep(t, dt) - poly_blep(t2, dt)
            }
            Waveform::Triangle => {
                // Starts at 0 and rises, like the sine.
                let u = t + 0.25;
                let u = if u >= 1.0 { u - 1.0 } else { u };
                // The slope changes by -8·dt per sample at the peak (u = 0.5) and by +8·dt at
                // the trough (u = 0); PolyBLAMP rounds both corners.
                let since_peak = if u >= 0.5 { u - 0.5 } else { u + 0.5 };
                1.0 - 4.0 * (u - 0.5).abs() + 8.0 * dt * (poly_blamp(u, dt) - poly_blamp(since_peak, dt))
            }
            Waveform::WhiteNoise => self.noise.bipolar(),
            Waveform::PinkNoise => {
                let w = self.noise.bipolar();
                self.pink.next(w).clamp(-1.0, 1.0)
            }
        };
        self.phase += dt;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        out
    }
}

/// Renders `frames` frames of a test signal on `channels` identical channels. Periodic
/// waveforms peak at `level_db` dBFS (capped at 0); noise stays at or below it. `channels` is
/// capped at [`crate::craft::MAX_CHANNELS`] and `frames` so that all channels together hold at most
/// [`MAX_SIGNAL_SAMPLES`]; an unusable rate is
/// replaced as [`crate::craft::sane_sample_rate`] describes, a non-finite frequency gives 1 kHz and a
/// NaN level gives -20 dBFS.
pub fn signal(wave: Waveform, freq: f32, level_db: f32, sample_rate: f32, frames: usize, channels: usize) -> Vec<Vec<f32>> {
    let sr = sane_sample_rate(sample_rate);
    let channels = channels.min(MAX_CHANNELS);
    if channels == 0 {
        return Vec::new();
    }
    let frames = frames.min(MAX_SIGNAL_SAMPLES / channels);
    let f = if freq.is_finite() { freq.clamp(0.0, sr * 0.49) } else { 1000.0 };
    let g = db_to_gain(if level_db.is_nan() { -20.0 } else { level_db.min(0.0) });
    let mut osc = Oscillator::new(0x1234_5678);
    let mono: Vec<f32> = (0..frames).map(|_| osc.next(wave, f / sr) * g).collect();
    let mut out: Vec<Vec<f32>> = (1..channels).map(|_| mono.clone()).collect();
    out.push(mono);
    out
}


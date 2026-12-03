//! Core DSP math, smoothing, PRNG, and zero-dependency radix-2 FFT utilities.

use std::f32::consts::{PI, TAU};

pub const MIN_DB: f32 = -120.0;

#[inline(always)]
pub fn flush_denormal(x: f32) -> f32 {
    if x.is_finite() && x.abs() >= 1e-24 {
        x
    } else {
        0.0
    }
}

#[inline(always)]
pub fn sanitize(x: f32) -> f32 {
    if x.is_finite() {
        x.clamp(-16.0, 16.0)
    } else {
        0.0
    }
}

#[inline(always)]
pub fn db_to_lin(db: f32) -> f32 {
    if db <= MIN_DB {
        0.0
    } else {
        10.0_f32.powf(db * 0.05)
    }
}

#[inline(always)]
pub fn lin_to_db(lin: f32) -> f32 {
    let a = lin.abs();
    if a <= 1e-6 {
        MIN_DB
    } else {
        20.0 * a.log10()
    }
}

#[inline(always)]
pub fn midi_to_hz(note: f32) -> f32 {
    440.0 * 2.0_f32.powf((note - 69.0) / 12.0)
}

#[inline(always)]
pub fn hz_to_midi(hz: f32) -> f32 {
    69.0 + 12.0 * (hz.max(1.0) / 440.0).log2()
}

#[inline(always)]
pub fn semitones_to_ratio(st: f32) -> f32 {
    2.0_f32.powf(st / 12.0)
}

#[inline(always)]
pub fn soft_clip(x: f32) -> f32 {
    x.tanh()
}

/// Asymmetric warm tube saturation curve.
#[inline(always)]
pub fn tube_saturate(x: f32, amount: f32) -> f32 {
    if amount <= 1e-4 {
        return x;
    }
    let drive = 1.0 + amount * 6.0;
    let biased = x * drive + 0.12 * amount;
    let shaped = biased.tanh() - (0.12 * amount).tanh();
    // Compensate output loudness so soft saturation preserves perceived gain
    let norm = shaped / (1.0 + amount * 2.1);
    x * (1.0 - amount) + norm * (1.0 + amount * 0.35)
}

#[inline(always)]
pub fn ms_to_coeff(ms: f32, sample_rate: f32) -> f32 {
    let secs = (ms * 0.001).max(1e-5);
    (-1.0 / (secs * sample_rate.max(1.0))).exp()
}

/// One-pole parameter smoother.
#[derive(Clone, Copy, Debug)]
pub struct OnePole {
    pub value: f32,
    coeff: f32,
}

impl OnePole {
    pub fn new(initial: f32, time_ms: f32, sample_rate: f32) -> Self {
        Self {
            value: initial,
            coeff: ms_to_coeff(time_ms, sample_rate),
        }
    }

    pub fn set_time(&mut self, time_ms: f32, sample_rate: f32) {
        self.coeff = ms_to_coeff(time_ms, sample_rate);
    }

    #[inline(always)]
    pub fn process(&mut self, target: f32) -> f32 {
        self.value = flush_denormal(target + self.coeff * (self.value - target));
        self.value
    }

    pub fn reset(&mut self, value: f32) {
        self.value = value;
    }
}

/// Fast deterministic xorshift32 PRNG (realtime-safe, no OS calls).
#[derive(Clone, Copy, Debug)]
pub struct Rng {
    state: u32,
}

impl Rng {
    pub fn new(seed: u32) -> Self {
        Self {
            state: if seed == 0 { 0xA341_316C } else { seed },
        }
    }

    #[inline(always)]
    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.state = x;
        x
    }

    /// Uniform float in [0.0, 1.0).
    #[inline(always)]
    pub fn next_f32(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 * (1.0 / 16_777_216.0)
    }

    /// Uniform float in [-1.0, 1.0).
    #[inline(always)]
    pub fn next_bipolar(&mut self) -> f32 {
        self.next_f32() * 2.0 - 1.0
    }
}

/// In-place iterative Cooley-Tukey radix-2 FFT.
/// `re.len()` and `im.len()` must be equal powers of two.
pub fn fft_in_place(re: &mut [f32], im: &mut [f32], inverse: bool) {
    let n = re.len();
    debug_assert_eq!(n, im.len());
    debug_assert!(n.is_power_of_two());

    // Bit-reversal permutation
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }

    let sign = if inverse { 1.0_f32 } else { -1.0_f32 };
    let mut len = 2usize;
    while len <= n {
        let half = len >> 1;
        let ang = sign * TAU / (len as f32);
        let wlen_re = ang.cos();
        let wlen_im = ang.sin();
        let mut i = 0usize;
        while i < n {
            let mut w_re = 1.0_f32;
            let mut w_im = 0.0_f32;
            for k in 0..half {
                let u_re = re[i + k];
                let u_im = im[i + k];
                let v_re = re[i + k + half] * w_re - im[i + k + half] * w_im;
                let v_im = re[i + k + half] * w_im + im[i + k + half] * w_re;
                re[i + k] = u_re + v_re;
                im[i + k] = u_im + v_im;
                re[i + k + half] = u_re - v_re;
                im[i + k + half] = u_im - v_im;
                let next_re = w_re * wlen_re - w_im * wlen_im;
                let next_im = w_re * wlen_im + w_im * wlen_re;
                w_re = next_re;
                w_im = next_im;
            }
            i += len;
        }
        len <<= 1;
    }

    if inverse {
        let inv_n = 1.0 / (n as f32);
        for k in 0..n {
            re[k] *= inv_n;
            im[k] *= inv_n;
        }
    }
}

pub fn hann_window(n: usize) -> Vec<f32> {
    let denom = (n.saturating_sub(1).max(1)) as f32;
    (0..n)
        .map(|i| 0.5 * (1.0 - (TAU * (i as f32) / denom).cos()))
        .collect()
}

/// Logarithmic frequency axis helper: maps normalized x in [0, 1] -> [20 Hz, 20000 Hz].
#[inline(always)]
pub fn norm_to_freq(t: f32) -> f32 {
    20.0 * 1000.0_f32.powf(t.clamp(0.0, 1.0))
}

#[inline(always)]
pub fn freq_to_norm(hz: f32) -> f32 {
    (hz.clamp(20.0, 20_000.0) / 20.0).log10() / 3.0
}

#[inline(always)]
pub fn pi() -> f32 {
    PI
}

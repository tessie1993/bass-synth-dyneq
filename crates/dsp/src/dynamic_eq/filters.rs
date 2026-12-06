//! MeldaProduction MAutoDynamicEq-faithful MASF (Adjustable Slope Filter) Engine:
//! - All 14 filter types per band
//! - Cascaded adjustable slopes (Slope 1..5 -> 12..60 dB/oct, HP/LP up to 120 dB/oct!)
//! - Optional Analog per-filter nonlinearity
//! - Exact analytical complex frequency response evaluation H(e^{jω}) for real-time EQ graphing

use crate::math::flush_denormal;
use std::f32::consts::{PI, TAU};

pub const MAX_CASCADE_STAGES: usize = 10; // Up to 120 dB/oct (10 × 12 dB/oct)!

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum EqFilterType {
    Peak = 0,
    LowShelf = 1,
    HighShelf = 2,
    ResLowShelf = 3,
    ResHighShelf = 4,
    BandShelf = 5,
    BandShelfSteep = 6,
    HighPass = 7,
    LowPass = 8,
    HighPass1P = 9,
    LowPass1P = 10,
    BandPass = 11,
    Notch = 12,
    Tilt = 13,
}

impl EqFilterType {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::LowShelf,
            2 => Self::HighShelf,
            3 => Self::ResLowShelf,
            4 => Self::ResHighShelf,
            5 => Self::BandShelf,
            6 => Self::BandShelfSteep,
            7 => Self::HighPass,
            8 => Self::LowPass,
            9 => Self::HighPass1P,
            10 => Self::LowPass1P,
            11 => Self::BandPass,
            12 => Self::Notch,
            13 => Self::Tilt,
            _ => Self::Peak,
        }
    }

    pub fn uses_gain(self) -> bool {
        matches!(
            self,
            Self::Peak
                | Self::LowShelf
                | Self::HighShelf
                | Self::ResLowShelf
                | Self::ResHighShelf
                | Self::BandShelf
                | Self::BandShelfSteep
                | Self::Tilt
        )
    }
}

/// Normalized biquad section: y[n] = b0*x[n] + b1*x[n-1] + b2*x[n-2] - a1*y[n-1] - a2*y[n-2]
#[derive(Clone, Copy, Debug)]
pub struct BiquadCoeffs {
    pub b0: f32,
    pub b1: f32,
    pub b2: f32,
    pub a1: f32,
    pub a2: f32,
}

impl Default for BiquadCoeffs {
    fn default() -> Self {
        Self::bypass()
    }
}

impl BiquadCoeffs {
    pub const fn bypass() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
        }
    }

    /// Analytical magnitude squared |H(e^{jω})|^2 at frequency `freq_hz`.
    #[inline(always)]
    pub fn mag_sq(&self, freq_hz: f32, sample_rate: f32) -> f32 {
        let w = (TAU * freq_hz / sample_rate).clamp(1e-6, PI - 1e-5);
        let cw = w.cos();
        let sw = w.sin();
        let c2w = 2.0 * cw * cw - 1.0;
        let s2w = 2.0 * sw * cw;

        let num_re = self.b0 + self.b1 * cw + self.b2 * c2w;
        let num_im = -(self.b1 * sw + self.b2 * s2w);
        let den_re = 1.0 + self.a1 * cw + self.a2 * c2w;
        let den_im = -(self.a1 * sw + self.a2 * s2w);

        let num = num_re * num_re + num_im * num_im;
        let den = (den_re * den_re + den_im * den_im).max(1e-18);
        num / den
    }
}

/// Transposed Direct Form II biquad state (numerically superior under dynamic modulation!).
#[derive(Clone, Copy, Debug, Default)]
pub struct BiquadState {
    z1: f32,
    z2: f32,
}

impl BiquadState {
    pub fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }

    #[inline(always)]
    pub fn process(&mut self, x: f32, c: &BiquadCoeffs) -> f32 {
        let y = c.b0 * x + self.z1;
        self.z1 = flush_denormal(c.b1 * x - c.a1 * y + self.z2);
        self.z2 = flush_denormal(c.b2 * x - c.a2 * y);
        y
    }

    /// Analog-mode tick with subtle internal saturating nonlinearity inside filter feedback.
    #[inline(always)]
    pub fn process_analog(&mut self, x: f32, c: &BiquadCoeffs, analog_amt: f32) -> f32 {
        let y_lin = c.b0 * x + self.z1;
        let k = analog_amt * 0.45;
        let y = if k > 1e-4 {
            let nl = (y_lin * (1.0 + k)).tanh() / (1.0 + k);
            y_lin * (1.0 - k) + nl * k
        } else {
            y_lin
        };
        self.z1 = flush_denormal(c.b1 * x - c.a1 * y + self.z2);
        self.z2 = flush_denormal(c.b2 * x - c.a2 * y);
        y
    }
}

/// Multi-stage filter cascade (1 to MAX_CASCADE_STAGES biquads).
#[derive(Clone, Copy, Debug)]
pub struct FilterCascade {
    pub stages: usize,
    pub coeffs: [BiquadCoeffs; MAX_CASCADE_STAGES],
}

impl Default for FilterCascade {
    fn default() -> Self {
        Self {
            stages: 0,
            coeffs: [BiquadCoeffs::bypass(); MAX_CASCADE_STAGES],
        }
    }
}

impl FilterCascade {
    pub fn mag_db(&self, freq_hz: f32, sample_rate: f32) -> f32 {
        if self.stages == 0 {
            return 0.0;
        }
        let mut mag2 = 1.0_f32;
        for c in &self.coeffs[..self.stages] {
            mag2 *= c.mag_sq(freq_hz, sample_rate);
        }
        10.0 * mag2.max(1e-12).log10()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct StereoCascadeState {
    l: [BiquadState; MAX_CASCADE_STAGES],
    r: [BiquadState; MAX_CASCADE_STAGES],
}

impl Default for StereoCascadeState {
    fn default() -> Self {
        Self {
            l: [BiquadState::default(); MAX_CASCADE_STAGES],
            r: [BiquadState::default(); MAX_CASCADE_STAGES],
        }
    }
}

impl StereoCascadeState {
    pub fn reset(&mut self) {
        for i in 0..MAX_CASCADE_STAGES {
            self.l[i].reset();
            self.r[i].reset();
        }
    }

    #[inline(always)]
    pub fn process_stereo(
        &mut self,
        mut x_l: f32,
        mut x_r: f32,
        cascade: &FilterCascade,
        analog_amt: f32,
        do_l: bool,
        do_r: bool,
    ) -> (f32, f32) {
        if analog_amt > 1e-4 {
            for i in 0..cascade.stages {
                let c = &cascade.coeffs[i];
                if do_l {
                    x_l = self.l[i].process_analog(x_l, c, analog_amt);
                }
                if do_r {
                    x_r = self.r[i].process_analog(x_r, c, analog_amt);
                }
            }
        } else {
            for i in 0..cascade.stages {
                let c = &cascade.coeffs[i];
                if do_l {
                    x_l = self.l[i].process(x_l, c);
                }
                if do_r {
                    x_r = self.r[i].process(x_r, c);
                }
            }
        }
        (x_l, x_r)
    }
}

/// Design a single-pole 6 dB/oct High-Pass or Low-Pass as a biquad.
pub fn design_1pole(is_hp: bool, freq_hz: f32, sample_rate: f32) -> BiquadCoeffs {
    let f = freq_hz.clamp(12.0, sample_rate * 0.47);
    let k = (PI * f / sample_rate).tan();
    let norm = 1.0 / (1.0 + k);
    if is_hp {
        BiquadCoeffs {
            b0: norm,
            b1: -norm,
            b2: 0.0,
            a1: (k - 1.0) * norm,
            a2: 0.0,
        }
    } else {
        let b = k * norm;
        BiquadCoeffs {
            b0: b,
            b1: b,
            b2: 0.0,
            a1: (k - 1.0) * norm,
            a2: 0.0,
        }
    }
}

/// Design RBJ / analog-matched biquad section.
pub fn design_biquad(kind: EqFilterType, freq_hz: f32, q: f32, gain_db: f32, sample_rate: f32) -> BiquadCoeffs {
    let f = freq_hz.clamp(14.0, sample_rate * 0.47);
    let q_clamped = q.clamp(0.1, 24.0);
    let w0 = TAU * f / sample_rate;
    let cw = w0.cos();
    let sw = w0.sin();
    let a = 10.0_f32.powf(gain_db.clamp(-36.0, 36.0) / 40.0);

    let (b0, b1, b2, a0, a1, a2) = match kind {
        EqFilterType::Peak => {
            if gain_db.abs() < 1e-4 {
                return BiquadCoeffs::bypass();
            }
            let alpha = sw / (2.0 * q_clamped);
            (
                1.0 + alpha * a,
                -2.0 * cw,
                1.0 - alpha * a,
                1.0 + alpha / a,
                -2.0 * cw,
                1.0 - alpha / a,
            )
        }
        EqFilterType::LowShelf | EqFilterType::ResLowShelf => {
            if gain_db.abs() < 1e-4 {
                return BiquadCoeffs::bypass();
            }
            // MASF Low-Shelf uses resonance-free slope (Q capped <= 0.707); ResLowShelf allows resonant overshoot
            let q_eff = if kind == EqFilterType::LowShelf {
                q_clamped.min(std::f32::consts::FRAC_1_SQRT_2)
            } else {
                q_clamped.max(0.5)
            };
            let alpha = sw / (2.0 * q_eff);
            let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;
            (
                a * ((a + 1.0) - (a - 1.0) * cw + two_sqrt_a_alpha),
                2.0 * a * ((a - 1.0) - (a + 1.0) * cw),
                a * ((a + 1.0) - (a - 1.0) * cw - two_sqrt_a_alpha),
                (a + 1.0) + (a - 1.0) * cw + two_sqrt_a_alpha,
                -2.0 * ((a - 1.0) + (a + 1.0) * cw),
                (a + 1.0) + (a - 1.0) * cw - two_sqrt_a_alpha,
            )
        }
        EqFilterType::HighShelf | EqFilterType::ResHighShelf => {
            if gain_db.abs() < 1e-4 {
                return BiquadCoeffs::bypass();
            }
            let q_eff = if kind == EqFilterType::HighShelf {
                q_clamped.min(std::f32::consts::FRAC_1_SQRT_2)
            } else {
                q_clamped.max(0.5)
            };
            let alpha = sw / (2.0 * q_eff);
            let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;
            (
                a * ((a + 1.0) + (a - 1.0) * cw + two_sqrt_a_alpha),
                -2.0 * a * ((a - 1.0) + (a + 1.0) * cw),
                a * ((a + 1.0) + (a - 1.0) * cw - two_sqrt_a_alpha),
                (a + 1.0) - (a - 1.0) * cw + two_sqrt_a_alpha,
                2.0 * ((a - 1.0) - (a + 1.0) * cw),
                (a + 1.0) - (a - 1.0) * cw - two_sqrt_a_alpha,
            )
        }
        EqFilterType::HighPass => {
            let alpha = sw / (2.0 * q_clamped);
            (
                (1.0 + cw) * 0.5,
                -(1.0 + cw),
                (1.0 + cw) * 0.5,
                1.0 + alpha,
                -2.0 * cw,
                1.0 - alpha,
            )
        }
        EqFilterType::LowPass => {
            let alpha = sw / (2.0 * q_clamped);
            (
                (1.0 - cw) * 0.5,
                1.0 - cw,
                (1.0 - cw) * 0.5,
                1.0 + alpha,
                -2.0 * cw,
                1.0 - alpha,
            )
        }
        EqFilterType::HighPass1P => return design_1pole(true, f, sample_rate),
        EqFilterType::LowPass1P => return design_1pole(false, f, sample_rate),
        EqFilterType::BandPass => {
            let alpha = sw / (2.0 * q_clamped);
            (alpha, 0.0, -alpha, 1.0 + alpha, -2.0 * cw, 1.0 - alpha)
        }
        EqFilterType::Notch => {
            let alpha = sw / (2.0 * q_clamped);
            (1.0, -2.0 * cw, 1.0, 1.0 + alpha, -2.0 * cw, 1.0 - alpha)
        }
        EqFilterType::BandShelf | EqFilterType::BandShelfSteep | EqFilterType::Tilt => {
            // Handled at cascade level below; single-section fallback is peak
            let alpha = sw / (2.0 * q_clamped);
            (
                1.0 + alpha * a,
                -2.0 * cw,
                1.0 - alpha * a,
                1.0 + alpha / a,
                -2.0 * cw,
                1.0 - alpha / a,
            )
        }
    };

    let inv_a0 = 1.0 / a0;
    BiquadCoeffs {
        b0: b0 * inv_a0,
        b1: b1 * inv_a0,
        b2: b2 * inv_a0,
        a1: a1 * inv_a0,
        a2: a2 * inv_a0,
    }
}

/// Design a full MASF multi-stage cascade for any of the 14 MAutoDynamicEq filter types!
/// `slope` in 1..=5 controls filter order (1 = 12 dB/oct, 2 = 24 dB/oct, ..., 5 = 60 dB/oct).
pub fn design_masf_band(
    kind: EqFilterType,
    freq_hz: f32,
    q: f32,
    gain_db: f32,
    slope: usize,
    sample_rate: f32,
) -> FilterCascade {
    let mut cas = FilterCascade::default();
    let order = slope.clamp(1, 5);

    match kind {
        EqFilterType::BandShelf | EqFilterType::BandShelfSteep => {
            // Melda Band-Shelf: flat-topped band built from paired LowShelf + HighShelf around center freq!
            if gain_db.abs() < 1e-4 {
                return cas;
            }
            let half_bw_oct = (0.75 / q.clamp(0.15, 10.0)).clamp(0.08, 3.0);
            let f_lo = (freq_hz / 2.0_f32.powf(half_bw_oct)).clamp(18.0, sample_rate * 0.44);
            let f_hi = (freq_hz * 2.0_f32.powf(half_bw_oct)).clamp(24.0, sample_rate * 0.46);
            let reps = if kind == EqFilterType::BandShelfSteep {
                order.clamp(2, 3)
            } else {
                order.min(3)
            };
            let per_gain = gain_db / (reps as f32);
            let q_shelf = if kind == EqFilterType::BandShelfSteep {
                0.85
            } else {
                0.65
            };
            let mut idx = 0;
            for _ in 0..reps {
                if idx + 1 < MAX_CASCADE_STAGES {
                    cas.coeffs[idx] = design_biquad(EqFilterType::HighShelf, f_lo, q_shelf, per_gain, sample_rate);
                    cas.coeffs[idx + 1] = design_biquad(EqFilterType::HighShelf, f_hi, q_shelf, -per_gain, sample_rate);
                    idx += 2;
                }
            }
            cas.stages = idx;
            cas
        }
        EqFilterType::Tilt => {
            // Smooth Tilt / Slope filter: opposite LowShelf (-g/2) + HighShelf (+g/2) pivoting around freq_hz
            if gain_db.abs() < 1e-4 {
                return cas;
            }
            let q_tilt = (q * 0.5).clamp(0.2, 0.707);
            cas.coeffs[0] = design_biquad(EqFilterType::HighShelf, freq_hz, q_tilt, gain_db * 0.5, sample_rate);
            cas.coeffs[1] = design_biquad(EqFilterType::LowShelf, freq_hz, q_tilt, -gain_db * 0.5, sample_rate);
            cas.stages = 2;
            cas
        }
        EqFilterType::HighPass1P | EqFilterType::LowPass1P => {
            cas.coeffs[0] = design_1pole(kind == EqFilterType::HighPass1P, freq_hz, sample_rate);
            cas.stages = 1;
            cas
        }
        EqFilterType::HighPass | EqFilterType::LowPass => {
            // Butterworth-Q cascaded stages for resonance-free steep slopes (12..60 dB/oct)
            // while still honoring user Q on the primary stage!
            for (s, slot) in cas.coeffs.iter_mut().enumerate().take(order) {
                let stage_q = if order == 1 {
                    q
                } else {
                    let bw_q = butterworth_stage_q(order, s);
                    if s == 0 {
                        (bw_q * (q / std::f32::consts::FRAC_1_SQRT_2)).clamp(0.2, 16.0)
                    } else {
                        bw_q
                    }
                };
                *slot = design_biquad(kind, freq_hz, stage_q, 0.0, sample_rate);
            }
            cas.stages = order;
            cas
        }
        EqFilterType::Peak
        | EqFilterType::LowShelf
        | EqFilterType::HighShelf
        | EqFilterType::ResLowShelf
        | EqFilterType::ResHighShelf => {
            if gain_db.abs() < 1e-4 {
                return cas;
            }
            // Melda Adjustable Slope divides total gain across `order` cascaded stages
            let per_gain = gain_db / (order as f32);
            for slot in cas.coeffs.iter_mut().take(order) {
                *slot = design_biquad(kind, freq_hz, q, per_gain, sample_rate);
            }
            cas.stages = order;
            cas
        }
        EqFilterType::BandPass | EqFilterType::Notch => {
            let stages = order.min(3);
            for slot in cas.coeffs.iter_mut().take(stages) {
                *slot = design_biquad(kind, freq_hz, q, 0.0, sample_rate);
            }
            cas.stages = stages;
            cas
        }
    }
}

/// Design MAutoDynamicEq's dedicated Edge High-Pass / Low-Pass filters (6 dB/oct to 120 dB/oct!).
/// `slope_db`: 6, 12, 18, 24, 36, 48, 72, 96, or 120 dB/oct.
pub fn design_edge_filter(is_hp: bool, freq_hz: f32, slope_db: usize, sample_rate: f32) -> FilterCascade {
    let mut cas = FilterCascade::default();
    if slope_db == 0 {
        return cas;
    }
    let poles = (slope_db / 6).clamp(1, 20);
    let biquads = poles / 2;
    let has_odd_pole = (poles % 2) == 1;
    let kind = if is_hp {
        EqFilterType::HighPass
    } else {
        EqFilterType::LowPass
    };

    let mut idx = 0usize;
    for s in 0..biquads.min(MAX_CASCADE_STAGES) {
        let q = butterworth_pole_q(poles, s);
        cas.coeffs[idx] = design_biquad(kind, freq_hz, q, 0.0, sample_rate);
        idx += 1;
    }
    if has_odd_pole && idx < MAX_CASCADE_STAGES {
        cas.coeffs[idx] = design_1pole(is_hp, freq_hz, sample_rate);
        idx += 1;
    }
    cas.stages = idx;
    cas
}

fn butterworth_stage_q(num_biquads: usize, stage: usize) -> f32 {
    butterworth_pole_q(num_biquads * 2, stage)
}

/// Q of pole pair `pair_idx`; odd orders put the pairs at kπ/n next to the real pole.
fn butterworth_pole_q(total_poles: usize, pair_idx: usize) -> f32 {
    let odd = (total_poles % 2) as f32;
    let angle = PI * (2.0 * pair_idx as f32 + 1.0 + odd) / (2.0 * total_poles as f32);
    1.0 / (2.0 * angle.cos().max(0.05))
}

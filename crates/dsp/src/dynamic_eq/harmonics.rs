//! Per-band Harmonics Cloning Engine:
//! Creates dynamic harmonic filter clones above the fundamental band frequency using
//! either Linear harmonic series (f, 2f, 3f, 4f...) or Logarithmic semitone spacing
//! (f * 2^(k * semitones / 12)), with an individual Harmonics Grid mask and
//! Dynamics-by-Fundamental toggle.

use crate::dynamic_eq::detector::{BandDetector, BandDynamicsParams};
use crate::dynamic_eq::filters::{design_biquad, BiquadCoeffs, BiquadState, EqFilterType};
use crate::math::semitones_to_ratio;

pub const MAX_HARMONICS: usize = 6;

#[derive(Clone, Copy, Debug)]
pub struct HarmonicsParams {
    /// -1.0..+1.0 (0 = disabled, negative alternates +/- gain on odd/even harmonics!)
    pub depth: f32,
    /// false = logarithmic (octave/interval spacing), true = linear harmonic series (2f, 3f, 4f...)
    pub linear: bool,
    /// Interval in semitones (default 12.0 = octave / 1x linear step)
    pub semitones: f32,
    /// Maximum number of harmonic clones (0..=MAX_HARMONICS)
    pub max_count: usize,
    /// Bitmask of enabled harmonics (bit 0 = 1st harmonic clone, etc.)
    pub grid_mask: u8,
    /// true = all harmonics share fundamental's dynamic gain; false = independent detectors
    pub dynamics_by_fundamental: bool,
}

impl Default for HarmonicsParams {
    fn default() -> Self {
        Self {
            depth: 0.0,
            linear: true, // Linear is killer for bass synth harmonic series (2f, 3f, 4f...)!
            semitones: 12.0,
            max_count: 4,
            grid_mask: 0b0011_1111,
            dynamics_by_fundamental: true,
        }
    }
}

#[derive(Clone)]
pub struct BandHarmonics {
    coeffs: [BiquadCoeffs; MAX_HARMONICS],
    static_coeffs: [BiquadCoeffs; MAX_HARMONICS],
    slot_enabled: [bool; MAX_HARMONICS],
    filter_active: [bool; MAX_HARMONICS],
    static_active: [bool; MAX_HARMONICS],
    freqs: [f32; MAX_HARMONICS],
    state_l: [BiquadState; MAX_HARMONICS],
    state_r: [BiquadState; MAX_HARMONICS],
    detectors: Vec<BandDetector>,
}

impl BandHarmonics {
    pub fn new() -> Self {
        Self {
            coeffs: [BiquadCoeffs::bypass(); MAX_HARMONICS],
            static_coeffs: [BiquadCoeffs::bypass(); MAX_HARMONICS],
            slot_enabled: [false; MAX_HARMONICS],
            filter_active: [false; MAX_HARMONICS],
            static_active: [false; MAX_HARMONICS],
            freqs: [0.0; MAX_HARMONICS],
            state_l: [BiquadState::default(); MAX_HARMONICS],
            state_r: [BiquadState::default(); MAX_HARMONICS],
            detectors: (0..MAX_HARMONICS).map(|_| BandDetector::new()).collect(),
        }
    }

    pub fn reset(&mut self) {
        for i in 0..MAX_HARMONICS {
            self.state_l[i].reset();
            self.state_r[i].reset();
            self.detectors[i].reset();
        }
    }

    pub fn is_active(p: &HarmonicsParams) -> bool {
        p.depth.abs() > 1e-3 && p.max_count > 0 && p.grid_mask != 0
    }

    /// Recompute harmonic frequencies and biquad coefficients for the current control block: detectors run at
    /// `sample_rate`, the filters at `filter_rate` (twice it when oversampled).
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        base_freq_hz: f32,
        base_q: f32,
        base_static_gain_db: f32,
        base_dyn_gain_db: f32,
        band_type: EqFilterType,
        harm_p: &HarmonicsParams,
        dyn_p: &BandDynamicsParams,
        sample_rate: f32,
        filter_rate: f32,
    ) {
        let nyq = sample_rate * 0.45;
        let depth_abs = harm_p.depth.abs().clamp(0.0, 1.0);
        let alt_sign = harm_p.depth < 0.0;
        let count = harm_p.max_count.min(MAX_HARMONICS);

        if !Self::is_active(harm_p) || !band_type.uses_gain() {
            for i in 0..MAX_HARMONICS {
                self.slot_enabled[i] = false;
                self.filter_active[i] = false;
                self.static_active[i] = false;
            }
            return;
        }

        let step_ratio = harm_p.semitones.clamp(1.0, 24.0) / 12.0;

        for i in 0..MAX_HARMONICS {
            if i >= count || (harm_p.grid_mask & (1 << i)) == 0 {
                self.slot_enabled[i] = false;
                self.filter_active[i] = false;
                self.static_active[i] = false;
                continue;
            }
            let k = (i + 1) as f32;
            let freq = if harm_p.linear {
                // Physical harmonic series: f * (1 + k * semitones/12) -> for 12st: 2f, 3f, 4f, 5f...
                base_freq_hz * (1.0 + k * step_ratio)
            } else {
                // Logarithmic spacing: f * 2^(k * semitones/12) -> for 12st: 2f, 4f, 8f...
                base_freq_hz * semitones_to_ratio(k * harm_p.semitones.clamp(1.0, 24.0))
            };
            if freq >= nyq {
                self.slot_enabled[i] = false;
                self.filter_active[i] = false;
                self.static_active[i] = false;
                continue;
            }

            self.slot_enabled[i] = true;

            // Higher harmonics attenuate gently when |depth| < 1.0
            let atten = depth_abs.powf(0.5 + 0.5 * k);
            let sign = if alt_sign && (i % 2 == 0) { -1.0 } else { 1.0 };

            let dyn_g = if harm_p.dynamics_by_fundamental {
                base_dyn_gain_db
            } else {
                self.detectors[i].update_filters(EqFilterType::Peak, freq, base_q, dyn_p, sample_rate);
                self.detectors[i].current_dyn_gain_db
            };

            let static_gain = base_static_gain_db * atten * sign;
            let total_gain = (base_static_gain_db + dyn_g) * atten * sign;
            // In linear mode, slightly tighten Q on upper harmonics so adjacent partials stay distinct
            let harm_q = if harm_p.linear {
                (base_q * (1.0 + 0.35 * k)).clamp(0.3, 18.0)
            } else {
                base_q
            };

            self.freqs[i] = freq;
            self.static_coeffs[i] = design_biquad(EqFilterType::Peak, freq, harm_q, static_gain, filter_rate);
            self.static_active[i] = static_gain.abs() > 1e-3;
            self.coeffs[i] = design_biquad(EqFilterType::Peak, freq, harm_q, total_gain, filter_rate);
            self.filter_active[i] = total_gain.abs() > 1e-3;
        }
    }

    #[allow(clippy::too_many_arguments)]
    #[inline(always)]
    pub fn process_sample(
        &mut self,
        mut x_l: f32,
        mut x_r: f32,
        det_l: f32,
        det_r: f32,
        harm_p: &HarmonicsParams,
        dyn_p: &BandDynamicsParams,
        analog_amt: f32,
        do_l: bool,
        do_r: bool,
        detect: bool,
        sample_rate: f32,
    ) -> (f32, f32) {
        if !Self::is_active(harm_p) {
            return (x_l, x_r);
        }
        for i in 0..MAX_HARMONICS {
            if !self.slot_enabled[i] {
                continue;
            }
            if detect && !harm_p.dynamics_by_fundamental && dyn_p.enabled && dyn_p.dynamic_gain_db.abs() > 1e-4 {
                let _ = self.detectors[i].process_sample(det_l, det_r, dyn_p, sample_rate);
            }
            if !self.filter_active[i] {
                continue;
            }
            let c = &self.coeffs[i];
            if analog_amt > 1e-4 {
                if do_l {
                    x_l = self.state_l[i].process_analog(x_l, c, analog_amt);
                }
                if do_r {
                    x_r = self.state_r[i].process_analog(x_r, c, analog_amt);
                }
            } else {
                if do_l {
                    x_l = self.state_l[i].process(x_l, c);
                }
                if do_r {
                    x_r = self.state_r[i].process(x_r, c);
                }
            }
        }
        (x_l, x_r)
    }

    /// Analytical magnitude contribution (dB) of all active static+dynamic harmonics at `freq_hz`.
    pub fn mag_db(&self, freq_hz: f32, sample_rate: f32) -> f32 {
        let mut mag2 = 1.0_f32;
        for i in 0..MAX_HARMONICS {
            if self.filter_active[i] {
                mag2 *= self.coeffs[i].mag_sq(freq_hz, sample_rate);
            }
        }
        10.0 * mag2.max(1e-12).log10()
    }

    /// Analytical magnitude contribution (dB) of static harmonics at `freq_hz`.
    pub fn static_mag_db(&self, freq_hz: f32, sample_rate: f32) -> f32 {
        let mut mag2 = 1.0_f32;
        for i in 0..MAX_HARMONICS {
            if self.static_active[i] {
                mag2 *= self.static_coeffs[i].mag_sq(freq_hz, sample_rate);
            }
        }
        10.0 * mag2.max(1e-12).log10()
    }
}

impl Default for BandHarmonics {
    fn default() -> Self {
        Self::new()
    }
}

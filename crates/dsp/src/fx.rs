//! Serum 2 Bass FX Rack:
//! - Distortion (Tube, SoftClip, HardClip, Diode, Wavefold, Bitcrush) with Low/High bass-safe splitter
//! - Hyper / Dimension Stereo Chorus Widener
//! - 3-Band OTT-style Multiband Upward/Downward Compressor
//! - Stereo Ping-Pong Delay
//! - Mono-Below-X Bass Utility (keeps sub mono & phase-coherent!)

use crate::math::{flush_denormal, ms_to_coeff};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum DistType {
    Tube = 0,
    SoftClip = 1,
    HardClip = 2,
    Diode = 3,
    Wavefold = 4,
    Bitcrush = 5,
}

impl DistType {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::SoftClip,
            2 => Self::HardClip,
            3 => Self::Diode,
            4 => Self::Wavefold,
            5 => Self::Bitcrush,
            _ => Self::Tube,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct FxParams {
    // Distortion
    pub dist_enabled: bool,
    pub dist_type: DistType,
    pub dist_drive: f32, // 0..1
    pub dist_mix: f32,   // 0..1
    /// Serum 2 Low/High splitter: keep sub below this Hz clean while distorting mids/highs!
    pub dist_split_hz: f32, // 20..500 (20 = full-band)

    // Hyper / Dimension
    pub hyper_enabled: bool,
    pub hyper_mix: f32,    // 0..1
    pub hyper_detune: f32, // 0..1
    pub dim_size: f32,     // 0..1
    pub dim_mix: f32,      // 0..1

    // OTT Multiband Comp
    pub ott_enabled: bool,
    pub ott_depth: f32, // 0..1
    pub ott_time: f32,  // 0..1

    // Stereo Delay
    pub delay_enabled: bool,
    pub delay_time_ms: f32, // 20..900
    pub delay_feedback: f32, // 0..0.85
    pub delay_mix: f32,     // 0..1

    // Bass Mono Utility
    pub mono_below_hz: f32, // 20..300 (0 or <=22 disables)
}

impl Default for FxParams {
    fn default() -> Self {
        Self {
            dist_enabled: true,
            dist_type: DistType::Tube,
            dist_drive: 0.35,
            dist_mix: 0.65,
            dist_split_hz: 110.0,
            hyper_enabled: true,
            hyper_mix: 0.28,
            hyper_detune: 0.35,
            dim_size: 0.3,
            dim_mix: 0.22,
            ott_enabled: true,
            ott_depth: 0.35,
            ott_time: 0.35,
            delay_enabled: false,
            delay_time_ms: 250.0,
            delay_feedback: 0.35,
            delay_mix: 0.18,
            mono_below_hz: 120.0,
        }
    }
}

const CHORUS_LEN: usize = 4096;
const DELAY_LEN: usize = 65536;

pub struct FxRack {
    sample_rate: f32,
    // Distortion low/high splitter LP states
    split_lp_l: f32,
    split_lp_r: f32,
    // Hyper / Dimension
    chorus_l: Vec<f32>,
    chorus_r: Vec<f32>,
    chorus_idx: usize,
    chorus_phase: f32,
    // OTT 3-band Linkwitz-style 1-pole crossover states + envelopes
    ott_lo_l: f32,
    ott_lo_r: f32,
    ott_hi_l: f32,
    ott_hi_r: f32,
    ott_env: [f32; 3],
    // Stereo delay
    del_l: Vec<f32>,
    del_r: Vec<f32>,
    del_idx: usize,
    del_damp_l: f32,
    del_damp_r: f32,
    // Mono-below-X filter on Side channel
    mono_side_lp: f32,
}

impl FxRack {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            split_lp_l: 0.0,
            split_lp_r: 0.0,
            chorus_l: vec![0.0; CHORUS_LEN],
            chorus_r: vec![0.0; CHORUS_LEN],
            chorus_idx: 0,
            chorus_phase: 0.0,
            ott_lo_l: 0.0,
            ott_lo_r: 0.0,
            ott_hi_l: 0.0,
            ott_hi_r: 0.0,
            ott_env: [0.05; 3],
            del_l: vec![0.0; DELAY_LEN],
            del_r: vec![0.0; DELAY_LEN],
            del_idx: 0,
            del_damp_l: 0.0,
            del_damp_r: 0.0,
            mono_side_lp: 0.0,
        }
    }

    pub fn set_sample_rate(&mut self, sr: f32) {
        self.sample_rate = sr.max(8000.0);
    }

    pub fn reset(&mut self) {
        self.split_lp_l = 0.0;
        self.split_lp_r = 0.0;
        self.chorus_l.fill(0.0);
        self.chorus_r.fill(0.0);
        self.del_l.fill(0.0);
        self.del_r.fill(0.0);
        self.ott_lo_l = 0.0;
        self.ott_lo_r = 0.0;
        self.ott_hi_l = 0.0;
        self.ott_hi_r = 0.0;
        self.ott_env = [0.05; 3];
        self.mono_side_lp = 0.0;
    }

    #[inline(always)]
    pub fn process_sample(&mut self, mut l: f32, mut r: f32, p: &FxParams, drive_mod: f32) -> (f32, f32) {
        let sr = self.sample_rate;

        // 1. Distortion with Serum 2 Low/High bass-safe splitter
        if p.dist_enabled && p.dist_mix > 1e-4 {
            let drive = (p.dist_drive + drive_mod).clamp(0.0, 1.0);
            let (low_l, hi_l, low_r, hi_r) = if p.dist_split_hz > 25.0 {
                let g = (1.0 - (-TAU * p.dist_split_hz / sr).exp()).clamp(0.001, 0.5);
                self.split_lp_l = flush_denormal(self.split_lp_l + g * (l - self.split_lp_l));
                self.split_lp_r = flush_denormal(self.split_lp_r + g * (r - self.split_lp_r));
                (self.split_lp_l, l - self.split_lp_l, self.split_lp_r, r - self.split_lp_r)
            } else {
                (0.0, l, 0.0, r)
            };
            let wet_l = low_l + apply_distortion(hi_l, p.dist_type, drive);
            let wet_r = low_r + apply_distortion(hi_r, p.dist_type, drive);
            l = l * (1.0 - p.dist_mix) + wet_l * p.dist_mix;
            r = r * (1.0 - p.dist_mix) + wet_r * p.dist_mix;
        }

        // 2. Hyper / Dimension Stereo Chorus
        if p.hyper_enabled && (p.hyper_mix > 1e-4 || p.dim_mix > 1e-4) {
            self.chorus_l[self.chorus_idx] = l;
            self.chorus_r[self.chorus_idx] = r;
            let rate = 0.35 + p.hyper_detune * 2.2;
            self.chorus_phase = (self.chorus_phase + rate / sr).fract();
            let depth = (2.0 + p.hyper_detune * 12.0) * (sr * 0.001);
            let base = 7.0 * (sr * 0.001);
            let d1 = base + depth * (0.5 + 0.5 * (TAU * self.chorus_phase).sin());
            let d2 = base + depth * (0.5 + 0.5 * (TAU * (self.chorus_phase + 0.33)).sin());
            let d3 = base + depth * (0.5 + 0.5 * (TAU * (self.chorus_phase + 0.67)).sin());

            let h_l = 0.5 * (read_delay(&self.chorus_l, self.chorus_idx, d1)
                + read_delay(&self.chorus_r, self.chorus_idx, d2));
            let h_r = 0.5 * (read_delay(&self.chorus_r, self.chorus_idx, d3)
                + read_delay(&self.chorus_l, self.chorus_idx, d2));

            l = l * (1.0 - p.hyper_mix * 0.5) + h_l * (p.hyper_mix * 0.65);
            r = r * (1.0 - p.hyper_mix * 0.5) + h_r * (p.hyper_mix * 0.65);

            // Dimension Expander (4 short complementary comb taps with opposite polarity L/R)
            if p.dim_mix > 1e-4 {
                let dm = (4.0 + p.dim_size * 22.0) * (sr * 0.001);
                let mono = 0.5 * (l + r);
                let t1 = read_delay(&self.chorus_l, self.chorus_idx, dm);
                let t2 = read_delay(&self.chorus_r, self.chorus_idx, dm * 1.37);
                let side = (t1 - t2) * 0.5 * p.dim_mix;
                l = mono + (l - mono) + side;
                r = mono + (r - mono) - side;
            }
            self.chorus_idx = (self.chorus_idx + 1) % CHORUS_LEN;
        }

        // 3. 3-Band OTT Multiband Upward/Downward Compressor
        if p.ott_enabled && p.ott_depth > 1e-4 {
            let g_lo = (1.0 - (-TAU * 160.0 / sr).exp()).clamp(0.001, 0.5);
            let g_hi = (1.0 - (-TAU * 2400.0 / sr).exp()).clamp(0.001, 0.5);
            self.ott_lo_l = flush_denormal(self.ott_lo_l + g_lo * (l - self.ott_lo_l));
            self.ott_lo_r = flush_denormal(self.ott_lo_r + g_lo * (r - self.ott_lo_r));
            self.ott_hi_l = flush_denormal(self.ott_hi_l + g_hi * (l - self.ott_hi_l));
            self.ott_hi_r = flush_denormal(self.ott_hi_r + g_hi * (r - self.ott_hi_r));

            let bands_l = [self.ott_lo_l, self.ott_hi_l - self.ott_lo_l, l - self.ott_hi_l];
            let bands_r = [self.ott_lo_r, self.ott_hi_r - self.ott_lo_r, r - self.ott_hi_r];

            let att = ms_to_coeff(3.0 + p.ott_time * 35.0, sr);
            let rel = ms_to_coeff(35.0 + p.ott_time * 220.0, sr);
            let targets = [0.22_f32, 0.16_f32, 0.12_f32];

            let mut sum_l = 0.0_f32;
            let mut sum_r = 0.0_f32;
            for b in 0..3 {
                let mag = bands_l[b].abs().max(bands_r[b].abs());
                let c = if mag > self.ott_env[b] { att } else { rel };
                self.ott_env[b] = flush_denormal(mag + c * (self.ott_env[b] - mag));
                let env = self.ott_env[b].max(0.008);
                // Upward + Downward compression around band target
                let ratio_gain = (targets[b] / env).powf(0.58).clamp(0.25, 3.4);
                sum_l += bands_l[b] * ratio_gain;
                sum_r += bands_r[b] * ratio_gain;
            }
            let d = p.ott_depth;
            l = l * (1.0 - d) + (sum_l * 0.85).tanh() * d;
            r = r * (1.0 - d) + (sum_r * 0.85).tanh() * d;
        }

        // 4. Stereo Ping-Pong Delay
        if p.delay_enabled && p.delay_mix > 1e-4 {
            let d_samps = (p.delay_time_ms.clamp(20.0, 900.0) * 0.001 * sr)
                .clamp(64.0, (DELAY_LEN - 4) as f32);
            let tap_l = read_delay(&self.del_l, self.del_idx, d_samps);
            let tap_r = read_delay(&self.del_r, self.del_idx, d_samps * 0.75);
            // Warm LP damping in feedback
            self.del_damp_l = flush_denormal(self.del_damp_l + 0.25 * (tap_l - self.del_damp_l));
            self.del_damp_r = flush_denormal(self.del_damp_r + 0.25 * (tap_r - self.del_damp_r));
            let fb = p.delay_feedback.clamp(0.0, 0.85);
            self.del_l[self.del_idx] = (l + self.del_damp_r * fb).clamp(-4.0, 4.0);
            self.del_r[self.del_idx] = (r + self.del_damp_l * fb).clamp(-4.0, 4.0);
            self.del_idx = (self.del_idx + 1) % DELAY_LEN;
            l += tap_l * p.delay_mix;
            r += tap_r * p.delay_mix;
        }

        // 5. Mono-Below-X Utility (high-passes the Side channel below mono_below_hz!)
        if p.mono_below_hz > 25.0 {
            let mid = 0.5 * (l + r);
            let side = 0.5 * (l - r);
            let g = (1.0 - (-TAU * p.mono_below_hz / sr).exp()).clamp(0.001, 0.5);
            self.mono_side_lp = flush_denormal(self.mono_side_lp + g * (side - self.mono_side_lp));
            let side_hp = side - self.mono_side_lp;
            l = mid + side_hp;
            r = mid - side_hp;
        }

        (l, r)
    }
}

#[inline(always)]
fn apply_distortion(x: f32, kind: DistType, drive: f32) -> f32 {
    let gain = 1.0 + drive * 14.0;
    match kind {
        DistType::Tube => {
            let g = x * (1.0 + drive * 8.0) + 0.15 * drive;
            (g.tanh() - (0.15 * drive).tanh()) / (1.0 + drive * 1.4)
        }
        DistType::SoftClip => (x * gain).tanh() / (1.0 + drive * 1.2),
        DistType::HardClip => (x * gain).clamp(-1.0, 1.0) * 0.85,
        DistType::Diode => {
            let g = x * (1.0 + drive * 10.0);
            let shaped = if g >= 0.0 {
                (g * 1.2).tanh()
            } else {
                (g * 0.55).tanh() * 0.85
            };
            shaped / (1.0 + drive * 1.1)
        }
        DistType::Wavefold => (x * (1.0 + drive * 6.0) * (PI * 0.5)).sin() * 0.85,
        DistType::Bitcrush => {
            let levels = (32.0 - drive * 28.0).clamp(2.5, 32.0);
            ((x * levels).round() / levels).clamp(-1.0, 1.0)
        }
    }
}

#[inline(always)]
fn read_delay(buf: &[f32], write_idx: usize, delay_samples: f32) -> f32 {
    let len = buf.len();
    let pos = (write_idx as f32 - delay_samples).rem_euclid(len as f32);
    let i0 = pos as usize % len;
    let i1 = (i0 + 1) % len;
    let frac = pos - pos.floor();
    buf[i0] + (buf[i1] - buf[i0]) * frac
}

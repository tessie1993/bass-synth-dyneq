//! Serum 2-inspired Dual Filter Engine (Filter 1 & Filter 2):
//! MG Ladder 12/24 dB, Zero-Delay-Feedback SVF (LP/HP/BP/Notch/Peak),
//! Comb +/-, Phaser 4-pole, and Vowel Formant filter with Drive, Fat, Mix & Keytrack.

use crate::math::{flush_denormal, semitones_to_ratio};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum SynthFilterType {
    MgLow12 = 0,
    MgLow24 = 1,
    SvfLp12 = 2,
    SvfLp24 = 3,
    SvfHp12 = 4,
    SvfBp12 = 5,
    SvfNotch = 6,
    SvfPeak = 7,
    CombPlus = 8,
    CombMinus = 9,
    Phaser = 10,
    Formant = 11,
    SvfHp24 = 12,
    SvfBp24 = 13,
    Acid18 = 14,
    Morph12 = 15,
    RingMod = 16,
    SampHold = 17,
    Resonator = 18,
    Scream = 19,
    MgLow6 = 20,
    MgLow18 = 21,
    SvfLp6 = 22,
    SvfLp18 = 23,
    SvfHp6 = 24,
    SvfHp18 = 25,
    SvfNotch24 = 26,
    SvfPeak24 = 27,
}

impl SynthFilterType {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::MgLow24,
            2 => Self::SvfLp12,
            3 => Self::SvfLp24,
            4 => Self::SvfHp12,
            5 => Self::SvfBp12,
            6 => Self::SvfNotch,
            7 => Self::SvfPeak,
            8 => Self::CombPlus,
            9 => Self::CombMinus,
            10 => Self::Phaser,
            11 => Self::Formant,
            12 => Self::SvfHp24,
            13 => Self::SvfBp24,
            14 => Self::Acid18,
            15 => Self::Morph12,
            16 => Self::RingMod,
            17 => Self::SampHold,
            18 => Self::Resonator,
            19 => Self::Scream,
            20 => Self::MgLow6,
            21 => Self::MgLow18,
            22 => Self::SvfLp6,
            23 => Self::SvfLp18,
            24 => Self::SvfHp6,
            25 => Self::SvfHp18,
            26 => Self::SvfNotch24,
            27 => Self::SvfPeak24,
            _ => Self::MgLow12,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SynthFilterParams {
    pub enabled: bool,
    pub kind: SynthFilterType,
    pub cutoff_hz: f32, // 20..20000
    pub resonance: f32, // 0..1
    pub drive: f32,     // 0..1
    pub fat: f32,       // 0..1 (warm low-end saturation / resonance body)
    pub mix: f32,       // 0..1
    pub keytrack: f32,  // 0..1
}

impl Default for SynthFilterParams {
    fn default() -> Self {
        Self {
            enabled: true,
            kind: SynthFilterType::MgLow24,
            cutoff_hz: 1400.0,
            resonance: 0.25,
            drive: 0.15,
            fat: 0.2,
            mix: 1.0,
            keytrack: 0.25,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct SvfCore {
    ic1eq: f32,
    ic2eq: f32,
}

impl SvfCore {
    #[inline(always)]
    fn tick(&mut self, v0: f32, g: f32, k: f32) -> (f32, f32, f32) {
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;
        let v3 = v0 - self.ic2eq;
        let v1 = a1 * self.ic1eq + a2 * v3;
        let v2 = self.ic2eq + a2 * self.ic1eq + a3 * v3;
        self.ic1eq = flush_denormal(2.0 * v1 - self.ic1eq);
        self.ic2eq = flush_denormal(2.0 * v2 - self.ic2eq);
        let hp = v0 - k * v1 - v2;
        (v2, v1, hp) // (lp, bp, hp)
    }

    /// One-pole low-pass on the first integrator; the high-pass is `v0 - lp`.
    #[inline(always)]
    fn tick_one_pole(&mut self, v0: f32, g: f32) -> f32 {
        let v = (v0 - self.ic1eq) * (g / (1.0 + g));
        let lp = v + self.ic1eq;
        self.ic1eq = flush_denormal(lp + v);
        lp
    }

    fn reset(&mut self) {
        self.ic1eq = 0.0;
        self.ic2eq = 0.0;
    }
}

const COMB_BUF_LEN: usize = 4096;

#[derive(Clone)]
pub struct StereoSynthFilter {
    // 4-pole ladder state (L, R)
    lad_l: [f32; 4],
    lad_r: [f32; 4],
    // Dual cascaded SVF cores (L, R)
    svf1_l: SvfCore,
    svf1_r: SvfCore,
    svf2_l: SvfCore,
    svf2_r: SvfCore,
    // Formant 3rd resonator
    svf3_l: SvfCore,
    svf3_r: SvfCore,
    // Comb delay line
    comb_l: Vec<f32>,
    comb_r: Vec<f32>,
    comb_idx: usize,
    // Phaser allpass states & stage-3 unity-gain outputs
    ap_l: [f32; 4],
    ap_r: [f32; 4],
    ap_out_l: f32,
    ap_out_r: f32,
    ring_phase: f32,
    sh_count: f32,
    sh_l: f32,
    sh_r: f32,
}

impl StereoSynthFilter {
    pub fn new() -> Self {
        Self {
            lad_l: [0.0; 4],
            lad_r: [0.0; 4],
            svf1_l: SvfCore::default(),
            svf1_r: SvfCore::default(),
            svf2_l: SvfCore::default(),
            svf2_r: SvfCore::default(),
            svf3_l: SvfCore::default(),
            svf3_r: SvfCore::default(),
            comb_l: vec![0.0; COMB_BUF_LEN],
            comb_r: vec![0.0; COMB_BUF_LEN],
            comb_idx: 0,
            ap_l: [0.0; 4],
            ap_r: [0.0; 4],
            ap_out_l: 0.0,
            ap_out_r: 0.0,
            ring_phase: 0.0,
            sh_count: 0.0,
            sh_l: 0.0,
            sh_r: 0.0,
        }
    }

    pub fn reset(&mut self) {
        self.lad_l = [0.0; 4];
        self.lad_r = [0.0; 4];
        self.svf1_l.reset();
        self.svf1_r.reset();
        self.svf2_l.reset();
        self.svf2_r.reset();
        self.svf3_l.reset();
        self.svf3_r.reset();
        self.comb_l.fill(0.0);
        self.comb_r.fill(0.0);
        self.ap_l = [0.0; 4];
        self.ap_r = [0.0; 4];
        self.ap_out_l = 0.0;
        self.ap_out_r = 0.0;
        self.ring_phase = 0.0;
        self.sh_count = 0.0;
        self.sh_l = 0.0;
        self.sh_r = 0.0;
    }

    #[allow(clippy::too_many_arguments)]
    pub fn process_sample(
        &mut self,
        in_l: f32,
        in_r: f32,
        params: &SynthFilterParams,
        cutoff_mod_oct: f32,
        res_mod: f32,
        note_midi: f32,
        sample_rate: f32,
    ) -> (f32, f32) {
        if !params.enabled || params.mix <= 1e-5 {
            return (in_l, in_r);
        }

        let kt_st = (note_midi - 48.0) * params.keytrack;
        let cutoff = (params.cutoff_hz
            * semitones_to_ratio(kt_st + cutoff_mod_oct * 12.0))
        .clamp(22.0, sample_rate * 0.44);
        let res = (params.resonance + res_mod).clamp(0.0, 0.98);
        let pre_drive = 1.0 + params.drive * 4.5 + params.fat * 1.4;

        let x_l = (in_l * pre_drive).tanh();
        let x_r = (in_r * pre_drive).tanh();

        let (wet_l, wet_r) = match params.kind {
            SynthFilterType::MgLow6 | SynthFilterType::MgLow12 | SynthFilterType::MgLow18 | SynthFilterType::MgLow24 => {
                let g = (PI * cutoff / sample_rate).tan().clamp(1e-4, 4.0);
                let g_coeff = g / (1.0 + g);
                let k = res * 3.85;
                let fat_comp = 1.0 + params.fat * res * 1.1; // Bass-preserving resonance comp
                let tap = match params.kind {
                    SynthFilterType::MgLow6 => 0,
                    SynthFilterType::MgLow12 => 1,
                    SynthFilterType::MgLow18 => 2,
                    _ => 3,
                };
                let out_l = Self::ladder_tick(&mut self.lad_l, x_l * fat_comp, g_coeff, k, tap);
                let out_r = Self::ladder_tick(&mut self.lad_r, x_r * fat_comp, g_coeff, k, tap);
                (out_l, out_r)
            }
            SynthFilterType::SvfLp6 | SynthFilterType::SvfHp6 => {
                let g = (PI * cutoff / sample_rate).tan().clamp(1e-4, 8.0);
                let lp_l = self.svf1_l.tick_one_pole(x_l, g);
                let lp_r = self.svf1_r.tick_one_pole(x_r, g);
                if params.kind == SynthFilterType::SvfLp6 { (lp_l, lp_r) } else { (x_l - lp_l, x_r - lp_r) }
            }
            SynthFilterType::SvfLp18 => {
                let g = (PI * cutoff / sample_rate).tan().clamp(1e-4, 8.0);
                let k = (2.0 - 1.92 * res).max(0.06);
                let (lp_l, _, _) = self.svf1_l.tick(x_l, g, k);
                let (lp_r, _, _) = self.svf1_r.tick(x_r, g, k);
                (self.svf2_l.tick_one_pole(lp_l, g), self.svf2_r.tick_one_pole(lp_r, g))
            }
            SynthFilterType::SvfHp18 => {
                let g = (PI * cutoff / sample_rate).tan().clamp(1e-4, 8.0);
                let k = (2.0 - 1.92 * res).max(0.06);
                let (_, _, hp_l) = self.svf1_l.tick(x_l, g, k);
                let (_, _, hp_r) = self.svf1_r.tick(x_r, g, k);
                (hp_l - self.svf2_l.tick_one_pole(hp_l, g), hp_r - self.svf2_r.tick_one_pole(hp_r, g))
            }
            SynthFilterType::SvfNotch24 => {
                let g = (PI * cutoff / sample_rate).tan().clamp(1e-4, 8.0);
                let k = (2.0 - 1.85 * res).max(0.12);
                let (lp_l, _, hp_l) = self.svf1_l.tick(x_l, g, k);
                let (lp_r, _, hp_r) = self.svf1_r.tick(x_r, g, k);
                let (lp2_l, _, hp2_l) = self.svf2_l.tick(lp_l + hp_l, g, k);
                let (lp2_r, _, hp2_r) = self.svf2_r.tick(lp_r + hp_r, g, k);
                (lp2_l + hp2_l, lp2_r + hp2_r)
            }
            SynthFilterType::SvfPeak24 => {
                let g = (PI * cutoff / sample_rate).tan().clamp(1e-4, 8.0);
                let k = (2.0 - 1.85 * res).max(0.12);
                let boost = 1.5 + res * 3.0;
                let (lp_l, bp_l, hp_l) = self.svf1_l.tick(x_l, g, k);
                let (lp_r, bp_r, hp_r) = self.svf1_r.tick(x_r, g, k);
                let (lp2_l, bp2_l, hp2_l) = self.svf2_l.tick(lp_l + hp_l + bp_l * boost, g, k);
                let (lp2_r, bp2_r, hp2_r) = self.svf2_r.tick(lp_r + hp_r + bp_r * boost, g, k);
                (lp2_l + hp2_l + bp2_l * boost, lp2_r + hp2_r + bp2_r * boost)
            }
            SynthFilterType::SvfLp12 => {
                let g = (PI * cutoff / sample_rate).tan().clamp(1e-4, 8.0);
                let k = (2.0 - 1.92 * res).max(0.06);
                let (lp_l, _, _) = self.svf1_l.tick(x_l, g, k);
                let (lp_r, _, _) = self.svf1_r.tick(x_r, g, k);
                (lp_l, lp_r)
            }
            SynthFilterType::SvfLp24 => {
                let g = (PI * cutoff / sample_rate).tan().clamp(1e-4, 8.0);
                let k = (1.85 - 1.72 * res).max(0.1);
                let (lp1_l, _, _) = self.svf1_l.tick(x_l, g, k);
                let (lp2_l, _, _) = self.svf2_l.tick(lp1_l, g, k);
                let (lp1_r, _, _) = self.svf1_r.tick(x_r, g, k);
                let (lp2_r, _, _) = self.svf2_r.tick(lp1_r, g, k);
                (lp2_l, lp2_r)
            }
            SynthFilterType::SvfHp12 => {
                let g = (PI * cutoff / sample_rate).tan().clamp(1e-4, 8.0);
                let k = (2.0 - 1.92 * res).max(0.06);
                let (_, _, hp_l) = self.svf1_l.tick(x_l, g, k);
                let (_, _, hp_r) = self.svf1_r.tick(x_r, g, k);
                (hp_l, hp_r)
            }
            SynthFilterType::SvfHp24 => {
                let g = (PI * cutoff / sample_rate).tan().clamp(1e-4, 8.0);
                let k = (1.85 - 1.72 * res).max(0.1);
                let (_, _, h1_l) = self.svf1_l.tick(x_l, g, k);
                let (_, _, h2_l) = self.svf2_l.tick(h1_l, g, k);
                let (_, _, h1_r) = self.svf1_r.tick(x_r, g, k);
                let (_, _, h2_r) = self.svf2_r.tick(h1_r, g, k);
                (h2_l, h2_r)
            }
            SynthFilterType::SvfBp24 => {
                let g = (PI * cutoff / sample_rate).tan().clamp(1e-4, 8.0);
                let k = (1.9 - 1.7 * res).max(0.14);
                let (_, b1_l, _) = self.svf1_l.tick(x_l, g, k);
                let (_, b2_l, _) = self.svf2_l.tick(b1_l * k, g, k);
                let (_, b1_r, _) = self.svf1_r.tick(x_r, g, k);
                let (_, b2_r, _) = self.svf2_r.tick(b1_r * k, g, k);
                let mk = 1.0 + res * 1.5;
                (b2_l * mk, b2_r * mk)
            }
            SynthFilterType::Acid18 => {
                let g = (PI * cutoff / sample_rate).tan().clamp(1e-4, 4.0);
                let g_coeff = g / (1.0 + g);
                let k = res * 5.2;
                let comp = 1.0 + res * 1.6;
                let out_l = Self::acid_tick(&mut self.lad_l, x_l * comp, g_coeff, k);
                let out_r = Self::acid_tick(&mut self.lad_r, x_r * comp, g_coeff, k);
                (out_l, out_r)
            }
            SynthFilterType::Morph12 => {
                let g = (PI * cutoff / sample_rate).tan().clamp(1e-4, 8.0);
                let k = (2.0 - 1.9 * res).max(0.08);
                let (lp_l, bp_l, hp_l) = self.svf1_l.tick(x_l, g, k);
                let (lp_r, bp_r, hp_r) = self.svf1_r.tick(x_r, g, k);
                let m = params.fat.clamp(0.0, 1.0) * 2.0;
                let (a, b, c) = if m < 1.0 { (1.0 - m, m, 0.0) } else { (0.0, 2.0 - m, m - 1.0) };
                (a * lp_l + b * bp_l * k.max(0.6) + c * hp_l, a * lp_r + b * bp_r * k.max(0.6) + c * hp_r)
            }
            SynthFilterType::RingMod => {
                self.ring_phase = (self.ring_phase + cutoff / sample_rate).fract();
                let car = (TAU * self.ring_phase).sin();
                let g = (PI * (cutoff * 4.0).min(sample_rate * 0.44) / sample_rate).tan().clamp(1e-4, 8.0);
                let (lp_l, _, _) = self.svf1_l.tick(x_l * car, g, 1.2);
                let (lp_r, _, _) = self.svf1_r.tick(x_r * car, g, 1.2);
                let dry = 1.0 - res;
                (lp_l * (0.4 + res) + x_l * dry * 0.6, lp_r * (0.4 + res) + x_r * dry * 0.6)
            }
            SynthFilterType::SampHold => {
                self.sh_count += (cutoff * 2.0 / sample_rate).min(1.0);
                if self.sh_count >= 1.0 {
                    self.sh_count -= 1.0;
                    self.sh_l = x_l;
                    self.sh_r = x_r;
                }
                let bits = 1.0 + (1.0 - res) * 63.0;
                ((self.sh_l * bits).round() / bits, (self.sh_r * bits).round() / bits)
            }
            SynthFilterType::Resonator => {
                let k = (0.3 - 0.27 * res).max(0.02);
                let top = sample_rate * 0.44;
                let g1 = (PI * cutoff / sample_rate).tan().clamp(1e-4, 8.0);
                let g2 = (PI * (cutoff * 2.0).min(top) / sample_rate).tan().clamp(1e-4, 8.0);
                let g3 = (PI * (cutoff * 3.0).min(top) / sample_rate).tan().clamp(1e-4, 8.0);
                let (_, b1l, _) = self.svf1_l.tick(x_l, g1, k);
                let (_, b2l, _) = self.svf2_l.tick(x_l, g2, k);
                let (_, b3l, _) = self.svf3_l.tick(x_l, g3, k);
                let (_, b1r, _) = self.svf1_r.tick(x_r, g1, k);
                let (_, b2r, _) = self.svf2_r.tick(x_r, g2, k);
                let (_, b3r, _) = self.svf3_r.tick(x_r, g3, k);
                let n = 0.35 + k;
                (
                    ((b1l + 0.6 * b2l + 0.4 * b3l) * n + x_l * 0.25).tanh(),
                    ((b1r + 0.6 * b2r + 0.4 * b3r) * n + x_r * 0.25).tanh(),
                )
            }
            SynthFilterType::Scream => {
                let g = (PI * cutoff / sample_rate).tan().clamp(1e-4, 8.0);
                let k = (1.7 - 1.62 * res).max(0.08);
                let push = 1.5 + res * 3.0;
                let (lp1_l, bp1_l, _) = self.svf1_l.tick(x_l, g, k);
                let (lp2_l, _, _) = self.svf2_l.tick((lp1_l * push + bp1_l * res).tanh(), g, k);
                let (lp1_r, bp1_r, _) = self.svf1_r.tick(x_r, g, k);
                let (lp2_r, _, _) = self.svf2_r.tick((lp1_r * push + bp1_r * res).tanh(), g, k);
                (lp2_l.tanh(), lp2_r.tanh())
            }
            SynthFilterType::SvfBp12 => {
                let g = (PI * cutoff / sample_rate).tan().clamp(1e-4, 8.0);
                let k = (2.0 - 1.92 * res).max(0.06);
                let (_, bp_l, _) = self.svf1_l.tick(x_l, g, k);
                let (_, bp_r, _) = self.svf1_r.tick(x_r, g, k);
                (bp_l * (1.0 + res), bp_r * (1.0 + res))
            }
            SynthFilterType::SvfNotch => {
                let g = (PI * cutoff / sample_rate).tan().clamp(1e-4, 8.0);
                let k = (2.0 - 1.85 * res).max(0.12);
                let (lp_l, _, hp_l) = self.svf1_l.tick(x_l, g, k);
                let (lp_r, _, hp_r) = self.svf1_r.tick(x_r, g, k);
                (lp_l + hp_l, lp_r + hp_r)
            }
            SynthFilterType::SvfPeak => {
                let g = (PI * cutoff / sample_rate).tan().clamp(1e-4, 8.0);
                let k = (2.0 - 1.85 * res).max(0.12);
                let (lp_l, bp_l, hp_l) = self.svf1_l.tick(x_l, g, k);
                let (lp_r, bp_r, hp_r) = self.svf1_r.tick(x_r, g, k);
                (lp_l + hp_l + bp_l * (1.5 + res * 3.0), lp_r + hp_r + bp_r * (1.5 + res * 3.0))
            }
            SynthFilterType::CombPlus | SynthFilterType::CombMinus => {
                let sign = if params.kind == SynthFilterType::CombPlus { 1.0 } else { -1.0 };
                let delay_samples = (sample_rate / cutoff.clamp(35.0, 4000.0))
                    .clamp(2.0, (COMB_BUF_LEN - 2) as f32);
                let read_pos = (self.comb_idx as f32 - delay_samples).rem_euclid(COMB_BUF_LEN as f32);
                let i0 = read_pos as usize;
                let i1 = (i0 + 1) % COMB_BUF_LEN;
                let frac = read_pos - read_pos.floor();
                let dl = self.comb_l[i0] + (self.comb_l[i1] - self.comb_l[i0]) * frac;
                let dr = self.comb_r[i0] + (self.comb_r[i1] - self.comb_r[i0]) * frac;
                let fb = 0.25 + res * 0.68;
                let yl = (x_l + sign * fb * dl).tanh();
                let yr = (x_r + sign * fb * dr).tanh();
                self.comb_l[self.comb_idx] = flush_denormal(yl);
                self.comb_r[self.comb_idx] = flush_denormal(yr);
                self.comb_idx = (self.comb_idx + 1) % COMB_BUF_LEN;
                (yl, yr)
            }
            SynthFilterType::Phaser => {
                let a = ((PI * cutoff / sample_rate).tan() - 1.0)
                    / ((PI * cutoff / sample_rate).tan() + 1.0);
                let fb = res * 0.72;
                let mut yl = (x_l + fb * self.ap_out_l).tanh();
                let mut yr = (x_r + fb * self.ap_out_r).tanh();
                for s in 0..4 {
                    let next_l = a * yl + self.ap_l[s];
                    self.ap_l[s] = flush_denormal(yl - a * next_l);
                    yl = next_l;
                    let next_r = a * yr + self.ap_r[s];
                    self.ap_r[s] = flush_denormal(yr - a * next_r);
                    yr = next_r;
                }
                self.ap_out_l = flush_denormal(yl);
                self.ap_out_r = flush_denormal(yr);
                ((0.5 * (x_l + yl)).tanh(), (0.5 * (x_r + yr)).tanh())
            }
            SynthFilterType::Formant => {
                // Smooth morph across 5 vowel formants (A -> E -> I -> O -> U) driven by cutoff
                let morph = ((cutoff.log2() - 5.5) / 8.0).clamp(0.0, 1.0) * 4.0;
                const VOWELS: [[f32; 3]; 5] = [
                    [730.0, 1090.0, 2440.0], // A
                    [530.0, 1840.0, 2480.0], // E
                    [270.0, 2290.0, 3010.0], // I
                    [570.0, 840.0, 2410.0],  // O
                    [300.0, 870.0, 2240.0],  // U
                ];
                let idx = (morph as usize).min(3);
                let frac = morph - idx as f32;
                let f1 = VOWELS[idx][0] + (VOWELS[idx + 1][0] - VOWELS[idx][0]) * frac;
                let f2 = VOWELS[idx][1] + (VOWELS[idx + 1][1] - VOWELS[idx][1]) * frac;
                let f3 = VOWELS[idx][2] + (VOWELS[idx + 1][2] - VOWELS[idx][2]) * frac;
                let k = (0.35 - 0.25 * res).max(0.08);
                let g1 = (PI * f1 / sample_rate).tan().clamp(1e-4, 4.0);
                let g2 = (PI * f2 / sample_rate).tan().clamp(1e-4, 4.0);
                let g3 = (PI * f3 / sample_rate).tan().clamp(1e-4, 4.0);
                let (_, b1l, _) = self.svf1_l.tick(x_l, g1, k);
                let (_, b2l, _) = self.svf2_l.tick(x_l, g2, k * 1.1);
                let (_, b3l, _) = self.svf3_l.tick(x_l, g3, k * 1.4);
                let (_, b1r, _) = self.svf1_r.tick(x_r, g1, k);
                let (_, b2r, _) = self.svf2_r.tick(x_r, g2, k * 1.1);
                let (_, b3r, _) = self.svf3_r.tick(x_r, g3, k * 1.4);
                (
                    ((b1l + 0.85 * b2l + 0.45 * b3l) * 0.9).tanh(),
                    ((b1r + 0.85 * b2r + 0.45 * b3r) * 0.9).tanh(),
                )
            }
        };

        // Drive compensation + dry/wet mix
        let comp = 1.0 / (1.0 + params.drive * 0.75 + params.fat * 0.25);
        let m = params.mix;
        (
            in_l * (1.0 - m) + wet_l * comp * m,
            in_r * (1.0 - m) + wet_r * comp * m,
        )
    }

    #[inline(always)]
    fn acid_tick(st: &mut [f32; 4], x: f32, g: f32, k: f32) -> f32 {
        let u = (x - k * st[2].clamp(-1.5, 1.5)).tanh();
        for stage in 0..3 {
            let inp = if stage == 0 { u } else { st[stage - 1].tanh() };
            st[stage] = flush_denormal(st[stage] + (inp - st[stage]) * g);
        }
        st[2]
    }

    #[inline(always)]
    fn ladder_tick(st: &mut [f32; 4], x: f32, g: f32, k: f32, tap: usize) -> f32 {
        let u = (x - k * st[3]).tanh();
        for stage in 0..4 {
            let inp = if stage == 0 { u } else { st[stage - 1] };
            let v = (inp - st[stage]) * g;
            st[stage] = flush_denormal(st[stage] + v);
        }
        st[tap]
    }
}

impl Default for StereoSynthFilter {
    fn default() -> Self {
        Self::new()
    }
}

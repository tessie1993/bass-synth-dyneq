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

pub const FX_MODULES: usize = 11;
pub const FX_EXT_LEN: usize = 45;

pub const M_DIST: u8 = 0;
pub const M_HYPER: u8 = 1;
pub const M_OTT: u8 = 2;
pub const M_DELAY: u8 = 3;
pub const M_CHORUS: u8 = 4;
pub const M_FLANGER: u8 = 5;
pub const M_PHASER: u8 = 6;
pub const M_REVERB: u8 = 7;
pub const M_COMP: u8 = 8;
pub const M_EQ: u8 = 9;
pub const M_SHIFT: u8 = 10;

pub const DEFAULT_FX_ORDER: [u8; FX_MODULES] = [
    M_EQ, M_COMP, M_DIST, M_CHORUS, M_FLANGER, M_PHASER, M_HYPER, M_OTT, M_SHIFT, M_DELAY, M_REVERB,
];

/// Extended FX params (ids 1440 + index): (min, max, default, modulatable).
pub const FX_EXT: [(f32, f32, f32, bool); FX_EXT_LEN] = [
    // Chorus: on, rate Hz, depth, mix
    (0.0, 1.0, 0.0, false), (0.05, 8.0, 0.8, true), (0.0, 1.0, 0.4, true), (0.0, 1.0, 0.4, true), (0.0, 1.0, 0.0, false),
    // Flanger: on, rate Hz, depth, feedback, mix
    (0.0, 1.0, 0.0, false), (0.02, 5.0, 0.25, true), (0.0, 1.0, 0.6, true), (-0.95, 0.95, 0.5, true), (0.0, 1.0, 0.5, true),
    // Phaser: on, rate Hz, depth, feedback, mix
    (0.0, 1.0, 0.0, false), (0.02, 8.0, 0.4, true), (0.0, 1.0, 0.7, true), (0.0, 0.95, 0.5, true), (0.0, 1.0, 0.5, true),
    // Reverb: on, size, damp, width, mix
    (0.0, 1.0, 0.0, false), (0.0, 1.0, 0.5, true), (0.0, 1.0, 0.4, true), (0.0, 1.0, 1.0, true), (0.0, 1.0, 0.2, true),
    // Compressor: on, threshold dB, ratio, attack ms, release ms, makeup dB, then 4 unused
    (0.0, 1.0, 0.0, false), (-60.0, 0.0, -18.0, true), (1.0, 20.0, 4.0, false), (0.1, 200.0, 10.0, false), (5.0, 1000.0, 120.0, false),
    (0.0, 24.0, 0.0, true), (0.0, 1.0, 0.0, false), (0.0, 1.0, 0.0, false), (0.0, 1.0, 0.0, false), (0.0, 1.0, 0.0, false),
    // EQ: on, low gain dB, low Hz, mid gain dB, mid Hz, mid Q, high gain dB, high Hz, then 2 unused
    (0.0, 1.0, 0.0, false), (-18.0, 18.0, 0.0, false), (30.0, 600.0, 120.0, false), (-18.0, 18.0, 0.0, false), (100.0, 8000.0, 800.0, false),
    (0.3, 8.0, 1.0, false), (-18.0, 18.0, 0.0, false), (1000.0, 16000.0, 5000.0, false), (0.0, 1.0, 0.0, false), (0.0, 1.0, 0.0, false),
    // Frequency shifter: on, shift Hz, feedback, mix, unused
    (0.0, 1.0, 0.0, false), (-1000.0, 1000.0, 20.0, true), (0.0, 0.9, 0.0, true), (0.0, 1.0, 0.5, true), (0.0, 1.0, 0.0, false),
];

pub const X_CHO: usize = 0;
pub const X_FLA: usize = 5;
pub const X_PHA: usize = 10;
pub const X_REV: usize = 15;
pub const X_CMP: usize = 20;
pub const X_EQ: usize = 30;
pub const X_SHF: usize = 40;

#[derive(Clone, Copy, Debug)]
pub struct FxParams {
    // Distortion
    pub dist_enabled: bool,
    pub dist_type: DistType,
    pub dist_drive: f32, // 0..1
    pub dist_mix: f32,   // 0..1
    /// Keep sub below this Hz clean while distorting mids/highs (20 = full-band)
    pub dist_split_hz: f32,

    // Hyper / Dimension
    pub hyper_enabled: bool,
    pub hyper_mix: f32,
    pub hyper_detune: f32,
    pub dim_size: f32,
    pub dim_mix: f32,

    // OTT Multiband Comp
    pub ott_enabled: bool,
    pub ott_depth: f32,
    pub ott_time: f32,

    // Stereo Delay
    pub delay_enabled: bool,
    pub delay_time_ms: f32, // 20..900
    pub delay_feedback: f32, // 0..0.85
    pub delay_mix: f32,

    // Bass Mono Utility
    pub mono_below_hz: f32, // 20..300 (<=25 disables)

    /// Chorus, flanger, phaser, reverb, compressor, EQ and frequency shifter, see `FX_EXT`.
    pub ext: [f32; FX_EXT_LEN],
    /// Processing order as module ids. A module missing from the list is skipped.
    pub order: [u8; FX_MODULES],
    /// Per-module band splitter: 0 all, 1 highs only, 2 lows only, 3 mid only, 4 side only.
    pub split: [u8; FX_MODULES],
    pub split_hz: f32, // 40..2000
}

impl Default for FxParams {
    fn default() -> Self {
        let mut ext = [0.0; FX_EXT_LEN];
        for (e, d) in ext.iter_mut().zip(FX_EXT.iter()) {
            *e = d.2;
        }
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
            ext,
            order: DEFAULT_FX_ORDER,
            split: [0; FX_MODULES],
            split_hz: 200.0,
        }
    }
}

impl FxParams {
    pub fn set_ext(&mut self, idx: usize, v: f32) {
        let (min, max, _, _) = FX_EXT[idx];
        self.ext[idx] = v.clamp(min, max);
    }

    fn module_enabled(&self, m: u8) -> bool {
        match m {
            M_DIST => self.dist_enabled && self.dist_mix > 1e-4,
            M_HYPER => self.hyper_enabled && (self.hyper_mix > 1e-4 || self.dim_mix > 1e-4),
            M_OTT => self.ott_enabled && self.ott_depth > 1e-4,
            M_DELAY => self.delay_enabled && self.delay_mix > 1e-4,
            M_CHORUS => self.ext[X_CHO] >= 0.5,
            M_FLANGER => self.ext[X_FLA] >= 0.5,
            M_PHASER => self.ext[X_PHA] >= 0.5,
            M_REVERB => self.ext[X_REV] >= 0.5,
            M_COMP => self.ext[X_CMP] >= 0.5,
            M_EQ => self.ext[X_EQ] >= 0.5,
            M_SHIFT => self.ext[X_SHF] >= 0.5,
            _ => false,
        }
    }
}

const CHORUS_LEN: usize = 4096;
const DELAY_LEN: usize = 65536;
const MOD_DELAY_LEN: usize = 4096;
const COMB_TUNING: [usize; 6] = [1116, 1188, 1277, 1356, 1422, 1491];
const AP_TUNING: [usize; 3] = [556, 441, 341];
const REV_STEREO_SPREAD: usize = 23;

/// Hilbert pair coefficients (two 4-section allpass chains, ~90 degrees apart).
const HILBERT_A: [f32; 4] = [0.479_400_86, 0.876_218_5, 0.976_597_9, 0.997_499_26];
const HILBERT_B: [f32; 4] = [0.161_758_5, 0.733_028_9, 0.945_349_7, 0.990_599_1];

#[derive(Clone, Copy, Default)]
struct Ap2 {
    x1: f32,
    x2: f32,
    y1: f32,
    y2: f32,
}

impl Ap2 {
    #[inline(always)]
    fn tick(&mut self, x: f32, c: f32) -> f32 {
        let y = flush_denormal(c * (x + self.y2) - self.x2);
        self.x2 = self.x1;
        self.x1 = x;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
}

#[derive(Clone, Copy, Default)]
struct Hilbert {
    a: [Ap2; 4],
    b: [Ap2; 4],
    a_delay: f32,
}

impl Hilbert {
    #[inline(always)]
    fn tick(&mut self, x: f32) -> (f32, f32) {
        let mut ya = x;
        let mut yb = x;
        for i in 0..4 {
            ya = self.a[i].tick(ya, HILBERT_A[i]);
            yb = self.b[i].tick(yb, HILBERT_B[i]);
        }
        let i_out = self.a_delay;
        self.a_delay = ya;
        (i_out, yb)
    }
}

#[derive(Clone, Copy, Default)]
struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z: [[f32; 2]; 2],
}

impl Biquad {
    #[inline(always)]
    fn tick(&mut self, x: f32, ch: usize) -> f32 {
        let y = self.b0 * x + self.z[ch][0];
        self.z[ch][0] = flush_denormal(self.b1 * x - self.a1 * y + self.z[ch][1]);
        self.z[ch][1] = flush_denormal(self.b2 * x - self.a2 * y);
        y
    }

    /// RBJ cookbook: kind 0 low shelf, 1 peak, 2 high shelf.
    fn design(&mut self, kind: u8, freq: f32, q: f32, gain_db: f32, sr: f32) {
        let a = 10.0_f32.powf(gain_db / 40.0);
        let w = TAU * (freq / sr).clamp(0.0005, 0.45);
        let (sn, cs) = w.sin_cos();
        let alpha = sn / (2.0 * q.max(0.1));
        let (b0, b1, b2, a0, a1, a2) = match kind {
            1 => (1.0 + alpha * a, -2.0 * cs, 1.0 - alpha * a, 1.0 + alpha / a, -2.0 * cs, 1.0 - alpha / a),
            0 => {
                let k = 2.0 * a.sqrt() * alpha;
                (
                    a * ((a + 1.0) - (a - 1.0) * cs + k),
                    2.0 * a * ((a - 1.0) - (a + 1.0) * cs),
                    a * ((a + 1.0) - (a - 1.0) * cs - k),
                    (a + 1.0) + (a - 1.0) * cs + k,
                    -2.0 * ((a - 1.0) + (a + 1.0) * cs),
                    (a + 1.0) + (a - 1.0) * cs - k,
                )
            }
            _ => {
                let k = 2.0 * a.sqrt() * alpha;
                (
                    a * ((a + 1.0) + (a - 1.0) * cs + k),
                    -2.0 * a * ((a - 1.0) + (a + 1.0) * cs),
                    a * ((a + 1.0) + (a - 1.0) * cs - k),
                    (a + 1.0) - (a - 1.0) * cs + k,
                    2.0 * ((a - 1.0) - (a + 1.0) * cs),
                    (a + 1.0) - (a - 1.0) * cs - k,
                )
            }
        };
        let inv = 1.0 / a0;
        self.b0 = b0 * inv;
        self.b1 = b1 * inv;
        self.b2 = b2 * inv;
        self.a1 = a1 * inv;
        self.a2 = a2 * inv;
    }
}

struct Comb {
    buf: Vec<f32>,
    idx: usize,
    store: f32,
}

impl Comb {
    fn new(len: usize) -> Self {
        Self { buf: vec![0.0; len.max(8)], idx: 0, store: 0.0 }
    }

    #[inline(always)]
    fn tick(&mut self, x: f32, feedback: f32, damp: f32) -> f32 {
        let out = self.buf[self.idx];
        self.store = flush_denormal(out * (1.0 - damp) + self.store * damp);
        self.buf[self.idx] = x + self.store * feedback;
        self.idx = (self.idx + 1) % self.buf.len();
        out
    }
}

struct RevAp {
    buf: Vec<f32>,
    idx: usize,
}

impl RevAp {
    fn new(len: usize) -> Self {
        Self { buf: vec![0.0; len.max(8)], idx: 0 }
    }

    #[inline(always)]
    fn tick(&mut self, x: f32) -> f32 {
        let b = self.buf[self.idx];
        self.buf[self.idx] = flush_denormal(x + b * 0.5);
        self.idx = (self.idx + 1) % self.buf.len();
        b - x
    }
}

pub struct FxRack {
    sample_rate: f32,
    split_lp_l: f32,
    split_lp_r: f32,
    chorus_l: Vec<f32>,
    chorus_r: Vec<f32>,
    chorus_idx: usize,
    chorus_phase: f32,
    ott_lo_l: f32,
    ott_lo_r: f32,
    ott_hi_l: f32,
    ott_hi_r: f32,
    ott_env: [f32; 3],
    del_l: Vec<f32>,
    del_r: Vec<f32>,
    del_idx: usize,
    del_damp_l: f32,
    del_damp_r: f32,
    mono_side_lp: f32,

    band_lp: [[f32; 2]; FX_MODULES],
    cho_buf: [Vec<f32>; 2],
    cho_idx: usize,
    cho_phase: f32,
    fla_buf: [Vec<f32>; 2],
    fla_idx: usize,
    fla_phase: f32,
    pha_z: [[f32; 6]; 2],
    pha_fb: [f32; 2],
    pha_phase: f32,
    combs: [Vec<Comb>; 2],
    rev_aps: [Vec<RevAp>; 2],
    comp_env_db: f32,
    eq: [Biquad; 3],
    eq_key: [f32; 7],
    hilbert: [Hilbert; 2],
    shift_phase: f32,
    shift_fb: [f32; 2],
}

impl FxRack {
    pub fn new(sample_rate: f32) -> Self {
        let sr = sample_rate.max(8000.0);
        let scale = sr / 44_100.0;
        let mk_combs = |spread: usize| -> Vec<Comb> {
            COMB_TUNING.iter().map(|&n| Comb::new(((n + spread) as f32 * scale) as usize)).collect()
        };
        let mk_aps = |spread: usize| -> Vec<RevAp> {
            AP_TUNING.iter().map(|&n| RevAp::new(((n + spread) as f32 * scale) as usize)).collect()
        };
        Self {
            sample_rate: sr,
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
            band_lp: [[0.0; 2]; FX_MODULES],
            cho_buf: [vec![0.0; MOD_DELAY_LEN], vec![0.0; MOD_DELAY_LEN]],
            cho_idx: 0,
            cho_phase: 0.0,
            fla_buf: [vec![0.0; MOD_DELAY_LEN], vec![0.0; MOD_DELAY_LEN]],
            fla_idx: 0,
            fla_phase: 0.0,
            pha_z: [[0.0; 6]; 2],
            pha_fb: [0.0; 2],
            pha_phase: 0.0,
            combs: [mk_combs(0), mk_combs(REV_STEREO_SPREAD)],
            rev_aps: [mk_aps(0), mk_aps(REV_STEREO_SPREAD)],
            comp_env_db: -90.0,
            eq: [Biquad::default(); 3],
            eq_key: [f32::NAN; 7],
            hilbert: [Hilbert::default(); 2],
            shift_phase: 0.0,
            shift_fb: [0.0; 2],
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
        self.band_lp = [[0.0; 2]; FX_MODULES];
        for ch in 0..2 {
            self.cho_buf[ch].fill(0.0);
            self.fla_buf[ch].fill(0.0);
            for c in &mut self.combs[ch] {
                c.buf.fill(0.0);
                c.store = 0.0;
            }
            for a in &mut self.rev_aps[ch] {
                a.buf.fill(0.0);
            }
        }
        self.pha_z = [[0.0; 6]; 2];
        self.pha_fb = [0.0; 2];
        self.comp_env_db = -90.0;
        for b in &mut self.eq {
            b.z = [[0.0; 2]; 2];
        }
        self.hilbert = [Hilbert::default(); 2];
        self.shift_fb = [0.0; 2];
    }

    #[inline(always)]
    pub fn process_sample(&mut self, mut l: f32, mut r: f32, p: &FxParams, drive_mod: f32) -> (f32, f32) {
        let sr = self.sample_rate;
        let mut seen = 0u32;
        for &m in &p.order {
            let mi = m as usize;
            if mi >= FX_MODULES || seen & (1 << mi) != 0 {
                continue;
            }
            seen |= 1 << mi;
            if !p.module_enabled(m) {
                continue;
            }
            let mode = p.split[mi];
            if mode == 0 {
                (l, r) = self.run_module(m, l, r, p, drive_mod);
                continue;
            }
            // Split into the part the module sees (a) and the part that bypasses it (b)
            let (al, ar, bl, br) = match mode {
                1 | 2 => {
                    let g = (1.0 - (-TAU * p.split_hz / sr).exp()).clamp(0.001, 0.9);
                    let st = &mut self.band_lp[mi];
                    st[0] = flush_denormal(st[0] + g * (l - st[0]));
                    st[1] = flush_denormal(st[1] + g * (r - st[1]));
                    if mode == 1 {
                        (l - st[0], r - st[1], st[0], st[1])
                    } else {
                        (st[0], st[1], l - st[0], r - st[1])
                    }
                }
                3 => {
                    let mid = 0.5 * (l + r);
                    (mid, mid, l - mid, r - mid)
                }
                _ => {
                    let mid = 0.5 * (l + r);
                    (l - mid, r - mid, mid, mid)
                }
            };
            let (wl, wr) = self.run_module(m, al, ar, p, drive_mod);
            l = wl + bl;
            r = wr + br;
        }

        // Mono-Below-X Utility (high-passes the Side channel below mono_below_hz)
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

    #[inline(always)]
    fn run_module(&mut self, m: u8, l: f32, r: f32, p: &FxParams, drive_mod: f32) -> (f32, f32) {
        match m {
            M_DIST => self.fx_dist(l, r, p, drive_mod),
            M_HYPER => self.fx_hyper(l, r, p),
            M_OTT => self.fx_ott(l, r, p),
            M_DELAY => self.fx_delay(l, r, p),
            M_CHORUS => self.fx_chorus(l, r, p),
            M_FLANGER => self.fx_flanger(l, r, p),
            M_PHASER => self.fx_phaser(l, r, p),
            M_REVERB => self.fx_reverb(l, r, p),
            M_COMP => self.fx_comp(l, r, p),
            M_EQ => self.fx_eq(l, r, p),
            _ => self.fx_shift(l, r, p),
        }
    }

    fn fx_dist(&mut self, mut l: f32, mut r: f32, p: &FxParams, drive_mod: f32) -> (f32, f32) {
        let sr = self.sample_rate;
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
        (l, r)
    }

    fn fx_hyper(&mut self, mut l: f32, mut r: f32, p: &FxParams) -> (f32, f32) {
        let sr = self.sample_rate;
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
        (l, r)
    }

    fn fx_ott(&mut self, l: f32, r: f32, p: &FxParams) -> (f32, f32) {
        let sr = self.sample_rate;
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
            let ratio_gain = (targets[b] / env).powf(0.58).clamp(0.25, 3.4);
            sum_l += bands_l[b] * ratio_gain;
            sum_r += bands_r[b] * ratio_gain;
        }
        let d = p.ott_depth;
        (l * (1.0 - d) + (sum_l * 0.85).tanh() * d, r * (1.0 - d) + (sum_r * 0.85).tanh() * d)
    }

    fn fx_delay(&mut self, l: f32, r: f32, p: &FxParams) -> (f32, f32) {
        let sr = self.sample_rate;
        let d_samps = (p.delay_time_ms.clamp(20.0, 900.0) * 0.001 * sr).clamp(64.0, (DELAY_LEN - 4) as f32);
        let tap_l = read_delay(&self.del_l, self.del_idx, d_samps);
        let tap_r = read_delay(&self.del_r, self.del_idx, d_samps * 0.75);
        self.del_damp_l = flush_denormal(self.del_damp_l + 0.25 * (tap_l - self.del_damp_l));
        self.del_damp_r = flush_denormal(self.del_damp_r + 0.25 * (tap_r - self.del_damp_r));
        let fb = p.delay_feedback.clamp(0.0, 0.85);
        self.del_l[self.del_idx] = (l + self.del_damp_r * fb).clamp(-4.0, 4.0);
        self.del_r[self.del_idx] = (r + self.del_damp_l * fb).clamp(-4.0, 4.0);
        self.del_idx = (self.del_idx + 1) % DELAY_LEN;
        (l + tap_l * p.delay_mix, r + tap_r * p.delay_mix)
    }

    fn fx_chorus(&mut self, l: f32, r: f32, p: &FxParams) -> (f32, f32) {
        let sr = self.sample_rate;
        let (rate, depth, mix) = (p.ext[X_CHO + 1], p.ext[X_CHO + 2], p.ext[X_CHO + 3]);
        self.cho_buf[0][self.cho_idx] = l;
        self.cho_buf[1][self.cho_idx] = r;
        self.cho_phase = (self.cho_phase + rate / sr).fract();
        let ms = sr * 0.001;
        let sweep = depth * 6.0 * ms;
        let d_l = 12.0 * ms + sweep * (0.5 + 0.5 * (TAU * self.cho_phase).sin());
        let d_r = 12.0 * ms + sweep * (0.5 + 0.5 * (TAU * (self.cho_phase + 0.25)).sin());
        let wl = read_delay(&self.cho_buf[0], self.cho_idx, d_l);
        let wr = read_delay(&self.cho_buf[1], self.cho_idx, d_r);
        self.cho_idx = (self.cho_idx + 1) % MOD_DELAY_LEN;
        (l + (wl - l) * mix * 0.5, r + (wr - r) * mix * 0.5)
    }

    fn fx_flanger(&mut self, l: f32, r: f32, p: &FxParams) -> (f32, f32) {
        let sr = self.sample_rate;
        let (rate, depth, fb, mix) = (p.ext[X_FLA + 1], p.ext[X_FLA + 2], p.ext[X_FLA + 3], p.ext[X_FLA + 4]);
        self.fla_phase = (self.fla_phase + rate / sr).fract();
        let ms = sr * 0.001;
        let d_l = (0.4 + depth * 7.0 * (0.5 + 0.5 * (TAU * self.fla_phase).sin())) * ms;
        let d_r = (0.4 + depth * 7.0 * (0.5 + 0.5 * (TAU * (self.fla_phase + 0.25)).sin())) * ms;
        let wl = read_delay(&self.fla_buf[0], self.fla_idx, d_l.max(1.0));
        let wr = read_delay(&self.fla_buf[1], self.fla_idx, d_r.max(1.0));
        self.fla_buf[0][self.fla_idx] = (l + wl * fb).clamp(-4.0, 4.0);
        self.fla_buf[1][self.fla_idx] = (r + wr * fb).clamp(-4.0, 4.0);
        self.fla_idx = (self.fla_idx + 1) % MOD_DELAY_LEN;
        (l + wl * mix, r + wr * mix)
    }

    fn fx_phaser(&mut self, l: f32, r: f32, p: &FxParams) -> (f32, f32) {
        let sr = self.sample_rate;
        let (rate, depth, fb, mix) = (p.ext[X_PHA + 1], p.ext[X_PHA + 2], p.ext[X_PHA + 3], p.ext[X_PHA + 4]);
        self.pha_phase = (self.pha_phase + rate / sr).fract();
        let mut out = [l, r];
        for ch in 0..2 {
            let lfo = 0.5 + 0.5 * (TAU * (self.pha_phase + ch as f32 * 0.2)).sin();
            let fc = 220.0 * (1.0 + depth * 18.0 * lfo);
            let t = (PI * (fc / sr).min(0.45)).tan();
            let a = (t - 1.0) / (t + 1.0);
            let mut x = out[ch] + self.pha_fb[ch] * fb;
            for z in self.pha_z[ch].iter_mut() {
                let y = a * x + *z;
                *z = flush_denormal(x - a * y);
                x = y;
            }
            self.pha_fb[ch] = x.clamp(-4.0, 4.0);
            out[ch] += (x - out[ch]) * mix * 0.5;
        }
        (out[0], out[1])
    }

    fn fx_reverb(&mut self, l: f32, r: f32, p: &FxParams) -> (f32, f32) {
        let (size, damp, width, mix) = (p.ext[X_REV + 1], p.ext[X_REV + 2], p.ext[X_REV + 3], p.ext[X_REV + 4]);
        let feedback = 0.7 + size * 0.28;
        let damp = damp * 0.6;
        let input = (l + r) * 0.03;
        let mut wet = [0.0_f32; 2];
        for ch in 0..2 {
            let mut acc = 0.0;
            for c in &mut self.combs[ch] {
                acc += c.tick(input, feedback, damp);
            }
            for a in &mut self.rev_aps[ch] {
                acc = a.tick(acc);
            }
            wet[ch] = acc;
        }
        let w1 = 0.5 + width * 0.5;
        let w2 = 0.5 - width * 0.5;
        (
            l * (1.0 - mix * 0.5) + (wet[0] * w1 + wet[1] * w2) * mix * 2.0,
            r * (1.0 - mix * 0.5) + (wet[1] * w1 + wet[0] * w2) * mix * 2.0,
        )
    }

    fn fx_comp(&mut self, l: f32, r: f32, p: &FxParams) -> (f32, f32) {
        let sr = self.sample_rate;
        let (thr, ratio, att, rel, makeup) =
            (p.ext[X_CMP + 1], p.ext[X_CMP + 2], p.ext[X_CMP + 3], p.ext[X_CMP + 4], p.ext[X_CMP + 5]);
        let level_db = 20.0 * l.abs().max(r.abs()).max(1e-5).log10();
        let c = if level_db > self.comp_env_db { ms_to_coeff(att, sr) } else { ms_to_coeff(rel, sr) };
        self.comp_env_db = level_db + c * (self.comp_env_db - level_db);
        let over = (self.comp_env_db - thr).max(0.0);
        let gain_db = makeup - over * (1.0 - 1.0 / ratio.max(1.0));
        let g = 10.0_f32.powf(gain_db / 20.0);
        (l * g, r * g)
    }

    fn fx_eq(&mut self, l: f32, r: f32, p: &FxParams) -> (f32, f32) {
        let key: [f32; 7] = core::array::from_fn(|i| p.ext[X_EQ + 1 + i]);
        if key != self.eq_key {
            self.eq_key = key;
            let sr = self.sample_rate;
            self.eq[0].design(0, key[1], 0.707, key[0], sr);
            self.eq[1].design(1, key[3], key[4], key[2], sr);
            self.eq[2].design(2, key[6], 0.707, key[5], sr);
        }
        let mut out = [l, r];
        for (ch, o) in out.iter_mut().enumerate() {
            for b in &mut self.eq {
                *o = b.tick(*o, ch);
            }
        }
        (out[0], out[1])
    }

    fn fx_shift(&mut self, l: f32, r: f32, p: &FxParams) -> (f32, f32) {
        let sr = self.sample_rate;
        let (hz, fb, mix) = (p.ext[X_SHF + 1], p.ext[X_SHF + 2], p.ext[X_SHF + 3]);
        self.shift_phase = (self.shift_phase + hz / sr).rem_euclid(1.0);
        let (sn, cs) = (TAU * self.shift_phase).sin_cos();
        let mut out = [l, r];
        for ch in 0..2 {
            let (i, q) = self.hilbert[ch].tick(out[ch] + self.shift_fb[ch] * fb);
            let shifted = i * cs + q * sn;
            self.shift_fb[ch] = shifted.clamp(-4.0, 4.0);
            out[ch] += (shifted - out[ch]) * mix;
        }
        (out[0], out[1])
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

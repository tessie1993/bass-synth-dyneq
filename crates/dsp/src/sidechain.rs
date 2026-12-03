//! Shared sidechain for the FX rack and the dynamic EQ: source taps, key filter,
//! follower / loop / trigger ducking curves and per-module parameters (ids 2600..=2823).

use crate::math::{flush_denormal, ms_to_coeff};
use crate::modulation::NUM_MOD_SOURCES;
use std::f32::consts::PI;

pub const SC_ID_BASE: u32 = 2600;
pub const SC_ID_END: u32 = 2823;
pub const SC_STRIDE: usize = 16;
pub const SC_MODULES: usize = 13;
pub const SC_LEN: usize = (SC_ID_END - SC_ID_BASE + 1) as usize;
pub const SC_EQ_BANDS: usize = 7;
pub const SC_EQ_SRC: usize = 210;
pub const SC_EQ_LISTEN: usize = 217;

pub const F_MODE: usize = 0;
pub const F_SRC: usize = 1;
pub const F_AMOUNT: usize = 2;
pub const F_ATTACK: usize = 3;
pub const F_RELEASE: usize = 4;
pub const F_HP: usize = 5;
pub const F_LP: usize = 6;
pub const F_TARGET: usize = 7;
pub const F_LISTEN: usize = 8;
pub const F_GAIN: usize = 9;
pub const F_DURATION: usize = 10;
pub const F_SHAPE: usize = 11;
pub const F_DEPTH: usize = 12;
pub const F_RECOVERY: usize = 13;
pub const F_SMOOTH: usize = 14;
pub const F_THRESH: usize = 15;

pub const MODE_FOLLOW: u8 = 0;
pub const MODE_LOOP: u8 = 1;
pub const MODE_TRIGGER: u8 = 2;

/// TARGET 0 on the compressor and multiband compressor; WET elsewhere.
pub const TARGET_MAIN: u8 = 0;
pub const TARGET_PARAM: u8 = 1;
pub const TARGET_LEVEL: u8 = 2;
pub const TARGET_WET: u8 = 3;

/// Loop / trigger cycle lengths in beats: 1/16, 1/8, 1/4, 1/2, 1 bar.
pub const DURATION_BEATS: [f32; 5] = [0.25, 0.5, 1.0, 2.0, 4.0];

pub const SRC_INTERNAL: u8 = 0;
pub const SRC_PREV: u8 = 1;
pub const SRC_OSC_A: u8 = 2;
pub const SRC_OSC_B: u8 = 3;
pub const SRC_OSC_C: u8 = 4;
pub const SRC_SUB: u8 = 5;
pub const SRC_NOISE: u8 = 6;
pub const SRC_FILTER1: u8 = 7;
pub const SRC_FILTER2: u8 = 8;
pub const SRC_PRE_FX: u8 = 9;
pub const SRC_FX_MAIN: u8 = 10;
pub const SRC_FX_BUS1: u8 = 11;
pub const SRC_FX_BUS2: u8 = 12;
pub const NUM_TAPS: usize = 13;
pub const SRC_MOD_BASE: u8 = 32;
pub const SRC_MAX: u8 = SRC_MOD_BASE + NUM_MOD_SOURCES as u8 - 1;
pub const SRC_EXTERNAL_BASE: u8 = 96;
pub const SRC_TRACK_BASE: u8 = 128;

/// Source ids: 0 internal, 1 previous module, 2..=12 synth audio taps (13..=31 reserved audio),
/// 32 + matrix source index for modulation keys, 96..=127 reserved for live inputs,
/// 128..=255 reserved for other tracks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScSource {
    Internal,
    Previous,
    Tap(u8),
    Mod(u8),
    External(u8),
    Track(u8),
}

impl ScSource {
    #[inline(always)]
    pub fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Internal,
            1 => Self::Previous,
            2..=31 => Self::Tap(v),
            32..=95 => Self::Mod(v - SRC_MOD_BASE),
            96..=127 => Self::External(v - SRC_EXTERNAL_BASE),
            _ => Self::Track(v - SRC_TRACK_BASE),
        }
    }
}

/// Voice taps: OSC A, B, C, SUB, NOISE, FILTER 1, FILTER 2.
pub const VOICE_TAP_MASK: u32 = 0b1_1111_1100;

pub const SC_DEFS: [(f32, f32, f32); SC_LEN] = sc_table();

const fn sc_table() -> [(f32, f32, f32); SC_LEN] {
    let mut t = [(0.0, 1.0, 0.0); SC_LEN];
    let mut m = 0;
    while m < SC_MODULES {
        let b = m * SC_STRIDE;
        t[b + F_MODE] = (0.0, 2.0, 0.0);
        t[b + F_SRC] = (0.0, SRC_MAX as f32, 0.0);
        t[b + F_AMOUNT] = (-1.0, 1.0, 0.0);
        t[b + F_ATTACK] = (0.1, 200.0, 5.0);
        t[b + F_RELEASE] = (5.0, 2000.0, 150.0);
        t[b + F_HP] = (20.0, 2000.0, 20.0);
        t[b + F_LP] = (200.0, 20000.0, 20000.0);
        t[b + F_TARGET] = (0.0, 3.0, 0.0);
        t[b + F_GAIN] = (-24.0, 24.0, 0.0);
        t[b + F_DURATION] = (0.0, 4.0, 2.0);
        t[b + F_SHAPE] = (0.0, 3.0, 0.0);
        t[b + F_DEPTH] = (0.0, 1.0, 0.75);
        t[b + F_RECOVERY] = (0.1, 1.0, 0.55);
        t[b + F_SMOOTH] = (0.0, 20.0, 3.0);
        t[b + F_THRESH] = (-60.0, 0.0, -20.0);
        m += 1;
    }
    let mut i = 0;
    while i < SC_EQ_BANDS {
        t[SC_EQ_SRC + i] = (0.0, SRC_MAX as f32, 0.0);
        i += 1;
    }
    t
}

/// (min, max, log) for a sidechain param the matrix can drive.
pub fn mod_range(id: u32) -> Option<(f32, f32, bool)> {
    if !(SC_ID_BASE..=SC_ID_END).contains(&id) {
        return None;
    }
    let i = (id - SC_ID_BASE) as usize;
    if (SC_MODULES * SC_STRIDE..SC_EQ_SRC).contains(&i) {
        return None;
    }
    let (min, max, _) = SC_DEFS[i];
    let log = i < SC_MODULES * SC_STRIDE && matches!(i % SC_STRIDE, F_ATTACK | F_RELEASE | F_HP | F_LP);
    Some((min, max, log))
}

/// Ducking curve: 1 at the start of the cycle, 0 from `x = 1` (the RECOVERY point) on.
#[inline(always)]
pub fn duck_curve(shape: u8, x: f32) -> f32 {
    if x >= 1.0 {
        return 0.0;
    }
    let x = x.max(0.0);
    match shape {
        0 => {
            let y = 1.0 - x;
            y * y * y
        }
        1 => 0.5 + 0.5 * (PI * x).cos(),
        2 => (1.0 - x * x).max(0.0).sqrt(),
        _ => {
            let x2 = x * x;
            1.0 - x2 * x2
        }
    }
}

/// Lowest gain of a LOOP / TRIGGER cycle at DEPTH `d`: linear `1 - d` (75 % = -12 dB, 100 % = silence).
#[inline(always)]
pub fn depth_floor(d: f32) -> f32 {
    1.0 - d.clamp(0.0, 1.0)
}

#[derive(Clone, Copy, Default)]
struct Svf {
    s1: f32,
    s2: f32,
}

impl Svf {
    /// (low pass, high pass), 12 dB/oct Butterworth.
    #[inline(always)]
    fn tick(&mut self, x: f32, g: f32) -> (f32, f32) {
        let k = std::f32::consts::SQRT_2;
        let hp = (x - (k + g) * self.s1 - self.s2) / (1.0 + k * g + g * g);
        let v1 = g * hp;
        let bp = v1 + self.s1;
        self.s1 = flush_denormal(bp + v1);
        let v2 = g * bp;
        let lp = v2 + self.s2;
        self.s2 = flush_denormal(lp + v2);
        (lp, hp)
    }
}

#[derive(Clone, Copy)]
pub struct KeyFilter {
    hp: [Svf; 2],
    lp: [Svf; 2],
    g: [(f32, f32); 2],
}

impl Default for KeyFilter {
    fn default() -> Self {
        Self { hp: [Svf::default(); 2], lp: [Svf::default(); 2], g: [(f32::NAN, 0.0); 2] }
    }
}

impl KeyFilter {
    #[inline(always)]
    fn coeff(slot: &mut (f32, f32), hz: f32, sr: f32) -> f32 {
        if slot.0 != hz {
            *slot = (hz, (PI * (hz / sr).min(0.45)).tan());
        }
        slot.1
    }

    #[inline(always)]
    pub fn process(&mut self, l: f32, r: f32, hp_hz: f32, lp_hz: f32, sr: f32) -> (f32, f32) {
        let mut x = [l, r];
        if hp_hz > 20.5 {
            let g = Self::coeff(&mut self.g[0], hp_hz, sr);
            for (ch, v) in x.iter_mut().enumerate() {
                *v = self.hp[ch].tick(*v, g).1;
            }
        }
        if lp_hz < 19_900.0 {
            let g = Self::coeff(&mut self.g[1], lp_hz, sr);
            for (ch, v) in x.iter_mut().enumerate() {
                *v = self.lp[ch].tick(*v, g).0;
            }
        }
        (x[0], x[1])
    }
}

/// The key as seen by one processor this sample.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    Audio(f32, f32),
    Level(f32),
}

/// Per-processor follower / loop / trigger state.
#[derive(Clone, Copy)]
pub struct ScUnit {
    pub filter: KeyFilter,
    env: f32,
    trig_env: f32,
    armed: bool,
    since_trig: f32,
    phase: f32,
    smooth: f32,
    pub key_db: f32,
    pub gain_db: f32,
    pub flash: f32,
}

impl Default for ScUnit {
    fn default() -> Self {
        Self {
            filter: KeyFilter::default(),
            env: 0.0,
            trig_env: 0.0,
            armed: true,
            since_trig: 1e9,
            phase: 1.0,
            smooth: 0.0,
            key_db: -120.0,
            gain_db: 0.0,
            flash: 0.0,
        }
    }
}

const TRIG_HYST_DB: f32 = 6.0;
const TRIG_MIN_S: f32 = 0.03;

impl ScUnit {
    /// Filtered, gain-scaled key and its level (linear).
    #[inline(always)]
    pub fn shape_key(&mut self, key: Key, prm: &[f32], sr: f32) -> (Key, f32) {
        let g = if prm[F_GAIN] == 0.0 { 1.0 } else { 10.0_f32.powf(prm[F_GAIN] / 20.0) };
        match key {
            Key::Audio(l, r) => {
                let (l, r) = self.filter.process(l * g, r * g, prm[F_HP], prm[F_LP], sr);
                (Key::Audio(l, r), l.abs().max(r.abs()))
            }
            Key::Level(v) => {
                let v = v.abs() * g;
                (Key::Level(v), v)
            }
        }
    }

    /// Duck signal 0..1 for this sample (1 = full effect of AMOUNT / DEPTH).
    #[inline(always)]
    pub fn tick(&mut self, prm: &[f32], key: Key, level: f32, beats: f64, bpm: f32, sr: f32) -> f32 {
        let mode = prm[F_MODE].round() as u8;
        self.flash = (self.flash - 1.0 / (0.15 * sr)).max(0.0);
        let k = match mode {
            MODE_LOOP | MODE_TRIGGER => {
                let dur = DURATION_BEATS[(prm[F_DURATION].round() as usize).min(4)];
                let rec = prm[F_RECOVERY].clamp(0.1, 1.0);
                if mode == MODE_LOOP {
                    self.phase = (beats / dur as f64).fract() as f32;
                } else {
                    let fire = match key {
                        Key::Level(v) => {
                            let hi = v >= 0.5;
                            let f = hi && self.armed;
                            self.armed = !hi;
                            f
                        }
                        Key::Audio(..) => {
                            let c = if level > self.trig_env { 0.0 } else { ms_to_coeff(40.0, sr) };
                            self.trig_env = flush_denormal(level + c * (self.trig_env - level));
                            let db = 20.0 * self.trig_env.max(1e-6).log10();
                            let thr = prm[F_THRESH];
                            let f = self.armed && db > thr && self.since_trig > TRIG_MIN_S * sr;
                            if f {
                                self.armed = false;
                            } else if db < thr - TRIG_HYST_DB {
                                self.armed = true;
                            }
                            f
                        }
                    };
                    self.since_trig += 1.0;
                    if fire {
                        self.phase = 0.0;
                        self.since_trig = 0.0;
                        self.flash = 1.0;
                    } else if self.phase < 1.0 {
                        let secs = dur * 60.0 / bpm.clamp(20.0, 999.0);
                        self.phase = (self.phase + 1.0 / (secs * sr)).min(1.0);
                    }
                }
                let target = prm[F_DEPTH].clamp(0.0, 1.0) * duck_curve(prm[F_SHAPE].round() as u8, self.phase / rec);
                let sm = prm[F_SMOOTH];
                if sm > 0.01 {
                    let c = ms_to_coeff(sm, sr);
                    self.smooth = flush_denormal(target + c * (self.smooth - target));
                } else {
                    self.smooth = target;
                }
                self.smooth
            }
            _ => {
                let c = if level > self.env { ms_to_coeff(prm[F_ATTACK], sr) } else { ms_to_coeff(prm[F_RELEASE], sr) };
                self.env = flush_denormal(level + c * (self.env - level));
                self.env.min(1.0)
            }
        };
        self.key_db = 20.0 * level.max(1e-6).log10();
        k
    }
}

/// Gain for the WET / LEVEL targets from AMOUNT `a` and duck signal `k`:
/// negative ducks (1 - |a| k), positive opens (1 - a (1 - k)).
#[inline(always)]
pub fn duck_gain(a: f32, k: f32) -> f32 {
    if a < 0.0 {
        1.0 + a * k
    } else {
        1.0 - a * (1.0 - k)
    }
}

/// Everything the rack and the EQ need from the sidechain, owned by `FxRack`.
pub struct RackSc {
    pub base: [f32; SC_LEN],
    pub live: [f32; SC_LEN],
    pub units: [ScUnit; SC_MODULES],
    pub eq_units: [ScUnit; SC_EQ_BANDS],
    /// Audio taps indexed by source id (2..=12), set per sample by the engine.
    pub taps: [[f32; 2]; NUM_TAPS],
    /// Matrix source values 0..1 indexed by `ModSource as u8`.
    pub mod_vals: [f32; NUM_MOD_SOURCES],
    pub beats: f64,
    pub bpm: f32,
    /// Modules whose sidechain does something this sample.
    pub active: u16,
    pub tap_mask: u32,
    pub mod_mask: u64,
    pub eq_used: bool,
    /// Key crossover state for the multiband compressor (lo, hi per channel).
    pub mb_key: [[f32; 2]; 2],
}

impl Default for RackSc {
    fn default() -> Self {
        Self::new()
    }
}

impl RackSc {
    pub fn new() -> Self {
        let mut base = [0.0; SC_LEN];
        for (b, d) in base.iter_mut().zip(SC_DEFS.iter()) {
            *b = d.2;
        }
        Self {
            base,
            live: base,
            units: [ScUnit::default(); SC_MODULES],
            eq_units: [ScUnit::default(); SC_EQ_BANDS],
            taps: [[0.0; 2]; NUM_TAPS],
            mod_vals: [0.0; NUM_MOD_SOURCES],
            beats: 0.0,
            bpm: 120.0,
            active: 0,
            tap_mask: 0,
            mod_mask: 0,
            eq_used: false,
            mb_key: [[0.0; 2]; 2],
        }
    }

    pub fn reset(&mut self) {
        self.units = [ScUnit::default(); SC_MODULES];
        self.eq_units = [ScUnit::default(); SC_EQ_BANDS];
        self.taps = [[0.0; 2]; NUM_TAPS];
        self.mb_key = [[0.0; 2]; 2];
    }

    pub fn set(&mut self, id: u32, v: f32) {
        let i = (id - SC_ID_BASE) as usize;
        if i < SC_LEN {
            let (min, max, _) = SC_DEFS[i];
            self.base[i] = v.clamp(min, max);
            self.live[i] = self.base[i];
            self.refresh();
        }
    }

    pub fn get(&self, id: u32) -> f32 {
        let i = (id - SC_ID_BASE) as usize;
        if i < SC_LEN { self.base[i] } else { 0.0 }
    }

    pub fn reset_params(&mut self) {
        for (b, d) in self.base.iter_mut().zip(SC_DEFS.iter()) {
            *b = d.2;
        }
        self.live = self.base;
        self.refresh();
    }

    #[inline(always)]
    pub fn module(&self, m: usize) -> &[f32] {
        &self.live[m * SC_STRIDE..(m + 1) * SC_STRIDE]
    }

    /// Restore the unmodulated values (start of every sample that carries sidechain modulation).
    #[inline(always)]
    pub fn begin_mod(&mut self) {
        self.live = self.base;
    }

    #[inline(always)]
    pub fn apply_mod(&mut self, id: u32, min: f32, max: f32, log: bool, off: f32) {
        let i = (id - SC_ID_BASE) as usize;
        let base = self.base[i];
        self.live[i] = if log {
            let r = (max / min).ln();
            let t = ((base.max(min) / min).ln() / r + off).clamp(0.0, 1.0);
            min * (t * r).exp()
        } else {
            (base + off * (max - min)).clamp(min, max)
        };
    }

    /// Recompute which modules are live and which taps / matrix sources must be captured.
    pub fn refresh(&mut self) {
        let mut active = 0u16;
        let mut taps = 0u32;
        let mut mods = 0u64;
        let mut want = |src: u8| match ScSource::from_u8(src) {
            ScSource::Tap(t) => taps |= 1 << t,
            ScSource::Mod(i) => mods |= 1 << i,
            _ => {}
        };
        for m in 0..SC_MODULES {
            let p = self.module(m);
            if module_active(m, p) {
                active |= 1 << m;
                let mode = p[F_MODE].round() as u8;
                if mode != MODE_LOOP {
                    want(p[F_SRC].round() as u8);
                }
            }
        }
        let mut eq = false;
        for b in 0..SC_EQ_BANDS {
            let src = self.live[SC_EQ_SRC + b].round() as u8;
            if src != 0 || self.live[SC_EQ_LISTEN + b] >= 0.5 {
                eq = true;
                want(src);
            }
        }
        self.active = active;
        self.tap_mask = taps;
        self.mod_mask = mods;
        self.eq_used = eq;
    }

    #[inline(always)]
    pub fn any(&self) -> bool {
        self.active != 0 || self.eq_used
    }

    /// Key for a source given the processor's own input and the previous module's output.
    #[inline(always)]
    pub fn key(&self, src: u8, own: (f32, f32), prev: (f32, f32)) -> Key {
        match ScSource::from_u8(src) {
            ScSource::Internal => Key::Audio(own.0, own.1),
            ScSource::Previous => Key::Audio(prev.0, prev.1),
            ScSource::Tap(t) if (t as usize) < NUM_TAPS => Key::Audio(self.taps[t as usize][0], self.taps[t as usize][1]),
            ScSource::Mod(i) if (i as usize) < NUM_MOD_SOURCES => Key::Level(self.mod_vals[i as usize]),
            _ => Key::Audio(0.0, 0.0),
        }
    }

    /// Add one voice's post-amp-envelope taps (OSC A, B, C, SUB, NOISE, FILTER 1, FILTER 2).
    #[inline(always)]
    pub fn add_voice(&mut self, g: f32, t: [(f32, f32); 7]) {
        for (k, (l, r)) in t.into_iter().enumerate() {
            let d = &mut self.taps[SRC_OSC_A as usize + k];
            d[0] += l * g;
            d[1] += r * g;
        }
    }
}

/// Dynamics modules whose TARGET 0 feeds the level detector.
#[inline(always)]
pub fn keys_detector(m: usize) -> bool {
    m == crate::fx::M_COMP as usize || m == crate::fx::M_OTT as usize
}

#[inline(always)]
pub fn detector_keyed(m: usize, p: &[f32]) -> bool {
    keys_detector(m)
        && p[F_MODE].round() as u8 == MODE_FOLLOW
        && p[F_TARGET].round() as u8 == TARGET_MAIN
        && (p[F_SRC].round() as u8 != SRC_INTERNAL || p[F_HP] > 20.5 || p[F_LP] < 19_900.0 || p[F_GAIN] != 0.0)
}

#[inline(always)]
pub fn module_active(m: usize, p: &[f32]) -> bool {
    p[F_AMOUNT] != 0.0 || p[F_LISTEN] >= 0.5 || detector_keyed(m, p)
}

/// Second target per module (param id driven by TARGET 1).
pub const PARAM_TARGET: [u32; SC_MODULES] = [272, 277, 281, 285, 1442, 1447, 1452, 1456, 1461, 1473, 1481, 2127, 2142];

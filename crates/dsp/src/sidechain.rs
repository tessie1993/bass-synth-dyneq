//! Shared sidechain for the FX rack and the dynamic EQ: source taps, key filter,
//! follower / loop / trigger ducking curves and per-module parameters (ids 2600..=2823).
//! Everything here runs once per audio sample.

use crate::math::flush_denormal;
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

pub const MODE_OFF: u8 = 0;
pub const MODE_FOLLOW: u8 = 1;
pub const MODE_LOOP: u8 = 2;
pub const MODE_TRIGGER: u8 = 3;

/// TARGET 0: the level detector on the compressor / multiband in FOLLOW, else the wet level.
pub const TARGET_MAIN: u8 = 0;
/// TARGET 1: the module parameter in `PARAM_TARGET`.
pub const TARGET_PARAM: u8 = 1;
/// TARGET 2: the module's whole output.
pub const TARGET_LEVEL: u8 = 2;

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
pub const SRC_EXTERNAL_BASE: u8 = SRC_MOD_BASE + NUM_MOD_SOURCES as u8;
const _: () = assert!(SRC_MOD_BASE as usize + NUM_MOD_SOURCES <= 128);
pub const SRC_TRACK_BASE: u8 = 128;
/// 128 + track (0..=7) post-fader, 136 send A return, 137 send B return.
pub const NUM_TRACK_TAPS: usize = 10;

/// Source ids: 0 internal, 1 previous module, 2..=12 synth audio taps (13..=31 reserved audio),
/// 32 + matrix source index for modulation keys (every source), up to 127 reserved for live inputs,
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
            SRC_MOD_BASE..SRC_EXTERNAL_BASE => Self::Mod(v - SRC_MOD_BASE),
            SRC_EXTERNAL_BASE..=127 => Self::External(v - SRC_EXTERNAL_BASE),
            _ => Self::Track(v - SRC_TRACK_BASE),
        }
    }
}

/// Voice taps: OSC A, B, C, SUB, NOISE, FILTER 1, FILTER 2.
pub const VOICE_TAP_MASK: u32 = 0b1_1111_1100;
pub const FX_TAP_MASK: u32 = 0b1_1100_0000_0000;

pub const SC_DEFS: [(f32, f32, f32); SC_LEN] = sc_table();

const fn sc_table() -> [(f32, f32, f32); SC_LEN] {
    let mut t = [(0.0, 1.0, 0.0); SC_LEN];
    let mut m = 0;
    while m < SC_MODULES {
        let b = m * SC_STRIDE;
        t[b + F_MODE] = (0.0, 3.0, 0.0);
        t[b + F_SRC] = (0.0, 255.0, 0.0);
        t[b + F_AMOUNT] = (-1.0, 1.0, -1.0);
        t[b + F_ATTACK] = (0.1, 200.0, 5.0);
        t[b + F_RELEASE] = (5.0, 2000.0, 150.0);
        t[b + F_HP] = (20.0, 2000.0, 20.0);
        t[b + F_LP] = (200.0, 20000.0, 20000.0);
        t[b + F_TARGET] = (0.0, 2.0, 0.0);
        t[b + F_GAIN] = (-24.0, 24.0, 0.0);
        t[b + F_DURATION] = (0.0, 4.0, 2.0);
        t[b + F_SHAPE] = (0.0, 3.0, 0.0);
        t[b + F_DEPTH] = (0.0, 1.0, 0.75);
        t[b + F_RECOVERY] = (0.1, 1.0, 0.6);
        t[b + F_SMOOTH] = (0.0, 20.0, 3.0);
        t[b + F_THRESH] = (-60.0, 0.0, -20.0);
        m += 1;
    }
    let mut i = 0;
    while i < SC_EQ_BANDS {
        t[SC_EQ_SRC + i] = (0.0, 255.0, 0.0);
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
    if i >= SC_MODULES * SC_STRIDE {
        return None;
    }
    let f = i % SC_STRIDE;
    if !matches!(
        f,
        F_AMOUNT | F_ATTACK | F_RELEASE | F_HP | F_LP | F_GAIN | F_DEPTH | F_RECOVERY | F_SMOOTH | F_THRESH
    ) {
        return None;
    }
    let (min, max, _) = SC_DEFS[i];
    Some((min, max, matches!(f, F_ATTACK | F_RELEASE | F_HP | F_LP)))
}

/// Ducking curve: 1 at the start of the cycle, 0 from `x = 1` (the RECOVERY point) on.
/// 0 fast, 1 smooth, 2 round, 3 late.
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

/// Lowest gain of a LOOP / TRIGGER cycle at DEPTH `d`: linear `1 - d`
/// (50 % = -6 dB, 75 % = -12 dB, 90 % = -20 dB, 100 % = silence).
#[inline(always)]
pub fn depth_floor(d: f32) -> f32 {
    1.0 - d.clamp(0.0, 1.0)
}

/// Duck signal of a LOOP / TRIGGER cycle at position `phase` (0..1) before SMOOTH.
#[inline(always)]
pub fn curve_k(prm: &[f32], phase: f32) -> f32 {
    prm[F_DEPTH].clamp(0.0, 1.0) * duck_curve(prm[F_SHAPE] as u8, phase / prm[F_RECOVERY].clamp(0.1, 1.0))
}

/// Gain from AMOUNT `a` and duck signal `k` (0..1):
/// negative ducks (1 - |a| k), positive opens (1 - a (1 - k)).
#[inline(always)]
pub fn duck_gain(a: f32, k: f32) -> f32 {
    if a < 0.0 {
        1.0 + a * k
    } else {
        1.0 - a * (1.0 - k)
    }
}

/// One cached derived value (recomputed only when its input changes).
#[derive(Clone, Copy)]
struct Memo(f32, f32);

impl Memo {
    const NEW: Self = Self(f32::NAN, 0.0);
    #[inline(always)]
    fn get(&mut self, x: f32, f: impl FnOnce(f32) -> f32) -> f32 {
        if self.0 != x {
            *self = Self(x, f(x));
        }
        self.1
    }
}

#[inline(always)]
fn coeff_ms(ms: f32, sr: f32) -> f32 {
    (-1.0 / (ms.max(0.001) * 0.001 * sr)).exp()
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

/// Key HP / LP, 12 dB/oct each; HP at 20 Hz and LP at 20 kHz are off.
#[derive(Clone, Copy)]
pub struct KeyFilter {
    hp: [Svf; 2],
    lp: [Svf; 2],
    g: [Memo; 2],
}

impl Default for KeyFilter {
    fn default() -> Self {
        Self {
            hp: [Svf::default(); 2],
            lp: [Svf::default(); 2],
            g: [Memo::NEW; 2],
        }
    }
}

impl KeyFilter {
    #[inline(always)]
    pub fn process(&mut self, l: f32, r: f32, hp_hz: f32, lp_hz: f32, sr: f32) -> (f32, f32) {
        let mut x = [l, r];
        if hp_hz > 20.5 {
            let g = self.g[0].get(hp_hz, |f| (PI * (f / sr).min(0.45)).tan());
            for (ch, v) in x.iter_mut().enumerate() {
                *v = self.hp[ch].tick(*v, g).1;
            }
        }
        if lp_hz < 19_900.0 {
            let g = self.g[1].get(lp_hz, |f| (PI * (f / sr).min(0.45)).tan());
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

/// Re-arm 6 dB below the threshold.
const TRIG_HYST: f32 = 0.501_187_2;
const TRIG_MIN_S: f32 = 0.03;
const TRIG_RELEASE_MS: f32 = 40.0;
const METER_RELEASE_MS: f32 = 300.0;
const FLASH_S: f32 = 0.15;

/// The key processor every module and every dynamic EQ band shares: key gain and filter,
/// envelope follower, loop / trigger curve and the telemetry for one processor.
#[derive(Clone, Copy)]
pub struct ScUnit {
    pub filter: KeyFilter,
    env: f32,
    trig_env: f32,
    armed: bool,
    since_trig: f32,
    phase: f32,
    smooth: f32,
    m_gain: Memo,
    m_att: Memo,
    m_rel: Memo,
    m_thr: Memo,
    m_smooth: Memo,
    m_meter: Memo,
    m_trig: Memo,
    /// Peak meter of the shaped key (linear).
    pub meter: f32,
    /// Gain the module applies this sample (linear; 1 = nothing).
    pub gain: f32,
    /// Curve position 0..1 in LOOP / TRIGGER, -1 otherwise.
    pub pos: f32,
    pub flash: f32,
    /// The module's own level detector reads the key this sample.
    pub det: bool,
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
            m_gain: Memo::NEW,
            m_att: Memo::NEW,
            m_rel: Memo::NEW,
            m_thr: Memo::NEW,
            m_smooth: Memo::NEW,
            m_meter: Memo::NEW,
            m_trig: Memo::NEW,
            meter: 0.0,
            gain: 1.0,
            pos: -1.0,
            flash: 0.0,
            det: false,
        }
    }
}

impl ScUnit {
    /// Key after KEY GAIN and the key filter, and its level (linear peak).
    #[inline(always)]
    pub fn shape_key(&mut self, key: Key, prm: &[f32], sr: f32) -> (Key, f32) {
        let g = if prm[F_GAIN] == 0.0 {
            1.0
        } else {
            self.m_gain.get(prm[F_GAIN], |d| 10.0_f32.powf(d / 20.0))
        };
        let (key, level) = match key {
            Key::Audio(l, r) => {
                let (l, r) = self.filter.process(l * g, r * g, prm[F_HP], prm[F_LP], sr);
                (Key::Audio(l, r), l.abs().max(r.abs()))
            }
            Key::Level(v) => {
                let v = v.abs() * g;
                (Key::Level(v), v)
            }
        };
        let rel = self.m_meter.get(sr, |sr| coeff_ms(METER_RELEASE_MS, sr));
        self.meter = if level > self.meter {
            level
        } else {
            flush_denormal(self.meter * rel)
        };
        (key, level)
    }

    /// Duck signal 0..1 for this sample. FOLLOW: envelope of an audio key, or a modulation key
    /// as it is; LOOP / TRIGGER: DEPTH x curve, smoothed by SMOOTH.
    #[inline(always)]
    pub fn tick(&mut self, prm: &[f32], key: Key, level: f32, beats: f64, bpm: f32, sr: f32) -> f32 {
        let mode = prm[F_MODE] as u8;
        if mode == MODE_FOLLOW {
            self.pos = -1.0;
            return match key {
                Key::Level(v) => v.min(1.0),
                Key::Audio(..) => {
                    let c = if level > self.env {
                        self.m_att.get(prm[F_ATTACK], |ms| coeff_ms(ms, sr))
                    } else {
                        self.m_rel.get(prm[F_RELEASE], |ms| coeff_ms(ms, sr))
                    };
                    self.env = flush_denormal(level + c * (self.env - level));
                    self.env.min(1.0)
                }
            };
        }
        if self.flash > 0.0 {
            self.flash = (self.flash - 1.0 / (FLASH_S * sr)).max(0.0);
        }
        let dur = DURATION_BEATS[(prm[F_DURATION] as usize).min(4)];
        let sm = prm[F_SMOOTH];
        if mode == MODE_LOOP {
            self.phase = (beats / dur as f64).fract() as f32;
            self.pos = self.phase;
            let mut k = curve_k(prm, self.phase);
            if sm > 0.01 {
                // SMOOTH fades the duck in before the beat so the deepest point stays on it
                let win = sm * 0.001 * bpm.clamp(40.0, 240.0) / (60.0 * dur);
                let to_next = 1.0 - self.phase;
                if to_next < win {
                    let t = 1.0 - to_next / win;
                    k = k.max(prm[F_DEPTH].clamp(0.0, 1.0) * (0.5 - 0.5 * (PI * t).cos()));
                }
            }
            self.smooth = k;
            return k;
        } else {
            let fire = match key {
                Key::Level(v) => {
                    let thr = self.m_thr.get(prm[F_THRESH], |db| 10.0_f32.powf(db / 20.0));
                    let f = self.armed && v > thr && self.since_trig > TRIG_MIN_S * sr;
                    if f {
                        self.armed = false;
                    } else if v < thr * TRIG_HYST {
                        self.armed = true;
                    }
                    f
                }
                Key::Audio(..) => {
                    let c = if level > self.trig_env {
                        0.0
                    } else {
                        self.m_trig.get(sr, |sr| coeff_ms(TRIG_RELEASE_MS, sr))
                    };
                    self.trig_env = flush_denormal(level + c * (self.trig_env - level));
                    let thr = self.m_thr.get(prm[F_THRESH], |db| 10.0_f32.powf(db / 20.0));
                    let f = self.armed && self.trig_env > thr && self.since_trig > TRIG_MIN_S * sr;
                    if f {
                        self.armed = false;
                    } else if self.trig_env < thr * TRIG_HYST {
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
                let secs = dur * 60.0 / bpm.clamp(40.0, 240.0);
                self.phase = (self.phase + 1.0 / (secs * sr)).min(1.0);
            }
        }
        self.pos = self.phase;
        let target = curve_k(prm, self.phase);
        self.smooth = if sm > 0.01 {
            let c = self.m_smooth.get(sm, |ms| coeff_ms(ms, sr));
            flush_denormal(target + c * (self.smooth - target))
        } else {
            target
        };
        self.smooth
    }
}

/// Everything the rack and the EQ need from the sidechain, owned by `FxRack`.
pub struct RackSc {
    pub base: [f32; SC_LEN],
    pub live: [f32; SC_LEN],
    pub units: [ScUnit; SC_MODULES],
    /// Audio taps indexed by source id (2..=12), written every sample by the engine.
    pub taps: [[f32; 2]; NUM_TAPS],
    /// Matrix source values 0..1 indexed by `ModSource as u8`, from the newest voice.
    pub mod_vals: [f32; NUM_MOD_SOURCES],
    pub beats: f64,
    pub bpm: f32,
    /// Modules whose sidechain is switched on.
    pub active: u16,
    pub tap_mask: u32,
    pub mod_mask: u128,
    pub eq_used: bool,
    /// Key crossover state for the multiband compressor (lo, hi per channel) and its band envelopes.
    pub mb_key: [[f32; 2]; 2],
    pub mb_env: [f32; 3],
    pub mb_duck: [f32; 3],
    /// The matrix drove a sidechain param last block.
    pub modded: bool,
    /// Session sources by `src - SRC_TRACK_BASE`: tracks post-fader, then the send returns.
    pub track_taps: [[f32; 2]; NUM_TRACK_TAPS],
    /// Session sources some key reads (bit = `src - SRC_TRACK_BASE`).
    pub track_mask: u16,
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
            taps: [[0.0; 2]; NUM_TAPS],
            mod_vals: [0.0; NUM_MOD_SOURCES],
            beats: 0.0,
            bpm: 120.0,
            active: 0,
            tap_mask: 0,
            mod_mask: 0,
            eq_used: false,
            mb_key: [[0.0; 2]; 2],
            mb_env: [0.0; 3],
            mb_duck: [1.0; 3],
            modded: false,
            track_taps: [[0.0; 2]; NUM_TRACK_TAPS],
            track_mask: 0,
        }
    }

    pub fn reset(&mut self) {
        self.units = [ScUnit::default(); SC_MODULES];
        self.taps = [[0.0; 2]; NUM_TAPS];
        self.mb_key = [[0.0; 2]; 2];
        self.mb_env = [0.0; 3];
        self.mb_duck = [1.0; 3];
        self.track_taps = [[0.0; 2]; NUM_TRACK_TAPS];
    }

    pub fn set(&mut self, id: u32, v: f32) {
        let i = (id - SC_ID_BASE) as usize;
        if i < SC_LEN {
            let (min, max, _) = SC_DEFS[i];
            let mut v = v.clamp(min, max);
            if mod_range(id).is_none() {
                v = v.round();
            }
            self.base[i] = v;
            self.live[i] = v;
            self.refresh();
        }
    }

    pub fn get(&self, id: u32) -> f32 {
        let i = (id - SC_ID_BASE) as usize;
        if i < SC_LEN {
            self.base[i]
        } else {
            0.0
        }
    }

    pub fn reset_params(&mut self) {
        for (b, d) in self.base.iter_mut().zip(SC_DEFS.iter()) {
            *b = d.2;
        }
        self.live = self.base;
        self.refresh();
    }

    #[inline(always)]
    pub fn module(&self, m: usize) -> [f32; SC_STRIDE] {
        let mut p = [0.0; SC_STRIDE];
        p.copy_from_slice(&self.live[m * SC_STRIDE..(m + 1) * SC_STRIDE]);
        p
    }

    /// Matrix offset for one sidechain param (`off` 1.0 = full range, log for times and filters).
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

    /// Recompute which modules are on and which taps / matrix sources must be captured.
    pub fn refresh(&mut self) {
        let mut active = 0u16;
        let mut taps = 0u32;
        let mut mods = 0u128;
        let mut tracks = 0u16;
        let mut want = |src: u8| match ScSource::from_u8(src) {
            ScSource::Track(i) if (i as usize) < NUM_TRACK_TAPS => tracks |= 1 << i,
            ScSource::Tap(t) if (t as usize) < NUM_TAPS => taps |= 1 << t,
            ScSource::Mod(i) if (i as usize) < NUM_MOD_SOURCES => mods |= 1 << i,
            _ => {}
        };
        for m in 0..SC_MODULES {
            let p = self.module(m);
            let mode = p[F_MODE] as u8;
            if mode != MODE_OFF {
                active |= 1 << m;
                if mode != MODE_LOOP {
                    want(p[F_SRC] as u8);
                }
            }
        }
        let mut eq = false;
        for b in 0..SC_EQ_BANDS {
            let src = self.live[SC_EQ_SRC + b] as u8;
            if src != 0 || self.live[SC_EQ_LISTEN + b] >= 0.5 {
                eq = true;
                want(src);
            }
        }
        self.active = active;
        self.tap_mask = taps;
        self.mod_mask = mods;
        self.eq_used = eq;
        self.track_mask = tracks;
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
            ScSource::Tap(t) if (t as usize) < NUM_TAPS => {
                Key::Audio(self.taps[t as usize][0], self.taps[t as usize][1])
            }
            ScSource::Mod(i) if (i as usize) < NUM_MOD_SOURCES => Key::Level(self.mod_vals[i as usize]),
            ScSource::Track(i) if (i as usize) < NUM_TRACK_TAPS => {
                Key::Audio(self.track_taps[i as usize][0], self.track_taps[i as usize][1])
            }
            _ => Key::Audio(0.0, 0.0),
        }
    }
}

/// Dynamics modules whose TARGET 0 feeds the level detector in FOLLOW.
#[inline(always)]
pub fn keys_detector(m: usize) -> bool {
    m == crate::fx::M_COMP as usize || m == crate::fx::M_OTT as usize
}

/// Param driven by TARGET 1 per module: drive, detune, depth, feedback, depth, depth, depth,
/// size, threshold, mid gain, shift, cutoff, width.
pub const PARAM_TARGET: [u32; SC_MODULES] = [272, 277, 281, 285, 1442, 1447, 1452, 1456, 1461, 1473, 1481, 2127, 2142];

/// Matrix sources the sidechain reads, from the voice the FX matrix follows; signed sources (pitch
/// bend, MPE X, oscillator outputs) are folded around their centre so every key is 0..1.
#[inline(always)]
pub(crate) fn sc_mod_values(dst: &mut [f32; NUM_MOD_SOURCES], mask: u128, c: &crate::SourceCtx) {
    let mut m = mask;
    while m != 0 {
        let i = m.trailing_zeros() as usize;
        m &= m - 1;
        let src = crate::modulation::ModSource::from_u8(i as u8);
        let v = crate::source_value(src, c, 0);
        dst[i] = if src.is_bipolar() {
            (2.0 * v - 1.0).abs()
        } else {
            v.abs().min(1.0)
        };
    }
}

impl crate::BassSynthEngine {
    /// Per-block bookkeeping (no signal): matrix-driven sidechain params start from their base
    /// value, LFOs used as keys run every sample, the dynamic EQ learns its band sources.
    /// Returns the audio taps and matrix sources to capture this block.
    pub(crate) fn sc_begin_block(&mut self, dests: &[(u32, crate::FxDest)], lfo_used: &mut [bool]) -> (u32, u128) {
        let sc = &mut self.fx.sc;
        let modded = dests.iter().any(|(id, _)| (SC_ID_BASE..=SC_ID_END).contains(id));
        if modded || sc.modded {
            sc.live = sc.base;
        }
        sc.modded = modded;
        sc.bpm = self.bpm;
        let mut m = sc.mod_mask;
        while m != 0 {
            let i = m.trailing_zeros();
            m &= m - 1;
            if let Some(l) = crate::modulation::ModSource::from_u8(i as u8).kind().lfo() {
                lfo_used[l] = true;
            }
        }
        let mut listen = 0u8;
        for b in 0..SC_EQ_BANDS {
            self.eq.sc_src[b] = sc.live[SC_EQ_SRC + b] as u8;
            if sc.live[SC_EQ_LISTEN + b] >= 0.5 {
                listen |= 1 << b;
            }
        }
        self.eq.sc_listen = listen;
        if !sc.any() {
            return (0, 0);
        }
        (sc.tap_mask, sc.mod_mask)
    }

    /// This sample's key for every dynamic EQ band with its own source; the previous module
    /// of the EQ is the FX rack.
    #[inline(always)]
    pub(crate) fn sc_eq_keys(&mut self, in_l: f32, in_r: f32, fx_l: f32, fx_r: f32) {
        for b in 0..SC_EQ_BANDS {
            let src = self.eq.sc_src[b];
            if src == SRC_INTERNAL {
                continue;
            }
            match self.fx.sc.key(src, (in_l, in_r), (fx_l, fx_r)) {
                Key::Audio(l, r) => {
                    self.eq.sc_key[b] = [l, r];
                    self.eq.sc_level[b] = false;
                }
                Key::Level(v) => {
                    self.eq.sc_key[b] = [v, v];
                    self.eq.sc_level[b] = true;
                }
            }
        }
    }
}

pub const SC_TELE_BASE: usize = 864;

impl crate::BassSynthEngine {
    /// [864 + 3m]: sidechain gain dB of FX module m (<= 0 ducks; 0 when off),
    /// [865 + 3m]: key level dB (-120 when off), [866 + 3m]: curve position 0..1 in LOOP /
    /// TRIGGER (-1 otherwise), plus 2 while the TRIG light is lit.
    pub(crate) fn sc_write_telemetry(&self, dst: &mut [f32]) {
        let sc = &self.fx.sc;
        for m in 0..SC_MODULES {
            let t = &mut dst[SC_TELE_BASE + 3 * m..SC_TELE_BASE + 3 * m + 3];
            if sc.active & (1 << m) == 0 {
                t.copy_from_slice(&[0.0, -120.0, -1.0]);
                continue;
            }
            let u = &sc.units[m];
            t[0] = self.fx.sc_gain_db(m);
            t[1] = 20.0 * u.meter.max(1e-6).log10();
            t[2] = u.pos + if u.flash > 0.0 { 2.0 } else { 0.0 };
        }
    }
}

impl crate::BassSynthEngine {
    /// Gain in dB that module `m`'s LOOP / TRIGGER cycle applies at `out.len()` evenly spaced positions.
    pub fn sc_curve(&self, m: usize, out: &mut [f32]) {
        let prm = self.fx.sc.module(m.min(SC_MODULES - 1));
        let n = out.len().max(2) - 1;
        for (i, o) in out.iter_mut().enumerate() {
            let k = curve_k(&prm, i as f32 / n as f32);
            *o = 20.0 * duck_gain(prm[F_AMOUNT], k).abs().max(1e-6).log10();
        }
    }
}

impl crate::BassSynthEngine {
    /// Note of the newest sounding voice for FX key tracking (else the last played pitch).
    pub(crate) fn fx_note(&self) -> f32 {
        match self.voices.iter().filter(|v| v.active).max_by_key(|v| v.age) {
            Some(v) => v.current_midi,
            None => 69.0 + 12.0 * (self.last_pitch_hz.max(1.0) / 440.0).log2(),
        }
    }
}

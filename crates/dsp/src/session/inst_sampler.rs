//! SAMPLER instrument: one sample played in CLASSIC, ONE-SHOT or SLICE mode.
//!
//! Positions are kept in display frames: with REVERSE on, display frame `x` reads physical frame `n - 1 - x`.

use super::clips::{AudioClip, Note, WarpMarker, WarpMode};
use super::pool::{Sample, SamplePool};
use super::PPQN;
use crate::math::{db_to_lin, flush_denormal};
use core::f32::consts::{FRAC_PI_2, PI, TAU};

pub const MAX_VOICES: usize = 32;
const PHYS_VOICES: usize = MAX_VOICES + 8;
/// Voices that can stretch at once in the granular and spectral warp modes (others play as BEATS).
pub const WARP_STRETCHERS: usize = 2;
pub const MAX_SLICES: usize = 128;
pub const MAX_TRANSIENT_SLICES: usize = 64;
pub const SLICE_BASE_NOTE: u8 = 36;
pub const NUM_FIELDS: usize = 80;
const STEAL_S: f32 = 0.005;
const CTRL: u32 = 8;
const SNAP_RANGE: usize = 4096;
const FORMAT: u32 = 1;

pub mod field {
    pub const MODE: u32 = 0;
    pub const START: u32 = 1;
    pub const END: u32 = 2;
    pub const LOOP_ON: u32 = 3;
    pub const LOOP_LEN: u32 = 4;
    pub const LOOP_XFADE: u32 = 5;
    pub const SNAP: u32 = 6;
    pub const GAIN: u32 = 7;
    pub const VOLUME: u32 = 8;
    pub const VEL_VOL: u32 = 9;
    pub const PAN: u32 = 10;
    pub const SPREAD: u32 = 11;
    pub const TRANSPOSE: u32 = 12;
    pub const DETUNE: u32 = 13;
    pub const BEND: u32 = 14;
    pub const VOICES: u32 = 15;
    pub const RETRIG: u32 = 16;
    pub const GLIDE_MODE: u32 = 17;
    pub const GLIDE_TIME: u32 = 18;
    pub const REVERSE: u32 = 19;
    pub const FILTER_ON: u32 = 20;
    pub const FILTER_TYPE: u32 = 21;
    pub const FILTER_SLOPE: u32 = 22;
    pub const FILTER_FREQ: u32 = 23;
    pub const FILTER_RES: u32 = 24;
    pub const FILTER_DRIVE: u32 = 25;
    pub const FILTER_VEL: u32 = 26;
    pub const FILTER_KEY: u32 = 27;
    pub const FENV_AMT: u32 = 28;
    pub const FENV_A: u32 = 29;
    pub const FENV_D: u32 = 30;
    pub const FENV_S: u32 = 31;
    pub const FENV_R: u32 = 32;
    pub const AENV_A: u32 = 33;
    pub const AENV_D: u32 = 34;
    pub const AENV_S: u32 = 35;
    pub const AENV_R: u32 = 36;
    pub const PENV_AMT: u32 = 37;
    pub const PENV_A: u32 = 38;
    pub const PENV_D: u32 = 39;
    pub const PENV_S: u32 = 40;
    pub const PENV_R: u32 = 41;
    pub const LFO_SHAPE: u32 = 42;
    pub const LFO_SYNC: u32 = 43;
    pub const LFO_RATE: u32 = 44;
    pub const LFO_DIV: u32 = 45;
    pub const LFO_ATTACK: u32 = 46;
    pub const LFO_RETRIG: u32 = 47;
    pub const LFO_OFFSET: u32 = 48;
    pub const LFO_KEY: u32 = 49;
    pub const LFO_VOL: u32 = 50;
    pub const LFO_PITCH: u32 = 51;
    pub const LFO_PAN: u32 = 52;
    pub const LFO_FILTER: u32 = 53;
    pub const WARP: u32 = 54;
    pub const WARP_MODE: u32 = 55;
    pub const WARP_BEATS: u32 = 56;
    pub const GATE: u32 = 57;
    pub const FADE_IN: u32 = 58;
    pub const FADE_OUT: u32 = 59;
    pub const SLICE_METHOD: u32 = 60;
    pub const SLICE_SENS: u32 = 61;
    pub const SLICE_DIV: u32 = 62;
    pub const SLICE_REGIONS: u32 = 63;
    pub const SLICE_PLAY: u32 = 64;
    pub const ROOT: u32 = 65;
    pub const CMD_WARP_X2: u32 = 66;
    pub const CMD_WARP_HALF: u32 = 67;
    pub const FRAMES: u32 = 70;
    pub const RATE: u32 = 71;
    pub const REGION_START_FRAME: u32 = 72;
    pub const REGION_END_FRAME: u32 = 73;
    pub const LOOP_START_FRAME: u32 = 74;
    pub const ACTIVE_VOICES: u32 = 75;
    pub const SLICE_COUNT: u32 = 76;
    pub const ORIGINAL_BPM: u32 = 77;
}

pub const MODE_CLASSIC: u32 = 0;
pub const MODE_ONESHOT: u32 = 1;
pub const MODE_SLICE: u32 = 2;
pub const SLICE_TRANSIENT: u32 = 0;
pub const SLICE_BEAT: u32 = 1;
pub const SLICE_REGION: u32 = 2;
pub const SLICE_MANUAL: u32 = 3;
pub const PLAY_MONO: u32 = 0;
pub const PLAY_POLY: u32 = 1;
pub const PLAY_THRU: u32 = 2;

/// Beats per LFO cycle for LFO_DIV.
pub const LFO_DIVS: [f32; 13] = [
    32.0,
    16.0,
    8.0,
    4.0,
    2.0,
    1.0,
    0.5,
    0.25,
    0.125,
    0.0625,
    2.0 / 3.0,
    1.0 / 3.0,
    1.0 / 6.0,
];
/// Beats per slice for SLICE_DIV.
pub const SLICE_DIVS: [f64; 7] = [0.25, 0.5, 1.0, 2.0, 4.0, 8.0, 16.0];

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Value,
    Int,
    Command,
    ReadOnly,
}

/// (min, max, default, kind) for a field id.
fn spec(f: u32) -> Option<(f32, f32, f32, Kind)> {
    use field::*;
    use Kind::*;
    Some(match f {
        MODE => (0.0, 2.0, 0.0, Int),
        START => (0.0, 1.0, 0.0, Value),
        END => (0.0, 1.0, 1.0, Value),
        LOOP_ON => (0.0, 1.0, 0.0, Int),
        LOOP_LEN => (0.0, 1.0, 1.0, Value),
        LOOP_XFADE => (0.0, 1.0, 0.0, Value),
        SNAP => (0.0, 1.0, 0.0, Int),
        GAIN => (-70.0, 24.0, 0.0, Value),
        VOLUME => (-70.0, 6.0, 0.0, Value),
        VEL_VOL => (0.0, 1.0, 0.35, Value),
        PAN => (-1.0, 1.0, 0.0, Value),
        SPREAD => (0.0, 1.0, 0.0, Value),
        TRANSPOSE => (-48.0, 48.0, 0.0, Int),
        DETUNE => (-50.0, 50.0, 0.0, Value),
        BEND => (-5.0, 5.0, 0.0, Value),
        VOICES => (1.0, 32.0, 6.0, Int),
        RETRIG => (0.0, 1.0, 0.0, Int),
        GLIDE_MODE => (0.0, 2.0, 0.0, Int),
        GLIDE_TIME => (0.0, 5.0, 0.05, Value),
        REVERSE => (0.0, 1.0, 0.0, Int),
        FILTER_ON => (0.0, 1.0, 0.0, Int),
        FILTER_TYPE => (0.0, 3.0, 0.0, Int),
        FILTER_SLOPE => (0.0, 1.0, 0.0, Int),
        FILTER_FREQ => (20.0, 20_000.0, 20_000.0, Value),
        FILTER_RES => (0.0, 1.0, 0.0, Value),
        FILTER_DRIVE => (0.0, 24.0, 0.0, Value),
        FILTER_VEL => (-48.0, 48.0, 0.0, Value),
        FILTER_KEY => (0.0, 1.0, 0.0, Value),
        FENV_AMT => (-72.0, 72.0, 0.0, Value),
        FENV_A => (0.0, 20.0, 0.001, Value),
        FENV_D => (0.0, 20.0, 0.6, Value),
        FENV_S => (0.0, 1.0, 0.0, Value),
        FENV_R => (0.0, 20.0, 0.05, Value),
        AENV_A => (0.0, 20.0, 0.001, Value),
        AENV_D => (0.0, 20.0, 0.6, Value),
        AENV_S => (0.0, 1.0, 1.0, Value),
        AENV_R => (0.0, 20.0, 0.05, Value),
        PENV_AMT => (-48.0, 48.0, 0.0, Value),
        PENV_A => (0.0, 20.0, 0.001, Value),
        PENV_D => (0.0, 20.0, 0.2, Value),
        PENV_S => (0.0, 1.0, 0.0, Value),
        PENV_R => (0.0, 20.0, 0.05, Value),
        LFO_SHAPE => (0.0, 5.0, 0.0, Int),
        LFO_SYNC => (0.0, 1.0, 0.0, Int),
        LFO_RATE => (0.01, 30.0, 1.0, Value),
        LFO_DIV => (0.0, 12.0, 5.0, Int),
        LFO_ATTACK => (0.0, 10.0, 0.0, Value),
        LFO_RETRIG => (0.0, 1.0, 1.0, Int),
        LFO_OFFSET => (0.0, 1.0, 0.0, Value),
        LFO_KEY => (0.0, 1.0, 0.0, Value),
        LFO_VOL => (0.0, 1.0, 0.0, Value),
        LFO_PITCH => (0.0, 24.0, 0.0, Value),
        LFO_PAN => (0.0, 1.0, 0.0, Value),
        LFO_FILTER => (0.0, 72.0, 0.0, Value),
        WARP => (0.0, 1.0, 0.0, Int),
        WARP_MODE => (0.0, 5.0, 1.0, Int),
        WARP_BEATS => (0.25, 1024.0, 4.0, Value),
        GATE => (0.0, 1.0, 0.0, Int),
        FADE_IN => (0.0, 2.0, 0.0, Value),
        FADE_OUT => (0.0, 2.0, 0.05, Value),
        SLICE_METHOD => (0.0, 3.0, 0.0, Int),
        SLICE_SENS => (0.0, 1.0, 0.5, Value),
        SLICE_DIV => (0.0, 6.0, 2.0, Int),
        SLICE_REGIONS => (2.0, 64.0, 8.0, Int),
        SLICE_PLAY => (0.0, 2.0, 0.0, Int),
        ROOT => (0.0, 127.0, 60.0, Int),
        CMD_WARP_X2 | CMD_WARP_HALF => (0.0, 0.0, 0.0, Command),
        FRAMES..=ORIGINAL_BPM => (0.0, 0.0, 0.0, ReadOnly),
        _ => return None,
    })
}

/// A slice as a DRUM KIT pad: region of the physical sample as fractions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KitSlice {
    pub note: u8,
    pub sample: i32,
    pub start: f32,
    pub end: f32,
    pub reverse: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Stage {
    #[default]
    Off,
    Attack,
    Decay,
    Sustain,
    Release,
}

#[derive(Clone, Copy, Debug, Default)]
struct Env {
    stage: Stage,
    level: f32,
    rel_step: f32,
}

impl Env {
    fn start(&mut self) {
        self.stage = Stage::Attack;
    }

    fn release(&mut self, r: f32, sr: f32) {
        if self.stage != Stage::Off {
            self.stage = Stage::Release;
            self.rel_step = self.level.max(1e-6) / (r * sr).max(1.0);
        }
    }

    #[inline]
    fn tick(&mut self, a: f32, d: f32, s: f32, sr: f32) -> f32 {
        match self.stage {
            Stage::Attack => {
                self.level += 1.0 / (a * sr).max(1.0);
                if self.level >= 1.0 {
                    self.level = 1.0;
                    self.stage = Stage::Decay;
                }
            }
            Stage::Decay => {
                self.level -= (1.0 - s) / (d * sr).max(1.0);
                if self.level <= s {
                    self.level = s;
                    self.stage = Stage::Sustain;
                }
            }
            Stage::Sustain => self.level = s,
            Stage::Release => {
                self.level -= self.rel_step;
                if self.level <= 0.0 {
                    self.level = 0.0;
                    self.stage = Stage::Off;
                }
            }
            Stage::Off => {}
        }
        self.level
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Voice {
    on: bool,
    note: u8,
    held: bool,
    vel: f32,
    age: u64,
    elapsed: u32,
    /// Fade-envelope playback (ONE-SHOT and SLICE) instead of the amp ADSR.
    faded: bool,
    gate: bool,
    pos: f64,
    pos_b: f64,
    lo: f64,
    hi: f64,
    loop_on: bool,
    ll: f64,
    lh: f64,
    xf: f64,
    warp: bool,
    wbeat: f64,
    wend: f64,
    wll: f64,
    /// Stretcher slot in the granular and spectral warp modes.
    wslot: u8,
    pitch: f32,
    target: f32,
    glide_step: f32,
    spread: f32,
    amp: Env,
    fenv: Env,
    penv: Env,
    rel: f32,
    rel_step: f32,
    kill: f32,
    kill_step: f32,
    lfo_ph: f32,
    rnd: f32,
    rng: u32,
    ic: [[[f32; 2]; 2]; 2],
    fg: f32,
    fk: f32,
    ctr: u32,
}

impl Voice {
    #[inline]
    fn stealing(&self) -> bool {
        self.kill_step > 0.0
    }

    fn steal(&mut self, sr: f32) {
        if self.on && self.kill_step == 0.0 {
            self.kill = 1.0;
            self.kill_step = 1.0 / (STEAL_S * sr);
        }
    }
}

pub struct InstSampler {
    pub sample: i32,
    sr: f32,
    p: [f32; NUM_FIELDS],
    voices: [Voice; PHYS_VOICES],
    age: u64,
    frames: f64,
    rate: f32,
    /// Display-frame region (start, end, loop start) after snapping.
    reg: (f64, f64, f64),
    slices: Vec<f64>,
    dirty: bool,
    warp: AudioClip,
    /// Stretchers for voices in the granular and spectral warp modes.
    wpool: super::warp::WarpPool,
    held: Vec<u8>,
    last_pitch: Option<f32>,
    free_ph: f32,
    bpm: f32,
    seed: u32,
}

#[inline]
fn pan_gains(pan: f32) -> (f32, f32) {
    let p = pan.clamp(-1.0, 1.0);
    ((1.0 - p).min(1.0), (1.0 + p).min(1.0))
}

#[inline]
fn phys(rev: bool, n: f64, x: f64) -> f64 {
    if rev {
        n - 1.0 - x
    } else {
        x
    }
}

#[inline]
fn rd(s: &Sample, rev: bool, n: f64, x: f64) -> (f32, f32) {
    s.read2(phys(rev, n, x))
}

/// Left channel sample at display frame `i` (no interpolation).
#[inline]
fn left(s: &Sample, rev: bool, i: usize) -> f32 {
    let n = s.frames();
    if i >= n {
        return 0.0;
    }
    s.ch[0][if rev { n - 1 - i } else { i }]
}

#[inline]
fn mono(s: &Sample, rev: bool, i: usize) -> f32 {
    let n = s.frames();
    if i >= n {
        return 0.0;
    }
    let j = if rev { n - 1 - i } else { i };
    if s.stereo {
        0.5 * (s.ch[0][j] + s.ch[1][j])
    } else {
        s.ch[0][j]
    }
}

/// Nearest frame to `x` where the left channel changes sign, within SNAP_RANGE; `x` if none.
fn snap_zero(s: &Sample, rev: bool, x: f64) -> f64 {
    let n = s.frames();
    let i0 = (x.max(0.0) as usize).min(n.saturating_sub(1));
    let cross = |i: usize| i + 1 < n && i > 0 && (left(s, rev, i - 1) <= 0.0) != (left(s, rev, i) <= 0.0);
    if i0 >= n {
        return x;
    }
    for d in 0..SNAP_RANGE {
        if i0 + d < n && cross(i0 + d) {
            return (i0 + d) as f64;
        }
        if d <= i0 && cross(i0 - d) {
            return (i0 - d) as f64;
        }
    }
    x
}

/// Onsets in display frames `lo..hi`: a rise of short-term energy over the recent level.
/// Returns at most `max` onsets (strongest kept), sorted, excluding ones too close to `lo`.
pub fn detect_onsets(s: &Sample, rev: bool, lo: f64, hi: f64, sens: f32, max: usize) -> Vec<f64> {
    const HOP: usize = 256;
    let sens = sens.clamp(0.0, 1.0) as f64;
    let n = s.frames();
    let a = (lo.max(0.0) as usize).min(n);
    let b = (hi.max(0.0) as usize).min(n);
    if b <= a + HOP {
        return Vec::new();
    }
    let hops = (b - a) / HOP;
    let mut energy = Vec::with_capacity(hops);
    let mut peak = 0.0_f64;
    for h in 0..hops {
        let mut e = 0.0_f64;
        for i in a + h * HOP..a + (h + 1) * HOP {
            let x = mono(s, rev, i) as f64;
            e += x * x;
        }
        e /= HOP as f64;
        peak = peak.max(e);
        energy.push(e);
    }
    if peak <= 1e-12 {
        return Vec::new();
    }
    let ratio = 1.3 + (1.0 - sens) * 6.0;
    let floor = peak * 10f64.powf(-(1.0 + sens * 4.0));
    let min_gap = (s.rate as f64 * (0.02 + (1.0 - sens) * 0.1)) as usize;
    let mut found: Vec<(f64, f64)> = Vec::new();
    let (mut slow, mut prev) = (0.0_f64, 0.0_f64);
    let mut last: Option<usize> = None;
    for (h, &e) in energy.iter().enumerate() {
        let rising = e > prev * ratio && e > slow * ratio && e > floor;
        let i = a + h * HOP;
        if rising && last.map_or(true, |l| i - l >= min_gap) {
            let mut hp = 0.0_f32;
            for j in i..i + HOP {
                hp = hp.max(mono(s, rev, j).abs());
            }
            let mut at = i;
            for j in i..i + HOP {
                if mono(s, rev, j).abs() >= 0.3 * hp {
                    at = j;
                    break;
                }
            }
            last = Some(i);
            if at >= a + min_gap.min(HOP) {
                found.push((at as f64, e - prev));
            }
        }
        slow = slow * 0.8 + e * 0.2;
        prev = e;
    }
    if found.len() > max {
        found.sort_by(|x, y| y.1.total_cmp(&x.1));
        found.truncate(max);
    }
    let mut out: Vec<f64> = found.into_iter().map(|f| f.0).collect();
    out.sort_by(f64::total_cmp);
    out
}

#[inline]
fn lfo_wave(shape: u32, ph: f32, rnd: f32) -> f32 {
    match shape {
        0 => (TAU * ph).sin(),
        1 => {
            if ph < 0.5 {
                1.0
            } else {
                -1.0
            }
        }
        2 => 1.0 - 4.0 * (ph - 0.5).abs(),
        3 => 1.0 - 2.0 * ph,
        4 => 2.0 * ph - 1.0,
        _ => rnd,
    }
}

#[inline]
fn xorshift(s: &mut u32) -> f32 {
    let mut x = *s;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *s = x;
    (x as f32 / u32::MAX as f32) * 2.0 - 1.0
}

#[inline]
fn svf(ic: &mut [f32; 2], x: f32, g: f32, k: f32, ty: u32) -> f32 {
    let a1 = 1.0 / (1.0 + g * (g + k));
    let a2 = g * a1;
    let a3 = g * a2;
    let v3 = x - ic[1];
    let v1 = a1 * ic[0] + a2 * v3;
    let v2 = ic[1] + a2 * ic[0] + a3 * v3;
    ic[0] = flush_denormal(2.0 * v1 - ic[0]);
    ic[1] = flush_denormal(2.0 * v2 - ic[1]);
    match ty {
        0 => v2,
        1 => x - k * v1 - v2,
        2 => v1,
        _ => x - k * v1,
    }
}

/// Display curve of the sampler filter at its base settings: dB at `freqs` for type `ty`
/// (0 LP, 1 HP, 2 BP, 3 notch), one or two stages, cutoff `freq` Hz and resonance 0..1. Exact for
/// the TPT state-variable filter `svf` (the bilinear transform of the analog prototype).
pub fn filter_curve_db(ty: u32, slope24: bool, freq: f32, res: f32, sr: f32, freqs: &[f32], out: &mut [f32]) {
    let hz = freq.clamp(20.0, 0.45 * sr) as f64;
    let sr = sr as f64;
    let g = (std::f64::consts::PI * hz / sr).tan();
    let k = (2.0 - 1.96 * res.clamp(0.0, 1.0)) as f64;
    for (o, &f) in out.iter_mut().zip(freqs) {
        let w = (std::f64::consts::PI * (f as f64).min(0.4999 * sr) / sr).tan() / g;
        let (dr, di) = (1.0 - w * w, k * w);
        let (nr, ni) = match ty {
            0 => (1.0, 0.0),
            1 => (-w * w, 0.0),
            2 => (0.0, w),
            _ => (1.0 - w * w, 0.0),
        };
        let mag = ((nr * nr + ni * ni) / (dr * dr + di * di).max(1e-24)).sqrt();
        let db = 20.0 * mag.max(1e-6).log10();
        *o = (if slope24 { 2.0 * db } else { db }) as f32;
    }
}

impl InstSampler {
    pub fn new(sr: f32) -> Self {
        let mut p = [0.0; NUM_FIELDS];
        for (i, v) in p.iter_mut().enumerate() {
            if let Some((_, _, d, _)) = spec(i as u32) {
                *v = d;
            }
        }
        Self {
            sample: -1,
            sr: if sr > 0.0 { sr } else { 48_000.0 },
            p,
            voices: [Voice::default(); PHYS_VOICES],
            age: 0,
            frames: 0.0,
            rate: 48_000.0,
            reg: (0.0, 0.0, 0.0),
            slices: Vec::with_capacity(MAX_SLICES),
            dirty: true,
            warp: AudioClip::new(-1),
            wpool: super::warp::WarpPool::default(),
            held: Vec::with_capacity(128),
            last_pitch: None,
            free_ph: 0.0,
            bpm: 120.0,
            seed: 0x9e37_79b9,
        }
    }

    pub fn set_sample_rate(&mut self, sr: f32) {
        if sr > 0.0 {
            self.sr = sr;
        }
    }

    /// Warp settings and markers (in display frames).
    pub fn warp_clip(&self) -> &AudioClip {
        &self.warp
    }

    pub fn warp_clip_mut(&mut self) -> &mut AudioClip {
        &mut self.warp
    }

    /// After a warp setting changed: stretchers for the granular and spectral modes, the mode field.
    pub fn warp_changed(&mut self, _bpm: f32, sr: f32) {
        self.p[field::WARP_MODE as usize] = self.warp.mode as u32 as f32;
        if super::stretch::is_stretch_mode(self.warp.mode) {
            self.wpool.ensure(WARP_STRETCHERS, sr);
        }
    }

    /// After the markers changed directly: the beat count field and beat slices follow.
    pub fn warp_markers_changed(&mut self) {
        if self.warp.markers.len() >= 2 {
            let span = self.warp.beat_end - self.warp.beat_start;
            self.p[field::WARP_BEATS as usize] = span.clamp(0.25, 1024.0) as f32;
        }
        if self.pi(field::SLICE_METHOD) == SLICE_BEAT {
            self.dirty = true;
        }
    }

    #[inline]
    pub fn pf(&self, f: u32) -> f32 {
        self.p[f as usize]
    }

    #[inline]
    fn pi(&self, f: u32) -> u32 {
        self.p[f as usize] as u32
    }

    #[inline]
    fn on(&self, f: u32) -> bool {
        self.p[f as usize] >= 0.5
    }

    /// Loads pool sample `id`; resets warp markers and slices, keeps the parameters.
    pub fn set_sample(&mut self, id: i32, pool: &SamplePool) {
        self.panic();
        self.sample = id;
        let mut w = AudioClip::new(id);
        w.copy_settings(&self.warp);
        self.warp = w;
        self.slices.clear();
        self.dirty = true;
        if let Some(s) = pool.get(id) {
            self.frames = s.frames() as f64;
            self.rate = s.rate;
            let beats = self.frames / s.rate as f64 * self.bpm.max(1.0) as f64 / 60.0;
            self.p[field::WARP_BEATS as usize] = beats.clamp(0.25, 1024.0) as f32;
            self.warp_as_beats(beats.clamp(0.25, 1024.0));
            self.update_region(Some(s));
        } else {
            self.frames = 0.0;
            self.reg = (0.0, 0.0, 0.0);
        }
    }

    fn update_region(&mut self, s: Option<&Sample>) {
        let n = self.frames;
        let mut lo = (self.pf(field::START) as f64 * n).floor();
        let mut hi = (self.pf(field::END) as f64 * n).floor();
        if hi < lo {
            core::mem::swap(&mut lo, &mut hi);
        }
        let rev = self.on(field::REVERSE);
        if let (true, Some(s)) = (self.on(field::SNAP), s) {
            lo = snap_zero(s, rev, lo);
            hi = snap_zero(s, rev, hi).max(lo);
        }
        let mut ll = (hi - self.pf(field::LOOP_LEN) as f64 * (hi - lo)).floor().clamp(lo, hi);
        if let (true, Some(s)) = (self.on(field::SNAP), s) {
            ll = snap_zero(s, rev, ll).clamp(lo, hi);
        }
        self.reg = (lo, hi, ll);
    }

    pub fn set(&mut self, f: u32, v: f32) -> bool {
        let Some((lo, hi, _, kind)) = spec(f) else { return false };
        if !v.is_finite() {
            return false;
        }
        match kind {
            Kind::ReadOnly => return false,
            Kind::Command => {
                match f {
                    field::CMD_WARP_X2 => self.warp_scale(2.0),
                    _ => self.warp_scale(0.5),
                }
                return true;
            }
            _ => {}
        }
        let v = if kind == Kind::Int { v.round() } else { v }.clamp(lo, hi);
        let old = self.p[f as usize];
        self.p[f as usize] = v;
        use field::*;
        match f {
            START | END | SNAP | LOOP_LEN => {
                self.update_region(None);
                if matches!(f, START | END) && self.pi(SLICE_METHOD) != SLICE_MANUAL {
                    self.dirty = true;
                }
            }
            REVERSE => {
                if (old >= 0.5) != (v >= 0.5) {
                    self.panic();
                    let n = self.frames;
                    for x in &mut self.slices {
                        *x = (n - *x).max(0.0);
                    }
                    self.slices.sort_by(f64::total_cmp);
                    self.update_region(None);
                    if self.pi(SLICE_METHOD) != SLICE_MANUAL {
                        self.dirty = true;
                    }
                }
            }
            SLICE_METHOD | SLICE_SENS | SLICE_DIV | SLICE_REGIONS => {
                if self.pi(SLICE_METHOD) != SLICE_MANUAL {
                    self.dirty = true;
                }
            }
            WARP => {
                if v >= 0.5 && self.warp.markers.len() < 2 && self.frames > 0.0 {
                    let beats = self.frames / self.rate as f64 * self.bpm.max(1.0) as f64 / 60.0;
                    self.warp_as_beats(beats.clamp(0.25, 1024.0));
                }
                if self.pi(SLICE_METHOD) == SLICE_BEAT {
                    self.dirty = true;
                }
            }
            WARP_MODE => {
                self.warp.mode = WarpMode::from_u32(v as u32);
                if super::stretch::is_stretch_mode(self.warp.mode) {
                    self.wpool.ensure(WARP_STRETCHERS, self.sr);
                }
            }
            WARP_BEATS => self.warp_as_beats(v as f64),
            MODE => {
                if old != v {
                    self.all_off();
                }
            }
            _ => {}
        }
        true
    }

    pub fn get(&self, f: u32) -> f32 {
        use field::*;
        match f {
            FRAMES => self.frames as f32,
            RATE => self.rate,
            REGION_START_FRAME => self.reg.0 as f32,
            REGION_END_FRAME => self.reg.1 as f32,
            LOOP_START_FRAME => self.reg.2 as f32,
            ACTIVE_VOICES => self.active_voices() as f32,
            SLICE_COUNT => self.playable().len() as f32,
            ORIGINAL_BPM => self.original_bpm() as f32,
            WARP_BEATS => self.warp_span() as f32,
            CMD_WARP_X2 | CMD_WARP_HALF => 0.0,
            _ => self.p.get(f as usize).copied().unwrap_or(0.0),
        }
    }

    fn warp_span(&self) -> f64 {
        if self.warp.markers.len() < 2 {
            return self.pf(field::WARP_BEATS) as f64;
        }
        self.warp.beat_end - self.warp.beat_start
    }

    fn original_bpm(&self) -> f64 {
        let m = &self.warp.markers;
        if !self.on(field::WARP) || m.len() < 2 || !(self.rate > 0.0) {
            return 0.0;
        }
        let (a, b) = (m[0], m[m.len() - 1]);
        (b.beat - a.beat) * 60.0 / ((b.sample - a.sample) / self.rate as f64)
    }

    /// Warp markers spanning the whole sample as `beats` beats.
    pub fn warp_as_beats(&mut self, beats: f64) {
        if !(beats > 0.0) || !(self.frames >= 2.0) {
            return;
        }
        self.warp.markers.clear();
        self.warp.markers.push(WarpMarker { sample: 0.0, beat: 0.0 });
        self.warp.markers.push(WarpMarker {
            sample: self.frames,
            beat: beats,
        });
        self.warp.beat_start = 0.0;
        self.warp.beat_end = beats;
        self.warp.rebuild_slices();
        self.p[field::WARP_BEATS as usize] = beats.clamp(0.25, 1024.0) as f32;
        if self.pi(field::SLICE_METHOD) == SLICE_BEAT {
            self.dirty = true;
        }
    }

    /// Scales the warped span: 2.0 doubles the derived tempo (x2), 0.5 halves it (/2).
    pub fn warp_scale(&mut self, k: f64) {
        let span = self.warp_span() * k;
        if span >= 0.25 && span <= 1024.0 {
            self.warp.scale_tempo(k);
            self.p[field::WARP_BEATS as usize] = span as f32;
            if self.pi(field::SLICE_METHOD) == SLICE_BEAT {
                self.dirty = true;
            }
        }
    }

    /// Refreshes the sample length, the snapped region and stale slices; call after `set`.
    pub fn prepare(&mut self, pool: &SamplePool, bpm: f32) {
        if bpm > 0.0 {
            self.bpm = bpm;
        }
        let Some(s) = pool.get(self.sample) else { return };
        self.frames = s.frames() as f64;
        self.rate = s.rate;
        self.update_region(Some(s));
        if self.dirty {
            self.analyse(pool, bpm);
        }
    }

    // ---------------------------------------------------------------- slices

    /// Indices of slice markers inside the region (`slices[a..b]`).
    fn playable(&self) -> &[f64] {
        let (lo, hi, _) = self.reg;
        let a = self.slices.partition_point(|&x| x < lo);
        let b = self.slices.partition_point(|&x| x < hi);
        &self.slices[a..b.max(a)]
    }

    pub fn slices(&self) -> &[f64] {
        &self.slices
    }

    fn to_manual(&mut self) {
        self.p[field::SLICE_METHOD as usize] = SLICE_MANUAL as f32;
        self.dirty = false;
    }

    fn sanitize_slices(&mut self) {
        let n = self.frames.max(0.0);
        self.slices.retain(|x| x.is_finite());
        for x in &mut self.slices {
            *x = x.clamp(0.0, n).floor();
        }
        self.slices.sort_by(f64::total_cmp);
        self.slices.dedup();
        self.slices.truncate(MAX_SLICES);
    }

    /// Replaces the slice markers (display frames); switches to MANUAL. Returns the count kept.
    pub fn set_slices(&mut self, frames: &[f32]) -> usize {
        self.slices.clear();
        self.slices
            .extend(frames.iter().take(MAX_SLICES * 2).map(|&x| x as f64));
        self.sanitize_slices();
        self.to_manual();
        self.slices.len()
    }

    /// Adds a marker; returns its index or -1. Switches to MANUAL.
    pub fn add_slice(&mut self, frame: f64) -> i32 {
        if !frame.is_finite() || self.slices.len() >= MAX_SLICES {
            return -1;
        }
        let x = frame.clamp(0.0, self.frames.max(0.0)).floor();
        if self.slices.iter().any(|&s| s == x) {
            return -1;
        }
        let i = self.slices.partition_point(|&s| s < x);
        self.slices.insert(i, x);
        self.to_manual();
        i as i32
    }

    /// Moves marker `i`; false when out of range or past a neighbour. Switches to MANUAL.
    pub fn move_slice(&mut self, i: usize, frame: f64) -> bool {
        if i >= self.slices.len() || !frame.is_finite() {
            return false;
        }
        let x = frame.clamp(0.0, self.frames.max(0.0)).floor();
        if (i > 0 && x <= self.slices[i - 1]) || (i + 1 < self.slices.len() && x >= self.slices[i + 1]) {
            return false;
        }
        self.slices[i] = x;
        self.to_manual();
        true
    }

    pub fn remove_slice(&mut self, i: usize) -> bool {
        if i >= self.slices.len() {
            return false;
        }
        self.slices.remove(i);
        self.to_manual();
        true
    }

    pub fn needs_analysis(&self) -> bool {
        self.dirty && self.pi(field::SLICE_METHOD) != SLICE_MANUAL
    }

    /// Recomputes slice markers by the current method; returns the playable count.
    pub fn analyse(&mut self, pool: &SamplePool, bpm: f32) -> usize {
        if bpm > 0.0 {
            self.bpm = bpm;
        }
        self.dirty = false;
        let Some(s) = pool.get(self.sample) else {
            return 0;
        };
        self.frames = s.frames() as f64;
        self.rate = s.rate;
        self.update_region(Some(s));
        let (lo, hi, _) = self.reg;
        if !(hi > lo) {
            self.slices.clear();
            return 0;
        }
        let rev = self.on(field::REVERSE);
        match self.pi(field::SLICE_METHOD) {
            SLICE_TRANSIENT => {
                self.slices.clear();
                self.slices.push(lo);
                let on = detect_onsets(s, rev, lo, hi, self.pf(field::SLICE_SENS), MAX_TRANSIENT_SLICES - 1);
                self.slices.extend(on.into_iter().filter(|&x| x > lo && x < hi));
            }
            SLICE_BEAT => {
                self.slices.clear();
                let div = SLICE_DIVS[(self.pi(field::SLICE_DIV) as usize).min(SLICE_DIVS.len() - 1)];
                if self.on(field::WARP) && self.warp.markers.len() >= 2 {
                    let (b0, b1) = (self.warp.src_to_beat(lo), self.warp.src_to_beat(hi));
                    let mut k = 0.0;
                    while b0 + k * div < b1 - 1e-9 && self.slices.len() < MAX_SLICES {
                        self.slices.push(self.warp.beat_to_src(b0 + k * div).floor().max(lo));
                        k += 1.0;
                    }
                } else {
                    let fpb = self.rate as f64 * 60.0 / self.bpm.max(1.0) as f64;
                    let step = (div * fpb).max(1.0);
                    let mut x = lo;
                    while x < hi && self.slices.len() < MAX_SLICES {
                        self.slices.push(x.floor());
                        x += step;
                    }
                }
            }
            SLICE_REGION => {
                self.slices.clear();
                let k = self.pi(field::SLICE_REGIONS).clamp(2, 64) as usize;
                for i in 0..k {
                    self.slices.push((lo + (hi - lo) * i as f64 / k as f64).floor());
                }
            }
            _ => {}
        }
        self.sanitize_slices();
        self.playable().len()
    }

    /// One DRUM KIT pad per playable slice, notes from 36 upward.
    pub fn slices_to_kit(&self, pool: &SamplePool) -> Vec<KitSlice> {
        let Some(s) = pool.get(self.sample) else {
            return Vec::new();
        };
        let n = s.frames() as f64;
        let rev = self.on(field::REVERSE);
        let sl = self.playable();
        let hi = self.reg.1.min(n);
        let mut out = Vec::with_capacity(sl.len());
        for (i, &a) in sl.iter().enumerate() {
            let note = SLICE_BASE_NOTE as usize + i;
            if note > 127 {
                break;
            }
            let b = sl.get(i + 1).copied().unwrap_or(hi);
            let (x0, x1) = if rev { (n - b, n - a) } else { (a, b) };
            out.push(KitSlice {
                note: note as u8,
                sample: self.sample,
                start: (x0 / n) as f32,
                end: (x1 / n) as f32,
                reverse: rev,
            });
        }
        out
    }

    /// A MIDI clip that plays the slices in order at their original timing: (notes, length in ticks).
    pub fn slices_to_midi(&self, pool: &SamplePool, bpm: f32) -> (Vec<Note>, f64) {
        let Some(s) = pool.get(self.sample) else {
            return (Vec::new(), 0.0);
        };
        let (lo, hi, _) = self.reg;
        let warped = self.on(field::WARP) && self.warp.markers.len() >= 2;
        let bpm = if bpm > 0.0 { bpm } else { self.bpm } as f64;
        let beat = |x: f64| -> f64 {
            if warped {
                self.warp.src_to_beat(x) - self.warp.src_to_beat(lo)
            } else {
                (x - lo) / s.rate as f64 * bpm / 60.0
            }
        };
        let sl = self.playable();
        let mut notes = Vec::with_capacity(sl.len());
        for (i, &a) in sl.iter().enumerate() {
            let pitch = SLICE_BASE_NOTE as usize + i;
            if pitch > 127 {
                break;
            }
            let b = sl.get(i + 1).copied().unwrap_or(hi);
            let (t0, t1) = (beat(a) * PPQN, beat(b) * PPQN);
            if t1 > t0 {
                notes.push(Note {
                    start: t0,
                    len: t1 - t0,
                    pitch: pitch as u8,
                    vel: 1.0,
                    mute: false,
                    chance: 1.0,
                });
            }
        }
        (notes, beat(hi) * PPQN)
    }

    // ---------------------------------------------------------------- voices

    pub fn active_voices(&self) -> usize {
        self.voices.iter().filter(|v| v.on && !v.stealing()).count()
    }

    pub fn is_idle(&self) -> bool {
        !self.voices.iter().any(|v| v.on)
    }

    /// Writes one 0..1 display position per sounding voice; returns the count.
    pub fn voice_positions(&self, out: &mut [f32]) -> usize {
        if !(self.frames > 0.0) {
            return 0;
        }
        let mut k = 0;
        for v in self.voices.iter().filter(|v| v.on && !v.stealing()) {
            if k >= out.len() {
                break;
            }
            out[k] = (v.pos / self.frames).clamp(0.0, 1.0) as f32;
            k += 1;
        }
        k
    }

    pub fn panic(&mut self) {
        for v in &mut self.voices {
            v.on = false;
        }
        self.held.clear();
    }

    pub fn all_off(&mut self) {
        let sr = self.sr;
        for v in &mut self.voices {
            v.steal(sr);
        }
        self.held.clear();
    }

    fn slot(&self) -> usize {
        if let Some(i) = self.voices.iter().position(|v| !v.on) {
            return i;
        }
        let mut best: Option<usize> = None;
        for (i, v) in self.voices.iter().enumerate() {
            if v.stealing() && best.map_or(true, |b| v.age < self.voices[b].age) {
                best = Some(i);
            }
        }
        if let Some(b) = best {
            return b;
        }
        let mut b = 0;
        for i in 1..PHYS_VOICES {
            if self.voices[i].age < self.voices[b].age {
                b = i;
            }
        }
        b
    }

    fn limit_voices(&mut self, limit: usize) {
        let sr = self.sr;
        loop {
            let live = self.voices.iter().filter(|v| v.on && !v.stealing()).count();
            if live < limit {
                break;
            }
            let Some(i) = self
                .voices
                .iter()
                .enumerate()
                .filter(|(_, v)| v.on && !v.stealing())
                .min_by_key(|(_, v)| v.age)
                .map(|(i, _)| i)
            else {
                break;
            };
            self.voices[i].steal(sr);
        }
    }

    fn push_held(&mut self, note: u8) {
        self.held.retain(|&n| n != note);
        if self.held.len() >= 128 {
            self.held.remove(0);
        }
        self.held.push(note);
    }

    pub fn note_on(&mut self, note: u8, vel: f32, pool: &SamplePool, bpm: f32) {
        if bpm > 0.0 {
            self.bpm = bpm;
        }
        let note = note.min(127);
        let vel = if vel.is_finite() { vel.clamp(0.0, 1.0) } else { 0.0 };
        let Some(s) = pool.get(self.sample) else { return };
        self.frames = s.frames() as f64;
        self.rate = s.rate;
        self.update_region(Some(s));
        let mode = self.pi(field::MODE);
        if mode == MODE_SLICE && self.needs_analysis() {
            self.analyse(pool, bpm);
        }
        let (rlo, rhi, rll) = self.reg;
        if !(rhi - rlo >= 1.0) {
            return;
        }
        let sr = self.sr;
        let root = self.pf(field::ROOT);
        let glide_mode = self.pi(field::GLIDE_MODE);
        let glide_t = self.pf(field::GLIDE_TIME);
        let (lo, hi, pitch0);
        match mode {
            MODE_SLICE => {
                let sl = self.playable();
                let Some(idx) = note
                    .checked_sub(SLICE_BASE_NOTE)
                    .map(|i| i as usize)
                    .filter(|&i| i < sl.len())
                else {
                    return;
                };
                lo = sl[idx];
                hi = if self.pi(field::SLICE_PLAY) == PLAY_THRU {
                    rhi
                } else {
                    sl.get(idx + 1).copied().unwrap_or(rhi)
                };
                pitch0 = 0.0;
                if hi - lo < 1.0 {
                    return;
                }
                let limit = if self.pi(field::SLICE_PLAY) == PLAY_MONO {
                    1
                } else {
                    self.pi(field::VOICES).max(1) as usize
                };
                if self.on(field::RETRIG) {
                    for v in &mut self.voices {
                        if v.on && v.note == note {
                            v.steal(sr);
                        }
                    }
                }
                self.limit_voices(limit);
            }
            MODE_ONESHOT => {
                lo = rlo;
                hi = rhi;
                pitch0 = note as f32 - root;
                self.limit_voices(1);
            }
            _ => {
                lo = rlo;
                hi = rhi;
                pitch0 = note as f32 - root;
                if glide_mode == 1 {
                    if let Some(v) = self.voices.iter_mut().find(|v| v.on && v.held && !v.stealing()) {
                        v.note = note;
                        v.target = pitch0;
                        v.glide_step = if glide_t > 0.0 {
                            (v.target - v.pitch).abs() / (glide_t * sr)
                        } else {
                            f32::INFINITY
                        };
                        self.push_held(note);
                        self.last_pitch = Some(pitch0);
                        return;
                    }
                }
                if self.on(field::RETRIG) {
                    for v in &mut self.voices {
                        if v.on && v.note == note {
                            v.steal(sr);
                        }
                    }
                }
                let limit = if glide_mode == 1 {
                    1
                } else {
                    self.pi(field::VOICES).max(1) as usize
                };
                self.limit_voices(limit);
            }
        }
        self.age += 1;
        let start_pitch = if mode == MODE_CLASSIC && glide_mode == 2 && glide_t > 0.0 {
            self.last_pitch.unwrap_or(pitch0)
        } else {
            pitch0
        };
        if mode == MODE_CLASSIC {
            self.last_pitch = Some(pitch0);
        }
        self.push_held(note);
        let warp = self.on(field::WARP) && self.warp.markers.len() >= 2;
        let classic = mode == MODE_CLASSIC;
        let loop_on = classic && self.on(field::LOOP_ON) && rhi - rll >= 2.0;
        let (ll, lh) = (rll, rhi);
        let xf = if loop_on {
            (self.pf(field::LOOP_XFADE) as f64 * (lh - ll))
                .min(ll)
                .min(lh - ll)
                .max(0.0)
                .floor()
        } else {
            0.0
        };
        self.seed = self.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let mut rng = self.seed | 1;
        let rnd = xorshift(&mut rng);
        let lfo_ph = if self.on(field::LFO_RETRIG) {
            self.pf(field::LFO_OFFSET)
        } else {
            (self.free_ph + self.pf(field::LFO_OFFSET)).fract()
        };
        let mut v = Voice {
            on: true,
            note,
            held: true,
            vel,
            age: self.age,
            faded: !classic,
            gate: !classic && self.on(field::GATE),
            pos: lo,
            pos_b: lo,
            lo,
            hi,
            loop_on,
            ll,
            lh,
            xf,
            warp,
            pitch: start_pitch,
            target: pitch0,
            glide_step: if glide_t > 0.0 {
                (pitch0 - start_pitch).abs() / (glide_t * sr)
            } else {
                f32::INFINITY
            },
            spread: self.pf(field::SPREAD),
            rel: 1.0,
            kill: 1.0,
            lfo_ph,
            rnd,
            rng,
            fg: 0.0,
            fk: 2.0,
            ..Voice::default()
        };
        v.wslot = super::warp::NO_SLOT;
        if warp {
            v.wbeat = self.warp.src_to_beat(lo);
            v.wend = self.warp.src_to_beat(hi);
            v.wll = self.warp.src_to_beat(ll);
            if super::stretch::is_stretch_mode(self.warp.mode) {
                v.wslot = self.wpool.claim(v.age);
            }
        }
        v.amp.start();
        v.fenv.start();
        v.penv.start();
        let i = self.slot();
        self.voices[i] = v;
    }

    pub fn note_off(&mut self, note: u8) {
        self.held.retain(|&n| n != note);
        let sr = self.sr;
        let mode = self.pi(field::MODE);
        if mode == MODE_CLASSIC && self.pi(field::GLIDE_MODE) == 1 {
            if let Some(&back) = self.held.last() {
                let root = self.pf(field::ROOT);
                let t = self.pf(field::GLIDE_TIME);
                if let Some(v) = self
                    .voices
                    .iter_mut()
                    .find(|v| v.on && v.held && !v.stealing() && v.note == note)
                {
                    v.note = back;
                    v.target = back as f32 - root;
                    v.glide_step = if t > 0.0 {
                        (v.target - v.pitch).abs() / (t * sr)
                    } else {
                        f32::INFINITY
                    };
                    self.last_pitch = Some(v.target);
                    return;
                }
            }
        }
        let (ar, fr, pr) = (self.pf(field::AENV_R), self.pf(field::FENV_R), self.pf(field::PENV_R));
        let fade_out = self.pf(field::FADE_OUT).max(0.001);
        for v in &mut self.voices {
            if !(v.on && v.held && v.note == note) {
                continue;
            }
            v.held = false;
            if v.faded {
                if v.gate {
                    v.rel_step = 1.0 / (fade_out * sr);
                    v.fenv.release(fr, sr);
                    v.penv.release(pr, sr);
                }
            } else {
                v.amp.release(ar, sr);
                v.fenv.release(fr, sr);
                v.penv.release(pr, sr);
            }
        }
    }

    /// One output frame.
    pub fn render(&mut self, pool: &SamplePool, bpm: f32) -> (f32, f32) {
        if bpm > 0.0 {
            self.bpm = bpm;
        }
        let sr = self.sr;
        let p = self.p;
        let g = |f: u32| p[f as usize];
        let lfo_hz = if g(field::LFO_SYNC) >= 0.5 {
            self.bpm.max(1.0) / 60.0 / LFO_DIVS[(g(field::LFO_DIV) as usize).min(LFO_DIVS.len() - 1)]
        } else {
            g(field::LFO_RATE)
        };
        self.free_ph = (self.free_ph + lfo_hz / sr).fract();
        if self.is_idle() {
            return (0.0, 0.0);
        }
        let Some(s) = pool.get(self.sample) else {
            self.panic();
            return (0.0, 0.0);
        };
        let n = s.frames() as f64;
        let rev = g(field::REVERSE) >= 0.5;
        let base_step = s.rate as f64 / sr as f64;
        let level = db_to_lin(g(field::GAIN)) * db_to_lin(g(field::VOLUME));
        let vel_amt = g(field::VEL_VOL);
        let fixed_semis = g(field::TRANSPOSE) + g(field::DETUNE) * 0.01 + g(field::BEND);
        let (aa, ad, as_) = (g(field::AENV_A), g(field::AENV_D), g(field::AENV_S));
        let (fa, fd, fs) = (g(field::FENV_A), g(field::FENV_D), g(field::FENV_S));
        let (pa, pd, ps) = (g(field::PENV_A), g(field::PENV_D), g(field::PENV_S));
        let penv_amt = g(field::PENV_AMT);
        let shape = g(field::LFO_SHAPE) as u32;
        let lfo_att = g(field::LFO_ATTACK) * sr;
        let lfo_key = g(field::LFO_KEY);
        let (l_vol, l_pitch, l_pan, l_filt) = (
            g(field::LFO_VOL),
            g(field::LFO_PITCH),
            g(field::LFO_PAN),
            g(field::LFO_FILTER),
        );
        let filter_on = g(field::FILTER_ON) >= 0.5;
        let fty = g(field::FILTER_TYPE) as u32;
        let f24 = g(field::FILTER_SLOPE) >= 0.5;
        let f_base = crate::math::hz_to_midi(g(field::FILTER_FREQ));
        let f_res = g(field::FILTER_RES);
        let drive = g(field::FILTER_DRIVE);
        let dg = db_to_lin(drive);
        let (f_vel, f_key, f_env) = (g(field::FILTER_VEL), g(field::FILTER_KEY), g(field::FENV_AMT));
        let fade_in = g(field::FADE_IN) * sr;
        let fade_out = g(field::FADE_OUT) * sr;
        let pan = g(field::PAN);
        let bpm = self.bpm.max(1.0) as f64;
        let beat_step = bpm / 60.0 / sr as f64;
        let warp = &self.warp;
        let wpool = &mut self.wpool;
        let (mut ol, mut or) = (0.0_f32, 0.0_f32);
        for v in &mut self.voices {
            if !v.on {
                continue;
            }
            // Glide.
            if v.pitch != v.target {
                let d = v.target - v.pitch;
                if d.abs() <= v.glide_step {
                    v.pitch = v.target;
                } else {
                    v.pitch += v.glide_step.copysign(d);
                }
            }
            // Envelopes.
            let amp = if v.faded {
                1.0
            } else {
                let a = v.amp.tick(aa, ad, as_, sr);
                if v.amp.stage == Stage::Off {
                    v.on = false;
                    continue;
                }
                a
            };
            let fe = v.fenv.tick(fa, fd, fs, sr);
            let pe = v.penv.tick(pa, pd, ps, sr);
            // LFO.
            let rate = lfo_hz
                * if lfo_key != 0.0 {
                    (lfo_key * (v.note as f32 - 60.0) / 12.0).exp2()
                } else {
                    1.0
                };
            v.lfo_ph += rate / sr;
            if v.lfo_ph >= 1.0 {
                v.lfo_ph = v.lfo_ph.fract();
                v.rnd = xorshift(&mut v.rng);
            }
            let depth = if lfo_att > 0.0 {
                (v.elapsed as f32 / lfo_att).min(1.0)
            } else {
                1.0
            };
            let lfo = lfo_wave(shape, v.lfo_ph, v.rnd) * depth;
            // Fades.
            let mut fade = v.kill * v.rel;
            if v.kill_step > 0.0 {
                v.kill -= v.kill_step;
                if v.kill <= 0.0 {
                    v.on = false;
                    continue;
                }
            }
            if v.rel_step > 0.0 {
                v.rel -= v.rel_step;
                if v.rel <= 0.0 {
                    v.on = false;
                    continue;
                }
            }
            if v.faded && fade_in > 0.0 {
                fade *= (v.elapsed as f32 / fade_in).min(1.0);
            }
            // Pitch and read position.
            let semis = v.pitch + fixed_semis + pe * penv_amt + lfo * l_pitch;
            let ratio = ((semis / 12.0) as f64).exp2();
            let (mut l, mut r, lb, rb);
            if v.warp {
                if v.loop_on && v.wbeat >= v.wend {
                    v.wbeat -= (v.wend - v.wll) * ((v.wbeat - v.wll) / (v.wend - v.wll)).floor();
                }
                if v.wbeat >= v.wend {
                    v.on = false;
                    continue;
                }
                let st = if v.wslot == super::warp::NO_SLOT {
                    None
                } else {
                    wpool.get(v.wslot, v.age)
                };
                let lp = if v.loop_on { Some((v.wll, v.wend)) } else { None };
                let Some((a, b)) = super::warp::voice_read(warp, s, st, v.age, v.wbeat, beat_step, bpm, ratio, lp, rev)
                else {
                    v.wbeat += beat_step;
                    continue;
                };
                v.pos = warp.beat_to_src(v.wbeat);
                if v.faded && fade_out > 0.0 {
                    let rem = ((v.wend - v.wbeat) * 60.0 / bpm * sr as f64) as f32;
                    fade *= (rem / fade_out).min(1.0);
                }
                l = a;
                r = b;
                lb = l;
                rb = r;
                v.wbeat += beat_step;
            } else {
                let step = base_step * ratio;
                if v.loop_on {
                    let len = v.lh - v.ll;
                    if v.pos >= v.lh {
                        v.pos -= len * ((v.pos - v.ll) / len).floor();
                    }
                    if v.pos_b >= v.lh {
                        v.pos_b -= len * ((v.pos_b - v.ll) / len).floor();
                    }
                }
                if v.pos >= v.hi || v.pos < v.lo - 1.0 {
                    v.on = false;
                    continue;
                }
                if v.faded && fade_out > 0.0 {
                    let rem = ((v.hi - v.pos) / step) as f32;
                    fade *= (rem / fade_out).min(1.0);
                }
                let read = |x: f64| -> (f32, f32) {
                    if v.xf > 0.0 && x >= v.lh - v.xf && x < v.lh {
                        let a = ((x - (v.lh - v.xf)) / v.xf) as f32 * FRAC_PI_2;
                        let (l1, r1) = rd(s, rev, n, x);
                        let (l2, r2) = rd(s, rev, n, x - (v.lh - v.ll));
                        let (go, gi) = (a.cos(), a.sin());
                        (l1 * go + l2 * gi, r1 * go + r2 * gi)
                    } else {
                        rd(s, rev, n, x)
                    }
                };
                (l, r) = read(v.pos);
                if v.spread > 0.0 {
                    (lb, rb) = read(v.pos_b);
                    let d = (v.spread * 0.2 / 12.0) as f64;
                    v.pos += step * d.exp2();
                    v.pos_b += step * (-d).exp2();
                } else {
                    lb = l;
                    rb = r;
                    v.pos += step;
                    v.pos_b = v.pos;
                }
            }
            if v.spread > 0.0 {
                let sp = v.spread;
                let k = 1.0 / (2.0 - sp);
                (l, r) = ((l + lb * (1.0 - sp)) * k, (r * (1.0 - sp) + rb) * k);
            }
            // Filter.
            if filter_on {
                if v.ctr % CTRL == 0 {
                    let semis = f_base + v.vel * f_vel + f_key * (v.note as f32 - 60.0) + fe * f_env + lfo * l_filt;
                    let hz = crate::math::midi_to_hz(semis).clamp(20.0, 0.45 * sr);
                    v.fg = (PI * hz / sr).tan();
                    v.fk = 2.0 - 1.96 * f_res.clamp(0.0, 1.0);
                }
                if drive > 0.0 {
                    l = (l * dg).tanh();
                    r = (r * dg).tanh();
                }
                l = svf(&mut v.ic[0][0], l, v.fg, v.fk, fty);
                r = svf(&mut v.ic[0][1], r, v.fg, v.fk, fty);
                if f24 {
                    l = svf(&mut v.ic[1][0], l, v.fg, v.fk, fty);
                    r = svf(&mut v.ic[1][1], r, v.fg, v.fk, fty);
                }
            }
            v.ctr = v.ctr.wrapping_add(1);
            v.elapsed = v.elapsed.saturating_add(1);
            let vg = 1.0 - vel_amt + vel_amt * v.vel;
            let tremolo = 1.0 - l_vol * (0.5 - 0.5 * lfo);
            let gain = level * vg * amp * fade * tremolo;
            let (gl, gr) = pan_gains(pan + lfo * l_pan);
            ol += l * gl * gain;
            or += r * gr * gain;
        }
        (ol, or)
    }

    // ---------------------------------------------------------------- save

    /// Appends this instrument's state: version, sample id, fields, slices, warp markers.
    pub fn write(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&FORMAT.to_le_bytes());
        out.extend_from_slice(&self.sample.to_le_bytes());
        out.extend_from_slice(&(NUM_FIELDS as u32).to_le_bytes());
        for v in &self.p {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(&(self.slices.len() as u32).to_le_bytes());
        for x in &self.slices {
            out.extend_from_slice(&x.to_le_bytes());
        }
        out.extend_from_slice(&(self.warp.markers.len() as u32).to_le_bytes());
        for m in &self.warp.markers {
            out.extend_from_slice(&m.sample.to_le_bytes());
            out.extend_from_slice(&m.beat.to_le_bytes());
        }
        out.extend_from_slice(&self.warp.beat_start.to_le_bytes());
        out.extend_from_slice(&self.warp.beat_end.to_le_bytes());
    }

    /// Reads a block written by `write` at `*at`; on success advances `*at` and returns true.
    pub fn read(&mut self, data: &[u8], at: &mut usize) -> bool {
        let mut i = *at;
        fn take<'a>(d: &'a [u8], i: &mut usize, n: usize) -> Option<&'a [u8]> {
            let s = d.get(*i..i.checked_add(n)?)?;
            *i += n;
            Some(s)
        }
        let u32_ = |i: &mut usize| take(data, i, 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
        let f32_ = |i: &mut usize| take(data, i, 4).map(|b| f32::from_le_bytes(b.try_into().unwrap()));
        let f64_ = |i: &mut usize| take(data, i, 8).map(|b| f64::from_le_bytes(b.try_into().unwrap()));
        let parsed = (|| -> Option<(i32, Vec<(u32, f32)>, Vec<f64>, Vec<WarpMarker>, f64, f64)> {
            let ver = u32_(&mut i)?;
            if ver == 0 || ver > FORMAT {
                return None;
            }
            let sample = u32_(&mut i)? as i32;
            let nf = u32_(&mut i)? as usize;
            if nf > 4096 {
                return None;
            }
            let mut fields = Vec::with_capacity(nf);
            for f in 0..nf {
                fields.push((f as u32, f32_(&mut i)?));
            }
            let ns = u32_(&mut i)? as usize;
            if ns > MAX_SLICES * 4 {
                return None;
            }
            let mut sl = Vec::with_capacity(ns);
            for _ in 0..ns {
                sl.push(f64_(&mut i)?);
            }
            let nm = u32_(&mut i)? as usize;
            if nm > super::clips::MAX_WARP_MARKERS {
                return None;
            }
            let mut m = Vec::with_capacity(nm);
            for _ in 0..nm {
                let (sample, beat) = (f64_(&mut i)?, f64_(&mut i)?);
                m.push(WarpMarker { sample, beat });
            }
            let (bs, be) = (f64_(&mut i)?, f64_(&mut i)?);
            Some((sample, fields, sl, m, bs, be))
        })();
        let Some((sample, fields, sl, m, bs, be)) = parsed else {
            return false;
        };
        self.panic();
        self.sample = sample;
        let mut p = Self::new(self.sr).p;
        for (f, v) in fields {
            if let Some((lo, hi, _, kind)) = spec(f) {
                if matches!(kind, Kind::Value | Kind::Int) && v.is_finite() {
                    p[f as usize] = v.clamp(lo, hi);
                }
            }
        }
        self.p = p;
        self.slices = sl
            .into_iter()
            .filter(|x| x.is_finite() && *x >= 0.0)
            .take(MAX_SLICES)
            .collect();
        self.slices.sort_by(f64::total_cmp);
        self.warp = AudioClip::new(sample);
        self.warp.mode = WarpMode::from_u32(self.pi(field::WARP_MODE));
        if super::stretch::is_stretch_mode(self.warp.mode) {
            self.wpool.ensure(WARP_STRETCHERS, self.sr);
        }
        let ok = m.iter().all(|w| w.sample.is_finite() && w.beat.is_finite())
            && m.windows(2).all(|w| w[1].beat > w[0].beat && w[1].sample > w[0].sample);
        if ok && m.len() >= 2 && bs.is_finite() && be.is_finite() {
            self.warp.markers = m;
            self.warp.beat_start = bs;
            self.warp.beat_end = be;
            self.warp.rebuild_slices();
        }
        self.dirty = self.slices.is_empty();
        *at = i;
        true
    }
}

#[cfg(test)]
mod curve_tests {
    use super::*;

    #[test]
    fn filter_curve_matches_the_svf() {
        let sr = 48_000.0;
        for (ty, slope24, fc, res) in [
            (0, false, 1000.0, 0.3),
            (1, true, 400.0, 0.7),
            (2, false, 2000.0, 0.5),
            (3, false, 800.0, 0.2),
            (0, true, 15_000.0, 0.9),
        ] {
            let freqs = [100.0_f32, 700.0, 1900.0, 6000.0];
            let mut curve = [0.0; 4];
            filter_curve_db(ty, slope24, fc, res, sr, &freqs, &mut curve);
            let g = (PI * fc / sr).tan();
            let k = 2.0 - 1.96 * res;
            for (i, &f) in freqs.iter().enumerate() {
                let mut ic = [[0.0_f32; 2]; 2];
                let (mut ein, mut eout) = (0.0_f64, 0.0_f64);
                for n in 0..96_000 {
                    let x = (TAU * f * n as f32 / sr).sin();
                    let mut y = svf(&mut ic[0], x, g, k, ty);
                    if slope24 {
                        y = svf(&mut ic[1], y, g, k, ty);
                    }
                    if n >= 48_000 {
                        ein += (x * x) as f64;
                        eout += (y * y) as f64;
                    }
                }
                let measured = 10.0 * (eout / ein).max(1e-12).log10();
                let want = curve[i] as f64;
                assert!(
                    (measured - want).abs() < 0.2 || (want < -60.0 && measured < -50.0),
                    "type {ty} at {f} Hz: curve {want:.2} dB, svf {measured:.2} dB"
                );
            }
        }
    }
}

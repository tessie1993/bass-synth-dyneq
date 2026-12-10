//! Envelopes (ENV 1-4): A/H/D/R times on the `32 s · knob⁵` law, one 0..100 curve each for
//! attack, decay and release, START and END levels, BPM-synced times and Voice Steal Retrigger, plus
//! the DELAY and LOOP extras. The drawn level is linear; ENV 1 drives the amp with its square.

use crate::modulation::NUM_ENVS;
use std::fmt::Write;

pub const TIME_MAX_MS: f32 = 32_000.0;
pub const DELAY_MAX_MS: f32 = 2000.0;
/// A full curve turn bends a stage by this exponent: 0 → 1/16, 50 → straight, 100 → 16.
pub const CURVE_EXP_RANGE: f32 = 16.0;
pub const CURVE_LINEAR: f32 = 50.0;
pub const CURVE_FALL_DEFAULT: f32 = 66.6;
pub const CURVE_PARAM_BASE: u32 = 2410;
pub const EXTRA_PARAM_BASE: u32 = 4600;
pub const EXTRA_PARAM_END: u32 = EXTRA_PARAM_BASE + 10 * NUM_ENVS as u32 - 1;
/// Matrix offsets per envelope: the seven knobs from attack to curve offset, the three stage curves, START, END.
pub const ENV_MOD_FIELDS: usize = 12;

/// Offsets from `base_id`.
pub const F_ATTACK: u32 = 0;
pub const F_HOLD: u32 = 1;
pub const F_DECAY: u32 = 2;
pub const F_SUSTAIN: u32 = 3;
pub const F_RELEASE: u32 = 4;
pub const F_DELAY: u32 = 5;
pub const F_CURVE: u32 = 6;
pub const F_LOOP: u32 = 7;
/// Offsets from `extra_id`.
pub const X_START: u32 = 0;
pub const X_END: u32 = 1;
pub const X_BPM: u32 = 2;
pub const X_STEAL: u32 = 3;
pub const X_DIV: u32 = 4;

/// The four timed stages, in the order of `EnvParams::divs`.
pub const STAGE_FIELDS: [u32; 4] = [F_ATTACK, F_HOLD, F_DECAY, F_RELEASE];

pub fn base_id(env: usize) -> u32 {
    if env < 3 {
        200 + 10 * env as u32
    } else {
        290
    }
}

pub fn extra_id(env: usize, k: u32) -> u32 {
    EXTRA_PARAM_BASE + 10 * env as u32 + k
}

/// `stage` 0 attack, 1 decay, 2 release.
pub fn curve_id(env: usize, stage: usize) -> u32 {
    CURVE_PARAM_BASE + 3 * env as u32 + stage as u32
}

pub fn knob_to_ms(knob: f32) -> f32 {
    TIME_MAX_MS * knob.clamp(0.0, 1.0).powi(5)
}

pub fn ms_to_knob(ms: f32) -> f32 {
    (ms.clamp(0.0, TIME_MAX_MS) / TIME_MAX_MS).powf(0.2)
}

fn curve_exp(c: f32) -> f32 {
    CURVE_EXP_RANGE.powf((c.clamp(0.0, 100.0) - 50.0) / 50.0)
}

/// Below this a power curve `u^a` with `a < 1` is replaced by its toe (`toe_slope`).
const TOE: f32 = 0.025;

/// `TOE^a / TOE`: the chord slope of `u^a` over the toe.
fn toe_slope(a: f32) -> f32 {
    TOE.powf(a) / TOE
}

/// `u^a` (0..1); for `a < 1` the stretch below `TOE` is the quadratic meeting the power curve there
/// with the same value and slope, so the curve leaves 0 at a finite slope (at most twice the chord
/// slope) instead of a vertical one. `v` is `toe_slope(a)`.
#[inline(always)]
fn soft_pow(u: f32, a: f32, v: f32) -> f32 {
    if a < 1.0 && u < TOE {
        u * v * ((2.0 - a) + (a - 1.0) * u / TOE)
    } else {
        u.powf(a)
    }
}

/// Progress through a stage at linear time `t` (0..1) for curve `c` (0..100, 50 straight). Above 50 the
/// stage moves fastest at its start: a rising stage is `t^(1/e)`, a falling one `1 - (1-t)^e`, with
/// `e = 16^((c-50)/50)`; where the exponent is below 1 the steep end runs on the toe of `soft_pow`.
#[inline(always)]
pub fn curve_progress(t: f32, c: f32, rising: bool) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if (c - 50.0).abs() < 1e-3 {
        t
    } else if rising {
        let a = 1.0 / curve_exp(c);
        soft_pow(t, a, toe_slope(a))
    } else {
        let a = curve_exp(c);
        1.0 - soft_pow(1.0 - t, a, toe_slope(a))
    }
}

/// Stage 0 (attack) rises, 1 (decay) and 2 (release) fall.
#[inline(always)]
pub fn stage_progress(t: f32, c: f32, stage: usize) -> f32 {
    curve_progress(t, c, stage == 0)
}

/// The curve whose stage is at `p` of the way at its time midpoint (where the curve handle sits).
pub fn curve_from_midpoint(p: f32, rising: bool) -> f32 {
    let p = p.clamp(1e-7, 1.0 - 1e-7);
    let e = if rising {
        -(2.0_f32.ln()) / p.ln()
    } else {
        (1.0 - p).ln() / 0.5_f32.ln()
    };
    (50.0 + 50.0 * e.ln() / CURVE_EXP_RANGE.ln()).clamp(0.0, 100.0)
}

pub struct Division {
    pub beats: f32,
    pub label: &'static str,
}

const fn div(beats: f32, label: &'static str) -> Division {
    Division { beats, label }
}

/// BPM mode note values, shortest first (4/4: a bar is 4 beats).
pub const DIVISIONS: [Division; 25] = [
    div(0.0, "0"),
    div(1.0 / 24.0, "1/64T"),
    div(1.0 / 16.0, "1/64"),
    div(1.0 / 12.0, "1/32T"),
    div(3.0 / 32.0, "1/64D"),
    div(1.0 / 8.0, "1/32"),
    div(1.0 / 6.0, "1/16T"),
    div(3.0 / 16.0, "1/32D"),
    div(1.0 / 4.0, "1/16"),
    div(1.0 / 3.0, "1/8T"),
    div(3.0 / 8.0, "1/16D"),
    div(1.0 / 2.0, "1/8"),
    div(2.0 / 3.0, "1/4T"),
    div(3.0 / 4.0, "1/8D"),
    div(1.0, "1/4"),
    div(4.0 / 3.0, "1/2T"),
    div(3.0 / 2.0, "1/4D"),
    div(2.0, "1/2"),
    div(8.0 / 3.0, "1/1T"),
    div(3.0, "1/2D"),
    div(4.0, "1 bar"),
    div(6.0, "1/1D"),
    div(8.0, "2 bar"),
    div(16.0, "4 bar"),
    div(32.0, "8 bar"),
];
pub const DIV_MAX: u8 = DIVISIONS.len() as u8 - 1;

fn beat_ms(bpm: f32) -> f32 {
    60_000.0 / bpm.clamp(20.0, 999.0)
}

pub fn division_ms(index: u8, bpm: f32) -> f32 {
    (DIVISIONS[index.min(DIV_MAX) as usize].beats * beat_ms(bpm)).min(TIME_MAX_MS)
}

/// The note value nearest to `ms` at `bpm` (manual p.187: switching MS to BPM snaps each time).
pub fn nearest_division(ms: f32, bpm: f32) -> u8 {
    let mut best = 0u8;
    for i in 1..=DIV_MAX {
        if (division_ms(i, bpm) - ms).abs() < (division_ms(best, bpm) - ms).abs() {
            best = i;
        }
    }
    best
}

#[derive(Clone, Copy, Debug)]
pub struct EnvParams {
    pub attack_ms: f32,  // 0..32000
    pub hold_ms: f32,    // 0..32000
    pub decay_ms: f32,   // 0..32000
    pub sustain: f32,    // 0..1, shown as sustain² (dB or %)
    pub release_ms: f32, // 0..32000
    pub delay_ms: f32,   // 0..2000, extra: wait before the attack
    pub curve: f32,      // -1..1, extra: adds 50·curve to all three stage curves
    pub looping: bool,   // extra: restart at attack once decay lands (AHD loop)
    pub atk_curve: f32,  // 0..100, 50 linear
    pub dec_curve: f32,  // 0..100
    pub rel_curve: f32,  // 0..100
    pub start: f32,      // 0..1, level a restarted attack leaves from
    pub end: f32,        // 0..1, level the release lands on
    pub bpm_sync: bool,
    pub divs: [u8; 4], // A, H, D, R note values in BPM mode
    pub steal_restart: bool,
}

impl Default for EnvParams {
    /// Init for ENV 2-4: 0.5 ms, 0, 1.00 s, 0.0 dB, 15 ms.
    fn default() -> Self {
        Self {
            attack_ms: 0.5,
            hold_ms: 0.0,
            decay_ms: 1000.0,
            sustain: 1.0,
            release_ms: 15.0,
            delay_ms: 0.0,
            curve: 0.0,
            looping: false,
            atk_curve: CURVE_LINEAR,
            dec_curve: CURVE_FALL_DEFAULT,
            rel_curve: CURVE_FALL_DEFAULT,
            start: 0.0,
            end: 0.0,
            bpm_sync: false,
            // 1/64T, 0, 1/2, 1/64T: BPM switched on directly never gives a 0 ms attack or release
            divs: [1, 0, 17, 1],
            steal_restart: false,
        }
    }
}

impl EnvParams {
    /// Init: ENV 1 attacks in 1.0 ms (manual p.184, Init figure), the others as `default`.
    pub fn init_patch(env: usize) -> Self {
        Self {
            attack_ms: if env == 0 { 1.0 } else { 0.5 },
            ..Self::default()
        }
    }

    /// Curve of stage 0 attack, 1 decay, 2 release with the CURVE offset applied (+1 bulges every
    /// stage upward: a faster attack, slower decay and release).
    pub fn stage_curve(&self, stage: usize) -> f32 {
        let c = [self.atk_curve, self.dec_curve, self.rel_curve][stage.min(2)];
        (c + offset_sign(stage) * 50.0 * self.curve).clamp(0.0, 100.0)
    }

    pub fn times_ms(&self) -> [f32; 4] {
        [self.attack_ms, self.hold_ms, self.decay_ms, self.release_ms]
    }

    fn set_times(&mut self, t: [f32; 4]) {
        [self.attack_ms, self.hold_ms, self.decay_ms, self.release_ms] = t.map(|v| v.clamp(0.0, TIME_MAX_MS));
    }

    /// The times the envelope runs with at `bpm`: note values in BPM mode, else the ms values.
    pub fn resolved(&self, bpm: f32) -> Self {
        let mut q = *self;
        if self.bpm_sync {
            q.set_times(self.divs.map(|d| division_ms(d, bpm)));
            q.bpm_sync = false;
        }
        q
    }

    /// Matrix offsets as fractions of each knob: times move along the 32·knob⁵ law.
    pub fn with_mod(&self, m: &[f32; ENV_MOD_FIELDS]) -> Self {
        let time = |ms: f32, o: f32| if o == 0.0 { ms } else { knob_to_ms(ms_to_knob(ms) + o) };
        Self {
            attack_ms: time(self.attack_ms, m[0]),
            hold_ms: time(self.hold_ms, m[1]),
            decay_ms: time(self.decay_ms, m[2]),
            sustain: (self.sustain + m[3]).clamp(0.0, 1.0),
            release_ms: time(self.release_ms, m[4]),
            delay_ms: (self.delay_ms + m[5] * DELAY_MAX_MS).clamp(0.0, DELAY_MAX_MS),
            curve: (self.curve + 2.0 * m[6]).clamp(-1.0, 1.0),
            atk_curve: (self.atk_curve + 100.0 * m[7]).clamp(0.0, 100.0),
            dec_curve: (self.dec_curve + 100.0 * m[8]).clamp(0.0, 100.0),
            rel_curve: (self.rel_curve + 100.0 * m[9]).clamp(0.0, 100.0),
            start: (self.start + m[10]).clamp(0.0, 1.0),
            end: (self.end + m[11]).clamp(0.0, 1.0),
            ..*self
        }
    }

    /// Params to send when the BPM|MS switch changes: MS→BPM snaps each time to its nearest note
    /// value at `bpm`, BPM→MS keeps each note value's length in ms.
    /// The mode flag comes last, so a receiver never runs the new mode with the old times.
    pub fn bpm_switch(&self, env: usize, on: bool, bpm: f32) -> [(u32, f32); 5] {
        let mut out = [(extra_id(env, X_BPM), if on { 1.0 } else { 0.0 }); 5];
        for (k, ms) in self.times_ms().into_iter().enumerate() {
            out[k] = if on {
                (extra_id(env, X_DIV + k as u32), nearest_division(ms, bpm) as f32)
            } else {
                (base_id(env) + STAGE_FIELDS[k], division_ms(self.divs[k], bpm))
            };
        }
        out
    }
}

fn offset_sign(stage: usize) -> f32 {
    if stage == 0 {
        1.0
    } else {
        -1.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EnvStage {
    Idle,
    Delay,
    Attack,
    Hold,
    Decay,
    Sustain,
    Release,
}

/// Below this amp (-120 dB) a releasing ENV 1 lands on 0 and frees the voice.
pub const AMP_FLOOR: f32 = 1e-6;
const FALL_LUT_LEN: usize = 1024;

/// `n^e` at the default decay/release curve, sampled for linear interpolation (error < 1e-6).
fn default_fall_lut() -> &'static [f32; FALL_LUT_LEN + 1] {
    static LUT: std::sync::OnceLock<[f32; FALL_LUT_LEN + 1]> = std::sync::OnceLock::new();
    LUT.get_or_init(|| {
        let e = curve_exp(CURVE_FALL_DEFAULT) as f64;
        core::array::from_fn(|i| (i as f64 / FALL_LUT_LEN as f64).powf(e) as f32)
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ShapeKind {
    Linear,
    Int(u8),
    DefaultFall,
    Pow,
}

/// One stage curve's exponent, worked out once per curve value instead of every sample.
#[derive(Clone, Copy, Debug)]
struct Shape {
    c: f32,
    e: f32,
    /// `toe_slope` of the exponent below 1, `e` falling or `1/e` rising.
    toe: f32,
    kind: ShapeKind,
}

impl Shape {
    const LINEAR: Shape = Shape {
        c: CURVE_LINEAR,
        e: 1.0,
        toe: 1.0,
        kind: ShapeKind::Linear,
    };

    fn of(c: f32) -> Self {
        if (c - CURVE_LINEAR).abs() < 1e-3 {
            return Self::LINEAR;
        }
        let e = curve_exp(c);
        let k = e.round();
        let kind = if (c - CURVE_FALL_DEFAULT).abs() < 1e-4 {
            ShapeKind::DefaultFall
        } else if (e - k).abs() < 1e-4 && (2.0..=4.0).contains(&k) {
            ShapeKind::Int(k as u8)
        } else {
            ShapeKind::Pow
        };
        let toe = toe_slope(e.min(1.0 / e));
        Self { c, e, toe, kind }
    }

    /// `n^e` (`soft_pow`): the share of a falling stage still to go when `n` (1..0) of its time remains.
    #[inline(always)]
    fn fall(&self, n: f32) -> f32 {
        let n = n.clamp(0.0, 1.0);
        match self.kind {
            ShapeKind::Linear => n,
            ShapeKind::Int(2) => n * n,
            ShapeKind::Int(3) => n * n * n,
            ShapeKind::Int(_) => (n * n) * (n * n),
            ShapeKind::DefaultFall => {
                let x = n * FALL_LUT_LEN as f32;
                let i = (x as usize).min(FALL_LUT_LEN - 1);
                let lut = default_fall_lut();
                lut[i] + (lut[i + 1] - lut[i]) * (x - i as f32)
            }
            ShapeKind::Pow => soft_pow(n, self.e, self.toe),
        }
    }

    /// `t^(1/e)` (`soft_pow`): progress through a rising stage.
    #[inline(always)]
    fn rise(&self, t: f32) -> f32 {
        match self.kind {
            ShapeKind::Linear => t,
            _ => soft_pow(t.clamp(0.0, 1.0), 1.0 / self.e, self.toe),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct EnvState {
    stage: EnvStage,
    pub value: f32,
    /// Stage progress in f64 so 32 s stages at 192 kHz keep their length: attack 0→1, decay and
    /// release 1→0 (time still to go).
    pos: f64,
    /// Samples spent in Delay or Hold, compared with the (modulated) target every sample.
    elapsed: f64,
    seg_from: f32,
    restart: bool,
    shape: Shape,
}

impl Default for EnvState {
    fn default() -> Self {
        Self {
            stage: EnvStage::Idle,
            value: 0.0,
            pos: 0.0,
            elapsed: 0.0,
            seg_from: 0.0,
            restart: false,
            shape: Shape::LINEAR,
        }
    }
}

#[inline(always)]
fn stage_samples(ms: f32, sample_rate: f32) -> f64 {
    ms.max(0.0) as f64 * 0.001 * sample_rate as f64
}

#[inline(always)]
fn stage_inc(ms: f32, sample_rate: f32) -> f64 {
    1.0 / stage_samples(ms, sample_rate).max(1.0)
}

impl EnvState {
    /// `restart`: the attack leaves from START; otherwise from the current level.
    pub fn note_on(&mut self, restart: bool) {
        self.stage = EnvStage::Delay;
        self.elapsed = 0.0;
        self.restart = restart;
        self.pos = 0.0;
        self.seg_from = self.value;
    }

    /// The release always leaves from the current level, whatever stage it interrupts.
    pub fn note_off(&mut self) {
        if self.stage != EnvStage::Idle {
            self.stage = EnvStage::Release;
            self.seg_from = self.value;
            self.pos = 1.0;
        }
    }

    pub fn is_active(&self) -> bool {
        self.stage != EnvStage::Idle
    }

    #[inline(always)]
    fn shape_for(&mut self, c: f32) -> Shape {
        if self.shape.c != c {
            self.shape = Shape::of(c);
        }
        self.shape
    }

    /// One sample. `is_amp` (ENV 1): the release always lands on 0, as the manual's REL runs "to zero"
    /// (p.186), so the voice ends silent; it lands early once the amp is below -120 dB.
    #[inline(always)]
    pub fn process(&mut self, p: &EnvParams, sample_rate: f32, is_amp: bool) -> f32 {
        if self.restart {
            self.restart = false;
            self.value = p.start.clamp(0.0, 1.0);
            self.seg_from = self.value;
        }
        let sustain = p.sustain.clamp(0.0, 1.0);
        if self.stage == EnvStage::Delay {
            self.elapsed += 1.0;
            if self.elapsed >= stage_samples(p.delay_ms, sample_rate) {
                self.stage = EnvStage::Attack;
                self.pos = 0.0;
                self.seg_from = self.value;
            }
        }
        match self.stage {
            EnvStage::Idle | EnvStage::Delay => {}
            EnvStage::Attack => {
                let inc = stage_inc(p.attack_ms, sample_rate);
                self.pos += inc;
                if self.pos >= 1.0 {
                    // The time past the stage end carries into the next stage, so a LOOP keeps its period
                    let over = (self.pos - 1.0) / inc;
                    self.value = 1.0;
                    if stage_samples(p.hold_ms, sample_rate) >= 1.0 {
                        self.stage = EnvStage::Hold;
                        self.pos = 1.0;
                        self.elapsed = over;
                    } else {
                        self.stage = EnvStage::Decay;
                        self.pos = 1.0 - over * stage_inc(p.decay_ms, sample_rate);
                    }
                } else {
                    let s = self.shape_for(p.stage_curve(0));
                    self.value = self.seg_from + (1.0 - self.seg_from) * s.rise(self.pos as f32);
                }
            }
            EnvStage::Hold => {
                self.value = 1.0;
                self.elapsed += 1.0;
                let hold = stage_samples(p.hold_ms, sample_rate);
                if self.elapsed >= hold {
                    self.stage = EnvStage::Decay;
                    self.pos = 1.0 - (self.elapsed - hold) * stage_inc(p.decay_ms, sample_rate);
                }
            }
            EnvStage::Decay => {
                let inc = stage_inc(p.decay_ms, sample_rate);
                self.pos -= inc;
                if self.pos <= 0.0 {
                    self.value = sustain;
                    if p.looping {
                        self.stage = EnvStage::Attack;
                        self.pos = -self.pos / inc * stage_inc(p.attack_ms, sample_rate);
                        self.seg_from = sustain;
                    } else {
                        self.pos = 0.0;
                        self.stage = EnvStage::Sustain;
                    }
                } else {
                    let s = self.shape_for(p.stage_curve(1));
                    self.value = sustain + (1.0 - sustain) * s.fall(self.pos as f32);
                }
            }
            EnvStage::Sustain => {
                self.value = sustain;
                if p.looping {
                    self.stage = EnvStage::Attack;
                    self.pos = 0.0;
                    self.seg_from = sustain;
                }
            }
            EnvStage::Release => {
                let end = if is_amp { 0.0 } else { p.end.clamp(0.0, 1.0) };
                self.pos -= stage_inc(p.release_ms, sample_rate);
                let s = self.shape_for(p.stage_curve(2));
                let v = end + (self.seg_from - end) * s.fall(self.pos.max(0.0) as f32);
                if self.pos <= 0.0 || (is_amp && v * v < AMP_FLOOR) {
                    self.value = end;
                    self.pos = 0.0;
                    self.stage = EnvStage::Idle;
                } else {
                    self.value = v;
                }
            }
        }
        if self.value.abs() < 1e-15 {
            self.value = 0.0;
        }
        if is_amp {
            self.value * self.value
        } else {
            self.value
        }
    }
}

fn env_of(id: u32) -> Option<(usize, u32)> {
    match id {
        200..=229 => Some((((id - 200) / 10) as usize, id % 10)),
        290..=297 => Some((3, id - 290)),
        _ => None,
    }
}

/// Envelope params: 200..229 / 290..297 (A, H, D, S, R, delay, curve offset, loop), 2410..2421 stage
/// curves, 4600..4639 (start, end, BPM, voice steal retrigger, A/H/D/R note values). False if not one.
pub fn set_param(envs: &mut [EnvParams; NUM_ENVS], id: u32, v: f32) -> bool {
    let time = |v: f32| v.clamp(0.0, TIME_MAX_MS);
    if let Some((i, k)) = env_of(id) {
        let e = &mut envs[i];
        match k {
            F_ATTACK => e.attack_ms = time(v),
            F_HOLD => e.hold_ms = time(v),
            F_DECAY => e.decay_ms = time(v),
            F_SUSTAIN => e.sustain = v.clamp(0.0, 1.0),
            F_RELEASE => e.release_ms = time(v),
            F_DELAY => e.delay_ms = v.clamp(0.0, DELAY_MAX_MS),
            F_CURVE => e.curve = v.clamp(-1.0, 1.0),
            F_LOOP => e.looping = v >= 0.5,
            _ => {}
        }
        return true;
    }
    match id {
        CURVE_PARAM_BASE..=2421 => {
            let e = &mut envs[((id - CURVE_PARAM_BASE) / 3) as usize];
            let v = v.clamp(0.0, 100.0);
            match (id - CURVE_PARAM_BASE) % 3 {
                0 => e.atk_curve = v,
                1 => e.dec_curve = v,
                _ => e.rel_curve = v,
            }
        }
        EXTRA_PARAM_BASE..=EXTRA_PARAM_END => {
            let e = &mut envs[((id - EXTRA_PARAM_BASE) / 10) as usize];
            match (id - EXTRA_PARAM_BASE) % 10 {
                X_START => e.start = v.clamp(0.0, 1.0),
                X_END => e.end = v.clamp(0.0, 1.0),
                X_BPM => e.bpm_sync = v >= 0.5,
                X_STEAL => e.steal_restart = v >= 0.5,
                k @ 4..=7 => e.divs[(k - X_DIV) as usize] = (v.round().max(0.0) as u8).min(DIV_MAX),
                _ => {}
            }
        }
        _ => return false,
    }
    true
}

/// Every param id of envelope `env`: A, H, D, S, R, delay, curve offset, loop, the stage curves, then the extras.
pub fn param_ids_of(env: usize) -> impl Iterator<Item = u32> {
    (0..8)
        .map(move |k| base_id(env) + k)
        .chain((0..3).map(move |s| curve_id(env, s)))
        .chain((0..8).map(move |k| extra_id(env, k)))
}

/// Envelope `env`'s params rebuilt from `value(id)`, for a page model that holds param values but runs no engine.
pub fn params_from(env: usize, value: impl Fn(u32) -> f32) -> EnvParams {
    let mut envs = [EnvParams::default(); NUM_ENVS];
    for id in param_ids_of(env) {
        set_param(&mut envs, id, value(id));
    }
    envs[env]
}

pub fn get_param(envs: &[EnvParams; NUM_ENVS], id: u32) -> Option<f32> {
    let b = |on: bool| if on { 1.0 } else { 0.0 };
    if let Some((i, k)) = env_of(id) {
        let e = &envs[i];
        return Some(match k {
            F_ATTACK => e.attack_ms,
            F_HOLD => e.hold_ms,
            F_DECAY => e.decay_ms,
            F_SUSTAIN => e.sustain,
            F_RELEASE => e.release_ms,
            F_DELAY => e.delay_ms,
            F_CURVE => e.curve,
            F_LOOP => b(e.looping),
            _ => 0.0,
        });
    }
    match id {
        CURVE_PARAM_BASE..=2421 => {
            let e = &envs[((id - CURVE_PARAM_BASE) / 3) as usize];
            Some([e.atk_curve, e.dec_curve, e.rel_curve][((id - CURVE_PARAM_BASE) % 3) as usize])
        }
        EXTRA_PARAM_BASE..=EXTRA_PARAM_END => {
            let e = &envs[((id - EXTRA_PARAM_BASE) / 10) as usize];
            Some(match (id - EXTRA_PARAM_BASE) % 10 {
                X_START => e.start,
                X_END => e.end,
                X_BPM => b(e.bpm_sync),
                X_STEAL => b(e.steal_restart),
                k @ 4..=7 => e.divs[(k - X_DIV) as usize] as f32,
                _ => 0.0,
            })
        }
        _ => None,
    }
}

// ---- The factory presets, voiced on the envelope before the current one ----

/// Earlier stage shapes: attack `t^(4^-c)`, decay/release `1 - (1-t)^(3·4^-c)`, with `c` the
/// global plus stage curve in -1..1.
#[cfg(test)]
fn legacy_progress(t: f32, c: f32, rising: bool) -> f32 {
    let c = c.clamp(-1.0, 1.0);
    if rising {
        t.powf(4.0_f32.powf(-c))
    } else {
        1.0 - (1.0 - t).powf(3.0 * 4.0_f32.powf(-c))
    }
}

/// The curve with the same shape as an old stage curve (exact: both are power curves).
pub fn legacy_curve(c: f32, rising: bool) -> f32 {
    let c = c.clamp(-1.0, 1.0);
    let e = if rising {
        4.0_f32.powf(c)
    } else {
        3.0 * 4.0_f32.powf(-c)
    };
    50.0 + 50.0 * e.ln() / CURVE_EXP_RANGE.ln()
}

/// Old envelope values collected while a legacy patch or factory preset loads, converted at the end.
pub struct LegacyEnvs {
    base: [[f32; 8]; NUM_ENVS],
    curves: [[f32; 3]; NUM_ENVS],
}

impl LegacyEnvs {
    /// The earlier Init the factory presets were voiced on: ENV 1 0.5/0/1000/1.0/15, ENV 2-4 4/0/350/0.72/180.
    pub fn factory_init() -> Self {
        let old2 = [4.0, 0.0, 350.0, 0.72, 180.0, 0.0, 0.0, 0.0];
        let mut base = [old2; NUM_ENVS];
        base[0] = [0.5, 0.0, 1000.0, 1.0, 15.0, 0.0, 0.0, 0.0];
        Self {
            base,
            curves: [[0.0; 3]; NUM_ENVS],
        }
    }

    /// Takes an old-format envelope param; false for any other id. Non-finite values are dropped.
    pub fn take(&mut self, id: u32, v: f32) -> bool {
        let owned = env_of(id).is_some() || (CURVE_PARAM_BASE..=2421).contains(&id);
        if owned && !v.is_finite() {
            return true;
        }
        if let Some((i, k)) = env_of(id) {
            if k < 8 {
                self.base[i][k as usize] = v;
            }
            return true;
        }
        if (CURVE_PARAM_BASE..=2421).contains(&id) {
            let k = id - CURVE_PARAM_BASE;
            self.curves[(k / 3) as usize][(k % 3) as usize] = v;
            return true;
        }
        false
    }

    /// Same times, sustain, delay and loop; the curves become the same curves. `mono`: the old
    /// MONO retrigger continued from the current level, every other old retrigger restarted from 0.
    pub fn apply(&self, envs: &mut [EnvParams; NUM_ENVS], mono: bool) {
        for (i, e) in envs.iter_mut().enumerate() {
            let b = &self.base[i];
            let c = |s: usize| (b[6] + self.curves[i][s]).clamp(-1.0, 1.0);
            *e = EnvParams {
                attack_ms: b[0].clamp(0.0, TIME_MAX_MS),
                hold_ms: b[1].clamp(0.0, TIME_MAX_MS),
                decay_ms: b[2].clamp(0.0, TIME_MAX_MS),
                sustain: b[3].clamp(0.0, 1.0),
                release_ms: b[4].clamp(0.0, TIME_MAX_MS),
                delay_ms: b[5].clamp(0.0, DELAY_MAX_MS),
                curve: 0.0,
                looping: b[7] >= 0.5,
                atk_curve: legacy_curve(c(0), true),
                dec_curve: legacy_curve(c(1), false),
                rel_curve: legacy_curve(c(2), false),
                steal_restart: !mono,
                ..EnvParams::default()
            };
        }
    }
}

/// Knob offset that reaches, at full source, where an old matrix depth `amt` took an envelope field:
/// times moved along a log law (attack 0.5..5000 ms, decay and release 5..8000 ms), hold linearly over
/// 0..2000 ms and the curve offset by `4^(2m)`. Sustain and delay keep their linear law. Unclamped.
pub fn legacy_mod_offset(p: &EnvParams, field: u32, amt: f32) -> f32 {
    if !amt.is_finite() {
        return 0.0;
    }
    let log = |ms: f32, lo: f32, hi: f32| {
        let r = (hi / lo).ln();
        lo * ((((ms.max(lo) / lo).ln() / r) + amt).clamp(0.0, 1.0) * r).exp()
    };
    let to = |base: f32, end: f32| ms_to_knob(end) - ms_to_knob(base);
    match field {
        F_ATTACK => to(p.attack_ms, log(p.attack_ms, 0.5, 5000.0)),
        F_HOLD => to(p.hold_ms, (p.hold_ms + amt * 2000.0).clamp(0.0, 2000.0)),
        F_DECAY => to(p.decay_ms, log(p.decay_ms, 5.0, 8000.0)),
        F_RELEASE => to(p.release_ms, log(p.release_ms, 5.0, 8000.0)),
        F_CURVE => 0.5 * amt,
        _ => amt,
    }
}

/// Rows aimed at an envelope field in an old patch or factory preset get the depth that reaches the
/// old law's full-scale endpoint, in the current convention (a bipolar row sweeps +/-amount/2), clamped
/// once. `old_bipolar`: bipolar depths are still the pre-BSP7 +/-amount; otherwise they are already
/// doubled, as factory rows are. Returns the rows converted (bit per slot).
pub fn migrate_legacy_mods(
    slots: &mut [crate::modulation::ModSlot],
    envs: &[EnvParams; NUM_ENVS],
    old_bipolar: bool,
) -> u64 {
    let mut rows = 0u64;
    for (n, s) in slots.iter_mut().enumerate() {
        let Some((i, k)) = env_of(s.dest) else { continue };
        let reach = if s.bipolar && !old_bipolar {
            0.5 * s.amount
        } else {
            s.amount
        };
        let off = legacy_mod_offset(&envs[i], k, reach);
        s.amount = (if s.bipolar { 2.0 * off } else { off }).clamp(-1.0, 1.0);
        if n < 64 {
            rows |= 1 << n;
        }
    }
    rows
}

// ---- Panel: knobs, readouts, graph, curve handles ----

/// Panel knobs: 0 ATK, 1 HOLD, 2 DEC, 3 SUS, 4 REL, 5 DELAY, 6 START, 7 END.
pub const KNOB_FIELDS: u32 = 8;

fn time_stage(field: u32) -> Option<usize> {
    STAGE_FIELDS.iter().position(|&f| f == field)
}

/// The param a panel knob writes: a note value in BPM mode, else the ms time or level.
pub fn knob_param(env: usize, p: &EnvParams, field: u32) -> u32 {
    match (field, time_stage(field)) {
        (_, Some(s)) if p.bpm_sync => extra_id(env, X_DIV + s as u32),
        (6, _) => extra_id(env, X_START),
        (7, _) => extra_id(env, X_END),
        (f, _) => base_id(env) + f,
    }
}

/// Matrix destination a panel knob shows its ring for and takes drops on: the ms time or level it
/// moves, in BPM mode too. None where the knob is no destination (END of ENV 1, which always lands on 0).
pub fn knob_mod_dest(env: usize, field: u32) -> Option<u32> {
    let id = match field {
        6 => extra_id(env, X_START),
        7 => extra_id(env, X_END),
        f if f < 6 => base_id(env) + f,
        _ => return None,
    };
    crate::modulation::is_mod_dest(id).then_some(id)
}

/// Knob position (0..1) of a param value.
pub fn knob_pos(env: usize, p: &EnvParams, field: u32, value: f32) -> f32 {
    let id = knob_param(env, p, field);
    if id >= extra_id(env, X_DIV) {
        return value / DIV_MAX as f32;
    }
    match field {
        f if time_stage(f).is_some() => ms_to_knob(value),
        F_DELAY => value / DELAY_MAX_MS,
        _ => value,
    }
    .clamp(0.0, 1.0)
}

/// Param value at a knob position.
pub fn knob_value(env: usize, p: &EnvParams, field: u32, pos: f32) -> f32 {
    let pos = pos.clamp(0.0, 1.0);
    if knob_param(env, p, field) >= extra_id(env, X_DIV) {
        return (pos * DIV_MAX as f32).round();
    }
    match field {
        f if time_stage(f).is_some() => knob_to_ms(pos),
        F_DELAY => pos * DELAY_MAX_MS,
        _ => pos,
    }
}

/// Knob position the engine runs at with matrix offset `offset` (a knob fraction) on the knob's param:
/// times move along the knob law, BPM note values show the note nearest the modulated time.
pub fn knob_mod_pos(env: usize, p: &EnvParams, field: u32, offset: f32, bpm: f32) -> f32 {
    let mut envs = [EnvParams::default(); NUM_ENVS];
    envs[env] = *p;
    let value = get_param(&envs, knob_param(env, p, field)).unwrap_or(0.0);
    let pos = knob_pos(env, p, field, value);
    if !offset.is_finite() || offset == 0.0 {
        return pos;
    }
    match time_stage(field) {
        Some(s) if p.bpm_sync => {
            let ms = knob_to_ms(ms_to_knob(division_ms(p.divs[s], bpm)) + offset);
            nearest_division(ms, bpm) as f32 / DIV_MAX as f32
        }
        _ => (pos + offset).clamp(0.0, 1.0),
    }
}

pub fn format_ms(ms: f32, out: &mut String) {
    let _ = if ms >= 10_000.0 {
        write!(out, "{:.1} s", ms / 1000.0)
    } else if ms >= 1000.0 {
        write!(out, "{:.2} s", ms / 1000.0)
    } else if ms >= 10.0 {
        write!(out, "{:.0} ms", ms)
    } else {
        write!(out, "{:.1} ms", ms)
    };
}

/// A stored level shown on the amplitude law (level²): `40·log10(v)` dB or `v²` percent.
pub fn format_level(v: f32, db: bool, out: &mut String) {
    let a = v.clamp(0.0, 1.0);
    let a = a * a;
    let _ = if db {
        if a <= 1e-6 {
            write!(out, "-inf dB")
        } else {
            write!(out, "{:.1} dB", 20.0 * a.log10() + 0.0)
        }
    } else if a * 100.0 >= 9.95 {
        write!(out, "{:.0}%", a * 100.0)
    } else {
        write!(out, "{:.1}%", a * 100.0)
    };
}

/// Readout of a knob at `pos`: ms/s, a note value in BPM mode, or a level in dB / %.
pub fn knob_readout(env: usize, p: &EnvParams, field: u32, pos: f32, level_db: bool, out: &mut String) {
    let v = knob_value(env, p, field, pos);
    if knob_param(env, p, field) >= extra_id(env, X_DIV) {
        out.push_str(DIVISIONS[(v as u8).min(DIV_MAX) as usize].label);
        return;
    }
    match field {
        F_SUSTAIN | 6 | 7 => format_level(v, level_db, out),
        _ => format_ms(v, out),
    }
}

/// Graph layout written by `graph`: header, nodes, handles, grid lines, then the polyline.
pub const GRAPH_HEADER: usize = 4; // polyline points, grid lines, total ms, sustain width ms
pub const GRAPH_NODES: usize = 6; // delay end, peak, hold end, sustain start, release start, end (x, y)
pub const GRAPH_HANDLES: usize = 3; // attack, decay, release (x, y, curve param id)
pub const GRAPH_SEG_POINTS: usize = 32;
pub const GRAPH_MAX_GRID: usize = 64;
pub const GRAPH_LEN: usize =
    GRAPH_HEADER + 2 * GRAPH_NODES + 3 * GRAPH_HANDLES + GRAPH_MAX_GRID + 2 * (3 * GRAPH_SEG_POINTS + 4);

/// Width in ms of the auto-zoomed (locked) graph.
pub fn auto_view_ms(p: &EnvParams, bpm: f32) -> f32 {
    let q = p.resolved(bpm);
    let [a, h, d, r] = q.times_ms();
    let timed = q.delay_ms + a + h + d + r;
    (timed + (timed * 0.25).max(1.0)).max(1.0)
}

/// Unlocked zoom (manual p.185): dragging up by `dy` pixels zooms in, down zooms out. `view_ms` 0 is
/// the locked auto-fit view.
pub fn zoom_view(p: &EnvParams, bpm: f32, view_ms: f32, dy: f32) -> f32 {
    let from = if view_ms > 0.0 { view_ms } else { auto_view_ms(p, bpm) };
    (from * 2.0_f32.powf(-dy / 80.0)).clamp(1.0, 4.0 * TIME_MAX_MS)
}

/// x (0..1 of the view width) and y (drawn level 0..1) of the envelope at `bpm`. `view_ms` 0 auto-fits
/// the whole envelope (locked); otherwise the view is that many ms wide and points past it have x > 1.
pub fn graph(env: usize, p: &EnvParams, bpm: f32, beat_grid: bool, view_ms: f32, out: &mut [f32]) -> usize {
    if out.len() < GRAPH_LEN {
        return 0;
    }
    let q = p.resolved(bpm);
    let [a, h, d, r] = q.times_ms();
    let dl = q.delay_ms;
    let timed = dl + a + h + d + r;
    let sus_w = (timed * 0.25).max(1.0);
    let span = (timed + sus_w).max(1.0);
    let total = if view_ms > 0.0 { view_ms } else { span };
    let xs = [dl, dl + a, dl + a + h, dl + a + h + d, dl + a + h + d + sus_w, span].map(|t| t / total);
    let (s, start, end) = (q.sustain, q.start, amp_end(env, &q));
    let ys = [start, 1.0, 1.0, s, s, end];
    let mut o = GRAPH_HEADER;
    for k in 0..GRAPH_NODES {
        out[o] = xs[k];
        out[o + 1] = ys[k];
        o += 2;
    }
    let segs = [(0usize, 1usize, start, 1.0), (2, 3, 1.0, s), (4, 5, s, end)];
    for (k, &(i, j, y0, y1)) in segs.iter().enumerate() {
        out[o] = 0.5 * (xs[i] + xs[j]);
        out[o + 1] = y0 + (y1 - y0) * stage_progress(0.5, q.stage_curve(k), k);
        out[o + 2] = curve_id(env, k) as f32;
        o += 3;
    }
    let grid_step = if beat_grid {
        let mut step = beat_ms(bpm) / 4.0;
        while total / step > 16.0 {
            step *= 2.0;
        }
        step
    } else {
        const STEPS: [f32; 15] = [
            0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0, 5000.0,
        ];
        STEPS.into_iter().find(|&s| total / s <= 12.0).unwrap_or(10_000.0)
    };
    let mut n_grid = 0;
    let mut t = grid_step;
    while t < total && n_grid < GRAPH_MAX_GRID {
        out[o + n_grid] = t / total;
        n_grid += 1;
        t += grid_step;
    }
    o += GRAPH_MAX_GRID;
    let mut n = 0;
    let mut push = |x: f32, y: f32| {
        out[o + 2 * n] = x;
        out[o + 2 * n + 1] = y;
        n += 1;
    };
    push(0.0, start);
    push(xs[0], start);
    for (k, &(i, j, y0, y1)) in segs.iter().enumerate() {
        if k > 0 {
            push(xs[i], y0);
        }
        for m in 1..=GRAPH_SEG_POINTS {
            let t = m as f32 / GRAPH_SEG_POINTS as f32;
            push(
                xs[i] + (xs[j] - xs[i]) * t,
                y0 + (y1 - y0) * stage_progress(t, q.stage_curve(k), k),
            );
        }
    }
    out[0] = n as f32;
    out[1] = n_grid as f32;
    out[2] = total;
    out[3] = sus_w;
    o + 2 * n
}

/// Level the release lands on: ENV 1 (the amp) always releases to 0.
pub fn amp_end(env: usize, p: &EnvParams) -> f32 {
    if env == 0 {
        0.0
    } else {
        p.end
    }
}

/// Curve param value that puts the `stage` handle (0 attack, 1 decay, 2 release) at drawn level `y`.
pub fn curve_from_handle(env: usize, p: &EnvParams, stage: usize, y: f32) -> f32 {
    let (from, to) = [(p.start, 1.0), (1.0, p.sustain), (p.sustain, amp_end(env, p))][stage.min(2)];
    let own = [p.atk_curve, p.dec_curve, p.rel_curve][stage.min(2)];
    if (to - from).abs() < 1e-4 {
        return own;
    }
    (curve_from_midpoint((y - from) / (to - from), stage == 0) - offset_sign(stage) * 50.0 * p.curve).clamp(0.0, 100.0)
}

#[cfg(test)]
#[path = "envelope_tests.rs"]
mod tests;

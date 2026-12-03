//! Serum 2-inspired Modulation System:
//! - 3 AHDSR Envelopes (ENV 1 Amp w/ quadratic sustain, ENV 2, ENV 3)
//! - 4 LFOs with Normal (8 bass shapes), Chaos Lorenz, Chaos Rössler, S&H, and Path modes
//! - 4 Performance Macros
//! - 32-Slot Modulation Matrix: any continuous parameter is a destination (Synth AND MAutoDynamicEq)

use crate::math::Rng;
use std::f32::consts::TAU;

pub const NUM_ENVS: usize = 4;
pub const NUM_LFOS: usize = 10;
pub const NUM_MACROS: usize = 8;
pub const LFO_CUSTOM_POINTS: usize = 16;
pub const NUM_MOD_SLOTS: usize = 32;
/// 100% modulation spans the whole knob: 20 Hz..20 kHz and 0.05..40 Hz.
pub const CUTOFF_MOD_OCT: f32 = 9.965_784;
pub const LFO_RATE_MOD_OCT: f32 = 9.643_856;

/// Rescales an amount written for the pre-full-range engine (5 oct cutoff, 0.7 resonance, 3 oct LFO rate).
pub fn legacy_amount_scale(dest: u32) -> f32 {
    match dest {
        182 | 192 => 5.0 / CUTOFF_MOD_OCT,
        183 | 193 => 0.7 / 0.98,
        230..=269 | 1100..=1159 if dest % 10 == 3 => 3.0 / LFO_RATE_MOD_OCT,
        _ => 1.0,
    }
}

pub const MOD_SLOT_PARAM_BASE: u32 = 800;
pub const MOD_SLOT_PARAM_STRIDE: u32 = 8;
pub const MOD_SLOT_OUTPUT_BASE: u32 = 1820;
pub const PITCH_BEND_RANGE_ST: f32 = 12.0;

#[derive(Clone, Copy, Debug)]
pub struct EnvParams {
    pub attack_ms: f32,  // 0.5..5000
    pub hold_ms: f32,    // 0..2000
    pub decay_ms: f32,   // 5..8000
    pub sustain: f32,    // 0..1
    pub release_ms: f32, // 5..8000
    pub delay_ms: f32,   // 0..2000
    pub curve: f32,      // -1 (snappy) .. 1 (bulgy), 0 = classic
    pub looping: bool,   // restart at attack once decay lands (AHD loop)
    pub atk_curve: f32,  // per-stage curves, added to `curve`
    pub dec_curve: f32,
    pub rel_curve: f32,
}

impl Default for EnvParams {
    fn default() -> Self {
        Self {
            attack_ms: 4.0,
            hold_ms: 0.0,
            decay_ms: 350.0,
            sustain: 0.72,
            release_ms: 180.0,
            delay_ms: 0.0,
            curve: 0.0,
            looping: false,
            atk_curve: 0.0,
            dec_curve: 0.0,
            rel_curve: 0.0,
        }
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

#[derive(Clone, Copy, Debug)]
pub struct EnvState {
    stage: EnvStage,
    pub value: f32,
    raw: f32,
    seg_from: f32,
    hold_counter: f32,
}

impl Default for EnvState {
    fn default() -> Self {
        Self {
            stage: EnvStage::Idle,
            value: 0.0,
            raw: 0.0,
            seg_from: 0.0,
            hold_counter: 0.0,
        }
    }
}

#[inline(always)]
fn env_shape(n: f32, curve: f32) -> f32 {
    if curve.abs() < 1e-3 {
        n
    } else {
        n.clamp(0.0, 1.0).powf(4.0_f32.powf(-curve))
    }
}

/// Exponent of a falling stage at curve 0: close to the exponential fall it replaces.
pub const ENV_FALL_EXP: f32 = 3.0;

/// Falling stage: `n` runs 1 -> 0 linearly over the stage time and lands exactly on 0.
#[inline(always)]
fn env_fall_shape(n: f32, curve: f32) -> f32 {
    let n = n.clamp(0.0, 1.0);
    if curve.abs() < 1e-3 {
        n * n * n
    } else {
        n.powf(ENV_FALL_EXP * 4.0_f32.powf(-curve))
    }
}

impl EnvState {
    pub fn note_on(&mut self, retrigger_from_zero: bool) {
        self.stage = EnvStage::Delay;
        self.hold_counter = -1.0;
        if retrigger_from_zero {
            self.value = 0.0;
        }
        self.raw = self.value;
        self.seg_from = self.value;
    }

    pub fn note_off(&mut self) {
        if self.stage != EnvStage::Idle {
            self.stage = EnvStage::Release;
            self.seg_from = self.value.max(1e-6);
            self.raw = 1.0;
        }
    }

    pub fn is_active(&self) -> bool {
        self.stage != EnvStage::Idle
    }

    #[inline(always)]
    pub fn process(&mut self, p: &EnvParams, sample_rate: f32, is_amp: bool) -> f32 {
        let sustain = p.sustain.clamp(0.0, 1.0);
        let atk_curve = (p.curve + p.atk_curve).clamp(-1.0, 1.0);
        if self.stage == EnvStage::Delay {
            if self.hold_counter < 0.0 {
                self.hold_counter = p.delay_ms.max(0.0) * 0.001 * sample_rate;
            }
            self.hold_counter -= 1.0;
            if self.hold_counter <= 0.0 {
                self.stage = EnvStage::Attack;
                self.raw = 0.0;
                self.seg_from = self.value;
            }
        }
        match self.stage {
            EnvStage::Idle => {
                self.value = 0.0;
            }
            EnvStage::Delay => {}
            EnvStage::Attack => {
                let inc = 1.0 / ((p.attack_ms.max(0.5) * 0.001) * sample_rate).max(1.0);
                self.raw += inc;
                if self.raw >= 1.0 {
                    self.raw = 1.0;
                    self.value = 1.0;
                    if p.hold_ms > 0.5 {
                        self.hold_counter = (p.hold_ms * 0.001) * sample_rate;
                        self.stage = EnvStage::Hold;
                    } else {
                        self.stage = EnvStage::Decay;
                    }
                } else {
                    self.value = self.seg_from + (1.0 - self.seg_from) * env_shape(self.raw, atk_curve);
                }
            }
            EnvStage::Hold => {
                self.value = 1.0;
                self.raw = 1.0;
                self.hold_counter -= 1.0;
                if self.hold_counter <= 0.0 {
                    self.stage = EnvStage::Decay;
                }
            }
            EnvStage::Decay => {
                self.raw -= 1.0 / ((p.decay_ms.max(1.0) * 0.001) * sample_rate).max(1.0);
                if self.raw <= 0.0 {
                    self.raw = 0.0;
                    self.value = sustain;
                    if p.looping {
                        self.stage = EnvStage::Attack;
                        self.seg_from = sustain;
                    } else {
                        self.stage = EnvStage::Sustain;
                    }
                } else {
                    let curve = (p.curve + p.dec_curve).clamp(-1.0, 1.0);
                    self.value = sustain + (1.0 - sustain) * env_fall_shape(self.raw, curve);
                }
            }
            EnvStage::Sustain => {
                self.value = sustain;
                if p.looping {
                    self.stage = EnvStage::Attack;
                    self.raw = 0.0;
                    self.seg_from = sustain;
                }
            }
            EnvStage::Release => {
                self.raw -= 1.0 / ((p.release_ms.max(1.0) * 0.001) * sample_rate).max(1.0);
                if self.raw <= 0.0 {
                    self.value = 0.0;
                    self.raw = 0.0;
                    self.stage = EnvStage::Idle;
                } else {
                    let curve = (p.curve + p.rel_curve).clamp(-1.0, 1.0);
                    self.value = self.seg_from * env_fall_shape(self.raw, curve);
                }
            }
        }
        if is_amp {
            self.value * self.value
        } else {
            self.value
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum LfoMode {
    Normal = 0,
    ChaosLorenz = 1,
    ChaosRossler = 2,
    SampleAndHold = 3,
    Path = 4,
    Custom = 5,
}

impl LfoMode {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::ChaosLorenz,
            2 => Self::ChaosRossler,
            3 => Self::SampleAndHold,
            4 => Self::Path,
            5 => Self::Custom,
            _ => Self::Normal,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum LfoTrig {
    Free = 0,
    Retrig = 1,
    Envelope = 2,
}

impl LfoTrig {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Retrig,
            2 => Self::Envelope,
            _ => Self::Free,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct LfoParams {
    pub mode: LfoMode,
    pub shape: u8, // 0..7 for Normal
    pub trig: LfoTrig,
    pub rate_hz: f32, // 0.05..32 Hz
    pub bpm_sync: bool,
    pub sync_div: u8, // index into rhythmic divisions
    pub smooth: f32,  // 0..1
    pub phase: f32,   // 0..1
    pub delay_ms: f32, // 0..2000
    pub rise_ms: f32,  // 0..4000
    pub depth: f32,    // 0..1 output scale
    pub skew: f32,     // 0..1 phase warp, 0.5 neutral
    pub steps: u8,     // 0 = smooth, 2..32 = quantised levels
    pub invert: bool,
    pub direction: u8, // 0 forward, 1 reverse, 2 ping-pong
    pub mono: bool,
    pub loopback: f32, // envelope mode loop start, >= 1 = play once and hold
    pub trip_dot: u8,  // 0 straight, 1 triplet, 2 dotted
    pub host: bool,    // free-running phase anchored to the transport
    pub custom: [f32; LFO_CUSTOM_POINTS], // drawn shape, 0..1 per point
}

impl Default for LfoParams {
    fn default() -> Self {
        Self {
            mode: LfoMode::Normal,
            shape: 0,
            trig: LfoTrig::Retrig,
            rate_hz: 2.0,
            bpm_sync: true,
            sync_div: 4, // 1/4 note
            smooth: 0.05,
            phase: 0.0,
            delay_ms: 0.0,
            rise_ms: 0.0,
            depth: 1.0,
            skew: 0.5,
            steps: 0,
            invert: false,
            direction: 0,
            mono: false,
            loopback: 1.0,
            trip_dot: 0,
            host: true,
            custom: default_custom_shape(),
        }
    }
}

pub fn default_custom_shape() -> [f32; LFO_CUSTOM_POINTS] {
    let mut pts = [0.0; LFO_CUSTOM_POINTS];
    for (i, p) in pts.iter_mut().enumerate() {
        *p = 1.0 - i as f32 / (LFO_CUSTOM_POINTS - 1) as f32;
    }
    pts
}

pub fn eval_custom_shape(pts: &[f32; LFO_CUSTOM_POINTS], phase: f32) -> f32 {
    let x = phase.clamp(0.0, 1.0) * LFO_CUSTOM_POINTS as f32;
    let i0 = (x as usize).min(LFO_CUSTOM_POINTS - 1);
    let i1 = (i0 + 1) % LFO_CUSTOM_POINTS;
    let f = x - i0 as f32;
    pts[i0] + (pts[i1] - pts[i0]) * f
}

/// Beats per cycle: 4 bars, 2 bars, 1 bar, 1/2, 1/4, 1/8, 1/8T, 1/16, 1/16T, 1/32, 8 bars, 1/64
const SYNC_BEATS: [f32; 12] = [16.0, 8.0, 4.0, 2.0, 1.0, 0.5, 1.0 / 3.0, 0.25, 1.0 / 6.0, 0.125, 32.0, 0.0625];
pub const LFO_SYNC_DIVS: u8 = SYNC_BEATS.len() as u8;

pub fn sync_beats(p: &LfoParams) -> f32 {
    let b = SYNC_BEATS[(p.sync_div as usize).min(SYNC_BEATS.len() - 1)];
    match p.trip_dot {
        1 => b * 2.0 / 3.0,
        2 => b * 1.5,
        _ => b,
    }
}

#[derive(Clone, Copy, Debug)]
pub struct LfoState {
    pub phase: f32,
    pub value: f32,
    pub x_vis: f32,
    pub y_vis: f32,
    smoothed: f32,
    sh_val: f32,
    finished: bool,
    reversing: bool,
    sh_fresh: bool,
    snap: bool,
    hold: f32,
    hold_set: bool,
    age_s: f32,
    // Chaos ODE state
    cx: f32,
    cy: f32,
    cz: f32,
}

impl Default for LfoState {
    fn default() -> Self {
        Self {
            phase: 0.0,
            value: 0.0,
            x_vis: 0.0,
            y_vis: 0.0,
            smoothed: 0.0,
            sh_val: 0.0,
            finished: false,
            reversing: false,
            sh_fresh: true,
            snap: true,
            hold: 0.0,
            hold_set: false,
            age_s: 0.0,
            cx: 0.1,
            cy: 0.0,
            cz: 0.0,
        }
    }
}

impl LfoState {
    pub fn note_on(&mut self, p: &LfoParams) {
        self.age_s = 0.0;
        self.hold_set = false;
        if p.trig != LfoTrig::Free {
            self.phase = p.phase;
            self.finished = false;
            self.reversing = false;
            self.sh_fresh = true;
            self.snap = true;
        }
    }

    pub fn effective_rate_hz(p: &LfoParams, bpm: f32) -> f32 {
        if p.bpm_sync {
            (bpm.clamp(40.0, 240.0) / 60.0) / sync_beats(p)
        } else {
            p.rate_hz.clamp(0.05, 40.0)
        }
    }

    /// Tick at control rate (`dt` seconds). Returns output in [0, 1] for Normal/Path or [-1, 1] scaled to [0, 1].
    pub fn tick(&mut self, p: &LfoParams, bpm: f32, dt: f32, rate_mul: f32, rng: &mut Rng) -> f32 {
        let rate = Self::effective_rate_hz(p, bpm) * rate_mul;
        
        let raw = match p.mode {
            LfoMode::Normal | LfoMode::Custom => {
                if !self.finished {
                    self.phase += rate * dt;
                    if self.phase >= 1.0 {
                        if p.trig == LfoTrig::Envelope {
                            let lb = p.loopback.clamp(0.0, 1.0);
                            if lb < 0.999 {
                                self.phase = lb + (self.phase - 1.0) % (1.0 - lb);
                            } else {
                                self.phase = 1.0;
                                self.finished = true;
                            }
                        } else {
                            self.phase = self.phase.fract();
                            self.reversing = !self.reversing;
                        }
                    }
                }
                let graph = |pos: f32| {
                    let pos = match p.direction {
                        1 => 1.0 - pos,
                        2 if self.reversing => 1.0 - pos,
                        _ => pos,
                    };
                    let ph = skew_phase(pos, p.skew);
                    if p.mode == LfoMode::Custom {
                        eval_custom_shape(&p.custom, ph)
                    } else {
                        eval_lfo_shape(p.shape, ph)
                    }
                };
                let v = graph(self.phase);
                if !self.hold_set {
                    self.hold = if p.direction == 2 && self.reversing { graph(1.0) } else { graph(0.0) };
                    self.hold_set = true;
                }
                self.x_vis = self.phase;
                self.y_vis = v;
                v
            }
            LfoMode::ChaosLorenz => {
                // True Lorenz attractor (sigma=10, rho=28, beta=8/3)
                let step = (dt * rate * 0.35).clamp(0.0001, 0.012);
                let sigma = 10.0_f32;
                let rho = 28.0_f32;
                let beta = 8.0 / 3.0_f32;
                let dx = sigma * (self.cy - self.cx);
                let dy = self.cx * (rho - self.cz) - self.cy;
                let dz = self.cx * self.cy - beta * self.cz;
                self.cx = (self.cx + dx * step).clamp(-30.0, 30.0);
                self.cy = (self.cy + dy * step).clamp(-35.0, 35.0);
                self.cz = (self.cz + dz * step).clamp(0.0, 55.0);
                if !self.cx.is_finite() || (self.cx.abs() + self.cy.abs() < 1e-4) {
                    self.cx = 0.2;
                    self.cy = 0.1;
                    self.cz = 1.0;
                }
                self.x_vis = (self.cx / 22.0) * 0.5 + 0.5;
                self.y_vis = (self.cz / 48.0).clamp(0.0, 1.0);
                self.x_vis.clamp(0.0, 1.0)
            }
            LfoMode::ChaosRossler => {
                let step = (dt * rate * 2.4).clamp(0.0001, 0.03);
                if self.cx.abs() + self.cy.abs() < 1.0 {
                    self.cx = 4.0;
                    self.cy = -4.0;
                }
                let a = 0.2_f32;
                let b = 0.2_f32;
                let c = 5.7_f32;
                let dx = -self.cy - self.cz;
                let dy = self.cx + a * self.cy;
                let dz = b + self.cz * (self.cx - c);
                self.cx = (self.cx + dx * step).clamp(-20.0, 20.0);
                self.cy = (self.cy + dy * step).clamp(-20.0, 20.0);
                self.cz = (self.cz + dz * step).clamp(-5.0, 30.0);
                self.x_vis = (self.cx / 14.0) * 0.5 + 0.5;
                self.y_vis = (self.cy / 14.0) * 0.5 + 0.5;
                self.x_vis.clamp(0.0, 1.0)
            }
            LfoMode::SampleAndHold => {
                self.phase += rate * dt;
                if self.phase >= 1.0 || self.sh_fresh {
                    self.phase = self.phase.fract();
                    self.sh_val = rng.next_f32();
                    self.sh_fresh = false;
                }
                self.x_vis = self.phase;
                self.y_vis = self.sh_val;
                self.sh_val
            }
            LfoMode::Path => {
                // Serum 2 Path LFO: expressive 2D Lissajous curve
                self.phase = (self.phase + rate * dt).fract();
                let a = TAU * self.phase;
                let px = 0.5 + 0.45 * a.sin();
                let py = 0.5 + 0.45 * (2.0 * a + 0.5).cos();
                self.x_vis = px;
                self.y_vis = py;
                py
            }
        };

        let sm = if p.smooth <= 1e-4 {
            0.0
        } else {
            (-dt / (p.smooth * p.smooth * 0.12 + 1e-5)).exp()
        };
        self.age_s += dt;
        let since = self.age_s - p.delay_ms * 0.001;
        let fade = if since <= 0.0 {
            0.0
        } else if p.rise_ms > 0.5 {
            (since / (p.rise_ms * 0.001)).min(1.0)
        } else {
            1.0
        };
        if !self.hold_set {
            self.hold = raw;
            self.hold_set = true;
        }
        let post = |mut x: f32| {
            if p.steps >= 2 {
                let n = (p.steps - 1) as f32;
                x = (x.clamp(0.0, 1.0) * n).round() / n;
            }
            if p.invert { 1.0 - x } else { x }
        };
        let held = post(self.hold);
        let raw = (held + (post(raw) - held) * fade) * p.depth.clamp(0.0, 1.0);
        if self.snap {
            self.smoothed = raw;
            self.snap = false;
        }
        self.smoothed = self.smoothed * sm + raw * (1.0 - sm);
        self.value = self.smoothed;
        self.value
    }
}

#[inline(always)]
pub fn skew_phase(phase: f32, skew: f32) -> f32 {
    let k = skew.clamp(0.02, 0.98);
    if (k - 0.5).abs() < 1e-3 {
        phase
    } else if phase < k {
        0.5 * phase / k
    } else {
        0.5 + 0.5 * (phase - k) / (1.0 - k)
    }
}

pub fn eval_lfo_shape(shape: u8, phase: f32) -> f32 {
    let p = phase.clamp(0.0, 1.0);
    match shape {
        0 => 1.0 - (2.0 * p - 1.0).abs(),                                  // Triangle (Serum default)
        1 => 0.5 - 0.5 * (TAU * p).cos(),                                  // Sine Wobble
        2 => (1.0 - p).powf(2.2),                                          // Pluck / Bass Stab Decay
        3 => p.powf(1.8),                                                  // Swell / Rise
        4 => ((TAU * p).sin().abs()).powf(0.75),                           // Double-Bump Dubstep
        5 => (((p * 8.0).floor().min(7.0) / 7.0) * 0.85 + 0.15) * (1.0 - (p * 8.0).fract() * 0.4), // Step 8
        6 => if p < 0.25 { p * 4.0 } else { (1.0 - (p - 0.25) / 0.75).powf(1.6) }, // Sharkfin Growl
        7 => if p < 0.5 { 1.0 } else { 0.0 },                              // Gate / Square
        8 => 1.0 - p,                                                      // Saw Down
        9 => p,                                                            // Saw Up
        10 => (-6.0 * p).exp(),                                            // Exp Spike
        11 => 0.5 + 0.5 * (TAU * p).sin() * (TAU * 3.0 * p).cos(),         // Wub Triplet
        12 => if (p * 4.0).fract() < 0.5 { 1.0 - p * 0.6 } else { 0.0 },   // Trance Gate
        _ => { let h = (p * 2.0).fract(); (1.0 - h).powf(3.0) }            // Double Pluck
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum ModSource {
    None = 0,
    Env1 = 1,
    Env2 = 2,
    Env3 = 3,
    Lfo1 = 4,
    Lfo2 = 5,
    Lfo3 = 6,
    Lfo4 = 7,
    Macro1 = 8,
    Macro2 = 9,
    Macro3 = 10,
    Macro4 = 11,
    Velocity = 12,
    NotePitch = 13,
    Env4 = 14,
    Lfo5 = 15,
    Lfo6 = 16,
    Lfo7 = 17,
    Lfo8 = 18,
    Lfo9 = 19,
    Lfo10 = 20,
    Macro5 = 21,
    Macro6 = 22,
    Macro7 = 23,
    Macro8 = 24,
    ModWheel = 25,
    Aftertouch = 26,
    PitchBend = 27,
    NoteOnRand1 = 28,
    NoteOnRand2 = 29,
    NoteOnRandDiscrete = 30,
    NoteOnAlt1 = 31,
    NoteOnAlt2 = 32,
    ReleaseVelocity = 33,
    Fixed = 34,
    ActiveVoices = 35,
}

pub const NUM_MOD_SOURCES: usize = 36;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceKind {
    None,
    Env(usize),
    Lfo(usize),
    Macro(usize),
    Velocity,
    NotePitch,
    ModWheel,
    Aftertouch,
    PitchBend,
    NoteOnRand(usize),
    NoteOnRandDiscrete,
    NoteOnAlt(usize),
    ReleaseVelocity,
    Fixed,
    ActiveVoices,
}

impl ModSource {
    pub fn kind(self) -> SourceKind {
        match self as u8 {
            0 => SourceKind::None,
            n @ 1..=3 => SourceKind::Env(n as usize - 1),
            n @ 4..=7 => SourceKind::Lfo(n as usize - 4),
            n @ 8..=11 => SourceKind::Macro(n as usize - 8),
            12 => SourceKind::Velocity,
            13 => SourceKind::NotePitch,
            14 => SourceKind::Env(3),
            n @ 15..=20 => SourceKind::Lfo(n as usize - 11),
            n @ 21..=24 => SourceKind::Macro(n as usize - 17),
            25 => SourceKind::ModWheel,
            26 => SourceKind::Aftertouch,
            27 => SourceKind::PitchBend,
            n @ 28..=29 => SourceKind::NoteOnRand(n as usize - 28),
            30 => SourceKind::NoteOnRandDiscrete,
            n @ 31..=32 => SourceKind::NoteOnAlt(n as usize - 31),
            33 => SourceKind::ReleaseVelocity,
            34 => SourceKind::Fixed,
            _ => SourceKind::ActiveVoices,
        }
    }
}

impl ModSource {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Env1,
            2 => Self::Env2,
            3 => Self::Env3,
            4 => Self::Lfo1,
            5 => Self::Lfo2,
            6 => Self::Lfo3,
            7 => Self::Lfo4,
            8 => Self::Macro1,
            9 => Self::Macro2,
            10 => Self::Macro3,
            11 => Self::Macro4,
            12 => Self::Velocity,
            13 => Self::NotePitch,
            14 => Self::Env4,
            15 => Self::Lfo5,
            16 => Self::Lfo6,
            17 => Self::Lfo7,
            18 => Self::Lfo8,
            19 => Self::Lfo9,
            20 => Self::Lfo10,
            21 => Self::Macro5,
            22 => Self::Macro6,
            23 => Self::Macro7,
            24 => Self::Macro8,
            25 => Self::ModWheel,
            26 => Self::Aftertouch,
            27 => Self::PitchBend,
            28 => Self::NoteOnRand1,
            29 => Self::NoteOnRand2,
            30 => Self::NoteOnRandDiscrete,
            31 => Self::NoteOnAlt1,
            32 => Self::NoteOnAlt2,
            33 => Self::ReleaseVelocity,
            34 => Self::Fixed,
            35 => Self::ActiveVoices,
            _ => Self::None,
        }
    }
}

/// Named shortcuts for common destinations. A slot's destination is a parameter id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModDest {
    None,
    OscAWtPos,
    OscAWarp1,
    OscAWarp2,
    OscBWtPos,
    OscBWarp1,
    OscCWtPos,
    Filter1Cutoff,
    Filter1Res,
    Filter2Cutoff,
    Filter2Res,
    DistDrive,
    PitchAll,
    EqShift,
    EqBand1Freq,
    EqBand2Freq,
    EqBand3Freq,
    EqBand3DynGain,
    EqBand4Freq,
    EqBand4Gain,
}

impl ModDest {
    pub fn param_id(self) -> u32 {
        match self {
            Self::None => 0,
            Self::OscAWtPos => 106,
            Self::OscAWarp1 => 114,
            Self::OscAWarp2 => 116,
            Self::OscBWtPos => 126,
            Self::OscBWarp1 => 134,
            Self::OscCWtPos => 146,
            Self::Filter1Cutoff => 182,
            Self::Filter1Res => 183,
            Self::Filter2Cutoff => 192,
            Self::Filter2Res => 193,
            Self::DistDrive => 272,
            Self::PitchAll => 4,
            Self::EqShift => 402,
            Self::EqBand1Freq => 502,
            Self::EqBand2Freq => 532,
            Self::EqBand3Freq => 562,
            Self::EqBand3DynGain => 568,
            Self::EqBand4Freq => 592,
            Self::EqBand4Gain => 593,
        }
    }
}

/// True when a parameter id can be driven by the modulation matrix.
pub fn is_mod_dest(id: u32) -> bool {
    match id {
        4 | 10..=17 => true,
        100..=159 => matches!((id - 100) % 20, 5 | 6 | 8 | 9 | 10 | 14 | 16 | 17 | 18),
        163 | 164 | 172 | 173 => true,
        180..=199 => matches!(id % 10, 2..=6),
        230..=269 | 1100..=1159 => id % 10 == 3,
        272 | 273 | 276..=279 | 281 | 282 | 285 | 286 => true,
        1440..=1484 => crate::fx::FX_EXT[(id - 1440) as usize].3,
        402 => true,
        500..=709 => matches!((id - 500) % 30, 2 | 3 | 8),
        _ => false,
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ModSlot {
    pub source: ModSource,
    pub dest: u32,
    pub amount: f32, // -1.0..+1.0
    pub bipolar: bool,
    pub bypass: bool,
    pub aux: ModSource,
    pub curve: f32, // -1..+1 shaping of the source
    pub aux_invert: bool,
    pub output: f32, // 0..1 scale of the final modulation
}

impl ModSlot {
    pub fn new(source: ModSource, dest: ModDest, amount: f32, bipolar: bool) -> Self {
        Self { source, dest: dest.param_id(), amount, bipolar, bypass: false, aux: ModSource::None, curve: 0.0, aux_invert: false, output: 1.0 }
    }

    pub fn to(source: ModSource, param_id: u32, amount: f32, bipolar: bool) -> Self {
        let dest = if is_mod_dest(param_id) { param_id } else { 0 };
        Self { source, dest, amount, bipolar, bypass: false, aux: ModSource::None, curve: 0.0, aux_invert: false, output: 1.0 }
    }
}

impl Default for ModSlot {
    fn default() -> Self {
        Self { source: ModSource::None, dest: 0, amount: 0.0, bipolar: false, bypass: false, aux: ModSource::None, curve: 0.0, aux_invert: false, output: 1.0 }
    }
}

pub const FX_MOD_LEN: usize = 18;

#[derive(Clone, Copy, Debug)]
pub struct ModTargets {
    pub osc_wt: [f32; 3],
    pub osc_w1: [f32; 3],
    pub osc_w2: [f32; 3],
    pub osc_level: [f32; 3],
    pub osc_pitch_st: [f32; 3],
    pub f1_cutoff_oct: f32,
    pub f1_res: f32,
    pub f2_cutoff_oct: f32,
    pub f2_res: f32,
    pub pitch_st: f32,
    pub lfo_rate_oct: [f32; NUM_LFOS],
    /// Offsets for FX params, indexed by `param id - 270`.
    pub fx: [f32; FX_MOD_LEN],
    /// Offsets for extended FX params, indexed by `param id - 1440`, in units of full range.
    pub fx_ext: [f32; crate::fx::FX_EXT_LEN],
    pub eq_shift_st: f32,
    pub eq_band_freq_st: [f32; 7],
    pub eq_band_gain_db: [f32; 7],
    pub eq_band_dyn_db: [f32; 7],
}

impl Default for ModTargets {
    fn default() -> Self {
        Self {
            osc_wt: [0.0; 3],
            osc_w1: [0.0; 3],
            osc_w2: [0.0; 3],
            osc_level: [0.0; 3],
            osc_pitch_st: [0.0; 3],
            f1_cutoff_oct: 0.0,
            f1_res: 0.0,
            f2_cutoff_oct: 0.0,
            f2_res: 0.0,
            pitch_st: 0.0,
            lfo_rate_oct: [0.0; NUM_LFOS],
            fx: [0.0; FX_MOD_LEN],
            fx_ext: [0.0; crate::fx::FX_EXT_LEN],
            eq_shift_st: 0.0,
            eq_band_freq_st: [0.0; 7],
            eq_band_gain_db: [0.0; 7],
            eq_band_dyn_db: [0.0; 7],
        }
    }
}

/// Parameter id of field `k` of LFO `idx` (LFO 1-4 at 230.., LFO 5-10 at 1100..).
pub fn lfo_param_id(idx: usize, k: u32) -> u32 {
    if idx < 4 { 230 + idx as u32 * 10 + k } else { 1100 + (idx as u32 - 4) * 10 + k }
}

#[cfg(test)]
mod lfo_tests {
    use super::*;

    const DT: f32 = 1.0 / 1000.0;

    fn run(p: &LfoParams, secs: f32) -> Vec<f32> {
        let mut st = LfoState::default();
        let mut rng = Rng::new(7);
        st.note_on(p);
        (0..(secs / DT) as usize).map(|_| st.tick(p, 120.0, DT, 1.0, &mut rng)).collect()
    }

    fn hz(shape: u8, rate: f32) -> LfoParams {
        LfoParams { shape, rate_hz: rate, bpm_sync: false, smooth: 0.0, ..Default::default() }
    }

    #[test]
    fn delay_and_rise_hold_the_leftmost_graph_value() {
        let p = LfoParams { delay_ms: 300.0, rise_ms: 400.0, ..hz(8, 10.0) };
        let out = run(&p, 1.5);
        assert!(out[..290].iter().all(|v| (v - 1.0).abs() < 1e-3), "saw-down holds 1.0 during delay");
        let mid = out[450..550].iter().cloned().fold(1.0_f32, f32::min);
        assert!(mid > 0.4, "half-risen shape stays near the held value: {mid}");
        let late = out[1200..].iter().cloned().fold(1.0_f32, f32::min);
        assert!(late < 0.05, "full shape after rise: {late}");
    }

    #[test]
    fn direction_reverse_and_ping_pong() {
        let fwd = run(&hz(9, 1.0), 2.0);
        let rev = run(&LfoParams { direction: 1, ..hz(9, 1.0) }, 2.0);
        let pp = run(&LfoParams { direction: 2, ..hz(9, 1.0) }, 2.0);
        assert!(fwd[250] < 0.3 && rev[250] > 0.7);
        assert!((pp[250] - fwd[250]).abs() < 0.01, "first pass forward");
        assert!((pp[1250] - rev[250]).abs() < 0.02, "second pass backward: {}", pp[1250]);
        assert!((pp[990] - pp[1010]).abs() < 0.05, "ping-pong has no jump at the turn");
    }

    #[test]
    fn envelope_mode_stops_or_loops_back() {
        let once = LfoParams { trig: LfoTrig::Envelope, ..hz(9, 2.0) };
        let out = run(&once, 2.0);
        assert!(out[600..].iter().all(|v| (v - 1.0).abs() < 1e-3), "holds the last point");
        let looped = LfoParams { loopback: 0.5, ..once };
        let out = run(&looped, 2.0);
        let (lo, hi) = out[600..].iter().fold((1.0_f32, 0.0_f32), |(a, b), v| (a.min(*v), b.max(*v)));
        assert!(lo > 0.49 && lo < 0.53 && hi > 0.97, "cycles between loopback and end: {lo}..{hi}");
    }

    #[test]
    fn triplet_and_dotted_scale_the_synced_rate() {
        let base = LfoParams { sync_div: 4, ..Default::default() };
        let r = LfoState::effective_rate_hz(&base, 120.0);
        assert!((r - 2.0).abs() < 1e-4);
        assert!((LfoState::effective_rate_hz(&LfoParams { trip_dot: 1, ..base }, 120.0) - 3.0).abs() < 1e-4);
        assert!((LfoState::effective_rate_hz(&LfoParams { trip_dot: 2, ..base }, 120.0) - 4.0 / 3.0).abs() < 1e-4);
    }

    #[test]
    fn retrigger_starts_at_the_shape_not_a_stale_value() {
        let p = LfoParams { smooth: 0.8, ..hz(8, 1.0) };
        let mut st = LfoState::default();
        let mut rng = Rng::new(1);
        st.note_on(&p);
        for _ in 0..900 {
            st.tick(&p, 120.0, DT, 1.0, &mut rng);
        }
        st.note_on(&p);
        let first = st.tick(&p, 120.0, DT, 1.0, &mut rng);
        assert!(first > 0.95, "smoothing must not drag the restart from the old value: {first}");
    }

    #[test]
    fn sample_and_hold_draws_a_new_value_each_note() {
        let p = LfoParams { mode: LfoMode::SampleAndHold, phase: 0.3, ..hz(0, 0.5) };
        let mut st = LfoState::default();
        let mut rng = Rng::new(3);
        st.note_on(&p);
        let a = st.tick(&p, 120.0, DT, 1.0, &mut rng);
        st.note_on(&p);
        let b = st.tick(&p, 120.0, DT, 1.0, &mut rng);
        assert!(a != b);
    }
}

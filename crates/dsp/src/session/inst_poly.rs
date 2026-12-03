// Ported from SoundCraft (MIT OR Apache-2.0), crates/dsp/src/plugins/synth.rs
//! POLY SYNTH: 16 voices, two band-limited oscillators, resonant low-pass with its own ADSR,
//! amp ADSR, glide. Rendered one sample at a time.

use super::automation::{ParamSpec, KIND_INT, KIND_LINEAR, KIND_TOGGLE};
use core::f32::consts::PI;

/// One instrument parameter: range, default, value kind (automation kinds), log taper, unit,
/// choice labels.
#[derive(Clone, Copy, Debug)]
pub struct InstParam {
    pub name: &'static str,
    pub min: f32,
    pub max: f32,
    pub def: f32,
    pub kind: u8,
    pub log: bool,
    pub unit: &'static str,
    pub choices: &'static [&'static str],
}

impl InstParam {
    /// Clamps a value into range (NaN = default); whole numbers for choices and switches.
    pub fn clamp(&self, v: f32) -> f32 {
        let v = if v.is_nan() { self.def } else { v }.clamp(self.min, self.max);
        if self.kind == KIND_LINEAR {
            v
        } else {
            v.round().clamp(self.min, self.max)
        }
    }

    pub fn spec(&self, id: u32) -> ParamSpec {
        ParamSpec { param: id, name: self.name, min: self.min, max: self.max, def: self.def, kind: self.kind }
    }
}

pub(crate) const fn lin(name: &'static str, min: f32, max: f32, def: f32, unit: &'static str) -> InstParam {
    InstParam { name, min, max, def, kind: KIND_LINEAR, log: false, unit, choices: &[] }
}

pub(crate) const fn log(name: &'static str, min: f32, max: f32, def: f32, unit: &'static str) -> InstParam {
    InstParam { name, min, max, def, kind: KIND_LINEAR, log: true, unit, choices: &[] }
}

pub(crate) const fn int(name: &'static str, min: f32, max: f32, def: f32, unit: &'static str) -> InstParam {
    InstParam { name, min, max, def, kind: KIND_INT, log: false, unit, choices: &[] }
}

pub(crate) const fn toggle(name: &'static str, on: bool) -> InstParam {
    InstParam { name, min: 0.0, max: 1.0, def: if on { 1.0 } else { 0.0 }, kind: KIND_TOGGLE, log: false, unit: "", choices: &[] }
}

pub(crate) const fn choice(name: &'static str, choices: &'static [&'static str], def: usize) -> InstParam {
    InstParam { name, min: 0.0, max: (choices.len() - 1) as f32, def: def as f32, kind: KIND_INT, log: false, unit: "", choices }
}

const WAVES: &[&str] = &["SAW", "SQUARE", "SINE", "TRIANGLE"];

pub mod p {
    pub const OSC1_WAVE: u32 = 0;
    pub const OSC2_WAVE: u32 = 1;
    pub const OSC2_SEMI: u32 = 2;
    pub const OSC2_DETUNE: u32 = 3;
    pub const OSC_MIX: u32 = 4;
    pub const CUTOFF: u32 = 5;
    pub const RESONANCE: u32 = 6;
    pub const FILTER_ENV: u32 = 7;
    pub const AMP_A: u32 = 8;
    pub const AMP_D: u32 = 9;
    pub const AMP_S: u32 = 10;
    pub const AMP_R: u32 = 11;
    pub const FILT_A: u32 = 12;
    pub const FILT_D: u32 = 13;
    pub const FILT_S: u32 = 14;
    pub const FILT_R: u32 = 15;
    pub const GLIDE: u32 = 16;
    pub const VELOCITY: u32 = 17;
    pub const LEVEL: u32 = 18;
}

pub const NUM_PARAMS: usize = 19;

pub static PARAMS: [InstParam; NUM_PARAMS] = [
    choice("OSC 1", WAVES, 0),
    choice("OSC 2", WAVES, 0),
    int("OSC 2 PITCH", -24.0, 24.0, 0.0, "st"),
    lin("OSC 2 DETUNE", -100.0, 100.0, 7.0, "ct"),
    lin("OSC MIX", 0.0, 100.0, 50.0, "%"),
    log("CUTOFF", 20.0, 20000.0, 2000.0, "Hz"),
    lin("RESONANCE", 0.0, 100.0, 20.0, "%"),
    lin("FILTER ENV", -100.0, 100.0, 30.0, "%"),
    log("AMP ATTACK", 0.5, 5000.0, 5.0, "ms"),
    log("AMP DECAY", 1.0, 5000.0, 200.0, "ms"),
    lin("AMP SUSTAIN", 0.0, 100.0, 70.0, "%"),
    log("AMP RELEASE", 1.0, 10000.0, 300.0, "ms"),
    log("FILTER ATTACK", 0.5, 5000.0, 5.0, "ms"),
    log("FILTER DECAY", 1.0, 5000.0, 300.0, "ms"),
    lin("FILTER SUSTAIN", 0.0, 100.0, 30.0, "%"),
    log("FILTER RELEASE", 1.0, 10000.0, 300.0, "ms"),
    lin("GLIDE", 0.0, 1000.0, 0.0, "ms"),
    lin("VELOCITY", 0.0, 100.0, 70.0, "%"),
    lin("LEVEL", -48.0, 6.0, -6.0, "dB"),
];

pub const VOICES: usize = 16;
const SILENT: f32 = 1.0e-5;
const FORMAT: u32 = 1;

#[inline]
pub(crate) fn ms_to_samples(ms: f32, sr: f32) -> f32 {
    let s = ms * 0.001 * sr;
    if s.is_finite() {
        s.max(0.0)
    } else {
        0.0
    }
}

#[inline]
pub(crate) fn time_coef(ms: f32, sr: f32) -> f32 {
    let n = ms_to_samples(ms, sr);
    if n < 1.0e-3 {
        0.0
    } else {
        (-1.0 / n).exp()
    }
}

#[inline]
fn flush(x: f32) -> f32 {
    let a = x.abs();
    if (a > 1.0e-25) & (a < f32::INFINITY) {
        x
    } else {
        0.0
    }
}

#[inline]
pub(crate) fn db_to_gain(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

pub(crate) fn sane_sr(sr: f32) -> f32 {
    if sr.is_finite() && sr >= 1000.0 {
        sr.min(1_536_000.0)
    } else {
        48_000.0
    }
}

#[inline]
fn note_hz(note: f32) -> f32 {
    440.0 * 2f32.powf((note - 69.0) / 12.0)
}

/// One-pole parameter smoother.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Smoother {
    cur: f32,
    target: f32,
    coef: f32,
}

impl Smoother {
    pub(crate) fn new(v: f32, ms: f32, sr: f32) -> Self {
        Self { cur: v, target: v, coef: time_coef(ms, sr) }
    }

    pub(crate) fn set(&mut self, v: f32) {
        if v.is_finite() {
            self.target = v;
        }
    }

    pub(crate) fn snap(&mut self) {
        self.cur = self.target;
    }

    #[inline]
    pub(crate) fn next(&mut self) -> f32 {
        if self.cur != self.target {
            self.cur = self.target + (self.cur - self.target) * self.coef;
            if (self.cur - self.target).abs() <= 1.0e-6 * (1.0 + self.target.abs()) {
                self.cur = self.target;
            }
        }
        self.cur
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Stage {
    Idle,
    Attack,
    Decay,
    Sustain,
    Release,
}

/// Linear-attack, exponential decay/release ADSR; decay and release times are "to -60 dB".
#[derive(Debug, Clone, Copy)]
pub(crate) struct Adsr {
    pub(crate) stage: Stage,
    pub(crate) level: f32,
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct AdsrRates {
    attack: f32,
    decay: f32,
    sustain: f32,
    release: f32,
}

impl AdsrRates {
    pub(crate) fn new(a_ms: f32, d_ms: f32, s: f32, r_ms: f32, sr: f32) -> Self {
        let exp60 = |ms: f32| (0.001f32.ln() / ms_to_samples(ms, sr).max(1.0)).exp();
        Self { attack: 1.0 / ms_to_samples(a_ms, sr).max(1.0), decay: exp60(d_ms), sustain: s.clamp(0.0, 1.0), release: exp60(r_ms) }
    }
}

impl Adsr {
    pub(crate) const fn new() -> Self {
        Self { stage: Stage::Idle, level: 0.0 }
    }

    pub(crate) fn gate_on(&mut self) {
        self.stage = Stage::Attack;
    }

    pub(crate) fn gate_off(&mut self) {
        if self.stage != Stage::Idle {
            self.stage = Stage::Release;
        }
    }

    #[inline]
    pub(crate) fn next(&mut self, r: &AdsrRates) -> f32 {
        match self.stage {
            Stage::Idle => self.level = 0.0,
            Stage::Attack => {
                self.level += r.attack;
                if self.level >= 1.0 {
                    self.level = 1.0;
                    self.stage = Stage::Decay;
                }
            }
            Stage::Decay => {
                self.level = r.sustain + (self.level - r.sustain) * r.decay;
                if (self.level - r.sustain).abs() < 1e-4 {
                    self.stage = Stage::Sustain;
                }
            }
            Stage::Sustain => self.level = r.sustain,
            Stage::Release => {
                self.level *= r.release;
                if self.level < SILENT {
                    self.level = 0.0;
                    self.stage = Stage::Idle;
                }
            }
        }
        self.level
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Wave {
    Saw,
    Square,
    Sine,
    Triangle,
}

fn wave(i: f32) -> Wave {
    match i.round() as i32 {
        1 => Wave::Square,
        2 => Wave::Sine,
        3 => Wave::Triangle,
        _ => Wave::Saw,
    }
}

#[inline]
fn poly_blep(t: f32, dt: f32) -> f32 {
    if dt <= 0.0 {
        0.0
    } else if t < dt {
        let t = t / dt;
        2.0 * t - t * t - 1.0
    } else if t > 1.0 - dt {
        let t = (t - 1.0) / dt;
        t * t + 2.0 * t + 1.0
    } else {
        0.0
    }
}

/// PolyBLEP phase-accumulator oscillator, peaks at +-1.
#[derive(Debug, Clone, Copy)]
struct Osc {
    phase: f32,
}

impl Osc {
    #[inline]
    fn next(&mut self, w: Wave, inc: f32) -> f32 {
        let dt = if inc.is_finite() { inc.clamp(0.0, 0.49) } else { 0.0 };
        let t = self.phase;
        let out = match w {
            Wave::Sine => (t * core::f32::consts::TAU).sin(),
            Wave::Saw => 2.0 * t - 1.0 - poly_blep(t, dt),
            Wave::Square => {
                let naive = if t < 0.5 { 1.0 } else { -1.0 };
                let t2 = if t + 0.5 >= 1.0 { t - 0.5 } else { t + 0.5 };
                naive + poly_blep(t, dt) - poly_blep(t2, dt)
            }
            Wave::Triangle => {
                let u = t + 0.25;
                let u = if u >= 1.0 { u - 1.0 } else { u };
                1.0 - 4.0 * (u - 0.5).abs()
            }
        };
        self.phase += dt;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        out
    }
}

/// Topology-preserving state-variable low-pass.
#[derive(Debug, Clone, Copy, Default)]
struct Svf {
    ic1: f32,
    ic2: f32,
}

impl Svf {
    #[inline]
    fn lowpass(&mut self, x: f32, g: f32, k: f32) -> f32 {
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;
        let v3 = x - self.ic2;
        let v1 = a1 * self.ic1 + a2 * v3;
        let v2 = self.ic2 + a2 * self.ic1 + a3 * v3;
        self.ic1 = flush(2.0 * v1 - self.ic1);
        self.ic2 = flush(2.0 * v2 - self.ic2);
        if v2.is_finite() {
            v2
        } else {
            *self = Svf::default();
            0.0
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Voice {
    note: u8,
    vel: f32,
    freq: f32,
    target: f32,
    osc1: Osc,
    osc2: Osc,
    amp: Adsr,
    filt: Adsr,
    svf: Svf,
    held: bool,
}

impl Voice {
    const fn new() -> Self {
        Self { note: 0, vel: 0.0, freq: 440.0, target: 440.0, osc1: Osc { phase: 0.0 }, osc2: Osc { phase: 0.0 }, amp: Adsr::new(), filt: Adsr::new(), svf: Svf { ic1: 0.0, ic2: 0.0 }, held: false }
    }

    fn active(&self) -> bool {
        self.amp.stage != Stage::Idle
    }
}

/// The POLY SYNTH instrument of a MIDI track.
pub struct PolySynth {
    v: [f32; NUM_PARAMS],
    sr: f32,
    voices: [Voice; VOICES],
    amp_rates: AdsrRates,
    filt_rates: AdsrRates,
    glide_coef: f32,
    ratio2: f32,
    last_freq: Option<f32>,
    level: Smoother,
    cutoff: Smoother,
    bend: f32,
}

impl PolySynth {
    pub fn new(sr: f32) -> Self {
        let sr = sane_sr(sr);
        let mut s = Self {
            v: core::array::from_fn(|i| PARAMS[i].def),
            sr,
            voices: [Voice::new(); VOICES],
            amp_rates: AdsrRates::default(),
            filt_rates: AdsrRates::default(),
            glide_coef: 0.0,
            ratio2: 1.0,
            last_freq: None,
            level: Smoother::new(0.5, 20.0, sr),
            cutoff: Smoother::new(2000.0, 20.0, sr),
            bend: 1.0,
        };
        s.update();
        s.level.snap();
        s.cutoff.snap();
        s
    }

    #[inline]
    fn pv(&self, id: u32) -> f32 {
        self.v[id as usize]
    }

    fn update(&mut self) {
        let sr = self.sr;
        let v = |i: u32| self.v[i as usize];
        self.amp_rates = AdsrRates::new(v(p::AMP_A), v(p::AMP_D), v(p::AMP_S) / 100.0, v(p::AMP_R), sr);
        self.filt_rates = AdsrRates::new(v(p::FILT_A), v(p::FILT_D), v(p::FILT_S) / 100.0, v(p::FILT_R), sr);
        let glide = v(p::GLIDE);
        self.glide_coef = if glide < 0.5 { 0.0 } else { time_coef(glide / 3.0, sr) };
        self.ratio2 = 2f32.powf((v(p::OSC2_SEMI) + v(p::OSC2_DETUNE) / 100.0) / 12.0);
        self.level.set(db_to_gain(v(p::LEVEL)));
        self.cutoff.set(v(p::CUTOFF));
    }

    /// Sets a parameter (clamped); false for an unknown id.
    pub fn set(&mut self, id: u32, val: f32) -> bool {
        let Some(info) = PARAMS.get(id as usize) else { return false };
        let c = info.clamp(val);
        if self.v[id as usize] != c {
            self.v[id as usize] = c;
            self.update();
        }
        true
    }

    pub fn get(&self, id: u32) -> f32 {
        self.v.get(id as usize).copied().unwrap_or(0.0)
    }

    /// Pitch bend in semitones.
    pub fn set_bend(&mut self, st: f32) {
        self.bend = if st.is_finite() { 2f32.powf(st.clamp(-48.0, 48.0) / 12.0) } else { 1.0 };
    }

    /// Note on with velocity 0..1 (0 = note off).
    pub fn note_on(&mut self, note: u8, vel: f32) {
        if !(vel > 0.0) {
            self.note_off(note);
            return;
        }
        let note = note.min(127);
        let freq = note_hz(f32::from(note));
        let idx = self
            .voices
            .iter()
            .position(|v| v.active() && v.note == note)
            .or_else(|| self.voices.iter().position(|v| !v.active()))
            .or_else(|| self.voices.iter().enumerate().min_by(|(_, a), (_, b)| (a.held, a.amp.level).partial_cmp(&(b.held, b.amp.level)).unwrap_or(core::cmp::Ordering::Equal)).map(|(i, _)| i))
            .unwrap_or(0);
        let sens = self.pv(p::VELOCITY) / 100.0;
        let glide = self.glide_coef > 0.0;
        let start = if glide { self.last_freq.unwrap_or(freq) } else { freq };
        let v = &mut self.voices[idx];
        let was_active = v.active();
        v.note = note;
        v.vel = (1.0 - sens) + sens * vel.min(1.0);
        v.target = freq;
        v.freq = if was_active && glide { v.freq } else { start };
        if !was_active {
            v.osc1.phase = 0.0;
            v.osc2.phase = 0.37;
            v.svf = Svf::default();
        }
        v.amp.gate_on();
        v.filt.gate_on();
        v.held = true;
        self.last_freq = Some(freq);
    }

    pub fn note_off(&mut self, note: u8) {
        for v in self.voices.iter_mut().filter(|v| v.held && v.note == note) {
            v.held = false;
            v.amp.gate_off();
            v.filt.gate_off();
        }
    }

    /// Releases every voice.
    pub fn all_off(&mut self) {
        for v in &mut self.voices {
            v.held = false;
            v.amp.gate_off();
            v.filt.gate_off();
        }
    }

    /// Silences at once.
    pub fn panic(&mut self) {
        self.voices = [Voice::new(); VOICES];
        self.last_freq = None;
        self.bend = 1.0;
        self.level.snap();
        self.cutoff.snap();
    }

    pub fn active_voices(&self) -> usize {
        self.voices.iter().filter(|v| v.active()).count()
    }

    pub fn is_idle(&self) -> bool {
        !self.voices.iter().any(|v| v.active())
    }

    /// Release tail in samples.
    pub fn tail_samples(&self) -> usize {
        ms_to_samples(self.pv(p::AMP_R), self.sr) as usize
    }

    /// One output sample (mono on both sides).
    #[inline]
    pub fn render(&mut self) -> (f32, f32) {
        let level = self.level.next();
        let cutoff = self.cutoff.next();
        if self.is_idle() {
            return (0.0, 0.0);
        }
        let sr = self.sr;
        let w1 = wave(self.pv(p::OSC1_WAVE));
        let w2 = wave(self.pv(p::OSC2_WAVE));
        let ratio2 = self.ratio2;
        let mix = self.pv(p::OSC_MIX) / 100.0;
        let k = 2.0 - 1.95 * (self.pv(p::RESONANCE) / 100.0);
        let env_oct = self.pv(p::FILTER_ENV) / 100.0 * 6.0;
        let nyq = sr * 0.45;
        let bend = self.bend;
        let glide = self.glide_coef;
        let mut out = 0.0;
        for v in &mut self.voices {
            if !v.active() {
                continue;
            }
            v.freq = if glide > 0.0 { v.target + (v.freq - v.target) * glide } else { v.target };
            let a = v.amp.next(&self.amp_rates);
            let fe = v.filt.next(&self.filt_rates);
            let s1 = v.osc1.next(w1, v.freq * bend / sr);
            let s2 = v.osc2.next(w2, v.freq * bend * ratio2 / sr);
            let raw = s1 * (1.0 - mix) + s2 * mix;
            let fc = (cutoff * 2f32.powf(env_oct * fe)).clamp(20.0, nyq);
            let g = (PI * fc / sr).tan();
            let y = v.svf.lowpass(raw, g, k);
            out += y * a * v.vel;
        }
        let y = out * 0.3 * level;
        let y = if y.is_finite() { y } else { 0.0 };
        (y, y)
    }

    pub fn write(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&FORMAT.to_le_bytes());
        out.extend_from_slice(&(NUM_PARAMS as u32).to_le_bytes());
        for v in &self.v {
            out.extend_from_slice(&v.to_le_bytes());
        }
    }

    /// Reads a block written by `write`; unknown trailing parameters are skipped.
    pub fn read(&mut self, d: &[u8], at: &mut usize) -> bool {
        let Some(vals) = read_params(d, at) else { return false };
        for (i, v) in vals.into_iter().enumerate() {
            if let Some(info) = PARAMS.get(i) {
                self.v[i] = info.clamp(v);
            }
        }
        self.update();
        true
    }
}

pub(crate) fn rd_u32(d: &[u8], at: &mut usize) -> Option<u32> {
    let b = d.get(*at..at.checked_add(4)?)?;
    *at += 4;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

pub(crate) fn read_params(d: &[u8], at: &mut usize) -> Option<Vec<f32>> {
    let mut i = *at;
    let _format = rd_u32(d, &mut i)?;
    let n = rd_u32(d, &mut i)? as usize;
    if n > 4096 {
        return None;
    }
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        out.push(f32::from_bits(rd_u32(d, &mut i)?));
    }
    *at = i;
    Some(out)
}

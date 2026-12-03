// Ported from SoundCraft (MIT OR Apache-2.0), crates/dsp/src/plugins/sampler.rs
//! SIMPLE SAMPLER: one pool sample across the keyboard, 32 voices, key and velocity zone, amp
//! ADSR, sample start, forward or ping-pong loop, gate or one-shot. Rendered one sample at a time.

use super::inst_poly::{choice, db_to_gain, int, lin, log, ms_to_samples, read_params, sane_sr, toggle, Adsr, AdsrRates, InstParam, Smoother, Stage};
use super::pool::{Sample, SamplePool};

const PLAY_MODES: &[&str] = &["GATE", "ONE SHOT"];
const LOOP_MODES: &[&str] = &["OFF", "FORWARD", "PING-PONG"];

pub mod p {
    pub const ROOT: u32 = 0;
    pub const TRANSPOSE: u32 = 1;
    pub const FINE: u32 = 2;
    pub const KEY_TRACK: u32 = 3;
    pub const KEY_LOW: u32 = 4;
    pub const KEY_HIGH: u32 = 5;
    pub const VEL_LOW: u32 = 6;
    pub const VEL_HIGH: u32 = 7;
    pub const VEL_SENS: u32 = 8;
    pub const ATTACK: u32 = 9;
    pub const DECAY: u32 = 10;
    pub const SUSTAIN: u32 = 11;
    pub const RELEASE: u32 = 12;
    pub const PLAY_MODE: u32 = 13;
    pub const START: u32 = 14;
    pub const LOOP_MODE: u32 = 15;
    pub const LOOP_START: u32 = 16;
    pub const LOOP_END: u32 = 17;
    pub const LEVEL: u32 = 18;
}

pub const NUM_PARAMS: usize = 19;

pub static PARAMS: [InstParam; NUM_PARAMS] = [
    int("ROOT NOTE", 0.0, 127.0, 60.0, "note"),
    int("TRANSPOSE", -48.0, 48.0, 0.0, "st"),
    lin("FINE TUNE", -100.0, 100.0, 0.0, "ct"),
    toggle("KEY TRACK", true),
    int("LOWEST KEY", 0.0, 127.0, 0.0, "note"),
    int("HIGHEST KEY", 0.0, 127.0, 127.0, "note"),
    int("LOWEST VEL", 1.0, 127.0, 1.0, ""),
    int("HIGHEST VEL", 1.0, 127.0, 127.0, ""),
    lin("VELOCITY", 0.0, 100.0, 70.0, "%"),
    log("ATTACK", 0.1, 5000.0, 1.0, "ms"),
    log("DECAY", 1.0, 10000.0, 300.0, "ms"),
    lin("SUSTAIN", 0.0, 100.0, 100.0, "%"),
    log("RELEASE", 1.0, 10000.0, 150.0, "ms"),
    choice("PLAY MODE", PLAY_MODES, 0),
    lin("START", 0.0, 100.0, 0.0, "%"),
    choice("LOOP", LOOP_MODES, 0),
    lin("LOOP START", 0.0, 100.0, 0.0, "%"),
    lin("LOOP END", 0.0, 100.0, 100.0, "%"),
    lin("LEVEL", -48.0, 12.0, 0.0, "dB"),
];

pub const VOICES: usize = 32;
const MAX_STEP: f64 = 256.0;
const FORMAT: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum LoopMode {
    Off,
    Forward,
    PingPong,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Voice {
    note: u8,
    held: bool,
    gain: f32,
    pub(crate) pos: f64,
    pub(crate) step: f64,
    pub(crate) forward: bool,
    looping: bool,
    env: Adsr,
}

impl Voice {
    pub(crate) const fn new() -> Self {
        Self { note: 0, held: false, gain: 0.0, pos: 0.0, step: 1.0, forward: true, looping: false, env: Adsr::new() }
    }

    fn active(&self) -> bool {
        self.env.stage != Stage::Idle
    }

    fn stop(&mut self) {
        *self = Voice::new();
    }
}

#[derive(Debug, Clone, Copy)]
struct Derived {
    root: f64,
    offset: f64,
    key_track: bool,
    keys: (u8, u8),
    vels: (u8, u8),
    sens: f32,
    one_shot: bool,
    start: f64,
    loop_mode: LoopMode,
    loop_span: (f64, f64),
}

fn whole(v: f32, lo: u8) -> u8 {
    if v.is_finite() {
        v.round().clamp(f32::from(lo), 127.0) as u8
    } else {
        lo
    }
}

fn ordered(a: u8, b: u8) -> (u8, u8) {
    (a.min(b), a.max(b))
}

/// The SIMPLE SAMPLER instrument of a MIDI track.
pub struct SimpleSampler {
    v: [f32; NUM_PARAMS],
    d: Derived,
    sr: f32,
    /// Pool sample id (-1 = none).
    pub sample: i32,
    len: usize,
    sample_sr: f32,
    pub(crate) voices: [Voice; VOICES],
    rates: AdsrRates,
    level: Smoother,
}

impl SimpleSampler {
    pub fn new(sr: f32) -> Self {
        let sr = sane_sr(sr);
        let mut s = Self {
            v: core::array::from_fn(|i| PARAMS[i].def),
            d: Derived { root: 60.0, offset: 0.0, key_track: true, keys: (0, 127), vels: (1, 127), sens: 0.7, one_shot: false, start: 0.0, loop_mode: LoopMode::Off, loop_span: (0.0, 1.0) },
            sr,
            sample: -1,
            len: 0,
            sample_sr: sr,
            voices: [Voice::new(); VOICES],
            rates: AdsrRates::default(),
            level: Smoother::new(1.0, 20.0, sr),
        };
        s.update();
        s.level.snap();
        s
    }

    fn update(&mut self) {
        let v = |i: u32| self.v[i as usize];
        let pct = |i: u32| f64::from(v(i) / 100.0).clamp(0.0, 1.0);
        let (ls, le) = (pct(p::LOOP_START), pct(p::LOOP_END));
        self.d = Derived {
            root: f64::from(whole(v(p::ROOT), 0)),
            offset: f64::from(v(p::TRANSPOSE)) + f64::from(v(p::FINE)) / 100.0,
            key_track: v(p::KEY_TRACK) >= 0.5,
            keys: ordered(whole(v(p::KEY_LOW), 0), whole(v(p::KEY_HIGH), 0)),
            vels: ordered(whole(v(p::VEL_LOW), 1), whole(v(p::VEL_HIGH), 1)),
            sens: (v(p::VEL_SENS) / 100.0).clamp(0.0, 1.0),
            one_shot: v(p::PLAY_MODE).round() as i32 == 1,
            start: pct(p::START),
            loop_mode: match v(p::LOOP_MODE).round() as i32 {
                1 => LoopMode::Forward,
                2 => LoopMode::PingPong,
                _ => LoopMode::Off,
            },
            loop_span: (ls.min(le), ls.max(le)),
        };
        self.rates = AdsrRates::new(v(p::ATTACK), v(p::DECAY), v(p::SUSTAIN) / 100.0, v(p::RELEASE), self.sr);
        self.level.set(db_to_gain(v(p::LEVEL)));
    }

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

    /// Loads pool sample `id` (-1 empties); every voice stops.
    pub fn set_sample(&mut self, id: i32, pool: &SamplePool) {
        for v in &mut self.voices {
            v.stop();
        }
        self.sample = if id >= 0 && pool.get(id).is_some() { id } else { -1 };
        self.refresh(pool);
    }

    /// Re-reads length and rate of the sample from the pool.
    pub fn refresh(&mut self, pool: &SamplePool) {
        match pool.get(self.sample) {
            Some(s) => {
                self.len = s.frames();
                self.sample_sr = if s.rate.is_finite() && s.rate > 0.0 { s.rate.min(1_536_000.0) } else { self.sr };
            }
            None => {
                self.len = 0;
                self.sample_sr = self.sr;
            }
        }
    }

    fn loop_frames(&self) -> Option<(f64, f64)> {
        if self.d.loop_mode == LoopMode::Off {
            return None;
        }
        let len = self.len as f64;
        let (a, b) = (self.d.loop_span.0 * len, self.d.loop_span.1 * len);
        (b - a >= 1.0).then_some((a, b))
    }

    /// Note on with velocity 0..1 (0 = note off).
    pub fn note_on(&mut self, note: u8, vel: f32, pool: &SamplePool) {
        if !(vel > 0.0) {
            self.note_off(note);
            return;
        }
        if pool.get(self.sample).map_or(0, |s| s.frames()) != self.len {
            self.refresh(pool);
        }
        let d = self.d;
        let note = note.min(127);
        let vel127 = (vel.min(1.0) * 127.0).round().clamp(1.0, 127.0) as u8;
        if self.len == 0 || note < d.keys.0 || note > d.keys.1 || vel127 < d.vels.0 || vel127 > d.vels.1 {
            return;
        }
        let semis = if d.key_track { f64::from(note) - d.root } else { 0.0 } + d.offset;
        let step = f64::from(self.sample_sr) / f64::from(self.sr) * 2f64.powf(semis / 12.0);
        if !step.is_finite() || step <= 0.0 {
            return;
        }
        if !d.one_shot {
            self.note_off(note);
        }
        let idx = self
            .voices
            .iter()
            .position(|v| !v.active())
            .or_else(|| self.voices.iter().enumerate().min_by(|(_, a), (_, b)| (a.held, a.env.level).partial_cmp(&(b.held, b.env.level)).unwrap_or(core::cmp::Ordering::Equal)).map(|(i, _)| i))
            .unwrap_or(0);
        let start = d.start * self.len.saturating_sub(1) as f64;
        let looping = self.loop_frames().is_some_and(|(_, end)| start < end);
        let gain = (1.0 - d.sens) + d.sens * vel.min(1.0);
        let v = &mut self.voices[idx];
        *v = Voice { note, held: !d.one_shot, gain, pos: start, step: step.min(MAX_STEP), forward: true, looping, env: Adsr::new() };
        v.env.gate_on();
    }

    pub fn note_off(&mut self, note: u8) {
        for v in self.voices.iter_mut().filter(|v| v.held && v.note == note) {
            v.held = false;
            v.env.gate_off();
        }
    }

    pub fn all_off(&mut self) {
        for v in &mut self.voices {
            v.held = false;
            v.env.gate_off();
        }
    }

    pub fn panic(&mut self) {
        for v in &mut self.voices {
            v.stop();
        }
        self.level.snap();
    }

    pub fn active_voices(&self) -> usize {
        self.voices.iter().filter(|v| v.active()).count()
    }

    pub fn is_idle(&self) -> bool {
        !self.voices.iter().any(|v| v.active())
    }

    /// Playing positions 0..1 of the active voices; returns the count written.
    pub fn voice_positions(&self, out: &mut [f32]) -> usize {
        let len = self.len.max(1) as f64;
        let mut n = 0;
        for v in self.voices.iter().filter(|v| v.active()) {
            let Some(o) = out.get_mut(n) else { break };
            *o = (v.pos / len).clamp(0.0, 1.0) as f32;
            n += 1;
        }
        n
    }

    pub fn tail_samples(&self) -> usize {
        let release = ms_to_samples(self.get(p::RELEASE), self.sr);
        let rest = if self.d.one_shot { self.len as f32 * self.sr / self.sample_sr } else { 0.0 };
        let t = release + rest;
        if t.is_finite() {
            t.min(1.0e9) as usize
        } else {
            0
        }
    }

    /// One output sample.
    #[inline]
    pub fn render(&mut self, pool: &SamplePool) -> (f32, f32) {
        let level = self.level.next();
        if self.is_idle() {
            return (0.0, 0.0);
        }
        let Some(smp) = pool.get(self.sample) else {
            self.panic();
            return (0.0, 0.0);
        };
        if smp.frames() != self.len {
            self.refresh(pool);
        }
        self.render_from(smp, level)
    }

    #[inline]
    fn render_from(&mut self, smp: &Sample, level: f32) -> (f32, f32) {
        let len = self.len as f64;
        let mode = self.d.loop_mode;
        let region = self.loop_frames();
        let (mut l, mut r) = (0.0, 0.0);
        for v in &mut self.voices {
            if !v.active() {
                continue;
            }
            let a = v.env.next(&self.rates) * v.gain * level;
            let (x, y) = smp.read2(v.pos);
            if x.is_finite() && y.is_finite() {
                l += x * a;
                r += y * a;
            }
            let reg = if v.looping { region } else { None };
            advance(v, len, reg, mode);
        }
        (l, r)
    }

    pub fn write(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&FORMAT.to_le_bytes());
        out.extend_from_slice(&(NUM_PARAMS as u32).to_le_bytes());
        for v in &self.v {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(&self.sample.to_le_bytes());
    }

    pub fn read(&mut self, d: &[u8], at: &mut usize, pool: &SamplePool) -> bool {
        let mut i = *at;
        let Some(vals) = read_params(d, &mut i) else { return false };
        let Some(b) = d.get(i..i + 4) else { return false };
        i += 4;
        for (k, v) in vals.into_iter().enumerate() {
            if let Some(info) = PARAMS.get(k) {
                self.v[k] = info.clamp(v);
            }
        }
        self.update();
        let id = i32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        if id != self.sample {
            for v in &mut self.voices {
                v.stop();
            }
        }
        self.sample = id;
        self.refresh(pool);
        *at = i;
        true
    }
}

/// Moves a voice's read position one output frame on, looping or ending it.
#[inline]
pub(crate) fn advance(v: &mut Voice, len: f64, region: Option<(f64, f64)>, mode: LoopMode) {
    let was_forward = v.forward;
    v.pos = if was_forward { v.pos + v.step } else { v.pos - v.step };
    match region {
        Some((ls, le)) if mode == LoopMode::PingPong => {
            let width = le - ls;
            let dist = if was_forward { v.pos - ls } else { le - v.pos };
            if width > 0.0 && dist >= width && dist.is_finite() {
                let crossings = (dist / width).floor();
                let into = dist - crossings * width;
                let odd = crossings % 2.0 == 1.0;
                (v.pos, v.forward) = match (was_forward, odd) {
                    (true, false) => (ls + into, true),
                    (true, true) => (le - into, false),
                    (false, false) => (le - into, false),
                    (false, true) => (ls + into, true),
                };
            }
        }
        Some((ls, le)) => {
            if v.pos >= le {
                v.pos = ls + (v.pos - ls) % (le - ls);
            }
        }
        None => {
            if v.pos >= len || !v.pos.is_finite() {
                v.stop();
            }
        }
    }
    if !v.pos.is_finite() || v.pos < 0.0 {
        v.stop();
    }
}

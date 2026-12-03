// Ported from SoundCraft (MIT OR Apache-2.0), crates/dsp/src/plugins/drums.rs
//! Synthesised drum voices (kick, snare, clap, hats, toms, cymbals) for sample-free kit pads.

use super::{db_to_gain, ms_to_samples, Biquad, Kind as F};
use std::f32::consts::TAU;

pub const DS_NONE: u8 = 0;
pub const DS_KICK: u8 = 1;
pub const DS_SNARE: u8 = 2;
pub const DS_CLAP: u8 = 3;
pub const DS_CLOSED_HAT: u8 = 4;
pub const DS_OPEN_HAT: u8 = 5;
pub const DS_FLOOR_TOM: u8 = 6;
pub const DS_LOW_TOM: u8 = 7;
pub const DS_MID_TOM: u8 = 8;
pub const DS_HIGH_TOM: u8 = 9;
pub const DS_CRASH: u8 = 10;
pub const DS_RIDE: u8 = 11;
pub const DS_KINDS: u8 = 12;

/// Pad synth fields.
pub mod sf {
    pub const KIND: u32 = 0;
    pub const TUNE: u32 = 1;
    pub const DECAY: u32 = 2;
    pub const TONE: u32 = 3;
    pub const LEVEL: u32 = 4;
    pub const COUNT: usize = 5;
}

/// (min, max, default): kind 0 none (sample layers play) .. 11, tune semitones, decay ms
/// (0 = the kind's own), tone 0..1 (snare snappy / hat brightness), level dB.
pub const SYNTH_PAD_DEFS: [(f32, f32, f32); sf::COUNT] = [(0.0, 11.0, 0.0), (-12.0, 12.0, 0.0), (0.0, 6000.0, 0.0), (0.0, 1.0, 0.6), (-48.0, 12.0, 0.0)];

/// Default decay (ms) of each kind.
pub const DS_DECAY_MS: [f32; DS_KINDS as usize] = [0.0, 450.0, 220.0, 250.0, 80.0, 600.0, 500.0, 500.0, 500.0, 500.0, 2000.0, 1200.0];

/// The kind a General MIDI drum note plays, for building a default synth kit.
pub fn gm_kind(note: u8) -> u8 {
    match note {
        35 | 36 => DS_KICK,
        38 | 40 => DS_SNARE,
        37 | 39 => DS_CLAP,
        42 | 44 => DS_CLOSED_HAT,
        46 => DS_OPEN_HAT,
        41 | 43 => DS_FLOOR_TOM,
        45 => DS_LOW_TOM,
        47 | 48 => DS_MID_TOM,
        50 => DS_HIGH_TOM,
        49 | 57 => DS_CRASH,
        51 | 59 => DS_RIDE,
        _ => DS_NONE,
    }
}

pub fn kind_name(kind: u8) -> &'static str {
    ["", "KICK", "SNARE", "CLAP", "CLOSED HAT", "OPEN HAT", "FLOOR TOM", "LOW TOM", "MID TOM", "HIGH TOM", "CRASH", "RIDE"].get(kind as usize).copied().unwrap_or("")
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SynthPad {
    pub v: [f32; sf::COUNT],
}

impl Default for SynthPad {
    fn default() -> Self {
        Self { v: SYNTH_PAD_DEFS.map(|d| d.2) }
    }
}

impl SynthPad {
    pub fn kind(&self) -> u8 {
        (self.v[sf::KIND as usize].max(0.0) as u8).min(DS_KINDS - 1)
    }

    pub fn get(&self, f: u32) -> f32 {
        self.v.get(f as usize).copied().unwrap_or(0.0)
    }

    pub fn set(&mut self, f: u32, val: f32) -> bool {
        let Some(&(min, max, _)) = SYNTH_PAD_DEFS.get(f as usize) else { return false };
        if !val.is_finite() {
            return false;
        }
        let val = val.clamp(min, max);
        self.v[f as usize] = if f == sf::KIND { val.round() } else { val };
        true
    }
}

const METAL: [f32; 6] = [263.0, 400.0, 421.0, 474.0, 587.0, 845.0];
const OFF: f32 = 1.0e-4;

fn decay60(ms: f32, sr: f32) -> f32 {
    (0.001f32.ln() / ms_to_samples(ms, sr).max(1.0)).exp()
}

#[inline]
fn noise(s: &mut u32) -> f32 {
    *s ^= *s << 13;
    *s ^= *s >> 17;
    *s ^= *s << 5;
    (*s as f32 / u32::MAX as f32) * 2.0 - 1.0
}

/// One sounding synthesised drum hit.
#[derive(Clone, Copy, Debug)]
pub struct DrumSynthVoice {
    pub kind: u8,
    pub pad: u8,
    pub age: u64,
    pub mix: [f32; 2],
    vel: f32,
    t: usize,
    amp: f32,
    amp_coef: f32,
    noise_amp: f32,
    noise_coef: f32,
    pitch_env: f32,
    pitch_coef: f32,
    f_start: f32,
    f_end: f32,
    phase: f32,
    metal: [f32; 6],
    metal_scale: f32,
    filt: Biquad,
    filt2: Biquad,
    rng: u32,
    clap_gap: usize,
}

impl Default for DrumSynthVoice {
    fn default() -> Self {
        Self {
            kind: DS_NONE,
            pad: 0,
            age: 0,
            mix: [-1.0; 2],
            vel: 0.0,
            t: 0,
            amp: 0.0,
            amp_coef: 0.0,
            noise_amp: 0.0,
            noise_coef: 0.0,
            pitch_env: 0.0,
            pitch_coef: 0.0,
            f_start: 0.0,
            f_end: 0.0,
            phase: 0.0,
            metal: [0.0; 6],
            metal_scale: 1.0,
            filt: Biquad::default(),
            filt2: Biquad::default(),
            rng: 0x2545_F491,
            clap_gap: 1,
        }
    }
}

impl DrumSynthVoice {
    pub fn active(&self) -> bool {
        self.kind != DS_NONE
    }

    /// Starts a hit of `p` on `pad` at velocity 0..1.
    pub fn trigger(&mut self, p: &SynthPad, pad: u8, vel: f32, sr: f32, age: u64, seed: u32) {
        let kind = p.kind();
        *self = Self::default();
        if kind == DS_NONE {
            return;
        }
        let tune = 2f32.powf(p.v[sf::TUNE as usize] / 12.0);
        let decay = if p.v[sf::DECAY as usize] > 0.0 { p.v[sf::DECAY as usize] } else { DS_DECAY_MS[kind as usize] };
        let tone = p.v[sf::TONE as usize].clamp(0.0, 1.0);
        self.kind = kind;
        self.pad = pad;
        self.age = age;
        self.rng = seed | 1;
        self.vel = vel.clamp(0.0, 1.0) * db_to_gain(p.v[sf::LEVEL as usize]);
        self.amp = 1.0;
        self.pitch_env = 1.0;
        self.clap_gap = ms_to_samples(11.0, sr).max(1.0) as usize;
        match kind {
            DS_KICK => {
                self.f_start = 170.0 * tune;
                self.f_end = 48.0 * tune;
                self.pitch_coef = decay60(120.0, sr);
                self.amp_coef = decay60(decay, sr);
                self.noise_amp = 0.5;
                self.noise_coef = decay60(6.0, sr);
                self.filt.set(F::LowPass, 3000.0, 0.7, 0.0, sr);
            }
            DS_SNARE => {
                self.f_start = 260.0 * tune;
                self.f_end = 185.0 * tune;
                self.pitch_coef = decay60(40.0, sr);
                self.amp_coef = decay60(decay * 0.6, sr);
                self.noise_amp = 0.3 + tone;
                self.noise_coef = decay60(decay, sr);
                self.filt.set(F::HighPass, 1200.0, 0.7, 0.0, sr);
                self.filt2.set(F::LowPass, 9000.0, 0.7, 0.0, sr);
            }
            DS_CLAP => {
                self.amp = 0.0;
                self.noise_amp = 1.0;
                self.noise_coef = decay60(decay, sr);
                self.amp_coef = decay60(25.0, sr);
                self.filt.set(F::BandPass, 1150.0 * tune, 1.6, 0.0, sr);
            }
            DS_CLOSED_HAT | DS_OPEN_HAT | DS_CRASH | DS_RIDE => {
                let (hp, nz) = match kind {
                    DS_CLOSED_HAT => (7000.0, 0.6),
                    DS_OPEN_HAT => (6500.0, 0.6),
                    DS_CRASH => (4500.0, 0.9),
                    _ => (5500.0, 0.25),
                };
                let hp = hp * (0.6 + 0.8 * tone) * tune.sqrt();
                self.amp_coef = decay60(decay, sr);
                self.noise_amp = nz;
                self.noise_coef = self.amp_coef;
                self.filt.set(F::HighPass, hp, 0.7, 0.0, sr);
                self.filt2.set(F::HighPass, hp, 0.7, 0.0, sr);
                self.metal_scale = if matches!(kind, DS_CRASH | DS_RIDE) { 1.0 } else { 1.9 } * tune;
                for (i, m) in self.metal.iter_mut().enumerate() {
                    *m = i as f32 * 0.13;
                }
            }
            _ => {
                let base = match kind {
                    DS_FLOOR_TOM => 82.0,
                    DS_LOW_TOM => 110.0,
                    DS_MID_TOM => 147.0,
                    _ => 196.0,
                };
                self.f_start = base * 1.6 * tune;
                self.f_end = base * tune;
                self.pitch_coef = decay60(180.0, sr);
                self.amp_coef = decay60(decay, sr);
                self.noise_amp = 0.15;
                self.noise_coef = decay60(10.0, sr);
                self.filt.set(F::LowPass, 4000.0, 0.7, 0.0, sr);
            }
        }
    }

    /// Shortens the hit to about `ms` (choke, all off).
    pub fn choke(&mut self, ms: f32, sr: f32) {
        let c = decay60(ms, sr);
        self.amp_coef = self.amp_coef.min(c);
        self.noise_coef = self.noise_coef.min(c);
        if self.kind == DS_CLAP {
            self.t = self.t.max(self.clap_gap * 3);
        }
    }

    /// One mono sample; the voice frees itself when it has decayed.
    #[inline]
    pub fn tick(&mut self, sr: f32) -> f32 {
        if self.kind == DS_NONE {
            return 0.0;
        }
        let gap = self.clap_gap;
        let y = match self.kind {
            DS_KICK | DS_FLOOR_TOM | DS_LOW_TOM | DS_MID_TOM | DS_HIGH_TOM => {
                self.pitch_env *= self.pitch_coef;
                let f = self.f_end + (self.f_start - self.f_end) * self.pitch_env;
                self.phase += f / sr;
                self.phase -= self.phase.floor();
                let tone = (self.phase * TAU).sin() * self.amp;
                let click = self.filt.tick(noise(&mut self.rng)) * self.noise_amp;
                self.amp *= self.amp_coef;
                self.noise_amp *= self.noise_coef;
                tone + click
            }
            DS_SNARE => {
                self.pitch_env *= self.pitch_coef;
                let f = self.f_end + (self.f_start - self.f_end) * self.pitch_env;
                self.phase += f / sr;
                self.phase -= self.phase.floor();
                let tone = (self.phase * TAU).sin() * self.amp * 0.6;
                let n = self.filt2.tick(self.filt.tick(noise(&mut self.rng))) * self.noise_amp * 0.7;
                self.amp *= self.amp_coef;
                self.noise_amp *= self.noise_coef;
                tone + n
            }
            DS_CLAP => {
                let burst = if self.t < gap * 3 {
                    if self.t % gap == 0 {
                        self.amp = 1.0;
                    }
                    self.amp
                } else {
                    0.0
                };
                let env = burst.max(if self.t >= gap * 2 { self.noise_amp * 0.6 } else { 0.0 });
                let y = self.filt.tick(noise(&mut self.rng)) * env * 2.0;
                self.amp *= self.amp_coef;
                if self.t >= gap * 2 {
                    self.noise_amp *= self.noise_coef;
                }
                y
            }
            _ => {
                let mut metal = 0.0;
                for (m, f) in self.metal.iter_mut().zip(METAL) {
                    *m += f * self.metal_scale / sr;
                    *m -= m.floor();
                    metal += if *m < 0.5 { 1.0 } else { -1.0 };
                }
                let raw = metal / 6.0 * (1.0 - self.noise_amp * 0.5) + noise(&mut self.rng) * self.noise_amp;
                let y = self.filt2.tick(self.filt.tick(raw)) * self.amp;
                self.amp *= self.amp_coef;
                y
            }
        };
        self.t += 1;
        let alive = match self.kind {
            DS_CLAP => self.t < gap * 3 || self.noise_amp > OFF,
            _ => self.amp > OFF || self.noise_amp * self.noise_coef > OFF && self.t < (sr * 0.05) as usize,
        };
        if !alive {
            self.kind = DS_NONE;
        }
        y * self.vel * 0.5
    }
}

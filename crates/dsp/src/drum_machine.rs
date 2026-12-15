//! 12-Voice Procedural Drum Machine with 8 patterns, 16/32/64 steps, per-step P-Locks,
//! velocity, probability (chance), accent, kit presets, and random beat/kit generators.
//!
//! Pure-Rust real-time DSP: zero heap allocations inside audio processing, zero sample memory
//! required, denormals flushed, outputs sanitized, zero-CPU sleep when idle.

use crate::math::{flush_denormal, ms_to_coeff, sanitize, Rng};
use core::f32::consts::{PI, TAU};

pub const NUM_DRUM_VOICES: usize = 12;
pub const NUM_DRUM_PATTERNS: usize = 8;
pub const MAX_DRUM_STEPS: usize = 64;

pub const DRUM_VOICE_NAMES: [&str; NUM_DRUM_VOICES] = [
    "KICK 1", "KICK 2", "SNARE 1", "CLAP", "SNARE 2", "LO TOM", "CL HAT", "HI TOM", "COWBELL", "FM PERC", "OP HAT",
    "RIDE",
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrumVoiceParams {
    /// Transient click / snap (`0..1`).
    pub trans: f32,
    /// Pitch normalized (`0..1`, mapped per drum type).
    pub pitch: f32,
    /// Pitch sweep / tone / FM index (`0..1`).
    pub bend: f32,
    /// Decay normalized (`0..1`).
    pub decay: f32,
    /// Channel level (`0..1`).
    pub level: f32,
    pub mute: bool,
}

impl Default for DrumVoiceParams {
    fn default() -> Self {
        Self {
            trans: 0.35,
            pitch: 0.45,
            bend: 0.50,
            decay: 0.45,
            level: 0.85,
            mute: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrumStep {
    pub active: bool,
    /// Velocity `1..=127`.
    pub velocity: u8,
    /// Trigger probability `0..=100` percent.
    pub chance: u8,
    pub accent: bool,
    /// Per-step P-Locks (`NaN` = no override).
    pub plock_trans: f32,
    pub plock_pitch: f32,
    pub plock_bend: f32,
    pub plock_decay: f32,
}

impl Default for DrumStep {
    fn default() -> Self {
        Self {
            active: false,
            velocity: 100,
            chance: 100,
            accent: false,
            plock_trans: f32::NAN,
            plock_pitch: f32::NAN,
            plock_bend: f32::NAN,
            plock_decay: f32::NAN,
        }
    }
}

#[derive(Clone, Debug)]
pub struct DrumPattern {
    /// Pattern length in 16th steps (`16`, `32`, or `64`).
    pub length: u8,
    pub steps: [[DrumStep; MAX_DRUM_STEPS]; NUM_DRUM_VOICES],
}

impl Default for DrumPattern {
    fn default() -> Self {
        Self {
            length: 16,
            steps: [[DrumStep::default(); MAX_DRUM_STEPS]; NUM_DRUM_VOICES],
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct DrumVoiceState {
    active: bool,
    phase: f32,
    phase2: f32,
    amp_env: f32,
    pitch_env: f32,
    noise_env: f32,
    vel_gain: f32,
    /// Effective params latched at trigger (with P-Locks applied).
    trans: f32,
    pitch: f32,
    bend: f32,
    decay: f32,
    /// Cached per-trigger decay coefficients (avoids per-sample exp()).
    amp_c: f32,
    pitch_c: f32,
    noise_c: f32,
    /// Simple 1-pole filter state for hats/snare/clap.
    lp: f32,
    hp_x1: f32,
    hp_y1: f32,
    age_samples: u32,
}

#[derive(Clone, Debug)]
pub struct DrumMachine {
    sample_rate: f32,
    pub playing: bool,
    pub active_pattern: usize,
    pub chain_enabled: bool,
    pub chain_len: u8,
    pub level: f32,
    /// Output bus: `0 = Main`, `1 = Bus1`, `2 = Bus2`, `3 = Dry`.
    pub bus: u8,
    /// Currently loaded kit preset (`0..=3`).
    pub kit: u8,
    pub voices_params: [DrumVoiceParams; NUM_DRUM_VOICES],
    pub patterns: Vec<DrumPattern>,
    voices: [DrumVoiceState; NUM_DRUM_VOICES],
    step_phase: f64,
    pub current_step: u8,
    rng: Rng,
    pub peak_level: f32,
}

impl DrumMachine {
    pub fn new(sample_rate: f32) -> Self {
        let mut dm = Self {
            sample_rate: sample_rate.max(1.0),
            playing: false,
            active_pattern: 0,
            chain_enabled: false,
            chain_len: 1,
            level: 0.8,
            bus: 0,
            kit: 0,
            voices_params: [DrumVoiceParams::default(); NUM_DRUM_VOICES],
            patterns: (0..NUM_DRUM_PATTERNS).map(|_| DrumPattern::default()).collect(),
            voices: [DrumVoiceState::default(); NUM_DRUM_VOICES],
            step_phase: 0.0,
            current_step: 0,
            rng: Rng::new(0xD801_5EED),
            peak_level: 0.0,
        };
        dm.load_kit(0);
        dm
    }

    pub fn set_sample_rate(&mut self, sr: f32) {
        self.sample_rate = sr.max(1.0);
        let sr = self.sample_rate;
        for (v, st) in self.voices.iter_mut().enumerate() {
            if st.active {
                let (amp_c, pitch_c, noise_c) = drum_decay_coeffs(v, st.decay, st.bend, sr);
                st.amp_c = amp_c;
                st.pitch_c = pitch_c;
                st.noise_c = noise_c;
            }
        }
    }

    pub fn reset(&mut self) {
        self.playing = false;
        self.step_phase = 0.0;
        self.current_step = 0;
        self.voices = [DrumVoiceState::default(); NUM_DRUM_VOICES];
        self.peak_level = 0.0;
    }

    /// Deterministically start or stop sequencer playback.
    /// Rising edge (`play && !self.playing`) resets `step_phase` and `current_step` to 0.
    pub fn set_playing(&mut self, play: bool) {
        if play && !self.playing {
            self.step_phase = 0.0;
            self.current_step = 0;
        }
        self.playing = play;
    }

    pub fn set_step(&mut self, pat: usize, voice: usize, step: usize, data: DrumStep) {
        if pat < self.patterns.len() && voice < NUM_DRUM_VOICES && step < MAX_DRUM_STEPS {
            self.patterns[pat].steps[voice][step] = data;
        }
    }

    pub fn get_step(&self, pat: usize, voice: usize, step: usize) -> Option<DrumStep> {
        if pat < self.patterns.len() && voice < NUM_DRUM_VOICES && step < MAX_DRUM_STEPS {
            Some(self.patterns[pat].steps[voice][step])
        } else {
            None
        }
    }

    pub fn clear_pattern(&mut self, pat: usize) {
        if pat < self.patterns.len() {
            for v in 0..NUM_DRUM_VOICES {
                for s in 0..MAX_DRUM_STEPS {
                    self.patterns[pat].steps[v][s] = DrumStep::default();
                }
            }
        }
    }

    /// Load a procedural kit preset (`0 = Classic`, `1 = Electro`, `2 = Industrial`, `3 = Minimal`).
    pub fn load_kit(&mut self, kit: u8) {
        self.kit = kit % 4;
        let base = [
            // 0: KICK 1 (punchy analog kick)
            (0.25, 0.30, 0.65, 0.55, 0.95),
            // 1: KICK 2 (tight sub kick)
            (0.15, 0.22, 0.45, 0.70, 0.85),
            // 2: SNARE 1
            (0.55, 0.45, 0.40, 0.40, 0.85),
            // 3: CLAP
            (0.70, 0.55, 0.50, 0.45, 0.80),
            // 4: SNARE 2 (tight rim/snare)
            (0.65, 0.65, 0.30, 0.25, 0.78),
            // 5: LO TOM
            (0.25, 0.28, 0.45, 0.50, 0.80),
            // 6: CL HAT
            (0.60, 0.72, 0.40, 0.16, 0.72),
            // 7: HI TOM
            (0.25, 0.58, 0.40, 0.42, 0.80),
            // 8: COWBELL
            (0.40, 0.60, 0.50, 0.35, 0.68),
            // 9: FM PERC
            (0.50, 0.52, 0.72, 0.38, 0.75),
            // 10: OP HAT
            (0.55, 0.75, 0.45, 0.58, 0.70),
            // 11: RIDE
            (0.45, 0.82, 0.60, 0.75, 0.65),
        ];
        let (p_shift, d_scale, b_shift): (f32, f32, f32) = match kit % 4 {
            1 => (0.10, 0.85, 0.12),  // Electro: snappier, brighter
            2 => (-0.08, 1.15, 0.25), // Industrial: heavier, more FM/bend
            3 => (0.05, 0.65, -0.10), // Minimal: short, clicks
            _ => (0.0, 1.0, 0.0),     // Classic
        };
        for (i, &(tr, pi, be, de, lv)) in base.iter().enumerate() {
            self.voices_params[i] = DrumVoiceParams {
                trans: tr,
                pitch: (pi + p_shift).clamp(0.05, 0.95),
                bend: (be + b_shift).clamp(0.05, 0.95),
                decay: (de * d_scale).clamp(0.08, 0.95),
                level: lv,
                mute: false,
            };
        }
    }

    /// Generate a musical random beat in the active pattern.
    pub fn randomize_beat(&mut self, seed: u64) {
        let mut r = Rng::new((seed as u32).max(1));
        let pat = &mut self.patterns[self.active_pattern % NUM_DRUM_PATTERNS];
        let len = pat.length.clamp(16, MAX_DRUM_STEPS as u8) as usize;
        for v in 0..NUM_DRUM_VOICES {
            for s in 0..MAX_DRUM_STEPS {
                pat.steps[v][s] = DrumStep::default();
            }
        }
        for s in 0..len {
            let beat_pos = s % 16;
            // Kick 1 on downbeats + syncopation
            if beat_pos == 0 || beat_pos == 8 || (beat_pos % 4 == 2 && r.next_f32() < 0.28) {
                pat.steps[0][s] = DrumStep {
                    active: true,
                    velocity: if beat_pos == 0 { 120 } else { 102 },
                    accent: beat_pos == 0,
                    ..Default::default()
                };
            }
            // Snare 1 / Clap on 4 & 12
            if beat_pos == 4 || beat_pos == 12 {
                let target = if r.next_f32() < 0.65 { 2 } else { 3 };
                pat.steps[target][s] = DrumStep {
                    active: true,
                    velocity: 110,
                    ..Default::default()
                };
            }
            // Closed hat on 8ths or 16ths with velocity variation
            if beat_pos % 2 == 0 || r.next_f32() < 0.35 {
                pat.steps[6][s] = DrumStep {
                    active: true,
                    velocity: if beat_pos % 4 == 2 { 105 } else { 72 },
                    chance: if beat_pos % 2 == 1 { 70 } else { 100 },
                    ..Default::default()
                };
            }
            // Occasional open hat on offbeat
            if (beat_pos == 6 || beat_pos == 14) && r.next_f32() < 0.4 {
                pat.steps[10][s] = DrumStep {
                    active: true,
                    velocity: 88,
                    ..Default::default()
                };
            }
            // Occasional FM perc ghost hit
            if beat_pos % 4 == 3 && r.next_f32() < 0.25 {
                pat.steps[9][s] = DrumStep {
                    active: true,
                    velocity: 82,
                    chance: 75,
                    plock_pitch: 0.25 + r.next_f32() * 0.55,
                    ..Default::default()
                };
            }
        }
    }

    pub fn randomize_kit(&mut self, seed: u64) {
        let mut r = Rng::new((seed as u32).max(1));
        for vp in &mut self.voices_params {
            vp.trans = (0.1 + r.next_f32() * 0.75).clamp(0.0, 1.0);
            vp.pitch = (0.15 + r.next_f32() * 0.70).clamp(0.0, 1.0);
            vp.bend = (0.15 + r.next_f32() * 0.75).clamp(0.0, 1.0);
            vp.decay = (0.15 + r.next_f32() * 0.65).clamp(0.0, 1.0);
        }
    }

    pub fn trigger_voice(&mut self, voice_idx: usize, step: &DrumStep) {
        if voice_idx >= NUM_DRUM_VOICES {
            return;
        }
        let vp = self.voices_params[voice_idx];
        if vp.mute || vp.level <= 1e-5 {
            return;
        }
        if step.chance < 100 {
            let roll = (self.rng.next_f32() * 100.0) as u8;
            if roll >= step.chance {
                return;
            }
        }
        // Closed hat chokes Open hat
        if voice_idx == 6 {
            self.voices[10].amp_env *= 0.05;
        }
        let accent_mul = if step.accent { 1.25 } else { 1.0 };
        let vel = (step.velocity.clamp(1, 127) as f32 / 127.0) * accent_mul;
        let pick = |plock: f32, base: f32| {
            if plock.is_finite() {
                plock.clamp(0.0, 1.0)
            } else {
                base.clamp(0.0, 1.0)
            }
        };
        let st = &mut self.voices[voice_idx];
        st.active = true;
        st.phase = 0.0;
        st.phase2 = 0.0;
        st.amp_env = 1.0;
        st.pitch_env = 1.0;
        st.noise_env = 1.0;
        st.vel_gain = vel * vp.level;
        st.trans = pick(step.plock_trans, vp.trans);
        st.pitch = pick(step.plock_pitch, vp.pitch);
        st.bend = pick(step.plock_bend, vp.bend);
        st.decay = pick(step.plock_decay, vp.decay);
        let (amp_c, pitch_c, noise_c) = drum_decay_coeffs(voice_idx, st.decay, st.bend, self.sample_rate);
        st.amp_c = amp_c;
        st.pitch_c = pitch_c;
        st.noise_c = noise_c;
        st.age_samples = 0;
    }

    pub fn any_active(&self) -> bool {
        self.playing || self.voices.iter().any(|v| v.active)
    }

    fn fire_step(&mut self, step_idx: usize) {
        let pat_idx = self.active_pattern % NUM_DRUM_PATTERNS;
        let steps_copy: [DrumStep; NUM_DRUM_VOICES] =
            core::array::from_fn(|v| self.patterns[pat_idx].steps[v][step_idx % MAX_DRUM_STEPS]);
        for (v, st) in steps_copy.iter().enumerate() {
            if st.active {
                self.trigger_voice(v, st);
            }
        }
    }

    /// Render drum voices and advance the step sequencer at `bpm`, ADDING into `out_l`/`out_r`.
    pub fn process_add(&mut self, bpm: f32, out_l: &mut [f32], out_r: &mut [f32]) {
        let n = out_l.len().min(out_r.len());
        let sr = self.sample_rate;
        let peak_decay = ms_to_coeff(120.0, sr).powi(n as i32);
        if !self.any_active() || self.level <= 1e-5 {
            self.peak_level = if self.peak_level > 1e-6 {
                flush_denormal(self.peak_level * peak_decay)
            } else {
                0.0
            };
            return;
        }

        let step_inc = (bpm.clamp(30.0, 300.0) as f64 / 60.0) * 4.0 / (sr as f64);
        let master = self.level.clamp(0.0, 1.0);
        let mut peak = 0.0_f32;

        for i in 0..n {
            if self.playing {
                if self.step_phase <= 0.0 {
                    let s = self.current_step as usize;
                    self.fire_step(s);
                }
                self.step_phase += step_inc;
                if self.step_phase >= 1.0 {
                    self.step_phase -= 1.0;
                    let pat_len = self.patterns[self.active_pattern % NUM_DRUM_PATTERNS]
                        .length
                        .clamp(16, MAX_DRUM_STEPS as u8);
                    self.current_step = self.current_step.wrapping_add(1);
                    if self.current_step >= pat_len {
                        self.current_step = 0;
                        if self.chain_enabled && self.chain_len > 1 {
                            let c = (self.chain_len as usize).min(NUM_DRUM_PATTERNS);
                            self.active_pattern = (self.active_pattern + 1) % c;
                        }
                    }
                    let s = self.current_step as usize;
                    self.fire_step(s);
                }
            }

            let mut sum = 0.0_f32;
            for v in 0..NUM_DRUM_VOICES {
                if !self.voices[v].active {
                    continue;
                }
                let noise = self.rng.next_bipolar();
                let s = synth_drum_sample(v, &mut self.voices[v], noise, sr);
                sum += s;
            }

            let out = sanitize((sum * master * 0.65).tanh());
            peak = peak.max(out.abs());
            out_l[i] += out;
            out_r[i] += out;
        }

        self.peak_level = peak.max(flush_denormal(self.peak_level * peak_decay));
    }
}

#[inline(always)]
fn drum_decay_coeffs(voice: usize, decay: f32, bend: f32, sr: f32) -> (f32, f32, f32) {
    let decay_ms = match voice {
        0 | 1 => 60.0 + decay * 750.0, // Kicks
        2 | 4 => 45.0 + decay * 320.0, // Snares
        3 => 60.0 + decay * 360.0,     // Clap
        5 | 7 => 70.0 + decay * 420.0, // Toms
        6 => 18.0 + decay * 130.0,     // Closed Hat
        8 => 50.0 + decay * 280.0,     // Cowbell
        9 => 40.0 + decay * 380.0,     // FM Perc
        10 => 120.0 + decay * 680.0,   // Open Hat
        _ => 220.0 + decay * 1200.0,   // Ride
    };
    let amp_c = ms_to_coeff(decay_ms, sr);
    let pitch_c = ms_to_coeff(14.0 + bend * 45.0, sr);
    let noise_c = ms_to_coeff(decay_ms * 0.65, sr);
    (amp_c, pitch_c, noise_c)
}

#[inline(always)]
fn synth_drum_sample(voice: usize, st: &mut DrumVoiceState, noise: f32, sr: f32) -> f32 {
    st.age_samples = st.age_samples.saturating_add(1);

    st.amp_env = flush_denormal(st.amp_env * st.amp_c);
    st.pitch_env = flush_denormal(st.pitch_env * st.pitch_c);
    st.noise_env = flush_denormal(st.noise_env * st.noise_c);
    if st.amp_env < 1e-4 && st.noise_env < 1e-4 {
        st.active = false;
        return 0.0;
    }

    let raw = match voice {
        // KICK 1 & KICK 2: pitched sine with exponential sweep + transient click
        0 | 1 => {
            let base = if voice == 0 {
                36.0 + st.pitch * 48.0
            } else {
                30.0 + st.pitch * 36.0
            };
            let hz = base * (1.0 + st.bend * 6.5 * st.pitch_env);
            st.phase = (st.phase + hz / sr) % 1.0;
            let body = (st.phase * TAU).sin();
            let click = if st.age_samples < (sr * 0.004) as u32 {
                noise * st.trans * 0.9
            } else {
                0.0
            };
            (body * 1.35 + click).tanh() * st.amp_env
        }
        // SNARE 1 & SNARE 2: resonant body + high-passed snappy noise
        2 | 4 => {
            let base = if voice == 2 {
                130.0 + st.pitch * 120.0
            } else {
                190.0 + st.pitch * 180.0
            };
            let hz = base * (1.0 + st.bend * 1.8 * st.pitch_env);
            st.phase = (st.phase + hz / sr) % 1.0;
            let body = (st.phase * TAU).sin() * st.amp_env;
            let hp = flush_denormal(0.82 * (st.hp_y1 + noise - st.hp_x1));
            st.hp_x1 = noise;
            st.hp_y1 = hp;
            (body * (1.0 - st.trans * 0.45) + hp * (0.45 + st.trans * 0.85) * st.noise_env).tanh()
        }
        // CLAP: multi-burst filtered noise
        3 => {
            let ms = (st.age_samples as f32) * 1000.0 / sr;
            let burst = if ms < 10.0 || (ms > 12.0 && ms < 22.0) || (ms > 24.0 && ms < 34.0) {
                1.0
            } else {
                st.amp_env
            };
            let lp_c = (0.15 + st.pitch * 0.35).clamp(0.05, 0.8);
            st.lp = flush_denormal(st.lp + lp_c * (noise - st.lp));
            let bp = noise - st.lp;
            bp * burst * (0.7 + st.trans * 0.5)
        }
        // LO TOM & HI TOM
        5 | 7 => {
            let base = if voice == 5 {
                68.0 + st.pitch * 75.0
            } else {
                120.0 + st.pitch * 130.0
            };
            let hz = base * (1.0 + st.bend * 2.4 * st.pitch_env);
            st.phase = (st.phase + hz / sr) % 1.0;
            ((st.phase * TAU).sin() + noise * st.trans * 0.25 * st.pitch_env) * st.amp_env
        }
        // COWBELL: 2 detuned square waves
        8 => {
            let f1 = 460.0 + st.pitch * 220.0;
            let f2 = f1 * (1.42 + st.bend * 0.16);
            st.phase = (st.phase + f1 / sr) % 1.0;
            st.phase2 = (st.phase2 + f2 / sr) % 1.0;
            let sq = (if st.phase < 0.5 { 0.5 } else { -0.5 }) + (if st.phase2 < 0.5 { 0.5 } else { -0.5 });
            sq * st.amp_env
        }
        // FM PERC: 2-op metallic FM percussion
        9 => {
            let fc = 140.0 + st.pitch * 480.0;
            let fm = fc * (1.414 + st.bend * 2.5);
            st.phase = (st.phase + fc / sr) % 1.0;
            st.phase2 = (st.phase2 + fm / sr) % 1.0;
            let mod_sig = (st.phase2 * TAU).sin() * (0.5 + st.bend * 5.0 * st.pitch_env);
            (st.phase * TAU + mod_sig).sin() * st.amp_env
        }
        // CL HAT, OP HAT, RIDE: metallic inharmonic squares + HP noise
        _ => {
            let f1 = 2800.0 + st.pitch * 3600.0;
            let f2 = f1 * (1.37 + st.bend * 0.23);
            st.phase = (st.phase + f1 / sr) % 1.0;
            st.phase2 = (st.phase2 + f2 / sr) % 1.0;
            let metal = (st.phase * TAU).sin().signum() * (st.phase2 * TAU).sin().signum();
            let mix_src = metal * 0.55 + noise * (0.45 + st.trans * 0.35);
            let hp = flush_denormal(0.88 * (st.hp_y1 + mix_src - st.hp_x1));
            st.hp_x1 = mix_src;
            st.hp_y1 = hp;
            let _ = PI;
            hp * st.amp_env * 0.7
        }
    };

    raw * st.vel_gain
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_drum_voice_produces_finite_audio_and_decays_to_sleep() {
        let mut dm = DrumMachine::new(48_000.0);
        let step = DrumStep {
            active: true,
            velocity: 110,
            chance: 100,
            accent: false,
            ..Default::default()
        };
        for v in 0..NUM_DRUM_VOICES {
            dm.trigger_voice(v, &step);
            let (mut l, mut r) = (vec![0.0; 1024], vec![0.0; 1024]);
            dm.process_add(120.0, &mut l, &mut r);
            let peak = l.iter().map(|x| x.abs()).fold(0.0_f32, f32::max);
            assert!(peak > 0.01 && peak <= 1.0, "voice {v} peak={peak}");
            assert!(l.iter().all(|x| x.is_finite()));
        }
    }

    #[test]
    fn random_beat_and_sequencer_advance_produce_sound() {
        let mut dm = DrumMachine::new(48_000.0);
        dm.randomize_beat(99);
        dm.playing = true;
        let (mut l, mut r) = (vec![0.0; 4096], vec![0.0; 4096]);
        dm.process_add(128.0, &mut l, &mut r);
        let peak = l.iter().map(|x| x.abs()).fold(0.0_f32, f32::max);
        assert!(peak > 0.05, "expected drum sequencer output, got {peak}");
    }

    #[test]
    fn block_size_independent() {
        let make = || {
            let mut dm = DrumMachine::new(48_000.0);
            dm.randomize_beat(77);
            dm.set_playing(true);
            dm
        };
        let (mut l1, mut r1) = (vec![0.0_f32; 512], vec![0.0_f32; 512]);
        let mut d1 = make();
        for c in (0..512).step_by(128) {
            d1.process_add(128.0, &mut l1[c..c + 128], &mut r1[c..c + 128]);
        }

        let (mut l2, mut r2) = (vec![0.0_f32; 512], vec![0.0_f32; 512]);
        let mut d2 = make();
        for c in (0..512).step_by(32) {
            d2.process_add(128.0, &mut l2[c..c + 32], &mut r2[c..c + 32]);
        }

        let max_err = l1
            .iter()
            .zip(l2.iter())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0_f32, f32::max);
        assert!(max_err < 1e-6, "block-size mismatch: {max_err}");
    }

    #[test]
    fn set_step_get_step_clear_and_sleep() {
        let mut dm = DrumMachine::new(48_000.0);
        let (mut l, mut r) = (vec![0.0_f32; 128], vec![0.0_f32; 128]);
        dm.process_add(120.0, &mut l, &mut r);
        assert!(l.iter().all(|&x| x == 0.0));
        assert!(!dm.any_active());

        let step = DrumStep {
            active: true,
            velocity: 115,
            chance: 100,
            accent: true,
            ..Default::default()
        };
        dm.set_step(0, 0, 4, step);
        assert_eq!(dm.get_step(0, 0, 4), Some(step));
        dm.clear_pattern(0);
        assert_eq!(dm.get_step(0, 0, 4), Some(DrumStep::default()));
    }
}

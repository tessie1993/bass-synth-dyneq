//! Companion mono acid bass engine.
//!
//! Pure-Rust real-time DSP: PolyBLEP anti-aliased saw/square oscillator, 4-pole diode-ladder
//! inspired resonant low-pass filter with soft feedback saturation, accent sweep (velocity > 100),
//! exponential slide/glide, and zero-CPU sleep when idle.

use crate::math::{flush_denormal, midi_to_hz, ms_to_coeff, sanitize};
use core::f32::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum AcidWave {
    Saw = 0,
    Square = 1,
}

impl AcidWave {
    pub fn from_u8(v: u8) -> Self {
        if v == 1 {
            Self::Square
        } else {
            Self::Saw
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AcidBassParams {
    pub wave: AcidWave,
    /// Normalized cutoff (`0..1`, mapped exponentially 40 Hz .. 12 kHz).
    pub cutoff: f32,
    /// Filter resonance (`0..1`).
    pub reso: f32,
    /// Envelope modulation depth (`0..1`).
    pub env_mod: f32,
    /// Filter envelope decay (`0..1`, 30 ms .. 1800 ms).
    pub decay: f32,
    /// Accent intensity (`0..1`), triggered on note velocity > 100.
    pub accent: f32,
    /// Slide / portamento time (`0..1`, 0 .. 220 ms).
    pub glide: f32,
    /// Output level (`0..1`).
    pub level: f32,
    /// Output bus: `0 = Main`, `1 = Bus1`, `2 = Bus2`, `3 = Dry`.
    pub bus: u8,
}

impl Default for AcidBassParams {
    fn default() -> Self {
        Self {
            wave: AcidWave::Saw,
            cutoff: 0.5,
            reso: 0.35,
            env_mod: 0.5,
            decay: 0.4,
            accent: 0.5,
            glide: 0.0,
            level: 0.7,
            bus: 0,
        }
    }
}

#[inline(always)]
fn poly_blep(t: f32, dt: f32) -> f32 {
    if t < dt {
        let x = t / dt;
        x + x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + x + x + 1.0
    } else {
        0.0
    }
}

#[derive(Clone, Debug)]
pub struct AcidBassVoice {
    pub params: AcidBassParams,
    sample_rate: f32,
    phase: f32,
    freq_hz: f32,
    target_hz: f32,
    gate: bool,
    held_note: u8,
    amp_env: f32,
    filt_env: f32,
    accent_env: f32,
    accent_active: bool,
    /// 4-pole ladder stages.
    s: [f32; 4],
    /// High-pass DC blocker state.
    hp_x1: f32,
    hp_y1: f32,
    pub peak_level: f32,
}

impl AcidBassVoice {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            params: AcidBassParams::default(),
            sample_rate: sample_rate.max(1.0),
            phase: 0.0,
            freq_hz: 55.0,
            target_hz: 55.0,
            gate: false,
            held_note: 0,
            amp_env: 0.0,
            filt_env: 0.0,
            accent_env: 0.0,
            accent_active: false,
            s: [0.0; 4],
            hp_x1: 0.0,
            hp_y1: 0.0,
            peak_level: 0.0,
        }
    }

    pub fn set_sample_rate(&mut self, sr: f32) {
        self.sample_rate = sr.max(1.0);
    }

    pub fn reset(&mut self) {
        self.gate = false;
        self.amp_env = 0.0;
        self.filt_env = 0.0;
        self.accent_env = 0.0;
        self.s = [0.0; 4];
        self.hp_x1 = 0.0;
        self.hp_y1 = 0.0;
        self.peak_level = 0.0;
    }

    pub fn is_active(&self) -> bool {
        self.gate || self.amp_env > 1e-5
    }

    /// Trigger a mono acid bass note. `velocity > 100` fires accent. Legato slide when already gated.
    pub fn note_on(&mut self, note: u8, velocity: u8, slide: bool) {
        let hz = midi_to_hz(note as f32);
        let legato = self.gate || slide;
        self.target_hz = hz;
        if !legato || self.params.glide <= 1e-4 {
            self.freq_hz = hz;
        }
        self.held_note = note;
        self.gate = true;
        self.accent_active = velocity > 100;
        if !legato {
            self.filt_env = 1.0;
            if self.accent_active {
                self.accent_env = 1.0;
            }
        }
    }

    pub fn note_off(&mut self, note: u8) {
        if note == self.held_note {
            self.gate = false;
        }
    }

    /// Render and ADD into stereo `out_l`, `out_r`. Sleeps at zero CPU when inactive.
    pub fn process_add(&mut self, out_l: &mut [f32], out_r: &mut [f32]) {
        let n = out_l.len().min(out_r.len());
        let sr = self.sample_rate;
        let peak_decay = ms_to_coeff(120.0, sr).powi(n as i32);
        if !self.is_active() || self.params.level <= 1e-5 {
            self.peak_level = if self.peak_level > 1e-6 {
                flush_denormal(self.peak_level * peak_decay)
            } else {
                0.0
            };
            return;
        }
        let p = self.params;
        let cutoff_n = p.cutoff.clamp(0.0, 1.0);
        let reso = p.reso.clamp(0.0, 1.0);
        let env_mod = p.env_mod.clamp(0.0, 1.0);
        let decay_n = p.decay.clamp(0.0, 1.0);
        let accent_amt = p.accent.clamp(0.0, 1.0);
        let glide_ms = p.glide.clamp(0.0, 1.0) * 220.0;
        let level = p.level.clamp(0.0, 1.0);

        let glide_c = if glide_ms > 0.1 { ms_to_coeff(glide_ms, sr) } else { 0.0 };
        let amp_atk = ms_to_coeff(2.0, sr);
        let amp_rel = ms_to_coeff(28.0, sr);
        let base_decay_ms = 30.0 * (60.0_f32).powf(decay_n);
        let eff_decay_ms = if self.accent_active {
            (base_decay_ms * 0.45).max(35.0)
        } else {
            base_decay_ms
        };
        let filt_dec = ms_to_coeff(eff_decay_ms, sr);
        let acc_dec = ms_to_coeff(85.0, sr);
        let hp_c = ms_to_coeff(4.5, sr);

        let mut peak = 0.0_f32;

        for i in 0..n {
            // Pitch glide
            self.freq_hz = self.target_hz + glide_c * (self.freq_hz - self.target_hz);
            let dt = (self.freq_hz / sr).clamp(1e-5, 0.45);
            self.phase += dt;
            if self.phase >= 1.0 {
                self.phase -= 1.0;
            }

            // PolyBLEP saw or square
            let mut osc = 2.0 * self.phase - 1.0 - poly_blep(self.phase, dt);
            if p.wave == AcidWave::Square {
                let mut sq = if self.phase < 0.5 { 1.0 } else { -1.0 };
                sq += poly_blep(self.phase, dt);
                sq -= poly_blep((self.phase + 0.5) % 1.0, dt);
                // Acid square has characteristic asymmetric waveshape
                osc = (sq * 0.85 + osc * 0.15).tanh();
            }

            // Envelopes
            let target_amp = if self.gate { 1.0 } else { 0.0 };
            let ac = if target_amp > self.amp_env { amp_atk } else { amp_rel };
            self.amp_env = flush_denormal(target_amp + ac * (self.amp_env - target_amp));
            self.filt_env = flush_denormal(self.filt_env * filt_dec);
            self.accent_env = flush_denormal(self.accent_env * acc_dec);

            // Filter cutoff (Hz) with env mod + accent boost
            let acc_boost = self.accent_env * accent_amt;
            let env_oct = (env_mod * 4.5 + acc_boost * 2.5) * self.filt_env;
            let base_hz = 40.0 * (300.0_f32).powf(cutoff_n);
            let fc = (base_hz * 2.0_f32.powf(env_oct)).clamp(30.0, sr * 0.42);
            let g = (PI * fc / sr).tan().min(1.8);
            let g1 = g / (1.0 + g);

            // 4-pole diode-ladder inspired resonant feedback
            let k = (reso * 3.85 + acc_boost * 0.45).min(4.15);
            let fb = (self.s[3] * k).tanh();
            let u = (osc * (1.0 + acc_boost * 0.4) - fb).tanh();

            // Clamped sequential 4-pole diode-ladder cascade
            let s0 = flush_denormal((self.s[0] + g1 * (u - self.s[0])).clamp(-4.0, 4.0));
            let s1 = flush_denormal((self.s[1] + g1 * (s0 - self.s[1])).clamp(-4.0, 4.0));
            let s2 = flush_denormal((self.s[2] + g1 * (s1 - self.s[2])).clamp(-4.0, 4.0));
            let s3 = flush_denormal((self.s[3] + g1 * (s2 - self.s[3])).clamp(-4.0, 4.0));
            self.s = [s0, s1, s2, s3];

            // Gentle DC-blocking HPF
            let y = flush_denormal(hp_c * (self.hp_y1 + s3 - self.hp_x1));
            self.hp_x1 = s3;
            self.hp_y1 = y;

            let vca = self.amp_env * (1.0 + acc_boost * 0.55) * level * 0.85;
            let sample = sanitize(y * vca);
            peak = peak.max(sample.abs());
            out_l[i] += sample;
            out_r[i] += sample;
        }

        self.peak_level = peak.max(flush_denormal(self.peak_level * peak_decay));
        if !self.gate && self.amp_env <= 1e-5 {
            self.amp_env = 0.0;
            self.s = [0.0; 4];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acid_bass_produces_audio_and_accent_is_louder() {
        let render = |vel: u8| {
            let mut v = AcidBassVoice::new(48_000.0);
            v.note_on(36, vel, false);
            let (mut l, mut r) = (vec![0.0; 1024], vec![0.0; 1024]);
            v.process_add(&mut l, &mut r);
            l.iter().map(|x| x.abs()).fold(0.0_f32, f32::max)
        };
        let normal = render(80);
        let accented = render(127);
        assert!(normal > 0.05, "expected audible output, got {normal}");
        assert!(accented > normal, "expected accent ({accented}) > normal ({normal})");
    }

    #[test]
    fn acid_bass_sleeps_silently_when_idle() {
        let mut v = AcidBassVoice::new(48_000.0);
        let (mut l, mut r) = (vec![0.0; 256], vec![0.0; 256]);
        v.process_add(&mut l, &mut r);
        assert!(l.iter().all(|&x| x == 0.0));
        assert!(!v.is_active());
    }

    #[test]
    fn block_size_independent() {
        let make = || {
            let mut v = AcidBassVoice::new(48_000.0);
            v.params.reso = 0.7;
            v.params.glide = 0.25;
            v.note_on(36, 120, false);
            v
        };
        let (mut l1, mut r1) = (vec![0.0_f32; 512], vec![0.0_f32; 512]);
        let mut v1 = make();
        for c in (0..512).step_by(128) {
            v1.process_add(&mut l1[c..c + 128], &mut r1[c..c + 128]);
        }

        let (mut l2, mut r2) = (vec![0.0_f32; 512], vec![0.0_f32; 512]);
        let mut v2 = make();
        for c in (0..512).step_by(32) {
            v2.process_add(&mut l2[c..c + 32], &mut r2[c..c + 32]);
        }

        let max_err = l1
            .iter()
            .zip(l2.iter())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0_f32, f32::max);
        assert!(max_err < 1e-6, "block-size mismatch: {max_err}");
    }
}

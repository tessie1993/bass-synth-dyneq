//! Per-Voice Calibration Grid (8-voice Detune, Pan, Voice Mod) and Per-Note Randomizer
//! (Cutoff, Tune, Pan, Volume).
//!
//! All math and deterministic PRNG lives in Rust; the UI only renders bar positions and sends gestures.

use crate::math::{db_to_lin, Rng};

pub const VOICE_CONTROL_SLOTS: usize = 8;
pub const VOICE_DETUNE_MAX_CT: f32 = 50.0;
pub const VOICE_MOD_MAX: f32 = 64.0;
pub const RAND_TUNE_MAX_CT: f32 = 100.0;
pub const RAND_VOL_MAX_DB: f32 = 12.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VoiceControlParams {
    pub enabled: bool,
    /// Per-voice detune in cents (`-50..+50`).
    pub detune_ct: [f32; VOICE_CONTROL_SLOTS],
    /// Per-voice stereo pan (`-1..+1`).
    pub pan: [f32; VOICE_CONTROL_SLOTS],
    /// Per-voice bipolar modulation offset (`-64..+64`), exposed to the mod matrix as normalized `-1..+1`.
    pub voice_mod: [f32; VOICE_CONTROL_SLOTS],
}

impl Default for VoiceControlParams {
    fn default() -> Self {
        Self {
            enabled: false,
            detune_ct: [0.0; VOICE_CONTROL_SLOTS],
            pan: [0.0; VOICE_CONTROL_SLOTS],
            voice_mod: [0.0; VOICE_CONTROL_SLOTS],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct PerNoteRandParams {
    /// Random filter cutoff spread (`0..1`, mapped to up to ±2 octaves).
    pub rand_cut: f32,
    /// Random pitch spread in cents (`0..100`).
    pub rand_tun_ct: f32,
    /// Random stereo pan spread (`0..1`).
    pub rand_pan: f32,
    /// Random volume attenuation in dB (`0..12`).
    pub rand_vol_db: f32,
}

/// Resolved per-note offsets applied when a voice starts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoteVoiceOffsets {
    pub detune_ct: f32,
    pub pan: f32,
    pub cut_oct: f32,
    pub gain_lin: f32,
    /// Normalized `-1..+1` voice mod signal.
    pub voice_mod: f32,
}

impl Default for NoteVoiceOffsets {
    fn default() -> Self {
        Self {
            detune_ct: 0.0,
            pan: 0.0,
            cut_oct: 0.0,
            gain_lin: 1.0,
            voice_mod: 0.0,
        }
    }
}

impl VoiceControlParams {
    pub fn set_detune(&mut self, slot: usize, cents: f32) {
        if slot < VOICE_CONTROL_SLOTS && cents.is_finite() {
            self.detune_ct[slot] = cents.clamp(-VOICE_DETUNE_MAX_CT, VOICE_DETUNE_MAX_CT);
        }
    }

    pub fn set_pan(&mut self, slot: usize, pan: f32) {
        if slot < VOICE_CONTROL_SLOTS && pan.is_finite() {
            self.pan[slot] = pan.clamp(-1.0, 1.0);
        }
    }

    pub fn set_voice_mod(&mut self, slot: usize, val: f32) {
        if slot < VOICE_CONTROL_SLOTS && val.is_finite() {
            self.voice_mod[slot] = val.clamp(-VOICE_MOD_MAX, VOICE_MOD_MAX);
        }
    }

    pub fn reset_row(&mut self, row: u8) {
        match row {
            0 => self.detune_ct = [0.0; VOICE_CONTROL_SLOTS],
            1 => self.pan = [0.0; VOICE_CONTROL_SLOTS],
            2 => self.voice_mod = [0.0; VOICE_CONTROL_SLOTS],
            _ => {}
        }
    }
}

/// Compute combined per-voice calibration + per-note random offsets for voice `voice_idx`.
pub fn sample_note_offsets(
    vc: &VoiceControlParams,
    rn: &PerNoteRandParams,
    voice_idx: usize,
    rng: &mut Rng,
) -> NoteVoiceOffsets {
    let slot = voice_idx % VOICE_CONTROL_SLOTS;
    let mut out = NoteVoiceOffsets::default();

    if vc.enabled {
        out.detune_ct += vc.detune_ct[slot].clamp(-VOICE_DETUNE_MAX_CT, VOICE_DETUNE_MAX_CT);
        out.pan += vc.pan[slot].clamp(-1.0, 1.0);
        out.voice_mod = (vc.voice_mod[slot] / VOICE_MOD_MAX).clamp(-1.0, 1.0);
    }

    let r_cut = if rn.rand_cut.is_finite() {
        rn.rand_cut.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let r_tun = if rn.rand_tun_ct.is_finite() {
        rn.rand_tun_ct.clamp(0.0, RAND_TUNE_MAX_CT)
    } else {
        0.0
    };
    let r_pan = if rn.rand_pan.is_finite() {
        rn.rand_pan.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let r_vol = if rn.rand_vol_db.is_finite() {
        rn.rand_vol_db.clamp(0.0, RAND_VOL_MAX_DB)
    } else {
        0.0
    };

    if r_cut > 0.0 {
        out.cut_oct = rng.next_bipolar() * r_cut * 2.0;
    }
    if r_tun > 0.0 {
        out.detune_ct += rng.next_bipolar() * r_tun;
    }
    if r_pan > 0.0 {
        out.pan = (out.pan + rng.next_bipolar() * r_pan).clamp(-1.0, 1.0);
    }
    if r_vol > 0.0 {
        // Attenuation only (`-r_vol .. 0 dB`) so random vol never causes unexpected clipping.
        let atten_db = -rng.next_f32() * r_vol;
        out.gain_lin = db_to_lin(atten_db);
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_voice_control_and_zero_random_are_neutral() {
        let vc = VoiceControlParams::default();
        let rn = PerNoteRandParams::default();
        let mut rng = Rng::new(42);
        let o = sample_note_offsets(&vc, &rn, 3, &mut rng);
        assert_eq!(o, NoteVoiceOffsets::default());
    }

    #[test]
    fn voice_control_and_random_stay_within_bounds() {
        let mut vc = VoiceControlParams {
            enabled: true,
            ..Default::default()
        };
        vc.set_detune(2, 15.0);
        vc.set_pan(2, -0.5);
        vc.set_voice_mod(2, 32.0);
        let rn = PerNoteRandParams {
            rand_cut: 0.5,
            rand_tun_ct: 20.0,
            rand_pan: 0.4,
            rand_vol_db: 6.0,
        };
        let mut rng = Rng::new(12345);
        for _ in 0..64 {
            let o = sample_note_offsets(&vc, &rn, 2, &mut rng);
            assert!(o.detune_ct >= -5.0 && o.detune_ct <= 35.0);
            assert!(o.pan >= -1.0 && o.pan <= 1.0);
            assert!(o.cut_oct >= -1.0 && o.cut_oct <= 1.0);
            assert!(o.gain_lin > 0.49 && o.gain_lin <= 1.0);
            assert!((o.voice_mod - 0.5).abs() < 1e-6);
        }
    }

    #[test]
    fn reset_row_clears_only_selected_row() {
        let mut vc = VoiceControlParams {
            enabled: true,
            ..Default::default()
        };
        for i in 0..VOICE_CONTROL_SLOTS {
            vc.set_detune(i, 12.0);
            vc.set_pan(i, -0.4);
            vc.set_voice_mod(i, 24.0);
        }
        vc.reset_row(0);
        assert!(vc.detune_ct.iter().all(|&v| v == 0.0));
        assert!(vc.pan.iter().all(|&v| (v + 0.4).abs() < 1e-6));
        assert!(vc.voice_mod.iter().all(|&v| (v - 24.0).abs() < 1e-6));

        vc.reset_row(1);
        assert!(vc.pan.iter().all(|&v| v == 0.0));
        assert!(vc.voice_mod.iter().all(|&v| (v - 24.0).abs() < 1e-6));

        vc.reset_row(2);
        assert!(vc.voice_mod.iter().all(|&v| v == 0.0));
    }
}

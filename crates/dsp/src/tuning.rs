//! Per-instance tuning from a tuning file: each MIDI note's offset in semitones from equal
//! temperament, read between notes so glides stay smooth. Patches embed it (`asset_ref`).

pub const TUNING_NOTES: usize = 128;
/// Largest offset accepted, in semitones either way.
const MAX_OFFSET: f32 = 64.0;

#[derive(Clone, Copy, Debug)]
pub struct Tuning {
    offsets: [f32; TUNING_NOTES],
    on: bool,
}

impl Default for Tuning {
    fn default() -> Self {
        Tuning {
            offsets: [0.0; TUNING_NOTES],
            on: false,
        }
    }
}

impl Tuning {
    /// Sets the offsets of notes 0..; fewer than 128 values (or none) clear the tuning.
    pub fn set(&mut self, offsets: &[f32]) {
        if offsets.len() < TUNING_NOTES {
            *self = Tuning::default();
            return;
        }
        for (o, v) in self.offsets.iter_mut().zip(offsets) {
            *o = if v.is_finite() {
                v.clamp(-MAX_OFFSET, MAX_OFFSET)
            } else {
                0.0
            };
        }
        self.on = self.offsets.iter().any(|v| *v != 0.0);
    }

    pub fn is_on(&self) -> bool {
        self.on
    }

    /// The offsets as set (all zero when off).
    pub fn offsets(&self) -> &[f32; TUNING_NOTES] {
        &self.offsets
    }

    /// Offset in semitones at a (possibly fractional) MIDI pitch.
    #[inline]
    pub fn offset(&self, midi: f32) -> f32 {
        if !self.on {
            return 0.0;
        }
        let m = if midi.is_finite() { midi.clamp(0.0, 127.0) } else { 0.0 };
        let i = (m as usize).min(TUNING_NOTES - 1);
        let j = (i + 1).min(TUNING_NOTES - 1);
        let t = m - i as f32;
        self.offsets[i] + (self.offsets[j] - self.offsets[i]) * t
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_apply_between_notes_and_clear() {
        let mut t = Tuning::default();
        assert_eq!(t.offset(60.0), 0.0);
        let mut v = [0.0f32; TUNING_NOTES];
        v[60] = 0.5;
        v[61] = -0.25;
        v[0] = f32::NAN;
        v[127] = 500.0;
        t.set(&v);
        assert!(t.is_on());
        assert_eq!(t.offset(60.0), 0.5);
        assert!((t.offset(60.5) - 0.125).abs() < 1e-6);
        assert_eq!(t.offset(0.0), 0.0);
        assert_eq!(t.offset(200.0), MAX_OFFSET);
        t.set(&[]);
        assert!(!t.is_on());
        assert_eq!(t.offset(60.0), 0.0);
    }
}

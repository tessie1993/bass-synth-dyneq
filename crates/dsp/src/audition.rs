//! Audition notes: a note-on with a length in samples, released by the engine.
//! Track 0 is the synth; other tracks are session instruments.

use crate::BassSynthEngine;

pub const AUDITION_MAX: usize = 16;

#[derive(Clone, Copy, Debug, Default)]
struct Pending {
    track: u16,
    note: u8,
    left: u32,
    used: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Auditions {
    slots: [Pending; AUDITION_MAX],
}

impl Auditions {
    /// Schedules the release; a note already waiting restarts its length. When full, the note
    /// closest to its end is handed back to release now.
    fn add(&mut self, track: u16, note: u8, samples: u32) -> Option<(u16, u8)> {
        let left = samples.max(1);
        if let Some(p) = self
            .slots
            .iter_mut()
            .find(|p| p.used && p.track == track && p.note == note)
        {
            p.left = left;
            return None;
        }
        let (i, evicted) = match self.slots.iter().position(|p| !p.used) {
            Some(i) => (i, None),
            None => {
                let i = (0..AUDITION_MAX).min_by_key(|&i| self.slots[i].left).unwrap_or(0);
                (i, Some((self.slots[i].track, self.slots[i].note)))
            }
        };
        self.slots[i] = Pending {
            track,
            note,
            left,
            used: true,
        };
        evicted
    }

    fn remove(&mut self, track: u16, note: u8) -> bool {
        match self
            .slots
            .iter_mut()
            .find(|p| p.used && p.track == track && p.note == note)
        {
            Some(p) => {
                p.used = false;
                true
            }
            None => false,
        }
    }

    /// Notes whose length ends within the next `frames` samples.
    fn due(&mut self, frames: u32, out: &mut [(u16, u8); AUDITION_MAX]) -> usize {
        let mut n = 0;
        for p in self.slots.iter_mut().filter(|p| p.used) {
            if p.left <= frames {
                p.used = false;
                out[n] = (p.track, p.note);
                n += 1;
            } else {
                p.left -= frames;
            }
        }
        n
    }

    pub fn pending(&self) -> usize {
        self.slots.iter().filter(|p| p.used).count()
    }
}

impl BassSynthEngine {
    /// Plays `note` on `track` for `samples` samples; on the synth it goes through the clip and the arp
    /// like a key. `vel` 0 releases a waiting audition now. Returns false for a track that cannot play notes.
    pub fn audition(&mut self, track: u32, note: u8, vel: f32, samples: u32) -> bool {
        let Ok(track) = u16::try_from(track) else { return false };
        let note = note & 0x7F;
        if !(vel > 0.0) {
            if self.auditions.remove(track, note) {
                self.audition_off(track, note);
            }
            return true;
        }
        if track > 0 && !self.session.inst_note(track as usize, note, vel.clamp(0.01, 1.0)) {
            return false;
        }
        if track == 0 {
            self.input_note_on(note, vel.clamp(0.05, 1.0));
        }
        if let Some((t, n)) = self.auditions.add(track, note, samples) {
            self.audition_off(t, n);
        }
        true
    }

    /// Releases auditions that end in this block; called at the start of every block.
    pub(crate) fn release_auditions(&mut self, frames: usize) {
        let mut due = [(0u16, 0u8); AUDITION_MAX];
        let n = self.auditions.due(frames as u32, &mut due);
        for &(t, note) in &due[..n] {
            self.audition_off(t, note);
        }
    }

    fn audition_off(&mut self, track: u16, note: u8) {
        if track == 0 {
            self.input_note_off(note, 0.5);
        } else {
            self.session.inst_note(track as usize, note, 0.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn releases_after_the_length_and_restarts_repeats() {
        let mut a = Auditions::default();
        let mut out = [(0, 0); AUDITION_MAX];
        assert_eq!(a.add(0, 60, 300), None);
        assert_eq!(a.add(2, 36, 100), None);
        assert_eq!(a.due(128, &mut out), 1);
        assert_eq!(out[0], (2, 36));
        assert_eq!(a.add(0, 60, 300), None);
        assert_eq!(a.due(128, &mut out), 0);
        assert_eq!(a.due(128, &mut out), 0);
        assert_eq!(a.due(128, &mut out), 1);
        assert_eq!(a.pending(), 0);
    }

    #[test]
    fn a_full_list_hands_back_the_note_nearest_its_end() {
        let mut a = Auditions::default();
        for k in 0..AUDITION_MAX as u8 {
            assert_eq!(a.add(0, k, 1000 + k as u32), None);
        }
        assert_eq!(a.add(0, 100, 50), Some((0, 0)));
    }

    #[test]
    fn engine_audition_sounds_then_goes_quiet() {
        let mut e = BassSynthEngine::new(48_000.0);
        e.init_patch();
        assert!(e.audition(0, 48, 0.9, 4800));
        assert!(!e.audition(70_000, 48, 0.9, 10));
        let (mut l, mut r) = ([0.0f32; 128], [0.0f32; 128]);
        let mut peak = 0.0f32;
        for _ in 0..50 {
            e.process_block(&mut l, &mut r);
            peak = peak.max(l.iter().fold(0.0, |m, x| m.max(x.abs())));
        }
        assert!(peak > 1e-3);
        assert_eq!(e.auditions.pending(), 0);
        assert!(e.audition(0, 50, 0.9, 48_000));
        assert!(e.audition(0, 50, 0.0, 0));
        assert_eq!(e.auditions.pending(), 0);
        let mut tail = 0.0f32;
        for k in 0..400 {
            e.process_block(&mut l, &mut r);
            if k > 380 {
                tail = tail.max(l.iter().fold(0.0, |m, x| m.max(x.abs())));
            }
        }
        assert!(tail < peak * 0.05, "{tail} {peak}");
    }
}

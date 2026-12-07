//! One transport for the synth clip, the arpeggiator clock and the arrangement.

use super::{ClipRef, Session};

impl Session {
    /// True when any track holds a clip placement.
    pub fn has_arrangement(&self) -> bool {
        self.tracks.iter().any(|t| t.used && !t.placements.is_empty())
    }

    /// Placements of `track` as (id, kind 0 MIDI / 1 audio, clip, start, length, offset, looped) records.
    pub fn write_placements(&self, track: usize, out: &mut [f32]) -> usize {
        let Some(t) = self.tracks.get(track).filter(|t| t.used) else {
            return 0;
        };
        let mut n = 0;
        for p in &t.placements {
            let Some(o) = out.get_mut(n * 7..n * 7 + 7) else { break };
            let (kind, clip) = match p.clip {
                ClipRef::Midi(c) => (0.0, c),
                ClipRef::Audio(c) => (1.0, c),
            };
            o.copy_from_slice(&[
                p.id as f32,
                kind,
                clip as f32,
                p.start as f32,
                p.length as f32,
                p.offset as f32,
                p.looped as u8 as f32,
            ]);
            n += 1;
        }
        n
    }
}

#[cfg(test)]
mod tests {
    use super::super::TrackKind;
    use crate::BassSynthEngine;

    fn peak(e: &mut BassSynthEngine, blocks: usize) -> f32 {
        let (mut l, mut r) = (vec![0.0; 128], vec![0.0; 128]);
        let mut p = 0.0_f32;
        for _ in 0..blocks {
            e.process_block(&mut l, &mut r);
            p = l.iter().fold(p, |m, x| m.max(x.abs()));
        }
        p
    }

    fn sampler_with_hit(e: &mut BassSynthEngine) -> usize {
        let s = &mut e.session;
        let id = s.pool.alloc(4800, 1, 48_000.0);
        s.pool.write(id as usize, 0, 0, &vec![0.5; 4800]);
        let t = s.add_track(TrackKind::Sampler) as usize;
        s.tracks[t].kit_mut().unwrap().assign(36, 0, id);
        let c = s.new_midi_clip(3840.0, false);
        s.midi_clip_mut(c as usize)
            .unwrap()
            .set_notes(&[0.0, 480.0, 36.0, 1.0, 0.0]);
        assert!(s.add_placement(t, super::ClipRef::Midi(c as u32), 0.0, 3840.0, 0.0, true) >= 0);
        t
    }

    #[test]
    fn param_8_drives_the_arrangement_transport() {
        let mut e = BassSynthEngine::new(48_000.0);
        e.set_param(1929, 0.0);
        sampler_with_hit(&mut e);
        assert!(!e.session.playing());
        e.set_param(8, 1.0);
        assert!(e.session.playing());
        assert!(peak(&mut e, 40) > 0.1);
        e.set_param(8, 0.0);
        assert!(!e.session.playing());
        assert_eq!(e.get_param(8), 0.0);
    }

    #[test]
    fn a_one_shot_synth_clip_does_not_stop_a_running_arrangement() {
        let mut e = BassSynthEngine::new(48_000.0);
        sampler_with_hit(&mut e);
        e.set_param(1933, crate::clip::MODE_ONE_SHOT as f32);
        e.set_param(1, 240.0);
        e.set_param(8, 1.0);
        peak(&mut e, 1000);
        assert_eq!(e.get_param(8), 1.0);
        assert!(e.session.playing());
    }

    #[test]
    fn placements_read_back() {
        let mut e = BassSynthEngine::new(48_000.0);
        let t = sampler_with_hit(&mut e);
        let mut out = [0.0_f32; 14];
        assert_eq!(e.session.write_placements(t, &mut out), 1);
        assert_eq!(&out[1..7], &[0.0, 0.0, 0.0, 3840.0, 0.0, 1.0]);
        assert_eq!(e.session.write_placements(7, &mut out), 0);
    }
}

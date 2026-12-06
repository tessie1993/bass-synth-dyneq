//! Instrument commands that reach beyond one instrument: SAMPLER slices to a DRUM KIT or a MIDI
//! clip, DRUM KIT presets.

use super::clips::MidiClip;
use super::inst_drumkit::{lf, Layer, Pad as KitPad, MAX_LAYERS};
use super::store::{kit_export, kit_parse, KitDoc};
use super::{ClipRef, InstKind, Session};

impl Session {
    /// "Slices to drum kit": the SAMPLER of `track` becomes a DRUM KIT with one pad per slice
    /// (notes 36 upward). Returns the pads made, or a negative reason.
    pub fn smp_to_kit(&mut self, track: usize) -> i32 {
        let Some(t) = self.tracks.get(track).filter(|t| t.used) else {
            return -1;
        };
        let Some(s) = t.smp() else { return -1 };
        let slices = s.slices_to_kit(&self.pool);
        if slices.is_empty() {
            return -1;
        }
        let mut d = KitDoc::empty();
        for k in &slices {
            let mut l = Layer::default();
            l.set(lf::SAMPLE, k.sample as f32);
            l.set(lf::START, k.start);
            let len = if k.start < 1.0 {
                ((k.end - k.start) / (1.0 - k.start)).clamp(0.0, 1.0)
            } else {
                0.0
            };
            l.set(lf::LENGTH, len);
            l.set(lf::REVERSE, k.reverse as u8 as f32);
            let mut p = KitPad {
                layers: [Layer::default(); MAX_LAYERS],
                n_layers: 1,
                ..KitPad::default()
            };
            p.layers[0] = l;
            p.name = format!("SLICE {}", k.note as i32 - 35);
            d.pads.push((k.note, p));
        }
        let r = self.set_instrument(track, InstKind::DrumKit);
        if r < 0 {
            return r;
        }
        if let Some(k) = self.tracks[track].kit_mut() {
            k.assign_doc(&d);
        }
        slices.len() as i32
    }

    /// "Slices to MIDI clip": a clip on `track` at `start` (NaN: the playhead) playing the slices in
    /// order at their original timing. Returns the placement id or -1.
    pub fn smp_to_clip(&mut self, track: usize, start: f64) -> i32 {
        let bpm = if self.bpm > 0.0 { self.bpm as f32 } else { 120.0 };
        let Some(t) = self.tracks.get(track).filter(|t| t.used) else {
            return -1;
        };
        let Some(s) = t.smp() else { return -1 };
        let (notes, length) = s.slices_to_midi(&self.pool, bpm);
        if notes.is_empty() || !(length > 0.0) {
            return -1;
        }
        let at = if start.is_finite() {
            start.max(0.0)
        } else {
            self.current_tick()
        };
        let ci = Self::free_slot(
            &mut self.midi_clips,
            MidiClip {
                notes,
                length,
                looped: false,
                ..Default::default()
            },
        );
        if ci < 0 {
            return -1;
        }
        let id = self.add_placement(track, ClipRef::Midi(ci as u32), at, length, 0.0, false);
        if id < 0 {
            self.midi_clips[ci as usize] = None;
        }
        id
    }

    /// The DRUM KIT of `track` as a preset.
    pub fn kit_export(&self, track: usize) -> Option<Vec<u8>> {
        self.tracks.get(track).filter(|t| t.used)?.kit().map(kit_export)
    }

    /// Loads a DRUM KIT preset into MIDI track `track` (its instrument becomes a DRUM KIT).
    pub fn kit_import(&mut self, track: usize, preset: &[u8]) -> bool {
        let Some(d) = kit_parse(preset) else { return false };
        if self.set_instrument(track, InstKind::DrumKit) < 0 {
            return false;
        }
        match self.tracks[track].kit_mut() {
            Some(k) => {
                k.assign_doc(&d);
                true
            }
            None => false,
        }
    }
}

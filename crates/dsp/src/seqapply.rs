//! Loads bank slots into the engine. The writer remembers what it wrote, so the engine's change
//! notifications for those values are not mistaken for edits made on the engine.

use crate::clip::{CLIP_NOTES, LANE_POINTS};
use crate::seqbank::{SeqBanks, SlotNote, ARP_IDS, ARP_TRIG_OCT_PARAM, CLIP_LANE_BASE, CLIP_NOTE_BASE};
use crate::BassSynthEngine;

/// `SlotWriter::param_changed`: an arp setting went to the bank.
pub const CHANGED_ARP: u32 = 1;
/// A clip setting went to the bank.
pub const CHANGED_CLIP: u32 = 2;
/// A clip note or macro lane parameter changed on the engine: the bank has to pull them.
pub const CHANGED_NOTES: u32 = 3;

#[derive(Clone, Debug, Default)]
pub struct SlotWriter {
    sent: Vec<(u32, f32)>,
}

impl SlotWriter {
    fn write(&mut self, e: &mut BassSynthEngine, pairs: &[(u32, f32)]) -> usize {
        let before: Vec<f32> = pairs.iter().map(|p| e.get_param(p.0)).collect();
        // read again before each write: selecting a slot can change what the engine holds
        for &(id, v) in pairs {
            if e.get_param(id) != v {
                e.set_param(id, v);
            }
        }
        self.sent = pairs.iter().map(|p| (p.0, e.get_param(p.0))).collect();
        self.sent
            .iter()
            .zip(&before)
            .filter(|(now, was)| now.1 != **was)
            .count()
    }

    /// Loads the active slot of `kind` into the engine; returns how many parameters changed.
    pub fn apply_slot(&mut self, banks: &SeqBanks, kind: usize, e: &mut BassSynthEngine) -> usize {
        self.write(e, &banks.slot_pairs(kind))
    }

    /// Notes of an edit in progress: into the active clip slot and its note parameters on the engine.
    pub fn apply_notes(&mut self, banks: &mut SeqBanks, notes: &[SlotNote], e: &mut BassSynthEngine) -> usize {
        banks.live_notes(notes);
        let pairs: Vec<(u32, f32)> = banks
            .active_clip()
            .packed()
            .iter()
            .enumerate()
            .map(|(k, &x)| (CLIP_NOTE_BASE + k as u32, x))
            .collect();
        self.write(e, &pairs)
    }

    /// The engine announced parameter `id` = `v`. Returns 0 for the writer's own values and for ids no
    /// slot holds, else `CHANGED_ARP`, `CHANGED_CLIP` (stored in the bank) or `CHANGED_NOTES`.
    pub fn param_changed(&mut self, banks: &mut SeqBanks, id: u32, v: f32) -> u32 {
        if let Some(i) = self.sent.iter().position(|p| p.0 == id) {
            if self.sent.swap_remove(i).1 == v {
                return 0;
            }
        }
        if (CLIP_NOTE_BASE..CLIP_NOTE_BASE + CLIP_NOTES as u32).contains(&id)
            || (CLIP_LANE_BASE..CLIP_LANE_BASE + LANE_POINTS as u32).contains(&id)
        {
            return CHANGED_NOTES;
        }
        if !banks.edit(id, v) {
            return 0;
        }
        if ARP_IDS.contains(&id) || id == ARP_TRIG_OCT_PARAM {
            CHANGED_ARP
        } else {
            CHANGED_CLIP
        }
    }

    /// The bank took the engine's values over: nothing written earlier is expected back.
    pub fn forget(&mut self) {
        self.sent.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clip::ClipNote;
    use crate::seqbank::{factory_bank_names, ARP_SLOT_PARAM, CLIP_SET_IDS, KIND_ARP, KIND_CLIP, SLOTS};

    fn snapshot(e: &BassSynthEngine) -> Vec<(u32, f32)> {
        SeqBanks::pull_ids().map(|id| (id, e.get_param(id))).collect()
    }

    /// What the host does after an engine call: announce every parameter whose value changed.
    fn announce(w: &mut SlotWriter, b: &mut SeqBanks, e: &BassSynthEngine, before: &[(u32, f32)]) -> Vec<u32> {
        before
            .iter()
            .filter(|&&(id, v)| e.get_param(id) != v)
            .map(|&(id, _)| w.param_changed(b, id, e.get_param(id)))
            .filter(|&r| r != 0)
            .collect()
    }

    #[test]
    fn every_factory_slot_loads_without_reading_as_an_edit() {
        for kind in [KIND_ARP, KIND_CLIP] {
            for bank in 0..factory_bank_names(kind).len() {
                let mut b = SeqBanks::default();
                let mut w = SlotWriter::default();
                let mut e = BassSynthEngine::new(48_000.0);
                assert!(b.load_factory(kind, bank));
                b.arp.edit_all = true;
                b.clip.edit_all = true;
                for slot in 0..SLOTS {
                    b.select(kind, slot);
                    let stored = (b.arp.slots.clone(), b.clip.slots.clone());
                    let before = snapshot(&e);
                    w.apply_slot(&b, kind, &mut e);
                    let edits = announce(&mut w, &mut b, &e, &before);
                    assert_eq!(edits, Vec::<u32>::new(), "kind {kind} bank {bank} slot {slot}");
                    assert_eq!((b.arp.slots.clone(), b.clip.slots.clone()), stored);
                    assert!(!b.arp.modified && !b.clip.modified);
                }
            }
        }
    }

    #[test]
    fn a_loaded_slot_plays_its_own_values() {
        let mut b = SeqBanks::default();
        let mut w = SlotWriter::default();
        let mut e = BassSynthEngine::new(48_000.0);
        b.select(KIND_ARP, 3);
        w.apply_slot(&b, KIND_ARP, &mut e);
        w.apply_slot(&b, KIND_CLIP, &mut e);
        assert_eq!(e.get_param(ARP_SLOT_PARAM), 3.0);
        assert!(!b.pull(|id| e.get_param(id)), "the engine holds what the slots hold");
    }

    #[test]
    fn apply_counts_changes_and_selects_the_arp_slot() {
        let mut b = SeqBanks::default();
        let mut w = SlotWriter::default();
        let mut e = BassSynthEngine::new(48_000.0);
        b.select(KIND_ARP, 5);
        assert!(w.apply_slot(&b, KIND_ARP, &mut e) > 0);
        assert_eq!(e.get_param(ARP_SLOT_PARAM), 5.0);
        assert_eq!(w.apply_slot(&b, KIND_ARP, &mut e), 0, "already loaded");
    }

    #[test]
    fn edits_after_a_load_still_reach_the_bank() {
        let mut b = SeqBanks::default();
        let mut w = SlotWriter::default();
        let mut e = BassSynthEngine::new(48_000.0);
        b.select(KIND_ARP, 2);
        w.apply_slot(&b, KIND_ARP, &mut e);
        let at = ARP_IDS.iter().position(|&i| i == 1906).unwrap();
        let loaded = e.get_param(1906);
        assert_eq!(w.param_changed(&mut b, 1906, loaded), 0, "the loaded value coming back");
        assert!(!b.arp.modified);
        assert_eq!(w.param_changed(&mut b, 1906, loaded + 1.0), CHANGED_ARP);
        assert_eq!(b.arp.slots[2].vals[at], loaded + 1.0);
        assert_eq!(
            w.param_changed(&mut b, 1906, loaded),
            CHANGED_ARP,
            "back to the loaded value is an edit"
        );
        assert_eq!(b.arp.slots[2].vals[at], loaded);
        assert!(b.arp.modified);
        assert_eq!(w.param_changed(&mut b, CLIP_SET_IDS[6], 5.0), CHANGED_CLIP);
        assert_eq!(w.param_changed(&mut b, ARP_SLOT_PARAM, 4.0), 0);
        assert_eq!(w.param_changed(&mut b, 1, 120.0), 0);
    }

    #[test]
    fn a_value_the_engine_changed_while_loading_is_an_edit() {
        let mut b = SeqBanks::default();
        let mut w = SlotWriter::default();
        let mut e = BassSynthEngine::new(48_000.0);
        w.apply_slot(&b, KIND_CLIP, &mut e);
        let id = CLIP_SET_IDS[6];
        assert_eq!(w.param_changed(&mut b, id, -11.0), CHANGED_CLIP);
        assert_eq!(b.active_clip().set[6], -11.0);
    }

    #[test]
    fn live_notes_go_to_the_slot_and_the_engine_as_one_step() {
        let mut b = SeqBanks::default();
        let mut w = SlotWriter::default();
        let mut e = BassSynthEngine::new(48_000.0);
        b.select(KIND_ARP, 3);
        w.apply_slot(&b, KIND_ARP, &mut e);
        w.apply_slot(&b, KIND_CLIP, &mut e);
        let notes = [
            SlotNote::new(8, 4, 48, 15, false),
            SlotNote::new(0, 2, 36, 9, false),
            SlotNote::new(4, 2, 40, 9, true),
        ];
        let before = snapshot(&e);
        assert!(w.apply_notes(&mut b, &notes, &mut e) > 0);
        assert!(b.clip.modified);
        assert_eq!(b.active_clip().notes.len(), 3);
        let first = ClipNote::unpack(e.get_param(CLIP_NOTE_BASE));
        let second = ClipNote::unpack(e.get_param(CLIP_NOTE_BASE + 1));
        assert_eq!((first.start, first.pitch, second.start, second.pitch), (0, 36, 8, 48));
        assert_eq!(
            e.get_param(CLIP_NOTE_BASE + 2),
            0.0,
            "the muted note stays out of the engine"
        );
        assert_eq!(announce(&mut w, &mut b, &e, &before), Vec::<u32>::new());
        assert!(!b.pull(|id| e.get_param(id)));
        assert_eq!(b.active_clip().notes.len(), 3, "the muted note stays in the slot");
        assert_eq!(w.apply_notes(&mut b, &notes, &mut e), 0);
    }

    #[test]
    fn note_changes_from_elsewhere_ask_for_a_pull() {
        let mut b = SeqBanks::default();
        let mut w = SlotWriter::default();
        let mut e = BassSynthEngine::new(48_000.0);
        w.apply_slot(&b, KIND_CLIP, &mut e);
        let other = ClipNote::new(2, 2, 60, 1.0).pack();
        assert_eq!(w.param_changed(&mut b, CLIP_NOTE_BASE, other), CHANGED_NOTES);
        let own = e.get_param(CLIP_NOTE_BASE + 1);
        assert_eq!(w.param_changed(&mut b, CLIP_NOTE_BASE + 1, own), 0);
        w.forget();
        let third = e.get_param(CLIP_NOTE_BASE + 2);
        assert_eq!(w.param_changed(&mut b, CLIP_NOTE_BASE + 2, third), CHANGED_NOTES);
    }
}

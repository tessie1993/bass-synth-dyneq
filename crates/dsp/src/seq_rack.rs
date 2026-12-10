//! Clip slots beyond the selected one: TRIGGER MODE Mono / Poly, slot launches and the players of the
//! other slots. The host writes each slot's notes and settings into the rack; the selected slot plays from
//! the clip parameters as before.

use crate::arp::ArpParams;
use crate::clip::{Clip, ClipOut, ClipParams, LANE_MACROS};
use crate::modulation::NUM_MACROS;
use crate::seqbank::{self, SeqBanks, KIND_ARP, KIND_CLIP, SLOTS};
use crate::{seqlog, BassSynthEngine};

/// TRIGGER MODE values.
pub const TRIGGER_MONO: u8 = 0;
pub const TRIGGER_POLY: u8 = 1;
/// MIDI Input Trigger Octave: 0 Off, 1 the lowest MIDI octave (notes 0-11) .. 11 (notes 120-127).
pub const TRIG_OCT_MAX: u8 = 11;
pub const TRIG_OCT_DEFAULT: u8 = 1;

/// Slot a note of trigger octave `oct` picks, or None for a note outside it (or the octave Off).
pub fn trigger_slot(oct: u8, note: u8) -> Option<usize> {
    if oct == 0 {
        return None;
    }
    let base = (oct.min(TRIG_OCT_MAX) as usize - 1) * 12;
    let n = note as usize;
    (n >= base && n < base + SLOTS).then(|| n - base)
}

/// What the host last sent to the engine's racks, so a bank change sends only the slots it touched. A rack
/// record is `[kind, slot, count, values..]`; the selected slot of each kind plays from the parameters and is
/// never sent (it is sent again once another slot is selected).
pub struct RackSync {
    sent: Vec<Vec<f32>>,
}

impl Default for RackSync {
    fn default() -> Self {
        Self {
            sent: vec![Vec::new(); 2 * SLOTS],
        }
    }
}

impl RackSync {
    /// Records of the slots that differ from what was sent last; empty when the racks are up to date.
    pub fn delta(&mut self, banks: &SeqBanks) -> Vec<f32> {
        let mut out = Vec::new();
        for kind in [KIND_ARP, KIND_CLIP] {
            let active = if kind == KIND_ARP {
                banks.arp.active
            } else {
                banks.clip.active
            };
            for slot in 0..SLOTS {
                let at = kind * SLOTS + slot;
                if slot == active {
                    self.sent[at].clear();
                    continue;
                }
                let v = banks.rack_values(kind, slot);
                if v == self.sent[at] {
                    continue;
                }
                out.extend([kind as f32, slot as f32, v.len() as f32]);
                out.extend_from_slice(&v);
                self.sent[at] = v;
            }
        }
        out
    }

    /// The engine lost its racks: the next delta sends every slot.
    pub fn forget(&mut self) {
        self.sent.iter_mut().for_each(Vec::clear);
    }
}

/// Which slots of a rail show as playing. Clips: `active_on` is the selected slot's transport and `tele` the
/// engine's playing-slot mask; arps: `active_on` is ARP on and `tele` the slot the arp plays.
pub fn rail_playing(kind: usize, active: usize, active_on: bool, tele: u32) -> [bool; SLOTS] {
    let mut out = [false; SLOTS];
    for (k, o) in out.iter_mut().enumerate() {
        *o = if kind == KIND_ARP {
            active_on && k == tele as usize
        } else if k == active {
            active_on
        } else {
            tele & (1 << k) != 0
        };
    }
    out
}

impl BassSynthEngine {
    /// Writes the records of `RackSync::delta` into the racks; returns how many slots were written.
    pub fn rack_load(&mut self, data: &[f32]) -> u32 {
        let mut n = 0;
        let mut at = 0;
        while at + 3 <= data.len() {
            let (kind, slot, len) = (data[at] as usize, data[at + 1] as usize, data[at + 2] as usize);
            let end = (at + 3 + len).min(data.len());
            let vals = &data[at + 3..end];
            let ok = if kind == KIND_ARP {
                self.arp_rack_write(slot, vals)
            } else {
                self.clip_rack_write(slot, vals)
            };
            n += ok as u32;
            at = end;
        }
        n
    }

    /// A clip slot's play button: a playing slot stops, any other launches (CLIP turns on). The selected slot
    /// alone starts and stops the transport as before; beside other slots it launches and stops on its own.
    /// Returns 1 launched, 2 stopped, 0 for a rack slot the host has not written.
    pub fn clip_slot_play(&mut self, slot: usize) -> u32 {
        if slot >= SLOTS {
            return 0;
        }
        let a = self.params.clip_slot as usize;
        let others = (0..SLOTS).any(|k| k != a && self.clip_rack[k].is_active());
        let playing = if slot == a {
            self.params.pattern_playing || self.clip.is_active()
        } else {
            self.clip_rack[slot].is_active()
        };
        if playing {
            if slot == a && !others {
                self.set_pattern_playing(false);
            } else {
                self.clip_launch(slot, false);
                if slot == a && self.params.pattern_playing {
                    self.params.pattern_playing = false;
                    self.notices.push(8);
                }
            }
            return 2;
        }
        if slot != a && !self.clip_rack_ok[slot] {
            return 0;
        }
        if !self.params.clip_params.enabled {
            self.set_param(crate::param_ids::seq::CLIP_ON, 1.0);
        }
        if slot == a && !others {
            self.set_pattern_playing(true);
        } else {
            self.clip_launch(slot, true);
        }
        1
    }

    /// An arp slot's play button: the slot the arp plays turns the arp off; any other slot plays from the next
    /// launch (RETRIGGER LAUNCH on the LAUNCH QUANT grid), the arp turning on, while the selected slot stays the
    /// one the panes edit. Returns 1 launched, 2 stopped, 0 for a rack slot the host has not written.
    pub fn arp_slot_play(&mut self, slot: usize) -> u32 {
        if slot >= SLOTS {
            return 0;
        }
        if self.params.arp_params.enabled && self.arp_slot_playing() == slot {
            self.set_param(crate::param_ids::seq::ARP_ON, 0.0);
            return 2;
        }
        let selected = slot == self.params.arp_slot as usize;
        if !selected && !self.arp_rack_ok[slot] {
            return 0;
        }
        if !self.params.arp_params.enabled {
            self.set_param(crate::param_ids::seq::ARP_ON, 1.0);
        }
        self.arp_play_slot = (!selected).then_some(slot);
        self.arp.launch();
        1
    }

    /// The selected slot or any slot of the rack is playing.
    pub fn any_clip_active(&self) -> bool {
        self.clip.is_active()
            || self
                .clip_rack
                .iter()
                .enumerate()
                .any(|(k, c)| k != self.params.clip_slot as usize && c.is_active())
    }

    /// Settings rack slot `k` plays by: its own, with CLIP on/off and swing from the module.
    pub(crate) fn rack_clip_params(&self, k: usize) -> ClipParams {
        let mut p = self.params.clip_rack_params[k];
        p.enabled = self.params.clip_params.enabled;
        p.swing = self.params.clip_params.swing;
        p.swing_div = self.params.clip_params.swing_div;
        p
    }

    /// Playing clip slots, bit k for slot k.
    pub fn clip_slots_playing(&self) -> u32 {
        let mut mask = 0;
        for (k, c) in self.clip_rack.iter().enumerate() {
            let on = if k == self.params.clip_slot as usize {
                self.clip.is_active()
            } else {
                c.is_active()
            };
            if on {
                mask |= 1u32 << k;
            }
        }
        mask
    }

    /// Another slot becomes the selected one. Under TRIGGER MODE Poly (or when the new slot is the one
    /// playing) the slot that was selected moves to the rack and plays on, and the new slot keeps whatever it
    /// was doing; under Mono the one running player carries on with the new slot. The clip parameters keep
    /// their values until the host writes the new slot's, so a value the host skips as unchanged is right.
    pub(crate) fn select_clip_slot(&mut self, k: usize) {
        let a = self.params.clip_slot as usize;
        if k == a || k >= SLOTS {
            return;
        }
        self.rec_stop();
        let p = self.params.clip_params;
        let mut parked = Clip::default();
        if self.params.clip_trigger == TRIGGER_POLY || self.clip_rack[k].is_active() {
            self.clip.drop_keys(&p);
            parked = self.clip;
            self.clip = self.clip_rack[k];
        }
        self.clip_rack[a] = parked;
        self.clip_rack_pats[a] = self.params.clip_pattern;
        self.params.clip_rack_params[a] = p;
        self.clip_rack_ok[a] = true;
        self.clip_rack[k] = Clip::default();
        self.params.clip_slot = k as u8;
    }

    /// TRIGGER MODE Mono: a slot whose launch lands on this tick stops every other slot before they play it.
    pub(crate) fn mono_clip_launch(&mut self) {
        let a = self.params.clip_slot as usize;
        let mut land = usize::MAX;
        if self.clip.lands(&self.params.clip_params, self.song_beats) {
            land = a;
        }
        for k in 0..SLOTS {
            if k != a
                && self.clip_rack[k].is_active()
                && self.clip_rack[k].lands(&self.rack_clip_params(k), self.song_beats)
            {
                land = k;
            }
        }
        if land != usize::MAX {
            self.stop_clips_but(land);
        }
    }

    /// Stops every slot but `keep`.
    pub(crate) fn stop_clips_but(&mut self, keep: usize) {
        if keep != self.params.clip_slot as usize && self.clip.is_active() {
            let p = self.params.clip_params;
            self.clip.halt(&p);
        }
        self.stop_rack_clips(keep);
    }

    /// Stops every rack slot but `keep`.
    pub(crate) fn stop_rack_clips(&mut self, keep: usize) {
        for k in 0..SLOTS {
            if k != keep && k != self.params.clip_slot as usize && self.clip_rack[k].is_active() {
                let p = self.rack_clip_params(k);
                self.clip_rack[k].halt(&p);
            }
        }
    }

    /// Notes of one clip player to the voices (through the arp when it is on), and its macro lanes.
    pub(crate) fn clip_events(&mut self, out: &ClipOut) {
        for k in 0..out.n_off {
            self.clip_note_off(out.offs[k]);
        }
        for k in 0..out.n_on {
            let (n, vel) = out.ons[k];
            self.clip_note_on(n, vel);
        }
        self.lane_macros(out.macro_mask, &out.macros);
    }

    /// Automation moves a macro as its knob would: the value is the macro's until the knob or a lane moves it
    /// again, and every matrix row from the macro follows it.
    pub(crate) fn lane_macros(&mut self, mask: u8, vals: &[f32; LANE_MACROS]) {
        if mask == 0 {
            return;
        }
        for (i, &v) in vals.iter().enumerate().take(NUM_MACROS) {
            if mask & (1u8 << i) == 0 {
                continue;
            }
            let v = v.clamp(0.0, 1.0);
            if self.params.macros[i] != v {
                self.params.macros[i] = v;
                self.notices.push(10 + i as u32);
            }
        }
    }

    /// A note another slot already holds starts again; it ends when the last slot holding it lets go.
    fn clip_note_on(&mut self, n: u8, vel: f32) {
        let c = self.params.kb.conform(n);
        self.seq_log.push(seqlog::SRC_CLIP, c, vel);
        let held = self.clip_held[c as usize];
        if held > 0 {
            self.seq_note_off(c, 0.5);
        }
        self.clip_held[c as usize] = held.saturating_add(1);
        self.seq_note_on(c, vel);
    }

    fn clip_note_off(&mut self, n: u8) {
        let c = self.params.kb.conform(n);
        self.seq_log.push(seqlog::SRC_CLIP, c, 0.0);
        let held = self.clip_held[c as usize];
        if held > 1 {
            self.clip_held[c as usize] = held - 1;
            return;
        }
        self.clip_held[c as usize] = 0;
        self.seq_note_off(c, 0.5);
    }

    /// A note of a trigger octave (clip or arp, module on) launches a slot and does not sound; returns true
    /// for such a note.
    pub(crate) fn trigger_note(&mut self, note: u8, down: bool) -> bool {
        let clip = self.clip_trigger_note(note, down);
        let arp = self.arp_trigger_note(note, down);
        clip || arp
    }

    /// Clip slot k for the k-th note of the octave: with NOTE GATE the slot plays while the note is held;
    /// without it a note launches the slot and the next one stops it, as the CLIP keyboard does.
    fn clip_trigger_note(&mut self, note: u8, down: bool) -> bool {
        let Some(k) = trigger_slot(self.params.clip_trig_oct, note) else {
            return false;
        };
        if !self.params.clip_params.enabled {
            return false;
        }
        let a = self.params.clip_slot as usize;
        if k != a && !self.clip_rack_ok[k] {
            return true;
        }
        let p = if k == a {
            self.params.clip_params
        } else {
            self.rack_clip_params(k)
        };
        let quantise = self.any_clip_active() || self.arp.held_len() > 0;
        let c = if k == a { &mut self.clip } else { &mut self.clip_rack[k] };
        if !down {
            c.release_gate(note, &p);
        } else if c.is_active() && !p.note_gate {
            c.halt(&p);
        } else {
            c.launch(&p, quantise, note as i16);
        }
        if down && k == a && !self.params.pattern_playing && self.clip.transport_on() {
            self.params.pattern_playing = true;
            self.notices.push(8);
        }
        true
    }

    /// Arp slot k for the k-th note of the octave: the arp plays that slot's settings from the next launch
    /// (RETRIGGER LAUNCH on the LAUNCH QUANT grid); a note of the selected slot returns to it.
    fn arp_trigger_note(&mut self, note: u8, down: bool) -> bool {
        let Some(k) = trigger_slot(self.params.arp_trig_oct, note) else {
            return false;
        };
        if !self.params.arp_params.enabled {
            return false;
        }
        if down && (k == self.params.arp_slot as usize || self.arp_rack_ok[k]) {
            self.arp_play_slot = (k != self.params.arp_slot as usize).then_some(k);
            self.arp.launch();
        }
        true
    }

    /// Rack slot the arp plays instead of the selected one.
    pub(crate) fn arp_rack_playing(&self) -> Option<usize> {
        self.arp_play_slot
            .filter(|&k| k != self.params.arp_slot as usize && k < SLOTS && self.arp_rack_ok[k])
    }

    /// Arp slot the arp plays: the selected one, or the one a trigger note picked.
    pub fn arp_slot_playing(&self) -> usize {
        self.arp_rack_playing().unwrap_or(self.params.arp_slot as usize)
    }

    /// Puts rack slot `k` in the arp's place for a block (`into`), or back.
    pub(crate) fn swap_arp_rack(&mut self, k: usize, into: bool) {
        core::mem::swap(&mut self.params.arp_params, &mut self.params.arp_rack[k]);
        if into {
            self.params.arp_params.copy_globals(&self.params.arp_rack[k]);
        }
        self.arp_swapped = into;
    }

    /// The arp settings notes are taken with.
    pub(crate) fn arp_live(&self) -> ArpParams {
        match self.arp_rack_playing() {
            Some(k) if !self.arp_swapped => {
                let mut q = self.params.arp_rack[k];
                q.copy_globals(&self.params.arp_params);
                q
            }
            _ => self.params.arp_params,
        }
    }

    /// Settings of arp slot `slot` in `seqbank::ARP_IDS` order, for trigger notes to pick. The selected slot
    /// plays from the arp parameters and is not written: returns false for it.
    pub fn arp_rack_write(&mut self, slot: usize, vals: &[f32]) -> bool {
        if slot >= SLOTS || slot == self.params.arp_slot as usize {
            return false;
        }
        core::mem::swap(&mut self.params.arp_params, &mut self.params.arp_rack[slot]);
        for (&id, &v) in seqbank::ARP_IDS.iter().zip(vals) {
            self.set_param(id, v);
        }
        core::mem::swap(&mut self.params.arp_params, &mut self.params.arp_rack[slot]);
        self.arp_rack_ok[slot] = true;
        true
    }

    /// Notes and settings of clip slot `slot`, in `seqbank::CLIP_RACK_IDS` order, for the rack. The
    /// selected slot plays from the clip parameters and is not written: returns false for it.
    pub fn clip_rack_write(&mut self, slot: usize, vals: &[f32]) -> bool {
        if slot >= SLOTS || slot == self.params.clip_slot as usize {
            return false;
        }
        core::mem::swap(&mut self.clip, &mut self.clip_rack[slot]);
        core::mem::swap(&mut self.params.clip_params, &mut self.params.clip_rack_params[slot]);
        core::mem::swap(&mut self.params.clip_pattern, &mut self.clip_rack_pats[slot]);
        for (&id, &v) in seqbank::CLIP_RACK_IDS.iter().zip(vals) {
            self.set_param(id, v);
        }
        core::mem::swap(&mut self.clip, &mut self.clip_rack[slot]);
        core::mem::swap(&mut self.params.clip_params, &mut self.params.clip_rack_params[slot]);
        core::mem::swap(&mut self.params.clip_pattern, &mut self.clip_rack_pats[slot]);
        self.clip_rack_ok[slot] = true;
        true
    }

    /// Launches (`on`) or stops clip slot `slot`, as its play button does. A launch waits for LAUNCH QUANT
    /// while another clip or the arp runs; under TRIGGER MODE Mono it stops the other slots when it lands.
    /// Returns false for a rack slot the host has not written.
    pub fn clip_launch(&mut self, slot: usize, on: bool) -> bool {
        if slot >= SLOTS {
            return false;
        }
        let quantise = self.any_clip_active() || self.arp.held_len() > 0;
        if slot == self.params.clip_slot as usize {
            let p = self.params.clip_params;
            if on {
                self.clip.launch(&p, quantise, -1);
                if !self.params.pattern_playing && p.enabled {
                    self.params.pattern_playing = true;
                    self.notices.push(8);
                }
            } else {
                self.clip.halt(&p);
            }
            return true;
        }
        if on && !self.clip_rack_ok[slot] {
            return false;
        }
        let p = self.rack_clip_params(slot);
        if on {
            self.clip_rack[slot].launch(&p, quantise, -1);
        } else {
            self.clip_rack[slot].halt(&p);
        }
        true
    }
}

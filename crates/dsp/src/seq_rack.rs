//! Clip slots beyond the selected one: TRIGGER MODE Mono / Poly, slot launches and the players of the
//! other slots. The host writes each slot's notes and settings into the rack; the selected slot plays from
//! the clip parameters as before.

use crate::clip::{Clip, ClipOut, ClipParams, LANE_MACROS};
use crate::modulation::NUM_MACROS;
use crate::seqbank::{self, SLOTS};
use crate::{seqlog, BassSynthEngine};

/// TRIGGER MODE values.
pub const TRIGGER_MONO: u8 = 0;
pub const TRIGGER_POLY: u8 = 1;

impl BassSynthEngine {
    /// The selected slot or any slot of the rack is playing.
    pub fn any_clip_active(&self) -> bool {
        self.clip.is_active()
            || self
                .clip_rack
                .iter()
                .enumerate()
                .any(|(k, c)| k != self.clip_slot as usize && c.is_active())
    }

    /// Settings rack slot `k` plays by: its own, with CLIP on/off and swing from the module.
    pub(crate) fn rack_clip_params(&self, k: usize) -> ClipParams {
        let mut p = self.clip_rack_params[k];
        p.enabled = self.clip_params.enabled;
        p.swing = self.clip_params.swing;
        p.swing_div = self.clip_params.swing_div;
        p
    }

    /// Playing clip slots, bit k for slot k.
    pub fn clip_slots_playing(&self) -> u32 {
        let mut mask = 0;
        for (k, c) in self.clip_rack.iter().enumerate() {
            let on = if k == self.clip_slot as usize {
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
        let a = self.clip_slot as usize;
        if k == a || k >= SLOTS {
            return;
        }
        let p = self.clip_params;
        let mut parked = Clip::default();
        parked.notes = self.clip.notes;
        parked.lanes = self.clip.lanes;
        if self.clip_trigger == TRIGGER_POLY || self.clip_rack[k].is_active() {
            self.clip.drop_keys(&p);
            parked = self.clip;
            let mut next = self.clip_rack[k];
            next.notes = self.clip.notes;
            next.lanes = self.clip.lanes;
            self.clip = next;
        }
        self.clip_rack[a] = parked;
        self.clip_rack_params[a] = p;
        self.clip_rack_ok[a] = true;
        self.clip_rack[k] = Clip::default();
        self.clip_slot = k as u8;
    }

    /// TRIGGER MODE Mono: a slot whose launch lands on this tick stops every other slot before they play it.
    pub(crate) fn mono_clip_launch(&mut self) {
        let a = self.clip_slot as usize;
        let mut land = usize::MAX;
        if self.clip.lands(&self.clip_params, self.song_beats) {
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
        if keep != self.clip_slot as usize && self.clip.is_active() {
            let p = self.clip_params;
            self.clip.halt(&p);
        }
        self.stop_rack_clips(keep);
    }

    /// Stops every rack slot but `keep`.
    pub(crate) fn stop_rack_clips(&mut self, keep: usize) {
        for k in 0..SLOTS {
            if k != keep && k != self.clip_slot as usize && self.clip_rack[k].is_active() {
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
            if self.macros[i] != v {
                self.macros[i] = v;
                self.notices.push(10 + i as u32);
            }
        }
    }

    /// A note another slot already holds starts again; it ends when the last slot holding it lets go.
    fn clip_note_on(&mut self, n: u8, vel: f32) {
        let c = self.kb.conform(n);
        self.seq_log.push(seqlog::SRC_CLIP, c, vel);
        let held = self.clip_held[c as usize];
        if held > 0 {
            self.seq_note_off(c, 0.5);
        }
        self.clip_held[c as usize] = held.saturating_add(1);
        self.seq_note_on(c, vel);
    }

    fn clip_note_off(&mut self, n: u8) {
        let c = self.kb.conform(n);
        self.seq_log.push(seqlog::SRC_CLIP, c, 0.0);
        let held = self.clip_held[c as usize];
        if held > 1 {
            self.clip_held[c as usize] = held - 1;
            return;
        }
        self.clip_held[c as usize] = 0;
        self.seq_note_off(c, 0.5);
    }

    /// Notes and settings of clip slot `slot`, in `seqbank::CLIP_RACK_IDS` order, for the rack. The
    /// selected slot plays from the clip parameters and is not written: returns false for it.
    pub fn clip_rack_write(&mut self, slot: usize, vals: &[f32]) -> bool {
        if slot >= SLOTS || slot == self.clip_slot as usize {
            return false;
        }
        core::mem::swap(&mut self.clip, &mut self.clip_rack[slot]);
        core::mem::swap(&mut self.clip_params, &mut self.clip_rack_params[slot]);
        for (&id, &v) in seqbank::CLIP_RACK_IDS.iter().zip(vals) {
            self.set_param(id, v);
        }
        core::mem::swap(&mut self.clip, &mut self.clip_rack[slot]);
        core::mem::swap(&mut self.clip_params, &mut self.clip_rack_params[slot]);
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
        if slot == self.clip_slot as usize {
            let p = self.clip_params;
            if on {
                self.clip.launch(&p, quantise, -1);
                if !self.pattern_playing && p.enabled {
                    self.pattern_playing = true;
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

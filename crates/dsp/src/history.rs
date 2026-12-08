//! Synth parameter history: undo / redo snapshots, the A-H compare slots and parameter locks.

use crate::modulation::{NUM_LFOS, NUM_MOD_SLOTS};
use crate::param_meta::param_table;
use crate::BassSynthEngine;
use std::collections::VecDeque;
use std::sync::OnceLock;

pub const MAX_UNDO: usize = 50;
pub const SLOT_COUNT: usize = 8;
const GRAPH_COUNT: usize = NUM_LFOS + 2 * NUM_MOD_SLOTS;
const SCRATCH: usize = 512;
const BLOB_MAGIC: f32 = 18515.0;

pub fn is_live_param(id: u32) -> bool {
    crate::live_state::is_live_state(id)
}

/// Every param id, ascending: the order a snapshot stores and restores values in.
pub fn param_ids() -> &'static [u32] {
    static IDS: OnceLock<Vec<u32>> = OnceLock::new();
    IDS.get_or_init(|| param_table().iter().map(|m| m.id).collect())
}

/// All param values, plus (unless values only) the LFO graph blobs followed by the slot curve blobs.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    params: Vec<f32>,
    graphs: Option<Vec<Vec<f32>>>,
}

impl Snapshot {
    pub fn capture(engine: &BassSynthEngine, with_graphs: bool) -> Self {
        let params = param_ids().iter().map(|&id| engine.get_param(id)).collect();
        let graphs = with_graphs.then(|| {
            let mut buf = [0.0_f32; SCRATCH];
            (0..GRAPH_COUNT)
                .map(|k| {
                    let n = match k.checked_sub(NUM_LFOS) {
                        None => engine.lfo_graph_blob(k, &mut buf),
                        Some(c) => engine.mod_curve_blob(c >> 1, c & 1 == 1, &mut buf),
                    };
                    buf[..n].to_vec()
                })
                .collect()
        });
        Self { params, graphs }
    }

    pub fn apply(&self, engine: &mut BassSynthEngine, locks: &[u32]) {
        for (&id, &v) in param_ids().iter().zip(&self.params) {
            if v.is_finite() && !is_live_param(id) && !locks.contains(&id) {
                engine.set_param(id, v);
            }
        }
        let Some(graphs) = &self.graphs else { return };
        for (k, blob) in graphs.iter().enumerate() {
            match k.checked_sub(NUM_LFOS) {
                None => engine.set_lfo_graph_blob(k, blob),
                Some(c) => engine.set_mod_curve_blob(c >> 1, c & 1 == 1, blob),
            };
        }
    }

    fn write(&self, out: &mut Vec<f32>) {
        out.push(self.graphs.is_some() as u8 as f32);
        out.extend_from_slice(&self.params);
        for g in self.graphs.iter().flatten() {
            out.push(g.len() as f32);
            out.extend_from_slice(g);
        }
    }

    fn read(src: &mut &[f32]) -> Option<Self> {
        let with_graphs = take(src, 1)?[0] >= 0.5;
        let params = take(src, param_ids().len())?.to_vec();
        let graphs = if with_graphs {
            let mut g = Vec::with_capacity(GRAPH_COUNT);
            for _ in 0..GRAPH_COUNT {
                let n = count(src, SCRATCH)?;
                g.push(take(src, n)?.to_vec());
            }
            Some(g)
        } else {
            None
        };
        Some(Self { params, graphs })
    }
}

fn take<'a>(src: &mut &'a [f32], n: usize) -> Option<&'a [f32]> {
    if src.len() < n {
        return None;
    }
    let (head, rest) = src.split_at(n);
    *src = rest;
    Some(head)
}

fn count(src: &mut &[f32], max: usize) -> Option<usize> {
    let v = take(src, 1)?[0];
    (v >= 0.0 && v <= max as f32 && v.fract() == 0.0).then_some(v as usize)
}

#[derive(Clone, Debug, PartialEq)]
pub struct ParamHistory {
    undo: VecDeque<Snapshot>,
    redo: Vec<Snapshot>,
    mark: Option<Snapshot>,
    slots: [Option<Snapshot>; SLOT_COUNT],
    active: usize,
    ab_last: usize,
    locks: Vec<u32>,
    held: Vec<(u32, f32)>,
    /// The param the last stepped edit (wheel, arrow key) went to: more steps on it join that undo step.
    touched: Option<u32>,
}

impl Default for ParamHistory {
    fn default() -> Self {
        Self {
            undo: VecDeque::new(),
            redo: Vec::new(),
            mark: None,
            slots: Default::default(),
            active: 0,
            ab_last: 1,
            locks: Vec::new(),
            held: Vec::new(),
            touched: None,
        }
    }
}

impl ParamHistory {
    fn push_snapshot(&mut self, s: Snapshot) {
        self.touched = None;
        self.undo.push_back(s);
        if self.undo.len() > MAX_UNDO {
            self.undo.pop_front();
        }
        self.redo.clear();
    }

    /// Records the engine as it is now as one undo step; a new step forgets the redo steps.
    pub fn push(&mut self, engine: &BassSynthEngine) {
        self.push_snapshot(Snapshot::capture(engine, true));
    }

    /// Remembers the engine before an edit that may turn out to change nothing.
    pub fn mark(&mut self, engine: &BassSynthEngine) {
        self.mark = Some(Snapshot::capture(engine, true));
    }

    /// Turns the marked state into an undo step.
    pub fn push_mark(&mut self) -> bool {
        match self.mark.take() {
            Some(s) => {
                self.push_snapshot(s);
                true
            }
            None => false,
        }
    }

    pub fn undo(&mut self, engine: &mut BassSynthEngine) -> bool {
        self.touched = None;
        let Some(prev) = self.undo.pop_back() else { return false };
        self.redo.push(Snapshot::capture(engine, true));
        prev.apply(engine, &self.locks);
        true
    }

    pub fn redo(&mut self, engine: &mut BassSynthEngine) -> bool {
        self.touched = None;
        let Some(next) = self.redo.pop() else { return false };
        self.undo.push_back(Snapshot::capture(engine, true));
        next.apply(engine, &self.locks);
        true
    }

    /// (undo steps, redo steps).
    pub fn depth(&self) -> (usize, usize) {
        (self.undo.len(), self.redo.len())
    }

    /// Slots A and B start as the engine's param values (no LFO graphs or slot curves).
    pub fn init_slots(&mut self, engine: &BassSynthEngine) {
        let s = Snapshot::capture(engine, false);
        self.slots[0] = Some(s.clone());
        self.slots[1] = Some(s);
    }

    fn slot_index(slot: i32) -> usize {
        slot.clamp(0, SLOT_COUNT as i32 - 1) as usize
    }

    pub fn store_slot(&mut self, engine: &BassSynthEngine, slot: i32) {
        let i = Self::slot_index(slot);
        self.slots[i] = Some(Snapshot::capture(engine, true));
        self.active = i;
    }

    /// Keeps the current state in the active slot and switches to `slot`. A filled slot is loaded as one undo
    /// step (true); an empty one takes the current state.
    pub fn recall_slot(&mut self, engine: &mut BassSynthEngine, slot: i32) -> bool {
        let i = Self::slot_index(slot);
        if self.active != i {
            self.ab_last = self.active;
        }
        self.slots[self.active] = Some(Snapshot::capture(engine, true));
        self.active = i;
        match self.slots[i].clone() {
            Some(s) => {
                self.push(engine);
                s.apply(engine, &self.locks);
                true
            }
            None => {
                self.slots[i] = Some(Snapshot::capture(engine, true));
                false
            }
        }
    }

    pub fn active_slot(&self) -> usize {
        self.active
    }

    /// A/B compare: from slot A to the slot last left for it (B at first), from any other slot back to A.
    pub fn toggle_ab(&mut self, engine: &mut BassSynthEngine) -> bool {
        let target = match (self.active, self.ab_last) {
            (0, 0) => 1,
            (0, last) => last,
            _ => 0,
        };
        self.recall_slot(engine, target as i32)
    }

    pub fn is_locked(&self, id: u32) -> bool {
        self.locks.contains(&id)
    }

    /// Returns the new lock state.
    pub fn toggle_lock(&mut self, id: u32) -> bool {
        match self.locks.iter().position(|&l| l == id) {
            Some(i) => {
                self.locks.remove(i);
                false
            }
            None => {
                self.locks.push(id);
                true
            }
        }
    }

    /// Locks an id read from a patch file; anything but a whole, non-negative number is dropped.
    pub fn add_lock(&mut self, id: f64) -> bool {
        if !(id >= 0.0 && id <= u32::MAX as f64 && id.fract() == 0.0) {
            return false;
        }
        if !self.is_locked(id as u32) {
            self.locks.push(id as u32);
        }
        true
    }

    pub fn clear_locks(&mut self) {
        self.locks.clear();
    }

    /// Locked ids, oldest lock first.
    pub fn locks(&self) -> &[u32] {
        &self.locks
    }

    /// Remembers the locked values before a preset, patch or EQ action replaces the sound.
    pub fn hold_locks(&mut self, engine: &BassSynthEngine) {
        self.held = self.locks.iter().map(|&id| (id, engine.get_param(id))).collect();
    }

    /// Puts the held values back; returns how many.
    pub fn reapply_locks(&mut self, engine: &mut BassSynthEngine) -> usize {
        for &(id, v) in &self.held {
            engine.set_param(id, v);
        }
        std::mem::take(&mut self.held).len()
    }

    /// Everything but the transient mark and held values, for a move to another engine instance.
    pub fn save_blob(&self) -> Vec<f32> {
        let mut out = vec![
            BLOB_MAGIC,
            param_ids().len() as f32,
            self.active as f32,
            self.ab_last as f32,
            self.locks.len() as f32,
        ];
        out.extend(self.locks.iter().map(|&id| id as f32));
        out.push(self.undo.len() as f32);
        self.undo.iter().for_each(|s| s.write(&mut out));
        out.push(self.redo.len() as f32);
        self.redo.iter().for_each(|s| s.write(&mut out));
        for slot in &self.slots {
            out.push(slot.is_some() as u8 as f32);
            if let Some(s) = slot {
                s.write(&mut out);
            }
        }
        out
    }

    /// Replaces the history with a saved one; a blob from another param layout is refused and changes nothing.
    pub fn load_blob(&mut self, mut src: &[f32]) -> bool {
        match Self::read(&mut src) {
            Some(h) if src.is_empty() => {
                *self = h;
                true
            }
            _ => false,
        }
    }

    fn read(src: &mut &[f32]) -> Option<Self> {
        let head = take(src, 2)?;
        if head[0] != BLOB_MAGIC || head[1] != param_ids().len() as f32 {
            return None;
        }
        let mut h = Self {
            active: count(src, SLOT_COUNT - 1)?,
            ab_last: count(src, SLOT_COUNT - 1)?,
            ..Self::default()
        };
        let most = src.len();
        let locks = count(src, most)?;
        h.locks = take(src, locks)?.iter().map(|&v| v as u32).collect();
        for _ in 0..count(src, MAX_UNDO)? {
            h.undo.push_back(Snapshot::read(src)?);
        }
        for _ in 0..count(src, MAX_UNDO)? {
            h.redo.push(Snapshot::read(src)?);
        }
        for slot in &mut h.slots {
            if count(src, 1)? == 1 {
                *slot = Some(Snapshot::read(src)?);
            }
        }
        Some(h)
    }
}

impl ParamHistory {
    /// A stepped edit of `id` (mouse wheel, arrow key) is about to change the engine: the first step on a param
    /// records an undo step, further steps on the same param join it until another edit or history action.
    pub fn touch(&mut self, engine: &BassSynthEngine, id: u32) -> bool {
        if self.touched == Some(id) {
            return false;
        }
        self.push(engine);
        self.touched = Some(id);
        true
    }

    /// Whether every param of oscillator `o` is locked ("Unlock Module" is offered).
    pub fn osc_locked(&self, o: usize) -> bool {
        let ids = crate::matrix::osc_param_ids(o);
        !ids.is_empty() && ids.iter().all(|id| self.is_locked(*id))
    }

    /// Lock Module: locks every param of oscillator `o`, or unlocks them all when the module is locked. Single
    /// params can be unlocked afterwards. Returns whether the module is locked now.
    pub fn osc_lock_toggle(&mut self, o: usize) -> bool {
        let ids = crate::matrix::osc_param_ids(o);
        if self.osc_locked(o) {
            self.locks.retain(|id| !ids.contains(id));
            return false;
        }
        for id in ids {
            if !self.is_locked(id) {
                self.locks.push(id);
            }
        }
        true
    }

    /// Init Preset: one undo step, then the engine's init patch with every lock removed.
    pub fn init_patch(&mut self, engine: &mut BassSynthEngine) {
        self.push(engine);
        self.clear_locks();
        self.held.clear();
        engine.init_patch();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GAIN: u32 = 0;
    const GLIDE: u32 = 3;

    fn engine() -> BassSynthEngine {
        BassSynthEngine::new(48_000.0)
    }

    fn lfo_blob(e: &BassSynthEngine, l: usize) -> Vec<f32> {
        let mut buf = [0.0; SCRATCH];
        let n = e.lfo_graph_blob(l, &mut buf);
        buf[..n].to_vec()
    }

    fn curve_blob(e: &BassSynthEngine, slot: usize, aux: bool) -> Vec<f32> {
        let mut buf = [0.0; SCRATCH];
        let n = e.mod_curve_blob(slot, aux, &mut buf);
        buf[..n].to_vec()
    }

    const STEPPED: [f32; 16] = [
        1.0, 4.0, 4.0, 4.0, 0.0, 0.0, 0.0, 0.25, 1.0, 0.0, 0.75, 0.25, 0.0, 1.0, 0.0, 0.0,
    ];
    const BENT: [f32; 16] = [
        1.0, 20.0, 30.0, 0.0, 0.0, 0.0, 3.0, 0.0, 0.0, 0.0, 0.5, 0.9, 0.0, 1.0, 1.0, 0.0,
    ];

    #[test]
    fn undo_and_redo_step_through_param_edits() {
        let mut e = engine();
        let mut h = ParamHistory::default();
        e.set_param(GAIN, 0.2);
        h.push(&e);
        e.set_param(GAIN, 0.4);
        h.push(&e);
        e.set_param(GAIN, 0.6);
        assert_eq!(h.depth(), (2, 0));
        assert!(h.undo(&mut e));
        assert_eq!(e.get_param(GAIN), 0.4);
        assert!(h.undo(&mut e));
        assert_eq!(e.get_param(GAIN), 0.2);
        assert_eq!(h.depth(), (0, 2));
        assert!(!h.undo(&mut e));
        assert!(h.redo(&mut e));
        assert_eq!(e.get_param(GAIN), 0.4);
        assert!(h.redo(&mut e));
        assert_eq!(e.get_param(GAIN), 0.6);
        assert_eq!(h.depth(), (2, 0));
        assert!(!h.redo(&mut e));
    }

    #[test]
    fn history_keeps_the_newest_fifty_steps() {
        let mut e = engine();
        let mut h = ParamHistory::default();
        for k in 0..MAX_UNDO + 5 {
            e.set_param(GLIDE, k as f32);
            h.push(&e);
        }
        e.set_param(GLIDE, 999.0);
        assert_eq!(h.depth(), (MAX_UNDO, 0));
        for _ in 0..MAX_UNDO {
            assert!(h.undo(&mut e));
        }
        assert_eq!(e.get_param(GLIDE), 5.0);
        assert!(!h.undo(&mut e));
        assert_eq!(h.depth(), (0, MAX_UNDO));
    }

    #[test]
    fn a_new_edit_clears_redo() {
        let mut e = engine();
        let mut h = ParamHistory::default();
        h.push(&e);
        e.set_param(GAIN, 0.3);
        h.push(&e);
        e.set_param(GAIN, 0.5);
        assert!(h.undo(&mut e));
        assert_eq!(h.depth(), (1, 1));
        h.push(&e);
        assert_eq!(h.depth(), (2, 0));
        assert!(!h.redo(&mut e));
        assert_eq!(e.get_param(GAIN), 0.3);
    }

    #[test]
    fn undo_restores_lfo_graphs_and_slot_curves() {
        let mut e = engine();
        let mut h = ParamHistory::default();
        let (lfo0, src0, aux0) = (lfo_blob(&e, 2), curve_blob(&e, 5, false), curve_blob(&e, 5, true));
        h.push(&e);
        assert!(e.set_lfo_graph_blob(2, &STEPPED));
        assert!(e.set_mod_curve_blob(5, false, &BENT));
        assert!(e.set_mod_curve_blob(5, true, &BENT));
        let (lfo1, src1) = (lfo_blob(&e, 2), curve_blob(&e, 5, false));
        assert_ne!(lfo1, lfo0);
        assert_ne!(src1, src0);
        assert!(h.undo(&mut e));
        assert_eq!(lfo_blob(&e, 2), lfo0);
        assert_eq!(curve_blob(&e, 5, false), src0);
        assert_eq!(curve_blob(&e, 5, true), aux0);
        assert_eq!(e.get_param(1782), 0.0);
        assert!(h.redo(&mut e));
        assert_eq!(lfo_blob(&e, 2), lfo1);
        assert_eq!(curve_blob(&e, 5, false), src1);
        assert_eq!(e.get_param(1782), 1.0);
    }

    #[test]
    fn locked_params_survive_a_preset_change_and_undo() {
        let mut e = engine();
        let mut h = ParamHistory::default();
        e.set_param(GAIN, 0.37);
        e.set_param(GLIDE, 123.0);
        assert!(h.toggle_lock(GAIN));
        h.push(&e);
        h.hold_locks(&e);
        e.apply_preset(7);
        assert_eq!(h.reapply_locks(&mut e), 1);
        assert_eq!(e.get_param(GAIN), 0.37);
        assert_eq!(h.reapply_locks(&mut e), 0);

        e.set_param(GAIN, 0.9);
        e.set_param(GLIDE, 55.0);
        assert!(h.undo(&mut e));
        assert_eq!(e.get_param(GAIN), 0.9);
        assert_eq!(e.get_param(GLIDE), 123.0);
        assert!(!h.toggle_lock(GAIN));
        e.set_param(GAIN, 0.5);
        assert!(h.redo(&mut e));
        assert_eq!(e.get_param(GAIN), 0.9);
        assert_eq!(e.get_param(GLIDE), 55.0);
    }

    #[test]
    fn locks_list_in_the_order_they_were_set() {
        let mut h = ParamHistory::default();
        assert!(h.toggle_lock(140));
        assert!(h.toggle_lock(3));
        assert!(h.toggle_lock(500));
        assert!(!h.toggle_lock(3));
        assert_eq!(h.locks(), [140, 500]);
        assert!(h.is_locked(500) && !h.is_locked(3));
        h.clear_locks();
        assert!(h.add_lock(3.0) && h.add_lock(3.0) && h.add_lock(140.0));
        assert!(!h.add_lock(f64::NAN) && !h.add_lock(-1.0) && !h.add_lock(2.5));
        assert_eq!(h.locks(), [3, 140]);
    }

    #[test]
    fn snapshots_leave_transport_pitch_wheel_and_hold_alone() {
        let mut e = engine();
        let mut h = ParamHistory::default();
        h.push(&e);
        e.set_param(8, 1.0);
        e.set_param(1512, 0.5);
        e.set_param(1513, 1.0);
        e.set_param(GAIN, 0.1);
        assert!(h.undo(&mut e));
        assert_eq!(e.get_param(8), 1.0);
        assert_eq!(e.get_param(1512), 0.5);
        assert_eq!(e.get_param(1513), 1.0);
        assert_ne!(e.get_param(GAIN), 0.1);
        assert!(is_live_param(8) && !is_live_param(GAIN));
    }

    #[test]
    fn a_marked_state_becomes_a_step_only_when_pushed() {
        let mut e = engine();
        let mut h = ParamHistory::default();
        e.set_param(GAIN, 0.25);
        h.mark(&e);
        assert_eq!(h.depth(), (0, 0));
        e.set_param(GAIN, 0.75);
        assert!(h.push_mark());
        assert!(!h.push_mark());
        assert_eq!(h.depth(), (1, 0));
        assert!(h.undo(&mut e));
        assert_eq!(e.get_param(GAIN), 0.25);
    }

    #[test]
    fn slots_store_and_recall_as_undo_steps() {
        let mut e = engine();
        let mut h = ParamHistory::default();
        h.init_slots(&e);
        e.set_param(GAIN, 0.2);
        h.store_slot(&e, 2);
        assert_eq!(h.active_slot(), 2);
        assert_eq!(h.depth(), (0, 0));
        e.set_param(GAIN, 0.8);

        assert!(!h.recall_slot(&mut e, 5));
        assert_eq!((h.active_slot(), h.depth()), (5, (0, 0)));
        assert_eq!(e.get_param(GAIN), 0.8);

        e.set_param(GAIN, 0.6);
        assert!(h.recall_slot(&mut e, 2));
        assert_eq!(e.get_param(GAIN), 0.8);
        assert_eq!(h.depth(), (1, 0));
        assert!(h.recall_slot(&mut e, 5));
        assert_eq!(e.get_param(GAIN), 0.6);
        assert!(h.undo(&mut e));
        assert_eq!(e.get_param(GAIN), 0.8);

        assert!(!h.recall_slot(&mut e, 99));
        assert_eq!(h.active_slot(), SLOT_COUNT - 1);
        h.store_slot(&e, -4);
        assert_eq!(h.active_slot(), 0);
    }

    #[test]
    fn recalling_the_active_slot_is_still_an_undo_step() {
        let mut e = engine();
        let mut h = ParamHistory::default();
        h.init_slots(&e);
        e.set_param(GAIN, 0.45);
        assert!(h.recall_slot(&mut e, 0));
        assert_eq!(e.get_param(GAIN), 0.45);
        assert_eq!(h.depth(), (1, 0));
    }

    #[test]
    fn ab_compare_switches_between_a_and_the_slot_last_left() {
        let mut e = engine();
        let mut h = ParamHistory::default();
        let init = e.get_param(GAIN);
        h.init_slots(&e);
        e.set_param(GAIN, 0.2);
        assert!(h.toggle_ab(&mut e));
        assert_eq!(h.active_slot(), 1);
        assert_eq!(e.get_param(GAIN), init);
        e.set_param(GAIN, 0.7);
        assert!(h.toggle_ab(&mut e));
        assert_eq!(h.active_slot(), 0);
        assert_eq!(e.get_param(GAIN), 0.2);
        assert!(h.toggle_ab(&mut e));
        assert_eq!(e.get_param(GAIN), 0.7);

        assert!(!h.recall_slot(&mut e, 3));
        assert!(h.toggle_ab(&mut e));
        assert_eq!(h.active_slot(), 0);
        assert!(h.toggle_ab(&mut e));
        assert_eq!(h.active_slot(), 3);
        assert_eq!(h.depth().0, 5);
    }

    #[test]
    fn the_first_compare_keeps_lfo_graphs_and_later_ones_swap_them() {
        let mut e = engine();
        let mut h = ParamHistory::default();
        let plain = lfo_blob(&e, 0);
        h.init_slots(&e);
        assert!(e.set_lfo_graph_blob(0, &STEPPED));
        let drawn = lfo_blob(&e, 0);
        assert!(h.toggle_ab(&mut e));
        assert_eq!(e.get_param(1780), 0.0);
        e.set_param(1780, 1.0);
        assert_eq!(lfo_blob(&e, 0), drawn);
        assert!(e.set_lfo_graph_blob(0, &plain));
        assert!(h.toggle_ab(&mut e));
        assert_eq!(lfo_blob(&e, 0), drawn);
        assert!(h.toggle_ab(&mut e));
        assert_eq!(lfo_blob(&e, 0), plain);
    }

    #[test]
    fn a_saved_history_loads_into_a_fresh_engine() {
        let mut e = engine();
        let mut h = ParamHistory::default();
        h.init_slots(&e);
        e.set_param(GAIN, 0.2);
        h.push(&e);
        assert!(e.set_lfo_graph_blob(1, &STEPPED));
        e.set_param(GAIN, 0.4);
        h.push(&e);
        e.set_param(GAIN, 0.6);
        h.store_slot(&e, 4);
        assert!(h.undo(&mut e));
        h.toggle_lock(GLIDE);
        h.toggle_lock(140);

        let blob = h.save_blob();
        let mut copy = ParamHistory::default();
        assert!(copy.load_blob(&blob));
        assert_eq!(copy, h);
        assert_eq!(
            (copy.depth(), copy.active_slot(), copy.locks()),
            ((1, 1), 4, &[GLIDE, 140][..])
        );

        let mut fresh = engine();
        assert!(copy.undo(&mut fresh));
        assert_eq!(fresh.get_param(GAIN), 0.2);

        let before = copy.clone();
        assert!(!copy.load_blob(&blob[..blob.len() - 1]));
        assert!(!copy.load_blob(&[]));
        let mut other = blob.clone();
        other[1] += 1.0;
        assert!(!copy.load_blob(&other));
        assert_eq!(copy, before);
    }

    #[test]
    fn wheel_steps_on_one_param_coalesce_into_one_undo_step() {
        let mut e = engine();
        let mut h = ParamHistory::default();
        e.set_param(GLIDE, 10.0);
        for k in 1..=5 {
            h.touch(&e, GLIDE);
            e.set_param(GLIDE, 10.0 + k as f32);
        }
        assert_eq!(h.depth(), (1, 0));
        h.touch(&e, GAIN);
        e.set_param(GAIN, 0.3);
        assert_eq!(h.depth(), (2, 0), "a step on another param is a new undo step");
        h.touch(&e, GLIDE);
        e.set_param(GLIDE, 50.0);
        assert_eq!(h.depth(), (3, 0));
        assert!(h.undo(&mut e));
        assert_eq!(e.get_param(GLIDE), 15.0);
        assert!(h.undo(&mut e));
        assert!(h.undo(&mut e));
        assert_eq!(e.get_param(GLIDE), 10.0, "undo goes back past the wheel steps");
        h.push(&e);
        assert!(
            h.touch(&e, GLIDE),
            "after another history action the next step is its own"
        );
    }

    #[test]
    fn lock_module_covers_every_osc_param_id() {
        let mut h = ParamHistory::default();
        assert!(h.osc_lock_toggle(1));
        let ids = crate::matrix::osc_param_ids(1);
        for id in [
            1811,
            1814,
            2521,
            2527,
            3701,
            crate::osc_opts::opt_id(1, 0),
            crate::osc_opts::opt_id(1, 10),
        ] {
            assert!(ids.contains(&id), "{id} belongs to OSC B");
        }
        assert!(ids.iter().all(|&id| h.is_locked(id)));
        assert!(!h.is_locked(100) && !h.is_locked(140));
        assert!(h.osc_locked(1));
        h.toggle_lock(126);
        assert!(!h.osc_locked(1), "a single control unlocked after locking the module");
        assert!(h.osc_lock_toggle(1));
        assert!(!h.osc_lock_toggle(1));
        assert!(h.locks().is_empty());
    }

    #[test]
    fn locked_module_survives_a_preset_but_not_init_preset() {
        let mut e = engine();
        let mut h = ParamHistory::default();
        e.set_param(103, 2.0);
        h.osc_lock_toggle(0);
        h.hold_locks(&e);
        e.apply_preset(1);
        h.reapply_locks(&mut e);
        assert_eq!(e.get_param(103), 2.0);
        h.init_patch(&mut e);
        assert!(h.locks().is_empty(), "Init Preset removes every lock");
        assert_eq!(e.get_param(103), 0.0);
        assert!(h.undo(&mut e));
        assert_eq!(e.get_param(103), 2.0);
    }

    #[test]
    fn locked_param_still_accepts_manual_reset() {
        let mut e = engine();
        let mut h = ParamHistory::default();
        h.toggle_lock(GLIDE);
        e.set_param(GLIDE, 40.0);
        e.set_param(GLIDE, crate::param_meta::meta(GLIDE).unwrap().default);
        assert_eq!(e.get_param(GLIDE), 0.0);
        assert!(h.is_locked(GLIDE));
    }
}

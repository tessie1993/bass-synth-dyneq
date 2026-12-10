//! The parameter values the engine holds: the one store the audio path reads. It lives only in the engine (the
//! audio worklet's instance); the page holds no copy. Component laws (`knob`, ...) turn input into a value and
//! write it here through `BassSynthEngine::set_param`.
//!
//! Inputs (param changes and notes) wait in `InputQueue` for the sample they apply at.
//!
//! Params move here one group at a time; `HELD` lists the ones stored here so far, the rest are still engine fields.

use crate::midi_map::MidiAction;
use crate::param_meta::meta;
use std::collections::VecDeque;

pub const MOD_WHEEL: u32 = 1800;
pub const AFTERTOUCH: u32 = 1801;

/// Params stored here, in storage order.
pub const HELD: [u32; 2] = [MOD_WHEEL, AFTERTOUCH];

#[derive(Clone, Debug, PartialEq)]
pub struct Params {
    values: [f32; HELD.len()],
}

impl Default for Params {
    fn default() -> Self {
        Self::new()
    }
}

impl Params {
    /// Every held param at its default.
    pub fn new() -> Self {
        Params {
            values: HELD.map(|id| meta(id).map_or(0.0, |m| m.default)),
        }
    }

    fn slot(id: u32) -> Option<usize> {
        HELD.iter().position(|&h| h == id)
    }

    pub fn holds(id: u32) -> bool {
        Self::slot(id).is_some()
    }

    pub fn get(&self, id: u32) -> Option<f32> {
        Self::slot(id).map(|s| self.values[s])
    }

    /// Stores `v` clamped to the param's range; false (nothing stored) for a param not held here or a value
    /// that is not finite.
    pub fn set(&mut self, id: u32, v: f32) -> bool {
        let (Some(s), Some(m)) = (Self::slot(id), meta(id)) else {
            return false;
        };
        if !v.is_finite() {
            return false;
        }
        self.values[s] = v.clamp(m.min, m.max);
        true
    }

    pub fn mod_wheel(&self) -> f32 {
        self.values[0]
    }

    pub fn aftertouch(&self) -> f32 {
        self.values[1]
    }
}

/// An input applied at a sample: a param change or a note (the actions a MIDI message plays).
pub type Input = MidiAction;

/// Samples between an input's time and the sample it is applied at: one block, so that the jitter of message
/// delivery becomes a constant latency.
pub const SCHEDULE_DELAY: u64 = 128;

/// The sample an input at page time `event_ms` (ms on the page's performance clock) is applied at, given an
/// output timestamp pair from the page (`ts_context_s` audio-context seconds at `ts_perf_ms`). None when a time is
/// not finite.
pub fn event_frame(event_ms: f64, ts_context_s: f64, ts_perf_ms: f64, sample_rate: f32) -> Option<u64> {
    let t = ts_context_s + (event_ms - ts_perf_ms) / 1000.0;
    if !t.is_finite() || !sample_rate.is_finite() {
        return None;
    }
    Some((t * sample_rate as f64).round().max(0.0) as u64 + SCHEDULE_DELAY)
}

/// Inputs waiting for their sample, in arrival order. An input timed before one already queued is moved up to it,
/// so inputs apply in the order they were made; one timed before the block being rendered applies at its sample 0.
#[derive(Clone, Debug, Default)]
pub struct InputQueue {
    items: VecDeque<(u64, Input)>,
}

impl InputQueue {
    pub fn with_capacity(n: usize) -> Self {
        InputQueue {
            items: VecDeque::with_capacity(n),
        }
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Queues `input` for sample `at`.
    pub fn push(&mut self, at: u64, input: Input) {
        let at = self.items.back().map_or(at, |&(last, _)| at.max(last));
        self.items.push_back((at, input));
    }

    /// The next input due in the block of `n` samples from sample `start`, with its offset in the block (0 for one
    /// that is late); None when the next one is due after the block.
    pub fn pop_due(&mut self, start: u64, n: usize) -> Option<(usize, Input)> {
        let &(at, _) = self.items.front()?;
        if at >= start + n as u64 {
            return None;
        }
        let (_, input) = self.items.pop_front()?;
        Some((at.saturating_sub(start) as usize, input))
    }

    /// Every queued input, in order, whatever its time (when no block will render them, e.g. the audio is off).
    pub fn pop_any(&mut self) -> Option<Input> {
        self.items.pop_front().map(|(_, i)| i)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(id: u32, value: f32) -> Input {
        Input::Param { id, value }
    }

    #[test]
    fn inputs_come_due_at_their_offset_in_the_block() {
        let mut q = InputQueue::with_capacity(8);
        q.push(1000 + 37, set(1, 0.5));
        q.push(1000 + 90, set(2, 0.5));
        q.push(1000 + 200, set(3, 0.5));
        assert_eq!(q.pop_due(1000, 128), Some((37, set(1, 0.5))));
        assert_eq!(q.pop_due(1000, 128), Some((90, set(2, 0.5))));
        assert_eq!(q.pop_due(1000, 128), None, "due in a later block");
        assert_eq!(q.pop_due(1128, 128), Some((72, set(3, 0.5))));
        assert!(q.is_empty());
    }

    #[test]
    fn late_and_out_of_order_inputs_clamp() {
        let mut q = InputQueue::with_capacity(8);
        q.push(10, set(1, 0.1));
        assert_eq!(
            q.pop_due(1000, 128),
            Some((0, set(1, 0.1))),
            "late: sample 0 of the current block"
        );
        q.push(1100, set(2, 0.2));
        q.push(1050, set(2, 0.3));
        assert_eq!(q.len(), 2);
        assert_eq!(q.pop_due(1000, 128), Some((100, set(2, 0.2))));
        assert_eq!(
            q.pop_due(1000, 128),
            Some((100, set(2, 0.3))),
            "after the input made before it"
        );
        q.push(5, set(4, 0.4));
        assert_eq!(q.pop_any(), Some(set(4, 0.4)));
        assert_eq!(q.pop_any(), None);
    }

    #[test]
    fn page_times_become_samples_one_block_later() {
        assert_eq!(
            event_frame(1000.0, 2.0, 1000.0, 48_000.0),
            Some(96_000 + SCHEDULE_DELAY)
        );
        assert_eq!(
            event_frame(1010.0, 2.0, 1000.0, 48_000.0),
            Some(96_480 + SCHEDULE_DELAY)
        );
        assert_eq!(
            event_frame(0.0, 0.0, 1000.0, 48_000.0),
            Some(SCHEDULE_DELAY),
            "before the context: its start"
        );
        assert_eq!(event_frame(f64::NAN, 2.0, 1000.0, 48_000.0), None);
    }

    #[test]
    fn the_store_starts_at_the_defaults_and_clamps() {
        let mut p = Params::new();
        for id in HELD {
            assert_eq!(p.get(id), Some(meta(id).unwrap().default), "param {id}");
        }
        assert!(p.set(MOD_WHEEL, 0.25));
        assert_eq!(p.mod_wheel(), 0.25);
        assert!(p.set(MOD_WHEEL, 7.0));
        assert_eq!(p.get(MOD_WHEEL), Some(1.0));
        assert!(p.set(AFTERTOUCH, -1.0));
        assert_eq!(p.aftertouch(), 0.0);
        assert!(!p.set(MOD_WHEEL, f32::NAN));
        assert_eq!(p.mod_wheel(), 1.0);
    }

    #[test]
    fn params_not_held_are_refused() {
        let mut p = Params::new();
        assert!(!Params::holds(0));
        assert!(Params::holds(MOD_WHEEL));
        assert!(!p.set(0, 0.5));
        assert_eq!(p.get(0), None);
        assert_eq!(p, Params::new());
    }

    #[test]
    fn held_params_are_in_the_param_table() {
        for id in HELD {
            assert!(meta(id).is_some(), "param {id}");
        }
    }
}

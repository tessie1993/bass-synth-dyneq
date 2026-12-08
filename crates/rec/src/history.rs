//! Undo / redo of the recorder document. A snapshot is the track list; tracks sit behind Rc, so a
//! step holds only the tracks its edit changed and shares the rest.

use std::rc::Rc;

use crate::model::Track;

pub const HISTORY_STEPS: usize = 50;

pub type Snapshot = Vec<Rc<Track>>;

/// Equal track lists; shared tracks compare by pointer.
pub fn same(a: &[Rc<Track>], b: &[Rc<Track>]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| Rc::ptr_eq(x, y) || **x == **y)
}

#[derive(Debug, Default)]
pub struct History {
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    mark: Option<Snapshot>,
    last_key: Option<u64>,
}

impl History {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn undo_depth(&self) -> usize {
        self.undo.len()
    }

    pub fn redo_depth(&self) -> usize {
        self.redo.len()
    }

    /// The state the next undo returns to.
    pub fn last(&self) -> Option<&[Rc<Track>]> {
        self.undo.last().map(|s| s.as_slice())
    }

    /// Gesture start: remember the document as it is.
    pub fn mark(&mut self, current: &[Rc<Track>]) {
        self.mark = Some(current.to_vec());
    }

    pub fn is_marked(&self) -> bool {
        self.mark.is_some()
    }

    /// Gesture end: one step if the document changed since the mark.
    pub fn push(&mut self, current: &[Rc<Track>]) -> bool {
        match self.mark.take() {
            Some(m) if !same(&m, current) => {
                self.record(m);
                true
            }
            _ => false,
        }
    }

    /// Drops an open gesture and returns the state it started from.
    pub fn cancel(&mut self) -> Option<Snapshot> {
        self.mark.take()
    }

    /// One step whose previous state is `before`.
    pub fn record(&mut self, before: Snapshot) {
        self.last_key = None;
        self.push_undo(before);
        self.redo.clear();
    }

    /// Like `record`, but a run of changes with the same key (a gain typed or nudged again and
    /// again) stays one step until anything else is recorded.
    pub fn record_coalesced(&mut self, before: Snapshot, key: u64) {
        if self.last_key == Some(key) && self.redo.is_empty() && !self.undo.is_empty() {
            return;
        }
        self.push_undo(before);
        self.redo.clear();
        self.last_key = Some(key);
    }

    fn push_undo(&mut self, s: Snapshot) {
        if self.undo.len() >= HISTORY_STEPS {
            self.undo.remove(0);
        }
        self.undo.push(s);
    }

    /// Returns the previous state; `current` becomes redoable.
    pub fn undo(&mut self, current: Snapshot) -> Option<Snapshot> {
        let prev = self.undo.pop()?;
        self.redo.push(current);
        self.last_key = None;
        Some(prev)
    }

    pub fn redo(&mut self, current: Snapshot) -> Option<Snapshot> {
        let next = self.redo.pop()?;
        self.push_undo(current);
        self.last_key = None;
        Some(next)
    }

    /// Forgets every step; audio only the history held is released with it.
    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.mark = None;
        self.last_key = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(names: &[&str]) -> Snapshot {
        names
            .iter()
            .enumerate()
            .map(|(i, n)| Rc::new(Track::new(i as u32 + 1, n.to_string())))
            .collect()
    }

    fn renamed(s: &[Rc<Track>], i: usize, name: &str) -> Snapshot {
        let mut out = s.to_vec();
        Rc::make_mut(&mut out[i]).name = name.to_string();
        out
    }

    #[test]
    fn undo_and_redo_walk_the_steps_and_a_new_step_drops_redo() {
        let mut h = History::new();
        let a = doc(&["a", "b"]);
        let b = renamed(&a, 0, "x");
        h.record(a.clone());
        let c = renamed(&b, 1, "y");
        h.record(b.clone());
        let back = h.undo(c.clone()).unwrap();
        assert!(same(&back, &b));
        let back = h.undo(back).unwrap();
        assert!(same(&back, &a));
        assert!(h.undo(back.clone()).is_none());
        let fwd = h.redo(back).unwrap();
        assert!(same(&fwd, &b));
        assert_eq!(h.redo_depth(), 1);
        h.record(fwd);
        assert_eq!(h.redo_depth(), 0);
    }

    #[test]
    fn history_keeps_fifty_steps() {
        let mut h = History::new();
        let mut d = doc(&["a"]);
        for i in 0..60 {
            let next = renamed(&d, 0, &i.to_string());
            h.record(std::mem::replace(&mut d, next));
        }
        assert_eq!(h.undo_depth(), HISTORY_STEPS);
        assert_eq!(h.last().unwrap()[0].name, "58");
    }

    #[test]
    fn a_gesture_is_one_step_only_when_it_changed_something() {
        let mut h = History::new();
        let a = doc(&["a", "b"]);
        h.mark(&a);
        assert!(!h.push(&a));
        h.mark(&a);
        let b = renamed(&a, 1, "z");
        let c = renamed(&b, 1, "zz");
        assert!(h.push(&c));
        assert_eq!(h.undo_depth(), 1);
        assert!(same(h.last().unwrap(), &a));
        assert!(Rc::ptr_eq(&h.last().unwrap()[0], &c[0]));
    }

    #[test]
    fn repeated_changes_of_one_key_coalesce() {
        let mut h = History::new();
        let a = doc(&["a"]);
        let b = renamed(&a, 0, "1");
        h.record_coalesced(a.clone(), 7);
        h.record_coalesced(b.clone(), 7);
        assert_eq!(h.undo_depth(), 1);
        h.record_coalesced(b.clone(), 8);
        assert_eq!(h.undo_depth(), 2);
        h.record(b);
        h.record_coalesced(a, 8);
        assert_eq!(h.undo_depth(), 4);
    }
}

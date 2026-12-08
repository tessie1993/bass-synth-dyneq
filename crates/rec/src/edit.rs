//! Editing commands on the document: selection, snap, clipboard, takes and imports, and the
//! "free unused audio" sweep. Every command builds the new track list aside, checks the
//! invariants and only then keeps it; a refused command leaves the document as it was.

use std::rc::Rc;

use crate::beat_frame;
use crate::history::{same, History};
use crate::model::{next_id, BlockState, Clip, LoopRegion, Project, Source, Track};

/// Normalise puts the peak of the clip's window here.
pub const NORMALISE_DB: f32 = -1.0;
pub const REPEAT_MAX: u32 = 256;

pub const FIELD_GAIN: u32 = 0;
pub const FIELD_PAN: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Snap {
    Off,
    Bar,
    Half,
    Quarter,
    Eighth,
    Sixteenth,
}

impl Snap {
    pub const ALL: [Snap; 6] = [
        Snap::Off,
        Snap::Bar,
        Snap::Half,
        Snap::Quarter,
        Snap::Eighth,
        Snap::Sixteenth,
    ];

    pub fn from_index(i: usize) -> Snap {
        Self::ALL.get(i).copied().unwrap_or(Snap::Off)
    }

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|&s| s == self).unwrap_or(0)
    }

    pub fn name(self) -> &'static str {
        match self {
            Snap::Off => "Snap off",
            Snap::Bar => "Bar",
            Snap::Half => "1/2",
            Snap::Quarter => "1/4",
            Snap::Eighth => "1/8",
            Snap::Sixteenth => "1/16",
        }
    }

    /// Grid step in beats (4/4); 0 when off.
    pub fn beats(self) -> f64 {
        match self {
            Snap::Off => 0.0,
            Snap::Bar => 4.0,
            Snap::Half => 2.0,
            Snap::Quarter => 1.0,
            Snap::Eighth => 0.5,
            Snap::Sixteenth => 0.25,
        }
    }

    /// The grid frame nearest `t`.
    pub fn frame(self, t: i64, bpm: f64, rate: f64) -> i64 {
        let step = self.beats();
        if step <= 0.0 || bpm <= 0.0 || rate <= 0.0 {
            return t;
        }
        let beat = t as f64 * bpm / (60.0 * rate);
        beat_frame((beat / step).round() * step, bpm, rate)
    }

    /// Grid step in frames (fractional), for nudging; 0 when off.
    pub fn step_frames(self, bpm: f64, rate: f64) -> f64 {
        if bpm <= 0.0 {
            return 0.0;
        }
        self.beats() * 60.0 / bpm * rate
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Selection {
    None,
    Clips(Vec<u32>),
    /// Time range [from, to) across the tracks whose bits are set.
    Range {
        from: i64,
        to: i64,
        tracks: u32,
    },
}

/// Clips with start relative to the copied region and track relative to its first track.
#[derive(Clone, Debug, Default)]
pub struct Clipboard {
    pub entries: Vec<(usize, Clip)>,
    pub span: i64,
}

impl Clipboard {
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// One recorded pass: source frames [off, off + len) placed at `start` on track `track`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pass {
    pub track: usize,
    pub start: i64,
    pub off: i64,
    pub len: i64,
}

pub fn mask_all(n: usize) -> u32 {
    if n >= 32 {
        u32::MAX
    } else {
        (1u32 << n) - 1
    }
}

fn has(mask: u32, i: usize) -> bool {
    i < 32 && mask & (1u32 << i) != 0
}

// Tracks whose clips differ, as playlist bits.
fn clip_mask(a: &[Rc<Track>], b: &[Rc<Track>]) -> u32 {
    let mut m = 0;
    for i in 0..a.len().max(b.len()).min(32) {
        let differ = match (a.get(i), b.get(i)) {
            (Some(x), Some(y)) => !Rc::ptr_eq(x, y) && (x.id != y.id || x.clips != y.clips),
            _ => true,
        };
        if differ {
            m |= 1u32 << i;
        }
    }
    m
}

// Keeps a clip inside the timeline, cutting what passes its end.
fn fit_timeline(c: &mut Clip, max: i64) -> bool {
    if c.start < 0 || c.start >= max || c.len <= 0 {
        return false;
    }
    if c.end() > max {
        *c = c.slice(c.start, max);
    }
    true
}

fn cover(srcs: &mut Vec<(Rc<Source>, Vec<bool>)>, c: &Clip) {
    let i = match srcs.iter().position(|(s, _)| Rc::ptr_eq(s, &c.source)) {
        Some(i) => i,
        None => {
            srcs.push((Rc::clone(&c.source), vec![false; c.source.block_count()]));
            srcs.len() - 1
        }
    };
    let (first, end) = c.blocks();
    let used = &mut srcs[i].1;
    let end = end.min(used.len());
    for u in used.iter_mut().take(end).skip(first) {
        *u = true;
    }
}

#[derive(Debug)]
pub struct Editor {
    pub project: Project,
    pub selection: Selection,
    pub clipboard: Clipboard,
    pub history: History,
    pub snap: Snap,
    /// Track that paste and record start from.
    pub focus: usize,
    dirty: u32,
}

impl Editor {
    pub fn new(rate: f64, bpm: f64) -> Self {
        Self {
            project: Project::new(rate, bpm),
            selection: Selection::None,
            clipboard: Clipboard::default(),
            history: History::new(),
            snap: Snap::Quarter,
            focus: 0,
            dirty: 0,
        }
    }

    pub fn snap_frame(&self, t: i64) -> i64 {
        self.snap.frame(t, self.project.bpm, self.project.rate)
    }

    /// Tracks whose playlist changed since the last call, as bits.
    pub fn take_dirty(&mut self) -> u32 {
        std::mem::take(&mut self.dirty)
    }

    /// Ids of sources released since the last call.
    pub fn take_freed(&mut self) -> Vec<u32> {
        self.project.take_freed()
    }

    pub fn undo_depth(&self) -> usize {
        self.history.undo_depth()
    }

    pub fn redo_depth(&self) -> usize {
        self.history.redo_depth()
    }

    // Keeps the result of an edit begun from `before`, or puts `before` back.
    fn finish(&mut self, before: Vec<Rc<Track>>, ok: bool) -> bool {
        if !ok || !self.project.check() {
            self.project.tracks = before;
            self.prune_selection();
            return false;
        }
        // Tracks cloned for an edit that changed nothing go back to the shared copy.
        for (t, b) in self.project.tracks.iter_mut().zip(before.iter()) {
            if !Rc::ptr_eq(t, b) && **t == **b {
                *t = Rc::clone(b);
            }
        }
        if same(&before, &self.project.tracks) {
            return false;
        }
        self.dirty |= clip_mask(&before, &self.project.tracks);
        if !self.history.is_marked() {
            self.history.record(before);
        }
        self.prune_selection();
        true
    }

    fn prune_selection(&mut self) {
        let n = self.project.tracks.len();
        let sel = std::mem::replace(&mut self.selection, Selection::None);
        let next = match sel {
            Selection::Clips(mut ids) => {
                let all = self.project.clip_ids();
                ids.retain(|id| all.binary_search(id).is_ok());
                if ids.is_empty() {
                    Selection::None
                } else {
                    Selection::Clips(ids)
                }
            }
            Selection::Range { from, to, tracks } => {
                let m = tracks & mask_all(n);
                if m == 0 || from >= to {
                    Selection::None
                } else {
                    Selection::Range { from, to, tracks: m }
                }
            }
            Selection::None => Selection::None,
        };
        self.selection = next;
        self.focus = self.focus.min(n.saturating_sub(1));
    }

    /// Selected clip ids that exist.
    pub fn selected_clips(&self) -> Vec<u32> {
        match &self.selection {
            Selection::Clips(ids) => ids
                .iter()
                .copied()
                .filter(|&id| self.project.find_clip(id).is_some())
                .collect(),
            _ => Vec::new(),
        }
    }

    /// Clips a command acts on: the selected clips, or every clip the range touches.
    pub fn touched(&self) -> Vec<u32> {
        match &self.selection {
            Selection::None => Vec::new(),
            Selection::Clips(_) => self.selected_clips(),
            Selection::Range { from, to, tracks } => {
                let mut out = Vec::new();
                for (ti, t) in self.project.tracks.iter().enumerate() {
                    if has(*tracks, ti) {
                        out.extend(
                            t.clips()
                                .iter()
                                .filter(|c| c.end() > *from && c.start < *to)
                                .map(|c| c.id),
                        );
                    }
                }
                out
            }
        }
    }

    /// Tracks a command acts on: the range's tracks, the tracks of selected clips, or all.
    pub fn selected_tracks(&self) -> u32 {
        let n = self.project.tracks.len();
        match &self.selection {
            Selection::None => mask_all(n),
            Selection::Range { tracks, .. } => *tracks & mask_all(n),
            Selection::Clips(ids) => ids
                .iter()
                .filter_map(|&id| self.project.find_clip(id))
                .fold(0, |m, (ti, _)| m | (1u32 << ti)),
        }
    }

    // ---- selection ----

    pub fn select_all(&mut self) -> bool {
        let ids = self.project.clip_ids();
        self.selection = if ids.is_empty() {
            Selection::None
        } else {
            Selection::Clips(ids)
        };
        true
    }

    pub fn select_none(&mut self) -> bool {
        let had = self.selection != Selection::None;
        self.selection = Selection::None;
        had
    }

    /// Selects clip `id`; with `add` it toggles the clip in the current set.
    pub fn select_clip(&mut self, id: u32, add: bool) -> bool {
        if self.project.find_clip(id).is_none() {
            return false;
        }
        let mut ids = match (&self.selection, add) {
            (Selection::Clips(v), true) => v.clone(),
            _ => Vec::new(),
        };
        match ids.iter().position(|&x| x == id) {
            Some(i) => {
                ids.remove(i);
            }
            None => ids.push(id),
        }
        self.selection = if ids.is_empty() {
            Selection::None
        } else {
            Selection::Clips(ids)
        };
        true
    }

    pub fn select_range(&mut self, a: i64, b: i64, tracks: u32) -> bool {
        let (from, to) = (a.min(b).max(0), a.max(b).max(0));
        let m = tracks & mask_all(self.project.tracks.len());
        self.selection = if from == to || m == 0 {
            Selection::None
        } else {
            Selection::Range { from, to, tracks: m }
        };
        self.selection != Selection::None
    }

    // ---- gestures ----

    /// Start of a drag: commands until `gesture_end` form one undo step.
    pub fn gesture_begin(&mut self) {
        self.history.mark(&self.project.tracks);
    }

    pub fn gesture_end(&mut self) -> bool {
        self.history.push(&self.project.tracks)
    }

    /// Abandons a drag and puts the document back as it was at its start.
    pub fn gesture_cancel(&mut self) -> bool {
        match self.history.cancel() {
            Some(before) => {
                self.dirty |= clip_mask(&self.project.tracks, &before);
                self.project.tracks = before;
                self.prune_selection();
                true
            }
            None => false,
        }
    }

    // ---- commands ----

    /// Splits at `at`: the selected clips, or every clip under `at` on the selected tracks.
    pub fn split(&mut self, at: i64) -> bool {
        let before = self.project.tracks.clone();
        let mask = self.selected_tracks();
        let clip_sel = match &self.selection {
            Selection::Clips(ids) => Some(ids.clone()),
            _ => None,
        };
        let mut new_sel = Vec::new();
        let p = &mut self.project;
        match &clip_sel {
            Some(ids) => {
                for &id in ids {
                    if let Some((ti, _)) = p.find_clip(id) {
                        new_sel.push(id);
                        if let Some(r) = Rc::make_mut(&mut p.tracks[ti]).split(id, at, &mut p.next_clip) {
                            new_sel.push(r);
                        }
                    }
                }
            }
            None => {
                for ti in 0..p.tracks.len() {
                    if has(mask, ti) && p.tracks[ti].clips().iter().any(|c| c.start < at && c.end() > at) {
                        Rc::make_mut(&mut p.tracks[ti]).split_at(at, &mut p.next_clip);
                    }
                }
            }
        }
        if !self.finish(before, true) {
            return false;
        }
        if clip_sel.is_some() {
            self.selection = Selection::Clips(new_sel);
        }
        true
    }

    pub fn split_clip(&mut self, id: u32, at: i64) -> Option<u32> {
        let (ti, _) = self.project.find_clip(id)?;
        let before = self.project.tracks.clone();
        let p = &mut self.project;
        let r = Rc::make_mut(&mut p.tracks[ti]).split(id, at, &mut p.next_clip);
        if self.finish(before, r.is_some()) {
            r
        } else {
            None
        }
    }

    /// Removes the selected clips, or empties the range; leaves a gap.
    pub fn delete(&mut self) -> bool {
        let sel = self.selection.clone();
        let before = self.project.tracks.clone();
        let p = &mut self.project;
        match &sel {
            Selection::None => return false,
            Selection::Clips(ids) => {
                for &id in ids {
                    if let Some((ti, _)) = p.find_clip(id) {
                        Rc::make_mut(&mut p.tracks[ti]).remove(id);
                    }
                }
            }
            Selection::Range { from, to, tracks } => {
                for ti in 0..p.tracks.len() {
                    if has(*tracks, ti) && !p.tracks[ti].is_empty_in(*from, *to) {
                        Rc::make_mut(&mut p.tracks[ti]).clear_range(*from, *to, &mut p.next_clip);
                    }
                }
            }
        }
        self.finish(before, true)
    }

    /// Silence is delete: clips are windows, so silence is the absence of one.
    pub fn silence(&mut self) -> bool {
        self.delete()
    }

    pub fn copy(&mut self) -> bool {
        let mut entries: Vec<(usize, Clip)> = Vec::new();
        let span;
        match &self.selection {
            Selection::None => return false,
            Selection::Clips(ids) => {
                for &id in ids {
                    if let Some((ti, ci)) = self.project.find_clip(id) {
                        entries.push((ti, self.project.tracks[ti].clips()[ci].clone()));
                    }
                }
                let t0 = entries.iter().map(|e| e.0).min().unwrap_or(0);
                let s0 = entries.iter().map(|e| e.1.start).min().unwrap_or(0);
                let e0 = entries.iter().map(|e| e.1.end()).max().unwrap_or(0);
                for e in entries.iter_mut() {
                    e.0 -= t0;
                    e.1.start -= s0;
                }
                span = e0 - s0;
            }
            Selection::Range { from, to, tracks } => {
                let mut t0 = None;
                for (ti, t) in self.project.tracks.iter().enumerate() {
                    if !has(*tracks, ti) {
                        continue;
                    }
                    let base = *t0.get_or_insert(ti);
                    for c in t.clips().iter().filter(|c| c.end() > *from && c.start < *to) {
                        let mut piece = c.slice(*from, *to);
                        piece.start -= *from;
                        entries.push((ti - base, piece));
                    }
                }
                span = *to - *from;
            }
        }
        if entries.is_empty() {
            return false;
        }
        entries.sort_by_key(|e| (e.0, e.1.start));
        self.clipboard = Clipboard { entries, span };
        true
    }

    pub fn cut(&mut self) -> bool {
        self.copy() && self.delete()
    }

    pub fn clipboard_clear(&mut self) {
        self.clipboard = Clipboard::default();
    }

    /// Pastes at `at` from track `track` downward, adding tracks while there is room.
    pub fn paste(&mut self, at: i64, track: usize) -> bool {
        if self.clipboard.is_empty() || at < 0 {
            return false;
        }
        let before = self.project.tracks.clone();
        let entries = self.clipboard.entries.clone();
        let max = self.project.max_frames();
        let mut placed = Vec::new();
        for (off, mut c) in entries {
            let ti = track + off;
            while ti >= self.project.tracks.len() && self.project.add_track().is_some() {}
            if ti >= self.project.tracks.len() {
                continue;
            }
            c.start += at;
            if !fit_timeline(&mut c, max) {
                continue;
            }
            let p = &mut self.project;
            c.id = next_id(&mut p.next_clip);
            let id = c.id;
            if Rc::make_mut(&mut p.tracks[ti]).place(c, &mut p.next_clip) {
                placed.push(id);
            }
        }
        let ok = !placed.is_empty();
        if !self.finish(before, ok) {
            return false;
        }
        self.selection = Selection::Clips(placed);
        true
    }

    /// A copy right after the selection's end; the selection moves to the copy.
    pub fn duplicate(&mut self) -> bool {
        self.repeat_copies(1)
    }

    /// `n` in all: n - 1 copies end to end, one undo step.
    pub fn repeat(&mut self, n: u32) -> bool {
        if n < 2 {
            return false;
        }
        self.repeat_copies(n.min(REPEAT_MAX) - 1)
    }

    fn repeat_copies(&mut self, copies: u32) -> bool {
        let mut items: Vec<(usize, Clip)> = Vec::new();
        let (span, range) = match &self.selection {
            Selection::None => return false,
            Selection::Clips(ids) => {
                for &id in ids {
                    if let Some((ti, ci)) = self.project.find_clip(id) {
                        items.push((ti, self.project.tracks[ti].clips()[ci].clone()));
                    }
                }
                let s0 = items.iter().map(|e| e.1.start).min().unwrap_or(0);
                let e0 = items.iter().map(|e| e.1.end()).max().unwrap_or(0);
                (e0 - s0, None)
            }
            Selection::Range { from, to, tracks } => {
                for (ti, t) in self.project.tracks.iter().enumerate() {
                    if has(*tracks, ti) {
                        for c in t.clips().iter().filter(|c| c.end() > *from && c.start < *to) {
                            items.push((ti, c.slice(*from, *to)));
                        }
                    }
                }
                (*to - *from, Some((*from, *to, *tracks)))
            }
        };
        if items.is_empty() || span <= 0 || copies == 0 {
            return false;
        }
        let before = self.project.tracks.clone();
        let max = self.project.max_frames();
        let mut last = Vec::new();
        let rounds = copies as i64;
        for k in 1..=rounds {
            let last_round = k == rounds;
            for (ti, clip) in &items {
                let mut c = clip.clone();
                c.start += span * k;
                if !fit_timeline(&mut c, max) {
                    continue;
                }
                let p = &mut self.project;
                c.id = next_id(&mut p.next_clip);
                let id = c.id;
                if Rc::make_mut(&mut p.tracks[*ti]).place(c, &mut p.next_clip) && last_round {
                    last.push(id);
                }
            }
        }
        if !self.finish(before, true) {
            return false;
        }
        let shift = span * rounds;
        self.selection = match range {
            Some((from, to, tracks)) => Selection::Range {
                from: from + shift,
                to: to + shift,
                tracks,
            },
            None if last.is_empty() => Selection::None,
            None => Selection::Clips(last),
        };
        true
    }

    /// Range: everything of the touched clips outside the range goes.
    pub fn crop(&mut self) -> bool {
        let (from, to, mask) = match self.selection {
            Selection::Range { from, to, tracks } => (from, to, tracks),
            _ => return false,
        };
        let before = self.project.tracks.clone();
        let p = &mut self.project;
        for ti in 0..p.tracks.len() {
            if !has(mask, ti) {
                continue;
            }
            let t = Rc::make_mut(&mut p.tracks[ti]);
            let clips: Vec<Clip> = t
                .clips
                .iter()
                .map(|c| {
                    if c.end() > from && c.start < to {
                        c.slice(from, to)
                    } else {
                        c.clone()
                    }
                })
                .collect();
            t.clips = clips;
        }
        self.finish(before, true)
    }

    /// Moves the selected clips by `dt` frames and `dtrack` tracks, each through place().
    pub fn move_clips(&mut self, dt: i64, dtrack: i64) -> bool {
        let ids = self.selected_clips();
        if ids.is_empty() || (dt == 0 && dtrack == 0) {
            return false;
        }
        let n = self.project.tracks.len() as i64;
        let max = self.project.max_frames();
        let mut moving: Vec<(usize, Clip)> = Vec::new();
        for &id in &ids {
            let (ti, ci) = match self.project.find_clip(id) {
                Some(x) => x,
                None => continue,
            };
            let c = self.project.tracks[ti].clips()[ci].clone();
            let nt = ti as i64 + dtrack;
            if nt < 0 || nt >= n || c.start + dt < 0 || c.end() + dt > max {
                return false;
            }
            moving.push((nt as usize, c));
        }
        let before = self.project.tracks.clone();
        let p = &mut self.project;
        for (_, c) in &moving {
            if let Some((ti, _)) = p.find_clip(c.id) {
                Rc::make_mut(&mut p.tracks[ti]).remove(c.id);
            }
        }
        moving.sort_by_key(|e| e.1.start);
        let mut ok = true;
        for (nt, mut c) in moving {
            c.start += dt;
            ok &= Rc::make_mut(&mut p.tracks[nt]).place(c, &mut p.next_clip);
        }
        self.finish(before, ok)
    }

    fn with_clip<F: FnOnce(&mut Clip)>(&mut self, id: u32, f: F) -> bool {
        let (ti, ci) = match self.project.find_clip(id) {
            Some(x) => x,
            None => return false,
        };
        let t = Rc::make_mut(&mut self.project.tracks[ti]);
        match t.clips.get_mut(ci) {
            Some(c) => {
                f(c);
                c.clamp_fades();
                true
            }
            None => false,
        }
    }

    /// Toggles reverse on the selected clips, or on the range's pieces after splitting at its edges.
    pub fn reverse(&mut self) -> bool {
        let before = self.project.tracks.clone();
        match self.selection.clone() {
            Selection::None => return false,
            Selection::Clips(ids) => {
                for id in ids {
                    self.with_clip(id, |c| c.reverse = !c.reverse);
                }
            }
            Selection::Range { from, to, tracks } => {
                let p = &mut self.project;
                for ti in 0..p.tracks.len() {
                    if !has(tracks, ti) || p.tracks[ti].is_empty_in(from, to) {
                        continue;
                    }
                    let t = Rc::make_mut(&mut p.tracks[ti]);
                    t.split_at(from, &mut p.next_clip);
                    t.split_at(to, &mut p.next_clip);
                    for c in t.clips.iter_mut() {
                        if c.start >= from && c.end() <= to {
                            c.reverse = !c.reverse;
                        }
                    }
                }
            }
        }
        self.finish(before, true)
    }

    fn fade(&mut self, out: bool, len: i64) -> bool {
        let before = self.project.tracks.clone();
        match self.selection.clone() {
            Selection::None => return false,
            Selection::Clips(ids) => {
                for id in ids {
                    self.with_clip(id, |c| {
                        if out {
                            c.fade_out = len;
                        } else {
                            c.fade_in = len;
                        }
                    });
                }
            }
            // With a range the fade covers the range's overlap with each clip.
            Selection::Range { from, to, tracks } => {
                let p = &mut self.project;
                for ti in 0..p.tracks.len() {
                    if !has(tracks, ti) || p.tracks[ti].is_empty_in(from, to) {
                        continue;
                    }
                    let t = Rc::make_mut(&mut p.tracks[ti]);
                    for c in t.clips.iter_mut().filter(|c| c.end() > from && c.start < to) {
                        if out {
                            c.fade_out = c.end() - from.max(c.start);
                        } else {
                            c.fade_in = to.min(c.end()) - c.start;
                        }
                        c.clamp_fades();
                    }
                }
            }
        }
        self.finish(before, true)
    }

    pub fn fade_in(&mut self, len: i64) -> bool {
        self.fade(false, len)
    }

    pub fn fade_out(&mut self, len: i64) -> bool {
        self.fade(true, len)
    }

    /// Clip gain in dB for every touched clip.
    pub fn set_gain(&mut self, db: f32) -> bool {
        let ids = self.touched();
        if ids.is_empty() {
            return false;
        }
        let before = self.project.tracks.clone();
        for id in ids {
            self.with_clip(id, |c| c.set_gain_db(db));
        }
        self.finish(before, true)
    }

    /// `peak` is the exact linear peak of the window's audio at unity gain (the worker scans it);
    /// the gain is set so that peak plays at NORMALISE_DB.
    pub fn normalise_apply(&mut self, peak: f32) -> bool {
        if !peak.is_finite() || peak <= 0.0 {
            return false;
        }
        self.set_gain(NORMALISE_DB - 20.0 * peak.log10())
    }

    pub fn set_clip_gain(&mut self, id: u32, db: f32) -> bool {
        let before = self.project.tracks.clone();
        let ok = self.with_clip(id, |c| c.set_gain_db(db));
        self.finish(before, ok)
    }

    pub fn set_clip_fades(&mut self, id: u32, fade_in: i64, fade_out: i64) -> bool {
        let before = self.project.tracks.clone();
        let ok = self.with_clip(id, |c| {
            c.fade_in = fade_in;
            c.fade_out = fade_out;
        });
        self.finish(before, ok)
    }

    /// Drags the left edge of clip `id` towards `to`; returns the edge reached.
    pub fn trim_left(&mut self, id: u32, to: i64) -> Option<i64> {
        let (ti, _) = self.project.find_clip(id)?;
        let before = self.project.tracks.clone();
        let r = Rc::make_mut(&mut self.project.tracks[ti]).trim_left(id, to);
        self.finish(before, r.is_some());
        r
    }

    pub fn trim_right(&mut self, id: u32, to: i64) -> Option<i64> {
        let (ti, _) = self.project.find_clip(id)?;
        let max = self.project.max_frames();
        let before = self.project.tracks.clone();
        let r = Rc::make_mut(&mut self.project.tracks[ti]).trim_right(id, to.min(max));
        self.finish(before, r.is_some());
        r
    }

    pub fn loop_from_selection(&mut self) -> bool {
        let (from, to) = match &self.selection {
            Selection::None => return false,
            Selection::Range { from, to, .. } => (*from, *to),
            Selection::Clips(_) => {
                let clips: Vec<&Clip> = self
                    .selected_clips()
                    .into_iter()
                    .filter_map(|id| self.project.clip(id))
                    .collect();
                let from = clips.iter().map(|c| c.start).min().unwrap_or(0);
                let to = clips.iter().map(|c| c.end()).max().unwrap_or(0);
                (from, to)
            }
        };
        if to <= from {
            return false;
        }
        let on_grid = self.snap != Snap::Off && self.snap_frame(from) == from && self.snap_frame(to) == to;
        let frames_per_minute = 60.0 * self.project.rate;
        let bpm = self.project.bpm;
        let beats = if on_grid {
            Some((
                from as f64 * bpm / frames_per_minute,
                (to - from) as f64 * bpm / frames_per_minute,
            ))
        } else {
            None
        };
        self.project.loop_region = LoopRegion {
            start: from,
            len: to - from,
            beats,
        };
        true
    }

    // ---- tracks ----

    pub fn track_add(&mut self) -> Option<usize> {
        let before = self.project.tracks.clone();
        let i = self.project.add_track()?;
        if self.finish(before, true) {
            Some(i)
        } else {
            None
        }
    }

    pub fn track_remove(&mut self, i: usize) -> bool {
        if self.project.tracks.len() <= 1 || i >= self.project.tracks.len() {
            return false;
        }
        let before = self.project.tracks.clone();
        self.project.tracks.remove(i);
        self.finish(before, true)
    }

    pub fn track_clear(&mut self, i: usize) -> bool {
        if i >= self.project.tracks.len() || self.project.tracks[i].clips().is_empty() {
            return false;
        }
        let before = self.project.tracks.clone();
        Rc::make_mut(&mut self.project.tracks[i]).clips.clear();
        self.finish(before, true)
    }

    fn track_param(&mut self, i: usize, field: u32, v: f32) -> bool {
        if i >= self.project.tracks.len() {
            return false;
        }
        let before = self.project.tracks.clone();
        {
            let t = Rc::make_mut(&mut self.project.tracks[i]);
            if field == FIELD_GAIN {
                t.set_gain_db(v);
            } else {
                t.set_pan(v);
            }
        }
        if same(&before, &self.project.tracks) {
            self.project.tracks = before;
            return false;
        }
        if !self.history.is_marked() {
            self.history.record_coalesced(before, ((i as u64) << 8) | field as u64);
        }
        true
    }

    /// Undoable; repeated changes of one track's gain coalesce into one step.
    pub fn set_track_gain(&mut self, i: usize, db: f32) -> bool {
        self.track_param(i, FIELD_GAIN, db)
    }

    pub fn set_track_pan(&mut self, i: usize, pan: f32) -> bool {
        self.track_param(i, FIELD_PAN, pan)
    }

    // Mute, solo, arm, name and colour are not undo steps.
    fn track_flag<F: FnOnce(&mut Track)>(&mut self, i: usize, f: F) -> bool {
        match self.project.track_mut(i) {
            Some(t) => {
                f(t);
                true
            }
            None => false,
        }
    }

    pub fn set_mute(&mut self, i: usize, on: bool) -> bool {
        self.track_flag(i, |t| t.mute = on)
    }

    pub fn set_solo(&mut self, i: usize, on: bool) -> bool {
        self.track_flag(i, |t| t.solo = on)
    }

    pub fn set_arm(&mut self, i: usize, on: bool) -> bool {
        self.track_flag(i, |t| t.arm = on)
    }

    pub fn set_name(&mut self, i: usize, name: &str) -> bool {
        self.track_flag(i, |t| t.name = name.to_string())
    }

    pub fn set_colour(&mut self, i: usize, colour: u32) -> bool {
        self.track_flag(i, |t| t.colour = colour)
    }

    // ---- undo ----

    // Restores a snapshot but keeps the live, non-undoable track state.
    fn restore(&mut self, mut tracks: Vec<Rc<Track>>) {
        for t in tracks.iter_mut() {
            if let Some(live) = self.project.tracks.iter().find(|x| x.id == t.id) {
                if live.mute != t.mute
                    || live.solo != t.solo
                    || live.arm != t.arm
                    || live.name != t.name
                    || live.colour != t.colour
                {
                    let tm = Rc::make_mut(t);
                    tm.mute = live.mute;
                    tm.solo = live.solo;
                    tm.arm = live.arm;
                    tm.name = live.name.clone();
                    tm.colour = live.colour;
                }
            }
        }
        self.dirty |= clip_mask(&self.project.tracks, &tracks);
        self.project.tracks = tracks;
        self.prune_selection();
    }

    pub fn undo(&mut self) -> bool {
        self.history.cancel();
        let current = self.project.tracks.clone();
        match self.history.undo(current) {
            Some(prev) => {
                self.restore(prev);
                true
            }
            None => false,
        }
    }

    pub fn redo(&mut self) -> bool {
        self.history.cancel();
        let current = self.project.tracks.clone();
        match self.history.redo(current) {
            Some(next) => {
                self.restore(next);
                true
            }
            None => false,
        }
    }

    /// Forgets the history; sources only it held are released (see `take_freed`).
    pub fn clear_history(&mut self) -> bool {
        let had = self.history.undo_depth() + self.history.redo_depth() > 0;
        self.history.clear();
        had
    }

    // ---- record and import ----

    pub fn new_source(&mut self, channels: u32, frames: i64) -> Source {
        self.project.new_source(channels, frames)
    }

    /// Record targets: the armed track, then the following tracks empty inside [from, to).
    pub fn take_targets(&self, armed: usize, from: i64, to: i64) -> Vec<usize> {
        let n = self.project.tracks.len();
        if armed >= n {
            return Vec::new();
        }
        let mut out = vec![armed];
        out.extend((armed + 1..n).filter(|&ti| self.project.tracks[ti].is_empty_in(from, to)));
        out
    }

    /// Places the passes of one finished take (one clip each, no fades, unity gain) as one undo
    /// step. Returns the new clip ids, which become the selection.
    pub fn take_passes(&mut self, source: Source, passes: &[Pass]) -> Vec<u32> {
        let src = Rc::new(source);
        let before = self.project.tracks.clone();
        let max = self.project.max_frames();
        let mut placed = Vec::new();
        for pass in passes {
            while pass.track >= self.project.tracks.len() && self.project.add_track().is_some() {}
            if pass.track >= self.project.tracks.len() {
                continue;
            }
            let p = &mut self.project;
            let mut c = Clip::window(
                next_id(&mut p.next_clip),
                Rc::clone(&src),
                pass.start,
                pass.off,
                pass.len,
            );
            if !fit_timeline(&mut c, max) {
                continue;
            }
            let id = c.id;
            if Rc::make_mut(&mut p.tracks[pass.track]).place(c, &mut p.next_clip) {
                placed.push(id);
            }
        }
        let ok = !placed.is_empty();
        if !self.finish(before, ok) {
            return Vec::new();
        }
        self.selection = Selection::Clips(placed.clone());
        placed
    }

    /// A linear take: the whole source as one clip.
    pub fn take_linear(&mut self, source: Source, track: usize, start: i64) -> Option<u32> {
        let len = source.frames;
        let pass = Pass {
            track,
            start,
            off: 0,
            len,
        };
        self.take_passes(source, &[pass]).first().copied()
    }

    pub fn import(&mut self, source: Source, track: usize, at: i64) -> Option<u32> {
        self.take_linear(source, track, at)
    }

    // ---- memory ----

    /// Frees every block that no clip of the document or the clipboard covers, after clearing
    /// the history (not undoable). Returns (source, first block, end block) ranges.
    pub fn free_unused(&mut self) -> Vec<(u32, u32, u32)> {
        self.history.clear();
        let mut srcs: Vec<(Rc<Source>, Vec<bool>)> = Vec::new();
        for t in &self.project.tracks {
            for c in t.clips() {
                cover(&mut srcs, c);
            }
        }
        for (_, c) in &self.clipboard.entries {
            cover(&mut srcs, c);
        }
        let mut out = Vec::new();
        for (s, used) in &srcs {
            let free = |b: usize| !used[b] && s.block(b) != BlockState::Freed;
            let mut b = 0;
            while b < used.len() {
                if !free(b) {
                    b += 1;
                    continue;
                }
                let from = b;
                while b < used.len() && free(b) {
                    b += 1;
                }
                s.free_blocks(from, b);
                out.push((s.id, from as u32, b as u32));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::BLOCK;
    use crate::playlist::{compile, segments, validate};
    use crate::{EDGE_FADE, MAX_CLIPS, MAX_TRACKS};

    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u64 {
            let mut x = self.0;
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            self.0 = x;
            x
        }

        fn below(&mut self, n: u64) -> u64 {
            if n == 0 {
                0
            } else {
                self.next() % n
            }
        }

        fn range(&mut self, lo: i64, hi: i64) -> i64 {
            lo + self.below((hi - lo).max(1) as u64) as i64
        }
    }

    fn editor(tracks: usize) -> Editor {
        let mut ed = Editor::new(48_000.0, 120.0);
        while ed.project.tracks.len() < tracks {
            ed.track_add().unwrap();
        }
        ed.clear_history();
        ed
    }

    fn take(ed: &mut Editor, frames: i64, track: usize, start: i64) -> u32 {
        let s = ed.new_source(2, frames);
        ed.take_linear(s, track, start).unwrap()
    }

    fn doc(ed: &Editor) -> Vec<Track> {
        ed.project.tracks.iter().map(|t| (**t).clone()).collect()
    }

    fn sources(ed: &Editor) -> Vec<u32> {
        let mut v: Vec<u32> = ed
            .project
            .tracks
            .iter()
            .flat_map(|t| t.clips().iter().map(|c| c.source.id))
            .collect();
        v.sort_unstable();
        v.dedup();
        v
    }

    #[test]
    fn two_thousand_random_commands_on_eight_tracks_keep_every_invariant() {
        let mut ed = editor(MAX_TRACKS);
        take(&mut ed, 3 * BLOCK + 100, 0, 0);
        take(&mut ed, 2 * BLOCK, 1, 10_000);
        take(&mut ed, 50_000, 2, 70_000);
        let mut r = Rng(0x9E37_79B9_7F4A_7C15);
        let span = 400_000;
        for step in 0..2_000 {
            let op = r.below(24);
            let ids = ed.project.clip_ids();
            let any = if ids.is_empty() {
                0
            } else {
                ids[r.below(ids.len() as u64) as usize]
            };
            let n = ed.project.tracks.len();
            match op {
                0 => {
                    let add = r.below(2) == 0;
                    ed.select_clip(any, add);
                }
                1 => {
                    let (a, b) = (r.range(0, span), r.range(0, span));
                    let mask = r.below(256) as u32;
                    ed.select_range(a, b, mask);
                }
                2 => {
                    if r.below(8) == 0 {
                        ed.select_all();
                    } else {
                        ed.select_none();
                    }
                }
                3 => {
                    ed.split(r.range(0, span));
                }
                4 => {
                    ed.delete();
                }
                5 => {
                    ed.cut();
                }
                6 => {
                    ed.copy();
                }
                7 => {
                    let at = r.range(0, span);
                    let t = r.below(n as u64) as usize;
                    ed.paste(at, t);
                }
                8 => {
                    ed.duplicate();
                }
                9 => {
                    let k = r.below(3) as u32 + 2;
                    ed.repeat(k);
                }
                10 => {
                    ed.crop();
                }
                11 => {
                    let dt = r.range(-60_000, 60_000);
                    let dtrack = r.range(-2, 3);
                    ed.move_clips(dt, dtrack);
                }
                12 => {
                    ed.reverse();
                }
                13 => {
                    let len = r.range(-10, 30_000);
                    if r.below(2) == 0 {
                        ed.fade_in(len);
                    } else {
                        ed.fade_out(len);
                    }
                }
                14 => {
                    ed.set_gain(r.range(-90, 40) as f32);
                }
                15 => {
                    ed.trim_left(any, r.range(-10_000, span));
                }
                16 => {
                    ed.trim_right(any, r.range(0, span + 10_000));
                }
                17 => {
                    ed.undo();
                }
                18 => {
                    ed.redo();
                }
                19 => {
                    let frames = r.range(1, 3 * BLOCK);
                    let s = ed.new_source(1 + r.below(2) as u32, frames);
                    let t = r.below(n as u64) as usize;
                    let at = r.range(0, span);
                    ed.take_linear(s, t, at);
                }
                20 => {
                    if r.below(6) == 0 {
                        ed.free_unused();
                    } else {
                        ed.clear_history();
                    }
                }
                21 => match r.below(4) {
                    0 => {
                        ed.track_add();
                    }
                    1 => {
                        ed.track_remove(r.below(n as u64) as usize);
                    }
                    _ => {
                        ed.track_clear(r.below(n as u64) as usize);
                    }
                },
                22 => {
                    let t = r.below(n as u64) as usize;
                    ed.set_track_gain(t, r.range(-80, 20) as f32);
                }
                _ => {
                    let len = r.range(1, 200_000);
                    let s = ed.new_source(2, len + 20_000);
                    let start = r.range(0, span);
                    let t = r.below(n as u64) as usize;
                    let passes = [
                        Pass {
                            track: t,
                            start,
                            off: 0,
                            len: len / 2 + 1,
                        },
                        Pass {
                            track: t + 1,
                            start,
                            off: len / 2 + 1,
                            len: len / 2,
                        },
                    ];
                    ed.take_passes(s, &passes);
                }
            }
            assert!(ed.project.check(), "step {} op {}", step, op);
            for t in &ed.project.tracks {
                assert!(validate(&compile(t)), "step {} op {}", step, op);
                assert!(t.clips().len() <= MAX_CLIPS);
            }
            ed.take_freed();
        }
    }

    #[test]
    fn snapped_frames_sit_on_the_grid_at_44k1_and_48k() {
        for &(rate, bpm) in &[
            (44_100.0, 128.0),
            (48_000.0, 120.0),
            (44_100.0, 97.0),
            (48_000.0, 173.0),
        ] {
            for snap in Snap::ALL.iter().copied().filter(|&s| s != Snap::Off) {
                let step = snap.beats();
                for n in 0..300 {
                    let beat = n as f64 * step;
                    let grid = (beat * 60.0 / bpm * rate).round() as i64;
                    assert_eq!(snap.frame(grid, bpm, rate), grid);
                    assert_eq!(snap.frame(grid + 7, bpm, rate), grid);
                    assert_eq!(snap.frame((grid - 7).max(0), bpm, rate), grid);
                }
            }
            assert_eq!(Snap::Off.frame(12_345, bpm, rate), 12_345);
        }
        assert_eq!(Snap::Bar.frame(97_000, 120.0, 48_000.0), 96_000);
        assert_eq!(Snap::Sixteenth.frame(5_000, 128.0, 44_100.0), 5_168);
        assert_eq!(Snap::from_index(4), Snap::Eighth);
        assert_eq!(Snap::Eighth.index(), 4);
    }

    #[test]
    fn duplicate_repeat_and_paste_create_no_audio() {
        let mut ed = editor(4);
        let id = take(&mut ed, 30_000, 0, 1_000);
        let next = ed.project.next_source;
        let srcs = sources(&ed);
        ed.select_clip(id, false);
        assert!(ed.duplicate());
        assert!(ed.repeat(4));
        assert!(ed.copy());
        assert!(ed.paste(500_000, 2));
        ed.select_range(0, 40_000, 0b1);
        assert!(ed.duplicate());
        assert_eq!(ed.project.next_source, next);
        assert_eq!(sources(&ed), srcs);
        assert!(ed.take_freed().is_empty());
        let clips = ed.project.tracks[0].clips();
        assert_eq!(clips[1].start, 31_000);
        assert_eq!(clips[1].fade_in, 0);
        assert!(ed.project.check());
    }

    #[test]
    fn repeat_lays_copies_end_to_end_in_one_step() {
        let mut ed = editor(1);
        let id = take(&mut ed, 10_000, 0, 0);
        let depth = ed.undo_depth();
        ed.select_clip(id, false);
        assert!(ed.repeat(4));
        assert_eq!(ed.undo_depth(), depth + 1);
        let starts: Vec<i64> = ed.project.tracks[0].clips().iter().map(|c| c.start).collect();
        assert_eq!(starts, vec![0, 10_000, 20_000, 30_000]);
        assert_eq!(ed.selected_clips(), vec![ed.project.tracks[0].clips()[3].id]);
        assert!(ed.undo());
        assert_eq!(ed.project.tracks[0].clips().len(), 1);
    }

    #[test]
    fn undo_n_times_then_redo_n_times_gives_the_same_document() {
        let mut ed = editor(3);
        let a = take(&mut ed, 40_000, 0, 0);
        let b = take(&mut ed, 20_000, 1, 5_000);
        ed.clear_history();
        let start = doc(&ed);
        ed.select_clip(a, false);
        assert!(ed.split(12_000));
        assert!(ed.reverse());
        assert!(ed.move_clips(3_000, 2));
        ed.select_clip(b, false);
        assert!(ed.set_gain(-4.5));
        assert!(ed.fade_in(1_000));
        assert!(ed.duplicate());
        ed.select_range(1_000, 9_000, 0b111);
        assert!(ed.delete());
        assert!(ed.set_track_gain(2, -6.0));
        assert!(ed.track_remove(0));
        let end = doc(&ed);
        let steps = ed.undo_depth();
        assert_eq!(steps, 9);
        for _ in 0..steps {
            assert!(ed.undo());
        }
        assert!(!ed.undo());
        assert_eq!(doc(&ed), start);
        for _ in 0..steps {
            assert!(ed.redo());
        }
        assert!(!ed.redo());
        assert_eq!(doc(&ed), end);
    }

    #[test]
    fn a_snapshot_shares_every_track_the_edit_did_not_touch() {
        let mut ed = editor(3);
        take(&mut ed, 10_000, 0, 0);
        let b = take(&mut ed, 10_000, 1, 0);
        take(&mut ed, 10_000, 2, 0);
        ed.select_clip(b, false);
        assert!(ed.reverse());
        let prev = ed.history.last().unwrap();
        assert!(Rc::ptr_eq(&prev[0], &ed.project.tracks[0]));
        assert!(!Rc::ptr_eq(&prev[1], &ed.project.tracks[1]));
        assert!(Rc::ptr_eq(&prev[2], &ed.project.tracks[2]));
        assert_eq!(ed.take_dirty() & 0b111, 0b111);
        ed.select_clip(b, false);
        assert!(ed.set_gain(-3.0));
        assert_eq!(ed.take_dirty(), 0b010);
    }

    #[test]
    fn a_command_that_changes_nothing_adds_no_step_and_keeps_sharing() {
        let mut ed = editor(2);
        take(&mut ed, 10_000, 0, 0);
        let depth = ed.undo_depth();
        let t1 = Rc::clone(&ed.project.tracks[1]);
        ed.select_range(50_000, 60_000, 0b11);
        assert!(!ed.delete());
        assert!(!ed.split(55_000));
        assert_eq!(ed.undo_depth(), depth);
        assert!(Rc::ptr_eq(&t1, &ed.project.tracks[1]));
    }

    #[test]
    fn a_source_is_freed_only_when_document_history_and_clipboard_let_go() {
        let mut ed = editor(2);
        let a = take(&mut ed, 10_000, 0, 0);
        let sa = ed.project.clip(a).unwrap().source.id;
        ed.select_clip(a, false);
        assert!(ed.delete());
        assert!(ed.take_freed().is_empty());
        assert!(ed.clear_history());
        assert_eq!(ed.take_freed(), vec![sa]);

        let b = take(&mut ed, 10_000, 1, 0);
        let sb = ed.project.clip(b).unwrap().source.id;
        ed.select_clip(b, false);
        assert!(ed.cut());
        ed.clear_history();
        assert!(ed.take_freed().is_empty());
        assert!(ed.paste(0, 0));
        ed.select_all();
        assert!(ed.delete());
        ed.clear_history();
        assert!(ed.take_freed().is_empty());
        ed.clipboard_clear();
        assert_eq!(ed.take_freed(), vec![sb]);
    }

    #[test]
    fn undo_brings_a_deleted_take_back_without_freeing_it() {
        let mut ed = editor(1);
        let a = take(&mut ed, 10_000, 0, 0);
        ed.select_clip(a, false);
        ed.delete();
        assert!(ed.undo());
        assert_eq!(ed.project.clip(a).unwrap().len, 10_000);
        assert!(ed.redo());
        assert!(ed.project.clip(a).is_none());
        assert!(ed.take_freed().is_empty());
    }

    #[test]
    fn free_unused_frees_exactly_the_uncovered_blocks() {
        let mut ed = editor(2);
        let a = take(&mut ed, 10 * BLOCK, 0, 0);
        let id = ed.project.clip(a).unwrap().source.id;
        assert_eq!(ed.trim_left(a, 2 * BLOCK + 5), Some(2 * BLOCK + 5));
        assert_eq!(ed.trim_right(a, 5 * BLOCK - 3), Some(5 * BLOCK - 3));
        ed.select_clip(a, false);
        assert!(ed.split(3 * BLOCK));
        let b = take(&mut ed, 4 * BLOCK, 1, 0);
        let sb = ed.project.clip(b).unwrap().source.id;
        ed.select_clip(b, false);
        ed.copy();
        ed.delete();
        let before: Vec<Vec<u8>> = ed.project.tracks.iter().map(|t| compile(t)).collect();
        let freed = ed.free_unused();
        assert_eq!(freed, vec![(id, 0, 2), (id, 5, 10)]);
        assert_eq!(ed.undo_depth(), 0);
        let after: Vec<Vec<u8>> = ed.project.tracks.iter().map(|t| compile(t)).collect();
        assert_eq!(before, after);
        assert!(ed.project.check());
        assert!(ed.free_unused().is_empty());

        let first = ed.project.tracks[0].clips()[0].id;
        assert_eq!(ed.trim_left(first, 0), Some(2 * BLOCK));
        assert!(ed.free_unused().is_empty());
        ed.clipboard_clear();
        assert!(ed.take_freed().contains(&sb));
    }

    #[test]
    fn range_commands_split_at_the_range_edges() {
        let mut ed = editor(2);
        let a = take(&mut ed, 30_000, 0, 0);
        let src = ed.project.clip(a).unwrap().source.id;
        ed.select_range(10_000, 20_000, 0b01);
        assert!(ed.reverse());
        let segs = segments(&ed.project.tracks[0]);
        assert_eq!(segs.len(), 3);
        assert_eq!((segs[1].start, segs[1].len, segs[1].src_off), (10_000, 10_000, 10_000));
        assert_eq!(crate::playlist::lookup(&segs, 10_000), Some((src, 19_999)));
        ed.select_range(5_000, 25_000, 0b01);
        assert!(ed.crop());
        let got: Vec<(i64, i64, bool)> = ed.project.tracks[0]
            .clips()
            .iter()
            .map(|c| (c.start, c.len, c.reverse))
            .collect();
        assert_eq!(
            got,
            vec![(5_000, 5_000, false), (10_000, 10_000, true), (20_000, 5_000, false)]
        );
        ed.select_range(0, 50_000, 0b01);
        assert!(ed.fade_in(0));
        assert_eq!(ed.project.tracks[0].clips()[0].fade_in, 2_500);
    }

    #[test]
    fn split_pieces_get_edge_fades_that_play_as_none_at_the_joint() {
        let mut ed = editor(1);
        let a = take(&mut ed, 30_000, 0, 0);
        ed.select_clip(a, false);
        assert!(ed.split(12_000));
        let clips = ed.project.tracks[0].clips();
        assert_eq!((clips[0].fade_in, clips[0].fade_out), (0, EDGE_FADE));
        assert_eq!((clips[1].fade_in, clips[1].fade_out), (EDGE_FADE, 0));
        let segs = segments(&ed.project.tracks[0]);
        assert_eq!((segs[0].fade_out, segs[1].fade_in), (0, 0));
        assert_eq!(ed.selected_clips().len(), 2);
    }

    #[test]
    fn loop_passes_land_on_successive_tracks_as_one_step() {
        let mut ed = editor(2);
        take(&mut ed, 1_000, 1, 500_000);
        ed.clear_history();
        let targets = ed.take_targets(0, 0, 96_000);
        assert_eq!(targets, vec![0, 1]);
        let s = ed.new_source(2, 4 * 96_000);
        let passes: Vec<Pass> = (0..4)
            .map(|k| Pass {
                track: k,
                start: 0,
                off: k as i64 * 96_000,
                len: 96_000,
            })
            .collect();
        let ids = ed.take_passes(s, &passes);
        assert_eq!(ids.len(), 4);
        assert_eq!(ed.project.tracks.len(), 4);
        assert_eq!(ed.undo_depth(), 1);
        for (k, t) in ed.project.tracks.iter().enumerate() {
            let c = &t.clips()[0];
            assert_eq!(
                (c.start, c.len, c.src_off, c.fade_in, c.fade_out),
                (0, 96_000, k as i64 * 96_000, 0, 0)
            );
        }
        assert!(ed.undo());
        assert_eq!(ed.project.tracks.len(), 2);
        assert_eq!(ed.project.tracks[1].clips().len(), 1);
    }

    #[test]
    fn normalise_sets_the_gain_that_puts_the_peak_at_minus_one_dbfs() {
        let mut ed = editor(1);
        let a = take(&mut ed, 1_000, 0, 0);
        ed.select_clip(a, false);
        assert!(ed.normalise_apply(0.5));
        let g = ed.project.clip(a).unwrap().gain_db;
        assert!((g - (-1.0 + 6.0206)).abs() < 1e-3);
        assert!(!ed.normalise_apply(0.0));
        assert!(ed.normalise_apply(1e-9));
        assert_eq!(ed.project.clip(a).unwrap().gain_db, crate::CLIP_GAIN_MAX_DB);
    }

    #[test]
    fn track_gain_changes_coalesce_and_mute_is_not_undone() {
        let mut ed = editor(2);
        let depth = ed.undo_depth();
        for k in 0..10 {
            assert!(ed.set_track_gain(1, -1.0 - k as f32));
        }
        assert_eq!(ed.undo_depth(), depth + 1);
        ed.set_mute(1, true);
        assert!(ed.undo());
        assert_eq!(ed.project.tracks[1].gain_db, 0.0);
        assert!(ed.project.tracks[1].mute);
    }

    #[test]
    fn loop_from_selection_keeps_beats_on_the_grid() {
        let mut ed = editor(1);
        ed.snap = Snap::Bar;
        ed.select_range(96_000, 192_000, 1);
        assert!(ed.loop_from_selection());
        assert_eq!(ed.project.loop_region.start, 96_000);
        assert_eq!(ed.project.loop_region.len, 96_000);
        assert_eq!(ed.project.loop_region.beats, Some((4.0, 4.0)));
        ed.select_range(100, 1_000, 1);
        assert!(ed.loop_from_selection());
        assert_eq!(ed.project.loop_region.beats, None);
    }
}

//! MIDI clip model operations: properties, notes by id, note tools, clip operations, clipboard,
//! drawing read-back and factory clips.

use super::clips::{clip_name, MidiClip, Note, NOTE_REC};
use super::edit::{note_op, SelNote};
use super::{ClipRef, Session, TrackKind, EPS, PPQN};

pub const MAX_CLIP_NOTES: usize = 1 << 16;

pub const OP_HUMANISE: u32 = 16;
pub const OP_VEL_RANGE: u32 = 17;
pub const OP_RELEASE: u32 = 18;
pub const OP_DELETE: u32 = 19;
pub const OP_QUANTISE_ENDS: u32 = 20;
pub const OP_SET_VEL: u32 = 21;
pub const OP_SET_LEN: u32 = 22;
pub const OP_MOVE: u32 = 23;

pub const CLIP_DUP_LOOP: u32 = 0;
pub const CLIP_CROP: u32 = 1;
pub const CLIP_CLEAR_RANGE: u32 = 2;
pub const CLIP_INSERT_TIME: u32 = 3;
pub const CLIP_DELETE_TIME: u32 = 4;

/// The 7 fields of a new note: start, length, pitch, velocity, mute, chance, release velocity.
pub fn note_from7(r: &[f32]) -> Option<Note> {
    let (start, len) = (r[0] as f64, r[1] as f64);
    if !(start.is_finite() && len.is_finite() && start >= 0.0 && len > 0.0 && r[2].is_finite()) {
        return None;
    }
    let f = |v: f32, d: f32| if v.is_finite() { v.clamp(0.0, 1.0) } else { d };
    Some(Note { start, len, pitch: r[2].clamp(0.0, 127.0) as u8, vel: f(r[3], 0.8), mute: r[4] >= 0.5, chance: f(r[5], 1.0), rel: f(r[6], 0.5), id: 0, dev: 0.0 })
}

pub fn note_rec(n: &Note) -> [f32; NOTE_REC] {
    [n.id as f32, n.start as f32, n.len as f32, n.pitch as f32, n.vel, n.mute as u8 as f32, n.chance, n.rel]
}

fn roll(seed: &mut u32) -> f32 {
    *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    (*seed >> 8) as f32 / (1u32 << 24) as f32
}

impl MidiClip {
    /// Gives ids to notes that have none (documents and clips from older paths).
    pub fn ensure_ids(&mut self) {
        if self.notes.iter().any(|n| n.id == 0) {
            self.assign_ids();
        }
    }

    fn touched(&mut self) {
        self.sort_notes();
        self.assign_ids();
    }

    /// Clip field by id (see the wasm export table): -1 for unknown fields.
    pub fn prop(&self, field: u32) -> f64 {
        match field {
            0 => self.length,
            1 => self.looped as u8 as f64,
            2 => self.mute as u8 as f64,
            3 => self.notes.len() as f64,
            4 => self.ctl.len() as f64,
            5 => self.start_mark,
            6 => self.loop_start,
            7 => {
                let (ls, le) = self.loop_bounds();
                le - ls
            }
            8 => self.color as f64,
            9 => self.sig_num as f64,
            10 => self.sig_den as f64,
            11 => self.rev as f64,
            12 => self.pitch_range().map_or(-1.0, |r| r.0 as f64),
            13 => self.pitch_range().map_or(-1.0, |r| r.1 as f64),
            14 => self.notes.iter().fold(0.0, |m, n| m.max(n.start + n.len)),
            _ => -1.0,
        }
    }

    pub fn set_prop(&mut self, field: u32, v: f64) -> bool {
        if !v.is_finite() {
            return false;
        }
        match field {
            0 => {
                if v <= 0.0 {
                    return false;
                }
                let whole = self.loop_len <= 0.0 || (self.loop_start <= EPS && (self.loop_len - self.length).abs() < EPS);
                self.length = v;
                if whole {
                    self.loop_len = 0.0;
                }
                if self.start_mark >= v {
                    self.start_mark = 0.0;
                }
            }
            1 => self.looped = v >= 0.5,
            2 => self.mute = v >= 0.5,
            5 => self.start_mark = v.clamp(0.0, (self.length - 1.0).max(0.0)),
            6 => self.loop_start = v.max(0.0),
            7 => {
                if v <= 0.0 {
                    return false;
                }
                self.loop_len = v;
            }
            8 => self.color = (v as i32).clamp(-1, 255),
            9 => self.sig_num = (v as i32).clamp(1, 32) as u8,
            10 => {
                let d = v as i32;
                if ![1, 2, 4, 8, 16].contains(&d) {
                    return false;
                }
                self.sig_den = d as u8;
            }
            _ => return false,
        }
        self.rev = self.rev.wrapping_add(1);
        true
    }

    /// Adds notes; returns their ids.
    pub fn add_notes(&mut self, notes: &[Note]) -> Vec<u32> {
        self.ensure_ids();
        let room = MAX_CLIP_NOTES.saturating_sub(self.notes.len());
        let mut ids = Vec::with_capacity(notes.len().min(room));
        for n in notes.iter().take(room) {
            let id = self.next_id;
            self.next_id += 1;
            self.notes.push(Note { id, ..*n });
            ids.push(id);
        }
        self.touched();
        ids
    }

    /// Replaces notes by id from full records; returns the count updated.
    pub fn update_notes(&mut self, recs: &[f32]) -> usize {
        self.ensure_ids();
        let mut k = 0;
        for r in recs.chunks_exact(NOTE_REC) {
            let id = r[0] as u32;
            let Some(n) = note_from7(&r[1..]) else { continue };
            if let Some(i) = self.note_index(id) {
                self.notes[i] = Note { id, dev: self.notes[i].dev, ..n };
                k += 1;
            }
        }
        self.touched();
        k
    }

    pub fn remove_notes(&mut self, ids: &[u32]) -> usize {
        let before = self.notes.len();
        self.notes.retain(|n| !ids.contains(&n.id));
        self.rev = self.rev.wrapping_add(1);
        before - self.notes.len()
    }

    /// One field of one note (1 start, 2 length, 3 pitch, 4 velocity, 5 mute, 6 chance, 7 release).
    pub fn set_note_field(&mut self, id: u32, field: u32, v: f64) -> bool {
        self.ensure_ids();
        let Some(i) = self.note_index(id) else { return false };
        if !v.is_finite() {
            return false;
        }
        let n = &mut self.notes[i];
        match field {
            1 => n.start = v.max(0.0),
            2 => {
                if v <= 0.0 {
                    return false;
                }
                n.len = v;
            }
            3 => n.pitch = v.clamp(0.0, 127.0) as u8,
            4 => n.vel = (v as f32).clamp(0.0, 1.0),
            5 => n.mute = v >= 0.5,
            6 => n.chance = (v as f32).clamp(0.0, 1.0),
            7 => n.rel = (v as f32).clamp(0.0, 1.0),
            8 => n.dev = (v as f32).clamp(-1.0, 1.0),
            _ => return false,
        }
        self.touched();
        true
    }

    /// Ids of notes overlapping [t0, t1) with pitch in [lo, hi].
    pub fn notes_in(&self, t0: f64, t1: f64, lo: f64, hi: f64) -> Vec<u32> {
        self.notes.iter().filter(|n| n.start < t1 && n.start + n.len > t0 && (n.pitch as f64) >= lo && (n.pitch as f64) <= hi).map(|n| n.id).collect()
    }

    /// The note under (tick, pitch): the latest starting one.
    pub fn note_at(&self, tick: f64, pitch: f64) -> Option<u32> {
        let p = pitch.round();
        self.notes.iter().rev().find(|n| n.pitch as f64 == p && n.start <= tick + EPS && tick < n.start + n.len).map(|n| n.id)
    }

    /// Runs a note tool on the notes with ids in `sel` (all when empty); returns the ids
    /// selected afterwards.
    pub fn tool(&mut self, op: u32, sel: &[u32], a: f64, b: f64, c: f64) -> Vec<u32> {
        self.ensure_ids();
        let all = sel.is_empty();
        let mut v: Vec<SelNote> = self.notes.iter().map(|n| SelNote { note: *n, sel: all || sel.contains(&n.id) }).collect();
        if !v.iter().any(|n| n.sel) {
            return Vec::new();
        }
        let seed0 = if c.is_finite() && c != 0.0 { c as u32 } else { self.rev.wrapping_mul(2_654_435_761) | 1 };
        match op {
            OP_HUMANISE => {
                let mut seed = seed0;
                for n in v.iter_mut().filter(|n| n.sel) {
                    n.note.start = (n.note.start + (roll(&mut seed) as f64 * 2.0 - 1.0) * a.max(0.0)).max(0.0);
                }
            }
            OP_VEL_RANGE => {
                let mut seed = seed0;
                let (lo, hi) = ((a.min(b) as f32).clamp(0.0, 1.0), (a.max(b) as f32).clamp(0.0, 1.0));
                for n in v.iter_mut().filter(|n| n.sel) {
                    n.note.vel = (lo + (hi - lo) * roll(&mut seed)).max(0.01);
                }
            }
            OP_RELEASE => {
                for n in v.iter_mut().filter(|n| n.sel) {
                    n.note.rel = (a as f32).clamp(0.0, 1.0);
                }
            }
            OP_DELETE => {
                v.retain(|n| !n.sel);
            }
            OP_QUANTISE_ENDS => {
                if a >= 1.0 {
                    let amt = b.clamp(0.0, 1.0);
                    for n in v.iter_mut().filter(|n| n.sel) {
                        let s = n.note.start + ((n.note.start / a).round() * a - n.note.start) * amt;
                        let e0 = n.note.start + n.note.len;
                        let e = e0 + (((e0 / a).round() * a).max(s + a) - e0) * amt;
                        n.note.start = s.max(0.0);
                        n.note.len = (e - n.note.start).max(1.0);
                    }
                }
            }
            OP_SET_VEL => {
                for n in v.iter_mut().filter(|n| n.sel) {
                    n.note.vel = (a as f32).clamp(0.01, 1.0);
                }
            }
            OP_SET_LEN => {
                if a > 0.0 {
                    for n in v.iter_mut().filter(|n| n.sel) {
                        n.note.len = a;
                    }
                }
            }
            OP_MOVE => {
                for n in v.iter_mut().filter(|n| n.sel) {
                    n.note.start = (n.note.start + a).max(0.0);
                    n.note.pitch = (n.note.pitch as i32 + b as i32).clamp(0, 127) as u8;
                }
            }
            super::edit::OP_VEL_RANDOM => note_op(&mut v, op, a, b, seed0 as f64, MAX_CLIP_NOTES),
            super::noteops::OP_FIRST..=super::noteops::OP_LAST => super::noteops::apply(&mut v, op, a, b, c, seed0),
            _ => note_op(&mut v, op, a, b, c, MAX_CLIP_NOTES),
        }
        // Copies made by the tool carry their source's id; `assign_ids` renumbers the later one.
        self.notes = v.iter().map(|n| n.note).collect();
        let flags: Vec<bool> = v.iter().map(|n| n.sel).collect();
        let mut seen = std::collections::HashSet::new();
        for (n, _) in self.notes.iter_mut().zip(&flags) {
            if n.id != 0 && !seen.insert(n.id) {
                n.id = 0;
            }
        }
        self.assign_ids();
        let out: Vec<u32> = self.notes.iter().zip(&flags).filter(|(_, &s)| s).map(|(n, _)| n.id).collect();
        self.sort_notes();
        out
    }

    /// Clip-level operation (see `CLIP_*`).
    pub fn clip_op(&mut self, op: u32, a: f64, b: f64) -> i32 {
        self.ensure_ids();
        match op {
            CLIP_DUP_LOOP => {
                let (ls, le) = self.loop_bounds();
                let l = le - ls;
                if !(l > 0.0) {
                    return 0;
                }
                let copies: Vec<Note> = self.notes.iter().filter(|n| n.start >= ls - EPS && n.start < le - EPS).map(|n| Note { start: n.start + l, id: 0, ..*n }).collect();
                self.notes.retain(|n| !(n.start >= le - EPS && n.start < le + l - EPS));
                self.notes.extend(copies);
                self.loop_start = ls;
                self.loop_len = 2.0 * l;
                if self.length < le + l {
                    self.length = le + l;
                }
                self.touched();
                1
            }
            CLIP_CROP => {
                let (s0, e0) = if self.looped {
                    let (ls, le) = self.loop_bounds();
                    (ls, le)
                } else {
                    (self.start_mark.max(0.0), self.length)
                };
                if !(e0 > s0) {
                    return 0;
                }
                self.notes.retain(|n| n.start >= s0 - EPS && n.start < e0 - EPS);
                for n in &mut self.notes {
                    n.start = (n.start - s0).max(0.0);
                    n.len = n.len.min(e0 - s0 - n.start).max(1.0);
                }
                for p in &mut self.ctl {
                    p.tick = (p.tick - s0).max(0.0);
                }
                self.ctl.retain(|p| p.tick < e0 - s0);
                self.length = e0 - s0;
                self.start_mark = 0.0;
                self.loop_start = 0.0;
                self.loop_len = 0.0;
                self.touched();
                1
            }
            CLIP_CLEAR_RANGE => {
                let before = self.notes.len();
                self.notes.retain(|n| !(n.start >= a - EPS && n.start < b - EPS));
                self.touched();
                (before - self.notes.len()) as i32
            }
            CLIP_INSERT_TIME => {
                if !(a.is_finite() && b > 0.0) {
                    return 0;
                }
                for n in &mut self.notes {
                    if n.start >= a - EPS {
                        n.start += b;
                    }
                }
                for p in &mut self.ctl {
                    if p.tick >= a - EPS {
                        p.tick += b;
                    }
                }
                self.length += b;
                self.touched();
                1
            }
            CLIP_DELETE_TIME => {
                if !(a.is_finite() && b > a) {
                    return 0;
                }
                let d = b - a;
                self.notes.retain(|n| !(n.start >= a - EPS && n.start < b - EPS));
                for n in &mut self.notes {
                    if n.start >= b - EPS {
                        n.start -= d;
                    }
                }
                self.ctl.retain(|p| !(p.tick >= a && p.tick < b));
                for p in &mut self.ctl {
                    if p.tick >= b {
                        p.tick -= d;
                    }
                }
                self.length = (self.length - d).max(1.0);
                self.touched();
                1
            }
            _ => 0,
        }
    }

    /// Head (8 floats) then (start, length, pitch) rects of unmuted notes into `out`; returns the rect count.
    pub fn mini(&self, out: &mut [f32], max: usize) -> usize {
        if out.len() < 8 {
            return 0;
        }
        let (lo, hi) = self.pitch_range().map_or((-1.0, -1.0), |r| (r.0 as f32, r.1 as f32));
        let (ls, le) = self.loop_bounds();
        out[..8].copy_from_slice(&[lo, hi, self.length as f32, self.start_mark as f32, self.looped as u8 as f32, ls as f32, (le - ls) as f32, self.rev as f32]);
        let room = ((out.len() - 8) / 3).min(max);
        let mut k = 0;
        for n in self.notes.iter().filter(|n| !n.mute) {
            if k >= room {
                break;
            }
            out[8 + k * 3..8 + k * 3 + 3].copy_from_slice(&[n.start as f32, n.len as f32, n.pitch as f32]);
            k += 1;
        }
        k
    }
}

impl Session {
    /// A MIDI clip for editing, with note ids assigned; marks the arrangement as changed.
    pub fn mclip(&mut self, id: usize) -> Option<&mut MidiClip> {
        let c = self.midi_clip_mut(id)?;
        c.ensure_ids();
        Some(c)
    }

    pub fn midi_clip_prop(&self, id: usize, field: u32) -> f64 {
        let Some(Some(c)) = self.midi_clips.get(id) else { return -1.0 };
        if field == 15 {
            return self.tracks.iter().flat_map(|t| t.placements.iter()).filter(|p| p.clip == ClipRef::Midi(id as u32)).count() as f64;
        }
        c.prop(field)
    }

    /// Creates an empty looped MIDI clip of `length` placed at `start` on MIDI track `track`.
    pub fn create_midi_clip_on(&mut self, track: usize, start: f64, length: f64) -> i32 {
        if !(start.is_finite() && length > 0.0) || !self.tracks.get(track).is_some_and(|t| t.used && t.is_midi()) {
            return -1;
        }
        let ci = self.new_midi_clip(length, true);
        if ci < 0 {
            return -1;
        }
        let pid = self.add_placement(track, ClipRef::Midi(ci as u32), start, length, 0.0, false);
        if pid < 0 {
            self.midi_clips[ci as usize] = None;
        }
        pid
    }

    /// Copies notes (ids, or every note starting in [t0, t1) when `ids` is empty) to the note clipboard.
    pub fn midi_copy(&mut self, clip: usize, ids: &[u32], t0: f64, t1: f64) -> usize {
        let Some(c) = self.mclip(clip) else { return 0 };
        let mut v: Vec<Note> = if ids.is_empty() {
            c.notes.iter().filter(|n| n.start >= t0 - EPS && n.start < t1 - EPS).copied().collect()
        } else {
            c.notes.iter().filter(|n| ids.contains(&n.id)).copied().collect()
        };
        if v.is_empty() {
            return 0;
        }
        let origin = if t0.is_finite() { t0 } else { v.iter().fold(f64::INFINITY, |m, n| m.min(n.start)) };
        let end = if t1.is_finite() && t1 > origin { t1 } else { v.iter().fold(origin, |m, n| m.max(n.start + n.len)) };
        for n in &mut v {
            n.start -= origin;
            n.id = 0;
        }
        v.retain(|n| n.start >= -EPS);
        self.note_board = v;
        self.note_board_len = end - origin;
        self.note_board.len()
    }

    /// Pastes the note clipboard at `at` into `clip`; returns the new ids.
    pub fn midi_paste(&mut self, clip: usize, at: f64) -> Vec<u32> {
        if !at.is_finite() || self.note_board.is_empty() {
            return Vec::new();
        }
        let v: Vec<Note> = self.note_board.iter().map(|n| Note { start: (n.start + at).max(0.0), ..*n }).collect();
        let Some(c) = self.mclip(clip) else { return Vec::new() };
        c.add_notes(&v)
    }

    /// Clip-content tick a placement plays at the transport position, or -1.
    pub fn placement_playhead(&self, id: u32) -> f64 {
        if !self.playing {
            return -1.0;
        }
        let Some((_, p)) = self.placement(id) else { return -1.0 };
        let a = self.pos;
        if !(a >= p.start && a < p.end()) {
            return -1.0;
        }
        let u = a - p.start + p.offset;
        match p.clip {
            ClipRef::Midi(ci) => {
                let Some(Some(c)) = self.midi_clips.get(ci as usize) else { return -1.0 };
                let looped = (p.looped || c.looped) && c.length > 0.0;
                c.content_at(looped, u).unwrap_or(-1.0)
            }
            ClipRef::Audio(_) => u,
        }
    }

    /// Placement sounding on `track` at the transport position, or -1.
    pub fn track_playing(&self, track: usize) -> i32 {
        let Some(t) = self.tracks.get(track).filter(|t| t.used) else { return -1 };
        let a = self.pos;
        t.placements.iter().rev().find(|p| p.start <= a && a < p.end()).map_or(-1, |p| p.id as i32)
    }

    /// New MIDI clip from factory clip `index`; returns the clip id.
    pub fn factory_clip_new(&mut self, index: usize, transpose: i32) -> i32 {
        let Some(f) = crate::factory_clips::factory_clip(index) else { return -1 };
        const T32: f64 = PPQN / 8.0;
        let tr = if f.drum { 0 } else { transpose };
        let notes: Vec<Note> = f
            .notes
            .iter()
            .map(|n| Note::new(n.start as f64 * T32, (n.len.max(1) as f64) * T32, (f.root as i32 + n.off as i32 + tr).clamp(0, 127) as u8, n.vel.clamp(0.01, 1.0)))
            .collect();
        let length = f.len16.max(1) as f64 * PPQN / 4.0;
        let mut c = MidiClip { notes, length, looped: true, name: clip_name(f.name), ..Default::default() };
        c.sort_notes();
        c.assign_ids();
        Self::free_slot(&mut self.midi_clips, c)
    }

    /// Factory clip placed on MIDI track `track` at `start` (NaN = playhead); returns the placement id.
    pub fn factory_clip_place(&mut self, index: usize, transpose: i32, track: usize, start: f64) -> i32 {
        if !self.tracks.get(track).is_some_and(|t| t.used && t.is_midi()) {
            return -1;
        }
        let start = if start.is_finite() { start.max(0.0) } else { self.pos };
        let ci = self.factory_clip_new(index, transpose);
        if ci < 0 {
            return -1;
        }
        let len = self.midi_clips[ci as usize].as_ref().map_or(PPQN * 4.0, |c| c.length);
        let pid = self.add_placement(track, ClipRef::Midi(ci as u32), start, len, 0.0, false);
        if pid < 0 {
            self.midi_clips[ci as usize] = None;
        }
        pid
    }

    /// True for a clip of the drum bank.
    pub fn factory_clip_is_drum(index: usize) -> bool {
        crate::factory_clips::factory_clip(index).is_some_and(|f| f.drum)
    }

    pub fn track_is_midi(&self, track: usize) -> bool {
        self.tracks.get(track).is_some_and(|t| t.used && t.kind != TrackKind::Audio)
    }
}

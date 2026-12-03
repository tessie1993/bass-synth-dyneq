//! Track properties (name, colour, display order), duplicate / delete / reorder, returns and the
//! master bus, placement edge and copy operations, and time-range commands across tracks.

use super::clips::{clip_name, AudioClip, MidiClip};
use super::fxchain::FxChain;
use super::strip::Strip;
use super::{ClipRef, InstKind, Placement, Session, TrackKind, EPS, MASTER_ID, MAX_TRACKS, NUM_TRACK_TAPS, SEND_A};

/// Ids that carry a name and a colour: tracks, the two returns, the master bus.
pub const NUM_IDS: usize = MAX_TRACKS + 3;
pub const RETURN_A: usize = SEND_A;
pub const RETURN_B: usize = SEND_A + 1;
pub const TRACK_REC: usize = 16;

pub const KIND_MIDI: f32 = 3.0;
pub const KIND_AUDIO: f32 = 2.0;
pub const KIND_RETURN: f32 = 4.0;
pub const KIND_MASTER: f32 = 5.0;

pub struct Meta {
    pub names: Vec<String>,
    /// Palette index per id, -1 = by id.
    pub colors: Vec<i32>,
    /// Ordinary tracks in display order (may hold stale ids; see `display_order`).
    pub order: Vec<usize>,
    pub returns_shown: [bool; 2],
}

impl Meta {
    pub fn new() -> Self {
        Self { names: vec![String::new(); NUM_IDS], colors: vec![-1; NUM_IDS], order: vec![0], returns_shown: [true; 2] }
    }
}

impl Default for Meta {
    fn default() -> Self {
        Self::new()
    }
}

pub struct MasterBus {
    pub fx: FxChain,
    pub strip: Strip,
    pub peak: [f32; 2],
    pub loud: Option<Box<crate::loudness::LoudMeter>>,
}

impl MasterBus {
    pub fn new(sr: f32) -> Self {
        Self { fx: FxChain::new(sr), strip: Strip::default(), peak: [0.0; 2], loud: Some(Box::new(crate::loudness::LoudMeter::new(sr as f64))) }
    }

    /// True when the bus changes the signal.
    pub fn live(&self) -> bool {
        !self.strip.is_unity() || self.strip.mute || self.fx.live()
    }

    #[inline]
    pub fn process(&mut self, l: f32, r: f32, taps: &[[f32; 2]; NUM_TRACK_TAPS], bpm: f32, beats: f64, coef: f32) -> (f32, f32) {
        let g = self.strip.step(!self.strip.mute, coef);
        let (fl, fr) = if self.fx.live() { self.fx.process(l, r, taps, bpm, beats) } else { (l, r) };
        let (l, r) = (fl * g[0], fr * g[1]);
        self.peak[0] = self.peak[0].max(l.abs());
        self.peak[1] = self.peak[1].max(r.abs());
        if let Some(m) = &mut self.loud {
            m.push(l, r);
        }
        (l, r)
    }
}

/// A clip held by the time clipboard.
#[derive(Clone)]
pub enum BoardClip {
    Midi(MidiClip),
    Audio(AudioClip),
}

/// Copied time range: per row (selected track, in order) the placements relative to the range start.
#[derive(Clone, Default)]
pub struct TimeBoard {
    pub len: f64,
    pub rows: Vec<Vec<(Placement, BoardClip)>>,
    pub kinds: Vec<bool>,
}

pub const TIME_DELETE: u32 = 0;
pub const TIME_DELETE_SHIFT: u32 = 1;
pub const TIME_CUT: u32 = 2;
pub const TIME_CUT_SHIFT: u32 = 3;
pub const TIME_COPY: u32 = 4;
pub const TIME_PASTE: u32 = 5;
pub const TIME_PASTE_INSERT: u32 = 6;
pub const TIME_DUPLICATE: u32 = 7;
pub const TIME_INSERT_SILENCE: u32 = 8;
pub const TIME_SPLIT: u32 = 9;
pub const TIME_CROP: u32 = 10;
pub const TIME_CONSOLIDATE: u32 = 11;

/// What a time-range command did to the timeline of a set of tracks, for the automation hook.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TimeEdit {
    /// [a, b) removed, later material moved left by b - a.
    DeleteShift { a: f64, b: f64 },
    /// [a, b) cleared without moving anything.
    Clear { a: f64, b: f64 },
    /// `len` of silence inserted at `at`, later material moved right.
    Insert { at: f64, len: f64 },
    /// [a, b) copied to `to` (overwriting what was there).
    Copy { a: f64, b: f64, to: f64 },
}

impl Session {
    // ---- hooks for automation (filled in by the automation owner) ----

    /// Automation hook: the timeline of `tracks` was edited by `op`.
    pub fn automation_time_hook(&mut self, tracks: &[usize], op: TimeEdit) {
        self.auto_time_edit(tracks, op);
    }

    /// Automation hook: track `dst` was made as a copy of `src`.
    pub fn automation_track_copy_hook(&mut self, src: usize, dst: usize) {
        self.auto_copy_track(src as u32, dst as u32);
    }

    /// MIDI effect hook: track `dst` was made as a copy of `src` (copy the device chain).
    pub fn midifx_track_copy_hook(&mut self, src: usize, dst: usize) {
        if src == dst || src >= self.tracks.len() || dst >= self.tracks.len() {
            return;
        }
        let doc = self.tracks[src].mfx.to_doc();
        self.tracks[dst].mfx.assign(&doc);
    }

    /// Automation hook: track `id` was deleted.
    pub fn automation_track_removed_hook(&mut self, id: usize) {
        self.auto_track_removed(id as u32);
        self.takes_track_removed(id);
    }

    // ---- names, colours, order ----

    fn id_ok(&self, id: usize) -> bool {
        if id < MAX_TRACKS {
            return self.tracks[id].used;
        }
        id == RETURN_A && self.meta.returns_shown[0] || id == RETURN_B && self.meta.returns_shown[1] || id == MASTER_ID
    }

    pub fn display_order(&self) -> Vec<usize> {
        let mut out: Vec<usize> = Vec::with_capacity(MAX_TRACKS);
        for &i in &self.meta.order {
            if i < MAX_TRACKS && self.tracks[i].used && !out.contains(&i) {
                out.push(i);
            }
        }
        for i in 0..MAX_TRACKS {
            if self.tracks[i].used && !out.contains(&i) {
                out.push(i);
            }
        }
        out
    }

    fn inst_word(&self, id: usize) -> &'static str {
        let t = &self.tracks[id];
        if t.kind == TrackKind::Audio {
            return "AUDIO";
        }
        match t.inst {
            InstKind::Synth => "SYNTH",
            InstKind::Sampler => "SAMPLER",
            InstKind::DrumKit => "DRUM KIT",
            InstKind::PolySynth => "POLY SYNTH",
            InstKind::SimpleSampler => "SIMPLE SAMPLER",
            InstKind::None => "MIDI",
        }
    }

    pub fn track_name(&self, id: usize) -> String {
        if let Some(n) = self.meta.names.get(id).filter(|n| !n.is_empty()) {
            return n.clone();
        }
        match id {
            RETURN_A => "A RETURN".into(),
            RETURN_B => "B RETURN".into(),
            MASTER_ID => "MASTER".into(),
            i if i < MAX_TRACKS => {
                let pos = self.display_order().iter().position(|&x| x == i).unwrap_or(i);
                format!("{} {}", pos + 1, self.inst_word(i))
            }
            _ => String::new(),
        }
    }

    pub fn set_track_name(&mut self, id: usize, name: &str) -> bool {
        if !self.id_ok(id) {
            return false;
        }
        self.meta.names[id] = clip_name(name);
        true
    }

    pub fn track_color(&self, id: usize) -> i32 {
        match self.meta.colors.get(id) {
            Some(&c) if c >= 0 => c,
            _ => (id % 16) as i32,
        }
    }

    pub fn set_track_color(&mut self, id: usize, c: i32) -> bool {
        if !self.id_ok(id) {
            return false;
        }
        self.meta.colors[id] = c.clamp(-1, 255);
        true
    }

    /// Moves ordinary track `track` to display position `pos`.
    pub fn track_move(&mut self, track: usize, pos: usize) -> bool {
        if track >= MAX_TRACKS || !self.tracks[track].used {
            return false;
        }
        let mut o = self.display_order();
        let Some(i) = o.iter().position(|&x| x == track) else { return false };
        o.remove(i);
        o.insert(pos.min(o.len()), track);
        self.meta.order = o;
        true
    }

    pub fn track_position(&self, id: usize) -> i32 {
        if id < MAX_TRACKS {
            return self.display_order().iter().position(|&x| x == id).map_or(-1, |p| p as i32);
        }
        let n = self.display_order().len() as i32;
        match id {
            RETURN_A => n,
            RETURN_B => n + self.meta.returns_shown[0] as i32,
            MASTER_ID => n + self.meta.returns_shown.iter().filter(|&&s| s).count() as i32,
            _ => -1,
        }
    }

    /// Track list records (see `TRACK_REC`) in display order: tracks, shown returns, master.
    pub fn track_list(&self, out: &mut [f32]) -> usize {
        let mut ids = self.display_order();
        for (k, id) in [RETURN_A, RETURN_B].into_iter().enumerate() {
            if self.meta.returns_shown[k] {
                ids.push(id);
            }
        }
        ids.push(MASTER_ID);
        let mut n = 0;
        for (pos, &id) in ids.iter().enumerate() {
            let Some(o) = out.get_mut(n * TRACK_REC..(n + 1) * TRACK_REC) else { break };
            let (kind, inst, armed, frozen, main, live, places, strip) = if id < MAX_TRACKS {
                let t = &self.tracks[id];
                let audio = t.kind == TrackKind::Audio;
                (
                    if audio { KIND_AUDIO } else { KIND_MIDI },
                    if audio { -1.0 } else { t.inst as u8 as f32 },
                    t.armed,
                    t.frozen.is_some(),
                    id == 0,
                    t.fx.live(),
                    t.placements.len(),
                    t.strip.clone(),
                )
            } else if id == MASTER_ID {
                (KIND_MASTER, -1.0, false, false, false, self.master.fx.live(), 0, self.master.strip.clone())
            } else {
                let b = &self.sends[id - SEND_A];
                (KIND_RETURN, -1.0, false, false, false, b.fx.live(), 0, b.strip.clone())
            };
            o.copy_from_slice(&[
                id as f32,
                kind,
                inst,
                self.track_color(id) as f32,
                armed as u8 as f32,
                strip.mute as u8 as f32,
                strip.solo as u8 as f32,
                frozen as u8 as f32,
                main as u8 as f32,
                self.midifx_count(id) as f32,
                live as u8 as f32,
                (self.selected == id as i32) as u8 as f32,
                places as f32,
                strip.gain,
                strip.pan,
                pos as f32,
            ]);
            n += 1;
        }
        n
    }

    // ---- returns ----

    pub fn return_add(&mut self) -> i32 {
        let Some(k) = self.meta.returns_shown.iter().position(|&s| !s) else { return -1 };
        self.meta.returns_shown[k] = true;
        self.sends[k].fx.clear();
        self.sends[k].strip = Strip::default();
        (SEND_A + k) as i32
    }

    fn return_remove(&mut self, k: usize) -> bool {
        if !self.meta.returns_shown[k] {
            return false;
        }
        self.meta.returns_shown[k] = false;
        self.sends[k].fx.clear();
        for t in &mut self.tracks {
            t.strip.send[k] = 0.0;
        }
        self.meta.names[SEND_A + k].clear();
        true
    }

    /// Deletes a track (its clips no longer used anywhere are freed) or hides a return.
    pub fn delete_track(&mut self, id: usize) -> bool {
        if id == RETURN_A || id == RETURN_B {
            return self.return_remove(id - SEND_A);
        }
        let clips: Vec<ClipRef> = match self.tracks.get(id) {
            Some(t) if t.used => t.placements.iter().map(|p| p.clip).collect(),
            _ => return false,
        };
        if !self.remove_track(id) {
            return false;
        }
        for c in clips {
            let used = self.tracks.iter().any(|t| t.placements.iter().any(|p| p.clip == c));
            if !used {
                match c {
                    ClipRef::Midi(i) => {
                        if let Some(s) = self.midi_clips.get_mut(i as usize) {
                            *s = None;
                        }
                    }
                    ClipRef::Audio(i) => {
                        if let Some(s) = self.audio_clips.get_mut(i as usize) {
                            *s = None;
                        }
                    }
                }
            }
        }
        self.meta.names[id].clear();
        self.meta.colors[id] = -1;
        self.meta.order.retain(|&x| x != id);
        self.automation_track_removed_hook(id);
        true
    }

    // ---- duplicate ----

    /// Copy of a clip in a new slot.
    pub fn clone_clip(&mut self, c: ClipRef) -> Option<ClipRef> {
        let id = self.duplicate_clip(c);
        if id < 0 {
            return None;
        }
        Some(match c {
            ClipRef::Midi(_) => ClipRef::Midi(id as u32),
            ClipRef::Audio(_) => ClipRef::Audio(id as u32),
        })
    }

    /// Full copy of a track inserted after it; `main_patch` is the main synth patch when
    /// copying track 0. Returns the new id, -1 (no free track) or -2 (synth engine limit).
    pub fn duplicate_track(&mut self, src: usize, main_patch: Option<&str>) -> i32 {
        let Some(s) = self.tracks.get(src).filter(|t| t.used) else { return -1 };
        let (kind, inst) = (s.kind, s.inst);
        let dst = if kind == TrackKind::Audio { self.add_track(TrackKind::Audio) } else { self.add_midi_track(inst) };
        if dst < 0 {
            return dst;
        }
        let d = dst as usize;
        let bpm = if self.bpm > 0.0 { self.bpm as f32 } else { 120.0 };
        let diffs = super::store::chain_diffs(&self.tracks[src].fx);
        let strip = self.tracks[src].strip.clone();
        let smp_bytes = self.tracks[src].smp().map(|x| {
            let mut b = Vec::new();
            x.write(&mut b);
            b
        });
        let kit_bytes = self.tracks[src].kit().map(super::store::kit_export);
        let poly_bytes = self.tracks[src].poly().map(|x| {
            let mut b = Vec::new();
            x.write(&mut b);
            b
        });
        let ssmp_bytes = self.tracks[src].ssmp().map(|x| {
            let mut b = Vec::new();
            x.write(&mut b);
            b
        });
        let patch: Option<String> = if src == 0 { main_patch.map(str::to_string) } else { self.tracks[src].synth.as_ref().map(|e| e.export_patch()) };
        {
            let Self { tracks, pool, .. } = self;
            let t = &mut tracks[d];
            t.fx.assign(&diffs);
            t.strip = strip;
            if let (Some(b), Some(x)) = (smp_bytes, t.smp.as_deref_mut()) {
                let mut at = 0;
                x.read(&b, &mut at);
                x.prepare(pool, bpm);
            }
            if let (Some(b), Some(x)) = (poly_bytes, t.poly.as_deref_mut()) {
                x.read(&b, &mut 0);
            }
            if let (Some(b), Some(x)) = (ssmp_bytes, t.ssmp.as_deref_mut()) {
                x.read(&b, &mut 0, pool);
            }
            if let (Some(b), Some(k)) = (kit_bytes, t.kit.as_deref_mut()) {
                if let Some(kd) = super::store::kit_parse(&b) {
                    k.assign_doc(&kd);
                }
            }
            if let (Some(p), Some(e)) = (patch, t.synth.as_deref_mut()) {
                e.import_patch(&p);
                t.patch = None;
            }
        }
        let places: Vec<Placement> = self.tracks[src].placements.clone();
        for p in places {
            if let Some(c) = self.clone_clip(p.clip) {
                self.push_placement(d, Placement { clip: c, ..p });
            }
        }
        let name = format!("{} COPY", self.track_name(src));
        self.meta.names[d] = clip_name(&name);
        self.meta.colors[d] = self.meta.colors[src];
        let mut o = self.display_order();
        o.retain(|&x| x != d);
        let at = o.iter().position(|&x| x == src).map_or(o.len(), |p| p + 1);
        o.insert(at, d);
        self.meta.order = o;
        self.midifx_track_copy_hook(src, d);
        self.automation_track_copy_hook(src, d);
        self.jump = true;
        dst
    }

    // ---- placements ----

    /// Moves the left (edge 0) or right (edge 1) edge of a placement to `tick`.
    pub fn place_edge(&mut self, id: u32, edge: u32, tick: f64) -> bool {
        let Some((ti, p)) = self.placement(id) else { return false };
        if !tick.is_finite() {
            return false;
        }
        let mut q = p;
        if edge == 0 {
            let lo = (p.start - p.offset).max(0.0);
            let t = tick.max(lo).min(p.end() - 1.0);
            q.offset = p.offset + (t - p.start);
            q.start = t;
            q.length = p.end() - t;
        } else {
            let t = tick.max(p.start + 1.0);
            q.length = t - p.start;
            if let ClipRef::Midi(ci) = p.clip {
                if let Some(Some(c)) = self.midi_clips.get_mut(ci as usize) {
                    let need = q.offset + q.length + c.start_mark.max(0.0);
                    if !(p.looped || c.looped) && need > c.length {
                        c.length = need;
                        c.rev = c.rev.wrapping_add(1);
                    }
                }
            }
        }
        let pi = self.tracks[ti].placements.iter().position(|x| x.id == id).unwrap_or(0);
        self.tracks[ti].placements[pi] = q;
        self.tracks[ti].sort();
        self.jump = true;
        true
    }

    /// Copies a placement to `start` on `track`; `deep` gives the copy its own clip.
    pub fn place_copy(&mut self, id: u32, track: usize, start: f64, deep: bool) -> i32 {
        let Some((_, p)) = self.placement(id) else { return -1 };
        if !start.is_finite() {
            return -1;
        }
        let Some(dst) = self.tracks.get(track).filter(|t| t.used) else { return -1 };
        let ok = matches!((dst.kind, p.clip), (TrackKind::Audio, ClipRef::Audio(_)) | (TrackKind::Synth | TrackKind::Sampler | TrackKind::Midi, ClipRef::Midi(_)));
        if !ok {
            return -1;
        }
        let clip = if deep {
            match self.clone_clip(p.clip) {
                Some(c) => c,
                None => return -1,
            }
        } else {
            p.clip
        };
        self.push_placement(track, Placement { clip, start: start.max(0.0), ..p })
    }

    /// Duplicates placements as independent copies right after the span they cover together,
    /// replacing what lies there; returns the new ids in the order given.
    pub fn duplicate_placements(&mut self, ids: &[u32]) -> Vec<u32> {
        let ps: Vec<(usize, Placement)> = ids.iter().filter_map(|&id| self.placement(id)).collect();
        if ps.is_empty() {
            return Vec::new();
        }
        let lo = ps.iter().fold(f64::INFINITY, |m, (_, p)| m.min(p.start));
        let hi = ps.iter().fold(0.0_f64, |m, (_, p)| m.max(p.end()));
        let shift = hi - lo;
        let mut rows: Vec<usize> = ps.iter().map(|x| x.0).collect();
        rows.sort_unstable();
        rows.dedup();
        for &t in &rows {
            self.clear_range(t, hi, hi + shift);
        }
        let mut out = Vec::new();
        for (t, p) in ps {
            if let Some(c) = self.clone_clip(p.clip) {
                let id = self.push_placement(t, Placement { clip: c, start: p.start + shift, ..p });
                if id >= 0 {
                    out.push(id as u32);
                }
            }
        }
        self.automation_time_hook(&rows, TimeEdit::Copy { a: lo, b: hi, to: hi });
        out
    }

    // ---- time ranges ----

    /// Splits every placement of `track` crossing `t`; the right part gets its own clip.
    pub fn split_track_at(&mut self, track: usize, t: f64) {
        let ids: Vec<u32> = self.tracks[track].placements.iter().filter(|p| p.start < t - EPS && p.end() > t + EPS).map(|p| p.id).collect();
        for id in ids {
            let nid = self.split_placement(id, t);
            if nid < 0 {
                continue;
            }
            if let Some((ti, p)) = self.placement(nid as u32) {
                if let Some(c) = self.clone_clip(p.clip) {
                    if let Some(q) = self.tracks[ti].placements.iter_mut().find(|q| q.id == nid as u32) {
                        q.clip = c;
                    }
                }
            }
        }
    }

    /// Removes the material of `track` in [a, b) without moving anything else.
    pub fn clear_range(&mut self, track: usize, a: f64, b: f64) {
        if track >= MAX_TRACKS || !self.tracks[track].used || !(b > a) {
            return;
        }
        self.split_track_at(track, a);
        self.split_track_at(track, b);
        let t = &mut self.tracks[track];
        t.placements.retain(|p| !(p.start >= a - EPS && p.end() <= b + EPS));
        t.sort();
        self.jump = true;
    }

    pub(super) fn shift_from(&mut self, track: usize, from: f64, d: f64) {
        let t = &mut self.tracks[track];
        for p in &mut t.placements {
            if p.start >= from - EPS {
                p.start = (p.start + d).max(0.0);
            }
        }
        t.sort();
    }

    pub(super) fn copy_range(&mut self, tracks: &[usize], a: f64, b: f64) {
        let mut board = TimeBoard { len: b - a, rows: Vec::new(), kinds: Vec::new() };
        for &ti in tracks {
            let mut row = Vec::new();
            let Some(t) = self.tracks.get(ti).filter(|t| t.used) else {
                board.rows.push(row);
                board.kinds.push(false);
                continue;
            };
            for p in t.placements.iter().filter(|p| p.start < b - EPS && p.end() > a + EPS) {
                let (ns, ne) = (p.start.max(a), p.end().min(b));
                let q = Placement { start: ns - a, length: ne - ns, offset: p.offset + (ns - p.start), ..*p };
                let c = match p.clip {
                    ClipRef::Midi(i) => self.midi_clips.get(i as usize).cloned().flatten().map(BoardClip::Midi),
                    ClipRef::Audio(i) => self.audio_clips.get(i as usize).cloned().flatten().map(BoardClip::Audio),
                };
                if let Some(c) = c {
                    row.push((q, c));
                }
            }
            board.kinds.push(t.kind == TrackKind::Audio);
            board.rows.push(row);
        }
        self.time_board = board;
    }

    pub(super) fn paste_board(&mut self, tracks: &[usize], at: f64, insert: bool) -> bool {
        let board = self.time_board.clone();
        if board.rows.is_empty() || !(board.len > 0.0) {
            return false;
        }
        let rows: Vec<usize> = tracks.iter().copied().take(board.rows.len()).collect();
        for (k, &ti) in rows.iter().enumerate() {
            if ti >= MAX_TRACKS || !self.tracks[ti].used || (self.tracks[ti].kind == TrackKind::Audio) != board.kinds[k] {
                continue;
            }
            if insert {
                self.split_track_at(ti, at);
                self.shift_from(ti, at, board.len);
            } else {
                self.clear_range(ti, at, at + board.len);
            }
            for (p, c) in &board.rows[k] {
                let clip = match c {
                    BoardClip::Midi(m) => {
                        let i = Self::free_slot(&mut self.midi_clips, m.clone());
                        if i < 0 {
                            continue;
                        }
                        ClipRef::Midi(i as u32)
                    }
                    BoardClip::Audio(m) => {
                        let i = Self::free_slot(&mut self.audio_clips, m.clone());
                        if i < 0 {
                            continue;
                        }
                        ClipRef::Audio(i as u32)
                    }
                };
                self.push_placement(ti, Placement { clip, start: p.start + at, ..*p });
            }
        }
        self.jump = true;
        true
    }

    /// Time-range command over `tracks` (see `TIME_*`); returns 1, or for consolidate the
    /// number of placements made; 0 when nothing could be done.
    pub fn time_op(&mut self, tracks: &[usize], op: u32, a: f64, b: f64) -> i32 {
        if !a.is_finite() {
            return 0;
        }
        let a = a.max(0.0);
        let ranged = b.is_finite() && b > a;
        let tracks: Vec<usize> = tracks.iter().copied().filter(|&t| t < MAX_TRACKS && self.tracks[t].used).collect();
        if tracks.is_empty() {
            return 0;
        }
        match op {
            TIME_DELETE | TIME_CUT if ranged => {
                if op == TIME_CUT {
                    self.copy_range(&tracks, a, b);
                }
                for &t in &tracks {
                    self.clear_range(t, a, b);
                }
                self.automation_time_hook(&tracks, TimeEdit::Clear { a, b });
                1
            }
            TIME_DELETE_SHIFT | TIME_CUT_SHIFT if ranged => {
                if op == TIME_CUT_SHIFT {
                    self.copy_range(&tracks, a, b);
                }
                for &t in &tracks {
                    self.clear_range(t, a, b);
                    self.shift_from(t, b, a - b);
                }
                self.automation_time_hook(&tracks, TimeEdit::DeleteShift { a, b });
                1
            }
            TIME_COPY if ranged => {
                self.copy_range(&tracks, a, b);
                1
            }
            TIME_PASTE | TIME_PASTE_INSERT => {
                let len = self.time_board.len;
                let insert = op == TIME_PASTE_INSERT;
                if !self.paste_board(&tracks, a, insert) {
                    return 0;
                }
                if insert {
                    self.automation_time_hook(&tracks, TimeEdit::Insert { at: a, len });
                }
                1
            }
            TIME_DUPLICATE if ranged => {
                let keep = std::mem::take(&mut self.time_board);
                self.copy_range(&tracks, a, b);
                self.paste_board(&tracks, b, true);
                self.time_board = keep;
                self.automation_time_hook(&tracks, TimeEdit::Insert { at: b, len: b - a });
                self.automation_time_hook(&tracks, TimeEdit::Copy { a, b, to: b });
                1
            }
            TIME_INSERT_SILENCE if ranged => {
                for &t in &tracks {
                    self.split_track_at(t, a);
                    self.shift_from(t, a, b - a);
                }
                self.jump = true;
                self.automation_time_hook(&tracks, TimeEdit::Insert { at: a, len: b - a });
                1
            }
            TIME_SPLIT => {
                for &t in &tracks {
                    self.split_track_at(t, a);
                    if ranged {
                        self.split_track_at(t, b);
                    }
                }
                self.jump = true;
                1
            }
            TIME_CROP if ranged => {
                for &t in &tracks {
                    let tr = &mut self.tracks[t];
                    for p in tr.placements.iter_mut().filter(|p| p.start < b - EPS && p.end() > a + EPS) {
                        let (ns, ne) = (p.start.max(a), p.end().min(b));
                        p.offset += ns - p.start;
                        p.start = ns;
                        p.length = ne - ns;
                    }
                    tr.sort();
                }
                self.jump = true;
                1
            }
            TIME_CONSOLIDATE if ranged => {
                let mut n = 0;
                for &t in &tracks {
                    if self.consolidate(t, a, b) >= 0 {
                        n += 1;
                    }
                }
                n
            }
            _ => 0,
        }
    }
}

// Ported from SoundCraft (MIT OR Apache-2.0), crates/scraft-format/src/track.rs and crates/engine/src/cmd/track.rs
//! Take lanes and comping per track, clip groups, and their document section.
//!
//! A track plays its placements (the comp). Take lanes hold alternative placements that do not
//! play; a range of a lane can be promoted into the comp, which records the pick.

use super::{ClipRef, Placement, Session, TrackKind, EPS, MAX_TRACKS};

pub const MAX_TAKE_LANES: usize = 16;
pub const MAX_GROUPS: usize = 256;
pub const LANE_FIELDS: usize = 6;
const SECTION_MAGIC: &[u8; 4] = b"SCT1";

#[derive(Clone, Default, Debug)]
pub struct TrackTakes {
    pub lanes: Vec<Vec<Placement>>,
    /// Comp picks: [a, b) taken from lane.
    pub picks: Vec<(f64, f64, u32)>,
}

#[derive(Clone, Debug)]
pub struct Takes {
    pub tracks: Vec<TrackTakes>,
    pub groups: Vec<Vec<u32>>,
    pub rev: u32,
}

impl Default for Takes {
    fn default() -> Self {
        Self::new()
    }
}

impl Takes {
    pub fn new() -> Self {
        Self { tracks: vec![TrackTakes::default(); MAX_TRACKS], groups: Vec::new(), rev: 0 }
    }

    fn bump(&mut self) {
        self.rev = self.rev.wrapping_add(1);
    }
}

fn trimmed(p: &Placement, a: f64, b: f64) -> Option<Placement> {
    if !(p.start < b - EPS && p.end() > a + EPS) {
        return None;
    }
    let (ns, ne) = (p.start.max(a), p.end().min(b));
    Some(Placement { start: ns, length: ne - ns, offset: p.offset + (ns - p.start), ..*p })
}

fn cut_picks(picks: &mut Vec<(f64, f64, u32)>, a: f64, b: f64) {
    let mut out = Vec::with_capacity(picks.len() + 1);
    for &(x, y, l) in picks.iter() {
        if y <= a + EPS || x >= b - EPS {
            out.push((x, y, l));
            continue;
        }
        if x < a - EPS {
            out.push((x, a, l));
        }
        if y > b + EPS {
            out.push((b, y, l));
        }
    }
    *picks = out;
}

impl Session {
    fn takes_track_ok(&self, track: usize) -> bool {
        track < MAX_TRACKS && self.tracks[track].used
    }

    /// Whether any placement (comp or take lane) uses `c`.
    pub fn clip_referenced(&self, c: ClipRef) -> bool {
        self.tracks.iter().any(|t| t.used && t.placements.iter().any(|p| p.clip == c))
            || self.takes.tracks.iter().any(|t| t.lanes.iter().any(|l| l.iter().any(|p| p.clip == c)))
    }

    /// Frees `c` when no placement uses it any more.
    pub fn drop_clip_if_unused(&mut self, c: ClipRef) -> bool {
        if self.clip_referenced(c) {
            return false;
        }
        match c {
            ClipRef::Midi(i) => match self.midi_clips.get_mut(i as usize) {
                Some(s) if s.is_some() => *s = None,
                _ => return false,
            },
            ClipRef::Audio(i) => match self.audio_clips.get_mut(i as usize) {
                Some(s) if s.is_some() => *s = None,
                _ => return false,
            },
        }
        true
    }

    fn fresh_copy(&mut self, p: &Placement) -> Option<Placement> {
        let clip = self.clone_clip(p.clip)?;
        let id = self.next_pid;
        self.next_pid += 1;
        Some(Placement { id, clip, ..*p })
    }

    fn fresh_copies(&mut self, ps: &[Placement]) -> Option<Vec<Placement>> {
        let mut out = Vec::with_capacity(ps.len());
        for p in ps {
            match self.fresh_copy(p) {
                Some(q) => out.push(q),
                None => {
                    for q in out {
                        self.drop_clip_if_unused(q.clip);
                    }
                    return None;
                }
            }
        }
        Some(out)
    }

    pub fn take_lane_count(&self, track: usize) -> usize {
        self.takes.tracks.get(track).map_or(0, |t| t.lanes.len())
    }

    /// New take lane on `track`: a copy of the comp (`dup`), or the comp itself, which leaves
    /// the track empty. Returns the lane index or -1.
    pub fn take_lane_new(&mut self, track: usize, dup: bool) -> i32 {
        if !self.takes_track_ok(track) || self.takes.tracks[track].lanes.len() >= MAX_TAKE_LANES {
            return -1;
        }
        let lane = if dup {
            let main = self.tracks[track].placements.clone();
            match self.fresh_copies(&main) {
                Some(l) => l,
                None => return -1,
            }
        } else {
            let l = std::mem::take(&mut self.tracks[track].placements);
            self.tracks[track].sort();
            self.takes.tracks[track].picks.clear();
            self.jump = true;
            l
        };
        self.takes.tracks[track].lanes.push(lane);
        self.takes.bump();
        self.takes.tracks[track].lanes.len() as i32 - 1
    }

    /// Swaps the comp with take lane `lane` (the lane then holds the former comp).
    pub fn take_lane_select(&mut self, track: usize, lane: usize) -> bool {
        if !self.takes_track_ok(track) || lane >= self.take_lane_count(track) {
            return false;
        }
        let t = &mut self.tracks[track];
        std::mem::swap(&mut t.placements, &mut self.takes.tracks[track].lanes[lane]);
        t.sort();
        self.takes.tracks[track].picks.clear();
        self.takes.bump();
        self.jump = true;
        true
    }

    /// Deletes a take lane; clips only it used are freed.
    pub fn take_lane_remove(&mut self, track: usize, lane: usize) -> bool {
        if track >= MAX_TRACKS || lane >= self.take_lane_count(track) {
            return false;
        }
        let gone = self.takes.tracks[track].lanes.remove(lane);
        let tt = &mut self.takes.tracks[track];
        tt.picks.retain(|p| p.2 as usize != lane);
        for p in &mut tt.picks {
            if p.2 as usize > lane {
                p.2 -= 1;
            }
        }
        for p in gone {
            self.drop_clip_if_unused(p.clip);
        }
        self.takes.bump();
        true
    }

    /// Copies [a, b) of take lane `lane` into the comp, replacing what the comp had there.
    /// Returns the placements made, or -1.
    pub fn take_promote(&mut self, track: usize, lane: usize, a: f64, b: f64) -> i32 {
        if !self.takes_track_ok(track) || lane >= self.take_lane_count(track) || !(a.is_finite() && b.is_finite() && b > a) {
            return -1;
        }
        let a = a.max(0.0);
        let src: Vec<Placement> = self.takes.tracks[track].lanes[lane].iter().filter_map(|p| trimmed(p, a, b)).collect();
        let Some(copies) = self.fresh_copies(&src) else { return -1 };
        self.clear_range(track, a, b);
        let mut n = 0;
        for p in copies {
            if self.push_placement(track, p) >= 0 {
                n += 1;
            } else {
                self.drop_clip_if_unused(p.clip);
            }
        }
        let picks = &mut self.takes.tracks[track].picks;
        cut_picks(picks, a, b);
        picks.push((a, b, lane as u32));
        picks.sort_by(|x, y| x.0.total_cmp(&y.0));
        self.takes.bump();
        self.jump = true;
        n
    }

    /// Keeps the comp and deletes every take lane of `track`. Returns the lanes removed.
    pub fn take_flatten(&mut self, track: usize) -> usize {
        let n = self.take_lane_count(track);
        for l in (0..n).rev() {
            self.take_lane_remove(track, l);
        }
        if track < MAX_TRACKS {
            self.takes.tracks[track].picks.clear();
        }
        n
    }

    /// Copies (or moves, `mv`) [a, b) of the comps of `tracks` to a new take lane on each.
    /// Returns the lanes made.
    pub fn take_copy_to_lane(&mut self, tracks: &[usize], a: f64, b: f64, mv: bool) -> usize {
        if !(a.is_finite() && b.is_finite() && b > a) {
            return 0;
        }
        let mut made = 0;
        for &t in tracks {
            if !self.takes_track_ok(t) || self.takes.tracks[t].lanes.len() >= MAX_TAKE_LANES {
                continue;
            }
            let src: Vec<Placement> = self.tracks[t].placements.iter().filter_map(|p| trimmed(p, a, b)).collect();
            let Some(lane) = self.fresh_copies(&src) else { continue };
            if mv {
                self.clear_range(t, a, b);
                cut_picks(&mut self.takes.tracks[t].picks, a, b);
            }
            self.takes.tracks[t].lanes.push(lane);
            made += 1;
        }
        if made > 0 {
            self.takes.bump();
        }
        made
    }

    /// Placements of a take lane, `LANE_FIELDS` floats each: id, clip, start, length, offset, looped.
    pub fn take_lane_list(&self, track: usize, lane: usize, out: &mut [f32]) -> usize {
        let Some(l) = self.takes.tracks.get(track).and_then(|t| t.lanes.get(lane)) else { return 0 };
        let mut n = 0;
        for (p, o) in l.iter().zip(out.chunks_exact_mut(LANE_FIELDS)) {
            let c = match p.clip {
                ClipRef::Midi(c) | ClipRef::Audio(c) => c,
            };
            o.copy_from_slice(&[p.id as f32, c as f32, p.start as f32, p.length as f32, p.offset as f32, p.looped as u8 as f32]);
            n += 1;
        }
        n
    }

    /// Comp picks of `track`, 3 floats each: start, end, lane.
    pub fn take_picks(&self, track: usize, out: &mut [f32]) -> usize {
        let Some(t) = self.takes.tracks.get(track) else { return 0 };
        let mut n = 0;
        for (p, o) in t.picks.iter().zip(out.chunks_exact_mut(3)) {
            o.copy_from_slice(&[p.0 as f32, p.1 as f32, p.2 as f32]);
            n += 1;
        }
        n
    }

    /// Track deleted: its take lanes go with it.
    pub fn takes_track_removed(&mut self, track: usize) {
        if track >= MAX_TRACKS {
            return;
        }
        let lanes = std::mem::take(&mut self.takes.tracks[track]);
        for p in lanes.lanes.into_iter().flatten() {
            self.drop_clip_if_unused(p.clip);
        }
        self.takes.bump();
    }

    /// A loop pass of a recording ended: its take becomes a new lane and the take starts empty.
    pub(super) fn takes_keep_pass(&mut self, track: usize, placement: u32, clip: u32) {
        if track >= MAX_TRACKS || self.takes.tracks[track].lanes.len() >= MAX_TAKE_LANES {
            return;
        }
        let Some((_, p)) = self.placement(placement) else { return };
        let Some(q) = self.fresh_copy(&p) else { return };
        self.takes.tracks[track].lanes.push(vec![q]);
        if let Some(c) = self.midi_clips.get_mut(clip as usize).and_then(|c| c.as_mut()) {
            c.notes.clear();
            c.ctl.clear();
            c.rev = c.rev.wrapping_add(1);
        }
        self.takes.bump();
    }

    // ---- clip groups ----

    /// Groups placements so shifts and nudges move them together. Returns the group number (1..).
    pub fn clip_group(&mut self, ids: &[u32]) -> i32 {
        let mut ids: Vec<u32> = ids.iter().copied().filter(|&id| self.placement(id).is_some()).collect();
        ids.sort_unstable();
        ids.dedup();
        if ids.len() < 2 {
            return -1;
        }
        self.clip_ungroup(&ids);
        if self.takes.groups.len() >= MAX_GROUPS {
            return -1;
        }
        self.takes.groups.push(ids);
        self.takes.bump();
        self.takes.groups.len() as i32
    }

    /// Takes placements out of their groups; returns how many were grouped.
    pub fn clip_ungroup(&mut self, ids: &[u32]) -> usize {
        let mut n = 0;
        for g in &mut self.takes.groups {
            let before = g.len();
            g.retain(|x| !ids.contains(x));
            n += before - g.len();
        }
        self.takes.groups.retain(|g| g.len() >= 2);
        if n > 0 {
            self.takes.bump();
        }
        n
    }

    /// The placements grouped with `id` (itself included), in the comps.
    pub fn clip_group_members(&self, id: u32) -> Vec<u32> {
        match self.takes.groups.iter().find(|g| g.contains(&id)) {
            Some(g) => g.iter().copied().filter(|&x| self.placement(x).is_some()).collect(),
            None => vec![id],
        }
    }

    /// `ids` with every placement grouped with them.
    pub fn expand_groups(&self, ids: &[u32]) -> Vec<u32> {
        let mut out: Vec<u32> = Vec::with_capacity(ids.len());
        for &id in ids {
            for m in self.clip_group_members(id) {
                if !out.contains(&m) {
                    out.push(m);
                }
            }
        }
        out
    }

    // ---- document section ----

    /// Writes take lanes, picks, groups and automation modes (nothing when all are empty).
    pub fn takes_put(&self, out: &mut Vec<u8>) {
        let modes = &self.amodes.mode;
        let empty = self.takes.tracks.iter().all(|t| t.lanes.is_empty() && t.picks.is_empty()) && self.takes.groups.is_empty() && modes.iter().all(|&m| m == 0);
        if empty {
            return;
        }
        let start = out.len();
        out.push(1);
        out.extend_from_slice(&(modes.len() as u32).to_le_bytes());
        out.extend_from_slice(modes);
        let used: Vec<usize> = (0..MAX_TRACKS).filter(|&t| !self.takes.tracks[t].lanes.is_empty() || !self.takes.tracks[t].picks.is_empty()).collect();
        out.extend_from_slice(&(used.len() as u32).to_le_bytes());
        for t in used {
            let tt = &self.takes.tracks[t];
            out.extend_from_slice(&(t as u32).to_le_bytes());
            out.extend_from_slice(&(tt.lanes.len() as u32).to_le_bytes());
            for l in &tt.lanes {
                out.extend_from_slice(&(l.len() as u32).to_le_bytes());
                for p in l {
                    let (k, c) = match p.clip {
                        ClipRef::Midi(c) => (0u8, c),
                        ClipRef::Audio(c) => (1u8, c),
                    };
                    out.extend_from_slice(&p.id.to_le_bytes());
                    out.push(k);
                    out.extend_from_slice(&c.to_le_bytes());
                    for v in [p.start, p.length, p.offset] {
                        out.extend_from_slice(&v.to_le_bytes());
                    }
                    out.push(p.looped as u8);
                }
            }
            out.extend_from_slice(&(tt.picks.len() as u32).to_le_bytes());
            for &(a, b, l) in &tt.picks {
                out.extend_from_slice(&a.to_le_bytes());
                out.extend_from_slice(&b.to_le_bytes());
                out.extend_from_slice(&l.to_le_bytes());
            }
        }
        out.extend_from_slice(&(self.takes.groups.len() as u32).to_le_bytes());
        for g in &self.takes.groups {
            out.extend_from_slice(&(g.len() as u32).to_le_bytes());
            for id in g {
                out.extend_from_slice(&id.to_le_bytes());
            }
        }
        let len = (out.len() - start) as u32;
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(SECTION_MAGIC);
    }

    /// Reads the section written by `takes_put` (absent: no lanes, groups or modes).
    pub fn takes_from_doc(&mut self, doc: &[u8]) {
        self.takes = Takes::new();
        self.amodes.mode = [0; super::automation::MODE_IDS];
        let mut end = doc.len() - super::automation::tail_size(doc);
        end -= trailer_size(&doc[..end], b"BSC1");
        let Some(b) = section(&doc[..end]) else {
            self.takes.bump();
            return;
        };
        let _ = self.takes_parse(b);
        let next = self.takes.tracks.iter().flat_map(|t| t.lanes.iter().flatten()).map(|p| p.id + 1).max().unwrap_or(0);
        self.next_pid = self.next_pid.max(next);
        self.takes.bump();
    }

    fn takes_parse(&mut self, b: &[u8]) -> Option<()> {
        let mut i = 0usize;
        let mut take = |k: usize| -> Option<&[u8]> {
            let s = b.get(i..i.checked_add(k)?)?;
            i += k;
            Some(s)
        };
        let u32_ = |s: &[u8]| u32::from_le_bytes(s.try_into().unwrap_or([0; 4]));
        let f64_ = |s: &[u8]| f64::from_le_bytes(s.try_into().unwrap_or([0; 8]));
        if take(1)?[0] != 1 {
            return None;
        }
        let nm = u32_(take(4)?) as usize;
        let m = take(nm)?;
        for (d, &s) in self.amodes.mode.iter_mut().zip(m) {
            *d = if s <= super::automation::AM_TRIM { s } else { 0 };
        }
        let nt = u32_(take(4)?) as usize;
        if nt > MAX_TRACKS {
            return None;
        }
        for _ in 0..nt {
            let t = u32_(take(4)?) as usize;
            let nl = u32_(take(4)?) as usize;
            if t >= MAX_TRACKS || nl > MAX_TAKE_LANES {
                return None;
            }
            let audio = self.tracks[t].kind == TrackKind::Audio;
            let mut lanes = Vec::with_capacity(nl);
            for _ in 0..nl {
                let np = u32_(take(4)?) as usize;
                if np > super::MAX_PLACEMENTS {
                    return None;
                }
                let mut lane = Vec::with_capacity(np);
                for _ in 0..np {
                    let id = u32_(take(4)?);
                    let k = take(1)?[0];
                    let c = u32_(take(4)?);
                    let (start, length, offset) = (f64_(take(8)?), f64_(take(8)?), f64_(take(8)?));
                    let looped = take(1)?[0] != 0;
                    let clip = if k == 0 { ClipRef::Midi(c) } else { ClipRef::Audio(c) };
                    let ok = match clip {
                        ClipRef::Midi(c) => !audio && matches!(self.midi_clips.get(c as usize), Some(Some(_))),
                        ClipRef::Audio(c) => audio && matches!(self.audio_clips.get(c as usize), Some(Some(_))),
                    };
                    if ok && start.is_finite() && length.is_finite() && length > 0.0 && offset.is_finite() {
                        lane.push(Placement { id, clip, start: start.max(0.0), length, offset: offset.max(0.0), looped });
                    }
                }
                lanes.push(lane);
            }
            let np = u32_(take(4)?) as usize;
            let mut picks = Vec::with_capacity(np.min(4096));
            for _ in 0..np {
                let (a, b2, l) = (f64_(take(8)?), f64_(take(8)?), u32_(take(4)?));
                if a.is_finite() && b2.is_finite() && b2 > a && (l as usize) < nl {
                    picks.push((a, b2, l));
                }
            }
            self.takes.tracks[t] = TrackTakes { lanes, picks };
        }
        let ng = u32_(take(4)?) as usize;
        for _ in 0..ng.min(MAX_GROUPS) {
            let n = u32_(take(4)?) as usize;
            if n > super::MAX_PLACEMENTS {
                return None;
            }
            let mut g = Vec::with_capacity(n);
            for _ in 0..n {
                g.push(u32_(take(4)?));
            }
            if g.len() >= 2 {
                self.takes.groups.push(g);
            }
        }
        Some(())
    }
}

fn section(doc: &[u8]) -> Option<&[u8]> {
    let n = doc.len();
    if n < 8 || &doc[n - 4..] != SECTION_MAGIC {
        return None;
    }
    let len = u32::from_le_bytes(doc[n - 8..n - 4].try_into().ok()?) as usize;
    doc.get(n.checked_sub(8 + len)?..n - 8)
}

/// Bytes a [payload][len][tag] trailer takes at the end of `doc` (0 when absent).
fn trailer_size(doc: &[u8], tag: &[u8; 4]) -> usize {
    let n = doc.len();
    if n < 8 || &doc[n - 4..] != tag {
        return 0;
    }
    let len = u32::from_le_bytes([doc[n - 8], doc[n - 7], doc[n - 6], doc[n - 5]]) as usize;
    len.saturating_add(8).min(n)
}

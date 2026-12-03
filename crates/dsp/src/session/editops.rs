// Ported from SoundCraft (MIT OR Apache-2.0), crates/engine/src/edit.rs and crates/engine/src/cmd/edit.rs
//! Edit commands on placements: heal, trim to insertion, repeat, separate on grid, shift.

use super::tracks::TimeEdit;
use super::{ClipRef, Session, EPS, MAX_TRACKS};

pub const MAX_REPEATS: usize = 999;
pub const MAX_GRID_SPLITS: usize = 10_000;

impl Session {
    fn same_content(&self, a: ClipRef, b: ClipRef) -> bool {
        if a == b {
            return true;
        }
        match (a, b) {
            (ClipRef::Midi(x), ClipRef::Midi(y)) => match (self.midi_clips.get(x as usize), self.midi_clips.get(y as usize)) {
                (Some(Some(p)), Some(Some(q))) => format!("{p:?}") == format!("{q:?}"),
                _ => false,
            },
            (ClipRef::Audio(x), ClipRef::Audio(y)) => match (self.audio_clips.get(x as usize), self.audio_clips.get(y as usize)) {
                (Some(Some(p)), Some(Some(q))) => format!("{p:?}") == format!("{q:?}"),
                _ => false,
            },
            _ => false,
        }
    }

    /// Joins neighbouring placements in [a, b) that continue the same material. Returns joins.
    pub fn heal(&mut self, track: usize, a: f64, b: f64) -> usize {
        if track >= MAX_TRACKS || !self.tracks[track].used || !a.is_finite() {
            return 0;
        }
        let (a, b) = if b.is_finite() && b > a { (a, b) } else { (a - 1.0, a + 1.0) };
        let mut healed = 0;
        let mut i = 0;
        loop {
            let ps = &self.tracks[track].placements;
            if i + 1 >= ps.len() {
                break;
            }
            let (p, q) = (ps[i], ps[i + 1]);
            let ok = q.start >= p.end() - EPS
                && p.end() >= a - EPS
                && q.start <= b + EPS
                && p.looped == q.looped
                && (q.offset - (p.offset + q.start - p.start)).abs() < 1e-6
                && self.same_content(p.clip, q.clip);
            if !ok {
                i += 1;
                continue;
            }
            let t = &mut self.tracks[track];
            t.placements[i].length = q.end() - p.start;
            t.placements.remove(i + 1);
            t.sort();
            if p.clip != q.clip {
                self.drop_clip_if_unused(q.clip);
            }
            if let ClipRef::Midi(ci) = p.clip {
                if let Some(Some(c)) = self.midi_clips.get_mut(ci as usize) {
                    let need = p.offset + (q.end() - p.start) + c.start_mark.max(0.0);
                    if !(p.looped || c.looped) && need > c.length {
                        c.length = need;
                        c.rev = c.rev.wrapping_add(1);
                    }
                }
            }
            healed += 1;
        }
        if healed > 0 {
            self.jump = true;
        }
        healed
    }

    /// Trims the start (`start`) or end of placements of `tracks` that cross `at` to `at`.
    pub fn trim_to_insertion(&mut self, tracks: &[usize], at: f64, start: bool) -> usize {
        let mut n = 0;
        for &t in tracks {
            if t >= MAX_TRACKS || !self.tracks[t].used {
                continue;
            }
            let tr = &mut self.tracks[t];
            for p in tr.placements.iter_mut().filter(|p| at > p.start + EPS && at < p.end() - EPS) {
                if start {
                    p.offset += at - p.start;
                    p.length = p.end() - at;
                    p.start = at;
                } else {
                    p.length = at - p.start;
                }
                n += 1;
            }
            tr.sort();
        }
        if n > 0 {
            self.jump = true;
        }
        n
    }

    /// Copies [a, b) of `tracks` `count` times right after it, replacing what lies there.
    pub fn repeat_range(&mut self, tracks: &[usize], a: f64, b: f64, count: usize) -> usize {
        if !(a.is_finite() && b.is_finite() && b > a) || count == 0 {
            return 0;
        }
        let tracks: Vec<usize> = tracks.iter().copied().filter(|&t| t < MAX_TRACKS && self.tracks[t].used).collect();
        if tracks.is_empty() {
            return 0;
        }
        let keep = std::mem::take(&mut self.time_board);
        self.copy_range(&tracks, a, b);
        let len = b - a;
        let count = count.min(MAX_REPEATS);
        for k in 1..=count {
            self.paste_board(&tracks, a + len * k as f64, false);
            self.automation_time_hook(&tracks, TimeEdit::Copy { a, b, to: a + len * k as f64 });
        }
        self.time_board = keep;
        count
    }

    /// Splits `tracks` at every multiple of `grid` in [a, b]. Returns the grid lines used.
    pub fn separate_on_grid(&mut self, tracks: &[usize], a: f64, b: f64, grid: f64) -> usize {
        if !(a.is_finite() && b.is_finite() && b > a && grid.is_finite() && grid >= 1.0) {
            return 0;
        }
        let first = (a / grid).ceil() as i64;
        let last = (b / grid).floor() as i64;
        if last < first || (last - first) as usize >= MAX_GRID_SPLITS {
            return 0;
        }
        for &t in tracks {
            if t >= MAX_TRACKS || !self.tracks[t].used {
                continue;
            }
            for k in first..=last {
                self.split_track_at(t, k as f64 * grid);
            }
        }
        self.jump = true;
        (last - first + 1) as usize
    }

    /// Moves placements (and those grouped with them) by `delta` ticks, replacing what they
    /// land on. Returns the placements moved.
    pub fn shift_placements(&mut self, ids: &[u32], delta: f64) -> usize {
        if !delta.is_finite() {
            return 0;
        }
        let ids = self.expand_groups(ids);
        let mut moving = Vec::new();
        for id in &ids {
            if let Some((t, p)) = self.placement(*id) {
                moving.push((t, p));
            }
        }
        if moving.is_empty() {
            return 0;
        }
        let lo = moving.iter().fold(f64::INFINITY, |m, (_, p)| m.min(p.start));
        let d = delta.max(-lo);
        for (t, p) in &moving {
            self.tracks[*t].placements.retain(|q| q.id != p.id);
        }
        for (t, p) in &moving {
            self.clear_range(*t, p.start + d, p.end() + d);
        }
        for (t, p) in &moving {
            let mut q = *p;
            q.start += d;
            self.tracks[*t].placements.push(q);
        }
        for t in 0..MAX_TRACKS {
            self.tracks[t].sort();
        }
        self.jump = true;
        moving.len()
    }
}

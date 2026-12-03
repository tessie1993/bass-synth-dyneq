//! Clip tools: split, duplicate, consolidate, quantise, transpose, reverse and unfreeze.

use super::clips::{MidiClip, Note};
use super::pool::MAX_SAMPLE_FRAMES;
use super::{ClipRef, Placement, Session, TrackKind, EPS, MAX_PLACEMENTS, PPQN};

impl Session {
    pub(super) fn push_placement(&mut self, track: usize, mut p: Placement) -> i32 {
        let total: usize = self.tracks.iter().map(|t| t.placements.len()).sum();
        if total >= MAX_PLACEMENTS {
            return -1;
        }
        p.id = self.next_pid;
        self.next_pid += 1;
        self.tracks[track].placements.push(p);
        self.tracks[track].sort();
        self.jump = true;
        p.id as i32
    }

    /// Splits a placement at `tick`; the right part becomes a new placement (its id is returned).
    pub fn split_placement(&mut self, id: u32, tick: f64) -> i32 {
        let Some((ti, pi)) = self.find_placement(id) else { return -1 };
        let p = self.tracks[ti].placements[pi];
        if !(tick > p.start + EPS && tick < p.end() - EPS) {
            return -1;
        }
        let right = Placement { start: tick, length: p.end() - tick, offset: p.offset + (tick - p.start), ..p };
        let nid = self.push_placement(ti, right);
        if nid < 0 {
            return -1;
        }
        if let Some((ti, pi)) = self.find_placement(id) {
            self.tracks[ti].placements[pi].length = tick - p.start;
            self.tracks[ti].sort();
        }
        nid
    }

    /// Copies a placement to `start` (NaN: right after it) on the same track; returns the new id.
    pub fn duplicate_placement(&mut self, id: u32, start: f64) -> i32 {
        let Some((ti, pi)) = self.find_placement(id) else { return -1 };
        let p = self.tracks[ti].placements[pi];
        let start = if start.is_finite() { start.max(0.0) } else { p.end() };
        self.push_placement(ti, Placement { start, ..p })
    }

    /// Deep copy of a clip; returns the new clip id of the same kind.
    pub fn duplicate_clip(&mut self, clip: ClipRef) -> i32 {
        match clip {
            ClipRef::Midi(i) => match self.midi_clips.get(i as usize).cloned().flatten() {
                Some(c) => Self::free_slot(&mut self.midi_clips, c),
                None => -1,
            },
            ClipRef::Audio(i) => match self.audio_clips.get(i as usize).cloned().flatten() {
                Some(c) => Self::free_slot(&mut self.audio_clips, c),
                None => -1,
            },
        }
    }

    /// Notes a MIDI placement plays in [wa, wb), relative to `origin`, cut at the placement end.
    pub(super) fn placement_notes(p: &Placement, c: &MidiClip, wa: f64, wb: f64, origin: f64, out: &mut Vec<Note>) {
        let base = p.start - p.offset;
        let looped = (p.looped || c.looped) && c.length > 0.0;
        let (la, lb) = (wa.max(p.start) - base, wb.min(p.end()) - base);
        c.segments(looped, la, lb, |off, ca, cb, cs, ce| {
            for n in &c.notes[c.first_at(ca.max(cs) - EPS)..] {
                if n.start >= cb - EPS || n.start >= ce {
                    break;
                }
                let s = base + off + n.start;
                let e = (s + n.len).min(wb).min(p.end()).min(base + off + ce);
                if e > s {
                    out.push(Note { start: s - origin, len: e - s, id: 0, ..*n });
                }
            }
        });
    }

    /// Merges the placements of `track` that overlap [start, end) into one new clip placed at
    /// `start`. MIDI tracks get a MIDI clip; audio tracks get the audio rendered into a new pool
    /// sample (warped, so it follows the tempo). Returns the new placement id.
    pub fn consolidate(&mut self, track: usize, start: f64, end: f64) -> i32 {
        if !(start.is_finite() && end.is_finite() && end > start) {
            return -1;
        }
        let Some(t) = self.tracks.get(track).filter(|t| t.used) else { return -1 };
        let hit: Vec<Placement> = t.placements.iter().copied().filter(|p| p.start < end - EPS && p.end() > start + EPS).collect();
        if hit.is_empty() {
            return -1;
        }
        let kind = t.kind;
        let clip = if kind == TrackKind::Audio {
            let bpm = if self.bpm > 0.0 { self.bpm } else { 120.0 };
            let tps = bpm / 60.0 * PPQN / self.sr as f64;
            let frames = (((end - start) / tps).ceil() as usize).min(MAX_SAMPLE_FRAMES);
            let id = self.pool.alloc(frames.max(1), 2, self.sr);
            if id < 0 {
                return -1;
            }
            let mut ch = [vec![0.0_f32; frames], vec![0.0_f32; frames]];
            let saved = self.tracks[track].play;
            {
                let Self { tracks, audio_clips, pool, .. } = self;
                let t = &mut tracks[track];
                let keep = std::mem::take(&mut t.placements);
                t.placements = hit.clone();
                t.sort();
                for i in 0..frames {
                    let (l, r) = Self::render_audio(t, audio_clips, pool, start + i as f64 * tps, bpm, None);
                    ch[0][i] = l;
                    ch[1][i] = r;
                }
                t.placements = keep;
                t.sort();
            }
            self.tracks[track].play = saved;
            self.pool.write(id as usize, 0, 0, &ch[0]);
            self.pool.write(id as usize, 1, 0, &ch[1]);
            let ci = self.new_audio_clip(id);
            if ci < 0 {
                self.pool.free(id as usize);
                return -1;
            }
            self.set_warp(ci as usize, true, bpm);
            if let Some(c) = self.audio_clip_mut(ci as usize) {
                c.mode = super::clips::WarpMode::RePitch;
            }
            ClipRef::Audio(ci as u32)
        } else {
            let mut notes = Vec::new();
            for p in &hit {
                let ClipRef::Midi(ci) = p.clip else { continue };
                let Some(Some(c)) = self.midi_clips.get(ci as usize) else { continue };
                Self::placement_notes(p, c, p.start.max(start), p.end().min(end), start, &mut notes);
            }
            notes.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.pitch.cmp(&b.pitch)));
            let ci = Self::free_slot(&mut self.midi_clips, MidiClip { notes, length: end - start, looped: false, ..Default::default() });
            if ci < 0 {
                return -1;
            }
            ClipRef::Midi(ci as u32)
        };
        let ids: Vec<u32> = hit.iter().map(|p| p.id).collect();
        self.tracks[track].placements.retain(|p| !ids.contains(&p.id));
        self.tracks[track].sort();
        self.push_placement(track, Placement { id: 0, clip, start, length: end - start, offset: 0.0, looped: false })
    }

    /// Moves note starts toward a grid of `grid` ticks by `amount` (0..1); `swing` (0..1) delays
    /// every second grid line by up to a third of the grid. Returns the notes moved.
    pub fn quantize_midi(&mut self, clip: usize, grid: f64, amount: f64, swing: f64) -> usize {
        if !(grid.is_finite() && grid >= 1.0 && amount.is_finite() && swing.is_finite()) {
            return 0;
        }
        let (amount, swing) = (amount.clamp(0.0, 1.0), swing.clamp(0.0, 1.0));
        let Some(c) = self.midi_clip_mut(clip) else { return 0 };
        let mut moved = 0;
        for n in &mut c.notes {
            let k = (n.start / grid).round();
            let mut target = k * grid;
            if (k as i64).rem_euclid(2) == 1 {
                target += swing * grid / 3.0;
            }
            let s = (n.start + (target - n.start) * amount).max(0.0);
            if s != n.start {
                n.start = s;
                moved += 1;
            }
        }
        c.notes.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.pitch.cmp(&b.pitch)));
        moved
    }

    /// Transposes every note of a MIDI clip by `semis`, clamped to 0..127.
    pub fn transpose_midi(&mut self, clip: usize, semis: i32) -> bool {
        let Some(c) = self.midi_clip_mut(clip) else { return false };
        for n in &mut c.notes {
            n.pitch = (n.pitch as i32 + semis).clamp(0, 127) as u8;
        }
        c.notes.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.pitch.cmp(&b.pitch)));
        true
    }

    /// Reverses frames [a, b) of an audio clip's sample into a new pool sample the clip then
    /// uses (other clips keep the original). Returns the new sample id.
    pub fn reverse_region(&mut self, clip: usize, a: f64, b: f64) -> i32 {
        let Some(Some(c)) = self.audio_clips.get(clip) else { return -1 };
        let Some(s) = self.pool.get(c.sample) else { return -1 };
        let n = s.frames();
        let lo = (a.max(0.0) as usize).min(n);
        let hi = (b.max(0.0) as usize).min(n);
        if hi <= lo + 1 {
            return -1;
        }
        let stereo = s.stereo;
        let rate = s.rate;
        let mut ch: Vec<Vec<f32>> = (0..if stereo { 2 } else { 1 }).map(|k| s.ch[k].clone()).collect();
        for d in &mut ch {
            d[lo..hi].reverse();
        }
        let id = self.pool.alloc(n, ch.len(), rate);
        if id < 0 {
            return -1;
        }
        for (k, d) in ch.iter().enumerate() {
            self.pool.write(id as usize, k, 0, d);
        }
        if let Some(c) = self.audio_clip_mut(clip) {
            c.sample = id;
            if c.warp {
                c.rebuild_slices();
            }
        }
        id
    }

    /// End tick of a track's last placement (or of the whole arrangement for `None`).
    pub fn arrangement_end(&self, track: Option<usize>) -> f64 {
        self.tracks
            .iter()
            .enumerate()
            .filter(|(i, t)| t.used && track.map_or(true, |k| k == *i))
            .flat_map(|(_, t)| t.placements.iter().map(|p| p.end()))
            .fold(0.0, f64::max)
    }

    /// Unfreezes a track: its instrument and inserts run again; the bounce sample is freed.
    pub fn unfreeze(&mut self, track: usize) -> bool {
        let Some(t) = self.tracks.get_mut(track).filter(|t| t.used) else { return false };
        let Some(f) = t.frozen.take() else { return false };
        self.pool.free(f.sample as usize);
        self.jump = true;
        true
    }
}

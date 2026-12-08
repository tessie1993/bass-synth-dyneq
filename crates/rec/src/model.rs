//! The page-side document: sources (descriptions of stored audio, never the samples), clips that
//! window them, tracks of non-overlapping clips and the project. Time is in whole frames.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::{
    BLOCK_FRAMES, CLIP_GAIN_MAX_DB, CLIP_GAIN_MIN_DB, EDGE_FADE, MAX_CLIPS, MAX_SECONDS, MAX_TRACKS, SUM_PER_BLOCK,
    TRACK_GAIN_MAX_DB, TRACK_GAIN_MIN_DB,
};

pub const BLOCK: i64 = BLOCK_FRAMES as i64;
/// i16 values of one block's summaries: (min, max, rms) per entry.
pub const SUM_VALUES: usize = SUM_PER_BLOCK * 3;
pub const COLOURS: u32 = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockState {
    Present,
    /// Left and right are identical and stored once.
    Mono,
    /// Released by "free unused audio"; no clip may cover it again.
    Freed,
}

/// Ids of sources that died, for the page to forward to the worklet and the worker.
pub type FreedList = Rc<RefCell<Vec<u32>>>;

pub fn blocks_for(frames: i64) -> usize {
    ((frames.max(0) + BLOCK - 1) / BLOCK) as usize
}

pub fn next_id(ids: &mut u32) -> u32 {
    let id = *ids;
    *ids += 1;
    id
}

fn bound(v: i64, lo: i64, hi: i64) -> i64 {
    v.max(lo).min(hi)
}

#[derive(Debug)]
pub struct Source {
    pub id: u32,
    pub channels: u32,
    pub frames: i64,
    pub summaries: Vec<i16>,
    // Block release is the one change allowed after the source is shared.
    blocks: Vec<Cell<BlockState>>,
    freed: FreedList,
}

impl Source {
    pub fn new(id: u32, channels: u32, frames: i64, freed: &FreedList) -> Self {
        let frames = frames.max(0);
        let n = blocks_for(frames);
        Self {
            id,
            channels: channels.clamp(1, 2),
            frames,
            summaries: vec![0; n * SUM_VALUES],
            blocks: (0..n).map(|_| Cell::new(BlockState::Present)).collect(),
            freed: Rc::clone(freed),
        }
    }

    pub fn block_count(&self) -> usize {
        self.blocks.len()
    }

    pub fn block(&self, i: usize) -> BlockState {
        self.blocks.get(i).map_or(BlockState::Freed, |c| c.get())
    }

    /// While a take grows or ends: the exact length, blocks and summaries follow it.
    pub fn set_frames(&mut self, frames: i64) {
        self.frames = frames.max(0);
        let n = blocks_for(self.frames);
        self.blocks.truncate(n);
        while self.blocks.len() < n {
            self.blocks.push(Cell::new(BlockState::Present));
        }
        self.summaries.resize(n * SUM_VALUES, 0);
    }

    /// Fills one block's state and summaries while the source is built.
    pub fn set_block(&mut self, i: usize, state: BlockState, sums: &[i16]) -> bool {
        if i >= self.blocks.len() {
            return false;
        }
        self.blocks[i].set(state);
        let at = i * SUM_VALUES;
        let n = sums.len().min(SUM_VALUES);
        self.summaries[at..at + n].copy_from_slice(&sums[..n]);
        true
    }

    pub fn summary(&self, i: usize) -> &[i16] {
        let at = (i * SUM_VALUES).min(self.summaries.len());
        let end = (at + SUM_VALUES).min(self.summaries.len());
        &self.summaries[at..end]
    }

    pub fn free_blocks(&self, from: usize, to: usize) {
        for b in self.blocks.iter().take(to).skip(from) {
            b.set(BlockState::Freed);
        }
    }

    pub fn window_ok(&self, off: i64, len: i64) -> bool {
        if off < 0 || len <= 0 || off + len > self.frames {
            return false;
        }
        let first = (off / BLOCK) as usize;
        let last = ((off + len - 1) / BLOCK) as usize;
        (first..=last).all(|b| self.block(b) != BlockState::Freed)
    }

    /// The largest hole-free source range [lo, hi) around a window: how far trims may reach.
    pub fn span(&self, off: i64, len: i64) -> (i64, i64) {
        let off = bound(off, 0, self.frames);
        let last = bound(off + len.max(1) - 1, 0, (self.frames - 1).max(0));
        let mut lo = (off / BLOCK) as usize;
        while lo > 0 && self.block(lo - 1) != BlockState::Freed {
            lo -= 1;
        }
        let mut hi = (last / BLOCK) as usize + 1;
        while hi < self.blocks.len() && self.block(hi) != BlockState::Freed {
            hi += 1;
        }
        (
            (lo as i64 * BLOCK).min(self.frames),
            (hi as i64 * BLOCK).min(self.frames),
        )
    }
}

impl Drop for Source {
    fn drop(&mut self) {
        self.freed.borrow_mut().push(self.id);
    }
}

#[derive(Clone, Debug)]
pub struct Clip {
    pub id: u32,
    pub source: Rc<Source>,
    pub start: i64,
    pub len: i64,
    pub src_off: i64,
    pub gain_db: f32,
    pub fade_in: i64,
    pub fade_out: i64,
    pub reverse: bool,
}

impl PartialEq for Clip {
    fn eq(&self, o: &Self) -> bool {
        self.id == o.id
            && Rc::ptr_eq(&self.source, &o.source)
            && self.start == o.start
            && self.len == o.len
            && self.src_off == o.src_off
            && self.gain_db == o.gain_db
            && self.fade_in == o.fade_in
            && self.fade_out == o.fade_out
            && self.reverse == o.reverse
    }
}

impl Clip {
    /// The whole source at `start`, as a take or import lands: no fades, unity gain.
    pub fn new(id: u32, source: Rc<Source>, start: i64) -> Self {
        let len = source.frames;
        Self::window(id, source, start, 0, len)
    }

    pub fn window(id: u32, source: Rc<Source>, start: i64, src_off: i64, len: i64) -> Self {
        Self {
            id,
            source,
            start,
            len,
            src_off,
            gain_db: 0.0,
            fade_in: 0,
            fade_out: 0,
            reverse: false,
        }
    }

    pub fn end(&self) -> i64 {
        self.start + self.len
    }

    /// Source frame read at clip frame `k`.
    pub fn source_frame(&self, k: i64) -> i64 {
        if self.reverse {
            self.src_off + self.len - 1 - k
        } else {
            self.src_off + k
        }
    }

    pub fn clamp_fades(&mut self) {
        let h = (self.len / 2).max(0);
        self.fade_in = bound(self.fade_in, 0, h);
        self.fade_out = bound(self.fade_out, 0, h);
    }

    pub fn set_gain_db(&mut self, db: f32) {
        self.gain_db = if db.is_finite() {
            db.clamp(CLIP_GAIN_MIN_DB, CLIP_GAIN_MAX_DB)
        } else {
            0.0
        };
    }

    pub fn valid(&self) -> bool {
        let h = self.len / 2;
        self.len > 0
            && self.start >= 0
            && self.source.window_ok(self.src_off, self.len)
            && (0..=h).contains(&self.fade_in)
            && (0..=h).contains(&self.fade_out)
            && self.gain_db.is_finite()
    }

    /// The part of the clip inside timeline [from, to), reading the same source frames it read
    /// there. Edges that were cut get the default edge fade.
    pub fn slice(&self, from: i64, to: i64) -> Clip {
        let from = bound(from, self.start, self.end());
        let to = bound(to, from, self.end());
        let src_off = if self.reverse {
            self.src_off + (self.end() - to)
        } else {
            self.src_off + (from - self.start)
        };
        let mut c = Clip {
            start: from,
            len: to - from,
            src_off,
            fade_in: if from == self.start { self.fade_in } else { EDGE_FADE },
            fade_out: if to == self.end() { self.fade_out } else { EDGE_FADE },
            ..self.clone()
        };
        c.clamp_fades();
        c
    }

    /// Source blocks the window touches: [first, last + 1).
    pub fn blocks(&self) -> (usize, usize) {
        if self.len <= 0 {
            return (0, 0);
        }
        let first = (self.src_off.max(0) / BLOCK) as usize;
        let last = ((self.src_off + self.len - 1).max(0) / BLOCK) as usize;
        (first, last + 1)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub id: u32,
    pub name: String,
    pub gain_db: f32,
    pub pan: f32,
    pub mute: bool,
    pub solo: bool,
    pub arm: bool,
    pub colour: u32,
    pub(crate) clips: Vec<Clip>,
}

impl Track {
    pub fn new(id: u32, name: String) -> Self {
        Self {
            id,
            name,
            gain_db: 0.0,
            pan: 0.0,
            mute: false,
            solo: false,
            arm: false,
            colour: 0,
            clips: Vec::new(),
        }
    }

    pub fn clips(&self) -> &[Clip] {
        &self.clips
    }

    pub fn index_of(&self, id: u32) -> Option<usize> {
        self.clips.iter().position(|c| c.id == id)
    }

    pub fn clip(&self, id: u32) -> Option<&Clip> {
        self.clips.iter().find(|c| c.id == id)
    }

    pub fn end(&self) -> i64 {
        self.clips.last().map_or(0, |c| c.end())
    }

    pub fn is_empty_in(&self, from: i64, to: i64) -> bool {
        !self.clips.iter().any(|c| c.end() > from && c.start < to)
    }

    pub fn set_gain_db(&mut self, db: f32) {
        if db.is_finite() {
            self.gain_db = db.clamp(TRACK_GAIN_MIN_DB, TRACK_GAIN_MAX_DB);
        }
    }

    pub fn set_pan(&mut self, pan: f32) {
        if pan.is_finite() {
            self.pan = pan.clamp(-1.0, 1.0);
        }
    }

    // The clip list with timeline [s, e) emptied: covered clips trimmed, split or removed.
    fn cut_out(&self, s: i64, e: i64, ids: &mut u32) -> Vec<Clip> {
        let mut out = Vec::with_capacity(self.clips.len() + 1);
        for c in &self.clips {
            if c.end() <= s || c.start >= e {
                out.push(c.clone());
                continue;
            }
            let keep_left = c.start < s;
            if keep_left {
                out.push(c.slice(c.start, s));
            }
            if c.end() > e {
                let mut r = c.slice(e, c.end());
                if keep_left {
                    r.id = next_id(ids);
                }
                out.push(r);
            }
        }
        out
    }

    /// The one placement rule: whatever the clip covers is trimmed, split or removed, then the
    /// clip is inserted. Refused (track unchanged) when the clip is not valid or the track is full.
    pub fn place(&mut self, clip: Clip, ids: &mut u32) -> bool {
        let mut clip = clip;
        clip.clamp_fades();
        if !clip.valid() {
            return false;
        }
        let mut out = self.cut_out(clip.start, clip.end(), ids);
        if out.len() >= MAX_CLIPS {
            return false;
        }
        let at = out.partition_point(|c| c.start < clip.start);
        out.insert(at, clip);
        self.clips = out;
        true
    }

    /// Empties timeline [from, to); returns whether anything was there.
    pub fn clear_range(&mut self, from: i64, to: i64, ids: &mut u32) -> bool {
        if from >= to {
            return false;
        }
        let out = self.cut_out(from, to, ids);
        if out.len() > MAX_CLIPS || out == self.clips {
            return false;
        }
        self.clips = out;
        true
    }

    pub fn remove(&mut self, id: u32) -> Option<Clip> {
        let i = self.index_of(id)?;
        Some(self.clips.remove(i))
    }

    /// Splits clip `id` at timeline frame `at`; the left part keeps the id. Returns the right id.
    pub fn split(&mut self, id: u32, at: i64, ids: &mut u32) -> Option<u32> {
        let i = self.index_of(id)?;
        let c = &self.clips[i];
        if at <= c.start || at >= c.end() || self.clips.len() >= MAX_CLIPS {
            return None;
        }
        let left = c.slice(c.start, at);
        let mut right = c.slice(at, c.end());
        right.id = next_id(ids);
        let rid = right.id;
        self.clips[i] = left;
        self.clips.insert(i + 1, right);
        Some(rid)
    }

    /// Splits whichever clip `at` falls strictly inside.
    pub fn split_at(&mut self, at: i64, ids: &mut u32) -> bool {
        let id = match self.clips.iter().find(|c| c.start < at && c.end() > at) {
            Some(c) => c.id,
            None => return false,
        };
        self.split(id, at, ids).is_some()
    }

    /// Moves the left edge towards `to`, bounded by the source, its holes and the previous clip.
    /// Returns the edge reached.
    pub fn trim_left(&mut self, id: u32, to: i64) -> Option<i64> {
        let i = self.index_of(id)?;
        let floor = if i > 0 { self.clips[i - 1].end() } else { 0 };
        let c = &mut self.clips[i];
        let end = c.end();
        let (lo, hi) = c.source.span(c.src_off, c.len);
        let min_t = if c.reverse {
            end - (hi - c.src_off)
        } else {
            c.start - (c.src_off - lo)
        };
        let t = to.max(min_t).max(floor).min(end - 1);
        if t == c.start {
            return Some(t);
        }
        if !c.reverse {
            c.src_off += t - c.start;
        }
        c.len = end - t;
        c.start = t;
        c.fade_in = c.fade_in.max(EDGE_FADE);
        c.clamp_fades();
        Some(t)
    }

    /// Moves the right edge towards `to`, bounded by the source, its holes and the next clip.
    pub fn trim_right(&mut self, id: u32, to: i64) -> Option<i64> {
        let i = self.index_of(id)?;
        let ceil = self.clips.get(i + 1).map_or(i64::MAX, |n| n.start);
        let c = &mut self.clips[i];
        let end = c.end();
        let (lo, hi) = c.source.span(c.src_off, c.len);
        let max_t = if c.reverse {
            end + (c.src_off - lo)
        } else {
            c.start + (hi - c.src_off)
        };
        let t = to.min(max_t).min(ceil).max(c.start + 1);
        if t == end {
            return Some(t);
        }
        if c.reverse {
            c.src_off -= t - end;
        }
        c.len = t - c.start;
        c.fade_out = c.fade_out.max(EDGE_FADE);
        c.clamp_fades();
        Some(t)
    }

    /// Sorted, non-overlapping, len > 0, window inside the source, fades <= len / 2.
    pub fn check(&self) -> bool {
        if self.clips.len() > MAX_CLIPS {
            return false;
        }
        let mut prev_end = 0;
        for c in &self.clips {
            if !c.valid() || c.start < prev_end {
                return false;
            }
            prev_end = c.end();
        }
        true
    }
}

/// Loop region; `len` 0 is off. `beats` keeps (start, length) in beats when it was set on the grid.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LoopRegion {
    pub start: i64,
    pub len: i64,
    pub beats: Option<(f64, f64)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    pub master: bool,
    pub sync: bool,
    pub metronome: bool,
    pub click_level: f32,
    pub count_in_bars: u32,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            master: false,
            sync: true,
            metronome: false,
            click_level: 0.5,
            count_in_bars: 0,
        }
    }
}

#[derive(Debug)]
pub struct Project {
    pub rate: f64,
    pub bpm: f64,
    pub tracks: Vec<Rc<Track>>,
    pub loop_region: LoopRegion,
    pub cursor: i64,
    pub options: Options,
    pub next_clip: u32,
    pub next_track: u32,
    pub next_source: u32,
    freed: FreedList,
}

impl Project {
    pub fn new(rate: f64, bpm: f64) -> Self {
        let mut p = Self {
            rate,
            bpm,
            tracks: Vec::new(),
            loop_region: LoopRegion::default(),
            cursor: 0,
            options: Options::default(),
            next_clip: 1,
            next_track: 1,
            next_source: 1,
            freed: Rc::new(RefCell::new(Vec::new())),
        };
        let t = p.new_track();
        p.tracks.push(Rc::new(t));
        p
    }

    pub fn freed_list(&self) -> &FreedList {
        &self.freed
    }

    /// Ids of sources released since the last call.
    pub fn take_freed(&self) -> Vec<u32> {
        std::mem::take(&mut *self.freed.borrow_mut())
    }

    pub fn max_frames(&self) -> i64 {
        (MAX_SECONDS as f64 * self.rate).round() as i64
    }

    pub fn new_source(&mut self, channels: u32, frames: i64) -> Source {
        let id = next_id(&mut self.next_source);
        Source::new(id, channels, frames, &self.freed)
    }

    /// A fresh track with the next id, name and colour; not inserted.
    pub fn new_track(&mut self) -> Track {
        let id = next_id(&mut self.next_track);
        let mut t = Track::new(id, format!("Track {}", id));
        t.colour = (id - 1) % COLOURS;
        t
    }

    pub fn add_track(&mut self) -> Option<usize> {
        if self.tracks.len() >= MAX_TRACKS {
            return None;
        }
        let t = self.new_track();
        self.tracks.push(Rc::new(t));
        Some(self.tracks.len() - 1)
    }

    pub fn track(&self, i: usize) -> Option<&Track> {
        self.tracks.get(i).map(|t| &**t)
    }

    /// Clones the track first if a snapshot shares it.
    pub fn track_mut(&mut self, i: usize) -> Option<&mut Track> {
        self.tracks.get_mut(i).map(Rc::make_mut)
    }

    /// (track index, clip index) of clip `id`.
    pub fn find_clip(&self, id: u32) -> Option<(usize, usize)> {
        self.tracks
            .iter()
            .enumerate()
            .find_map(|(ti, t)| t.index_of(id).map(|ci| (ti, ci)))
    }

    pub fn clip(&self, id: u32) -> Option<&Clip> {
        let (ti, ci) = self.find_clip(id)?;
        self.tracks[ti].clips.get(ci)
    }

    /// Every clip id, sorted.
    pub fn clip_ids(&self) -> Vec<u32> {
        let mut ids: Vec<u32> = self.tracks.iter().flat_map(|t| t.clips.iter().map(|c| c.id)).collect();
        ids.sort_unstable();
        ids
    }

    pub fn end(&self) -> i64 {
        self.tracks.iter().map(|t| t.end()).max().unwrap_or(0)
    }

    pub fn check(&self) -> bool {
        if self.tracks.is_empty() || self.tracks.len() > MAX_TRACKS {
            return false;
        }
        let max = self.max_frames();
        if !self.tracks.iter().all(|t| t.check() && t.end() <= max) {
            return false;
        }
        let ids = self.clip_ids();
        if ids.windows(2).any(|w| w[0] == w[1]) {
            return false;
        }
        let mut tids: Vec<u32> = self.tracks.iter().map(|t| t.id).collect();
        tids.sort_unstable();
        !tids.windows(2).any(|w| w[0] == w[1])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::playlist::{lookup, segments};

    fn freed() -> FreedList {
        Rc::new(RefCell::new(Vec::new()))
    }

    fn source(id: u32, frames: i64, f: &FreedList) -> Rc<Source> {
        Rc::new(Source::new(id, 2, frames, f))
    }

    fn track_with(clips: Vec<Clip>) -> Track {
        let mut t = Track::new(1, "T".to_string());
        t.clips = clips;
        t
    }

    fn map(t: &Track, at: i64) -> Option<(u32, i64)> {
        lookup(&segments(t), at)
    }

    fn layout(t: &Track) -> Vec<(u32, i64, i64, i64)> {
        t.clips().iter().map(|c| (c.id, c.start, c.len, c.src_off)).collect()
    }

    #[test]
    fn place_trims_splits_or_removes_exactly_what_it_covers() {
        let f = freed();
        let s = source(1, 100_000, &f);
        let mut t = track_with(vec![
            Clip::window(1, Rc::clone(&s), 0, 0, 1_000),
            Clip::window(2, Rc::clone(&s), 2_000, 0, 1_000),
            Clip::window(3, Rc::clone(&s), 4_000, 10_000, 2_000),
        ]);
        let mut ids = 10;
        assert!(t.place(Clip::window(4, Rc::clone(&s), 500, 50_000, 4_000), &mut ids));
        assert!(t.check());
        assert_eq!(
            layout(&t),
            vec![(1, 0, 500, 0), (4, 500, 4_000, 50_000), (3, 4_500, 1_500, 10_500)]
        );
        assert_eq!((t.clips()[0].fade_in, t.clips()[0].fade_out), (0, EDGE_FADE));
        assert_eq!((t.clips()[2].fade_in, t.clips()[2].fade_out), (EDGE_FADE, 0));
        assert_eq!(ids, 10);

        assert!(t.place(Clip::window(5, Rc::clone(&s), 5_000, 70_000, 200), &mut ids));
        assert!(t.check());
        assert_eq!(
            layout(&t),
            vec![
                (1, 0, 500, 0),
                (4, 500, 4_000, 50_000),
                (3, 4_500, 500, 10_500),
                (5, 5_000, 200, 70_000),
                (10, 5_200, 800, 11_200),
            ]
        );
        assert_eq!(ids, 11);

        assert!(t.place(Clip::window(6, Rc::clone(&s), 0, 0, 6_000), &mut ids));
        assert_eq!(layout(&t), vec![(6, 0, 6_000, 0)]);
    }

    #[test]
    fn place_refuses_a_window_outside_the_source_and_leaves_the_track_alone() {
        let f = freed();
        let s = source(1, 1_000, &f);
        let mut t = track_with(vec![Clip::window(1, Rc::clone(&s), 0, 0, 1_000)]);
        let before = t.clone();
        let mut ids = 5;
        assert!(!t.place(Clip::window(2, Rc::clone(&s), 100, 500, 600), &mut ids));
        assert!(!t.place(Clip::window(3, Rc::clone(&s), 100, 0, 0), &mut ids));
        assert_eq!(t, before);
    }

    #[test]
    fn split_reads_the_same_source_frames_forward_and_reversed() {
        for reverse in [false, true] {
            let f = freed();
            let s = source(7, 50_000, &f);
            let mut c = Clip::window(1, Rc::clone(&s), 1_000, 100, 10_000);
            c.reverse = reverse;
            let mut t = track_with(vec![c]);
            let before: Vec<Option<(u32, i64)>> = (900..11_100).map(|k| map(&t, k)).collect();
            let mut ids = 2;
            assert_eq!(t.split(1, 4_333, &mut ids), Some(2));
            assert!(t.check());
            assert_eq!(t.clips().len(), 2);
            let after: Vec<Option<(u32, i64)>> = (900..11_100).map(|k| map(&t, k)).collect();
            assert_eq!(before, after);
            if reverse {
                assert_eq!(map(&t, 1_000), Some((7, 10_099)));
                assert_eq!(map(&t, 10_999), Some((7, 100)));
            } else {
                assert_eq!(map(&t, 1_000), Some((7, 100)));
                assert_eq!(map(&t, 10_999), Some((7, 10_099)));
            }
        }
    }

    #[test]
    fn trim_shows_exactly_a_slice_of_the_untrimmed_clip() {
        for reverse in [false, true] {
            let f = freed();
            let s = source(3, 40_000, &f);
            let mut c = Clip::window(1, Rc::clone(&s), 5_000, 2_000, 20_000);
            c.reverse = reverse;
            let original = track_with(vec![c]);
            let mut t = original.clone();
            assert_eq!(t.trim_left(1, 8_000), Some(8_000));
            assert_eq!(t.trim_right(1, 20_000), Some(20_000));
            assert!(t.check());
            for k in 4_000..26_000 {
                let want = if (8_000..20_000).contains(&k) {
                    map(&original, k)
                } else {
                    None
                };
                assert_eq!(map(&t, k), want);
            }
            let c = &t.clips()[0];
            // Reversed clips mirror: the left trim keeps src_off, the right trim advances it.
            if reverse {
                assert_eq!(c.src_off, 2_000 + 5_000);
            } else {
                assert_eq!(c.src_off, 2_000 + 3_000);
            }
            assert_eq!((c.fade_in, c.fade_out), (EDGE_FADE, EDGE_FADE));
        }
    }

    #[test]
    fn trims_stop_at_the_ends_of_the_source() {
        for reverse in [false, true] {
            let f = freed();
            let s = source(3, 40_000, &f);
            let mut c = Clip::window(1, Rc::clone(&s), 50_000, 2_000, 20_000);
            c.reverse = reverse;
            let mut t = track_with(vec![c]);
            let left = t.trim_left(1, 0).unwrap();
            let right = t.trim_right(1, 1_000_000).unwrap();
            assert!(t.check());
            let c = &t.clips()[0];
            assert_eq!((c.src_off, c.len), (0, 40_000));
            if reverse {
                assert_eq!((left, right), (32_000, 72_000));
            } else {
                assert_eq!((left, right), (48_000, 88_000));
            }
        }
    }

    #[test]
    fn trims_stop_at_freed_blocks_and_at_neighbours() {
        let f = freed();
        let s = source(3, 6 * BLOCK, &f);
        s.free_blocks(0, 1);
        s.free_blocks(4, 6);
        let mut t = track_with(vec![
            Clip::window(1, Rc::clone(&s), 0, BLOCK, 100),
            Clip::window(2, Rc::clone(&s), 10 * BLOCK, 2 * BLOCK, BLOCK),
        ]);
        assert_eq!(t.trim_right(1, 100 * BLOCK), Some(3 * BLOCK));
        assert_eq!(t.trim_left(2, 0), Some(9 * BLOCK));
        assert_eq!(t.trim_right(2, 100 * BLOCK), Some(12 * BLOCK));
        assert!(t.check());
        assert_eq!(
            layout(&t),
            vec![(1, 0, 3 * BLOCK, BLOCK), (2, 9 * BLOCK, 3 * BLOCK, BLOCK)]
        );
        let mut ids = 3;
        assert!(!t.place(Clip::window(9, Rc::clone(&s), 50 * BLOCK, 0, 10), &mut ids));
    }

    #[test]
    fn a_source_reports_its_id_when_the_last_clip_lets_go() {
        let f = freed();
        let s = source(42, 1_000, &f);
        let a = Clip::new(1, Rc::clone(&s), 0);
        let b = a.clone();
        drop(s);
        drop(a);
        assert!(f.borrow().is_empty());
        drop(b);
        assert_eq!(*f.borrow(), vec![42]);
    }

    #[test]
    fn fades_never_exceed_half_the_clip() {
        let f = freed();
        let s = source(1, 1_000, &f);
        let mut c = Clip::window(1, Rc::clone(&s), 0, 0, 101);
        c.fade_in = 500;
        c.fade_out = -3;
        c.clamp_fades();
        assert_eq!((c.fade_in, c.fade_out), (50, 0));
        let piece = c.slice(0, 40);
        assert_eq!((piece.fade_in, piece.fade_out), (20, 20));
    }

    #[test]
    fn a_new_project_has_one_track_and_holds_its_invariants() {
        let mut p = Project::new(48_000.0, 120.0);
        assert_eq!(p.tracks.len(), 1);
        assert!(p.check());
        while p.add_track().is_some() {}
        assert_eq!(p.tracks.len(), MAX_TRACKS);
        assert!(p.check());
        assert_eq!(p.max_frames(), 1_800 * 48_000);
    }
}

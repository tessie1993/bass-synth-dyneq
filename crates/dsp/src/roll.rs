//! Piano-roll editor of the clip page: notes with a selection, the view transform, hit tests, pointer
//! gestures and the display list the page paints. Positions are CSS pixels of the canvas; time is in
//! clip ticks (1/32 notes).

use crate::clip::{ClipParams, CLIP_MAX_SIXTEENTHS, CLIP_NOTES};
use crate::miditools::{scale_mask, MAX_LEN, MAX_START, SCALE_COUNT};

pub const KEYS_W: f64 = 40.0;
pub const RULER_H: f64 = 24.0;
pub const VEL_H: f64 = 56.0;
const MAX_T: i32 = MAX_START + 1;
const NEW_NOTE_VEL: i32 = 12;
const IS_BLACK: [bool; 12] = [
    false, true, false, true, false, false, true, false, true, false, true, false,
];

/// Snap choices: name and grid in ticks. Entry 0 turns snapping off.
/// `Roll::zoom_room` bits: the view can still zoom out / in, in time (X) and in row height (Y).
pub const ZOOM_OUT_X: u32 = 1;
pub const ZOOM_IN_X: u32 = 2;
pub const ZOOM_OUT_Y: u32 = 4;
pub const ZOOM_IN_Y: u32 = 8;
const PPT_MAX: f64 = 48.0;
const RH_MIN: f64 = 10.0;
const RH_MAX: f64 = 64.0;

pub const SNAPS: [(&str, f64); 8] = [
    ("Snap off", 1.0),
    ("1/4", 8.0),
    ("1/8", 4.0),
    ("1/16", 2.0),
    ("1/32", 1.0),
    ("1/4T", 16.0 / 3.0),
    ("1/8T", 8.0 / 3.0),
    ("1/16T", 4.0 / 3.0),
];
pub const SNAP_DEFAULT: usize = 3;

pub const TOOL_DRAW: u32 = 0;
pub const TOOL_SELECT: u32 = 1;
pub const TOOL_ERASE: u32 = 2;

/// The edit is finished: write the notes as one undo step.
pub const FX_COMMIT: u32 = 1;
/// Write the notes without an undo step.
pub const FX_WRITE: u32 = 2;
/// Sound `pitch` if the clip is not playing.
pub const FX_AUDITION: u32 = 4;
/// Sound or release (`vel` 0) the piano key `pitch`.
pub const FX_KEY: u32 = 8;
/// The clip is full; `value` is the note limit.
pub const FX_FULL: u32 = 16;
/// A ruler mark moved: write `Roll::marks` to the clip parameters; `value` is the mark's new place in sixteenths.
pub const FX_MARKS: u32 = 32;
/// First change of this drag: the start of its single undo step.
pub const FX_MARKS_FIRST: u32 = 64;
/// A note is held: ask again with `hold` after the long-press time.
pub const FX_HOLD: u32 = 128;
/// Close the note menu.
pub const FX_CLOSE_MENU: u32 = 256;
/// The view scrolled under a held gesture (`edge_scroll`): ask again next frame.
pub const FX_SCROLL: u32 = 512;

/// Number of values before the lists of `Roll::view`.
pub const VIEW_HEAD: usize = 26;
/// Size the page gives the readout of the note being edited.
pub const READOUT_W: f64 = 132.0;
pub const READOUT_H: f64 = 24.0;

/// Marks on the ruler, as `Roll::ruler` lists them: the clip end flag (the clip length), the start offset marker
/// (where playback starts on launch, inside start..end), the clip start flag (the loop start field: where the clip
/// starts and loops back to) and the loop end an older clip may store (the clip settings no longer set one): it is
/// listed only while it is before the end, and dragged onto the end it is cleared.
pub const MARK_END: u32 = 0;
pub const MARK_OFFSET: u32 = 1;
pub const MARK_START: u32 = 2;
pub const MARK_LOOP_END: u32 = 3;
/// Values before the marks of `Roll::ruler`, and values per mark.
pub const RULER_HEAD: usize = 3;
pub const RULER_ITEM: usize = 9;
const MARK_W: f64 = 10.0;
const MARK_PAD: f64 = 4.0;
const TOUCH_MARK_PAD: f64 = 14.0;
/// Extra distance of a mark drawn in the other half of the ruler: where marks meet, the half touched decides.
const MARK_BAND: f64 = 8.0;

// Touch screens: a fingertip covers more than a row, so notes are found by their nearest edge within a pad; a long
// note keeps a resize zone at its end, a short one moves from anywhere on it and, once selected, resizes from a tab
// hanging under its end. Gestures start after a larger slop.
const TOUCH_PAD_X: f64 = 8.0;
const TOUCH_PAD_Y: f64 = 6.0;
const TOUCH_EDGE: f64 = 16.0;
pub const TOUCH_TAB_W: f64 = 22.0;
pub const TOUCH_TAB_H: f64 = 16.0;
const TOUCH_SLOP: f64 = 12.0;
/// A held edit near a grid edge scrolls: band width, and pixels and rows per frame at full speed.
const EDGE_ZONE: f64 = 28.0;
const EDGE_PX: f64 = 12.0;
const EDGE_ROWS: f64 = 0.6;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fx {
    pub flags: u32,
    pub pitch: i32,
    pub vel: f32,
    pub secs: f32,
    pub value: i32,
}

impl Fx {
    fn flag(flags: u32) -> Self {
        Self {
            flags,
            ..Self::default()
        }
    }
    fn audition(pitch: i32) -> Self {
        Self {
            flags: FX_AUDITION,
            pitch,
            vel: 0.8,
            secs: 0.14,
            value: 0,
        }
    }
    fn key(pitch: i32, on: bool) -> Self {
        Self {
            flags: FX_KEY,
            pitch,
            vel: if on { 0.85 } else { 0.0 },
            secs: if on { 30.0 } else { 0.0 },
            value: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RollNote {
    pub s: i32,
    pub l: i32,
    pub p: i32,
    pub v: i32,
    pub m: bool,
    pub sel: bool,
}

impl RollNote {
    pub fn new(s: i32, l: i32, p: i32, v: i32, m: bool) -> Self {
        Self {
            s,
            l,
            p,
            v,
            m,
            sel: false,
        }
    }
}

#[derive(Clone, Debug)]
enum Gest {
    Mark {
        mark: u32,
        base: [i32; 4],
        grab: f64,
        x0: f64,
        moved: bool,
        undo: bool,
    },
    Vel {
        i: usize,
        group: Vec<(usize, i32)>,
        refv: i32,
        changed: bool,
    },
    Key {
        p: i32,
        y0: f64,
        sy0: f64,
        moved: bool,
    },
    Erase {
        changed: bool,
    },
    Box {
        x0: f64,
        y0: f64,
        moved: bool,
    },
    Draw {
        i: usize,
        x0: f64,
        l0: i32,
        moved: bool,
    },
    Drag {
        resize: bool,
        i: usize,
        group: Vec<(usize, RollNote)>,
        x0: f64,
        y0: f64,
        t0: f64,
        r0: f64,
        moved: bool,
    },
}

#[derive(Clone, Copy, Debug)]
struct Pinch {
    dx: f64,
    dy: f64,
    ppt: f64,
    rh: f64,
    t: f64,
    r: f64,
}

type Rows = Option<Vec<i32>>;

#[derive(Clone, Debug)]
pub struct Roll {
    pub notes: Vec<RollNote>,
    w: f64,
    h: f64,
    len: i32,
    offset: i32,
    start: i32,
    loop_end: i32,
    base_row_h: f64,
    rh: f64,
    ppt: f64,
    sx: f64,
    sy: f64,
    fold: bool,
    snap: usize,
    tool: u32,
    gest: Option<(i32, Gest)>,
    before: Option<Vec<RollNote>>,
    boxr: Option<[f64; 4]>,
    pts: Vec<(i32, f64, f64)>,
    pinch: Option<Pinch>,
    blocked: bool,
    menu: Option<usize>,
    menu_changed: bool,
    coarse: bool,
}

impl Default for Roll {
    fn default() -> Self {
        Self {
            notes: Vec::new(),
            w: 300.0,
            h: 260.0,
            len: 32,
            offset: 0,
            start: 0,
            loop_end: 0,
            base_row_h: 16.0,
            rh: 16.0,
            ppt: 8.0,
            sx: 0.0,
            sy: 67.0,
            fold: false,
            snap: SNAP_DEFAULT,
            tool: TOOL_DRAW,
            gest: None,
            before: None,
            boxr: None,
            pts: Vec::new(),
            pinch: None,
            blocked: false,
            menu: None,
            menu_changed: false,
            coarse: false,
        }
    }
}

fn row_count(rows: &Rows) -> f64 {
    rows.as_ref().map_or(128.0, |r| r.len() as f64)
}

fn pitch_at_row(rows: &Rows, r: i64) -> i32 {
    match rows {
        Some(v) => {
            if r >= 0 && (r as usize) < v.len() {
                v[r as usize]
            } else {
                -1
            }
        }
        None => {
            if (0..=127).contains(&r) {
                127 - r as i32
            } else {
                -1
            }
        }
    }
}

fn row_of_pitch(rows: &Rows, p: i32) -> i32 {
    match rows {
        Some(v) => v.iter().position(|&q| q == p).map_or(-1, |i| i as i32),
        None => 127 - p,
    }
}

fn grid_floor(t: f64, gt: f64) -> i32 {
    ((t / gt + 1e-6).floor() * gt).round() as i32
}

fn grid_round(t: f64, gt: f64) -> i32 {
    ((t / gt).round() * gt).round() as i32
}

impl Roll {
    /// Canvas size in CSS pixels and the clip length in sixteenths.
    pub fn set_size(&mut self, w: f64, h: f64, len16: f64) {
        self.w = if w > 0.0 { w } else { 300.0 };
        self.h = if h > 0.0 { h } else { 260.0 };
        let max = CLIP_MAX_SIXTEENTHS as f64;
        self.len = (len16.round().clamp(1.0, max) as i32).max(1) * 2;
    }

    /// The clip's start offset parameter in sixteenths.
    pub fn set_offset(&mut self, off16: f64) {
        self.offset = off16.round().clamp(0.0, CLIP_MAX_SIXTEENTHS as f64 - 1.0) as i32;
    }

    /// The clip's loop start and loop end parameters in sixteenths: the start flag, and a loop end an older clip
    /// stored (0 none).
    pub fn set_loop(&mut self, start16: f64, end16: f64) {
        let max = CLIP_MAX_SIXTEENTHS as f64;
        self.start = start16.round().clamp(0.0, max - 1.0) as i32;
        self.loop_end = end16.round().clamp(0.0, max) as i32;
    }

    /// The ruler marks in sixteenths as the clip parameters take them: [length, start offset].
    pub fn marks(&self) -> [i32; 2] {
        [self.len / 2, self.offset]
    }

    /// The clip start and loop end parameters the ruler marks set, in sixteenths: [loop start, loop end (0 none)].
    pub fn loop_marks(&self) -> [i32; 2] {
        [self.start, self.loop_end]
    }

    /// Where the marks sit in sixteenths, indexed by `MARK_END` and `MARK_OFFSET`: the end, and the offset as
    /// playback uses it.
    #[cfg(test)]
    fn mark_pos(&self) -> [i32; 2] {
        let p = self.mark_all();
        [p[0], p[1]]
    }

    /// Every mark in sixteenths, indexed by `MARK_*`, where playback takes it: a start at or past the loop end
    /// plays from 0, and a loop end at or past the end is none (0).
    fn mark_all(&self) -> [i32; 4] {
        let len16 = self.len / 2;
        let p = ClipParams {
            loop_start: self.start as u8,
            loop_end: self.loop_end as u16,
            ..ClipParams::default()
        };
        let (lo, hi) = p.loop_ticks(self.len);
        let le = if hi < self.len { hi / 2 } else { 0 };
        [len16, self.offset.min(len16 - 1).max(0), lo / 2, le]
    }

    fn mark_list(&self) -> Vec<u32> {
        let mut v = vec![MARK_OFFSET, MARK_START, MARK_END];
        let held = matches!(
            self.gest,
            Some((
                _,
                Gest::Mark {
                    mark: MARK_LOOP_END,
                    ..
                }
            ))
        );
        if self.mark_all()[3] != 0 || held {
            v.push(MARK_LOOP_END);
        }
        v
    }

    fn set_mark_all(&mut self, m: [i32; 4]) {
        self.len = m[0] * 2;
        self.offset = m[1];
        self.start = m[2];
        self.loop_end = m[3];
    }

    /// Long press on the ruler: when pointer `id` still rests on the start offset marker it went down on, the
    /// gesture ends and the marker's menu opens (`mark_menu`).
    pub fn hold_mark(&mut self, id: i32) -> bool {
        match &self.gest {
            Some((
                gid,
                Gest::Mark {
                    mark: MARK_OFFSET,
                    moved: false,
                    ..
                },
            )) if *gid == id => {
                self.gest = None;
                true
            }
            _ => false,
        }
    }

    /// What Wrap Clip to Begin Here works on, in sixteenths: [start, offset, end], or None when the offset already
    /// is the start.
    pub fn wrap_span(&self) -> Option<[i32; 3]> {
        let [end, off, start, _] = self.mark_all();
        (off > start).then_some([start, off, end])
    }

    /// After Wrap Clip to Begin Here: the offset marker sits on the start.
    pub fn wrapped(&mut self) {
        self.offset = self.mark_all()[2];
    }

    /// Right click at (`x`, `y`): true over the start offset marker, whose menu then opens.
    pub fn mark_at(&self, x: f64, y: f64) -> bool {
        y < RULER_H && self.hit_mark(x, y).is_some_and(|m| m.0 == MARK_OFFSET)
    }

    /// Ruler ticks `t` to sixteenths on the grid; a grid finer than a sixteenth or in triplets snaps to sixteenths.
    fn mark_snap(&self, t: f64) -> i32 {
        let g = self.gt() / 2.0;
        let step = if g >= 1.0 && (g - g.round()).abs() < 1e-6 {
            g.round()
        } else {
            1.0
        };
        ((t / 2.0 / step).round() * step) as i32
    }

    /// `base` ([end, offset, start, loop end], `mark_all`) with mark `mark` moved to `p` sixteenths, kept in order:
    /// 0 <= start <= offset < end <= `CLIP_MAX_SIXTEENTHS`, and start < loop end < end while there is one. A marker
    /// an older clip left before the start keeps its place until it is dragged.
    fn mark_moved(base: [i32; 4], mark: u32, p: i32) -> [i32; 4] {
        let [end, off, start, le] = base;
        let max = CLIP_MAX_SIXTEENTHS as i32;
        match mark {
            MARK_END => {
                let e = p.clamp(off.max(start) + 1, max);
                [e, off, start, if le < e { le } else { 0 }]
            }
            MARK_START => {
                let mut hi = if le != 0 { le } else { end } - 1;
                if off >= start {
                    hi = hi.min(off);
                }
                [end, off, p.clamp(0, hi), le]
            }
            MARK_LOOP_END => {
                let l = p.clamp(start + 1, end);
                [end, off, start, if l < end { l } else { 0 }]
            }
            _ => [end, p.clamp(start, end - 1), start, le],
        }
    }

    // A mark's triangle spans [a, b] in x. The end and start flags hang from their line in the top half of the
    // ruler, the offset marker is centred on its line and the loop end hangs left in the bottom half.
    fn mark_span(&self, mark: u32, t16: i32) -> (f64, f64) {
        let x = self.x_of_tick(t16 as f64 * 2.0);
        match mark {
            MARK_END | MARK_LOOP_END => (x - MARK_W, x),
            MARK_START => (x, x + MARK_W),
            _ => (x - MARK_W / 2.0, x + MARK_W / 2.0),
        }
    }

    fn mark_on_top(mark: u32) -> bool {
        mark == MARK_END || mark == MARK_START
    }

    /// The mark under a pointer on the ruler and its place in ticks: the nearest within a pad (a fingertip on touch
    /// screens), the half of the ruler touched deciding between marks that meet. Marks scrolled out of the grid are
    /// not found.
    fn hit_mark(&self, x: f64, y: f64) -> Option<(u32, f64)> {
        let pad = if self.coarse { TOUCH_MARK_PAD } else { MARK_PAD };
        let top = y < RULER_H / 2.0;
        let pos = self.mark_all();
        let mut best: Option<(u32, f64, f64)> = None;
        for mark in self.mark_list() {
            let (a, b) = self.mark_span(mark, pos[mark as usize]);
            if b < KEYS_W || a > self.w {
                continue;
            }
            let dx = if x < a {
                a - x
            } else if x > b {
                x - b
            } else {
                0.0
            };
            if dx > pad {
                continue;
            }
            let score = dx + if top == Self::mark_on_top(mark) { 0.0 } else { MARK_BAND };
            if best.map_or(true, |b| score < b.2) {
                best = Some((mark, pos[mark as usize] as f64 * 2.0, score));
            }
        }
        best.map(|b| (b.0, b.1))
    }

    /// Ruler draw data. Head: 0 `RULER_HEAD`, 1 `RULER_ITEM`, 2 mark count. Then per mark [kind (`MARK_*`), 1 while dragged, x of its line through
    /// the grid, the three corners of its triangle x0 y0 x1 y1 x2 y2].
    pub fn ruler(&self, out: &mut Vec<f64>) {
        out.clear();
        out.extend([RULER_HEAD as f64, RULER_ITEM as f64, 0.0]);
        let held = match &self.gest {
            Some((_, Gest::Mark { mark, .. })) => Some(*mark),
            _ => None,
        };
        let pos = self.mark_all();
        let mid = RULER_H / 2.0;
        for mark in self.mark_list() {
            let (a, b) = self.mark_span(mark, pos[mark as usize]);
            let line = self.x_of_tick(pos[mark as usize] as f64 * 2.0);
            let tri = match mark {
                MARK_END => [b, 2.0, a, 2.0, b, mid + 2.0],
                MARK_START => [a, 2.0, b, 2.0, a, mid + 2.0],
                MARK_LOOP_END => [b, mid + 1.0, a, RULER_H - 1.0, b, RULER_H - 1.0],
                _ => [a, mid, b, mid, line, RULER_H - 1.0],
            };
            out.extend([mark as f64, (held == Some(mark)) as u8 as f64, line.round() + 0.5]);
            out.extend(tri);
            out[2] += 1.0;
        }
    }

    /// Replaces the notes; selection, gesture and note menu are dropped.
    pub fn set_notes(&mut self, notes: Vec<RollNote>) {
        self.notes = notes;
        self.gest = None;
        self.before = None;
        self.boxr = None;
        self.menu = None;
        self.menu_changed = false;
    }

    /// True when `other` holds the same notes in any order.
    pub fn same_notes(&self, other: &[RollNote]) -> bool {
        let key = |n: &RollNote| (n.s, n.p, n.l, n.v, n.m);
        let mut a: Vec<_> = self.notes.iter().map(key).collect();
        let mut b: Vec<_> = other.iter().map(key).collect();
        a.sort();
        b.sort();
        a == b
    }

    /// Keeps the first `CLIP_NOTES` notes in slot order when there are more.
    pub fn trim(&mut self) {
        if self.notes.len() > CLIP_NOTES {
            self.notes.sort_by_key(|n| (n.s, n.p));
            self.notes.truncate(CLIP_NOTES);
            self.select_none();
        }
    }

    pub fn select_none(&mut self) {
        self.notes.iter_mut().for_each(|n| n.sel = false);
    }

    pub fn selected(&self) -> usize {
        self.notes.iter().filter(|n| n.sel).count()
    }

    pub fn delete_selected(&mut self) -> bool {
        let n = self.notes.len();
        self.notes.retain(|n| !n.sel);
        self.menu = None;
        self.notes.len() != n
    }

    pub fn clear(&mut self) -> bool {
        let had = !self.notes.is_empty();
        self.notes.clear();
        self.menu = None;
        had
    }

    /// Keyboard edit `op`: 0 select all, 1 select none, 2 / 3 selection one grid step earlier / later,
    /// 4 / 5 a semitone up / down, 6 / 7 an octave up / down, 8 / 9 one grid step shorter / longer,
    /// 10 a copy of the selection right after it, 11 / 12 one velocity step softer / louder. Returns 0 nothing,
    /// 1 the selection changed, 2 notes changed.
    pub fn key_op(&mut self, op: u32) -> u32 {
        if self.gest.is_some() {
            return 0;
        }
        if op < 2 {
            let on = op == 0;
            let changed = self.notes.iter().any(|n| n.sel != on);
            self.notes.iter_mut().for_each(|n| n.sel = on);
            return changed as u32;
        }
        let gt = (self.gt().round() as i32).max(1);
        let sel = || self.notes.iter().filter(|n| n.sel);
        let Some(lo_s) = sel().map(|n| n.s).min() else {
            return 0;
        };
        let hi_s = sel().map(|n| n.s).max().unwrap_or(lo_s);
        let end = sel().map(|n| n.s + n.l).max().unwrap_or(lo_s);
        let lo_p = sel().map(|n| n.p).min().unwrap_or(0);
        let hi_p = sel().map(|n| n.p).max().unwrap_or(0);
        let last = (self.len - 1).min(MAX_START).max(0);
        let (mut dt, mut dp, mut dl, mut dv) = (0, 0, 0, 0);
        match op {
            2 => dt = -gt.min(lo_s),
            3 => dt = gt.min(last - hi_s).max(0),
            4 => dp = (127 - hi_p).min(1),
            5 => dp = -lo_p.min(1),
            6 => dp = if hi_p + 12 <= 127 { 12 } else { 0 },
            7 => dp = if lo_p >= 12 { -12 } else { 0 },
            8 => dl = -gt,
            9 => dl = gt,
            11 => dv = -1,
            12 => dv = 1,
            10 => {
                let span = (((end - lo_s) as f64 / gt as f64).ceil() as i32).max(1) * gt;
                let copies: Vec<RollNote> = sel()
                    .filter(|n| n.s + span <= last)
                    .map(|n| RollNote { s: n.s + span, ..*n })
                    .collect();
                if copies.is_empty() || self.notes.len() + copies.len() > CLIP_NOTES {
                    return 0;
                }
                self.select_none();
                self.notes.extend(copies);
                self.menu = None;
                return 2;
            }
            _ => return 0,
        }
        let mut changed = false;
        for n in self.notes.iter_mut().filter(|n| n.sel) {
            let was = *n;
            n.s += dt;
            n.p += dp;
            n.l = (n.l + dl).max(1).min(MAX_T - n.s).min(MAX_LEN);
            n.v = (n.v + dv).clamp(0, 15);
            changed |= *n != was;
        }
        if changed {
            2
        } else {
            0
        }
    }

    pub fn len_ticks(&self) -> i32 {
        self.len
    }

    pub fn snap(&self) -> usize {
        self.snap
    }

    pub fn set_snap(&mut self, i: usize) {
        self.snap = i.min(SNAPS.len() - 1);
    }

    /// The next `SNAPS` entry (`dir` > 0: finer) or the one before, stopping at the ends; returns the entry.
    pub fn snap_step(&mut self, dir: i32) -> usize {
        self.snap = (self.snap as i32 + dir.signum()).clamp(0, SNAPS.len() as i32 - 1) as usize;
        self.snap
    }

    /// Which ways `zoom` can still move the view (`ZOOM_*` bits).
    pub fn zoom_room(&self) -> u32 {
        let e = 1e-6;
        let mut m = 0;
        if self.ppt > self.gw() / self.extent() + e {
            m |= ZOOM_OUT_X;
        }
        if self.ppt < PPT_MAX - e {
            m |= ZOOM_IN_X;
        }
        if self.rh > RH_MIN + e {
            m |= ZOOM_OUT_Y;
        }
        if self.rh < RH_MAX - e {
            m |= ZOOM_IN_Y;
        }
        m
    }

    pub fn tool(&self) -> u32 {
        self.tool
    }

    pub fn set_tool(&mut self, t: u32) {
        self.tool = t.min(TOOL_ERASE);
    }

    pub fn set_fold(&mut self, on: bool, coarse: bool) {
        self.fold = on;
        self.fit(false, coarse);
    }

    /// Touch screen (`coarse`): fingertip hit areas, larger gesture slop, sound on release when drawing.
    pub fn set_coarse(&mut self, on: bool) {
        self.coarse = on;
    }

    pub fn coarse(&self) -> bool {
        self.coarse
    }

    fn slop(&self, mouse: f64) -> f64 {
        if self.coarse {
            mouse.max(TOUCH_SLOP)
        } else {
            mouse
        }
    }

    /// Default row height; a view still at the old default follows it.
    pub fn set_row_h(&mut self, h: f64) {
        if self.rh == self.base_row_h {
            self.rh = h;
        }
        self.base_row_h = h;
    }

    fn gt(&self) -> f64 {
        SNAPS[self.snap].1
    }

    fn cell_len(&self, s: i32) -> i32 {
        if self.snap == 0 {
            return 2;
        }
        let gt = self.gt();
        ((((s as f64 / gt + 1e-6).floor() + 1.0) * gt).round() as i32 - s).max(1)
    }

    fn rows(&self) -> Rows {
        if !self.fold || self.notes.is_empty() {
            return None;
        }
        let mut v: Vec<i32> = self.notes.iter().map(|n| n.p).collect();
        v.sort_by(|a, b| b.cmp(a));
        v.dedup();
        Some(v)
    }

    fn gw(&self) -> f64 {
        self.w - KEYS_W
    }

    fn grid_h(&self) -> f64 {
        self.h - RULER_H - VEL_H
    }

    fn y_of_row(&self, r: f64) -> f64 {
        RULER_H + (r - self.sy) * self.rh
    }

    fn row_at_y(&self, y: f64) -> i64 {
        (self.sy + (y - RULER_H) / self.rh).floor() as i64
    }

    fn x_of_tick(&self, t: f64) -> f64 {
        KEYS_W + (t - self.sx) * self.ppt
    }

    fn tick_at_x(&self, x: f64) -> f64 {
        self.sx + (x - KEYS_W) / self.ppt
    }

    /// Ticks the view may span: the clip, or every length the ruler can reach while it is dragged.
    fn extent(&self) -> f64 {
        if matches!(self.gest, Some((_, Gest::Mark { mark: MARK_END, .. }))) {
            CLIP_MAX_SIXTEENTHS as f64 * 2.0
        } else {
            self.len as f64
        }
    }

    fn clamp_view(&mut self, rows: &Rows) {
        let gw = self.gw();
        let len = self.extent();
        self.ppt = self.ppt.min(PPT_MAX).max(gw / len);
        self.sx = self.sx.min((len - gw / self.ppt).max(0.0)).max(0.0);
        self.rh = self.rh.min(RH_MAX).max(RH_MIN);
        let max_sy = (row_count(rows) - self.grid_h() / self.rh).max(0.0);
        self.sy = self.sy.min(max_sy).max(0.0);
    }

    fn pitch_span(&self) -> Option<(i32, i32)> {
        let lo = self.notes.iter().map(|n| n.p).min()?;
        let hi = self.notes.iter().map(|n| n.p).max()?;
        Some((lo, hi))
    }

    /// Shows the whole clip; `full` also fits every note vertically. Touch screens keep wider ticks.
    pub fn fit(&mut self, full: bool, coarse: bool) {
        let rows = self.rows();
        let gh = self.grid_h();
        self.ppt = self.gw() / self.len as f64;
        if !full && coarse {
            self.ppt = self.ppt.max(11.0);
        }
        self.sx = 0.0;
        self.rh = self.base_row_h;
        if rows.is_some() {
            self.sy = 0.0;
        } else if let Some((lo, hi)) = self.pitch_span() {
            let span = (hi - lo + 2) as f64;
            if full && span * self.rh > gh {
                self.rh = (gh / span).max(RH_MIN);
            }
            self.sy = 127.0 - (lo + hi) as f64 / 2.0 - gh / self.rh / 2.0 + 0.5;
        } else {
            self.sy = 127.0 - 48.0 - gh / self.rh / 2.0;
        }
        self.clamp_view(&rows);
    }

    /// Zooms around the centre of the grid.
    pub fn zoom(&mut self, fx: f64, fy: f64) {
        let rows = self.rows();
        let (gw, gh) = (self.gw(), self.grid_h());
        let tc = self.tick_at_x(KEYS_W + gw / 2.0);
        let rc = self.sy + gh / self.rh / 2.0;
        self.ppt *= fx;
        self.rh *= fy;
        self.clamp_view(&rows);
        self.sx = tc - gw / 2.0 / self.ppt;
        self.sy = rc - gh / self.rh / 2.0;
        self.clamp_view(&rows);
    }

    /// Mouse wheel: zoom in time with `zoom`, scroll in time with `across`, else scroll the rows.
    pub fn wheel(&mut self, delta: f64, zoom: bool, across: bool) {
        let sign = if delta > 0.0 {
            1.0
        } else if delta < 0.0 {
            -1.0
        } else {
            0.0
        };
        if zoom {
            self.zoom(if delta < 0.0 { 1.2 } else { 1.0 / 1.2 }, 1.0);
        } else if across {
            self.sx += sign * 4.0;
        } else {
            self.sy += sign * 2.0;
        }
        let rows = self.rows();
        self.clamp_view(&rows);
    }

    /// Scrolls to the notes when none of them is on screen.
    pub fn reveal(&mut self) {
        let rows = self.rows();
        if rows.is_some() {
            return;
        }
        let Some((lo, hi)) = self.pitch_span() else {
            return;
        };
        let gh = self.grid_h();
        let top = 127.0 - self.sy;
        let bot = top - gh / self.rh;
        if self.notes.iter().any(|n| (n.p as f64) <= top && (n.p as f64) >= bot) {
            return;
        }
        self.sy = 127.0 - (lo + hi) as f64 / 2.0 - gh / self.rh / 2.0 + 0.5;
        self.clamp_view(&rows);
    }

    /// Display list. Head: 0 w, 1 h, 2 keys width, 3 ruler height, 4 velocity lane height, 5 row height,
    /// 6 x of the clip end, 7 playhead x or -1, 8 rows, 9 lines, 10 labels, 11 notes, 12 velocity stems,
    /// 13 selection box shown, 14..17 its x, y, w, h, 18 note count, 19 selected count, 20 readout (0 none, 1 note,
    /// 2 velocity), 21 its pitch, 22 start tick, 23 length in ticks or velocity 1..127, 24 / 25 its top left corner
    /// (`READOUT_W` x `READOUT_H`, in the grid's top corner away from the finger). Then the lists:
    /// rows [y, pitch or -1, 1 black | 2 out of scale | 4 named], lines [x, 0 snap / 1 beat / 2 bar],
    /// labels [x, bar, beat or 0], notes [x, y, w, pitch, alpha, 1 selected | 2 muted | 4 named | 8 resize tab hanging
    /// under its end, `TOUCH_TAB_W` x `TOUCH_TAB_H` from 4 px inside it] and
    /// stems [x, height, w, selected].
    pub fn view(&mut self, root: i32, scale: usize, play: f64, out: &mut Vec<f64>) {
        let rows = self.rows();
        self.clamp_view(&rows);
        let (w, h, rh, ppt) = (self.w, self.h, self.rh, self.ppt);
        let gh = self.grid_h();
        let len = self.len as f64;
        let gt = self.gt();
        let mask = scale_mask(scale);
        let scaled = scale != SCALE_COUNT - 1;
        out.clear();
        out.resize(VIEW_HEAD, 0.0);

        let mut n_rows = 0;
        let mut r = self.sy.floor();
        while self.y_of_row(r) < RULER_H + gh {
            let p = pitch_at_row(&rows, r as i64);
            let mut flags = 0;
            if p >= 0 {
                let out_of_scale = scaled && (mask >> (p - root).rem_euclid(12)) & 1 == 0;
                flags = IS_BLACK[(p % 12) as usize] as u32
                    | (out_of_scale as u32) << 1
                    | ((p % 12 == 0 || rows.is_some() || rh >= 18.0) as u32) << 2;
            }
            out.extend([self.y_of_row(r), p as f64, flags as f64]);
            n_rows += 1;
            r += 1.0;
        }

        let t_end = len.min(self.tick_at_x(w) + 1.0);
        let show_snap = gt * ppt >= 6.0;
        let mut n_lines = 0;
        let mut k = (self.sx / gt).floor();
        while k * gt <= t_end {
            let t = k * gt;
            k += 1.0;
            let bar = (t % 32.0).abs() < 1e-6;
            let beat = (t % 8.0).abs() < 1e-6;
            if !beat && !show_snap {
                continue;
            }
            let kind = if bar { 2.0 } else { beat as u8 as f64 };
            out.extend([self.x_of_tick(t).round() + 0.5, kind]);
            n_lines += 1;
        }
        let mut t = (self.sx / 8.0).ceil() * 8.0;
        while t <= t_end {
            if (t / gt - (t / gt).round()).abs() >= 1e-6 {
                let kind = if t % 32.0 == 0.0 { 2.0 } else { 1.0 };
                out.extend([self.x_of_tick(t).round() + 0.5, kind]);
                n_lines += 1;
            }
            t += 8.0;
        }

        let mut n_labels = 0;
        let mut t = (self.sx / 8.0).floor() * 8.0;
        while t < t_end {
            let on_bar = t % 32.0 == 0.0;
            if on_bar || ppt * 8.0 >= 26.0 {
                let beat = if on_bar { 0.0 } else { (t % 32.0) / 8.0 + 1.0 };
                out.extend([self.x_of_tick(t) + 3.0, (t / 32.0).floor() + 1.0, beat]);
                n_labels += 1;
            }
            t += 8.0;
        }

        let mut n_notes = 0;
        for n in &self.notes {
            let r = row_of_pitch(&rows, n.p);
            let y = self.y_of_row(r as f64);
            if r < 0 || y + rh < RULER_H || y > RULER_H + gh {
                continue;
            }
            let wn = (n.l as f64 * ppt - 1.0).max(3.0);
            let alpha = if n.m {
                0.35
            } else {
                0.55 + 0.45 * ((n.v + 1) as f64 / 16.0)
            };
            let tab = self.coarse && n.sel && (n.l as f64 * ppt) < 3.0 * TOUCH_EDGE;
            let flags = n.sel as u32 | (n.m as u32) << 1 | ((wn > 26.0 && rh >= 13.0) as u32) << 2 | (tab as u32) << 3;
            out.extend([self.x_of_tick(n.s as f64), y, wn, n.p as f64, alpha, flags as f64]);
            n_notes += 1;
        }

        let mut n_vel = 0;
        for n in self.notes.iter().filter(|n| !n.m) {
            let vh = (n.v + 1) as f64 / 16.0 * (VEL_H - 12.0);
            let stem = (n.l as f64 * ppt).min(16.0);
            out.extend([self.x_of_tick(n.s as f64), vh, stem, n.sel as u8 as f64]);
            n_vel += 1;
        }

        let mut play_x = -1.0;
        if play >= 0.0 && play <= len {
            let x = self.x_of_tick(play).round() + 0.5;
            if x >= KEYS_W {
                play_x = x;
            }
        }
        let b = self.boxr.unwrap_or([0.0; 4]);
        let head = [
            w,
            h,
            KEYS_W,
            RULER_H,
            VEL_H,
            rh,
            self.x_of_tick(len),
            play_x,
            n_rows as f64,
            n_lines as f64,
            n_labels as f64,
            n_notes as f64,
            n_vel as f64,
            self.boxr.is_some() as u8 as f64,
            b[0].min(b[2]),
            b[1].min(b[3]),
            (b[2] - b[0]).abs(),
            (b[3] - b[1]).abs(),
            self.notes.len() as f64,
            self.selected() as f64,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
        ];
        out[..VIEW_HEAD].copy_from_slice(&head);
        if let Some((info, fx, fy)) = self.readout() {
            let left = fx > KEYS_W + self.gw() / 2.0;
            let rx = if left {
                KEYS_W + 4.0
            } else {
                (w - READOUT_W - 4.0).max(KEYS_W)
            };
            let ry = if fy < RULER_H + gh / 3.0 {
                (RULER_H + gh - READOUT_H - 4.0).max(RULER_H)
            } else {
                RULER_H + 4.0
            };
            out[20..26].copy_from_slice(&[info[0], info[1], info[2], info[3], rx, ry]);
        }
    }

    // The resize zone runs from inside the right end of a note to a thumb's width past it.
    fn hit_note(&self, rows: &Rows, x: f64, y: f64) -> Option<(usize, bool)> {
        if self.coarse {
            return self.hit_note_touch(rows, x, y);
        }
        let p = pitch_at_row(rows, self.row_at_y(y));
        let mut found: Option<(usize, bool)> = None;
        for (i, n) in self.notes.iter().enumerate().rev() {
            if n.p != p {
                continue;
            }
            let xs = self.x_of_tick(n.s as f64);
            let xr = self.x_of_tick((n.s + n.l) as f64);
            let inner = ((xr - xs) * 0.4).min(18.0);
            if x >= xr - inner && x <= xr + 20.0 && (found.is_none() || n.sel) {
                found = Some((i, true));
            } else if x >= xs - 2.0 && x < xr - inner && !found.is_some_and(|f| f.1) {
                found = Some((i, false));
            }
        }
        found
    }

    // A fingertip: a note under it first, then the resize tab of a selected short note, then the nearest note within
    // the pad. Ties go to the selected note, then to the later one (drawn on top). Returns (note, resize).
    fn hit_note_touch(&self, rows: &Rows, x: f64, y: f64) -> Option<(usize, bool)> {
        let rh = self.rh;
        let mut best: Option<(usize, bool, f64)> = None;
        for (i, n) in self.notes.iter().enumerate() {
            let r = row_of_pitch(rows, n.p);
            if r < 0 {
                continue;
            }
            let top = self.y_of_row(r as f64);
            let xs = self.x_of_tick(n.s as f64);
            let xr = self.x_of_tick((n.s + n.l) as f64);
            let long = xr - xs >= 3.0 * TOUCH_EDGE;
            let at_end = |x: f64| long && x >= xr - TOUCH_EDGE;
            let dy = if y < top {
                top - y
            } else if y >= top + rh {
                y - top - rh
            } else {
                0.0
            };
            let dx = if x < xs {
                xs - x
            } else if x >= xr {
                x - xr
            } else {
                0.0
            };
            let (edge, tier) = if dy == 0.0 && dx == 0.0 {
                (at_end(x), 0.0)
            } else if n.sel
                && !long
                && x >= xr - 4.0
                && x <= xr + TOUCH_TAB_W
                && y >= top + rh
                && y <= top + rh + TOUCH_TAB_H
            {
                (true, 1.0)
            } else if dy <= TOUCH_PAD_Y && dx <= TOUCH_PAD_X {
                (at_end(x), 2.0 + (dx + dy) / 100.0)
            } else {
                continue;
            };
            let score = tier - if n.sel { 0.001 } else { 0.0 };
            let better = match best {
                None => true,
                Some(b) => score <= b.2,
            };
            if better {
                best = Some((i, edge, score));
            }
        }
        best.map(|b| (b.0, b.1))
    }

    fn vel_note_at(&self, x: f64) -> Option<usize> {
        let mut best = None;
        let mut best_d = if self.coarse { 24.0 } else { 20.0 };
        for (i, n) in self.notes.iter().enumerate().filter(|(_, n)| !n.m) {
            let d = (self.x_of_tick(n.s as f64) - x).abs() - if n.sel { 4.0 } else { 0.0 };
            if d < best_d {
                best_d = d;
                best = Some(i);
            }
        }
        best
    }

    fn vel_of_y(&self, y: f64) -> i32 {
        let t = 1.0 - (y - (self.h - VEL_H) - 9.0) / (VEL_H - 12.0);
        ((t * 16.0).round() as i32 - 1).clamp(0, 15)
    }

    // On the note's own cell, not in the fingertip pad around it or on its resize tab.
    fn on_note(&self, i: usize, x: f64, y: f64) -> bool {
        let Some(n) = self.notes.get(i) else {
            return false;
        };
        let r = row_of_pitch(&self.rows(), n.p);
        let top = self.y_of_row(r as f64);
        r >= 0
            && y >= top
            && y < top + self.rh
            && x >= self.x_of_tick(n.s as f64)
            && x < self.x_of_tick((n.s + n.l) as f64)
    }

    fn erase_at(&mut self, rows: &Rows, x: f64, y: f64) -> bool {
        match self.hit_note(rows, x, y) {
            Some((i, _)) => {
                self.notes.remove(i);
                true
            }
            None => false,
        }
    }

    fn begin(&mut self, id: i32, x: f64, y: f64) -> Fx {
        let rows = self.rows();
        self.before = None;
        if y < RULER_H {
            // away from a mark the end flag comes to the finger
            let (mark, grab, moved) = match self.hit_mark(x, y) {
                Some((m, t)) => (m, self.tick_at_x(x) - t, false),
                None => (MARK_END, 0.0, true),
            };
            let gest = Gest::Mark {
                mark,
                base: self.mark_all(),
                grab,
                x0: x,
                moved,
                undo: false,
            };
            self.gest = Some((id, gest));
            // a held offset marker opens its menu
            return if mark == MARK_OFFSET && !moved {
                Fx::flag(FX_HOLD)
            } else {
                Fx::default()
            };
        }
        if y >= self.h - VEL_H {
            let Some(i) = self.vel_note_at(x) else {
                return Fx::default();
            };
            let pick = |(k, n): (usize, &RollNote)| (k == i || (self.notes[i].sel && n.sel)).then_some((k, n.v));
            let group: Vec<(usize, i32)> = self.notes.iter().enumerate().filter_map(pick).collect();
            let refv = self.notes[i].v;
            self.before = Some(self.notes.clone());
            self.gest = Some((
                id,
                Gest::Vel {
                    i,
                    group,
                    refv,
                    changed: false,
                },
            ));
            return self.drag(x, y);
        }
        let p = pitch_at_row(&rows, self.row_at_y(y));
        if x < KEYS_W {
            self.gest = Some((
                id,
                Gest::Key {
                    p,
                    y0: y,
                    sy0: self.sy,
                    moved: false,
                },
            ));
            return if p >= 0 { Fx::key(p, true) } else { Fx::default() };
        }
        let before = self.notes.clone();
        if self.tool == TOOL_ERASE {
            self.before = Some(before);
            let changed = self.erase_at(&rows, x, y);
            self.gest = Some((id, Gest::Erase { changed }));
            return Fx::default();
        }
        if let Some((i, edge)) = self.hit_note(&rows, x, y) {
            if !self.notes[i].sel {
                self.select_none();
                self.notes[i].sel = true;
            }
            let group = self.notes.iter().copied().enumerate().filter(|(_, n)| n.sel).collect();
            self.before = Some(before);
            self.gest = Some((
                id,
                Gest::Drag {
                    resize: edge,
                    i,
                    group,
                    x0: x,
                    y0: y,
                    t0: self.tick_at_x(x),
                    r0: self.row_pos(y),
                    moved: false,
                },
            ));
            return Fx::flag(FX_HOLD);
        }
        if self.tool == TOOL_SELECT {
            self.gest = Some((
                id,
                Gest::Box {
                    x0: x,
                    y0: y,
                    moved: false,
                },
            ));
            return Fx::default();
        }
        let s = grid_floor(self.tick_at_x(x), self.gt());
        if p < 0 || s < 0 || s >= self.len {
            return Fx::default();
        }
        if self.notes.len() >= CLIP_NOTES {
            return Fx {
                flags: FX_FULL,
                value: CLIP_NOTES as i32,
                ..Fx::default()
            };
        }
        let l0 = self.cell_len(s).min(MAX_T - s);
        self.select_none();
        self.notes.push(RollNote {
            s,
            l: l0,
            p,
            v: NEW_NOTE_VEL,
            m: false,
            sel: true,
        });
        self.before = Some(before);
        self.gest = Some((
            id,
            Gest::Draw {
                i: self.notes.len() - 1,
                x0: x,
                l0,
                moved: false,
            },
        ));
        // A finger may be the first of a pinch: the new note sounds when it is released
        if self.coarse {
            Fx::default()
        } else {
            Fx::audition(p)
        }
    }

    // Row coordinate (fractional) under `y`; it follows the view as it scrolls.
    fn row_pos(&self, y: f64) -> f64 {
        self.sy + (y - RULER_H) / self.rh
    }

    fn drag(&mut self, x: f64, y: f64) -> Fx {
        let Some((id, mut g)) = self.gest.take() else {
            return Fx::default();
        };
        let mut fx = Fx::default();
        let rows = self.rows();
        let gt = self.gt();
        let tx = self.tick_at_x(x);
        match &mut g {
            Gest::Mark {
                mark,
                base,
                grab,
                x0,
                moved,
                undo,
            } => {
                *moved |= (x - *x0).abs() > self.slop(4.0);
                let next = Self::mark_moved(*base, *mark, self.mark_snap(tx - *grab));
                if *moved && next != self.mark_all() {
                    self.set_mark_all(next);
                    fx.flags = FX_MARKS | if *undo { 0 } else { FX_MARKS_FIRST };
                    fx.value = next[*mark as usize];
                    *undo = true;
                }
            }
            Gest::Vel {
                group, refv, changed, ..
            } => {
                let v = self.vel_of_y(y);
                for &(k, v0) in group.iter() {
                    if let Some(n) = self.notes.get_mut(k) {
                        n.v = (v0 + v - *refv).clamp(0, 15);
                    }
                }
                *changed |= v != *refv;
            }
            Gest::Key { p, y0, sy0, moved } => {
                // sliding on the keys scrolls the rows and lets the key go
                if !*moved && (y - *y0).abs() > self.slop(8.0) {
                    *moved = true;
                    if *p >= 0 {
                        fx = Fx::key(*p, false);
                    }
                }
                if *moved {
                    self.sy = *sy0 - (y - *y0) / self.rh;
                }
            }
            Gest::Erase { changed } => *changed |= self.erase_at(&rows, x, y),
            Gest::Box { x0, y0, moved } => {
                *moved |= (x - *x0).hypot(y - *y0) > self.slop(8.0);
                self.boxr = Some([*x0, *y0, x, y]);
            }
            Gest::Draw { i, x0, l0, moved } => {
                *moved |= (x - *x0).abs() > self.slop(10.0);
                if let Some(n) = self.notes.get_mut(*i).filter(|_| *moved) {
                    let end = (n.s + *l0).max(grid_round(tx, gt));
                    n.l = (end - n.s).min(MAX_T - n.s).min(MAX_LEN).max(1);
                }
            }
            Gest::Drag {
                resize,
                i,
                group,
                x0,
                y0,
                t0,
                r0,
                moved,
            } => {
                *moved |= (x - *x0).hypot(y - *y0) > self.slop(9.0);
                if *moved && *resize {
                    let end0 = group.iter().find(|o| o.0 == *i).map_or(0, |o| o.1.s + o.1.l);
                    let dl = grid_round(tx, gt) - end0;
                    for (k, o) in group.iter() {
                        if let Some(n) = self.notes.get_mut(*k) {
                            n.l = (o.l + dl).min(MAX_T - n.s).min(MAX_LEN).max(1);
                        }
                    }
                } else if *moved {
                    let smin = group.iter().map(|o| o.1.s).min().unwrap_or(0);
                    let smax = group.iter().map(|o| o.1.s).max().unwrap_or(0);
                    let pmin = group.iter().map(|o| o.1.p).min().unwrap_or(0);
                    let pmax = group.iter().map(|o| o.1.p).max().unwrap_or(0);
                    let dt = grid_round(tx - *t0, gt);
                    let dt = dt.min(self.len - 1 - smax).max(-smin);
                    let dr = if rows.is_some() {
                        0
                    } else {
                        (self.row_pos(y) - *r0).round() as i32
                    };
                    let dr = dr.min(pmin).max(pmax - 127);
                    let old = self.notes.get(*i).map(|n| n.p);
                    for (k, o) in group.iter() {
                        if let Some(n) = self.notes.get_mut(*k) {
                            n.s = o.s + dt;
                            n.l = o.l.min(MAX_T - n.s);
                            n.p = o.p - dr;
                        }
                    }
                    let now = self.notes.get(*i).map(|n| n.p);
                    if let Some(p) = now.filter(|_| now != old) {
                        fx = Fx::audition(p);
                    }
                }
            }
        }
        self.gest = Some((id, g));
        fx
    }

    fn finish(&mut self, x: f64, y: f64, up: bool) -> Fx {
        let Some((_, g)) = self.gest.take() else {
            return Fx::default();
        };
        match g {
            Gest::Key { p, .. } if p >= 0 => Fx::key(p, false),
            Gest::Vel { changed: true, .. } | Gest::Erase { changed: true } => Fx::flag(FX_COMMIT),
            Gest::Box { x0, y0, moved } => {
                let rows = self.rows();
                let (bx0, bx1) = (x0.min(x), x0.max(x));
                let (by0, by1) = (y0.min(y), y0.max(y));
                self.boxr = None;
                for k in 0..self.notes.len() {
                    let n = self.notes[k];
                    let r = row_of_pitch(&rows, n.p);
                    let ny = self.y_of_row(r as f64);
                    let sel = moved
                        && r >= 0
                        && self.x_of_tick((n.s + n.l) as f64) > bx0
                        && self.x_of_tick(n.s as f64) < bx1
                        && ny + self.rh > by0
                        && ny < by1;
                    self.notes[k].sel = sel;
                }
                Fx::default()
            }
            Gest::Draw { i, .. } if up => {
                let mut fx = Fx::flag(FX_COMMIT);
                if let Some(n) = self.notes.get(i).filter(|_| self.coarse) {
                    fx = Fx::audition(n.p);
                    fx.flags |= FX_COMMIT;
                }
                fx
            }
            Gest::Drag { moved: true, .. } if up => Fx::flag(FX_COMMIT),
            Gest::Drag {
                moved: false,
                i,
                x0,
                y0,
                ..
            } if up && self.coarse && self.tool == TOOL_DRAW && self.on_note(i, x0, y0) => {
                self.notes.remove(i);
                Fx::flag(FX_COMMIT)
            }
            Gest::Drag { moved: false, i, .. } if up => self.notes.get(i).map_or(Fx::default(), |n| Fx::audition(n.p)),
            _ => Fx::default(),
        }
    }

    /// Drops the gesture in progress and takes back what it changed.
    pub fn cancel(&mut self) -> Fx {
        self.boxr = None;
        let Some((_, g)) = self.gest.take() else {
            return Fx::default();
        };
        let mut fx = match g {
            Gest::Key { p, .. } if p >= 0 => Fx::key(p, false),
            Gest::Mark {
                mark, base, undo: true, ..
            } => {
                self.set_mark_all(base);
                Fx {
                    flags: FX_MARKS,
                    value: base[mark as usize],
                    ..Fx::default()
                }
            }
            _ => Fx::default(),
        };
        let undo = match g {
            Gest::Draw { .. } | Gest::Erase { .. } | Gest::Vel { .. } => true,
            Gest::Drag { moved, .. } => moved,
            _ => false,
        };
        if let Some(before) = self.before.take().filter(|_| undo) {
            self.notes = before;
            self.select_none();
            fx.flags |= FX_WRITE;
        }
        fx
    }

    /// Called every frame while a pointer is held: a note being moved, resized or drawn near a grid edge scrolls the
    /// view that way, faster the further in, and stays under the finger. `FX_SCROLL` is set while it scrolls.
    pub fn edge_scroll(&mut self) -> Fx {
        let Some((id, g)) = &self.gest else {
            return Fx::default();
        };
        let ruler = matches!(g, Gest::Mark { .. });
        let follows = ruler || matches!(g, Gest::Drag { moved: true, .. } | Gest::Draw { moved: true, .. });
        let id = *id;
        let Some(&(_, x, y)) = self
            .pts
            .iter()
            .find(|p| p.0 == id)
            .filter(|_| follows && self.pinch.is_none())
        else {
            return Fx::default();
        };
        let ramp = |over: f64| (over / EDGE_ZONE).clamp(0.0, 1.5);
        let (x0, x1, y0, y1) = (KEYS_W, self.w, RULER_H, self.h - VEL_H);
        let vx = if x > x1 - EDGE_ZONE {
            ramp(x - (x1 - EDGE_ZONE))
        } else if x < x0 + EDGE_ZONE {
            -ramp(x0 + EDGE_ZONE - x)
        } else {
            0.0
        };
        let vy = if ruler {
            0.0
        } else if y > y1 - EDGE_ZONE {
            ramp(y - (y1 - EDGE_ZONE))
        } else if y < y0 + EDGE_ZONE {
            -ramp(y0 + EDGE_ZONE - y)
        } else {
            0.0
        };
        if vx == 0.0 && vy == 0.0 {
            return Fx::default();
        }
        let (sx, sy) = (self.sx, self.sy);
        self.sx += vx * EDGE_PX / self.ppt;
        self.sy += vy * EDGE_ROWS;
        let rows = self.rows();
        self.clamp_view(&rows);
        if self.sx == sx && self.sy == sy {
            return Fx::default();
        }
        let mut fx = self.drag(x, y);
        fx.flags |= FX_SCROLL;
        fx
    }

    /// What the readout shows while a note is edited: (1 note or 2 velocity, pitch, start tick, length in ticks or
    /// velocity 1..127), with the note's row top and the finger, to place it away from both.
    fn readout(&self) -> Option<([f64; 4], f64, f64)> {
        let (id, g) = self.gest.as_ref()?;
        let (i, vel) = match g {
            Gest::Drag { i, moved: true, .. } | Gest::Draw { i, .. } => (*i, false),
            Gest::Vel { i, .. } => (*i, true),
            _ => return None,
        };
        let n = self.notes.get(i)?;
        let p = self.pts.iter().find(|p| p.0 == *id)?;
        let value = if vel {
            ((n.v + 1) as f64 / 16.0 * 127.0).round()
        } else {
            n.l as f64
        };
        Some(([1.0 + vel as u8 as f64, n.p as f64, n.s as f64, value], p.1, p.2))
    }

    fn point(&mut self, id: i32, x: f64, y: f64) -> bool {
        match self.pts.iter_mut().find(|p| p.0 == id) {
            Some(p) => {
                *p = (id, x, y);
                true
            }
            None => false,
        }
    }

    fn pinch_centre(&self) -> (f64, f64, f64, f64) {
        let (a, b) = (self.pts[0], self.pts[1]);
        (
            (a.1 + b.1) / 2.0,
            (a.2 + b.2) / 2.0,
            (a.1 - b.1).abs(),
            (a.2 - b.2).abs(),
        )
    }

    /// Pointer down. `menu_open` tells that the note menu is showing: the touch only closes it.
    pub fn down(&mut self, id: i32, x: f64, y: f64, menu_open: bool) -> Fx {
        if !self.point(id, x, y) {
            self.pts.push((id, x, y));
        }
        if self.pts.len() == 2 {
            // the ruler only moves marks: a finger on it, or a mark being dragged, never starts a pinch
            let ruler = matches!(self.gest, Some((_, Gest::Mark { .. }))) || self.pts.iter().any(|p| p.2 < RULER_H);
            let mut fx = self.cancel();
            fx.flags |= FX_CLOSE_MENU;
            if ruler {
                self.blocked = true;
                return fx;
            }
            let (cx, cy, dx, dy) = self.pinch_centre();
            self.pinch = Some(Pinch {
                dx,
                dy,
                ppt: self.ppt,
                rh: self.rh,
                t: self.tick_at_x(cx),
                r: self.sy + (cy - RULER_H) / self.rh,
            });
            return fx;
        }
        if self.pts.len() > 2 || self.blocked || self.pinch.is_some() {
            return Fx::default();
        }
        if menu_open {
            self.blocked = true;
            return Fx::flag(FX_CLOSE_MENU);
        }
        self.begin(id, x, y)
    }

    /// Pointer move: two pointers pinch and scroll, one continues its gesture.
    pub fn moved(&mut self, id: i32, x: f64, y: f64) -> Fx {
        if !self.point(id, x, y) {
            return Fx::default();
        }
        if let Some(p) = self.pinch {
            if self.pts.len() >= 2 {
                let rows = self.rows();
                let (cx, cy, dx, dy) = self.pinch_centre();
                if p.dx > 40.0 {
                    self.ppt = p.ppt * (dx / p.dx).max(0.05);
                }
                if p.dy > 40.0 {
                    self.rh = p.rh * (dy / p.dy).max(0.05);
                }
                self.clamp_view(&rows);
                self.sx = p.t - (cx - KEYS_W) / self.ppt;
                self.sy = p.r - (cy - RULER_H) / self.rh;
            }
            return Fx::default();
        }
        if self.gest.as_ref().is_some_and(|g| g.0 == id) {
            return self.drag(x, y);
        }
        Fx::default()
    }

    /// Pointer up (`up`) or pointer cancel.
    pub fn up(&mut self, id: i32, x: f64, y: f64, up: bool) -> Fx {
        let Some(at) = self.pts.iter().position(|p| p.0 == id) else {
            return Fx::default();
        };
        self.pts.remove(at);
        if self.pinch.is_some() {
            if self.pts.len() < 2 {
                self.pinch = None;
                self.blocked = !self.pts.is_empty();
            }
            return Fx::default();
        }
        let mut fx = Fx::default();
        if self.gest.as_ref().is_some_and(|g| g.0 == id) {
            fx = self.finish(x, y, up);
        }
        if self.pts.is_empty() {
            self.blocked = false;
        }
        fx
    }

    /// Long press: when pointer `id` still rests on the note it went down on, that note alone is
    /// selected and becomes the note of the menu.
    pub fn hold(&mut self, id: i32) -> bool {
        let at = match &self.gest {
            Some((gid, Gest::Drag { moved: false, i, .. })) if *gid == id => *i,
            _ => return false,
        };
        self.gest = None;
        self.before = None;
        if at >= self.notes.len() {
            return false;
        }
        self.select_none();
        self.notes[at].sel = true;
        self.menu = Some(at);
        self.menu_changed = false;
        true
    }

    /// The menu note: [pitch, velocity 1..127, length in ticks, muted, top y, row height].
    pub fn menu_info(&self) -> Option<[f64; 6]> {
        let n = self.notes.get(self.menu?)?;
        let rows = self.rows();
        let y = self.y_of_row(row_of_pitch(&rows, n.p) as f64);
        let vel = ((n.v + 1) as f64 / 16.0 * 127.0).round();
        Some([n.p as f64, vel, n.l as f64, n.m as u8 as f64, y, self.rh])
    }

    /// 0 softer, 1 louder, 2 shorter, 3 longer (by the snap grid), 4 mute on/off, 5 delete.
    pub fn menu_op(&mut self, op: u32) -> bool {
        let Some(i) = self.menu.filter(|&i| i < self.notes.len()) else {
            return false;
        };
        let gt = (self.gt().round() as i32).max(1);
        let n = &mut self.notes[i];
        match op {
            0 => n.v = (n.v - 1).max(0),
            1 => n.v = (n.v + 1).min(15),
            2 => n.l = (n.l - gt).max(1),
            3 => n.l = (n.l + gt).min(MAX_T - n.s).min(MAX_LEN),
            4 => n.m = !n.m,
            5 => {
                self.notes.remove(i);
                self.menu = None;
            }
            _ => return false,
        }
        self.menu_changed = true;
        true
    }

    /// Ends the menu; true when it changed the notes.
    pub fn menu_close(&mut self) -> bool {
        self.menu = None;
        core::mem::take(&mut self.menu_changed)
    }
}

/// Bars of a slot thumbnail `w` x `h` pixels as [x, y, width] per note of `notes` (start, len, pitch).
pub fn preview(notes: &[(i32, i32, i32)], len16: i32, w: f64, h: f64, out: &mut Vec<f64>) {
    out.clear();
    let Some(lo) = notes.iter().map(|n| n.2).min() else {
        return;
    };
    let hi = notes.iter().map(|n| n.2).max().unwrap_or(lo);
    let span = (hi - lo).max(4) as f64;
    let len = ((if len16 > 0 { len16 } else { 16 }) * 2).max(2) as f64;
    for &(s, l, p) in notes.iter().filter(|n| (n.0 as f64) < len) {
        let x = s as f64 / len * w;
        let bar = (l as f64 / len * w - 1.0).max(2.0);
        let y = (1.0 - (p - lo) as f64 / span) * (h - 4.0);
        out.extend([x, y, bar]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roll() -> Roll {
        let mut r = Roll::default();
        r.set_size(360.0, 400.0, 16.0);
        r.fit(false, false);
        r
    }

    // Centre of the cell at tick `t`, pitch `p`.
    fn at(r: &Roll, t: f64, p: i32) -> (f64, f64) {
        (r.x_of_tick(t) + 1.0, r.y_of_row((127 - p) as f64) + r.rh / 2.0)
    }

    #[test]
    fn zoom_room_says_which_way_the_view_can_still_zoom() {
        let mut r = roll();
        assert_eq!(r.zoom_room() & ZOOM_OUT_X, 0, "the whole clip is already in view");
        assert_ne!(r.zoom_room() & ZOOM_IN_X, 0);
        r.zoom(1.5, 1.0);
        assert_ne!(r.zoom_room() & ZOOM_OUT_X, 0);
        for _ in 0..40 {
            r.zoom(1.0, 1.25);
        }
        assert_eq!(r.zoom_room() & (ZOOM_IN_Y | ZOOM_OUT_Y), ZOOM_OUT_Y, "tallest rows");
        for _ in 0..40 {
            r.zoom(1.0, 0.8);
        }
        assert_eq!(r.zoom_room() & (ZOOM_IN_Y | ZOOM_OUT_Y), ZOOM_IN_Y, "smallest rows");
    }

    #[test]
    fn the_grid_steps_through_its_sizes_and_stops_at_the_ends() {
        let mut r = roll();
        r.set_snap(0);
        assert_eq!(r.snap_step(-1), 0);
        assert_eq!(r.snap_step(1), 1);
        for _ in 0..20 {
            r.snap_step(1);
        }
        assert_eq!(r.snap(), SNAPS.len() - 1);
        assert_eq!(r.snap_step(-1), SNAPS.len() - 2);
    }

    #[test]
    fn fit_shows_the_whole_clip() {
        let r = roll();
        assert_eq!(r.len_ticks(), 32);
        assert!((r.ppt - 10.0).abs() < 1e-9);
        assert_eq!(r.sx, 0.0);
    }

    #[test]
    fn draw_adds_a_snapped_note_and_commits_on_release() {
        let mut r = roll();
        let (x, y) = at(&r, 5.0, 48);
        let fx = r.down(1, x, y, false);
        assert_eq!(fx.flags, FX_AUDITION);
        assert_eq!(fx.pitch, 48);
        assert_eq!(r.notes.len(), 1);
        assert_eq!((r.notes[0].s, r.notes[0].l, r.notes[0].p, r.notes[0].v), (4, 2, 48, 12));
        assert!(r.notes[0].sel);
        let (x2, _) = at(&r, 12.0, 48);
        r.moved(1, x2, y);
        assert_eq!(r.notes[0].l, 8);
        assert_eq!(r.up(1, x2, y, true).flags, FX_COMMIT);
    }

    #[test]
    fn a_full_clip_takes_no_more_notes() {
        let mut r = roll();
        r.notes = (0..CLIP_NOTES as i32)
            .map(|i| RollNote::new(i % 32, 1, 30, 8, false))
            .collect();
        let (x, y) = at(&r, 4.0, 48);
        let fx = r.down(1, x, y, false);
        assert_eq!(fx.flags, FX_FULL);
        assert_eq!(fx.value, CLIP_NOTES as i32);
        assert_eq!(r.notes.len(), CLIP_NOTES);
    }

    #[test]
    fn dragging_a_note_moves_it_inside_the_clip_and_cancel_restores() {
        let mut r = roll();
        r.notes = vec![RollNote::new(4, 4, 48, 8, false)];
        let (x, y) = at(&r, 5.0, 48);
        assert_eq!(r.down(1, x, y, false).flags, FX_HOLD);
        let (x2, y2) = at(&r, 9.0, 50);
        let fx = r.moved(1, x2, y2);
        assert_eq!(fx.flags, FX_AUDITION);
        assert_eq!((r.notes[0].s, r.notes[0].p), (8, 50));
        let (x3, _) = at(&r, 200.0, 50);
        r.moved(1, x3, y2);
        assert_eq!(r.notes[0].s, 31);
        assert!(!r.hold(1));
        r.down(2, 100.0, 100.0, false);
        assert_eq!((r.notes[0].s, r.notes[0].p), (4, 48));
    }

    #[test]
    fn the_right_end_resizes_within_the_length_limits() {
        let mut r = roll();
        r.notes = vec![RollNote::new(0, 8, 48, 8, false)];
        let (_, y) = at(&r, 0.0, 48);
        let x = r.x_of_tick(8.0) - 2.0;
        r.down(1, x, y, false);
        r.moved(1, r.x_of_tick(4.0), y);
        assert_eq!(r.notes[0].l, 4);
        r.moved(1, r.x_of_tick(-20.0), y);
        assert_eq!(r.notes[0].l, 1);
        assert_eq!(r.up(1, 0.0, y, true).flags, FX_COMMIT);
    }

    #[test]
    fn a_long_press_opens_the_menu_and_its_steps_stay_in_range() {
        let mut r = roll();
        r.notes = vec![RollNote::new(0, 2, 48, 15, false), RollNote::new(8, 2, 50, 8, true)];
        let (x, y) = at(&r, 0.0, 48);
        r.down(1, x, y, false);
        assert!(r.hold(1));
        assert!(r.notes[0].sel && !r.notes[1].sel);
        assert!(r.menu_op(1));
        assert_eq!(r.notes[0].v, 15);
        assert!(r.menu_op(2));
        assert_eq!(r.notes[0].l, 1);
        assert_eq!(r.menu_info().map(|m| m[1]), Some(127.0));
        assert!(r.menu_op(5));
        assert_eq!(r.notes.len(), 1);
        assert!(r.menu_close());
        assert!(!r.menu_close());
    }

    #[test]
    fn box_select_then_delete() {
        let mut r = roll();
        r.set_tool(TOOL_SELECT);
        r.notes = vec![RollNote::new(0, 2, 48, 8, false), RollNote::new(16, 2, 49, 8, false)];
        let (x0, y0) = at(&r, 14.0, 51);
        let (x1, y1) = at(&r, 20.0, 47);
        r.down(1, x0, y0, false);
        r.moved(1, x1, y1);
        r.up(1, x1, y1, true);
        assert_eq!(r.selected(), 1);
        assert!(r.notes[1].sel);
        assert!(r.delete_selected());
        assert_eq!(r.notes.len(), 1);
    }

    #[test]
    fn keys_select_move_resize_and_duplicate() {
        let mut r = roll();
        r.notes = vec![RollNote::new(0, 2, 48, 8, false), RollNote::new(4, 2, 50, 8, false)];
        assert_eq!(r.key_op(3), 0);
        assert_eq!(r.key_op(0), 1);
        assert_eq!(r.key_op(0), 0);
        assert_eq!(r.key_op(2), 0);
        assert_eq!(r.key_op(3), 2);
        assert_eq!((r.notes[0].s, r.notes[1].s), (2, 6));
        assert_eq!(r.key_op(4), 2);
        assert_eq!(r.key_op(7), 2);
        assert_eq!((r.notes[0].p, r.notes[1].p), (37, 39));
        assert_eq!(r.key_op(9), 2);
        assert_eq!(r.notes[0].l, 4);
        assert_eq!(r.key_op(10), 2);
        assert_eq!(r.notes.len(), 4);
        assert_eq!(r.selected(), 2);
        assert_eq!((r.notes[2].s, r.notes[3].s), (10, 14));
        assert_eq!(r.key_op(1), 1);
        assert_eq!(r.key_op(5), 0);
    }

    #[test]
    fn erase_and_velocity_lane() {
        let mut r = roll();
        r.notes = vec![RollNote::new(0, 2, 48, 8, false), RollNote::new(8, 2, 48, 8, false)];
        let x = r.x_of_tick(8.0) + 1.0;
        r.down(1, x, r.h - VEL_H + 9.0, false);
        assert_eq!(r.notes[1].v, 15);
        assert_eq!(r.up(1, x, r.h - 3.0, true).flags, FX_COMMIT);
        r.set_tool(TOOL_ERASE);
        let (x, y) = at(&r, 0.0, 48);
        r.down(1, x, y, false);
        assert_eq!(r.notes.len(), 1);
        assert_eq!(r.up(1, x, y, true).flags, FX_COMMIT);
    }

    #[test]
    fn the_ruler_sets_the_length_and_keys_sound() {
        let mut r = roll();
        r.down(1, r.x_of_tick(16.0), 5.0, false);
        let fx = r.moved(1, r.x_of_tick(16.0), 5.0);
        assert_eq!(fx.flags, FX_MARKS | FX_MARKS_FIRST);
        assert_eq!(fx.value, 8);
        assert_eq!(r.moved(1, r.x_of_tick(24.0), 5.0).flags, FX_MARKS);
        r.up(1, 0.0, 5.0, true);
        let (_, y) = at(&r, 0.0, 48);
        let fx = r.down(1, 10.0, y, false);
        assert_eq!((fx.flags, fx.pitch), (FX_KEY, 48));
        assert_eq!(r.up(1, 10.0, y, true).vel, 0.0);
    }

    #[test]
    fn the_ruler_shortens_without_zooming_and_lengthens_past_the_right_edge() {
        let mut r = roll();
        let ppt0 = r.ppt;
        let mut out = Vec::new();
        r.down(1, r.x_of_tick(16.0), 5.0, false);
        r.moved(1, r.x_of_tick(8.0), 5.0);
        r.view(0, 0, -1.0, &mut out);
        assert_eq!(r.len_ticks(), 8);
        assert_eq!(
            r.ppt, ppt0,
            "the view holds still under the finger while the length is dragged"
        );
        let x = r.w - 2.0;
        r.moved(1, x, 5.0);
        for _ in 0..60 {
            r.edge_scroll();
            r.view(0, 0, -1.0, &mut out);
        }
        assert!(
            r.len_ticks() > 32,
            "holding the ruler at the right edge grows the clip past the old end"
        );
        r.up(1, x, 5.0, true);
        r.view(0, 0, -1.0, &mut out);
        assert_ne!(r.zoom_room() & ZOOM_OUT_X, 0, "a longer clip can be zoomed out to");
    }

    // The end flag hangs left of the clip end in the top half; the offset marker is centred on its line in the bottom.
    const TOP: f64 = 4.0;
    const LOW: f64 = RULER_H - 4.0;

    #[test]
    fn the_end_flag_is_grabbed_where_it_is_and_moves_on_the_grid() {
        let mut r = roll();
        let x0 = r.x_of_tick(32.0) - 3.0;
        assert_eq!(r.down(1, x0, TOP, false), Fx::default());
        assert_eq!(
            r.moved(1, x0 - 2.0, TOP),
            Fx::default(),
            "inside the slop nothing moves"
        );
        let fx = r.moved(1, r.x_of_tick(24.0) - 3.0, TOP);
        assert_eq!(
            (fx.flags, fx.value),
            (FX_MARKS | FX_MARKS_FIRST, 12),
            "no jump by the grab offset"
        );
        r.set_snap(1);
        assert_eq!(
            r.moved(1, r.x_of_tick(21.0) - 3.0, TOP).flags,
            0,
            "a quarter grid keeps it on the beat"
        );
        let fx = r.moved(1, r.x_of_tick(18.0) - 3.0, TOP);
        assert_eq!(
            (fx.flags, fx.value),
            (FX_MARKS, 8),
            "one undo step: only the first change starts it"
        );
        assert_eq!(r.marks(), [8, 0]);
        assert_eq!(r.up(1, 0.0, TOP, true), Fx::default(), "the marks are already written");
    }

    #[test]
    fn a_triplet_or_off_grid_moves_marks_by_sixteenths() {
        let mut r = roll();
        r.set_snap(5);
        assert_eq!(r.mark_snap(11.2), 6);
        r.set_snap(0);
        assert_eq!(r.mark_snap(11.2), 6);
        r.set_snap(2);
        assert_eq!(r.mark_snap(11.2), 6);
        assert_eq!(r.mark_snap(9.9), 4);
    }

    #[test]
    fn the_offset_marker_moves_inside_the_clip_and_stops_before_the_end() {
        let mut r = roll();
        let x0 = r.x_of_tick(0.0) + 2.0;
        r.down(1, x0, LOW, false);
        let fx = r.moved(1, r.x_of_tick(8.0) + 2.0, LOW);
        assert_eq!((fx.flags, fx.value), (FX_MARKS | FX_MARKS_FIRST, 4));
        assert_eq!(r.marks(), [16, 4]);
        r.moved(1, r.x_of_tick(100.0), LOW);
        assert_eq!(r.marks(), [16, 15], "the offset stays before the end");
        r.moved(1, 0.0, LOW);
        assert_eq!(r.marks(), [16, 0], "and not before the clip start");
        r.up(1, 0.0, LOW, true);
    }

    #[test]
    fn the_end_flag_stops_after_the_offset() {
        let mut r = roll();
        r.set_offset(6.0);
        r.down(1, r.x_of_tick(16.0), TOP, false);
        let fx = r.moved(1, r.x_of_tick(2.0), TOP);
        assert_eq!((fx.flags, fx.value), (FX_MARKS | FX_MARKS_FIRST, 7));
        assert_eq!(r.marks(), [7, 6]);
        r.moved(1, r.w * 20.0, TOP);
        assert_eq!(
            r.marks()[0],
            CLIP_MAX_SIXTEENTHS as i32,
            "it grows up to the longest clip"
        );
    }

    #[test]
    fn where_marks_meet_the_half_of_the_ruler_touched_decides() {
        let mut r = roll();
        r.set_offset(15.0);
        let x = r.x_of_tick(30.0) + 7.0;
        assert_eq!(r.hit_mark(x, TOP).map(|m| m.0), Some(MARK_END));
        assert_eq!(r.hit_mark(x, LOW).map(|m| m.0), Some(MARK_OFFSET));
        assert_eq!(r.hit_mark(r.x_of_tick(16.0), LOW), None, "away from both, nothing");
    }

    #[test]
    fn a_fingertip_finds_a_mark_a_mouse_would_miss() {
        let mut r = touch_roll(16.0);
        let x = r.x_of_tick(0.0) + MARK_W / 2.0 + 12.0;
        assert_eq!(r.hit_mark(x, LOW).map(|m| m.0), Some(MARK_OFFSET));
        r.down(1, x, LOW, false);
        r.moved(1, x + r.ppt * 4.0, LOW);
        assert_eq!(r.marks(), [16, 2]);
        r.up(1, x, LOW, true);
        r.set_coarse(false);
        assert_eq!(r.hit_mark(x, LOW), None);
    }

    #[test]
    fn a_mark_scrolled_out_of_the_grid_is_not_grabbed() {
        let mut r = roll();
        r.zoom(4.0, 1.0);
        r.sx = 20.0;
        assert_eq!(r.hit_mark(KEYS_W + 2.0, LOW), None);
    }

    #[test]
    fn a_second_finger_puts_a_dragged_mark_back() {
        let mut r = roll();
        r.set_offset(2.0);
        let x0 = r.x_of_tick(4.0);
        r.down(1, x0, LOW, false);
        r.moved(1, r.x_of_tick(20.0), LOW);
        assert_eq!(r.marks(), [16, 10]);
        let fx = r.down(2, 200.0, 200.0, false);
        assert_eq!((fx.flags, fx.value), (FX_MARKS | FX_CLOSE_MENU, 2));
        assert_eq!(r.marks(), [16, 2]);
        let mut r = roll();
        r.down(1, x0, LOW, false);
        assert_eq!(
            r.down(2, 200.0, 200.0, false).flags,
            FX_CLOSE_MENU,
            "nothing moved, nothing to write"
        );
    }

    #[test]
    fn the_ruler_lists_its_marks_and_the_one_held() {
        let mut r = roll();
        r.set_offset(4.0);
        let mut out = Vec::new();
        r.ruler(&mut out);
        assert_eq!(out.len(), RULER_HEAD + 3 * RULER_ITEM);
        assert_eq!(&out[..RULER_HEAD], &[RULER_HEAD as f64, RULER_ITEM as f64, 3.0]);
        let item = |out: &[f64], m: u32| {
            out[RULER_HEAD..]
                .chunks(RULER_ITEM)
                .find(|c| c[0] == m as f64)
                .map(|c| c.to_vec())
                .unwrap()
        };
        let end = item(&out, MARK_END);
        assert_eq!((end[1], end[2]), (0.0, r.x_of_tick(32.0).round() + 0.5));
        assert!(
            end[4] < RULER_H / 2.0 && end[3] > end[5],
            "the end flag hangs left in the top half"
        );
        let off = item(&out, MARK_OFFSET);
        assert_eq!(off[2], r.x_of_tick(8.0).round() + 0.5);
        assert!(
            off[4] >= RULER_H / 2.0 && off[8] <= RULER_H,
            "the offset marker sits in the bottom half"
        );
        r.down(1, r.x_of_tick(8.0), LOW, false);
        r.ruler(&mut out);
        assert_eq!((item(&out, MARK_OFFSET)[1], item(&out, MARK_END)[1]), (1.0, 0.0));
    }

    #[test]
    fn the_start_flag_moves_on_the_grid_and_stops_at_the_offset() {
        let mut r = roll();
        r.set_offset(6.0);
        let x0 = r.x_of_tick(0.0) + 3.0;
        r.down(1, x0, TOP, false);
        let fx = r.moved(1, r.x_of_tick(8.0) + 3.0, TOP);
        assert_eq!((fx.flags, fx.value), (FX_MARKS | FX_MARKS_FIRST, 4));
        assert_eq!((r.loop_marks(), r.marks()), ([4, 0], [16, 6]));
        r.moved(1, r.x_of_tick(30.0), TOP);
        assert_eq!(r.loop_marks()[0], 6, "the start stays at or before the offset");
        r.up(1, 0.0, TOP, true);
        r.down(1, r.x_of_tick(14.0), LOW, false);
        r.moved(1, r.x_of_tick(0.0), LOW);
        assert_eq!(r.marks()[1], 6, "the offset stays at or after the start");
        r.up(1, 0.0, LOW, true);
        r.down(1, r.x_of_tick(32.0) - 3.0, TOP, false);
        r.moved(1, r.x_of_tick(2.0), TOP);
        assert_eq!(r.marks()[0], 7, "the end stays after both");
    }

    #[test]
    fn where_the_start_flag_meets_the_offset_marker_the_half_touched_decides() {
        let r = roll();
        let x = r.x_of_tick(0.0) + 3.0;
        assert_eq!(r.hit_mark(x, TOP).map(|m| m.0), Some(MARK_START));
        assert_eq!(r.hit_mark(x, LOW).map(|m| m.0), Some(MARK_OFFSET));
    }

    #[test]
    fn an_older_loop_end_is_shown_until_it_is_dragged_onto_the_end() {
        let mut r = roll();
        r.set_loop(2.0, 6.0);
        let mut out = Vec::new();
        r.ruler(&mut out);
        assert_eq!(out[2], 4.0, "start, offset, end and the stored loop end");
        assert_eq!(r.mark_all(), [16, 0, 2, 6]);
        let x0 = r.x_of_tick(12.0) - 3.0;
        assert_eq!(r.hit_mark(x0, LOW).map(|m| m.0), Some(MARK_LOOP_END));
        r.down(1, x0, LOW, false);
        r.moved(1, r.x_of_tick(2.0), LOW);
        assert_eq!(r.loop_marks(), [2, 3], "the loop end stays after the start");
        let fx = r.moved(1, r.x_of_tick(40.0), LOW);
        assert_eq!((fx.flags, fx.value), (FX_MARKS, 0));
        assert_eq!(r.loop_marks(), [2, 0], "onto the end it is cleared");
        r.ruler(&mut out);
        assert_eq!(out[2], 4.0, "still listed while held");
        r.up(1, 0.0, LOW, true);
        r.ruler(&mut out);
        assert_eq!(out[2], 3.0);
    }

    #[test]
    fn the_end_flag_dragged_onto_an_older_loop_end_clears_it() {
        let mut r = roll();
        r.set_loop(0.0, 6.0);
        r.down(1, r.x_of_tick(32.0) - 3.0, TOP, false);
        r.moved(1, r.x_of_tick(16.0) - 3.0, TOP);
        assert_eq!((r.marks()[0], r.loop_marks()), (8, [0, 6]));
        r.moved(1, r.x_of_tick(12.0) - 3.0, TOP);
        assert_eq!((r.marks()[0], r.loop_marks()), (6, [0, 0]));
    }

    #[test]
    fn a_start_an_older_clip_stored_past_its_loop_end_is_drawn_at_zero_as_it_plays() {
        let mut r = roll();
        r.set_loop(10.0, 4.0);
        assert_eq!(r.mark_all(), [16, 0, 0, 0]);
    }

    #[test]
    fn holding_or_right_clicking_the_offset_marker_opens_its_menu() {
        let mut r = roll();
        r.set_offset(4.0);
        let x = r.x_of_tick(8.0);
        assert!(r.mark_at(x, LOW));
        assert!(!r.mark_at(x, RULER_H + 10.0), "not off the ruler");
        assert!(!r.mark_at(r.x_of_tick(32.0) - 3.0, TOP), "not the end flag");
        assert_eq!(r.down(1, x, LOW, false).flags, FX_HOLD);
        assert!(r.hold_mark(1));
        assert!(r.gest.is_none());
        assert_eq!(r.up(1, x, LOW, true), Fx::default());
        r.down(1, x, LOW, false);
        r.moved(1, x + 40.0, LOW);
        assert!(!r.hold_mark(1), "a marker being dragged keeps its drag");
        assert!(!r.hold(1), "and is no note");
        r.up(1, x, LOW, true);
        r.down(1, r.x_of_tick(32.0) - 3.0, TOP, false);
        assert!(!r.hold_mark(1), "the end flag has no menu");
    }

    #[test]
    fn wrap_works_on_start_offset_and_end_and_leaves_the_offset_on_the_start() {
        let mut r = roll();
        assert_eq!(r.wrap_span(), None, "nothing to wrap while the offset is the start");
        r.set_loop(2.0, 0.0);
        r.set_offset(5.0);
        assert_eq!(r.wrap_span(), Some([2, 5, 16]));
        r.wrapped();
        assert_eq!((r.marks(), r.wrap_span()), ([16, 2], None));
    }

    #[test]
    fn a_finger_on_the_ruler_never_zooms() {
        for (first, second) in [((120.0, TOP), (300.0, 200.0)), ((120.0, 200.0), (300.0, LOW))] {
            let mut r = touch_roll(16.0);
            let (ppt, rh, sx) = (r.ppt, r.rh, r.sx);
            r.down(1, first.0, first.1, false);
            r.down(2, second.0, second.1, false);
            r.moved(2, second.0 + 60.0, second.1 + 80.0);
            r.moved(1, first.0 - 60.0, first.1);
            assert_eq!((r.ppt, r.rh, r.sx), (ppt, rh, sx), "{first:?} {second:?}");
            assert_eq!(r.marks(), [16, 0]);
            r.up(2, 0.0, 0.0, true);
            r.up(1, 0.0, 0.0, true);
            assert!(
                r.down(3, 100.0, 200.0, false).flags & FX_HOLD == 0 && !r.blocked,
                "free again once all lift"
            );
        }
    }

    #[test]
    fn an_offset_past_a_shorter_clip_is_drawn_and_dragged_where_it_plays() {
        let mut r = roll();
        r.set_offset(40.0);
        assert_eq!(r.mark_pos(), [16, 15]);
        assert_eq!(
            r.marks(),
            [16, 40],
            "the parameter itself is left alone until a mark moves"
        );
    }

    #[test]
    fn two_pointers_pinch_and_block_until_all_lift() {
        let mut r = roll();
        let (x, y) = at(&r, 4.0, 48);
        r.down(1, x, y, false);
        let fx = r.down(2, x + 100.0, y, false);
        assert_eq!(fx.flags, FX_WRITE | FX_CLOSE_MENU);
        assert!(r.notes.is_empty());
        r.moved(2, x + 200.0, y);
        assert!(r.ppt > 10.0);
        r.up(2, x + 200.0, y, true);
        r.up(1, x, y, true);
        assert_eq!(r.down(4, x, y, false).flags, FX_AUDITION);
    }

    #[test]
    fn the_view_lists_match_their_counts() {
        let mut r = roll();
        r.notes = vec![RollNote::new(0, 4, 48, 8, false), RollNote::new(4, 4, 49, 8, true)];
        r.fit(false, false);
        let mut out = Vec::new();
        r.view(0, 0, 4.0, &mut out);
        let n = |i: usize| out[i] as usize;
        assert_eq!(
            out.len(),
            VIEW_HEAD + n(8) * 3 + n(9) * 2 + n(10) * 3 + n(11) * 6 + n(12) * 4
        );
        assert_eq!((n(11), n(12), n(18)), (2, 1, 2));
        assert_eq!(out[7], r.x_of_tick(4.0).round() + 0.5);
        let c = (0..n(8))
            .map(|k| &out[VIEW_HEAD + 3 * k..VIEW_HEAD + 3 * k + 3])
            .find(|q| q[1] == 49.0);
        assert_eq!(c.map(|q| q[2]), Some(3.0));
    }

    #[test]
    fn fold_keeps_only_the_rows_in_use() {
        let mut r = roll();
        r.notes = vec![RollNote::new(0, 4, 48, 8, false), RollNote::new(4, 4, 72, 8, false)];
        r.set_fold(true, false);
        assert_eq!(r.rows(), Some(vec![72, 48]));
        let mut out = Vec::new();
        r.view(0, 12, -1.0, &mut out);
        assert_eq!(out[VIEW_HEAD + 1], 72.0);
        assert_eq!(out[VIEW_HEAD + 4], 48.0);
    }

    #[test]
    fn trim_and_compare() {
        let mut r = roll();
        r.notes = (0..CLIP_NOTES as i32 + 10)
            .rev()
            .map(|i| RollNote::new(i, 1, 40, 8, false))
            .collect();
        r.trim();
        assert_eq!(r.notes.len(), CLIP_NOTES);
        assert_eq!(r.notes[0].s, 0);
        let mut other = r.notes.clone();
        other.reverse();
        assert!(r.same_notes(&other));
        other[0].v = 1;
        assert!(!r.same_notes(&other));
    }

    // A phone: touch screen, 390 px wide canvas, the touch row height and the default fit
    fn touch_roll(len16: f64) -> Roll {
        let mut r = Roll::default();
        r.set_coarse(true);
        r.set_row_h(18.0);
        r.set_size(390.0, 420.0, len16);
        r.fit(false, true);
        r
    }

    fn top_of(r: &Roll, p: i32) -> f64 {
        r.y_of_row((127 - p) as f64)
    }

    #[test]
    fn a_fingertip_can_grab_a_sixteenth_note_at_default_zoom() {
        let mut r = touch_roll(16.0);
        assert!((r.ppt - 11.0).abs() < 1e-9);
        r.notes = vec![RollNote::new(8, 2, 48, 8, false)];
        let x = r.x_of_tick(9.0);
        let y = top_of(&r, 48) - 4.0;
        assert_eq!(
            r.down(1, x, y, false).flags,
            FX_HOLD,
            "a touch just above the row still finds the note"
        );
        r.moved(1, x + 22.0, y);
        assert_eq!((r.notes.len(), r.notes[0].s, r.notes[0].l), (1, 10, 2));
        assert_eq!(r.up(1, x + 22.0, y, true).flags, FX_COMMIT);
    }

    #[test]
    fn a_short_note_on_a_touch_screen_moves_from_anywhere_on_it() {
        let mut r = touch_roll(16.0);
        r.notes = vec![RollNote::new(8, 1, 48, 8, false)];
        let x = r.x_of_tick(9.0) - 1.0;
        let y = top_of(&r, 48) + 9.0;
        r.down(1, x, y, false);
        r.moved(1, x + 22.0, y);
        assert_eq!(
            (r.notes[0].s, r.notes[0].l),
            (10, 1),
            "its right end moves it, never resizes it"
        );
    }

    #[test]
    fn a_long_note_keeps_a_resize_end_under_a_finger() {
        let mut r = touch_roll(16.0);
        r.notes = vec![RollNote::new(0, 8, 48, 8, false)];
        let x = r.x_of_tick(8.0) - 6.0;
        let y = top_of(&r, 48) + 9.0;
        r.down(1, x, y, false);
        r.moved(1, r.x_of_tick(10.0), y);
        assert_eq!((r.notes[0].s, r.notes[0].l), (0, 10));
    }

    #[test]
    fn a_selected_short_note_resizes_from_the_tab_under_its_end() {
        let mut r = touch_roll(16.0);
        let mut n = RollNote::new(8, 2, 48, 8, false);
        n.sel = true;
        r.notes = vec![n];
        let x = r.x_of_tick(10.0) + 6.0;
        let y = top_of(&r, 48) + r.rh + 6.0;
        assert_eq!(r.down(1, x, y, false).flags, FX_HOLD);
        r.moved(1, r.x_of_tick(14.0), y);
        assert_eq!((r.notes.len(), r.notes[0].s, r.notes[0].l), (1, 8, 6));
    }

    #[test]
    fn a_finger_on_an_empty_cell_beside_a_note_draws_and_sounds_on_release() {
        let mut r = touch_roll(16.0);
        r.notes = vec![RollNote::new(8, 2, 48, 8, false)];
        let x = r.x_of_tick(11.0);
        let y = top_of(&r, 48) + 9.0;
        assert_eq!(
            r.down(1, x, y, false).flags,
            0,
            "no sound yet: this may be the first finger of a pinch"
        );
        assert_eq!(r.notes.len(), 2);
        assert_eq!(r.notes[1].s, 10);
        let fx = r.up(1, x, y, true);
        assert_eq!((fx.flags, fx.pitch), (FX_COMMIT | FX_AUDITION, 48));
    }

    #[test]
    fn a_tap_on_a_note_removes_it_on_a_touch_screen() {
        let mut r = touch_roll(16.0);
        r.notes = vec![RollNote::new(8, 2, 48, 8, false), RollNote::new(0, 2, 50, 8, false)];
        let (x, y) = (r.x_of_tick(9.0), top_of(&r, 48) + 9.0);
        assert_eq!(r.down(1, x, y, false).flags, FX_HOLD);
        assert_eq!(r.up(1, x, y, true).flags, FX_COMMIT);
        assert_eq!(r.notes.len(), 1);
        assert_eq!(r.notes[0].p, 50);
    }

    #[test]
    fn a_tap_only_near_a_note_keeps_it_and_sounds_it() {
        let mut r = touch_roll(16.0);
        r.notes = vec![RollNote::new(8, 2, 48, 8, false)];
        let (x, y) = (r.x_of_tick(9.0), top_of(&r, 48) - 4.0);
        r.down(1, x, y, false);
        let fx = r.up(1, x, y, true);
        assert_eq!((fx.flags, fx.pitch), (FX_AUDITION, 48));
        assert_eq!(r.notes.len(), 1);
    }

    #[test]
    fn a_held_note_opens_its_menu_and_stays_on_release() {
        let mut r = touch_roll(16.0);
        r.notes = vec![RollNote::new(8, 2, 48, 8, false)];
        let (x, y) = (r.x_of_tick(9.0), top_of(&r, 48) + 9.0);
        r.down(1, x, y, false);
        assert!(r.hold(1));
        assert_eq!(r.up(1, x, y, true).flags & FX_COMMIT, 0);
        assert_eq!(r.notes.len(), 1);
    }

    #[test]
    fn a_tap_on_a_note_keeps_it_with_the_select_tool_or_a_mouse() {
        let mut r = touch_roll(16.0);
        r.set_tool(TOOL_SELECT);
        r.notes = vec![RollNote::new(8, 2, 48, 8, false)];
        let (x, y) = (r.x_of_tick(9.0), top_of(&r, 48) + 9.0);
        r.down(1, x, y, false);
        r.up(1, x, y, true);
        assert_eq!(r.notes.len(), 1);
        r.set_tool(TOOL_DRAW);
        r.set_coarse(false);
        r.down(1, x, y, false);
        r.up(1, x, y, true);
        assert_eq!(r.notes.len(), 1);
    }

    #[test]
    fn a_second_finger_cancels_a_pending_note_without_an_undo_step() {
        let mut r = touch_roll(16.0);
        let (x, y) = (r.x_of_tick(5.0), top_of(&r, 48) + 9.0);
        r.down(1, x, y, false);
        assert_eq!(r.notes.len(), 1);
        let fx = r.down(2, x + 120.0, y + 60.0, false);
        assert_eq!(fx.flags & (FX_COMMIT | FX_AUDITION | FX_HOLD), 0);
        assert!(r.notes.is_empty() && r.gest.is_none() && r.before.is_none());
        r.moved(2, x + 160.0, y + 90.0);
        for (id, up) in [(2, true), (1, false)] {
            assert_eq!(r.up(id, x, y, up).flags & FX_COMMIT, 0);
        }
        assert!(r.notes.is_empty());
    }

    #[test]
    fn a_second_finger_cancels_a_note_drag_and_puts_it_back() {
        let mut r = touch_roll(16.0);
        r.notes = vec![RollNote::new(8, 2, 48, 8, false)];
        let (x, y) = (r.x_of_tick(9.0), top_of(&r, 48) + 9.0);
        r.down(1, x, y, false);
        r.moved(1, x + 44.0, y - 36.0);
        assert_ne!((r.notes[0].s, r.notes[0].p), (8, 48));
        r.down(2, x + 150.0, y + 80.0, false);
        assert_eq!((r.notes[0].s, r.notes[0].p), (8, 48));
        assert_eq!(r.up(1, x, y, true).flags & FX_COMMIT, 0);
        assert_eq!(r.up(2, x, y, true).flags & FX_COMMIT, 0);
    }

    #[test]
    fn pinching_zooms_both_axes_and_leaves_the_notes_alone() {
        let mut r = touch_roll(16.0);
        r.notes = vec![RollNote::new(8, 2, 60, 8, false)];
        let before = r.notes.clone();
        let (ppt, rh) = (r.ppt, r.rh);
        r.down(1, 120.0, 150.0, false);
        r.down(2, 220.0, 250.0, false);
        r.moved(2, 300.0, 330.0);
        assert!(r.ppt > ppt && r.rh > rh, "{} {}", r.ppt, r.rh);
        r.up(2, 300.0, 330.0, true);
        r.moved(1, 60.0, 90.0);
        assert_eq!(
            r.up(1, 60.0, 90.0, true),
            Fx::default(),
            "the finger left behind does nothing"
        );
        assert_eq!(r.notes, before);
    }

    #[test]
    fn a_long_press_survives_a_small_tremor_on_a_touch_screen() {
        let mut r = touch_roll(16.0);
        r.notes = vec![RollNote::new(8, 2, 48, 8, false)];
        let (x, y) = (r.x_of_tick(9.0), top_of(&r, 48) + 9.0);
        r.down(1, x, y, false);
        r.moved(1, x + 7.0, y + 6.0);
        assert_eq!((r.notes[0].s, r.notes[0].p), (8, 48));
        assert!(r.hold(1));
    }

    #[test]
    fn sliding_on_the_keys_scrolls_the_rows_and_lets_the_key_go() {
        let mut r = touch_roll(16.0);
        let y = top_of(&r, 48) + 9.0;
        assert_eq!(r.down(1, 10.0, y, false).flags, FX_KEY);
        let sy = r.sy;
        let fx = r.moved(1, 10.0, y + 40.0);
        assert_eq!((fx.flags, fx.vel), (FX_KEY, 0.0));
        assert!(r.sy < sy);
        assert_eq!(r.moved(1, 10.0, y + 50.0).flags, 0);
    }

    #[test]
    fn dragging_a_note_into_the_right_edge_scrolls_and_carries_it() {
        let mut r = touch_roll(64.0);
        r.notes = vec![RollNote::new(4, 2, 48, 8, false)];
        let y = top_of(&r, 48) + 9.0;
        r.down(1, r.x_of_tick(5.0), y, false);
        let x = r.w - 4.0;
        r.moved(1, x, y);
        let s0 = r.notes[0].s;
        assert_eq!(r.edge_scroll().flags & FX_SCROLL, FX_SCROLL);
        for _ in 0..20 {
            r.edge_scroll();
        }
        assert!(r.sx > 0.0);
        assert!(r.notes[0].s > s0 + 4, "{} {}", s0, r.notes[0].s);
        assert_eq!(r.up(1, x, y, true).flags, FX_COMMIT);
        assert_eq!(r.edge_scroll(), Fx::default(), "nothing held, nothing scrolls");
    }

    #[test]
    fn the_readout_names_the_dragged_note_away_from_the_finger() {
        let mut r = touch_roll(16.0);
        r.notes = vec![RollNote::new(2, 2, 48, 8, false)];
        let (x, y) = (r.x_of_tick(3.0), top_of(&r, 48) + 9.0);
        r.down(1, x, y, false);
        r.moved(1, x + 22.0, y);
        let mut out = Vec::new();
        r.view(0, 0, -1.0, &mut out);
        assert_eq!(&out[20..24], &[1.0, 48.0, 4.0, 2.0]);
        assert!(
            out[24] > KEYS_W + r.gw() / 2.0,
            "the finger is on the left: the readout goes right"
        );
        r.up(1, x + 22.0, y, true);
        r.view(0, 0, -1.0, &mut out);
        assert_eq!(out[20], 0.0);
    }

    #[test]
    fn velocity_steps_reach_the_whole_selection() {
        let mut r = roll();
        r.notes = vec![RollNote::new(0, 2, 48, 8, false), RollNote::new(4, 2, 50, 15, false)];
        assert_eq!(r.key_op(12), 0, "nothing selected");
        r.key_op(0);
        assert_eq!(r.key_op(12), 2);
        assert_eq!((r.notes[0].v, r.notes[1].v), (9, 15));
        assert_eq!(r.key_op(11), 2);
        assert_eq!((r.notes[0].v, r.notes[1].v), (8, 14));
    }

    #[test]
    fn preview_scales_notes_into_the_thumbnail() {
        let mut out = Vec::new();
        preview(&[(0, 16, 40), (16, 16, 44), (40, 2, 44)], 16, 96.0, 28.0, &mut out);
        assert_eq!(out, vec![0.0, 24.0, 47.0, 48.0, 0.0, 47.0]);
    }
}

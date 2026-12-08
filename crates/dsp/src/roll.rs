//! Piano-roll editor of the clip page: notes with a selection, the view transform, hit tests, pointer
//! gestures and the display list the page paints. Positions are CSS pixels of the canvas; time is in
//! clip ticks (1/32 notes).

use crate::clip::{CLIP_MAX_SIXTEENTHS, CLIP_NOTES};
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
/// Set the clip length to `value` sixteenths.
pub const FX_LEN: u32 = 32;
/// First length change of this drag.
pub const FX_LEN_FIRST: u32 = 64;
/// A note is held: ask again with `hold` after the long-press time.
pub const FX_HOLD: u32 = 128;
/// Close the note menu.
pub const FX_CLOSE_MENU: u32 = 256;

/// Number of values before the lists of `Roll::view`.
pub const VIEW_HEAD: usize = 20;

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
    Len {
        undo: bool,
    },
    Vel {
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
}

impl Default for Roll {
    fn default() -> Self {
        Self {
            notes: Vec::new(),
            w: 300.0,
            h: 260.0,
            len: 32,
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
    /// 10 a copy of the selection right after it. Returns 0 nothing, 1 the selection changed, 2 notes changed.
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
        let (mut dt, mut dp, mut dl) = (0, 0, 0);
        match op {
            2 => dt = -gt.min(lo_s),
            3 => dt = gt.min(last - hi_s).max(0),
            4 => dp = (127 - hi_p).min(1),
            5 => dp = -lo_p.min(1),
            6 => dp = if hi_p + 12 <= 127 { 12 } else { 0 },
            7 => dp = if lo_p >= 12 { -12 } else { 0 },
            8 => dl = -gt,
            9 => dl = gt,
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

    fn clamp_view(&mut self, rows: &Rows) {
        let gw = self.gw();
        let len = self.len as f64;
        self.ppt = self.ppt.min(48.0).max(gw / len);
        self.sx = self.sx.min((len - gw / self.ppt).max(0.0)).max(0.0);
        self.rh = self.rh.min(64.0).max(10.0);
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
                self.rh = (gh / span).max(10.0);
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
    /// 13 selection box shown, 14..17 its x, y, w, h, 18 note count, 19 selected count. Then the lists:
    /// rows [y, pitch or -1, 1 black | 2 out of scale | 4 named], lines [x, 0 snap / 1 beat / 2 bar],
    /// labels [x, bar, beat or 0], notes [x, y, w, pitch, alpha, 1 selected | 2 muted | 4 named] and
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
            let flags = n.sel as u32 | (n.m as u32) << 1 | ((wn > 26.0 && rh >= 13.0) as u32) << 2;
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
        ];
        out[..VIEW_HEAD].copy_from_slice(&head);
    }

    // The resize zone runs from inside the right end of a note to a thumb's width past it.
    fn hit_note(&self, rows: &Rows, x: f64, y: f64) -> Option<(usize, bool)> {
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

    fn vel_note_at(&self, x: f64) -> Option<usize> {
        let mut best = None;
        let mut best_d = 20.0;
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
            self.gest = Some((id, Gest::Len { undo: false }));
            return Fx::default();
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
        Fx::audition(p)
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
            Gest::Len { undo } => {
                let len16 = ((tx / 2.0).round() as i32).clamp(1, CLIP_MAX_SIXTEENTHS as i32);
                if len16 * 2 != self.len {
                    fx.flags = FX_LEN | if *undo { 0 } else { FX_LEN_FIRST };
                    fx.value = len16;
                    *undo = true;
                    self.len = len16 * 2;
                }
            }
            Gest::Vel { group, refv, changed } => {
                let v = self.vel_of_y(y);
                for &(k, v0) in group.iter() {
                    if let Some(n) = self.notes.get_mut(k) {
                        n.v = (v0 + v - *refv).clamp(0, 15);
                    }
                }
                *changed |= v != *refv;
            }
            Gest::Key { y0, sy0, moved, .. } => {
                *moved |= (y - *y0).abs() > 8.0;
                if *moved {
                    self.sy = *sy0 - (y - *y0) / self.rh;
                }
            }
            Gest::Erase { changed } => *changed |= self.erase_at(&rows, x, y),
            Gest::Box { x0, y0, moved } => {
                *moved |= (x - *x0).hypot(y - *y0) > 8.0;
                self.boxr = Some([*x0, *y0, x, y]);
            }
            Gest::Draw { i, x0, l0, moved } => {
                *moved |= (x - *x0).abs() > 10.0;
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
                moved,
            } => {
                *moved |= (x - *x0).hypot(y - *y0) > 9.0;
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
                    let dt = grid_round(tx - self.tick_at_x(*x0), gt);
                    let dt = dt.min(self.len - 1 - smax).max(-smin);
                    let dr = if rows.is_some() {
                        0
                    } else {
                        ((y - *y0) / self.rh).round() as i32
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
            Gest::Draw { .. } if up => Fx::flag(FX_COMMIT),
            Gest::Drag { moved: true, .. } if up => Fx::flag(FX_COMMIT),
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
            let mut fx = self.cancel();
            fx.flags |= FX_CLOSE_MENU;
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
        assert_eq!(fx.flags, FX_LEN | FX_LEN_FIRST);
        assert_eq!(fx.value, 8);
        assert_eq!(r.moved(1, r.x_of_tick(24.0), 5.0).flags, FX_LEN);
        r.up(1, 0.0, 5.0, true);
        let (_, y) = at(&r, 0.0, 48);
        let fx = r.down(1, 10.0, y, false);
        assert_eq!((fx.flags, fx.pitch), (FX_KEY, 48));
        assert_eq!(r.up(1, 10.0, y, true).vel, 0.0);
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
        r.notes = (0..70).rev().map(|i| RollNote::new(i, 1, 40, 8, false)).collect();
        r.trim();
        assert_eq!(r.notes.len(), CLIP_NOTES);
        assert_eq!(r.notes[0].s, 0);
        let mut other = r.notes.clone();
        other.reverse();
        assert!(r.same_notes(&other));
        other[0].v = 1;
        assert!(!r.same_notes(&other));
    }

    #[test]
    fn preview_scales_notes_into_the_thumbnail() {
        let mut out = Vec::new();
        preview(&[(0, 16, 40), (16, 16, 44), (40, 2, 44)], 16, 96.0, 28.0, &mut out);
        assert_eq!(out, vec![0.0, 24.0, 47.0, 48.0, 0.0, 47.0]);
    }
}

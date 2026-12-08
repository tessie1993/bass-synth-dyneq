//! The REC screen: view transform, ruler grid, hit tests, pointer gestures, takes and imports as the
//! page sees them, and the display list the page paints verbatim. The page forwards pointer events
//! and draws; what a drag does, where it snaps and what is drawn is decided here, so a phone and a
//! desktop behave the same and every behaviour is tested here.

use std::collections::HashMap;
use std::rc::Rc;

use crate::edit::{mask_all, Editor, Pass, Selection, Snap, REPEAT_MAX};
use crate::history::same;
use crate::model::{BlockState, Clip, LoopRegion, Source, Track, BLOCK, COLOURS, SUM_VALUES};
use crate::pool::{SUM_L1_AT, SUM_L2_AT};
use crate::{beat_frame, db_to_gain, BLOCK_FRAMES, CLIP_GAIN_MAX_DB, CLIP_GAIN_MIN_DB, MAX_TRACKS, SUM_L0, SUM_L1};

pub const TOOL_SELECT: u32 = 0;
pub const TOOL_MOVE: u32 = 1;
pub const TOOL_CUT: u32 = 2;

/// The document changed: send the dirty playlists, save.
pub const FX_COMMIT: u32 = 1;
pub const FX_REPAINT: u32 = 2;
/// Seek the transport to res[0].
pub const FX_SEEK: u32 = 4;
/// The loop region is res[0] (start) and res[1] (length, 0 off).
pub const FX_LOOP: u32 = 8;
/// Push a value to the worklet: track res[0] field res[1] = res[2] (res[2] = -1 after a command:
/// resend every track), or master id res[0] = res[1].
pub const FX_PARAM: u32 = 16;
/// Start the long-press timer, then call hold.
pub const FX_HOLD: u32 = 32;
/// Open a menu: res[0] 0 clip / 1 track, res[1] its id or index, res[2], res[3] x, y.
pub const FX_MENU: u32 = 64;
/// Run the job in bytes.
pub const FX_JOB: u32 = 128;
/// Released audio waits in the freed list.
pub const FX_FREED: u32 = 256;
/// A limit was reached; res[0] says which (FULL_*).
pub const FX_FULL: u32 = 512;

pub const FULL_TRACKS: f64 = 1.0;
pub const FULL_TIMELINE: f64 = 2.0;
pub const FULL_CLIPS: f64 = 3.0;

pub const MOD_SHIFT: u32 = 1;
pub const MOD_CTRL: u32 = 2;
pub const MOD_ALT: u32 = 4;
/// The pointer is a finger or a pen: touch-sized targets.
pub const MOD_TOUCH: u32 = 8;

pub const CMD_SPLIT: u32 = 0;
pub const CMD_DELETE: u32 = 1;
pub const CMD_CUT: u32 = 2;
pub const CMD_COPY: u32 = 3;
pub const CMD_PASTE: u32 = 4;
pub const CMD_DUPLICATE: u32 = 5;
pub const CMD_REPEAT: u32 = 6;
pub const CMD_CROP: u32 = 7;
pub const CMD_REVERSE: u32 = 8;
pub const CMD_FADE_IN: u32 = 9;
pub const CMD_FADE_OUT: u32 = 10;
pub const CMD_GAIN: u32 = 11;
pub const CMD_NORMALISE_APPLY: u32 = 12;
pub const CMD_SELECT_ALL: u32 = 13;
pub const CMD_SELECT_NONE: u32 = 14;
pub const CMD_LOOP_FROM_SELECTION: u32 = 15;
pub const CMD_TRACK_ADD: u32 = 16;
pub const CMD_TRACK_REMOVE: u32 = 17;
pub const CMD_TRACK_CLEAR: u32 = 18;
pub const CMD_UNDO: u32 = 19;
pub const CMD_REDO: u32 = 20;
pub const CMD_CLEAR_HISTORY: u32 = 21;
pub const CMD_FREE_UNUSED: u32 = 22;

/// Track fields; 0..=3 are also the worklet's rec_track_set fields.
pub const F_GAIN: u32 = 0;
pub const F_PAN: u32 = 1;
pub const F_MUTE: u32 = 2;
pub const F_SOLO: u32 = 3;
pub const F_INPUT: u32 = 4;
pub const F_MONITOR: u32 = 5;
pub const F_ARM: u32 = 6;
pub const F_COLOUR: u32 = 7;

pub const PHASE_BEGIN: u32 = 0;
pub const PHASE_MOVE: u32 = 1;
pub const PHASE_END: u32 = 2;

pub const LANE_ARMED: u32 = 1;
pub const LANE_MUTED: u32 = 2;
pub const LANE_SOLOED: u32 = 4;
pub const LANE_TARGET: u32 = 8;
pub const LANE_FOCUS: u32 = 16;
pub const LANE_RANGE: u32 = 32;

pub const CLIP_SELECTED: u32 = 1;
pub const CLIP_REVERSED: u32 = 2;
pub const CLIP_DIMMED: u32 = 4;
pub const CLIP_LOADING: u32 = 8;
pub const CLIP_LIVE: u32 = 16;
pub const CLIP_MOVING: u32 = 32;
/// Too narrow for handles: only body and edges.
pub const CLIP_SMALL: u32 = 64;

pub const MARK_MARQUEE: f64 = 0.0;
pub const MARK_RANGE: f64 = 1.0;
pub const MARK_GHOST: f64 = 2.0;
pub const MARK_SNAP: f64 = 3.0;
pub const MARK_REPEAT: f64 = 4.0;

pub const CUR_DEFAULT: u32 = 0;
pub const CUR_MOVE: u32 = 1;
pub const CUR_TRIM: u32 = 2;
pub const CUR_FADE: u32 = 3;
pub const CUR_GAIN: u32 = 4;
pub const CUR_SPLIT: u32 = 5;
pub const CUR_RANGE: u32 = 6;
pub const CUR_LOOP: u32 = 7;
pub const CUR_REPEAT: u32 = 8;

/// Values before the lists of `Screen::display`.
pub const VIEW_HEAD: usize = 24;
pub const LINE_REC: usize = 2;
pub const LABEL_REC: usize = 4;
pub const LANE_REC: usize = 4;
pub const CLIP_REC: usize = 11;
pub const COL_REC: usize = 4;
pub const MARK_REC: usize = 5;
pub const METER_REC: usize = 6;

/// Magnets (clip edges, loop edges, the cursor) catch within this many pixels.
pub const SNAP_PX: f64 = 8.0;
/// Minimum touch target edge in CSS pixels.
pub const TOUCH_TARGET: f64 = 44.0;
pub const SLOP_FINE: f64 = 6.0;
/// Most zoomed in: 64 pixels per frame.
pub const FPP_MIN: f64 = 1.0 / 64.0;
pub const CLIP_PAD: f64 = 2.0;
pub const GAIN_DB_PER_PX: f64 = 0.25;
pub const MIN_LINE_PX: f64 = 6.0;
pub const LABEL_PX: f64 = 48.0;
pub const MAX_LINES: usize = 4_096;
/// Per-track post-fader peaks (dBFS) sit at this offset of the worklet's telemetry.
pub const TELE_TRACKS_AT: usize = 16;
pub const TELE_MASTER_L: usize = crate::meter::TELE_TRUE_PEAK_L;
pub const TELE_MASTER_R: usize = crate::meter::TELE_TRUE_PEAK_R;
pub const METER_FLOOR_DB: f32 = -60.0;

pub const REASON_STOP: u32 = 0;
pub const REASON_POOL: u32 = 1;
pub const REASON_END: u32 = 2;
pub const REASON_TARGETS: u32 = 3;

// ---- waveform summaries ----

#[derive(Clone, Copy)]
struct Acc {
    min: f32,
    max: f32,
    sq: f64,
    n: u32,
}

impl Acc {
    const EMPTY: Acc = Acc {
        min: f32::INFINITY,
        max: f32::NEG_INFINITY,
        sq: 0.0,
        n: 0,
    };

    fn push(&mut self, x: f32) {
        self.min = self.min.min(x);
        self.max = self.max.max(x);
        self.sq += x as f64 * x as f64;
        self.n += 1;
    }

    fn fold(&mut self, o: &Acc) {
        self.min = self.min.min(o.min);
        self.max = self.max.max(o.max);
        self.sq += o.sq;
        self.n += o.n;
    }

    fn emit(&self, out: &mut [i16], entry: usize) {
        let v = if self.n == 0 {
            [0, 0, 0]
        } else {
            let rms = (self.sq / self.n as f64).sqrt() as f32;
            [quantise(self.min), quantise(self.max), quantise(rms)]
        };
        if let Some(o) = out.get_mut(entry * 3..entry * 3 + 3) {
            o.copy_from_slice(&v);
        }
    }
}

fn quantise(x: f32) -> i16 {
    (x * 32_767.0).round().clamp(-32_768.0, 32_767.0) as i16
}

/// One block's summaries (SUM_VALUES values: min, max, rms per entry at 256, 4,096 and 16,384
/// frames, channels folded), accumulated in the order the worklet uses while recording, so an
/// imported block and a recorded one summarise identically.
pub fn summarise(left: &[f32], right: Option<&[f32]>, out: &mut [i16]) {
    let n = out.len().min(SUM_VALUES);
    out[..n].fill(0);
    let frames = match right {
        Some(r) => left.len().min(r.len()),
        None => left.len(),
    }
    .min(BLOCK_FRAMES);
    let mut acc = [Acc::EMPTY; 3];
    for i in 0..frames {
        acc[0].push(left[i]);
        if let Some(r) = right {
            acc[0].push(r[i]);
        }
        let done = i + 1;
        if done % SUM_L0 == 0 {
            let a = acc[0];
            a.emit(out, done / SUM_L0 - 1);
            acc[1].fold(&a);
            acc[0] = Acc::EMPTY;
        }
        if done % SUM_L1 == 0 {
            let a = acc[1];
            a.emit(out, SUM_L1_AT + done / SUM_L1 - 1);
            acc[2].fold(&a);
            acc[1] = Acc::EMPTY;
        }
        if done == BLOCK_FRAMES {
            acc[2].emit(out, SUM_L2_AT);
            acc[2] = Acc::EMPTY;
        }
    }
    if acc[0].n > 0 {
        let a = acc[0];
        a.emit(out, frames / SUM_L0);
        acc[1].fold(&a);
    }
    if acc[1].n > 0 {
        let a = acc[1];
        a.emit(out, SUM_L1_AT + frames / SUM_L1);
        acc[2].fold(&a);
    }
    if acc[2].n > 0 {
        acc[2].emit(out, SUM_L2_AT);
    }
}

/// Summary level for a column spanning `span` source frames: the coarsest whose entries are not
/// wider than the column. Returns (frames per entry, first entry of the level within a block).
pub fn summary_level(span: i64) -> (i64, usize) {
    if span >= BLOCK {
        (BLOCK, SUM_L2_AT)
    } else if span >= SUM_L1 as i64 {
        (SUM_L1 as i64, SUM_L1_AT)
    } else {
        (SUM_L0 as i64, 0)
    }
}

/// (min, max, rms) of source frames [a, b) read from block summaries; entries that straddle the
/// ends count whole.
pub fn summary_column(sums: &[i16], frames: i64, a: i64, b: i64) -> Option<(f32, f32, f32)> {
    let (a, b) = (a.max(0), b.min(frames));
    if b <= a {
        return None;
    }
    let (size, at) = summary_level(b - a);
    let (mut lo, mut hi, mut sq, mut n) = (f32::INFINITY, f32::NEG_INFINITY, 0.0f64, 0u32);
    let mut g = a / size;
    while g * size < b {
        let f = g * size;
        let e = (f / BLOCK) as usize * SUM_VALUES + (at + ((f % BLOCK) / size) as usize) * 3;
        if let Some(v) = sums.get(e..e + 3) {
            lo = lo.min(v[0] as f32 / 32_767.0);
            hi = hi.max(v[1] as f32 / 32_767.0);
            let r = v[2] as f64 / 32_767.0;
            sq += r * r;
            n += 1;
        }
        g += 1;
    }
    if n == 0 {
        None
    } else {
        Some((lo, hi, (sq / n as f64).sqrt() as f32))
    }
}

/// A clip-like window onto a source: what a waveform is drawn from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Win {
    pub start: i64,
    pub len: i64,
    pub src_off: i64,
    pub reverse: bool,
    pub gain: f32,
}

impl Win {
    pub fn of(c: &Clip) -> Win {
        Win {
            start: c.start,
            len: c.len,
            src_off: c.src_off,
            reverse: c.reverse,
            gain: db_to_gain(c.gain_db, CLIP_GAIN_MIN_DB),
        }
    }

    /// Source frames [a, b) read by timeline frames [fa, fb) of the window.
    pub fn source_span(&self, fa: i64, fb: i64) -> Option<(i64, i64)> {
        let k0 = (fa - self.start).max(0);
        let k1 = (fb - self.start).min(self.len);
        if k1 <= k0 {
            return None;
        }
        Some(if self.reverse {
            (self.src_off + self.len - k1, self.src_off + self.len - k0)
        } else {
            (self.src_off + k0, self.src_off + k1)
        })
    }
}

/// Height of the gain line inside a clip, 0 at the bottom (CLIP_GAIN_MIN_DB) to 1 at the top.
pub fn gain_pos(db: f32) -> f64 {
    ((db - CLIP_GAIN_MIN_DB) / (CLIP_GAIN_MAX_DB - CLIP_GAIN_MIN_DB)).clamp(0.0, 1.0) as f64
}

fn gain_y(top: f64, h: f64, db: f32) -> f64 {
    top + h * (1.0 - gain_pos(db))
}

fn finite_or(v: f64, d: f64) -> f64 {
    if v.is_finite() {
        v
    } else {
        d
    }
}

// ---- view transform ----

/// Canvas geometry and the time / lane transform. Time runs right of `header_w`, lanes below
/// `ruler_h`. Hit slop and drag thresholds are parameters: mouse and touch differ only there.
#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub w: f64,
    pub h: f64,
    pub compact: bool,
    pub header_w: f64,
    pub ruler_h: f64,
    pub lane_h: f64,
    pub slop_fine: f64,
    pub slop_touch: f64,
    pub drag_fine: f64,
    pub drag_touch: f64,
    /// Frames per pixel.
    pub fpp: f64,
    /// Frame at the left edge of the timeline.
    pub scroll: f64,
    pub scroll_y: f64,
    pub rate: f64,
    pub bpm: f64,
    pub max_frames: i64,
}

impl View {
    pub fn new(rate: f64, bpm: f64, max_frames: i64) -> View {
        let rate = if rate.is_finite() && rate > 0.0 { rate } else { 48_000.0 };
        let mut v = View {
            w: 0.0,
            h: 0.0,
            compact: false,
            header_w: 0.0,
            ruler_h: 0.0,
            lane_h: 0.0,
            slop_fine: SLOP_FINE,
            slop_touch: TOUCH_TARGET / 2.0,
            drag_fine: 4.0,
            drag_touch: 10.0,
            fpp: rate / 100.0,
            scroll: 0.0,
            scroll_y: 0.0,
            rate,
            bpm: if bpm > 0.0 { bpm } else { 120.0 },
            max_frames: max_frames.max(1),
        };
        v.set_size(800.0, 400.0, false);
        v
    }

    /// Canvas size in CSS pixels; `compact` is the phone layout (44 px headers, touch lanes).
    pub fn set_size(&mut self, w: f64, h: f64, compact: bool) {
        self.w = if w.is_finite() && w > 0.0 { w } else { 800.0 };
        self.h = if h.is_finite() && h > 0.0 { h } else { 400.0 };
        self.compact = compact;
        if compact {
            self.header_w = TOUCH_TARGET;
            self.ruler_h = 32.0;
            self.lane_h = 64.0;
        } else {
            self.header_w = 168.0;
            self.ruler_h = 36.0;
            self.lane_h = 72.0;
        }
    }

    pub fn slop(&self, touch: bool) -> f64 {
        if touch {
            self.slop_touch
        } else {
            self.slop_fine
        }
    }

    pub fn drag_px(&self, touch: bool) -> f64 {
        if touch {
            self.drag_touch
        } else {
            self.drag_fine
        }
    }

    pub fn fpp_max(&self) -> f64 {
        (self.max_frames as f64 / 64.0).max(FPP_MIN)
    }

    pub fn lanes_w(&self) -> f64 {
        (self.w - self.header_w).max(1.0)
    }

    pub fn clip_h(&self) -> f64 {
        (self.lane_h - 2.0 * CLIP_PAD).max(1.0)
    }

    pub fn x_of(&self, frame: i64) -> f64 {
        self.x_of_f(frame as f64)
    }

    pub fn x_of_f(&self, frame: f64) -> f64 {
        self.header_w + (frame - self.scroll) / self.fpp
    }

    pub fn frame_f(&self, x: f64) -> f64 {
        self.scroll + (x - self.header_w) * self.fpp
    }

    /// The frame under `x`, inside the timeline.
    pub fn frame_at(&self, x: f64) -> i64 {
        let f = self.frame_f(x);
        if f.is_nan() {
            return 0;
        }
        f.round().clamp(0.0, self.max_frames as f64) as i64
    }

    /// Timeline frames a pixel column covers: [fa, fb), at least one frame.
    pub fn column_frames(&self, px: f64) -> (i64, i64) {
        let lim = self.max_frames as f64 + 1.0;
        let fa = self.frame_f(px).floor().clamp(-lim, lim) as i64;
        let fb = self.frame_f(px + 1.0).floor().clamp(-lim, lim) as i64;
        (fa, fb.max(fa + 1))
    }

    pub fn lane_top(&self, track: usize) -> f64 {
        self.ruler_h + track as f64 * self.lane_h - self.scroll_y
    }

    pub fn track_at(&self, y: f64, tracks: usize) -> Option<usize> {
        if !(y >= self.ruler_h) {
            return None;
        }
        let i = ((y - self.ruler_h + self.scroll_y) / self.lane_h).floor();
        if i >= 0.0 && i < tracks as f64 {
            Some(i as usize)
        } else {
            None
        }
    }

    /// The lane under `y`, held inside the track list (for drags across lanes).
    pub fn lane_at(&self, y: f64, tracks: usize) -> usize {
        let i = ((finite_or(y, 0.0) - self.ruler_h + self.scroll_y) / self.lane_h).floor();
        i.clamp(0.0, tracks.saturating_sub(1) as f64) as usize
    }

    pub fn clamp(&mut self, tracks: usize) {
        self.fpp = finite_or(self.fpp, self.fpp_max()).clamp(FPP_MIN, self.fpp_max());
        let max_scroll = (self.max_frames as f64 - self.lanes_w() * self.fpp).max(0.0);
        self.scroll = finite_or(self.scroll, 0.0).clamp(0.0, max_scroll);
        let content = (tracks as f64 + 1.0) * self.lane_h;
        let room = (self.h - self.ruler_h).max(0.0);
        self.scroll_y = finite_or(self.scroll_y, 0.0).clamp(0.0, (content - room).max(0.0));
    }

    /// `factor` > 1 zooms in; the frame under `anchor_x` stays under it.
    pub fn zoom(&mut self, factor: f64, anchor_x: f64, tracks: usize) {
        if !(factor.is_finite() && factor > 0.0) {
            return;
        }
        let ax = if anchor_x.is_finite() {
            anchor_x.clamp(self.header_w, self.w)
        } else {
            self.header_w + self.lanes_w() / 2.0
        };
        let f = self.frame_f(ax);
        self.fpp /= factor;
        self.clamp(tracks);
        self.scroll = f - (ax - self.header_w) * self.fpp;
        self.clamp(tracks);
    }

    /// Shows frames [from, to) with a small margin.
    pub fn fit(&mut self, from: i64, to: i64, tracks: usize) {
        let span = (to - from).max(1) as f64;
        let margin = span * 0.04;
        self.fpp = (span + 2.0 * margin) / self.lanes_w();
        self.clamp(tracks);
        self.scroll = from as f64 - margin;
        self.clamp(tracks);
    }

    /// The grid frame nearest `t` at the view's tempo.
    pub fn grid(&self, t: i64, snap: Snap) -> i64 {
        snap.frame(t, self.bpm, self.rate).clamp(0, self.max_frames)
    }

    /// Waveform columns of `win` for pixels [x_from, x_to): (x, min, max, rms) each, clip gain
    /// applied. Returns how many were written.
    pub fn columns(&self, sums: &[i16], frames: i64, win: &Win, x_from: f64, x_to: f64, out: &mut Vec<f64>) -> usize {
        let (x_from, x_to) = (x_from.max(0.0), x_to.min(self.w));
        if !(x_from < x_to) {
            return 0;
        }
        let g = win.gain;
        let cl = |v: f32| (v * g).clamp(-1.0, 1.0) as f64;
        let mut n = 0;
        let mut px = x_from.floor();
        while px < x_to {
            let (fa, fb) = self.column_frames(px);
            if let Some((a, b)) = win.source_span(fa, fb) {
                if let Some((lo, hi, rms)) = summary_column(sums, frames, a, b) {
                    out.extend([px, cl(lo), cl(hi), cl(rms)]);
                    n += 1;
                }
            }
            px += 1.0;
        }
        n
    }
}

// ---- hits and gestures ----

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Body,
    Left,
    Right,
    FadeIn,
    FadeOut,
    Gain,
    Repeat,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    None,
    Ruler { frame: i64 },
    LoopStart,
    LoopEnd,
    Header { track: usize },
    Lane { track: usize, frame: i64 },
    Clip { id: u32, track: usize, part: Part },
}

#[derive(Clone, Debug)]
enum Gest {
    Press {
        hit: Hit,
        x0: f64,
        y0: f64,
    },
    Idle,
    Move {
        anchor: u32,
        ids: Vec<u32>,
        grab: f64,
        track0: usize,
        dt: i64,
        dtrack: i64,
    },
    Trim {
        id: u32,
        left: bool,
    },
    Fade {
        id: u32,
        out: bool,
    },
    Gain {
        id: u32,
        db0: f32,
        y0: f64,
    },
    Slip {
        id: u32,
        x0: f64,
        off0: i64,
    },
    Repeat {
        id: u32,
        n: u32,
    },
    Range {
        f0: i64,
        t0: usize,
    },
    Marquee {
        x0: f64,
        y0: f64,
        x1: f64,
        y1: f64,
    },
    Loop {
        f0: i64,
    },
    Brace {
        start_edge: bool,
    },
}

// What a pointer gesture may change, as it was when the pointer went down.
#[derive(Clone, Debug)]
struct Saved {
    tracks: Vec<Rc<Track>>,
    selection: Selection,
    loop_region: LoopRegion,
    cursor: i64,
    marked: bool,
}

#[derive(Clone, Copy, Debug)]
struct Pinch {
    d0: f64,
    fpp0: f64,
    frame: f64,
    cy0: f64,
    sy0: f64,
}

/// A recording in progress: the growing source and the passes the worklet reported.
#[derive(Debug)]
pub struct Take {
    pub source: Source,
    pub start: i64,
    pub targets: Vec<usize>,
    pub passes: Vec<Pass>,
    pub looping: bool,
}

/// The document with its editor, the view, the pointer state machine and the audio on its way in.
pub struct Screen {
    pub ed: Editor,
    pub view: View,
    /// Extra results of the last call that documents them.
    pub res: [f64; 8],
    tool: u32,
    mods: u32,
    pts: Vec<(i32, f64, f64)>,
    gest: Option<(i32, Gest)>,
    saved: Option<Saved>,
    pinch: Option<Pinch>,
    blocked: bool,
    hover: (f64, f64),
    hover_kind: u32,
    snap_line: Option<i64>,
    dirty: u32,
    freed: Vec<(u32, u32, u32)>,
    sums: HashMap<u32, Vec<i16>>,
    loading: Vec<u32>,
    take: Option<Take>,
    imports: Vec<Source>,
    tele: Vec<f32>,
    notice: String,
    param_gesture: bool,
}

fn has(mask: u32, i: usize) -> bool {
    i < 32 && mask & (1u32 << i) != 0
}

fn clock(frame: i64, rate: f64) -> String {
    let ms = (frame.max(0) as f64 / rate * 1_000.0).round() as i64;
    format!("{}:{:02}.{:03}", ms / 60_000, (ms / 1_000) % 60, ms % 1_000)
}

impl Screen {
    pub fn new(rate: f64) -> Screen {
        let rate = if rate.is_finite() && rate >= 1_000.0 {
            rate
        } else {
            48_000.0
        };
        let ed = Editor::new(rate, 120.0);
        let view = View::new(rate, 120.0, ed.project.max_frames());
        Screen {
            ed,
            view,
            res: [0.0; 8],
            tool: TOOL_SELECT,
            mods: 0,
            pts: Vec::new(),
            gest: None,
            saved: None,
            pinch: None,
            blocked: false,
            hover: (0.0, 0.0),
            hover_kind: CUR_DEFAULT,
            snap_line: None,
            dirty: 0,
            freed: Vec::new(),
            sums: HashMap::new(),
            loading: Vec::new(),
            take: None,
            imports: Vec::new(),
            tele: Vec::new(),
            notice: String::new(),
            param_gesture: false,
        }
    }

    fn n(&self) -> usize {
        self.ed.project.tracks.len()
    }

    pub fn tool(&self) -> u32 {
        self.tool
    }

    pub fn set_tool(&mut self, t: u32) -> u32 {
        self.cancel();
        self.tool = t.min(TOOL_CUT);
        self.tool
    }

    pub fn set_snap(&mut self, i: usize) -> u32 {
        self.ed.snap = Snap::from_index(i);
        self.ed.snap.index() as u32
    }

    /// Tracks whose playlist must be sent again, as bits.
    pub fn take_dirty(&mut self) -> u32 {
        self.ed.take_dirty() | std::mem::take(&mut self.dirty)
    }

    /// Released audio since the last call: (source, first block, end block); end u32::MAX means
    /// the whole source.
    pub fn take_freed(&mut self) -> Vec<(u32, u32, u32)> {
        self.collect_freed();
        std::mem::take(&mut self.freed)
    }

    pub fn freed_pending(&self) -> bool {
        !self.freed.is_empty()
    }

    fn collect_freed(&mut self) -> u32 {
        let ids = self.ed.take_freed();
        if ids.is_empty() {
            return 0;
        }
        for id in ids {
            self.sums.remove(&id);
            self.loading.retain(|&s| s != id);
            self.freed.push((id, 0, u32::MAX));
        }
        FX_FREED
    }

    /// The worklet's telemetry floats, drawn as meters by the next display list.
    pub fn set_tele(&mut self, tele: &[f32]) {
        self.tele.clear();
        self.tele.extend_from_slice(tele);
    }

    pub fn notice(&self) -> &str {
        &self.notice
    }

    // ---- view ----

    pub fn set_size(&mut self, w: f64, h: f64, compact: bool) {
        self.view.set_size(w, h, compact);
        let n = self.n();
        self.view.clamp(n);
    }

    pub fn zoom(&mut self, factor: f64, anchor_x: f64) {
        let n = self.n();
        self.view.zoom(factor, anchor_x, n);
    }

    /// Mouse wheel: `zoom` zooms time about the pointer, `across` scrolls time, else the lanes
    /// scroll (time when every lane is visible). `delta` is in pixels.
    pub fn wheel(&mut self, delta: f64, zoom: bool, across: bool) {
        if !delta.is_finite() {
            return;
        }
        let n = self.n();
        if zoom {
            self.view.zoom((-delta * 0.002).exp(), self.hover.0, n);
            return;
        }
        let content = (n as f64 + 1.0) * self.view.lane_h;
        if across || content <= self.view.h - self.view.ruler_h {
            self.view.scroll += delta * self.view.fpp;
        } else {
            self.view.scroll_y += delta;
        }
        self.view.clamp(n);
    }

    /// 0 the song, 1 the selection, 2 the loop region.
    pub fn fit(&mut self, what: u32) {
        let p = &self.ed.project;
        let song = (0, p.end().max(beat_frame(16.0, self.view.bpm, self.view.rate)));
        let span = match what {
            1 => match &self.ed.selection {
                Selection::Range { from, to, .. } => (*from, *to),
                Selection::Clips(ids) => {
                    let clips: Vec<&Clip> = ids.iter().filter_map(|&id| p.clip(id)).collect();
                    match (clips.iter().map(|c| c.start).min(), clips.iter().map(|c| c.end()).max()) {
                        (Some(a), Some(b)) => (a, b),
                        _ => song,
                    }
                }
                Selection::None => song,
            },
            2 if p.loop_region.len > 0 => (p.loop_region.start, p.loop_region.start + p.loop_region.len),
            _ => song,
        };
        let n = self.n();
        self.view.fit(span.0, span.1, n);
    }

    // ---- snapping ----

    fn magnets(&self, skip: &[u32]) -> Vec<i64> {
        let p = &self.ed.project;
        let mut m = vec![p.cursor];
        if p.loop_region.len > 0 {
            m.push(p.loop_region.start);
            m.push(p.loop_region.start + p.loop_region.len);
        }
        for t in &p.tracks {
            for c in t.clips().iter().filter(|c| !skip.contains(&c.id)) {
                m.push(c.start);
                m.push(c.end());
            }
        }
        m
    }

    /// Where `raw` lands: on a magnet (clip edge, loop edge or the cursor) within SNAP_PX pixels of
    /// `raw + o` for one of `offsets`, else on the grid; unchanged with snap off or `free`. Also
    /// returns the magnet it stuck to.
    pub fn snap_frame(&self, raw: i64, offsets: &[i64], skip: &[u32], free: bool) -> (i64, Option<i64>) {
        if free || self.ed.snap == Snap::Off {
            return (raw, None);
        }
        let tol = SNAP_PX * self.view.fpp;
        let mut best: Option<(i64, i64, i64)> = None;
        for m in self.magnets(skip) {
            for &o in offsets {
                let d = (m - (raw + o)).abs();
                let better = match best {
                    Some(b) => d < b.0,
                    None => true,
                };
                if d as f64 <= tol && better {
                    best = Some((d, m - o, m));
                }
            }
        }
        match best {
            Some((_, f, m)) => (f, Some(m)),
            None => (self.view.grid(raw, self.ed.snap), None),
        }
    }

    fn make_loop(&self, a: i64, b: i64) -> LoopRegion {
        let (a, b) = (a.max(0), b.min(self.view.max_frames));
        if b <= a {
            return LoopRegion::default();
        }
        let v = &self.view;
        let s = self.ed.snap;
        let on_grid = s != Snap::Off && v.grid(a, s) == a && v.grid(b, s) == b;
        let fpm = 60.0 * v.rate;
        LoopRegion {
            start: a,
            len: b - a,
            beats: if on_grid {
                Some((a as f64 * v.bpm / fpm, (b - a) as f64 * v.bpm / fpm))
            } else {
                None
            },
        }
    }

    // ---- hit testing ----

    /// What is under (x, y). Where targets overlap: fade handles, then the repeat handle, then the
    /// gain grip, then edges, then the body; among equals the nearest, then the clip holding x.
    pub fn hit(&self, x: f64, y: f64, touch: bool) -> Hit {
        let v = &self.view;
        if !(x.is_finite() && y.is_finite()) || x < 0.0 || y < 0.0 || x > v.w || y > v.h {
            return Hit::None;
        }
        let slop = v.slop(touch);
        if y < v.ruler_h {
            if x < v.header_w {
                return Hit::None;
            }
            let lr = self.ed.project.loop_region;
            if lr.len > 0 {
                let ds = (x - v.x_of(lr.start)).abs();
                let de = (x - v.x_of(lr.start + lr.len)).abs();
                if de <= slop && de < ds {
                    return Hit::LoopEnd;
                }
                if ds <= slop {
                    return Hit::LoopStart;
                }
            }
            return Hit::Ruler { frame: v.frame_at(x) };
        }
        let track = match v.track_at(y, self.n()) {
            Some(t) => t,
            None => return Hit::None,
        };
        if x < v.header_w {
            return Hit::Header { track };
        }
        let handles = self.tool == TOOL_MOVE || (self.tool == TOOL_SELECT && !touch);
        let top = v.lane_top(track) + CLIP_PAD;
        let bottom = top + v.clip_h();
        let mut best: Option<(u32, f64, bool, Hit)> = None;
        for c in self.ed.project.tracks[track].clips() {
            let (x0, x1) = (v.x_of(c.start), v.x_of(c.end()));
            if x < x0 - slop || x > x1 + slop {
                continue;
            }
            let inside = x >= x0 && x < x1;
            let mut offer = |rank: u32, dist: f64, part: Part| {
                let better = match best {
                    None => true,
                    Some((r, d, ins, _)) => rank < r || (rank == r && (dist < d || (dist == d && inside && !ins))),
                };
                if better {
                    best = Some((rank, dist, inside, Hit::Clip { id: c.id, track, part }));
                }
            };
            if handles {
                let wpx = x1 - x0;
                if wpx >= 2.0 * slop {
                    if (y - top).abs() <= slop {
                        let fi = v.x_of(c.start + c.fade_in);
                        let fo = v.x_of(c.end() - c.fade_out);
                        if (x - fi).abs() <= slop {
                            offer(0, (x - fi).abs(), Part::FadeIn);
                        }
                        if (x - fo).abs() <= slop {
                            offer(0, (x - fo).abs(), Part::FadeOut);
                        }
                    }
                    if (y - bottom).abs() <= slop && (x - x1).abs() <= slop {
                        offer(1, (x - x1).abs(), Part::Repeat);
                    }
                    let gy = gain_y(top, v.clip_h(), c.gain_db);
                    if (y - gy).abs() <= slop && (x - (x0 + x1) / 2.0).abs() <= slop {
                        offer(2, (y - gy).abs(), Part::Gain);
                    }
                }
                let inner = slop.min(wpx / 3.0);
                if x >= x0 - slop && x <= x0 + inner {
                    offer(3, (x - x0).abs(), Part::Left);
                }
                if x >= x1 - inner && x <= x1 + slop {
                    offer(3, (x - x1).abs(), Part::Right);
                }
            }
            if inside {
                offer(4, 0.0, Part::Body);
            }
        }
        match best {
            Some(b) => b.3,
            None => Hit::Lane {
                track,
                frame: v.frame_at(x),
            },
        }
    }

    fn cursor_kind(&self, hit: Hit) -> u32 {
        match hit {
            Hit::Clip { part, .. } if self.tool == TOOL_CUT => {
                if part == Part::Body {
                    CUR_SPLIT
                } else {
                    CUR_DEFAULT
                }
            }
            Hit::Clip { part, .. } => match part {
                Part::Body => CUR_MOVE,
                Part::Left | Part::Right => CUR_TRIM,
                Part::FadeIn | Part::FadeOut => CUR_FADE,
                Part::Gain => CUR_GAIN,
                Part::Repeat => CUR_REPEAT,
            },
            Hit::Lane { .. } if self.tool == TOOL_SELECT => CUR_RANGE,
            Hit::LoopStart | Hit::LoopEnd => CUR_LOOP,
            _ => CUR_DEFAULT,
        }
    }

    // ---- pointer ----

    fn point(&mut self, id: i32, x: f64, y: f64) -> bool {
        match self.pts.iter_mut().find(|p| p.0 == id) {
            Some(p) => {
                *p = (id, x, y);
                true
            }
            None => false,
        }
    }

    fn pinch_centre(&self) -> (f64, f64, f64) {
        let (a, b) = (self.pts[0], self.pts[1]);
        ((a.1 + b.1) / 2.0, (a.2 + b.2) / 2.0, (a.1 - b.1).hypot(a.2 - b.2))
    }

    fn touch(&self) -> bool {
        self.mods & MOD_TOUCH != 0
    }

    /// Pointer down with MOD_* bits. A second pointer cancels the gesture and starts a pinch.
    pub fn down(&mut self, id: i32, x: f64, y: f64, mods: u32) -> u32 {
        if !self.point(id, x, y) {
            self.pts.push((id, x, y));
        }
        if self.pts.len() == 2 {
            let fx = self.cancel();
            let (cx, cy, d) = self.pinch_centre();
            self.pinch = Some(Pinch {
                d0: d,
                fpp0: self.view.fpp,
                frame: self.view.frame_f(cx),
                cy0: cy,
                sy0: self.view.scroll_y,
            });
            return fx | FX_REPAINT;
        }
        if self.pts.len() > 2 || self.blocked || self.pinch.is_some() {
            return 0;
        }
        self.mods = mods;
        let hit = self.hit(x, y, mods & MOD_TOUCH != 0);
        self.saved = Some(Saved {
            tracks: self.ed.project.tracks.clone(),
            selection: self.ed.selection.clone(),
            loop_region: self.ed.project.loop_region,
            cursor: self.ed.project.cursor,
            marked: false,
        });
        self.gest = Some((id, Gest::Press { hit, x0: x, y0: y }));
        match hit {
            Hit::Clip { .. } | Hit::Header { .. } => FX_HOLD,
            _ => 0,
        }
    }

    /// Pointer move: two pointers pinch and scroll, a pressed one drives its gesture, a free mouse
    /// hovers (res[0] is then the CUR_* cursor kind).
    pub fn moved(&mut self, id: i32, x: f64, y: f64) -> u32 {
        if !self.point(id, x, y) {
            self.hover = (x, y);
            let kind = self.cursor_kind(self.hit(x, y, false));
            self.res[0] = kind as f64;
            if kind != self.hover_kind {
                self.hover_kind = kind;
                return FX_REPAINT;
            }
            return 0;
        }
        if let Some(p) = self.pinch {
            if self.pts.len() < 2 {
                return 0;
            }
            let (cx, cy, d) = self.pinch_centre();
            let n = self.n();
            if p.d0 > 30.0 && d > 0.0 {
                self.view.fpp = p.fpp0 * p.d0 / d;
            }
            self.view.clamp(n);
            self.view.scroll = p.frame - (cx - self.view.header_w) * self.view.fpp;
            self.view.scroll_y = p.sy0 - (cy - p.cy0);
            self.view.clamp(n);
            return FX_REPAINT;
        }
        let (gid, mut g) = match self.gest.take() {
            Some((gid, g)) if gid == id => (gid, g),
            other => {
                self.gest = other;
                return 0;
            }
        };
        if let Gest::Press { hit, x0, y0 } = g {
            if (x - x0).hypot(y - y0) < self.view.drag_px(self.touch()) {
                self.gest = Some((gid, g));
                return 0;
            }
            g = self.start_drag(hit, x0, y0);
        }
        self.drag_to(&mut g, x, y);
        self.gest = Some((gid, g));
        FX_REPAINT
    }

    /// Pointer up (`up`) or pointer cancel, which takes back everything the gesture did.
    pub fn up(&mut self, id: i32, x: f64, y: f64, up: bool) -> u32 {
        let at = match self.pts.iter().position(|p| p.0 == id) {
            Some(i) => i,
            None => return 0,
        };
        self.pts.remove(at);
        if self.pinch.is_some() {
            if self.pts.len() < 2 {
                self.pinch = None;
                self.blocked = !self.pts.is_empty();
            }
            return FX_REPAINT;
        }
        let mut fx = 0;
        if self.gest.as_ref().is_some_and(|g| g.0 == id) {
            fx = if up { self.finish(x, y) } else { self.cancel() };
        }
        if self.pts.is_empty() {
            self.blocked = false;
        }
        fx
    }

    /// Long press of pointer `id` that has not moved: a clip joins the selection and its menu
    /// opens; a track header opens the track menu.
    pub fn hold(&mut self, id: i32) -> u32 {
        let (hit, x0, y0) = match &self.gest {
            Some((g, Gest::Press { hit, x0, y0 })) if *g == id => (*hit, *x0, *y0),
            _ => return 0,
        };
        let (kind, what) = match hit {
            Hit::Clip { id: cid, track, .. } if self.tool != TOOL_CUT => {
                if !self.ed.selected_clips().contains(&cid) {
                    self.ed.select_clip(cid, true);
                }
                self.ed.focus = track;
                (0.0, cid as f64)
            }
            Hit::Header { track } => {
                self.ed.focus = track;
                (1.0, track as f64)
            }
            _ => return 0,
        };
        self.gest = Some((id, Gest::Idle));
        self.saved = None;
        self.res[..4].copy_from_slice(&[kind, what, x0, y0]);
        FX_MENU | FX_REPAINT
    }

    /// Drops the gesture in progress and puts the document, selection, loop region and cursor back
    /// exactly as they were when the pointer went down.
    pub fn cancel(&mut self) -> u32 {
        self.snap_line = None;
        let had = self.gest.take().is_some();
        if let Some(s) = self.saved.take() {
            if s.marked {
                self.ed.gesture_cancel();
            }
            self.ed.project.tracks = s.tracks;
            self.ed.selection = s.selection;
            self.ed.project.loop_region = s.loop_region;
            self.ed.project.cursor = s.cursor;
        }
        if had {
            FX_REPAINT
        } else {
            0
        }
    }

    // A drag that edits the document live: everything until the pointer goes up is one undo step.
    fn mark(&mut self) {
        if !self.ed.history.is_marked() {
            self.ed.gesture_begin();
            if let Some(s) = self.saved.as_mut() {
                s.marked = true;
            }
        }
    }

    // Live drags re-apply their whole offset to the state the pointer went down on.
    fn restore_start(&mut self) {
        if let Some(s) = &self.saved {
            self.ed.project.tracks = s.tracks.clone();
            self.ed.project.loop_region = s.loop_region;
        }
    }

    fn start_drag(&mut self, hit: Hit, x0: f64, y0: f64) -> Gest {
        let alt = self.mods & MOD_ALT != 0;
        match hit {
            Hit::Ruler { frame } => Gest::Loop {
                f0: self.snap_frame(frame, &[0], &[], alt).0,
            },
            Hit::LoopStart => Gest::Brace { start_edge: true },
            Hit::LoopEnd => Gest::Brace { start_edge: false },
            Hit::Header { .. } | Hit::None => Gest::Idle,
            Hit::Lane { track, frame } => match self.tool {
                TOOL_SELECT => Gest::Range {
                    f0: self.snap_frame(frame, &[0], &[], alt).0,
                    t0: track,
                },
                TOOL_MOVE => Gest::Marquee { x0, y0, x1: x0, y1: y0 },
                _ => Gest::Idle,
            },
            Hit::Clip { id, track, part } => {
                if self.tool == TOOL_CUT {
                    return Gest::Idle;
                }
                if self.tool == TOOL_SELECT && self.touch() {
                    let f = self.view.frame_at(x0);
                    return Gest::Range {
                        f0: self.snap_frame(f, &[0], &[], alt).0,
                        t0: track,
                    };
                }
                let clip = match self.ed.project.clip(id) {
                    Some(c) => c.clone(),
                    None => return Gest::Idle,
                };
                match part {
                    Part::Left | Part::Right => {
                        self.mark();
                        Gest::Trim {
                            id,
                            left: part == Part::Left,
                        }
                    }
                    Part::FadeIn | Part::FadeOut => {
                        self.mark();
                        Gest::Fade {
                            id,
                            out: part == Part::FadeOut,
                        }
                    }
                    Part::Gain => {
                        self.mark();
                        Gest::Gain {
                            id,
                            db0: clip.gain_db,
                            y0,
                        }
                    }
                    Part::Repeat => Gest::Repeat { id, n: 1 },
                    Part::Body if self.mods & MOD_CTRL != 0 => {
                        self.mark();
                        Gest::Slip {
                            id,
                            x0,
                            off0: clip.src_off,
                        }
                    }
                    Part::Body => {
                        if !self.ed.selected_clips().contains(&id) {
                            self.ed.select_clip(id, self.mods & MOD_SHIFT != 0);
                        }
                        Gest::Move {
                            anchor: id,
                            ids: self.ed.selected_clips(),
                            grab: self.view.frame_f(x0) - clip.start as f64,
                            track0: track,
                            dt: 0,
                            dtrack: 0,
                        }
                    }
                }
            }
        }
    }

    // Time and track offsets of a move, snapped by the anchor clip's start or end and kept inside
    // the timeline and the track list.
    fn move_delta(&mut self, anchor: u32, ids: &[u32], grab: f64, track0: usize, x: f64, y: f64) -> (i64, i64) {
        let alt = self.mods & MOD_ALT != 0;
        let (s0, len) = match self.ed.project.clip(anchor) {
            Some(c) => (c.start, c.len),
            None => return (0, 0),
        };
        let lim = self.view.max_frames as f64;
        let raw = (self.view.frame_f(x) - grab).round().clamp(-lim, 2.0 * lim) as i64;
        let (t, line) = self.snap_frame(raw, &[0, len], ids, alt);
        self.snap_line = line;
        let p = &self.ed.project;
        let max = self.view.max_frames;
        let (mut lo, mut hi) = (i64::MIN, i64::MAX);
        let (mut tlo, mut thi) = (usize::MAX, 0usize);
        for &id in ids {
            if let Some((ti, ci)) = p.find_clip(id) {
                let c = &p.tracks[ti].clips()[ci];
                lo = lo.max(-c.start);
                hi = hi.min(max - c.end());
                tlo = tlo.min(ti);
                thi = thi.max(ti);
            }
        }
        if tlo == usize::MAX {
            return (0, 0);
        }
        let dt = (t - s0).max(lo).min(hi);
        let n = p.tracks.len() as i64;
        let lane = self.view.lane_at(y, p.tracks.len()) as i64;
        let dtrack = (lane - track0 as i64).max(-(tlo as i64)).min(n - 1 - thi as i64);
        (dt, dtrack)
    }

    fn drag_to(&mut self, g: &mut Gest, x: f64, y: f64) {
        let alt = self.mods & MOD_ALT != 0;
        match g {
            Gest::Press { .. } | Gest::Idle => {}
            Gest::Move {
                anchor,
                ids,
                grab,
                track0,
                dt,
                dtrack,
            } => {
                let (a, b) = self.move_delta(*anchor, ids, *grab, *track0, x, y);
                *dt = a;
                *dtrack = b;
            }
            Gest::Trim { id, left } => {
                self.restore_start();
                let (to, line) = self.snap_frame(self.view.frame_at(x), &[0], &[*id], alt);
                self.snap_line = line;
                if *left {
                    self.ed.trim_left(*id, to);
                } else {
                    self.ed.trim_right(*id, to);
                }
            }
            Gest::Fade { id, out } => {
                self.restore_start();
                let f = self.view.frame_at(x);
                let out = *out;
                let fades = self.ed.project.clip(*id).map(|c| {
                    if out {
                        (c.fade_in, c.end() - f)
                    } else {
                        (f - c.start, c.fade_out)
                    }
                });
                if let Some((fi, fo)) = fades {
                    self.ed.set_clip_fades(*id, fi.max(0), fo.max(0));
                }
            }
            Gest::Gain { id, db0, y0 } => {
                self.restore_start();
                let db = *db0 as f64 - (y - *y0) * GAIN_DB_PER_PX;
                self.ed.set_clip_gain(*id, ((db * 10.0).round() / 10.0) as f32);
            }
            Gest::Slip { id, x0, off0 } => {
                self.restore_start();
                let d = (self.view.frame_f(x) - self.view.frame_f(*x0)).round() as i64;
                self.slip(*id, *off0, d);
            }
            Gest::Repeat { id, n } => {
                if let Some(c) = self.ed.project.clip(*id) {
                    let wpx = (c.len as f64 / self.view.fpp).max(1.0);
                    let k = ((x - self.view.x_of(c.end())) / wpx).round();
                    *n = (1.0 + k).clamp(1.0, REPEAT_MAX as f64) as u32;
                }
            }
            Gest::Range { f0, t0 } => {
                let (f, line) = self.snap_frame(self.view.frame_at(x), &[0], &[], alt);
                self.snap_line = line;
                let t = self.view.lane_at(y, self.n());
                let (lo, hi) = ((*t0).min(t), (*t0).max(t));
                let mask = mask_all(hi + 1) & !mask_all(lo);
                self.ed.select_range(*f0, f, mask);
            }
            Gest::Marquee { x1, y1, .. } => {
                *x1 = x;
                *y1 = y;
            }
            Gest::Loop { f0 } => {
                self.restore_start();
                let (f, line) = self.snap_frame(self.view.frame_at(x), &[0], &[], alt);
                self.snap_line = line;
                if f != *f0 {
                    let lr = self.make_loop((*f0).min(f), (*f0).max(f));
                    self.ed.project.loop_region = lr;
                }
            }
            Gest::Brace { start_edge } => {
                self.restore_start();
                let base = self.ed.project.loop_region;
                let (f, line) = self.snap_frame(self.view.frame_at(x), &[0], &[], alt);
                self.snap_line = line;
                let end = base.start + base.len;
                let (a, b) = if *start_edge {
                    (f.min(end - 1), end)
                } else {
                    (base.start, f.max(base.start + 1))
                };
                let lr = self.make_loop(a, b);
                self.ed.project.loop_region = lr;
            }
        }
    }

    // Moves the audio under a clip by `d` frames without moving the clip, inside the hole-free span
    // of its source.
    fn slip(&mut self, id: u32, off0: i64, d: i64) {
        let (ti, ci) = match self.ed.project.find_clip(id) {
            Some(x) => x,
            None => return,
        };
        let (lo, hi, len, reverse, cur) = {
            let c = &self.ed.project.tracks[ti].clips()[ci];
            let (lo, hi) = c.source.span(off0, c.len);
            (lo, hi, c.len, c.reverse, c.src_off)
        };
        let want = if reverse { off0 + d } else { off0 - d };
        let off = want.min(hi - len).max(lo);
        if off == cur {
            return;
        }
        let t = Rc::make_mut(&mut self.ed.project.tracks[ti]);
        t.clips[ci].src_off = off;
        if t.clips[ci].valid() {
            self.dirty |= 1u32 << ti;
        } else {
            t.clips[ci].src_off = cur;
        }
    }

    fn finish(&mut self, x: f64, y: f64) -> u32 {
        let mut g = match self.gest.take() {
            Some((_, g)) => g,
            None => return 0,
        };
        if !matches!(g, Gest::Press { .. }) {
            self.drag_to(&mut g, x, y);
        }
        self.snap_line = None;
        let marked = self.saved.as_ref().is_some_and(|s| s.marked);
        self.saved = None;
        let fx = match g {
            Gest::Press { hit, .. } => self.tap(hit, x),
            Gest::Idle => 0,
            Gest::Move { dt, dtrack, .. } => {
                if (dt != 0 || dtrack != 0) && self.ed.move_clips(dt, dtrack) {
                    FX_COMMIT | FX_REPAINT
                } else {
                    FX_REPAINT
                }
            }
            Gest::Trim { .. } | Gest::Fade { .. } | Gest::Gain { .. } | Gest::Slip { .. } => {
                if marked && self.ed.gesture_end() {
                    FX_COMMIT | FX_REPAINT
                } else {
                    FX_REPAINT
                }
            }
            Gest::Repeat { id, n } => {
                if n >= 2 && self.ed.select_clip(id, false) && self.ed.repeat(n) {
                    FX_COMMIT | FX_REPAINT
                } else {
                    FX_REPAINT
                }
            }
            Gest::Range { .. } => FX_REPAINT,
            Gest::Marquee { x0, y0, x1, y1 } => {
                self.marquee_select(x0.min(x1), x0.max(x1), y0.min(y1), y0.max(y1));
                FX_REPAINT
            }
            Gest::Loop { .. } | Gest::Brace { .. } => {
                let lr = self.ed.project.loop_region;
                self.res[0] = lr.start as f64;
                self.res[1] = lr.len as f64;
                FX_LOOP | FX_COMMIT | FX_REPAINT
            }
        };
        fx | self.collect_freed()
    }

    fn marquee_select(&mut self, bx0: f64, bx1: f64, by0: f64, by1: f64) {
        let add = self.mods & MOD_SHIFT != 0;
        let mut ids = if add { self.ed.selected_clips() } else { Vec::new() };
        let v = &self.view;
        for (ti, t) in self.ed.project.tracks.iter().enumerate() {
            let top = v.lane_top(ti) + CLIP_PAD;
            if top + v.clip_h() < by0 || top > by1 {
                continue;
            }
            for c in t.clips() {
                if v.x_of(c.end()) >= bx0 && v.x_of(c.start) <= bx1 && !ids.contains(&c.id) {
                    ids.push(c.id);
                }
            }
        }
        self.ed.selection = if ids.is_empty() {
            Selection::None
        } else {
            Selection::Clips(ids)
        };
    }

    fn tap(&mut self, hit: Hit, x: f64) -> u32 {
        let alt = self.mods & MOD_ALT != 0;
        match hit {
            Hit::None => 0,
            Hit::Ruler { .. } | Hit::LoopStart | Hit::LoopEnd => {
                let f = self.snap_frame(self.view.frame_at(x), &[0], &[], alt).0;
                self.ed.project.cursor = f;
                self.res[0] = f as f64;
                FX_SEEK | FX_REPAINT
            }
            Hit::Header { track } => {
                self.ed.focus = track;
                if self.view.compact {
                    self.res[..2].copy_from_slice(&[1.0, track as f64]);
                    FX_MENU | FX_REPAINT
                } else {
                    FX_REPAINT
                }
            }
            Hit::Clip { id, track, .. } => {
                self.ed.focus = track;
                if self.tool != TOOL_CUT {
                    self.ed.select_clip(id, self.mods & MOD_SHIFT != 0);
                    return FX_REPAINT;
                }
                let f = self.view.frame_at(x);
                let s = self.snap_frame(f, &[0], &[id], alt).0;
                let inside = self.ed.project.clip(id).is_some_and(|c| s > c.start && s < c.end());
                let at = if inside { s } else { f };
                if self.ed.split_clip(id, at).is_some() {
                    FX_COMMIT | FX_REPAINT
                } else {
                    0
                }
            }
            Hit::Lane { track, frame } => {
                self.ed.focus = track;
                self.ed.select_none();
                if self.tool != TOOL_SELECT {
                    return FX_REPAINT;
                }
                let f = self.snap_frame(frame, &[0], &[], alt).0;
                self.ed.project.cursor = f;
                self.res[0] = f as f64;
                FX_SEEK | FX_REPAINT
            }
        }
    }

    // ---- commands ----

    fn fade_len(&self, a: f64) -> i64 {
        if a.is_finite() && a >= 0.0 {
            a.min(self.view.max_frames as f64) as i64
        } else {
            (0.01 * self.view.rate).round() as i64
        }
    }

    fn frame_arg(&self, a: f64) -> i64 {
        if a.is_finite() && a >= 0.0 {
            a.round().min(self.view.max_frames as f64) as i64
        } else {
            self.ed.project.cursor
        }
    }

    fn track_arg(&self, a: f64) -> usize {
        if a.is_finite() && a >= 0.0 {
            a.min(MAX_TRACKS as f64) as usize
        } else {
            self.ed.focus
        }
    }

    fn track_state(&self) -> Vec<(u32, u32, u32, bool, bool)> {
        self.ed
            .project
            .tracks
            .iter()
            .map(|t| (t.id, t.gain_db.to_bits(), t.pan.to_bits(), t.mute, t.solo))
            .collect()
    }

    /// Edit command `op` (CMD_*). `a` is a frame (negative: the cursor), a track (negative: the
    /// focused one), a count, a fade length in frames (negative: 10 ms), dB or a linear peak; `b`
    /// is paste's track.
    pub fn command(&mut self, op: u32, a: f64, b: f64) -> u32 {
        let mut fx = self.cancel();
        let before = self.ed.project.tracks.clone();
        let loop0 = self.ed.project.loop_region;
        let state0 = self.track_state();
        let at = self.frame_arg(a);
        let track = self.track_arg(a);
        let fade = self.fade_len(a);
        let ok = match op {
            CMD_SPLIT => self.ed.split(at),
            CMD_DELETE => self.ed.delete(),
            CMD_CUT => self.ed.cut(),
            CMD_COPY => self.ed.copy(),
            CMD_PASTE => {
                let to = self.track_arg(b);
                self.ed.paste(at, to)
            }
            CMD_DUPLICATE => self.ed.duplicate(),
            CMD_REPEAT => {
                let k = if a.is_finite() {
                    a.clamp(0.0, REPEAT_MAX as f64) as u32
                } else {
                    0
                };
                self.ed.repeat(k)
            }
            CMD_CROP => self.ed.crop(),
            CMD_REVERSE => self.ed.reverse(),
            CMD_FADE_IN => self.ed.fade_in(fade),
            CMD_FADE_OUT => self.ed.fade_out(fade),
            CMD_GAIN => self.ed.set_gain(a as f32),
            CMD_NORMALISE_APPLY => self.ed.normalise_apply(a as f32),
            CMD_SELECT_ALL => self.ed.select_all(),
            CMD_SELECT_NONE => self.ed.select_none(),
            CMD_LOOP_FROM_SELECTION => self.ed.loop_from_selection(),
            CMD_TRACK_ADD => match self.ed.track_add() {
                Some(i) => {
                    self.ed.focus = i;
                    true
                }
                None => {
                    self.res[0] = FULL_TRACKS;
                    fx |= FX_FULL;
                    false
                }
            },
            CMD_TRACK_REMOVE => self.ed.track_remove(track),
            CMD_TRACK_CLEAR => self.ed.track_clear(track),
            CMD_UNDO => self.ed.undo(),
            CMD_REDO => self.ed.redo(),
            CMD_CLEAR_HISTORY => self.ed.clear_history(),
            CMD_FREE_UNUSED => {
                let r = self.ed.free_unused();
                let any = !r.is_empty();
                self.freed.extend(r);
                if any {
                    fx |= FX_FREED;
                }
                any
            }
            _ => false,
        };
        if ok {
            fx |= FX_REPAINT;
        }
        if !same(&before, &self.ed.project.tracks) {
            fx |= FX_COMMIT | FX_REPAINT;
        }
        let lr = self.ed.project.loop_region;
        if lr != loop0 {
            self.res[0] = lr.start as f64;
            self.res[1] = lr.len as f64;
            fx |= FX_LOOP | FX_COMMIT;
        }
        if self.track_state() != state0 {
            self.res[2] = -1.0;
            fx |= FX_PARAM;
        }
        let n = self.n();
        self.view.clamp(n);
        fx | self.collect_freed()
    }

    // ---- track parameters ----

    /// Sets field F_* of track `track`. A gain or pan drag from PHASE_BEGIN to PHASE_END is one
    /// undo step; a value set without PHASE_BEGIN coalesces with the previous change of the same
    /// field. res = [track, field, value as kept] for the worklet.
    pub fn track_set(&mut self, track: usize, field: u32, value: f64, phase: u32) -> u32 {
        if track >= self.n() || !value.is_finite() {
            return 0;
        }
        let v = value as f32;
        let mut fx = FX_REPAINT;
        match field {
            F_GAIN | F_PAN => {
                if phase == PHASE_BEGIN && !self.ed.history.is_marked() {
                    self.ed.gesture_begin();
                    self.param_gesture = true;
                }
                if field == F_GAIN {
                    self.ed.set_track_gain(track, v);
                } else {
                    self.ed.set_track_pan(track, v);
                }
                if phase == PHASE_END {
                    if self.param_gesture {
                        self.param_gesture = false;
                        self.ed.gesture_end();
                    }
                    fx |= FX_COMMIT;
                }
                fx |= FX_PARAM;
            }
            F_MUTE => {
                self.ed.set_mute(track, v >= 0.5);
                fx |= FX_PARAM | FX_COMMIT;
            }
            F_SOLO => {
                self.ed.set_solo(track, v >= 0.5);
                fx |= FX_PARAM | FX_COMMIT;
            }
            F_ARM => {
                self.ed.set_arm(track, v >= 0.5);
                fx |= FX_COMMIT;
            }
            F_COLOUR => {
                self.ed.set_colour(track, (v.max(0.0) as u32) % COLOURS);
                fx |= FX_COMMIT;
            }
            _ => return 0,
        }
        self.res[0] = track as f64;
        self.res[1] = field as f64;
        self.res[2] = self.track_get(track, field);
        fx
    }

    pub fn track_get(&self, track: usize, field: u32) -> f64 {
        let t = match self.ed.project.track(track) {
            Some(t) => t,
            None => return 0.0,
        };
        match field {
            F_GAIN => t.gain_db as f64,
            F_PAN => t.pan as f64,
            F_MUTE => t.mute as u8 as f64,
            F_SOLO => t.solo as u8 as f64,
            F_ARM => t.arm as u8 as f64,
            F_COLOUR => t.colour as f64,
            _ => 0.0,
        }
    }

    // ---- sources ----

    /// Every source the document or the clipboard holds, once each.
    pub fn doc_sources(&self) -> Vec<Rc<Source>> {
        let mut out: Vec<Rc<Source>> = Vec::new();
        let p = &self.ed.project;
        let clips = p
            .tracks
            .iter()
            .flat_map(|t| t.clips().iter())
            .chain(self.ed.clipboard.entries.iter().map(|e| &e.1));
        for c in clips {
            if !out.iter().any(|s| Rc::ptr_eq(s, &c.source)) {
                out.push(Rc::clone(&c.source));
            }
        }
        out
    }

    fn summary_of<'a>(&'a self, src: &'a Source) -> &'a [i16] {
        match self.sums.get(&src.id) {
            Some(v) => v,
            None => &src.summaries,
        }
    }

    /// Summaries of source `id` (in the document, the take or an import), SUM_VALUES per block.
    pub fn summaries(&self, id: u32) -> Option<Vec<i16>> {
        if let Some(t) = self.take.as_ref().filter(|t| t.source.id == id) {
            return Some(t.source.summaries.clone());
        }
        if let Some(s) = self.imports.iter().find(|s| s.id == id) {
            return Some(s.summaries.clone());
        }
        self.doc_sources()
            .iter()
            .find(|s| s.id == id)
            .map(|s| self.summary_of(s).to_vec())
    }

    /// Summaries of a loaded source arrive after the document; until then its clips draw loading.
    pub fn summary_in(&mut self, id: u32, sums: Vec<i16>) -> bool {
        let src = match self.doc_sources().into_iter().find(|s| s.id == id) {
            Some(s) => s,
            None => return false,
        };
        let mut sums = sums;
        sums.resize(src.block_count() * SUM_VALUES, 0);
        self.sums.insert(id, sums);
        self.loading.retain(|&s| s != id);
        true
    }

    /// Takes a loaded document. Audio only the old one held is reported freed; the sources in
    /// `loading` draw as loading until their summaries arrive.
    pub fn replace_editor(&mut self, ed: Editor, loading: Vec<u32>) {
        self.cancel();
        self.take = None;
        self.imports.clear();
        self.param_gesture = false;
        let old = std::mem::replace(&mut self.ed, ed);
        let list = Rc::clone(old.project.freed_list());
        drop(old);
        let gone: Vec<u32> = list.borrow_mut().drain(..).collect();
        self.sums.clear();
        self.freed.extend(gone.into_iter().map(|id| (id, 0, u32::MAX)));
        self.loading = loading;
        self.dirty = mask_all(MAX_TRACKS);
        self.view.rate = self.ed.project.rate;
        self.view.max_frames = self.ed.project.max_frames();
        let n = self.n();
        self.view.clamp(n);
        self.collect_freed();
    }

    // ---- recording ----

    /// Starts a take: a new source, the start frame and the target tracks (the armed track, then
    /// with the loop on, the following tracks empty inside it). Returns the source id; res[0] the
    /// start, res[1] the targets one per 4 bits as track index + 1 (0 ends the list), res[2] their
    /// count.
    pub fn take_new(&mut self) -> u32 {
        self.cancel();
        let n = self.n();
        let p = &self.ed.project;
        let armed = p.tracks.iter().position(|t| t.arm).unwrap_or(self.ed.focus.min(n - 1));
        let lr = p.loop_region;
        let looping = lr.len > 0;
        let start = if looping { lr.start } else { p.cursor };
        let targets = if looping {
            self.ed.take_targets(armed, lr.start, lr.start + lr.len)
        } else {
            vec![armed]
        };
        let source = self.ed.new_source(2, 0);
        let id = source.id;
        let packed = targets
            .iter()
            .take(8)
            .enumerate()
            .fold(0u32, |m, (k, &t)| m | (((t as u32 + 1) & 15) << (4 * k)));
        self.res[0] = start as f64;
        self.res[1] = packed as f64;
        self.res[2] = targets.len().min(8) as f64;
        self.notice.clear();
        self.take = Some(Take {
            source,
            start,
            targets,
            passes: Vec::new(),
            looping,
        });
        id
    }

    fn take_mut(&mut self, source: u32) -> Option<&mut Take> {
        self.take.as_mut().filter(|t| t.source.id == source)
    }

    /// A finished block of the take: its frames, ch_mask 1 when its channels collapsed to one, and
    /// its summaries.
    pub fn take_block(&mut self, source: u32, index: usize, frames: usize, ch_mask: u32, sums: &[i16]) -> u32 {
        let t = match self.take_mut(source) {
            Some(t) => t,
            None => return 0,
        };
        let end = index as i64 * BLOCK + frames.min(BLOCK_FRAMES) as i64;
        if end > t.source.frames {
            t.source.set_frames(end);
        }
        let state = if ch_mask == 1 && t.source.channels == 2 {
            BlockState::Mono
        } else {
            BlockState::Present
        };
        if t.source.set_block(index, state, sums) {
            FX_REPAINT
        } else {
            0
        }
    }

    /// The tick's provisional state: `frames` recorded so far and the summaries of the block being
    /// written.
    pub fn take_live(&mut self, source: u32, frames: i64, sums: &[i16]) -> u32 {
        let t = match self.take_mut(source) {
            Some(t) => t,
            None => return 0,
        };
        if frames > t.source.frames {
            t.source.set_frames(frames);
        }
        if frames > 0 && !sums.is_empty() {
            let index = ((frames - 1) / BLOCK) as usize;
            t.source.set_block(index, BlockState::Present, sums);
        }
        FX_REPAINT
    }

    /// A finished loop pass: source frames [off, off + len) belong at `start` on `track`.
    pub fn take_pass(&mut self, source: u32, track: usize, start: i64, off: i64, len: i64) -> u32 {
        let t = match self.take_mut(source) {
            Some(t) => t,
            None => return 0,
        };
        if len <= 0 || off < 0 || start < 0 {
            return 0;
        }
        t.passes.push(Pass { track, start, off, len });
        FX_REPAINT
    }

    // Where the take goes: the reported passes, then what was recorded after them on the next
    // target (the whole take on the first target when no pass was reported).
    fn take_layout(&self) -> Vec<Pass> {
        let t = match &self.take {
            Some(t) => t,
            None => return Vec::new(),
        };
        let mut out = t.passes.clone();
        let used = t.passes.iter().map(|p| p.off + p.len).max().unwrap_or(0);
        let rest = t.source.frames - used;
        if rest > 0 {
            let k = t.passes.len();
            let start = if t.looping && k > 0 {
                self.ed.project.loop_region.start
            } else {
                t.start
            };
            let fallback = if t.looping { None } else { t.targets.first() };
            if let Some(&track) = t.targets.get(k).or(fallback) {
                out.push(Pass {
                    track,
                    start,
                    off: used,
                    len: rest,
                });
            }
        }
        out
    }

    /// The take ended after `frames` frames for `reason` (REASON_*): its passes are placed as one
    /// undo step and become the selection. res[0] is the number of clips placed.
    pub fn take_end(&mut self, source: u32, frames: i64, reason: u32) -> u32 {
        if self.take.as_ref().is_none_or(|t| t.source.id != source) {
            return 0;
        }
        self.cancel();
        if let Some(t) = self.take.as_mut() {
            t.source.set_frames(frames.max(0));
        }
        let passes = self.take_layout();
        let state0 = self.track_state();
        let take = match self.take.take() {
            Some(t) => t,
            None => return 0,
        };
        self.notice = match reason {
            REASON_POOL => "Recording stopped: audio memory is full".to_string(),
            REASON_END => "Recording stopped: end of the timeline".to_string(),
            REASON_TARGETS => "Loop recording stopped: no empty track left".to_string(),
            _ => String::new(),
        };
        let placed = if passes.is_empty() {
            Vec::new()
        } else {
            self.ed.take_passes(take.source, &passes)
        };
        self.res[0] = placed.len() as f64;
        let mut fx = FX_REPAINT;
        if !placed.is_empty() {
            fx |= FX_COMMIT;
        }
        if self.track_state() != state0 {
            self.res[2] = -1.0;
            fx |= FX_PARAM;
        }
        let n = self.n();
        self.view.clamp(n);
        fx | self.collect_freed()
    }

    // ---- import ----

    /// A new source for an imported file; 0 when it cannot be one (res[0] FULL_TIMELINE).
    /// res[0] is otherwise its block count.
    pub fn import_begin(&mut self, channels: u32, frames: i64) -> u32 {
        if !(1..=2).contains(&channels) || frames <= 0 || frames > self.view.max_frames {
            self.res[0] = FULL_TIMELINE;
            return 0;
        }
        let s = self.ed.new_source(channels, frames);
        let id = s.id;
        self.res[0] = s.block_count() as f64;
        self.imports.push(s);
        id
    }

    /// Block `index` of an import: `pcm` holds `frames` frames per channel, planar. Returns the
    /// channel mask the block is kept with (1 one channel, 3 two), 0 when refused.
    pub fn import_block(&mut self, source: u32, index: usize, frames: usize, pcm: &[f32]) -> u32 {
        let s = match self.imports.iter_mut().find(|s| s.id == source) {
            Some(s) => s,
            None => return 0,
        };
        let frames = frames.min(BLOCK_FRAMES);
        let ch = s.channels as usize;
        if frames == 0 || pcm.len() < ch * frames || index >= s.block_count() {
            return 0;
        }
        let left = &pcm[..frames];
        let right = if ch == 2 { Some(&pcm[frames..2 * frames]) } else { None };
        let mono = right.is_none_or(|r| r.iter().zip(left).all(|(a, b)| a.to_bits() == b.to_bits()));
        let mut sums = vec![0i16; SUM_VALUES];
        summarise(left, right, &mut sums);
        let state = if ch == 2 && mono {
            BlockState::Mono
        } else {
            BlockState::Present
        };
        s.set_block(index, state, &sums);
        if ch == 2 && !mono {
            3
        } else {
            1
        }
    }

    /// Places the import on `track` (one past the last adds a track) at `at` as one undo step;
    /// res[0] is the new clip id.
    pub fn import_end(&mut self, source: u32, track: usize, at: i64) -> u32 {
        let i = match self.imports.iter().position(|s| s.id == source) {
            Some(i) => i,
            None => return 0,
        };
        self.cancel();
        let s = self.imports.remove(i);
        let state0 = self.track_state();
        let track = track.min(self.n());
        let mut fx = FX_REPAINT;
        match self.ed.import(s, track, at.max(0)) {
            Some(id) => {
                self.res[0] = id as f64;
                fx |= FX_COMMIT;
            }
            None => {
                self.res[0] = FULL_CLIPS;
                fx |= FX_FULL;
            }
        }
        if self.track_state() != state0 {
            self.res[2] = -1.0;
            fx |= FX_PARAM;
        }
        fx | self.collect_freed()
    }

    // ---- readout ----

    /// Cursor as bar.beat.sixteenth and clock time, the selection and the last notice.
    pub fn status(&self) -> String {
        let v = &self.view;
        let c = self.ed.project.cursor;
        let beat = c as f64 * v.bpm / (60.0 * v.rate);
        let bar = (beat / 4.0).floor() as i64 + 1;
        let b = (beat % 4.0).floor() as i64 + 1;
        let s16 = ((beat * 4.0) % 4.0).floor() as i64 + 1;
        let mut s = format!("{:03}.{}.{}  {}", bar, b, s16, clock(c, v.rate));
        match &self.ed.selection {
            Selection::None => {}
            Selection::Clips(ids) => {
                let k = ids.len();
                s.push_str(&format!(" · {} clip{}", k, if k == 1 { "" } else { "s" }));
            }
            Selection::Range { from, to, tracks } => {
                let secs = (*to - *from) as f64 / v.rate;
                s.push_str(&format!(" · {:.3} s on {} track(s)", secs, tracks.count_ones()));
            }
        }
        if !self.notice.is_empty() {
            s.push_str(" · ");
            s.push_str(&self.notice);
        }
        s
    }

    // ---- display list ----

    fn grid_lists(&self, out: &mut Vec<f64>) -> (usize, usize) {
        let v = &self.view;
        let fpb = 60.0 / v.bpm * v.rate;
        let px_beat = fpb / v.fpp;
        let sb = self.ed.snap.beats();
        let mut unit = if sb > 0.0 && sb < 1.0 && sb * px_beat >= MIN_LINE_PX {
            sb
        } else {
            1.0
        };
        while unit * px_beat < MIN_LINE_PX && unit < 1e12 {
            unit = if unit < 4.0 { 4.0 } else { unit * 2.0 };
        }
        let first = (v.frame_f(v.header_w).max(0.0) / fpb / unit).floor();
        let last = v.frame_f(v.w) / fpb / unit;
        let mut n_lines = 0;
        let mut k = first;
        while k <= last && n_lines < MAX_LINES {
            let beat = k * unit;
            let x = v.x_of(beat_frame(beat, v.bpm, v.rate));
            let kind = if (beat / 4.0).fract() == 0.0 {
                2.0
            } else if beat.fract() == 0.0 {
                1.0
            } else {
                0.0
            };
            if x >= v.header_w - 0.5 && x <= v.w {
                out.extend([x.round() + 0.5, kind]);
                n_lines += 1;
            }
            k += 1.0;
        }
        let mut lu = 1.0;
        if px_beat < LABEL_PX {
            lu = 4.0;
            while lu * px_beat < LABEL_PX && lu < 1e12 {
                lu *= 2.0;
            }
        }
        let first = (v.frame_f(v.header_w).max(0.0) / fpb / lu).floor();
        let last = v.frame_f(v.w) / fpb / lu;
        let mut n_labels = 0;
        let mut k = first;
        while k <= last && n_labels < MAX_LINES {
            let beat = k * lu;
            let f = beat_frame(beat, v.bpm, v.rate);
            let x = v.x_of(f);
            if x >= v.header_w - 0.5 && x <= v.w {
                let in_bar = beat % 4.0;
                let b = if in_bar == 0.0 { 0.0 } else { in_bar + 1.0 };
                out.extend([x, (beat / 4.0).floor() + 1.0, b, f as f64 / v.rate]);
                n_labels += 1;
            }
            k += 1.0;
        }
        (n_lines, n_labels)
    }

    /// Display list: a head of VIEW_HEAD values, then the lists in this order.
    /// Head: 0 w, 1 h, 2 header width, 3 ruler height, 4 lane height, 5 playhead x (-1 none),
    /// 6 / 7 loop x0 / x1 (-1 none), 8 cursor x (-1 off screen), 9 lines, 10 labels, 11 lanes,
    /// 12 clips, 13 wave records, 14 values in the waves section, 15 marks, 16 meters, 17 tool,
    /// 18 snap index, 19 lane scroll, 20 frames per pixel, 21 tracks, 22 hover cursor kind,
    /// 23 compact.
    /// lines [x, 0 snap / 1 beat / 2 bar]; labels [x, bar, beat in bar or 0 on the bar, seconds];
    /// lanes [y, track, LANE_* flags, colour]; clips [x, y, w, h, CLIP_* flags, gain line y,
    /// fade-in width, fade-out width, source id (names the clip), colour, clip id (0 live)];
    /// waves [clip index, n, then n x (x, min, max, rms)]; marks [MARK_* kind, x, y, w, h];
    /// meters [which (track index, 8 master L, 9 master R), level 0..1, x, y, w, h].
    pub fn display(&mut self, play: f64, bpm: f64, out: &mut Vec<f64>) -> usize {
        let n = self.n();
        if bpm.is_finite() && (20.0..=999.0).contains(&bpm) {
            self.view.bpm = bpm;
            if self.ed.project.tracks.iter().all(|t| t.clips().is_empty()) {
                self.ed.project.bpm = bpm;
            }
        }
        self.view.rate = self.ed.project.rate;
        self.view.max_frames = self.ed.project.max_frames();
        self.view.clamp(n);
        out.clear();
        out.resize(VIEW_HEAD, 0.0);
        let (n_lines, n_labels) = self.grid_lists(out);
        let v = &self.view;
        let p = &self.ed.project;
        let lane_visible = |ti: usize| {
            let top = v.lane_top(ti);
            top + v.lane_h >= v.ruler_h && top <= v.h
        };
        let (range_mask, sel_ids) = match &self.ed.selection {
            Selection::Range { tracks, .. } => (*tracks, Vec::new()),
            Selection::Clips(ids) => (0, ids.clone()),
            Selection::None => (0, Vec::new()),
        };
        let targets: Vec<usize> = self.take.as_ref().map_or(Vec::new(), |t| t.targets.clone());

        let mut n_lanes = 0;
        for (ti, t) in p.tracks.iter().enumerate() {
            if !lane_visible(ti) {
                continue;
            }
            let flags = (t.arm as u32) * LANE_ARMED
                | (t.mute as u32) * LANE_MUTED
                | (t.solo as u32) * LANE_SOLOED
                | (targets.contains(&ti) as u32) * LANE_TARGET
                | ((ti == self.ed.focus) as u32) * LANE_FOCUS
                | (has(range_mask, ti) as u32) * LANE_RANGE;
            out.extend([v.lane_top(ti), ti as f64, flags as f64, t.colour as f64]);
            n_lanes += 1;
        }

        let moving = match &self.gest {
            Some((_, Gest::Move { ids, dt, dtrack, .. })) if *dt != 0 || *dtrack != 0 => {
                Some((ids.clone(), *dt, *dtrack))
            }
            _ => None,
        };
        let mut ghosts: Vec<(usize, i64, i64)> = Vec::new();
        if let Some((ids, dt, dtrack)) = &moving {
            for &id in ids {
                if let Some((ti, ci)) = p.find_clip(id) {
                    let c = &p.tracks[ti].clips()[ci];
                    let nt = (ti as i64 + dtrack).clamp(0, n as i64 - 1) as usize;
                    ghosts.push((nt, c.start + dt, c.end() + dt));
                }
            }
        }

        let (t_from, t_to) = (v.frame_f(v.header_w), v.frame_f(v.w));
        let ch = v.clip_h();
        let mut waves: Vec<f64> = Vec::new();
        let mut n_clips = 0;
        let mut n_waves = 0;
        let mut emit = |out: &mut Vec<f64>,
                        waves: &mut Vec<f64>,
                        ti: usize,
                        win: &Win,
                        src: &Source,
                        sums: &[i16],
                        flags: u32,
                        extra: (f32, i64, i64, u32, u32)| {
            let (gain_db, fade_in, fade_out, colour, id) = extra;
            let (x0, x1) = (v.x_of(win.start), v.x_of(win.start + win.len));
            let (cx0, cx1) = (x0.max(v.header_w - 4.0), x1.min(v.w + 4.0));
            let cw = (cx1 - cx0).max(0.0);
            let top = v.lane_top(ti) + CLIP_PAD;
            let small = if x1 - x0 < 2.0 * v.slop(v.compact) {
                CLIP_SMALL
            } else {
                0
            };
            let fiw = (v.x_of(win.start + fade_in) - cx0).clamp(0.0, cw);
            let fow = (cx1 - v.x_of(win.start + win.len - fade_out)).clamp(0.0, cw);
            out.extend([
                cx0,
                top,
                cw,
                ch,
                (flags | small) as f64,
                gain_y(top, ch, gain_db),
                fiw,
                fow,
                src.id as f64,
                colour as f64,
                id as f64,
            ]);
            let at = waves.len();
            waves.extend([n_clips as f64, 0.0]);
            let k = v.columns(sums, src.frames, win, cx0.max(v.header_w), cx1.min(v.w), waves);
            if k == 0 {
                waves.truncate(at);
            } else {
                waves[at + 1] = k as f64;
                n_waves += 1;
            }
            n_clips += 1;
        };
        for (ti, t) in p.tracks.iter().enumerate() {
            if !lane_visible(ti) {
                continue;
            }
            for c in t.clips() {
                if (c.end() as f64) < t_from || (c.start as f64) > t_to {
                    continue;
                }
                let mut flags = 0;
                if sel_ids.contains(&c.id) {
                    flags |= CLIP_SELECTED;
                }
                if c.reverse {
                    flags |= CLIP_REVERSED;
                }
                if self.loading.contains(&c.source.id) {
                    flags |= CLIP_LOADING;
                }
                if let Some((ids, _, _)) = &moving {
                    if ids.contains(&c.id) {
                        flags |= CLIP_MOVING;
                    } else if ghosts.iter().any(|g| g.0 == ti && g.1 < c.end() && g.2 > c.start) {
                        flags |= CLIP_DIMMED;
                    }
                }
                let sums = self.summary_of(&c.source);
                let extra = (c.gain_db, c.fade_in, c.fade_out, t.colour, c.id);
                emit(&mut *out, &mut waves, ti, &Win::of(c), &*c.source, sums, flags, extra);
            }
        }
        if let Some(take) = &self.take {
            for pass in self.take_layout() {
                if pass.track >= n || !lane_visible(pass.track) {
                    continue;
                }
                let win = Win {
                    start: pass.start,
                    len: pass.len,
                    src_off: pass.off,
                    reverse: false,
                    gain: 1.0,
                };
                let src = &take.source;
                let colour = p.tracks[pass.track].colour;
                let extra = (0.0, 0, 0, colour, 0);
                emit(
                    &mut *out,
                    &mut waves,
                    pass.track,
                    &win,
                    src,
                    &src.summaries[..],
                    CLIP_LIVE,
                    extra,
                );
            }
        }
        let n_wave_values = waves.len();
        out.extend_from_slice(&waves);

        let mut marks: Vec<[f64; MARK_REC]> = Vec::new();
        if let Selection::Range { from, to, tracks } = &self.ed.selection {
            let (x0, x1) = (v.x_of(*from).max(v.header_w), v.x_of(*to).min(v.w));
            if x1 > x0 {
                for ti in (0..n).filter(|&ti| has(*tracks, ti) && lane_visible(ti)) {
                    marks.push([MARK_RANGE, x0, v.lane_top(ti), x1 - x0, v.lane_h]);
                }
            }
        }
        for (nt, s, e) in &ghosts {
            marks.push([
                MARK_GHOST,
                v.x_of(*s),
                v.lane_top(*nt) + CLIP_PAD,
                v.x_of(*e) - v.x_of(*s),
                ch,
            ]);
        }
        match &self.gest {
            Some((_, Gest::Marquee { x0, y0, x1, y1 })) => {
                marks.push([MARK_MARQUEE, x0.min(*x1), y0.min(*y1), (x1 - x0).abs(), (y1 - y0).abs()]);
            }
            Some((_, Gest::Repeat { id, n: k })) => {
                if let Some((ti, ci)) = p.find_clip(*id) {
                    let c = &p.tracks[ti].clips()[ci];
                    for j in 1..*k as i64 {
                        let s = c.start + j * c.len;
                        marks.push([
                            MARK_REPEAT,
                            v.x_of(s),
                            v.lane_top(ti) + CLIP_PAD,
                            c.len as f64 / v.fpp,
                            ch,
                        ]);
                    }
                }
            }
            _ => {}
        }
        if let Some(f) = self.snap_line {
            marks.push([MARK_SNAP, v.x_of(f), 0.0, 0.0, v.h]);
        }
        let n_marks = marks.len();
        for m in &marks {
            out.extend_from_slice(m);
        }

        let level = |db: f32| {
            if db.is_finite() {
                ((db - METER_FLOOR_DB) / -METER_FLOOR_DB).clamp(0.0, 1.0) as f64
            } else {
                0.0
            }
        };
        let mut n_meters = 0;
        for ti in (0..n).filter(|&ti| lane_visible(ti)) {
            if let Some(&db) = self.tele.get(TELE_TRACKS_AT + ti) {
                let l = level(db);
                let full = v.lane_h - 8.0;
                let top = v.lane_top(ti) + 4.0 + full * (1.0 - l);
                out.extend([ti as f64, l, v.header_w - 6.0, top, 4.0, full * l]);
                n_meters += 1;
            }
        }
        for (which, slot) in [(8.0, TELE_MASTER_L), (9.0, TELE_MASTER_R)] {
            if let Some(&db) = self.tele.get(slot) {
                out.extend([which, level(db), 0.0, 0.0, 0.0, 0.0]);
                n_meters += 1;
            }
        }

        let in_view = |x: f64| if x >= v.header_w && x <= v.w { x } else { -1.0 };
        let play_x = if play.is_finite() && play >= 0.0 {
            in_view(v.x_of_f(play).round() + 0.5)
        } else {
            -1.0
        };
        let lr = p.loop_region;
        let (lx0, lx1) = if lr.len > 0 {
            (v.x_of(lr.start), v.x_of(lr.start + lr.len))
        } else {
            (-1.0, -1.0)
        };
        let head = [
            v.w,
            v.h,
            v.header_w,
            v.ruler_h,
            v.lane_h,
            play_x,
            lx0,
            lx1,
            in_view(v.x_of(p.cursor).round() + 0.5),
            n_lines as f64,
            n_labels as f64,
            n_lanes as f64,
            n_clips as f64,
            n_waves as f64,
            n_wave_values as f64,
            n_marks as f64,
            n_meters as f64,
            self.tool as f64,
            self.ed.snap.index() as f64,
            v.scroll_y,
            v.fpp,
            n as f64,
            self.hover_kind as f64,
            v.compact as u8 as f64,
        ];
        out[..VIEW_HEAD].copy_from_slice(&head);
        out.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{next_id, BlockState, Clip, FreedList, LoopRegion, Source, Track, BLOCK, SUM_VALUES};
    use crate::pool::Pool;
    use crate::BLOCK_FRAMES;
    use std::cell::RefCell;
    use std::rc::Rc;

    const RATE: f64 = 48_000.0;

    // 1,000 x 400 desktop canvas at 100 frames per pixel: x = 168 + frame / 100, lane 0 spans
    // y 36..108 (clips 38..106, the 0 dB gain line at 57.4), lane 1 spans 108..180.
    fn screen() -> Screen {
        let mut s = Screen::new(RATE);
        s.set_size(1_000.0, 400.0, false);
        s.view.fpp = 100.0;
        s.view.scroll = 0.0;
        s.ed.snap = Snap::Off;
        s.set_tool(TOOL_MOVE);
        s
    }

    fn clip_at(s: &mut Screen, track: usize, start: i64, frames: i64, off: i64, len: i64) -> u32 {
        while s.ed.project.tracks.len() <= track {
            s.ed.project.add_track();
        }
        let src = Rc::new(s.ed.new_source(2, frames));
        let p = &mut s.ed.project;
        let id = next_id(&mut p.next_clip);
        let c = Clip::window(id, src, start, off, len);
        assert!(Rc::make_mut(&mut p.tracks[track]).place(c, &mut p.next_clip));
        s.ed.clear_history();
        s.ed.select_none();
        s.take_dirty();
        id
    }

    fn clip_of(s: &Screen, id: u32) -> Clip {
        s.ed.project.clip(id).unwrap().clone()
    }

    #[derive(Debug, PartialEq)]
    struct Doc {
        tracks: Vec<Track>,
        selection: Selection,
        loop_region: LoopRegion,
        cursor: i64,
        undo: usize,
        redo: usize,
    }

    fn doc(s: &Screen) -> Doc {
        Doc {
            tracks: s.ed.project.tracks.iter().map(|t| (**t).clone()).collect(),
            selection: s.ed.selection.clone(),
            loop_region: s.ed.project.loop_region,
            cursor: s.ed.project.cursor,
            undo: s.ed.undo_depth(),
            redo: s.ed.redo_depth(),
        }
    }

    fn drag(s: &mut Screen, from: (f64, f64), to: (f64, f64), mods: u32) -> u32 {
        s.down(1, from.0, from.1, mods);
        s.moved(1, (from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0);
        s.moved(1, to.0, to.1);
        s.up(1, to.0, to.1, true)
    }

    fn tap(s: &mut Screen, x: f64, y: f64, mods: u32) -> u32 {
        s.down(1, x, y, mods);
        s.up(1, x, y, true)
    }

    fn signal(n: usize, k: f64) -> Vec<f32> {
        (0..n)
            .map(|i| {
                let t = i as f64;
                (0.9 * (t * k).sin() * (t * 0.000_31 + k).cos()) as f32
            })
            .collect()
    }

    // Start of each section of a display list, and its end.
    fn sections(out: &[f64]) -> [usize; 8] {
        let h = |i: usize| out[i] as usize;
        let lines = VIEW_HEAD;
        let labels = lines + h(9) * LINE_REC;
        let lanes = labels + h(10) * LABEL_REC;
        let clips = lanes + h(11) * LANE_REC;
        let waves = clips + h(12) * CLIP_REC;
        let marks = waves + h(14);
        let meters = marks + h(15) * MARK_REC;
        let end = meters + h(16) * METER_REC;
        [lines, labels, lanes, clips, waves, marks, meters, end]
    }

    #[test]
    fn frames_and_pixels_round_trip_at_extreme_zooms_without_overflow() {
        let max = 1_800 * 192_000i64;
        let mut v = View::new(192_000.0, 120.0, max);
        v.set_size(1_920.0, 600.0, false);
        let fpps = [
            FPP_MIN,
            1.0 / 3.0,
            1.0,
            7.3,
            4_096.0,
            v.fpp_max(),
            1e300,
            0.0,
            f64::NAN,
            -5.0,
        ];
        for fpp in fpps {
            for scroll in [0.0, 12_345.6, max as f64, -5.0, f64::INFINITY] {
                v.fpp = fpp;
                v.scroll = scroll;
                v.clamp(8);
                assert!(v.fpp >= FPP_MIN && v.fpp <= v.fpp_max());
                assert!(v.scroll >= 0.0 && v.scroll <= max as f64);
                for f in [0, 1, 48_000, max / 2 + 7, max - 1, max] {
                    let x = v.x_of(f);
                    assert!(x.is_finite());
                    assert_eq!(v.frame_at(x), f, "fpp {} scroll {}", v.fpp, v.scroll);
                }
                for px in [v.header_w, v.header_w + 1.0, v.w / 2.0, v.w] {
                    let f = v.frame_at(px);
                    if f > 0 && f < max {
                        assert!((v.x_of(f) - px).abs() <= 0.5 / v.fpp + 1e-6);
                    }
                    let (fa, fb) = v.column_frames(px);
                    assert!(fb > fa);
                }
            }
        }
        assert_eq!(v.frame_at(f64::INFINITY), max);
        assert_eq!(v.frame_at(f64::NEG_INFINITY), 0);
        assert_eq!(v.frame_at(f64::NAN), 0);

        let mut v = View::new(RATE, 120.0, 1_800 * 48_000);
        v.set_size(1_000.0, 400.0, false);
        v.fpp = 100.0;
        v.scroll = 1_000_000.0;
        v.clamp(1);
        let f = v.frame_f(500.0);
        v.zoom(2.0, 500.0, 1);
        assert_eq!(v.fpp, 50.0);
        assert!((v.frame_f(500.0) - f).abs() < 1e-6);
        v.zoom(1e300, 500.0, 1);
        assert_eq!(v.fpp, FPP_MIN);
        v.zoom(1e-300, 500.0, 1);
        assert_eq!(v.fpp, v.fpp_max());
        v.zoom(f64::NAN, 0.0, 1);
        assert_eq!(v.fpp, v.fpp_max());
        assert!(v.scroll.is_finite());
    }

    #[test]
    fn hit_testing_prefers_handles_then_edges_then_bodies() {
        let mut s = screen();
        let a = clip_at(&mut s, 0, 10_000, 30_000, 0, 30_000);
        let b = clip_at(&mut s, 0, 40_000, 20_000, 0, 20_000);
        let c = clip_at(&mut s, 1, 10_000, 800, 0, 800);
        s.ed.project.loop_region = LoopRegion {
            start: 20_000,
            len: 30_000,
            beats: None,
        };
        let on0 = |id: u32, part: Part| Hit::Clip { id, track: 0, part };
        let on1 = |id: u32, part: Part| Hit::Clip { id, track: 1, part };
        assert_eq!(s.hit(270.0, 40.0, false), on0(a, Part::FadeIn));
        assert_eq!(s.hit(566.0, 40.0, false), on0(a, Part::FadeOut));
        assert_eq!(s.hit(272.0, 80.0, false), on0(a, Part::Left));
        assert_eq!(s.hit(290.0, 80.0, false), on0(a, Part::Body));
        assert_eq!(s.hit(418.0, 58.0, false), on0(a, Part::Gain));
        assert_eq!(s.hit(566.0, 104.0, false), on0(a, Part::Repeat));
        // where two clips touch, the edge of the clip under the pointer wins the tie
        assert_eq!(s.hit(566.0, 80.0, false), on0(a, Part::Right));
        assert_eq!(s.hit(570.0, 80.0, false), on0(b, Part::Left));
        // a clip narrower than two slops has no handles and short inner edges
        assert_eq!(s.hit(272.0, 140.0, false), on1(c, Part::Body));
        assert_eq!(s.hit(270.0, 140.0, false), on1(c, Part::Left));
        assert_eq!(s.hit(275.0, 140.0, false), on1(c, Part::Right));
        assert_eq!(s.hit(370.0, 10.0, false), Hit::LoopStart);
        assert_eq!(s.hit(667.0, 10.0, false), Hit::LoopEnd);
        assert_eq!(s.hit(520.0, 10.0, false), Hit::Ruler { frame: 35_200 });
        assert_eq!(s.hit(100.0, 10.0, false), Hit::None);
        assert_eq!(s.hit(100.0, 80.0, false), Hit::Header { track: 0 });
        assert_eq!(
            s.hit(900.0, 80.0, false),
            Hit::Lane {
                track: 0,
                frame: 73_200
            }
        );
        assert_eq!(s.hit(900.0, 395.0, false), Hit::None);
        assert_eq!(s.hit(f64::NAN, 80.0, false), Hit::None);

        s.set_tool(TOOL_CUT);
        assert_eq!(s.hit(272.0, 80.0, false), on0(a, Part::Body));
        assert_eq!(s.hit(270.0, 40.0, false), on0(a, Part::Body));
        s.set_tool(TOOL_SELECT);
        assert_eq!(s.hit(272.0, 80.0, true), on0(a, Part::Body));
        assert_eq!(s.hit(272.0, 80.0, false), on0(a, Part::Left));
        s.moved(9, 272.0, 80.0);
        assert_eq!(s.res[0], CUR_TRIM as f64);
        s.moved(9, 900.0, 80.0);
        assert_eq!(s.res[0], CUR_RANGE as f64);
    }

    #[test]
    fn touch_targets_are_44_px_and_the_slop_is_a_view_parameter() {
        let mut s = screen();
        s.set_size(400.0, 600.0, true);
        s.view.fpp = 100.0;
        s.view.scroll = 0.0;
        assert!(s.view.header_w >= TOUCH_TARGET && s.view.lane_h >= TOUCH_TARGET);
        assert!(2.0 * s.view.slop(true) >= TOUCH_TARGET);
        let a = clip_at(&mut s, 0, 10_000, 30_000, 0, 30_000);
        let on0 = |part: Part| Hit::Clip { id: a, track: 0, part };
        // the clip starts at x 144; its top is at y 34
        assert_eq!(s.hit(124.0, 85.0, true), on0(Part::Left));
        assert_eq!(s.hit(124.0, 85.0, false), Hit::Lane { track: 0, frame: 8_000 });
        assert_eq!(s.hit(160.0, 50.0, true), on0(Part::FadeIn));
        assert_eq!(s.hit(116.0, 85.0, true), Hit::Lane { track: 0, frame: 7_200 });
        s.view.slop_touch = 30.0;
        assert_eq!(s.hit(116.0, 85.0, true), on0(Part::Left));
        assert_eq!(s.hit(20.0, 85.0, true), Hit::Header { track: 0 });
    }

    #[test]
    fn each_drag_makes_its_edit_as_exactly_one_undo_step() {
        let one = |off: i64, frames: i64| {
            let mut s = screen();
            let a = clip_at(&mut s, 0, 10_000, frames, off, 30_000);
            (s, a)
        };

        let (mut s, a) = one(0, 30_000);
        let far = clip_at(&mut s, 1, 200_000, 1_000, 0, 1_000);
        assert_eq!(drag(&mut s, (400.0, 90.0), (450.0, 162.0), 0), FX_COMMIT | FX_REPAINT);
        assert_eq!(s.ed.project.find_clip(a), Some((1, 0)));
        assert_eq!(clip_of(&s, a).start, 15_000);
        assert_eq!(clip_of(&s, far).start, 200_000);
        assert_eq!(s.ed.undo_depth(), 1);
        assert!(s.ed.undo());
        assert_eq!(s.ed.project.find_clip(a), Some((0, 0)));

        let (mut s, a) = one(0, 30_000);
        assert_eq!(drag(&mut s, (272.0, 80.0), (320.0, 80.0), 0), FX_COMMIT | FX_REPAINT);
        let c = clip_of(&s, a);
        assert_eq!((c.start, c.len, c.src_off), (15_200, 24_800, 5_200));
        assert_eq!(s.ed.undo_depth(), 1);

        let (mut s, a) = one(0, 30_000);
        drag(&mut s, (566.0, 80.0), (468.0, 80.0), 0);
        let c = clip_of(&s, a);
        assert_eq!((c.start, c.len), (10_000, 20_000));
        assert_eq!(s.ed.undo_depth(), 1);

        let (mut s, a) = one(0, 30_000);
        drag(&mut s, (270.0, 40.0), (300.0, 40.0), 0);
        assert_eq!((clip_of(&s, a).fade_in, clip_of(&s, a).fade_out), (3_200, 0));
        assert_eq!(s.ed.undo_depth(), 1);

        let (mut s, a) = one(0, 30_000);
        drag(&mut s, (566.0, 40.0), (500.0, 40.0), 0);
        assert_eq!((clip_of(&s, a).fade_in, clip_of(&s, a).fade_out), (0, 6_800));
        assert_eq!(s.ed.undo_depth(), 1);

        let (mut s, a) = one(0, 30_000);
        drag(&mut s, (418.0, 58.0), (418.0, 18.0), 0);
        assert_eq!(clip_of(&s, a).gain_db, 10.0);
        assert_eq!(s.ed.undo_depth(), 1);
        assert!(s.ed.undo());
        assert_eq!(clip_of(&s, a).gain_db, 0.0);

        let (mut s, a) = one(20_000, 100_000);
        assert_eq!(
            drag(&mut s, (400.0, 90.0), (450.0, 90.0), MOD_CTRL),
            FX_COMMIT | FX_REPAINT
        );
        let c = clip_of(&s, a);
        assert_eq!((c.start, c.len, c.src_off), (10_000, 30_000, 15_000));
        assert_eq!(s.take_dirty() & 1, 1);
        assert_eq!(s.ed.undo_depth(), 1);

        let (mut s, a) = one(0, 30_000);
        assert_eq!(
            drag(&mut s, (566.0, 104.0), (1_168.0, 104.0), 0),
            FX_COMMIT | FX_REPAINT
        );
        let starts: Vec<i64> = s.ed.project.tracks[0].clips().iter().map(|c| c.start).collect();
        assert_eq!(starts, vec![10_000, 40_000, 70_000]);
        assert_eq!(clip_of(&s, a).len, 30_000);
        assert_eq!(s.ed.undo_depth(), 1);

        let (mut s, _) = one(0, 30_000);
        let fx = drag(&mut s, (300.0, 10.0), (500.0, 10.0), 0);
        assert_eq!(fx, FX_LOOP | FX_COMMIT | FX_REPAINT);
        assert_eq!((s.res[0], s.res[1]), (13_200.0, 20_000.0));
        assert_eq!(s.ed.project.loop_region.start, 13_200);
        assert_eq!(s.ed.undo_depth(), 0);
        drag(&mut s, (500.0, 10.0), (600.0, 10.0), 0);
        assert_eq!(
            (s.ed.project.loop_region.start, s.ed.project.loop_region.len),
            (13_200, 30_000)
        );

        let (mut s, a) = one(0, 30_000);
        s.ed.project.add_track();
        s.set_tool(TOOL_SELECT);
        assert_eq!(drag(&mut s, (700.0, 80.0), (800.0, 150.0), 0), FX_REPAINT);
        let want = Selection::Range {
            from: 53_200,
            to: 63_200,
            tracks: 0b11,
        };
        assert_eq!(s.ed.selection, want);
        assert_eq!(s.ed.undo_depth(), 0);
        s.set_tool(TOOL_MOVE);
        drag(&mut s, (600.0, 50.0), (250.0, 120.0), 0);
        assert_eq!(s.ed.selection, Selection::Clips(vec![a]));
        assert_eq!(s.ed.undo_depth(), 0);
    }

    #[test]
    fn pointer_cancel_restores_the_document_bit_for_bit() {
        let cases: [(u32, (f64, f64), (f64, f64), u32); 12] = [
            (TOOL_MOVE, (400.0, 90.0), (450.0, 162.0), 0),
            (TOOL_MOVE, (272.0, 80.0), (220.0, 80.0), 0),
            (TOOL_MOVE, (566.0, 80.0), (700.0, 80.0), 0),
            (TOOL_MOVE, (270.0, 40.0), (330.0, 40.0), 0),
            (TOOL_MOVE, (566.0, 40.0), (500.0, 40.0), 0),
            (TOOL_MOVE, (418.0, 58.0), (418.0, 10.0), 0),
            (TOOL_MOVE, (400.0, 90.0), (300.0, 90.0), MOD_CTRL),
            (TOOL_MOVE, (566.0, 104.0), (900.0, 104.0), 0),
            (TOOL_MOVE, (700.0, 50.0), (250.0, 120.0), 0),
            (TOOL_MOVE, (300.0, 10.0), (500.0, 10.0), 0),
            (TOOL_MOVE, (370.0, 10.0), (420.0, 10.0), 0),
            (TOOL_SELECT, (700.0, 80.0), (800.0, 150.0), 0),
        ];
        let mut s = screen();
        clip_at(&mut s, 0, 10_000, 100_000, 20_000, 30_000);
        clip_at(&mut s, 1, 200_000, 1_000, 0, 1_000);
        s.ed.project.loop_region = LoopRegion {
            start: 20_000,
            len: 30_000,
            beats: None,
        };
        s.ed.project.cursor = 5_000;
        for (k, &(tool, from, to, mods)) in cases.iter().enumerate() {
            s.set_tool(tool);
            let before = doc(&s);
            s.down(1, from.0, from.1, mods);
            s.moved(1, (from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0);
            s.moved(1, to.0, to.1);
            if k != 7 && k != 8 {
                assert_ne!(doc(&s), before, "case {} changed nothing while dragging", k);
            }
            assert_eq!(s.up(1, to.0, to.1, false), FX_REPAINT, "case {}", k);
            assert_eq!(doc(&s), before, "case {}", k);
            assert!(!s.ed.history.is_marked());
        }

        // a second finger cancels a live trim the same way
        s.set_tool(TOOL_MOVE);
        let before = doc(&s);
        s.down(1, 272.0, 80.0, 0);
        s.moved(1, 320.0, 80.0);
        assert_ne!(doc(&s), before);
        s.down(2, 600.0, 300.0, 0);
        assert_eq!(doc(&s), before);
        s.up(2, 600.0, 300.0, true);
        s.up(1, 320.0, 80.0, true);
        assert_eq!(doc(&s), before);
    }

    #[test]
    fn moves_snap_to_clip_edges_before_the_grid_and_alt_turns_snapping_off() {
        let mut s = screen();
        s.ed.snap = Snap::Quarter;
        clip_at(&mut s, 0, 40_000, 20_000, 0, 20_000);
        let a = clip_at(&mut s, 1, 0, 10_000, 0, 10_000);

        // the moved end lands 0.3 px from the neighbour's start: the edge wins over the grid
        s.down(1, 200.0, 150.0, 0);
        s.moved(1, 300.0, 150.0);
        s.moved(1, 500.3, 150.0);
        assert_eq!(s.snap_line, Some(40_000));
        let mut out = Vec::new();
        s.display(-1.0, 120.0, &mut out);
        let at = sections(&out);
        let marks: Vec<f64> = out[at[5]..at[6]].chunks(MARK_REC).map(|m| m[0]).collect();
        assert!(marks.contains(&MARK_SNAP) && marks.contains(&MARK_GHOST));
        s.up(1, 500.3, 150.0, true);
        assert_eq!(clip_of(&s, a).start, 30_000);

        // nothing within 8 px: the start goes to the nearest quarter (24,000 frames at 120 BPM)
        drag(&mut s, (500.0, 150.0), (900.0, 150.0), 0);
        assert_eq!(clip_of(&s, a).start, 72_000);

        drag(&mut s, (900.0, 150.0), (880.1, 150.0), MOD_ALT);
        assert_eq!(clip_of(&s, a).start, 70_010);

        // a trimmed edge snaps to the grid too
        drag(&mut s, (870.0, 150.0), (910.0, 150.0), 0);
        assert_eq!(clip_of(&s, a).start, 72_000);

        // range edges: one on the grid, one on a clip edge
        s.set_tool(TOOL_SELECT);
        drag(&mut s, (800.0, 80.0), (575.0, 80.0), 0);
        let want = Selection::Range {
            from: 40_000,
            to: 72_000,
            tracks: 0b01,
        };
        assert_eq!(s.ed.selection, want);
    }

    fn summed_source(l: &[f32], r: &[f32], freed: &FreedList) -> Source {
        let mut src = Source::new(1, 2, l.len() as i64, freed);
        for b in 0..src.block_count() {
            let a = b * BLOCK_FRAMES;
            let e = (a + BLOCK_FRAMES).min(l.len());
            let mut sums = vec![0i16; SUM_VALUES];
            summarise(&l[a..e], Some(&r[a..e]), &mut sums);
            assert!(src.set_block(b, BlockState::Present, &sums));
        }
        src
    }

    fn q(x: f32) -> f64 {
        (quantise(x) as f32 / 32_767.0) as f64
    }

    fn min_max(l: &[f32], r: &[f32]) -> (f32, f32) {
        l.iter()
            .chain(r)
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), &x| {
                (lo.min(x), hi.max(x))
            })
    }

    #[test]
    fn waveform_columns_match_a_direct_min_max_of_the_audio_at_several_zooms() {
        let freed: FreedList = Rc::new(RefCell::new(Vec::new()));
        let frames = 3 * BLOCK_FRAMES + 7_777;
        let (l, r) = (signal(frames, 0.0123), signal(frames, 0.0071));
        let src = summed_source(&l, &r, &freed);
        let n = frames as i64;
        let cases = [
            (0.5, 40_000.0, false),
            (37.0, 0.0, true),
            (256.0, 0.0, false),
            (1_000.0, 0.0, true),
            (5_000.0, 0.0, false),
            (20_000.0, 0.0, true),
        ];
        for (fpp, scroll, reverse) in cases {
            let mut v = View::new(RATE, 120.0, 1_800 * 48_000);
            v.set_size(2_000.0, 300.0, false);
            v.fpp = fpp;
            v.scroll = scroll;
            let win = Win {
                start: 1_000,
                len: n - 600,
                src_off: 300,
                reverse,
                gain: 1.0,
            };
            let mut out = Vec::new();
            let cols = v.columns(&src.summaries, n, &win, v.header_w, v.w, &mut out);
            assert!(cols > 0);
            assert_eq!(out.len(), cols * COL_REC);
            for col in out.chunks(COL_REC) {
                let (fa, fb) = v.column_frames(col[0]);
                let (a, b) = win.source_span(fa, fb).unwrap();
                let (size, _) = summary_level(b - a);
                let wa = (a / size * size) as usize;
                let wb = ((b + size - 1) / size * size).min(n) as usize;
                let (lo, hi) = min_max(&l[wa..wb], &r[wa..wb]);
                assert_eq!((col[1], col[2]), (q(lo), q(hi)), "fpp {} x {}", fpp, col[0]);
                assert!(col[3] >= 0.0 && col[3] <= col[1].abs().max(col[2].abs()) + 1e-4);
            }
        }

        // columns that line up with the summary entries are exactly the audio's min and max
        let mut v = View::new(RATE, 120.0, 1_800 * 48_000);
        v.set_size(2_000.0, 300.0, false);
        v.fpp = 256.0;
        let win = Win {
            start: 0,
            len: n,
            src_off: 0,
            reverse: false,
            gain: 1.0,
        };
        let mut out = Vec::new();
        v.columns(&src.summaries, n, &win, v.header_w, v.w, &mut out);
        for col in out.chunks(COL_REC) {
            let (fa, fb) = v.column_frames(col[0]);
            assert_eq!(fa % 256, 0);
            let (a, b) = (fa as usize, fb.min(n) as usize);
            let (lo, hi) = min_max(&l[a..b], &r[a..b]);
            assert_eq!((col[1], col[2]), (q(lo), q(hi)));
        }
    }

    #[test]
    fn imported_summaries_equal_the_ones_the_worklet_records() {
        let mut p = Pool::new(16);
        p.reserve(16);
        assert!(p.source_new(1, 2, 2));
        assert!(p.source_new(2, 1, 1));
        let (l, r) = (signal(BLOCK_FRAMES, 0.02), signal(BLOCK_FRAMES, 0.013));
        for (index, frames) in [(0usize, BLOCK_FRAMES), (1, 10_000)] {
            let mut planar = l[..frames].to_vec();
            planar.extend_from_slice(&r[..frames]);
            assert!(p.block_load(1, index, 3, frames, &planar));
            let mut mine = vec![0i16; SUM_VALUES];
            summarise(&l[..frames], Some(&r[..frames]), &mut mine);
            assert_eq!(p.summary(1, index).unwrap(), &mine[..]);
        }
        assert!(p.block_load(2, 0, 1, 300, &l[..300]));
        let mut mine = vec![0i16; SUM_VALUES];
        summarise(&l[..300], None, &mut mine);
        assert_eq!(p.summary(2, 0).unwrap(), &mine[..]);
    }

    #[test]
    fn the_display_list_lays_out_lanes_clips_waves_marks_and_meters() {
        let mut s = screen();
        let a = clip_at(&mut s, 0, 10_000, 30_000, 0, 30_000);
        s.ed.select_clip(a, false);
        s.ed.project.loop_region = LoopRegion {
            start: 20_000,
            len: 30_000,
            beats: None,
        };
        let mut tele = vec![-120.0f32; 64];
        tele[TELE_TRACKS_AT] = -6.0;
        tele[TELE_MASTER_L] = -1.0;
        s.set_tele(&tele);
        let mut out = Vec::new();
        let len = s.display(20_000.0, 120.0, &mut out);
        assert_eq!(len, out.len());
        let at = sections(&out);
        assert_eq!(at[7], out.len());
        assert_eq!(out[5], 368.5);
        assert_eq!((out[6], out[7], out[8]), (368.0, 668.0, 168.5));
        assert_eq!((out[11], out[12], out[13], out[15], out[16]), (1.0, 1.0, 1.0, 0.0, 3.0));
        assert_eq!(&out[at[0]..at[0] + LINE_REC], &[168.5, 2.0]);
        assert_eq!(&out[at[1]..at[1] + LABEL_REC], &[168.0, 1.0, 0.0, 0.0]);
        assert_eq!(&out[at[2]..at[3]], &[36.0, 0.0, LANE_FOCUS as f64, 0.0]);
        let c = &out[at[3]..at[4]];
        assert_eq!(&c[..5], &[268.0, 38.0, 300.0, 68.0, CLIP_SELECTED as f64]);
        assert!((c[5] - (38.0 + 68.0 * 24.0 / 84.0)).abs() < 1e-4);
        assert_eq!((c[6], c[7], c[10]), (0.0, 0.0, a as f64));
        let w = &out[at[4]..at[5]];
        assert_eq!((w[0], w[1], w[2]), (0.0, 300.0, 268.0));
        assert_eq!(w.len(), 2 + 300 * COL_REC);
        let m = &out[at[6]..at[7]];
        assert_eq!(m[0], 0.0);
        assert!((m[1] - 0.9).abs() < 1e-6);
        assert_eq!(&m[METER_REC..METER_REC + 2], &[8.0, (59.0f32 / 60.0) as f64]);

        // while a clip is dragged onto another track, what it would cover is dimmed
        let b = clip_at(&mut s, 1, 15_000, 10_000, 0, 10_000);
        s.down(1, 400.0, 90.0, 0);
        s.moved(1, 420.0, 130.0);
        s.moved(1, 450.0, 162.0);
        s.display(-1.0, 120.0, &mut out);
        let at = sections(&out);
        assert_eq!(out[12], 2.0);
        let flags = |i: usize| out[at[3] + i * CLIP_REC + 4] as u32;
        assert_eq!(flags(0) & CLIP_MOVING, CLIP_MOVING);
        assert_eq!(flags(1) & CLIP_DIMMED, CLIP_DIMMED);
        assert_eq!(out[at[3] + CLIP_REC + 10], b as f64);
        assert_eq!(&out[at[5]..at[5] + 4], &[MARK_GHOST, 318.0, 110.0, 300.0]);
        s.up(1, 450.0, 162.0, false);
    }

    #[test]
    fn pinch_zooms_about_its_centre_and_cancels_the_drag_it_interrupts() {
        let mut s = screen();
        clip_at(&mut s, 0, 10_000, 30_000, 0, 30_000);
        let before = doc(&s);
        s.down(1, 272.0, 80.0, MOD_TOUCH);
        s.moved(1, 320.0, 80.0);
        s.down(2, 520.0, 80.0, MOD_TOUCH);
        assert_eq!(doc(&s), before);
        let f = s.view.frame_f(420.0);
        s.moved(2, 720.0, 80.0);
        assert_eq!(s.view.fpp, 50.0);
        assert!((s.view.frame_f(520.0) - f).abs() < 1e-6);
        assert_eq!(s.up(2, 720.0, 80.0, true), FX_REPAINT);
        assert_eq!(s.moved(1, 600.0, 80.0), 0);
        assert_eq!(s.up(1, 600.0, 80.0, true), 0);
        assert_eq!(doc(&s), before);
        assert_eq!(s.down(1, 400.0, 90.0, 0), FX_HOLD);
        s.up(1, 400.0, 90.0, false);
    }

    #[test]
    fn taps_select_seek_and_split_and_a_long_press_opens_the_clip_menu() {
        let mut s = screen();
        let a = clip_at(&mut s, 0, 10_000, 30_000, 0, 30_000);
        s.set_tool(TOOL_SELECT);
        assert_eq!(tap(&mut s, 400.0, 90.0, 0), FX_REPAINT);
        assert_eq!(s.ed.selected_clips(), vec![a]);
        assert_eq!(tap(&mut s, 800.0, 80.0, 0), FX_SEEK | FX_REPAINT);
        assert_eq!((s.res[0], s.ed.project.cursor), (63_200.0, 63_200));
        assert_eq!(s.ed.selection, Selection::None);
        s.ed.snap = Snap::Bar;
        assert_eq!(tap(&mut s, 700.0, 10.0, 0), FX_SEEK | FX_REPAINT);
        assert_eq!(s.ed.project.cursor, 96_000);
        s.ed.snap = Snap::Off;

        s.set_tool(TOOL_MOVE);
        assert_eq!(s.down(1, 400.0, 90.0, MOD_TOUCH), FX_HOLD);
        assert_eq!(s.hold(1), FX_MENU | FX_REPAINT);
        assert_eq!(&s.res[..4], &[0.0, a as f64, 400.0, 90.0]);
        assert_eq!(s.ed.selected_clips(), vec![a]);
        s.moved(1, 600.0, 90.0);
        assert_eq!(s.up(1, 600.0, 90.0, true), 0);
        assert_eq!(clip_of(&s, a).start, 10_000);
        assert_eq!(s.ed.undo_depth(), 0);

        s.set_tool(TOOL_CUT);
        assert_eq!(tap(&mut s, 400.0, 90.0, 0), FX_COMMIT | FX_REPAINT);
        let starts: Vec<i64> = s.ed.project.tracks[0].clips().iter().map(|c| c.start).collect();
        assert_eq!(starts, vec![10_000, 23_200]);
        assert_eq!(s.ed.undo_depth(), 1);
    }

    #[test]
    fn commands_report_what_the_page_has_to_do() {
        let mut s = screen();
        let a = clip_at(&mut s, 0, 0, 30_000, 0, 30_000);
        let src = clip_of(&s, a).source.id;
        s.ed.select_clip(a, false);
        s.ed.project.cursor = 12_000;
        assert_eq!(s.command(CMD_SPLIT, -1.0, 0.0), FX_COMMIT | FX_REPAINT);
        assert_eq!(s.ed.project.tracks[0].clips().len(), 2);
        assert_eq!(s.take_dirty(), 1);
        assert_eq!(s.command(CMD_UNDO, 0.0, 0.0), FX_COMMIT | FX_REPAINT);
        assert_eq!(s.ed.project.tracks[0].clips().len(), 1);
        assert_eq!(s.command(CMD_SELECT_NONE, 0.0, 0.0), FX_REPAINT);
        assert_eq!(s.command(CMD_DELETE, 0.0, 0.0), 0);
        for _ in 1..crate::MAX_TRACKS {
            let fx = s.command(CMD_TRACK_ADD, 0.0, 0.0);
            assert_eq!(fx & (FX_COMMIT | FX_PARAM), FX_COMMIT | FX_PARAM);
            assert_eq!(s.res[2], -1.0);
        }
        assert_eq!(s.command(CMD_TRACK_ADD, 0.0, 0.0), FX_FULL);
        assert_eq!(s.res[0], FULL_TRACKS);
        s.ed.select_range(0, 96_000, 0b1);
        assert_eq!(s.command(CMD_LOOP_FROM_SELECTION, 0.0, 0.0) & FX_LOOP, FX_LOOP);
        assert_eq!((s.res[0], s.res[1]), (0.0, 96_000.0));
        s.ed.select_all();
        assert_eq!(s.command(CMD_DELETE, 0.0, 0.0) & FX_COMMIT, FX_COMMIT);
        assert_eq!(s.command(CMD_CLEAR_HISTORY, 0.0, 0.0) & FX_FREED, FX_FREED);
        assert_eq!(s.take_freed(), vec![(src, 0, u32::MAX)]);
    }

    #[test]
    fn a_track_gain_drag_is_one_undo_step_and_pushes_every_value() {
        let mut s = screen();
        assert_eq!(s.track_set(0, F_GAIN, -3.0, PHASE_BEGIN), FX_PARAM | FX_REPAINT);
        assert_eq!(s.track_set(0, F_GAIN, -6.0, PHASE_MOVE), FX_PARAM | FX_REPAINT);
        assert_eq!(
            s.track_set(0, F_GAIN, -9.0, PHASE_END),
            FX_PARAM | FX_REPAINT | FX_COMMIT
        );
        assert_eq!(&s.res[..3], &[0.0, F_GAIN as f64, -9.0]);
        assert_eq!(s.ed.undo_depth(), 1);
        assert_eq!(s.track_set(0, F_MUTE, 1.0, PHASE_END) & FX_PARAM, FX_PARAM);
        assert_eq!(s.ed.undo_depth(), 1);
        assert!(s.ed.undo());
        assert_eq!((s.track_get(0, F_GAIN), s.track_get(0, F_MUTE)), (0.0, 1.0));
        assert_eq!(s.track_set(5, F_GAIN, 0.0, PHASE_END), 0);
    }

    #[test]
    fn a_take_draws_live_and_lands_as_one_undo_step() {
        let mut s = screen();
        s.ed.project.cursor = 48_000;
        let id = s.take_new();
        assert_eq!((s.res[0], s.res[1], s.res[2]), (48_000.0, 1.0, 1.0));
        let sums = vec![1_000i16; SUM_VALUES];
        assert_eq!(s.take_block(id, 0, BLOCK_FRAMES, 3, &sums), FX_REPAINT);
        assert_eq!(s.take_live(id, BLOCK + 500, &sums), FX_REPAINT);
        assert_eq!(s.take_block(id + 1, 0, BLOCK_FRAMES, 3, &sums), 0);
        let mut out = Vec::new();
        s.display(-1.0, 120.0, &mut out);
        let at = sections(&out);
        assert_eq!((out[5], out[12]), (-1.0, 1.0));
        let c = &out[at[3]..at[4]];
        assert_eq!(c[4] as u32 & CLIP_LIVE, CLIP_LIVE);
        assert_eq!((c[0], c[10]), (648.0, 0.0));
        assert!(out[13] == 1.0 && out[at[4] + 3] > 0.0);
        let fx = s.take_end(id, BLOCK + 1_000, REASON_STOP);
        assert_eq!(fx & FX_COMMIT, FX_COMMIT);
        let clips = s.ed.project.tracks[0].clips();
        assert_eq!(clips.len(), 1);
        assert_eq!(
            (clips[0].start, clips[0].len, clips[0].src_off),
            (48_000, BLOCK + 1_000, 0)
        );
        assert_eq!(s.ed.selected_clips(), vec![clips[0].id]);
        assert_eq!(s.ed.undo_depth(), 1);

        let mut s = screen();
        while s.ed.project.tracks.len() < 3 {
            s.ed.project.add_track();
        }
        s.ed.project.loop_region = LoopRegion {
            start: 0,
            len: 96_000,
            beats: None,
        };
        s.ed.set_arm(0, true);
        let id = s.take_new();
        assert_eq!((s.res[1], s.res[2]), ((1 | 2 << 4 | 3 << 8) as f64, 3.0));
        assert_eq!(s.take_pass(id, 0, 0, 0, 96_000), FX_REPAINT);
        assert_eq!(s.take_pass(id, 1, 0, 96_000, 96_000), FX_REPAINT);
        let fx = s.take_end(id, 2 * 96_000 + 5_000, REASON_POOL);
        assert_eq!(fx & FX_COMMIT, FX_COMMIT);
        assert_eq!(s.res[0], 3.0);
        let got: Vec<(i64, i64, i64)> = (0..3)
            .map(|t| {
                let c = &s.ed.project.tracks[t].clips()[0];
                (c.start, c.len, c.src_off)
            })
            .collect();
        assert_eq!(got, vec![(0, 96_000, 0), (0, 96_000, 96_000), (0, 5_000, 192_000)]);
        assert_eq!(s.ed.undo_depth(), 1);
        assert!(s.status().contains("memory"));
    }

    #[test]
    fn an_import_summarises_its_blocks_and_lands_as_one_undo_step() {
        let mut s = screen();
        let frames = BLOCK_FRAMES + 100;
        let id = s.import_begin(2, frames as i64);
        assert!(id > 0);
        assert_eq!(s.res[0], 2.0);
        let l = signal(frames, 0.01);
        let mut planar = l[..BLOCK_FRAMES].to_vec();
        planar.extend_from_slice(&l[..BLOCK_FRAMES]);
        assert_eq!(s.import_block(id, 0, BLOCK_FRAMES, &planar), 1);
        let r = signal(100, 0.5);
        let mut planar = l[BLOCK_FRAMES..].to_vec();
        planar.extend_from_slice(&r);
        assert_eq!(s.import_block(id, 1, 100, &planar), 3);
        assert_eq!(s.import_block(id, 2, 100, &planar), 0);
        assert_eq!(s.import_end(id, 0, 1_000) & FX_COMMIT, FX_COMMIT);
        let c = clip_of(&s, s.res[0] as u32);
        assert_eq!((c.start, c.len), (1_000, frames as i64));
        assert_eq!(c.source.block(0), BlockState::Mono);
        let mut want = vec![0i16; SUM_VALUES];
        summarise(&l[..BLOCK_FRAMES], Some(&l[..BLOCK_FRAMES]), &mut want);
        assert_eq!(c.source.summary(0), &want[..]);
        assert_eq!(s.summaries(c.source.id).unwrap()[..SUM_VALUES], want[..]);
        assert_eq!(s.ed.undo_depth(), 1);
        assert_eq!(s.import_begin(2, 0), 0);
        assert_eq!(s.res[0], FULL_TIMELINE);
    }
}

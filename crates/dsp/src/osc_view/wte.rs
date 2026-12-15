//! Wavetable editor of the user wavetable: 1 to `WTE_MAX_FRAMES` frames, each `WTE_BINS` harmonic levels (0..1)
//! and phases (0..1 of a turn) of a `WTE_CYCLE`-sample cycle. Key frames hold what was drawn; the frames between
//! two keys are made from them by the table's morph (`WT_MORPH_*`, as the sized tables fill theirs), the frames
//! before the first key and after the last copy it. The waveform view and the harmonic view are two views of the
//! same frame: a drawn waveform is analysed back into its harmonics. Frame tools work on the selected range.
//! `wte_view` holds the canvas: layout, drawing and the pointer.

use super::harm::{HarmEdit, HARM_BINS, HARM_FRAMES, HARM_SAVE_LEN};
use crate::math::{fft_in_place, Rng};
use crate::ui_law::{harmonic_fill, HarmonicShape};
use crate::wavetable::{
    morph_as_taken, morph_between, WT_MAX_FRAMES, WT_MORPH_CROSSFADE, WT_MORPH_SPECTRAL, WT_MORPH_ZERO_ALL,
    WT_MORPH_ZERO_FUND,
};
use core::f32::consts::{FRAC_PI_2, TAU};

pub const WTE_CYCLE: usize = 2048;
/// Harmonics 1..=1024: the last one sits at the cycle's Nyquist.
pub const WTE_BINS: usize = WTE_CYCLE / 2;
pub const WTE_MAX_FRAMES: usize = WT_MAX_FRAMES;
/// Version of `save`; version 1 is `HarmEdit::save` (16 frames x 64 harmonics).
const SAVE_VERSION: f32 = 2.0;
const SAVE_HEAD: usize = 4;
/// Levels drawn below this read as silence.
pub(super) const SNAP: f32 = 0.02;

macro_rules! ops {
    ($($name:ident = $label:literal,)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        #[repr(u8)]
        pub enum WteOp { $($name,)* }
        pub const WTE_OPS: &[&str] = &[$($label,)*];
        const ALL_OPS: &[WteOp] = &[$(WteOp::$name,)*];
    };
}

ops! {
    ClearAll = "Clear All",
    ClearAbove = "Clear Above Cursor",
    ClearBelow = "Clear Below Cursor",
    Saw = "Saw",
    RandomLow = "Randomize Up To Cursor",
    RandomLowHalf = "Randomize Up To Cursor (Halves)",
    RandomAll = "Randomize All",
    RandomGaps = "Random Gaps",
    Fade = "Progressive Fade",
    OctaveUp = "Octave Up",
    OctaveDown = "Octave Down",
    RepeatToCursor = "Repeat Up To Cursor",
    ToAllFrames = "This Row To All Key Frames",
    FillSaw = "SAW",
    FillSquare = "SQUARE",
    FillSine = "SINE",
    FillOrgan = "ORGAN",
    FillFormant = "FORMANT",
    FillRandom = "RANDOM",
    KeyFrame = "Key Frame On / Off",
    Insert = "Insert Frame",
    Duplicate = "Duplicate Selection",
    Remove = "Remove Selection",
    Copy = "Copy Selection",
    Paste = "Paste Here",
    Crop = "Crop To Selection",
    KeepEvery2 = "Keep Every 2nd Frame",
    KeepEvery3 = "Keep Every 3rd Frame",
    KeepEvery4 = "Keep Every 4th Frame",
    ReverseFrames = "Reverse Frame Order",
    MoveLeft = "Move Selection Left",
    MoveRight = "Move Selection Right",
    RemoveMorph = "Remove Morph Frames",
    MorphCrossfade = "CROSSFADE",
    MorphSpectral = "SPECTRAL",
    MorphZeroFund = "SPECTRAL 0 FUND",
    MorphZeroAll = "SPECTRAL 0 PHASE",
    NormalizeEach = "Normalize Each",
    NormalizeTogether = "Normalize Together",
    Invert = "Invert",
    ReverseCycle = "Reverse Cycle",
    FadeEdges = "Fade Edges",
    RemoveFundamental = "Remove Fundamental",
    LevelsToAll = "Levels To All Frames",
    PhasesToAll = "Phases To All Frames",
    Blur = "Blur Levels Across Frames",
    RemoveDC = "Remove DC",
    PhaseAlign = "Phase Align",
    XFadeEdges = "X-Fade Edges",
    ScopeAll = "ALL FRAMES",
    RangeSelect = "RANGE",
    MaskAll = "ALL H",
    MaskOdd = "ODD H",
    MaskEven = "EVEN H",
    SnapQuarters = "SNAP 1/4",
    DbScale = "DB",
    ZoomIn = "ZOOM +",
    ZoomOut = "ZOOM -",
    GridXDown = "X -",
    GridXUp = "X +",
    GridYDown = "Y -",
    GridYUp = "Y +",
    BrushFlat = "FLAT",
    BrushSine = "SINE",
    BrushSlopeUp = "SLOPE UP",
    BrushSlopeDown = "SLOPE DOWN",
    BrushCurveUp = "CURVE UP",
    BrushCurveDown = "CURVE DOWN",
    BrushPeak = "HALF PEAK",
    BrushValley = "HALF VALLEY",
    BrushLine = "LINE",
    BrushCurve = "CURVED",
    BrushNudge = "NUDGE",
    BrushMirror = "MIRROR",
    SortByBrightness = "Sort By Brightness",
    SortByRms = "Sort By RMS",
    SortByPeak = "Sort By Peak",
    SortByFundamental = "Sort By Fundamental",
    SortReverse = "Sort Reverse",
}

/// First op of each group the shell lays out: harmonic menu, fill buttons, frame menu, morph modes, process menu,
/// toggles and view steps, brushes, sort menu; then the op count.
pub const WTE_GROUPS: [(&str, WteOp); 8] = [
    ("WTE_HARM", WteOp::ClearAll),
    ("WTE_FILL", WteOp::FillSaw),
    ("WTE_FRAME", WteOp::KeyFrame),
    ("WTE_MORPH", WteOp::MorphCrossfade),
    ("WTE_PROCESS", WteOp::NormalizeEach),
    ("WTE_TOGGLE", WteOp::ScopeAll),
    ("WTE_BRUSH", WteOp::BrushFlat),
    ("WTE_SORT", WteOp::SortByBrightness),
];
/// What a frame is, by `is_key`: made from its neighbours, or a key frame.
pub const WTE_FRAME_KINDS: [&str; 2] = ["MORPH", "KEY"];
/// The texts `WtEdit::text` gives.
pub const WTE_TEXTS: [&str; 4] = ["FRAME", "HARMONIC", "GRID_X", "GRID_Y"];
/// Grid sizes the steppers go through; 0 draws freehand (X) or does not snap (Y).
pub const GRID_STEPS: [usize; 15] = [0, 1, 2, 3, 4, 6, 8, 12, 16, 24, 32, 48, 64, 96, 128];
/// Harmonics shown at first, and the fewest a zoom shows.
pub const ZOOM_DEFAULT: usize = 48;
pub const ZOOM_MIN: usize = 8;
/// Share of the cycle each fade edge takes without an X grid.
const FADE_SHARE: usize = 16;

impl WteOp {
    pub fn from_u32(v: u32) -> Option<Self> {
        ALL_OPS.get(v as usize).copied()
    }
}

/// The two rows of the harmonic view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    Levels,
    Phases,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mask {
    All,
    Odd,
    Even,
}

impl Mask {
    /// Whether drawing may change harmonic `bin + 1`.
    pub fn takes(self, bin: usize) -> bool {
        match self {
            Mask::All => true,
            Mask::Odd => bin % 2 == 0,
            Mask::Even => bin % 2 == 1,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Brush {
    Flat,
    Sine,
    SlopeUp,
    SlopeDown,
    CurveUp,
    CurveDown,
    Peak,
    Valley,
    Line,
    Curve,
    Nudge,
    Mirror,
}

const BRUSHES: [Brush; 12] = [
    Brush::Flat,
    Brush::Sine,
    Brush::SlopeUp,
    Brush::SlopeDown,
    Brush::CurveUp,
    Brush::CurveDown,
    Brush::Peak,
    Brush::Valley,
    Brush::Line,
    Brush::Curve,
    Brush::Nudge,
    Brush::Mirror,
];

/// A cycle and its harmonics, both ways. Harmonic h at level l and phase p adds `l * sin(2 pi (h t + p))`; the
/// one at Nyquist keeps its sign as phase 0.25 (positive) or 0.75.
pub struct Fft {
    re: Vec<f32>,
    im: Vec<f32>,
}

impl Default for Fft {
    fn default() -> Self {
        Self {
            re: vec![0.0; WTE_CYCLE],
            im: vec![0.0; WTE_CYCLE],
        }
    }
}

impl Fft {
    pub fn synth(&mut self, lv: &[f32], ph: &[f32], out: &mut [f32]) {
        let n = WTE_CYCLE;
        let half = 0.5 * n as f32;
        self.re.fill(0.0);
        self.im.fill(0.0);
        for h in 1..WTE_BINS {
            let a = TAU * ph[h - 1] - FRAC_PI_2;
            let m = half * lv[h - 1];
            (self.re[h], self.im[h]) = (m * a.cos(), m * a.sin());
            (self.re[n - h], self.im[n - h]) = (self.re[h], -self.im[h]);
        }
        self.re[WTE_BINS] = lv[WTE_BINS - 1] * (TAU * ph[WTE_BINS - 1]).sin() * n as f32;
        fft_in_place(&mut self.re, &mut self.im, true);
        out.copy_from_slice(&self.re[..n]);
    }

    /// The harmonics of `cycle` (its DC left out); levels are not clamped.
    pub fn analyze(&mut self, cycle: &[f32], lv: &mut [f32], ph: &mut [f32]) {
        let n = WTE_CYCLE;
        for (o, &v) in self.re.iter_mut().zip(cycle) {
            *o = if v.is_finite() { v } else { 0.0 };
        }
        self.im.fill(0.0);
        fft_in_place(&mut self.re, &mut self.im, false);
        let g = 2.0 / n as f32;
        for h in 1..WTE_BINS {
            lv[h - 1] = self.re[h].hypot(self.im[h]) * g;
            ph[h - 1] = ((self.im[h].atan2(self.re[h]) + FRAC_PI_2) / TAU).rem_euclid(1.0);
        }
        let v = self.re[WTE_BINS] / n as f32;
        lv[WTE_BINS - 1] = v.abs();
        ph[WTE_BINS - 1] = if v >= 0.0 { 0.25 } else { 0.75 };
    }
}

fn to_xy(l: f32, p: f32) -> (f64, f64) {
    let a = (TAU * p - FRAC_PI_2) as f64;
    (l as f64 * a.cos(), l as f64 * a.sin())
}

fn to_polar((re, im): (f64, f64)) -> (f32, f32) {
    let l = re.hypot(im) as f32;
    let p = ((im.atan2(re) as f32 + FRAC_PI_2) / TAU).rem_euclid(1.0);
    (l, if l > 0.0 { p } else { 0.0 })
}

/// A pointer drag in progress; `wte_view` reads and writes it.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Drag {
    None,
    /// The harmonic rows: the row, the bin and the value last set.
    Bars(Row, usize, f32),
    /// The waveform: the sample and value last set, the cycle drawn on.
    Wave {
        at: usize,
        v: f32,
    },
    /// The frame strip: press point, time, first frame shown then, the frame pressed, moved, reordering, target.
    Strip {
        x0: f32,
        y0: f32,
        t0: f32,
        first: f32,
        frame: usize,
        moved: bool,
        reorder: bool,
        to: usize,
    },
    /// The harmonic overview bar.
    Overview,
}

/// Maximum number of undo snapshots retained by `WtEdit`.
const WTE_UNDO_CAP: usize = 32;

#[derive(Clone)]
struct WteSnap {
    lv: Vec<f32>,
    ph: Vec<f32>,
    key: Vec<bool>,
    morph: u32,
    cur: usize,
    sel: (usize, usize),
    anchor: usize,
}

pub struct WtEdit {
    pub(super) lv: Vec<f32>,
    pub(super) ph: Vec<f32>,
    pub(super) key: Vec<bool>,
    /// How the frames between key frames are made (`WT_MORPH_*` other than none).
    pub morph: u32,
    /// The frame shown and edited, and the selected range (inclusive) with the frame it grows from.
    pub cur: usize,
    pub sel: (usize, usize),
    anchor: usize,
    /// A tap on the strip grows the selection from its anchor instead of starting one.
    pub range_mode: bool,
    /// Process ops work on every key frame instead of the current frame.
    pub scope_all: bool,
    clip: Vec<(Vec<f32>, Vec<f32>)>,
    /// The bin the cursor ops start from, and the row last drawn on.
    pub cursor: usize,
    pub row: Row,
    pub mask: Mask,
    pub snap: bool,
    pub db: bool,
    /// First harmonic bin shown and how many.
    pub first: usize,
    pub count: usize,
    /// `GRID_STEPS` indices of the waveform's X and Y grids.
    pub grid: (usize, usize),
    pub brush: Brush,
    /// First frame the strip shows (fractional while it scrolls).
    pub strip_first: f32,
    /// The strip scrolls to the current frame at the next view.
    pub(super) follow: bool,
    pub(super) drag: Drag,
    pub(super) fft: Fft,
    pub(super) wave: Vec<f32>,
    /// The cycle last drawn (DC and level as drawn) and the frame and harmonics it gave: the next stroke on that
    /// frame starts from it while the frame still holds them.
    pub(super) drawn: Option<(usize, Vec<f32>, Vec<f32>, Vec<f32>)>,
    rng: Rng,
    undo_stack: Vec<WteSnap>,
    redo_stack: Vec<WteSnap>,
}

impl Clone for WtEdit {
    fn clone(&self) -> Self {
        let mut e = Self::blank(1);
        e.lv.clone_from(&self.lv);
        e.ph.clone_from(&self.ph);
        e.key.clone_from(&self.key);
        e.morph = self.morph;
        e.cur = self.cur;
        e.sel = self.sel;
        e
    }
}

impl Default for WtEdit {
    /// The default of the harmonic editor: a saw on frame 1 turning into a square on frame 16.
    fn default() -> Self {
        Self::from_harm(&HarmEdit::default())
    }
}

impl WtEdit {
    pub(super) fn blank(frames: usize) -> Self {
        let n = frames.clamp(1, WTE_MAX_FRAMES);
        let mut key = vec![false; n];
        key[0] = true;
        Self {
            lv: vec![0.0; n * WTE_BINS],
            ph: vec![0.0; n * WTE_BINS],
            key,
            morph: WT_MORPH_SPECTRAL,
            cur: 0,
            sel: (0, 0),
            anchor: 0,
            range_mode: false,
            scope_all: false,
            clip: Vec::new(),
            cursor: 0,
            row: Row::Levels,
            mask: Mask::All,
            snap: false,
            db: false,
            first: 0,
            count: ZOOM_DEFAULT,
            grid: (0, 0),
            brush: Brush::Flat,
            strip_first: 0.0,
            follow: true,
            drag: Drag::None,
            fft: Fft::default(),
            wave: vec![0.0; WTE_CYCLE],
            drawn: None,
            rng: Rng::new(1),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }

    /// The table of the 16-frame, 64-harmonic editor: its key frames and frames made the same way.
    pub fn from_harm(h: &HarmEdit) -> Self {
        let mut e = Self::blank(HARM_FRAMES);
        for f in 0..HARM_FRAMES {
            e.key[f] = h.is_key(f);
            let (l, p) = h.frame(f);
            let r = f * WTE_BINS;
            e.lv[r..r + HARM_BINS].copy_from_slice(&l);
            e.ph[r..r + HARM_BINS].copy_from_slice(&p);
        }
        e
    }

    pub fn reseed(&mut self, seed: u32) {
        self.rng = Rng::new(seed);
    }

    pub fn frames(&self) -> usize {
        self.key.len()
    }

    pub fn is_key(&self, f: usize) -> bool {
        self.key.get(f).copied().unwrap_or(false)
    }

    fn keyed(&self) -> usize {
        self.key.iter().filter(|&&k| k).count()
    }

    /// Harmonic `h` (0-based) of key frame `k` as the morph takes it.
    fn taken(&self, k: usize, h: usize) -> (f64, f64) {
        let at = k * WTE_BINS + h;
        morph_as_taken(to_xy(self.lv[at], self.ph[at]), h + 1, self.morph)
    }

    /// The levels and phases frame `f` plays.
    pub fn frame_into(&self, f: usize, lv: &mut [f32], ph: &mut [f32]) {
        let f = f.min(self.frames() - 1);
        let zero = self.morph == WT_MORPH_ZERO_ALL || self.morph == WT_MORPH_ZERO_FUND;
        if self.key[f] && !zero {
            let r = f * WTE_BINS..(f + 1) * WTE_BINS;
            lv.copy_from_slice(&self.lv[r.clone()]);
            ph.copy_from_slice(&self.ph[r]);
            return;
        }
        let before = (0..=f).rev().find(|&k| self.key[k]);
        let after = (f..self.frames()).find(|&k| self.key[k]);
        let (a, b, t) = match (before, after) {
            (Some(a), Some(b)) if a != b => (a, b, (f - a) as f64 / (b - a) as f64),
            (Some(k), _) | (None, Some(k)) => (k, k, 0.0),
            (None, None) => {
                lv.fill(0.0);
                ph.fill(0.0);
                return;
            }
        };
        for h in 0..WTE_BINS {
            let v = if a == b {
                self.taken(a, h)
            } else {
                morph_between(self.taken(a, h), self.taken(b, h), t, self.morph)
            };
            (lv[h], ph[h]) = to_polar(v);
        }
    }

    pub fn frame(&self, f: usize) -> (Vec<f32>, Vec<f32>) {
        let (mut l, mut p) = (vec![0.0; WTE_BINS], vec![0.0; WTE_BINS]);
        self.frame_into(f, &mut l, &mut p);
        (l, p)
    }

    /// Every frame as it plays.
    fn played(&self) -> Vec<(Vec<f32>, Vec<f32>)> {
        (0..self.frames()).map(|f| self.frame(f)).collect()
    }

    fn put(&mut self, f: usize, l: &[f32], p: &[f32]) {
        let r = f * WTE_BINS..(f + 1) * WTE_BINS;
        self.lv[r.clone()].copy_from_slice(l);
        self.ph[r].copy_from_slice(p);
    }

    /// Makes frame `f` a key holding what it plays now.
    pub(super) fn make_key(&mut self, f: usize) {
        if self.key[f] {
            return;
        }
        let (l, p) = self.frame(f);
        self.put(f, &l, &p);
        self.key[f] = true;
    }

    pub(super) fn row_mut(&mut self, f: usize, row: Row) -> &mut [f32] {
        let r = f * WTE_BINS..(f + 1) * WTE_BINS;
        match row {
            Row::Levels => &mut self.lv[r],
            Row::Phases => &mut self.ph[r],
        }
    }

    /// Shows frame `f` (clamped); the selection becomes it, or grows to it in range mode.
    pub fn select(&mut self, f: usize) {
        self.cur = f.min(self.frames() - 1);
        if !self.range_mode {
            self.anchor = self.cur;
        }
        self.sel = (self.anchor.min(self.cur), self.anchor.max(self.cur));
        self.follow = true;
    }

    /// The frame `dir` steps from the current one, wrapping; the selection follows.
    pub fn step(&mut self, dir: i32) {
        let n = self.frames() as i32;
        let range = std::mem::replace(&mut self.range_mode, false);
        self.select((self.cur as i32 + dir).rem_euclid(n) as usize);
        self.range_mode = range;
    }

    /// Sets `bin` of `row` of the current frame (a key from now on).
    pub(super) fn set(&mut self, row: Row, bin: usize, v: f32) {
        let f = self.cur;
        self.make_key(f);
        let v = if row == Row::Levels && v < SNAP { 0.0 } else { v };
        self.row_mut(f, row)[bin.min(WTE_BINS - 1)] = v.clamp(0.0, 1.0);
    }

    /// The frames `order` names (old indices) with these key flags. Frames whose content would change become keys
    /// holding what they played when `keep` is set; at least one key stays.
    fn rebuild(&mut self, order: &[usize], keys: Option<Vec<bool>>, keep: bool) {
        let old = self.played();
        let n = order.len().clamp(1, WTE_MAX_FRAMES);
        let order = if order.is_empty() { &[0][..] } else { &order[..n] };
        let mut key: Vec<bool> = keys.unwrap_or_else(|| order.iter().map(|&o| self.key[o]).collect());
        if !key.iter().any(|&k| k) {
            key.iter_mut().for_each(|k| *k = true);
        }
        let mut lv = vec![0.0; n * WTE_BINS];
        let mut ph = vec![0.0; n * WTE_BINS];
        for (i, &o) in order.iter().enumerate() {
            let r = i * WTE_BINS..(i + 1) * WTE_BINS;
            let src = o * WTE_BINS..(o + 1) * WTE_BINS;
            if key[i] && !self.key[o] {
                lv[r.clone()].copy_from_slice(&old[o].0);
                ph[r].copy_from_slice(&old[o].1);
            } else {
                lv[r.clone()].copy_from_slice(&self.lv[src.clone()]);
                ph[r].copy_from_slice(&self.ph[src]);
            }
        }
        (self.lv, self.ph, self.key) = (lv, ph, key);
        if keep {
            for (i, &o) in order.iter().enumerate() {
                if !self.key[i] && !close(&self.frame(i), &old[o]) {
                    self.put(i, &old[o].0, &old[o].1);
                    self.key[i] = true;
                }
            }
        }
        self.cur = self.cur.min(n - 1);
        self.sel = (self.sel.0.min(n - 1), self.sel.1.min(n - 1));
        self.anchor = self.anchor.min(n - 1);
    }

    /// Frames `lo..=hi` moved to start at `to` (counted in the frames without them).
    fn move_range(&mut self, lo: usize, hi: usize, to: usize) -> bool {
        let n = self.frames();
        let rest: Vec<usize> = (0..n).filter(|f| !(lo..=hi).contains(f)).collect();
        let to = to.min(rest.len());
        let mut order = rest[..to].to_vec();
        order.extend(lo..=hi);
        order.extend(&rest[to..]);
        if order.iter().copied().eq(0..n) {
            return false;
        }
        for f in lo..=hi {
            self.make_key(f);
        }
        self.rebuild(&order, None, false);
        self.sel = (to, to + hi - lo);
        self.anchor = to;
        self.cur = to + self.cur.clamp(lo, hi) - lo;
        true
    }

    /// Moves the selection to before frame `to` of the table as it is (a strip drag); Edit when it moved.
    pub(super) fn move_selection_to(&mut self, to: usize) -> bool {
        let (lo, hi) = self.sel;
        let to = if to > hi { to - (hi - lo + 1) } else { to.min(lo) };
        self.move_range(lo, hi, to)
    }

    /// Spreads the key frames over `n` frames: key k of a table of `m` frames lands on `round(k (n - 1) / (m - 1))`
    /// holding what it played (of keys landing on one frame the later stays); the rest are made from them.
    pub fn set_frames(&mut self, n: usize) -> bool {
        let n = n.clamp(1, WTE_MAX_FRAMES);
        let m = self.frames();
        if n == m {
            return false;
        }
        self.push_undo();
        let old = self.played();
        let mut lv = vec![0.0; n * WTE_BINS];
        let mut ph = vec![0.0; n * WTE_BINS];
        let mut key = vec![false; n];
        for k in (0..m).filter(|&k| self.key[k]) {
            let to = if m < 2 {
                0
            } else {
                ((k * (n - 1)) as f64 / (m - 1) as f64).round() as usize
            };
            key[to] = true;
            lv[to * WTE_BINS..(to + 1) * WTE_BINS].copy_from_slice(&old[k].0);
            ph[to * WTE_BINS..(to + 1) * WTE_BINS].copy_from_slice(&old[k].1);
        }
        (self.lv, self.ph, self.key) = (lv, ph, key);
        self.cur = self.cur.min(n - 1);
        self.select(self.cur);
        true
    }

    fn snapshot(&self) -> WteSnap {
        WteSnap {
            lv: self.lv.clone(),
            ph: self.ph.clone(),
            key: self.key.clone(),
            morph: self.morph,
            cur: self.cur,
            sel: self.sel,
            anchor: self.anchor,
        }
    }

    fn push_snap(&mut self, snap: WteSnap) {
        if self.undo_stack.len() >= WTE_UNDO_CAP {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(snap);
        self.redo_stack.clear();
    }

    pub(super) fn push_undo(&mut self) {
        let snap = self.snapshot();
        self.push_snap(snap);
    }

    fn restore(&mut self, snap: WteSnap) {
        self.lv = snap.lv;
        self.ph = snap.ph;
        self.key = snap.key;
        self.morph = snap.morph;
        let n = self.frames();
        self.cur = snap.cur.min(n - 1);
        self.sel = (snap.sel.0.min(n - 1), snap.sel.1.min(n - 1));
        self.anchor = snap.anchor.min(n - 1);
        self.strip_first = self.strip_first.min((n - 1) as f32);
        self.drawn = None;
        self.follow = true;
    }

    /// True when an undo step is available.
    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    /// True when a redo step is available.
    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    /// Restores the previous wavetable snapshot; returns true if state changed.
    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.undo_stack.pop() else {
            return false;
        };
        let cur = self.snapshot();
        if self.redo_stack.len() >= WTE_UNDO_CAP {
            self.redo_stack.remove(0);
        }
        self.redo_stack.push(cur);
        self.restore(prev);
        true
    }

    /// Re-applies a previously undone wavetable snapshot; returns true if state changed.
    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo_stack.pop() else {
            return false;
        };
        let cur = self.snapshot();
        if self.undo_stack.len() >= WTE_UNDO_CAP {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(cur);
        self.restore(next);
        true
    }

    /// Evaluates a mathematical formula across all frames and samples, pushing an undo snapshot on success.
    pub fn eval_formula(&mut self, expr: &str) -> Result<(), String> {
        let compiled = super::wte_formula::CompiledFormula::compile(expr)?;
        self.push_undo();
        let n = self.frames();
        let mut waves = vec![vec![0.0_f32; WTE_CYCLE]; n];
        let mut peak = 0.0_f32;
        let mut rng_state: u64 = 0x517C_C1B7_2722_0A95;
        let (mut l_cur, mut p_cur) = (vec![0.0; WTE_BINS], vec![0.0; WTE_BINS]);
        let mut existing = vec![0.0_f32; WTE_CYCLE];
        for f in 0..n {
            self.frame_into(f, &mut l_cur, &mut p_cur);
            self.fft.synth(&l_cur, &p_cur, &mut existing);
            let z = if n > 1 { f as f64 / (n - 1) as f64 } else { 0.0 };
            let w = f as f64;
            for i in 0..WTE_CYCLE {
                let q = i as f64 / WTE_CYCLE as f64;
                let x = 2.0 * q - 1.0;
                let vars = super::wte_formula::FormulaVars {
                    x,
                    y: existing[i] as f64,
                    z,
                    w,
                    q,
                };
                let s = compiled.eval_f32(&vars, &mut rng_state);
                waves[f][i] = s;
                peak = peak.max(s.abs());
            }
        }
        let scale = if peak > 1.0 { 1.0 / peak } else { 1.0 };
        let (mut lv, mut ph) = (vec![0.0; WTE_BINS], vec![0.0; WTE_BINS]);
        for (f, wave) in waves.iter_mut().enumerate() {
            if scale != 1.0 {
                for s in wave.iter_mut() {
                    *s *= scale;
                }
            }
            self.fft.analyze(wave, &mut lv, &mut ph);
            for v in &mut lv {
                *v = v.clamp(0.0, 1.0);
            }
            self.put(f, &lv, &ph);
            self.key[f] = true;
        }
        self.drawn = None;
        Ok(())
    }

    /// Exports all frames as a flat mono PCM buffer (`frames() * WTE_CYCLE` samples).
    pub fn export_mono_pcm(&mut self) -> Vec<f32> {
        let mut out = vec![0.0_f32; self.frames() * WTE_CYCLE];
        self.table(&mut out);
        out
    }

    /// The frames a process op works on: every key frame, or the current frame (a key from now on).
    fn targets(&mut self) -> Vec<usize> {
        if self.scope_all {
            (0..self.frames()).filter(|&f| self.key[f]).collect()
        } else {
            self.make_key(self.cur);
            vec![self.cur]
        }
    }

    /// Peak of the cycle frame `f` plays.
    fn peak(&mut self, f: usize) -> f32 {
        let (l, p) = self.frame(f);
        let mut w = std::mem::take(&mut self.wave);
        self.fft.synth(&l, &p, &mut w);
        let peak = w.iter().fold(0.0_f32, |m, v| m.max(v.abs()));
        self.wave = w;
        peak
    }

    /// The cycle of key frame `f` through `edit`, analysed back.
    fn reshape(&mut self, f: usize, edit: impl Fn(&mut [f32])) {
        let r = f * WTE_BINS..(f + 1) * WTE_BINS;
        let mut w = std::mem::take(&mut self.wave);
        self.fft.synth(&self.lv[r.clone()], &self.ph[r.clone()], &mut w);
        edit(&mut w);
        let (mut l, mut p) = (vec![0.0; WTE_BINS], vec![0.0; WTE_BINS]);
        self.fft.analyze(&w, &mut l, &mut p);
        self.wave = w;
        for v in &mut l {
            *v = v.clamp(0.0, 1.0);
        }
        self.put(f, &l, &p);
    }

    /// Edge length of the fades: one X grid cell, or a sixteenth of the cycle.
    fn edge(&self) -> usize {
        WTE_CYCLE / GRID_STEPS[self.grid.0].max(FADE_SHARE)
    }

    /// Runs `op` (see `WTE_OPS`); Edit when the table changed, View when only the editor's view did.
    pub fn run(&mut self, op: WteOp) -> super::Gesture {
        let before = self.snapshot();
        let g = self.run_inner(op);
        if g == super::Gesture::Edit {
            self.push_snap(before);
        }
        g
    }

    fn run_inner(&mut self, op: WteOp) -> super::Gesture {
        use super::Gesture::{Edit, None as Nothing, View};
        use WteOp::*;
        let (lo, hi) = self.sel;
        let n = self.frames();
        let edit = |b: bool| if b { Edit } else { Nothing };
        match op {
            KeyFrame => {
                let f = self.cur;
                if !self.key[f] {
                    self.make_key(f);
                } else if self.keyed() > 1 {
                    self.key[f] = false;
                } else {
                    return Nothing;
                }
                Edit
            }
            Insert => {
                if n >= WTE_MAX_FRAMES {
                    return Nothing;
                }
                let mut order: Vec<usize> = (0..n).collect();
                order.insert(self.cur + 1, self.cur);
                let mut key: Vec<bool> = order.iter().map(|&o| self.key[o]).collect();
                key[self.cur + 1] = false;
                self.rebuild(&order, Some(key), false);
                self.select(self.cur + 1);
                Edit
            }
            Duplicate => {
                let room = WTE_MAX_FRAMES - n;
                let take = (hi - lo + 1).min(room);
                if take == 0 {
                    return Nothing;
                }
                let mut order: Vec<usize> = (0..=hi).collect();
                order.extend(lo..lo + take);
                order.extend(hi + 1..n);
                let mut key: Vec<bool> = order.iter().map(|&o| self.key[o]).collect();
                key[hi + 1..hi + 1 + take].fill(true);
                self.rebuild(&order, Some(key), false);
                self.anchor = hi + 1;
                self.cur = hi + 1;
                self.sel = (hi + 1, hi + take);
                Edit
            }
            Remove => {
                if hi - lo + 1 >= n {
                    return Nothing;
                }
                let order: Vec<usize> = (0..n).filter(|f| !(lo..=hi).contains(f)).collect();
                self.rebuild(&order, None, false);
                self.select(lo.min(self.frames() - 1));
                Edit
            }
            Copy => {
                self.clip = (lo..=hi).map(|f| self.frame(f)).collect();
                Nothing
            }
            Paste => {
                if self.clip.is_empty() {
                    return Nothing;
                }
                let at = self.cur;
                let end = (at + self.clip.len()).min(WTE_MAX_FRAMES);
                if end > n {
                    let mut order: Vec<usize> = (0..n).collect();
                    order.extend(std::iter::repeat(n - 1).take(end - n));
                    let mut key: Vec<bool> = order.iter().map(|&o| self.key[o]).collect();
                    key[n..].fill(false);
                    self.rebuild(&order, Some(key), false);
                }
                let clip = std::mem::take(&mut self.clip);
                for (f, (l, p)) in (at..end).zip(&clip) {
                    self.put(f, l, p);
                    self.key[f] = true;
                }
                self.clip = clip;
                self.anchor = at;
                self.sel = (at, end - 1);
                Edit
            }
            Crop => {
                if lo == 0 && hi == n - 1 {
                    return Nothing;
                }
                let order: Vec<usize> = (lo..=hi).collect();
                self.rebuild(&order, None, true);
                self.cur -= lo.min(self.cur);
                self.select(self.cur.min(hi - lo));
                Edit
            }
            KeepEvery2 | KeepEvery3 | KeepEvery4 => {
                let step = 2 + (op as u8 - KeepEvery2 as u8) as usize;
                if n < 2 {
                    return Nothing;
                }
                let order: Vec<usize> = (0..n).step_by(step).collect();
                self.rebuild(&order, None, true);
                self.select(self.cur / step);
                Edit
            }
            ReverseFrames => {
                if n < 2 {
                    return Nothing;
                }
                let order: Vec<usize> = (0..n).rev().collect();
                self.rebuild(&order, None, false);
                let (cur, a, b) = (n - 1 - self.cur, n - 1 - hi, n - 1 - lo);
                self.cur = cur;
                self.sel = (a, b);
                self.anchor = a;
                Edit
            }
            MoveLeft => edit(lo > 0 && self.move_range(lo, hi, lo - 1)),
            MoveRight => edit(hi + 1 < n && self.move_range(lo, hi, lo + 1)),
            RemoveMorph => {
                if self.keyed() == n {
                    return Nothing;
                }
                let order: Vec<usize> = (0..n).filter(|&f| self.key[f]).collect();
                let at = order.iter().rposition(|&f| f <= self.cur).unwrap_or(0);
                self.rebuild(&order, None, false);
                self.select(at);
                Edit
            }
            MorphCrossfade | MorphSpectral | MorphZeroFund | MorphZeroAll => {
                let m = [
                    WT_MORPH_CROSSFADE,
                    WT_MORPH_SPECTRAL,
                    WT_MORPH_ZERO_FUND,
                    WT_MORPH_ZERO_ALL,
                ][(op as u8 - MorphCrossfade as u8) as usize];
                edit(std::mem::replace(&mut self.morph, m) != m)
            }
            NormalizeEach | NormalizeTogether => {
                let fs = self.targets();
                let peaks: Vec<f32> = fs.iter().map(|&f| self.peak(f)).collect();
                let top = if self.scope_all && op == NormalizeTogether {
                    (0..n).map(|f| self.peak(f)).fold(0.0, f32::max)
                } else {
                    0.0
                };
                for (&f, &p) in fs.iter().zip(&peaks) {
                    let p = if op == NormalizeTogether && self.scope_all {
                        top
                    } else {
                        p
                    };
                    if p > 1e-6 {
                        let g = 1.0 / p;
                        self.row_mut(f, Row::Levels)
                            .iter_mut()
                            .for_each(|v| *v = (*v * g).min(1.0));
                    }
                }
                Edit
            }
            Invert | ReverseCycle => {
                for f in self.targets() {
                    for p in self.row_mut(f, Row::Phases) {
                        *p = if op == Invert { *p + 0.5 } else { 0.5 - *p }.rem_euclid(1.0);
                    }
                }
                Edit
            }
            FadeEdges => {
                let e = self.edge();
                for f in self.targets() {
                    self.reshape(f, |w| {
                        let n = w.len();
                        for i in 0..e {
                            let g = i as f32 / e as f32;
                            w[i] *= g;
                            w[n - 1 - i] *= g;
                        }
                    });
                }
                Edit
            }
            RemoveFundamental => {
                for f in self.targets() {
                    self.row_mut(f, Row::Levels)[0] = 0.0;
                }
                Edit
            }
            LevelsToAll | PhasesToAll | ToAllFrames => {
                let row = match op {
                    LevelsToAll => Row::Levels,
                    PhasesToAll => Row::Phases,
                    _ => self.row,
                };
                self.make_key(self.cur);
                let src = self.row_mut(self.cur, row).to_vec();
                for k in 0..n {
                    if self.key[k] {
                        self.row_mut(k, row).copy_from_slice(&src);
                    }
                }
                Edit
            }
            Blur => {
                if n < 2 {
                    return Nothing;
                }
                let old = self.played();
                let fs: Vec<usize> = if self.scope_all {
                    (0..n).collect()
                } else {
                    vec![self.cur]
                };
                for f in fs {
                    let (a, b) = (f.saturating_sub(1), (f + 1).min(n - 1));
                    let l: Vec<f32> = (0..WTE_BINS)
                        .map(|h| (old[a].0[h] + 2.0 * old[f].0[h] + old[b].0[h]) / 4.0)
                        .collect();
                    self.put(f, &l, &old[f].1);
                    self.key[f] = true;
                }
                Edit
            }
            RemoveDC => {
                for f in self.targets() {
                    self.reshape(f, |w| {
                        let mean = w.iter().sum::<f32>() / w.len().max(1) as f32;
                        for s in w.iter_mut() {
                            *s -= mean;
                        }
                    });
                }
                self.drawn = None;
                Edit
            }
            PhaseAlign => {
                for f in self.targets() {
                    let r = f * WTE_BINS..(f + 1) * WTE_BINS;
                    let p0 = self.ph[r.start];
                    for (bin, p) in self.ph[r].iter_mut().enumerate() {
                        *p = (*p - (bin + 1) as f32 * p0).rem_euclid(1.0);
                    }
                }
                self.drawn = None;
                Edit
            }
            XFadeEdges => {
                let e = self.edge().min(WTE_CYCLE / 4).max(1);
                for f in self.targets() {
                    self.reshape(f, |w| {
                        let len = w.len();
                        let orig = w.to_vec();
                        for i in 0..e {
                            let alpha = 0.5 * (1.0 - i as f32 / e as f32);
                            let a = orig[i];
                            let b = orig[len - 1 - i];
                            w[i] = a * (1.0 - alpha) + b * alpha;
                            w[len - 1 - i] = b * (1.0 - alpha) + a * alpha;
                        }
                    });
                }
                self.drawn = None;
                Edit
            }
            SortByBrightness | SortByRms | SortByPeak | SortByFundamental | SortReverse => {
                if n < 2 {
                    return Nothing;
                }
                let old_cur = self.cur;
                let mut order: Vec<usize> = (0..n).collect();
                if op == SortReverse {
                    order.reverse();
                } else {
                    let old = self.played();
                    let keys: Vec<f32> = match op {
                        SortByBrightness => old
                            .iter()
                            .map(|(l, _)| {
                                let sum: f32 = l.iter().copied().sum();
                                if sum <= 1e-9 {
                                    0.0
                                } else {
                                    let weighted: f32 = l.iter().enumerate().map(|(h, &v)| (h + 1) as f32 * v).sum();
                                    weighted / sum
                                }
                            })
                            .collect(),
                        SortByRms => old
                            .iter()
                            .map(|(l, _)| (0.5 * l.iter().map(|&v| v * v).sum::<f32>()).sqrt())
                            .collect(),
                        SortByPeak => (0..n).map(|f| self.peak(f)).collect(),
                        SortByFundamental => old.iter().map(|(l, _)| l[0]).collect(),
                        _ => unreachable!(),
                    };
                    order.sort_by(|&a, &b| keys[a].total_cmp(&keys[b]));
                }
                if order.iter().copied().eq(0..n) {
                    return Nothing;
                }
                self.rebuild(&order, None, true);
                let new_cur = order.iter().position(|&o| o == old_cur).unwrap_or(0);
                self.select(new_cur);
                self.drawn = None;
                Edit
            }
            ScopeAll => toggle(&mut self.scope_all),
            RangeSelect => toggle(&mut self.range_mode),
            SnapQuarters => toggle(&mut self.snap),
            DbScale => toggle(&mut self.db),
            MaskAll | MaskOdd | MaskEven => {
                self.mask = [Mask::All, Mask::Odd, Mask::Even][(op as u8 - MaskAll as u8) as usize];
                View
            }
            ZoomIn | ZoomOut => {
                let mid = self.first + self.count / 2;
                self.count = if op == ZoomIn {
                    (self.count / 2).max(ZOOM_MIN)
                } else {
                    (self.count * 2).min(WTE_BINS)
                };
                self.scroll_to(mid as f32 - self.count as f32 / 2.0);
                View
            }
            GridXDown | GridXUp | GridYDown | GridYUp => {
                let up = op == GridXUp || op == GridYUp;
                let g = if op == GridXDown || op == GridXUp {
                    &mut self.grid.0
                } else {
                    &mut self.grid.1
                };
                *g = if up {
                    (*g + 1).min(GRID_STEPS.len() - 1)
                } else {
                    g.saturating_sub(1)
                };
                View
            }
            _ if (BrushFlat as u8..=BrushMirror as u8).contains(&(op as u8)) => {
                self.brush = BRUSHES[(op as u8 - BrushFlat as u8) as usize];
                View
            }
            _ => self.spectral(op),
        }
    }

    /// First harmonic bin shown, clamped so the zoom stays inside the harmonics.
    pub fn scroll_to(&mut self, first: f32) {
        self.first = (first.round().max(0.0) as usize).min(WTE_BINS - self.count);
    }

    /// The harmonic menu and fill buttons, on the current frame's row last drawn on.
    fn spectral(&mut self, op: WteOp) -> super::Gesture {
        use WteOp::*;
        let (f, row, c) = (self.cur, self.row, self.cursor);
        self.make_key(f);
        let mut rng = self.rng;
        if op as u8 >= FillSaw as u8 {
            let shape = HarmonicShape::from_u32((op as u8 - FillSaw as u8) as u32).unwrap_or(HarmonicShape::Saw);
            harmonic_fill(shape, rng.next_u32(), self.row_mut(f, Row::Levels));
            self.rng = rng;
            return super::Gesture::Edit;
        }
        let v = self.row_mut(f, row);
        let n = v.len();
        match op {
            ClearAll => v.fill(0.0),
            ClearAbove => v[(c + 1).min(n)..].fill(0.0),
            ClearBelow => v[..c].fill(0.0),
            Saw => {
                for (h, o) in v.iter_mut().enumerate() {
                    *o = match row {
                        Row::Levels => 1.0 / (h + 1) as f32,
                        Row::Phases => 0.5 * (h % 2) as f32,
                    };
                }
            }
            RandomLow => v[..=c].iter_mut().for_each(|o| *o = rng.next_f32()),
            RandomLowHalf => v[..=c].iter_mut().for_each(|o| *o = 0.5 * (rng.next_u32() % 3) as f32),
            RandomAll => v.iter_mut().for_each(|o| *o = rng.next_f32()),
            RandomGaps => v.iter_mut().filter(|_| rng.next_u32() % 2 == 0).for_each(|o| *o = 0.0),
            Fade => {
                for (h, o) in v.iter_mut().enumerate() {
                    *o *= 1.0 - h as f32 / n as f32;
                }
            }
            OctaveUp => {
                let src = v.to_vec();
                v.fill(0.0);
                for (h, &s) in src.iter().enumerate().take(n / 2) {
                    v[2 * h + 1] = s;
                }
            }
            OctaveDown => {
                let src = v.to_vec();
                v.fill(0.0);
                for h in 0..n / 2 {
                    v[h] = src[2 * h + 1];
                }
            }
            RepeatToCursor => {
                for h in c + 1..n {
                    v[h] = v[h % (c + 1)];
                }
            }
            _ => {}
        }
        self.rng = rng;
        super::Gesture::Edit
    }

    /// Whether `op` shows as on: a toggle that is on, the morph, mask and brush in use.
    pub fn is_on(&self, op: WteOp) -> bool {
        use WteOp::*;
        let pick = |base: WteOp, i: usize| op as u8 == base as u8 + i as u8;
        match op {
            ScopeAll => self.scope_all,
            RangeSelect => self.range_mode,
            SnapQuarters => self.snap,
            DbScale => self.db,
            MaskAll | MaskOdd | MaskEven => pick(MaskAll, self.mask as usize),
            MorphCrossfade | MorphSpectral | MorphZeroFund | MorphZeroAll => {
                pick(MorphCrossfade, (self.morph - WT_MORPH_CROSSFADE) as usize)
            }
            _ if (BrushFlat as u8..=BrushMirror as u8).contains(&(op as u8)) => pick(BrushFlat, self.brush as usize),
            _ => false,
        }
    }

    /// Text `kind` of `WTE_TEXTS`: the frame readout, the harmonic readout, the grid sizes.
    pub fn text(&self, kind: usize) -> String {
        let grid = |g: usize| match GRID_STEPS[g] {
            0 => "FREE".to_string(),
            s => s.to_string(),
        };
        match kind {
            0 => {
                let (lo, hi) = self.sel;
                let range = if hi > lo {
                    format!(" · SEL {}-{}", lo + 1, hi + 1)
                } else {
                    String::new()
                };
                format!(
                    "FRAME {}/{} · {}{}",
                    self.cur + 1,
                    self.frames(),
                    WTE_FRAME_KINDS[self.is_key(self.cur) as usize],
                    range
                )
            }
            1 => format!(
                "H {} · SHOWN {}-{} · {}",
                self.cursor + 1,
                self.first + 1,
                self.first + self.count,
                if self.db { "DB" } else { "LIN" }
            ),
            2 => format!("X {}", grid(self.grid.0)),
            3 => format!("Y {}", grid(self.grid.1)),
            _ => String::new(),
        }
    }

    /// The table the frames make: `frames()` x `WTE_CYCLE` samples.
    pub fn table(&mut self, out: &mut [f32]) -> usize {
        let n = self.frames();
        let (mut l, mut p) = (vec![0.0; WTE_BINS], vec![0.0; WTE_BINS]);
        for (f, chunk) in out.chunks_mut(WTE_CYCLE).enumerate().take(n) {
            if chunk.len() < WTE_CYCLE {
                return f;
            }
            self.frame_into(f, &mut l, &mut p);
            self.fft.synth(&l, &p, chunk);
        }
        n.min(out.len() / WTE_CYCLE)
    }

    /// Every frame of `pcm` (`frames` x `cycle` samples, `cycle` a power of two up to `WTE_CYCLE`) a key, or with a
    /// morph (`WT_MORPH_*` other than none) of a table filled from `real` frames, those frames keys at their slots
    /// and the rest made by that morph. False (nothing changed) when `pcm` holds no whole frame.
    pub fn import(&mut self, pcm: &[f32], frames: usize, cycle: usize, morph: u32, real: usize) -> bool {
        let frames = frames.min(WTE_MAX_FRAMES);
        if !cycle.is_power_of_two() || !(4..=WTE_CYCLE).contains(&cycle) || frames == 0 || pcm.len() < frames * cycle {
            return false;
        }
        let mut e = Self::blank(frames);
        let peak = pcm[..frames * cycle].iter().fold(0.0_f32, |m, v| m.max(v.abs()));
        let g = if peak > 1e-9 { 1.0 / peak } else { 0.0 };
        let (mut re, mut im) = (vec![0.0; cycle], vec![0.0; cycle]);
        let (mut l, mut p) = (vec![0.0; WTE_BINS], vec![0.0; WTE_BINS]);
        let top = cycle / 2;
        for f in 0..frames {
            for (o, &v) in re.iter_mut().zip(&pcm[f * cycle..(f + 1) * cycle]) {
                *o = if v.is_finite() { v * g } else { 0.0 };
            }
            im.fill(0.0);
            fft_in_place(&mut re, &mut im, false);
            l.fill(0.0);
            p.fill(0.0);
            let s = 2.0 / cycle as f32;
            for h in 1..top {
                l[h - 1] = (re[h].hypot(im[h]) * s).min(1.0);
                p[h - 1] = ((im[h].atan2(re[h]) + FRAC_PI_2) / TAU).rem_euclid(1.0);
            }
            if cycle == WTE_CYCLE {
                let v = re[top] / cycle as f32;
                l[top - 1] = v.abs().min(1.0);
                p[top - 1] = if v >= 0.0 { 0.25 } else { 0.75 };
            }
            e.put(f, &l, &p);
        }
        let morphed = (WT_MORPH_CROSSFADE..=WT_MORPH_ZERO_ALL).contains(&morph) && real >= 2 && real < frames;
        if morphed {
            e.key.fill(false);
            for k in 0..real {
                e.key[crate::wavetable::morph_slot(k, real).min(frames - 1)] = true;
            }
            e.morph = morph;
        } else {
            e.key.fill(true);
        }
        self.push_undo();
        self.lv = e.lv;
        self.ph = e.ph;
        self.key = e.key;
        self.morph = e.morph;
        self.strip_first = 0.0;
        self.select(0);
        true
    }

    /// Everything the table holds, for `load`: version, frames, morph, key count, then per key frame its index,
    /// the harmonics it holds up to its last non-zero one, their levels and their phases.
    pub fn save(&self) -> Vec<f32> {
        let mut v = vec![
            SAVE_VERSION,
            self.frames() as f32,
            self.morph as f32,
            self.keyed() as f32,
        ];
        for f in (0..self.frames()).filter(|&f| self.key[f]) {
            let r = f * WTE_BINS..(f + 1) * WTE_BINS;
            let (l, p) = (&self.lv[r.clone()], &self.ph[r]);
            let used = (0..WTE_BINS)
                .rev()
                .find(|&h| l[h] != 0.0 || p[h] != 0.0)
                .map_or(0, |h| h + 1);
            v.push(f as f32);
            v.push(used as f32);
            v.extend(&l[..used]);
            v.extend(&p[..used]);
        }
        v
    }

    /// What `save` wrote, or a save of the 16 x 64 harmonic editor; false (nothing changed) for anything else.
    pub fn load(&mut self, v: &[f32]) -> bool {
        if v.len() == HARM_SAVE_LEN && v.first() == Some(&1.0) {
            let mut h = HarmEdit::default();
            if !h.load(v) {
                return false;
            }
            return self.take(Self::from_harm(&h));
        }
        match Self::read(v) {
            Some(e) => self.take(e),
            None => false,
        }
    }

    fn read(v: &[f32]) -> Option<Self> {
        if v.len() < SAVE_HEAD || v[0] != SAVE_VERSION || v.iter().any(|x| !x.is_finite()) {
            return None;
        }
        let int = |x: f32, max: usize| (x >= 0.0 && x.fract() == 0.0 && x <= max as f32).then_some(x as usize);
        let frames = int(v[1], WTE_MAX_FRAMES).filter(|&n| n > 0)?;
        let morph = int(v[2], WT_MORPH_ZERO_ALL as usize).filter(|&m| m >= WT_MORPH_CROSSFADE as usize)? as u32;
        let keys = int(v[3], frames).filter(|&k| k > 0)?;
        let mut e = Self::blank(frames);
        e.key[0] = false;
        e.morph = morph;
        let mut at = SAVE_HEAD;
        for _ in 0..keys {
            let f = int(*v.get(at)?, frames - 1)?;
            let used = int(*v.get(at + 1)?, WTE_BINS)?;
            let l = v.get(at + 2..at + 2 + used)?;
            let p = v.get(at + 2 + used..at + 2 + 2 * used)?;
            if e.key[f] {
                return None;
            }
            e.key[f] = true;
            let r = f * WTE_BINS;
            for (o, x) in e.lv[r..r + used].iter_mut().zip(l) {
                *o = x.clamp(0.0, 1.0);
            }
            for (o, x) in e.ph[r..r + used].iter_mut().zip(p) {
                *o = x.rem_euclid(1.0);
            }
            at += 2 + 2 * used;
        }
        (at == v.len()).then_some(e)
    }

    fn take(&mut self, e: Self) -> bool {
        self.lv = e.lv;
        self.ph = e.ph;
        self.key = e.key;
        self.morph = e.morph;
        let n = self.frames();
        self.cur = self.cur.min(n - 1);
        self.anchor = self.anchor.min(n - 1);
        self.sel = (self.sel.0.min(n - 1), self.sel.1.min(n - 1));
        self.strip_first = self.strip_first.min((n - 1) as f32);
        true
    }

    /// The save as text (base64 of its little-endian floats), the form a patch carries.
    pub fn save_text(&self) -> String {
        doc_text(&self.save())
    }

    pub fn load_text(&mut self, text: &str) -> bool {
        doc_floats(text).is_some_and(|v| self.load(&v))
    }
}

/// Floats as base64 of their little-endian bytes.
pub fn doc_text(v: &[f32]) -> String {
    let bytes: Vec<u8> = v.iter().flat_map(|x| x.to_le_bytes()).collect();
    let mut s = String::with_capacity(bytes.len() * 4 / 3 + 4);
    crate::asset_ref::base64_into(&bytes, &mut s);
    s
}

pub fn doc_floats(text: &str) -> Option<Vec<f32>> {
    let b = crate::asset_ref::base64_decode(text.trim())?;
    (b.len() % 4 == 0).then(|| {
        b.chunks_exact(4)
            .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect()
    })
}

/// The key flags of a saved table, frame by frame; `None` when it is not one.
pub fn doc_keys(v: &[f32]) -> Option<Vec<bool>> {
    if v.len() == HARM_SAVE_LEN && v.first() == Some(&1.0) {
        return Some(v[3..3 + HARM_FRAMES].iter().map(|&k| k >= 0.5).collect());
    }
    let e = WtEdit::read(v)?;
    Some(e.key)
}

fn toggle(b: &mut bool) -> super::Gesture {
    *b = !*b;
    super::Gesture::View
}

fn close(a: &(Vec<f32>, Vec<f32>), b: &(Vec<f32>, Vec<f32>)) -> bool {
    const TOL: f32 = 1e-5;
    a.0.iter().zip(&b.0).all(|(x, y)| (x - y).abs() <= TOL)
        && a.0
            .iter()
            .zip(&a.1)
            .zip(&b.1)
            .all(|((l, x), y)| *l <= TOL || ((x - y + 0.5).rem_euclid(1.0) - 0.5).abs() <= TOL)
}

//! Harmonic editor of the user wavetable: `HARM_FRAMES` frames of `HARM_BINS` harmonic levels (0..1) and phases
//! (0..1 of a turn). Key frames hold what was drawn; the frames between two keys are made from them (levels
//! linearly, phases the shorter way round) and are shown grey until edited, which makes them keys. Menu operations
//! work on the current frame's row last drawn on (levels or phases), or carry it to every key frame. The canvas
//! is a frame strip over the level bars over the phase bars, as display items; the table is built by inverse FFT.

use super::wt::frame_harmonics;
use super::{Gesture, Out, Pointer, Shape, Style};
use crate::math::{fft_in_place, Rng};
use crate::ui_law::{harmonic_fill, HarmonicShape};
use crate::wavetable::{WT_FRAMES, WT_SIZE};
use crate::BassSynthEngine;

pub const HARM_FRAMES: usize = WT_FRAMES;
pub const HARM_BINS: usize = 64;
/// Floats of `HarmEdit::save`: version, frames, bins, key flags, levels, phases.
pub const HARM_SAVE_LEN: usize = 3 + HARM_FRAMES + 2 * HARM_FRAMES * HARM_BINS;
const SAVE_VERSION: f32 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum HarmOp {
    ClearAll = 0,
    ClearAbove = 1,
    ClearBelow = 2,
    Saw = 3,
    RandomLow = 4,
    RandomLowHalf = 5,
    RandomAll = 6,
    RandomGaps = 7,
    Fade = 8,
    OctaveUp = 9,
    OctaveDown = 10,
    RepeatToCursor = 11,
    ToAllFrames = 12,
    KeyFrame = 13,
    FillSaw = 14,
    FillSquare = 15,
    FillSine = 16,
    FillOrgan = 17,
    FillFormant = 18,
    FillRandom = 19,
}
pub const HARM_OPS: [&str; 20] = [
    "Clear All",
    "Clear Above Cursor",
    "Clear Below Cursor",
    "Saw",
    "Randomize Up To Cursor",
    "Randomize Up To Cursor (Halves)",
    "Randomize All",
    "Random Gaps",
    "Progressive Fade",
    "Octave Up",
    "Octave Down",
    "Repeat Up To Cursor",
    "This Row To All Frames",
    "Key Frame On / Off",
    "SAW",
    "SQUARE",
    "SINE",
    "ORGAN",
    "FORMANT",
    "RANDOM",
];
/// What a frame is, by `is_key`: made from its neighbours, or a key frame.
pub const HARM_FRAME_KINDS: [&str; 2] = ["MORPH", "KEY"];
/// The ops of the menu, in its order; the rest are the fill buttons.
pub const HARM_MENU: usize = HarmOp::KeyFrame as usize + 1;

impl HarmOp {
    pub fn from_u32(v: u32) -> Option<Self> {
        use HarmOp::*;
        [
            ClearAll,
            ClearAbove,
            ClearBelow,
            Saw,
            RandomLow,
            RandomLowHalf,
            RandomAll,
            RandomGaps,
            Fade,
            OctaveUp,
            OctaveDown,
            RepeatToCursor,
            ToAllFrames,
            KeyFrame,
            FillSaw,
            FillSquare,
            FillSine,
            FillOrgan,
            FillFormant,
            FillRandom,
        ]
        .get(v as usize)
        .copied()
    }
}

/// The two rows of a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    Levels,
    Phases,
}

/// Layout in px: margin, frame strip height, gap between the parts, the levels' share of the bars' height.
const PAD: f32 = 4.0;
const STRIP_H: f32 = 14.0;
const GAP: f32 = 6.0;
const LEVELS_SHARE: f32 = 0.66;
/// Levels drawn below this read as silence.
const SNAP: f32 = 0.02;
/// Px between bars and between strip cells.
const BAR_GAP: f32 = 1.0;

/// Where the parts of a `w` x `h` editor sit.
struct Layout {
    left: f32,
    bw: f32,
    cell: f32,
    levels: (f32, f32),
    phases: (f32, f32),
}

impl Layout {
    fn new(w: f32, h: f32) -> Self {
        let left = PAD;
        let top = PAD + STRIP_H + GAP;
        let bars = (h - top - PAD - GAP).max(2.0);
        let split = top + LEVELS_SHARE * bars;
        Self {
            left,
            bw: (w - 2.0 * PAD).max(1.0) / HARM_BINS as f32,
            cell: (w - 2.0 * PAD).max(1.0) / HARM_FRAMES as f32,
            levels: (top, split),
            phases: (split + GAP, h - PAD),
        }
    }

    fn bin(&self, x: f32) -> usize {
        (((x - self.left) / self.bw).max(0.0) as usize).min(HARM_BINS - 1)
    }

    /// The row under `y` and the value its height gives there.
    fn row_at(&self, y: f32) -> Option<(Row, f32)> {
        let val = |(top, bottom): (f32, f32)| ((bottom - y) / (bottom - top).max(1.0)).clamp(0.0, 1.0);
        if y < self.levels.0 - 0.5 * GAP {
            None
        } else if y < self.levels.1 + 0.5 * GAP {
            Some((Row::Levels, val(self.levels)))
        } else {
            Some((Row::Phases, val(self.phases)))
        }
    }
}

#[derive(Clone, Debug)]
pub struct HarmEdit {
    levels: Vec<f32>,
    phases: Vec<f32>,
    key: [bool; HARM_FRAMES],
    /// The frame shown and edited.
    pub cur: usize,
    /// The bin the cursor ops start from, and the row last drawn on.
    pub cursor: usize,
    pub row: Row,
    /// The row a press draws on and the bin and value it last set.
    drag: Option<(Row, usize, f32)>,
    rng: Rng,
}

impl Default for HarmEdit {
    /// A saw on frame 1 turning into a square on the last frame.
    fn default() -> Self {
        let mut a = [0.0; HARM_BINS];
        let mut b = [0.0; HARM_BINS];
        harmonic_fill(HarmonicShape::Saw, 1, &mut a);
        harmonic_fill(HarmonicShape::Square, 1, &mut b);
        Self::from_pair(&a, &b)
    }
}

fn shortest(a: f32, b: f32, t: f32) -> f32 {
    let d = (b - a + 0.5).rem_euclid(1.0) - 0.5;
    (a + d * t).rem_euclid(1.0)
}

impl HarmEdit {
    fn blank() -> Self {
        Self {
            levels: vec![0.0; HARM_FRAMES * HARM_BINS],
            phases: vec![0.0; HARM_FRAMES * HARM_BINS],
            key: [false; HARM_FRAMES],
            cur: 0,
            cursor: 0,
            row: Row::Levels,
            drag: None,
            rng: Rng::new(1),
        }
    }

    /// Levels `a` on the first frame and `b` on the last (anything not a number silent), every phase 0: the
    /// two-frame table of earlier versions.
    pub fn from_pair(a: &[f32], b: &[f32]) -> Self {
        let mut d = Self::blank();
        for (f, src) in [(0, a), (HARM_FRAMES - 1, b)] {
            for (o, v) in d.levels[f * HARM_BINS..(f + 1) * HARM_BINS].iter_mut().zip(src) {
                *o = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
            }
            d.key[f] = true;
        }
        d
    }

    pub fn reseed(&mut self, seed: u32) {
        self.rng = Rng::new(seed);
    }

    pub fn is_key(&self, f: usize) -> bool {
        self.key.get(f).copied().unwrap_or(false)
    }

    /// The levels and phases frame `f` plays: its own on a key frame, else made from the keys around it.
    pub fn frame(&self, f: usize) -> (Vec<f32>, Vec<f32>) {
        let f = f.min(HARM_FRAMES - 1);
        let at = |k: usize| {
            let r = k * HARM_BINS..(k + 1) * HARM_BINS;
            (self.levels[r.clone()].to_vec(), self.phases[r].to_vec())
        };
        if self.key[f] {
            return at(f);
        }
        let before = (0..f).rev().find(|&k| self.key[k]);
        let after = (f + 1..HARM_FRAMES).find(|&k| self.key[k]);
        match (before, after) {
            (Some(a), Some(b)) => {
                let t = (f - a) as f32 / (b - a) as f32;
                let ((la, pa), (lb, pb)) = (at(a), at(b));
                let l = la.iter().zip(&lb).map(|(x, y)| x + (y - x) * t).collect();
                let p = pa.iter().zip(&pb).map(|(&x, &y)| shortest(x, y, t)).collect();
                (l, p)
            }
            (Some(k), None) | (None, Some(k)) => at(k),
            (None, None) => (vec![0.0; HARM_BINS], vec![0.0; HARM_BINS]),
        }
    }

    /// Makes frame `f` a key holding what it plays now.
    fn make_key(&mut self, f: usize) {
        if self.key[f] {
            return;
        }
        let (l, p) = self.frame(f);
        self.levels[f * HARM_BINS..(f + 1) * HARM_BINS].copy_from_slice(&l);
        self.phases[f * HARM_BINS..(f + 1) * HARM_BINS].copy_from_slice(&p);
        self.key[f] = true;
    }

    fn row_mut(&mut self, f: usize, row: Row) -> &mut [f32] {
        let r = f * HARM_BINS..(f + 1) * HARM_BINS;
        match row {
            Row::Levels => &mut self.levels[r],
            Row::Phases => &mut self.phases[r],
        }
    }

    /// Shows frame `f` (clamped).
    pub fn select(&mut self, f: usize) {
        self.cur = f.min(HARM_FRAMES - 1);
    }

    /// The frame `dir` steps from the current one, wrapping.
    pub fn step(&mut self, dir: i32) {
        self.cur = (self.cur as i32 + dir).rem_euclid(HARM_FRAMES as i32) as usize;
    }

    /// Sets `bin` of `row` of the current frame (a key from now on).
    fn set(&mut self, row: Row, bin: usize, v: f32) {
        let f = self.cur;
        self.make_key(f);
        let v = if row == Row::Levels && v < SNAP { 0.0 } else { v };
        self.row_mut(f, row)[bin] = v.clamp(0.0, 1.0);
    }

    /// A pointer event at `xy` on a `size` px editor: a press on the strip picks a frame, on the bars draws them
    /// (a drag fills the bins it crosses). Edit when the table changed, View when only the view did.
    pub fn pointer(&mut self, phase: Pointer, xy: (f32, f32), size: (f32, f32)) -> Gesture {
        let lay = Layout::new(size.0, size.1);
        match phase {
            Pointer::Down => match lay.row_at(xy.1) {
                None => {
                    self.drag = None;
                    self.select(((xy.0 - lay.left).max(0.0) / lay.cell) as usize);
                    Gesture::View
                }
                Some((row, v)) => {
                    let bin = lay.bin(xy.0);
                    self.set(row, bin, v);
                    (self.row, self.cursor) = (row, bin);
                    self.drag = Some((row, bin, v));
                    Gesture::Edit
                }
            },
            Pointer::Move => {
                let Some((row, b0, v0)) = self.drag else {
                    return Gesture::None;
                };
                let bars = if row == Row::Levels { lay.levels } else { lay.phases };
                let v = ((bars.1 - xy.1) / (bars.1 - bars.0).max(1.0)).clamp(0.0, 1.0);
                let bin = lay.bin(xy.0);
                let span = bin as f32 - b0 as f32;
                for b in b0.min(bin)..=b0.max(bin) {
                    let t = if span == 0.0 {
                        1.0
                    } else {
                        (b as f32 - b0 as f32) / span
                    };
                    self.set(row, b, v0 + (v - v0) * t);
                }
                self.cursor = bin;
                self.drag = Some((row, bin, v));
                Gesture::Edit
            }
            Pointer::Up | Pointer::Reset => {
                self.drag = None;
                Gesture::None
            }
        }
    }

    /// Runs `op` (see `HARM_OPS`); Edit when the table changed.
    pub fn run(&mut self, op: HarmOp) -> Gesture {
        use HarmOp::*;
        let (f, row, c) = (self.cur, self.row, self.cursor);
        if op == KeyFrame {
            if !self.key[f] {
                self.make_key(f);
            } else if self.key.iter().filter(|&&k| k).count() > 1 {
                self.key[f] = false;
            } else {
                return Gesture::None;
            }
            return Gesture::Edit;
        }
        if op == ToAllFrames {
            self.make_key(f);
            let src = self.row_mut(f, row).to_vec();
            for k in 0..HARM_FRAMES {
                if self.key[k] {
                    self.row_mut(k, row).copy_from_slice(&src);
                }
            }
            return Gesture::Edit;
        }
        self.make_key(f);
        let mut rng = self.rng;
        if op as u8 >= FillSaw as u8 {
            let shape = HarmonicShape::from_u32((op as u8 - FillSaw as u8) as u32).unwrap_or(HarmonicShape::Saw);
            harmonic_fill(shape, rng.next_u32(), self.row_mut(f, Row::Levels));
            self.rng = rng;
            return Gesture::Edit;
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
        Gesture::Edit
    }

    /// The editor for a `w` x `h` canvas into `out` (`ITEM_FLOATS` per item); returns the item count. The current
    /// frame's bars are grey while it is made from its neighbours.
    pub fn view(&self, w: f32, h: f32, out: &mut [f32]) -> usize {
        let lay = Layout::new(w, h);
        let mut o = Out { buf: out, n: 0 };
        for f in 0..HARM_FRAMES {
            let x = lay.left + f as f32 * lay.cell;
            let style = match (f == self.cur, self.key[f]) {
                (true, _) => Style::WtCurrent,
                (false, true) => Style::WtFrame,
                (false, false) => Style::WtMorph,
            };
            o.put(Shape::Rect, [x, PAD, x + lay.cell - BAR_GAP, PAD + STRIP_H], style, 1.0);
        }
        let (levels, phases) = self.frame(self.cur);
        let own = self.key[self.cur];
        for (row, vals, (top, bottom)) in [(Row::Levels, &levels, lay.levels), (Row::Phases, &phases, lay.phases)] {
            o.put(Shape::Line, [lay.left, bottom, w - PAD, bottom], Style::WtGrid, 1.0);
            let style = match (own, row) {
                (false, _) => Style::WtMorph,
                (true, Row::Levels) => Style::HarmLevel,
                (true, Row::Phases) => Style::HarmPhase,
            };
            for (b, &v) in vals.iter().enumerate().filter(|(_, v)| **v > 0.0) {
                let x = lay.left + b as f32 * lay.bw;
                let y = bottom - v * (bottom - top);
                o.put(Shape::Rect, [x, y, x + (lay.bw - BAR_GAP).max(1.0), bottom], style, 1.0);
            }
        }
        let cx = lay.left + (self.cursor as f32 + 0.5) * lay.bw;
        o.put(
            Shape::Line,
            [cx, lay.levels.0, cx, lay.phases.1],
            Style::HarmCursor,
            1.0,
        );
        o.n
    }

    /// The table the frames make: `HARM_FRAMES` x `WT_SIZE` samples, harmonic h at level l and phase p adding
    /// `l * sin(2 pi (h t + p))`.
    pub fn table(&self, out: &mut [f32]) {
        let (mut re, mut im) = (vec![0.0_f32; WT_SIZE], vec![0.0_f32; WT_SIZE]);
        let half = 0.5 * WT_SIZE as f32;
        for (f, chunk) in out.chunks_mut(WT_SIZE).enumerate().take(HARM_FRAMES) {
            let (l, p) = self.frame(f);
            re.fill(0.0);
            im.fill(0.0);
            for h in 1..=HARM_BINS.min(WT_SIZE / 2 - 1) {
                let a = core::f32::consts::TAU * p[h - 1] - core::f32::consts::FRAC_PI_2;
                let m = half * l[h - 1];
                (re[h], im[h]) = (m * a.cos(), m * a.sin());
                (re[WT_SIZE - h], im[WT_SIZE - h]) = (re[h], -im[h]);
            }
            fft_in_place(&mut re, &mut im, true);
            chunk.copy_from_slice(&re[..chunk.len()]);
        }
    }

    /// Everything the editor holds, for `load`.
    pub fn save(&self) -> Vec<f32> {
        let mut v = vec![SAVE_VERSION, HARM_FRAMES as f32, HARM_BINS as f32];
        v.extend(self.key.iter().map(|&k| k as u8 as f32));
        v.extend(&self.levels);
        v.extend(&self.phases);
        v
    }

    /// What `save` wrote; false (and nothing changed) for anything else.
    pub fn load(&mut self, v: &[f32]) -> bool {
        let head = [SAVE_VERSION, HARM_FRAMES as f32, HARM_BINS as f32];
        if v.len() != HARM_SAVE_LEN || v[..3] != head || v.iter().any(|x| !x.is_finite()) {
            return false;
        }
        let keys = &v[3..3 + HARM_FRAMES];
        if keys.iter().all(|&k| k < 0.5) {
            return false;
        }
        let n = HARM_FRAMES * HARM_BINS;
        let at = 3 + HARM_FRAMES;
        for (k, &x) in self.key.iter_mut().zip(keys) {
            *k = x >= 0.5;
        }
        for (o, x) in self.levels.iter_mut().zip(&v[at..at + n]) {
            *o = x.clamp(0.0, 1.0);
        }
        for (o, x) in self.phases.iter_mut().zip(&v[at + n..at + 2 * n]) {
            *o = x.rem_euclid(1.0);
        }
        self.cur = self.cur.min(HARM_FRAMES - 1);
        true
    }

    /// Every frame a key from `HARM_FRAMES` x (`HARM_BINS` amplitudes, then `HARM_BINS` phases), the loudest
    /// harmonic of them all at level 1; false for another length.
    pub fn import(&mut self, v: &[f32]) -> bool {
        if v.len() != HARM_FRAMES * 2 * HARM_BINS || v.iter().any(|x| !x.is_finite()) {
            return false;
        }
        let peak = v
            .chunks(2 * HARM_BINS)
            .flat_map(|c| c[..HARM_BINS].iter())
            .fold(0.0_f32, |m, &x| m.max(x));
        let g = if peak > 1e-9 { 1.0 / peak } else { 0.0 };
        for (f, c) in v.chunks(2 * HARM_BINS).enumerate() {
            let r = f * HARM_BINS..(f + 1) * HARM_BINS;
            for (o, &x) in self.levels[r.clone()].iter_mut().zip(&c[..HARM_BINS]) {
                *o = (x * g).clamp(0.0, 1.0);
            }
            for (o, &x) in self.phases[r].iter_mut().zip(&c[HARM_BINS..]) {
                *o = x.rem_euclid(1.0);
            }
        }
        self.key = [true; HARM_FRAMES];
        true
    }
}

/// What `HarmEdit::import` reads from bank `bank` as it plays: `HARM_FRAMES` frames spread evenly over its own,
/// each `HARM_BINS` amplitudes then `HARM_BINS` phases, into `out`.
pub fn table_harmonics(e: &BassSynthEngine, bank: usize, out: &mut [f32]) {
    let frames = e.wavetable_frames(bank).max(1);
    for (k, c) in out.chunks_mut(2 * HARM_BINS).enumerate().take(HARM_FRAMES) {
        let f = ((k * (frames - 1)) as f32 / (HARM_FRAMES - 1) as f32).round() as usize;
        let (amps, phases) = c.split_at_mut(HARM_BINS.min(c.len()));
        frame_harmonics(e, bank, f, amps, phases);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::osc_view::ITEM_FLOATS;

    const W: f32 = 320.0;
    const H: f32 = 200.0;

    fn levels(d: &HarmEdit, f: usize) -> Vec<f32> {
        d.frame(f).0
    }

    /// The px point over bin `b` at value `v` of `row`.
    fn at(row: Row, b: usize, v: f32) -> (f32, f32) {
        let lay = Layout::new(W, H);
        let (top, bottom) = if row == Row::Levels { lay.levels } else { lay.phases };
        (lay.left + (b as f32 + 0.5) * lay.bw, bottom - v * (bottom - top))
    }

    fn items(d: &HarmEdit) -> Vec<[f32; ITEM_FLOATS]> {
        let mut buf = vec![0.0; 1024 * ITEM_FLOATS];
        let n = d.view(W, H, &mut buf);
        buf.chunks(ITEM_FLOATS).take(n).map(|c| c.try_into().unwrap()).collect()
    }

    fn style(it: &[[f32; ITEM_FLOATS]], s: Style) -> Vec<[f32; ITEM_FLOATS]> {
        it.iter().filter(|i| i[5] == s as u8 as f32).copied().collect()
    }

    fn close(a: &[f32], b: &[f32], tol: f32) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() <= tol)
    }

    #[test]
    fn frames_between_two_keys_are_made_from_them() {
        let d = HarmEdit::default();
        assert!(d.is_key(0) && d.is_key(HARM_FRAMES - 1));
        assert_eq!((1..HARM_FRAMES - 1).filter(|&f| d.is_key(f)).count(), 0);
        let (saw, sq) = (levels(&d, 0), levels(&d, HARM_FRAMES - 1));
        assert!((saw[1] - 0.5).abs() < 1e-6 && sq[1] == 0.0);
        let t = 5.0 / 15.0;
        let mid = levels(&d, 5);
        assert!(close(
            &mid,
            &saw.iter().zip(&sq).map(|(a, b)| a + (b - a) * t).collect::<Vec<_>>(),
            1e-6
        ));
        assert_eq!(&HarmEdit::from_pair(&[f32::NAN, 2.0], &[]).frame(0).0[..2], &[0.0, 1.0]);
        let mut d = HarmEdit::from_pair(&[1.0], &[1.0]);
        d.phases[0] = 0.9;
        d.phases[(HARM_FRAMES - 1) * HARM_BINS] = 0.1;
        let dp = (d.frame(7).1[0] - (0.9 + 0.2 * 7.0 / 15.0) + 0.5).rem_euclid(1.0) - 0.5;
        assert!(dp.abs() < 1e-5, "the shorter way round: {dp}");
    }

    #[test]
    fn drawing_sets_the_bins_under_the_pointer_and_makes_the_frame_a_key() {
        let mut d = HarmEdit::default();
        let tap = |d: &mut HarmEdit, p, xy| d.pointer(p, xy, (W, H));
        let lay = Layout::new(W, H);
        let strip = (lay.left + 4.5 * lay.cell, 1.0 + PAD);
        assert_eq!(tap(&mut d, Pointer::Down, strip), Gesture::View);
        assert_eq!(d.cur, 4, "the strip picks a frame");
        assert!(!d.is_key(4));
        let before = levels(&d, 4);
        assert_eq!(tap(&mut d, Pointer::Down, at(Row::Levels, 2, 0.75)), Gesture::Edit);
        assert!(d.is_key(4));
        let now = levels(&d, 4);
        assert!((now[2] - 0.75).abs() < 0.02);
        assert!(close(&now[3..], &before[3..], 0.0) && close(&now[..2], &before[..2], 0.0));
        // A drag fills the bins it crosses on the line between its points
        tap(&mut d, Pointer::Move, at(Row::Levels, 6, 0.25));
        let now = levels(&d, 4);
        for (b, want) in [(3, 0.625), (4, 0.5), (5, 0.375), (6, 0.25)] {
            assert!((now[b] - want).abs() < 0.02, "bin {b}: {}", now[b]);
        }
        assert_eq!((d.cursor, d.row), (6, Row::Levels));
        tap(&mut d, Pointer::Up, at(Row::Levels, 6, 0.25));
        assert_eq!(tap(&mut d, Pointer::Move, at(Row::Levels, 9, 0.25)), Gesture::None);
        // Phases have their own row; a level drawn near the floor is silence
        tap(&mut d, Pointer::Down, at(Row::Phases, 1, 0.5));
        assert!((d.frame(4).1[1] - 0.5).abs() < 0.02 && d.row == Row::Phases);
        tap(&mut d, Pointer::Down, at(Row::Levels, 0, 0.01));
        assert_eq!(levels(&d, 4)[0], 0.0);
    }

    #[test]
    fn menu_ops_work_on_the_row_last_drawn_from_the_cursor() {
        let full = vec![1.0; HARM_BINS];
        let mut d = HarmEdit::from_pair(&full, &full);
        d.cursor = 9;
        d.run(HarmOp::ClearAbove);
        let l = levels(&d, 0);
        assert!(l[..=9].iter().all(|&v| v == 1.0) && l[10..].iter().all(|&v| v == 0.0));
        d.cursor = 3;
        d.run(HarmOp::ClearBelow);
        assert_eq!(&levels(&d, 0)[..5], &[0.0, 0.0, 0.0, 1.0, 1.0]);
        d.run(HarmOp::Saw);
        assert!(levels(&d, 0)
            .iter()
            .enumerate()
            .all(|(h, &v)| (v - 1.0 / (h + 1) as f32).abs() < 1e-6));
        d.run(HarmOp::RandomLow);
        let l = levels(&d, 0);
        assert!(l[4..]
            .iter()
            .enumerate()
            .all(|(h, &v)| (v - 1.0 / (h + 5) as f32).abs() < 1e-6));
        assert!(l[..4].iter().any(|&v| (v - 1.0).abs() > 1e-3 && v < 1.0));
        d.run(HarmOp::RandomLowHalf);
        assert!(levels(&d, 0)[..4].iter().all(|v| [0.0, 0.5, 1.0].contains(v)));
        d.run(HarmOp::RandomAll);
        let l = levels(&d, 0);
        assert!(l.iter().all(|&v| (0.0..1.0).contains(&v)) && l[4..].iter().any(|&v| v > 0.5));
        let before = levels(&d, 0);
        d.run(HarmOp::RandomGaps);
        let l = levels(&d, 0);
        let gaps = l.iter().zip(&before).filter(|(a, b)| a != b).count();
        assert!(
            gaps > 8 && l.iter().zip(&before).all(|(a, b)| a == b || *a == 0.0),
            "{gaps}"
        );
        d = HarmEdit::from_pair(&full, &full);
        d.run(HarmOp::Fade);
        let l = levels(&d, 0);
        assert!(l[0] == 1.0 && l.windows(2).all(|p| p[1] < p[0]) && l[HARM_BINS - 1] < 0.05);
        d = HarmEdit::from_pair(&[1.0, 0.5, 0.25], &full);
        d.run(HarmOp::OctaveUp);
        assert_eq!(&levels(&d, 0)[..6], &[0.0, 1.0, 0.0, 0.5, 0.0, 0.25]);
        d.run(HarmOp::OctaveDown);
        assert_eq!(&levels(&d, 0)[..4], &[1.0, 0.5, 0.25, 0.0]);
        d.cursor = 2;
        d.run(HarmOp::RepeatToCursor);
        assert_eq!(&levels(&d, 0)[..7], &[1.0, 0.5, 0.25, 1.0, 0.5, 0.25, 1.0]);
        d.run(HarmOp::ClearAll);
        assert!(levels(&d, 0).iter().all(|&v| v == 0.0));
        assert!(
            levels(&d, HARM_FRAMES - 1).iter().all(|&v| v == 1.0),
            "other frames keep theirs"
        );
        // On the phase row: Saw is the saw's phases, a clear zeroes them
        d.row = Row::Phases;
        d.run(HarmOp::Saw);
        assert_eq!(&d.frame(0).1[..4], &[0.0, 0.5, 0.0, 0.5]);
        assert!(levels(&d, 0).iter().all(|&v| v == 0.0), "the levels stay");
        d.run(HarmOp::ClearAll);
        assert!(d.frame(0).1.iter().all(|&v| v == 0.0));
    }

    #[test]
    fn a_row_goes_to_every_key_frame_and_key_frames_come_and_go() {
        let mut d = HarmEdit::default();
        d.select(15);
        d.row = Row::Phases;
        d.run(HarmOp::RandomAll);
        let p = d.frame(15).1;
        d.select(8);
        d.run(HarmOp::KeyFrame);
        assert!(d.is_key(8));
        d.select(15);
        assert_eq!(d.run(HarmOp::ToAllFrames), Gesture::Edit);
        for f in [0, 8, 15] {
            assert!(close(&d.frame(f).1, &p, 0.0), "frame {f}");
        }
        assert!(!d.is_key(3), "frames made from their neighbours stay so");
        assert_eq!(levels(&d, 0), HarmEdit::default().frame(0).0, "the levels stay");
        d.select(8);
        d.run(HarmOp::KeyFrame);
        assert!(!d.is_key(8));
        d.select(0);
        d.run(HarmOp::KeyFrame);
        d.select(15);
        assert_eq!(d.run(HarmOp::KeyFrame), Gesture::None, "the last key stays");
        assert!(d.is_key(15) && (0..15).all(|f| !d.is_key(f)));
        assert!(
            close(&levels(&d, 0), &levels(&d, 15), 0.0),
            "one key: every frame plays it"
        );
        d.step(1);
        assert_eq!(d.cur, 0);
        d.step(-1);
        assert_eq!(d.cur, 15);
        // A fill button fills the levels of the frame shown
        d.select(4);
        d.run(HarmOp::FillSine);
        assert!(d.is_key(4) && levels(&d, 4)[0] == 1.0 && levels(&d, 4)[1..].iter().all(|&v| v == 0.0));
    }

    #[test]
    fn the_view_shows_the_strip_the_bars_and_grey_bars_on_a_made_frame() {
        let mut d = HarmEdit::default();
        let it = items(&d);
        let strip: Vec<_> = it.iter().filter(|i| i[2] == PAD).collect();
        assert_eq!(strip.len(), HARM_FRAMES);
        assert_eq!(strip[0][5], Style::WtCurrent as u8 as f32);
        assert_eq!(strip[15][5], Style::WtFrame as u8 as f32);
        assert!(strip[1..15].iter().all(|i| i[5] == Style::WtMorph as u8 as f32));
        assert_eq!(
            style(&it, Style::HarmLevel).len(),
            HARM_BINS,
            "a saw has every harmonic"
        );
        assert!(style(&it, Style::HarmPhase).is_empty(), "all phases 0");
        assert_eq!(style(&it, Style::HarmCursor).len(), 1);
        let lay = Layout::new(W, H);
        let first = style(&it, Style::HarmLevel)[0];
        assert!(
            (first[2] - lay.levels.0).abs() < 1e-3 && first[4] == lay.levels.1,
            "level 1 fills the row"
        );
        d.select(7);
        let it = items(&d);
        assert!(style(&it, Style::HarmLevel).is_empty());
        assert!(style(&it, Style::WtMorph).len() > HARM_BINS);
        assert!(it.iter().all(|i| i[1] >= 0.0 && i[3] <= W && i[2] >= 0.0 && i[4] <= H));
    }

    #[test]
    fn the_table_plays_each_harmonic_at_its_level_and_phase() {
        let mut d = HarmEdit::from_pair(&[1.0, 0.0, 0.5], &[0.0, 1.0]);
        d.phases[2] = 0.25;
        let mut t = vec![0.0; HARM_FRAMES * WT_SIZE];
        d.table(&mut t);
        let tau = core::f32::consts::TAU;
        for i in (0..WT_SIZE).step_by(37) {
            let x = i as f32 / WT_SIZE as f32;
            let want = (tau * x).sin() + 0.5 * (tau * (3.0 * x + 0.25)).sin();
            assert!((t[i] - want).abs() < 1e-4, "sample {i}: {} vs {want}", t[i]);
            let last = t[(HARM_FRAMES - 1) * WT_SIZE + i];
            assert!((last - (tau * 2.0 * x).sin()).abs() < 1e-4);
        }
    }

    #[test]
    fn a_table_read_back_from_the_engine_gives_the_levels_and_phases_it_was_made_with() {
        let mut d = HarmEdit::default();
        d.select(0);
        d.row = Row::Phases;
        d.run(HarmOp::RandomAll);
        let mut t = vec![0.0; HARM_FRAMES * WT_SIZE];
        d.table(&mut t);
        // A library of its own builds the table at once (an engine's builds it over its next blocks)
        let mut e = BassSynthEngine::new(48_000.0);
        e.wt_lib = crate::wavetable::WavetableLibrary::new();
        e.load_user_wavetable_slot(0, &t);
        let mut got = vec![0.0; HARM_FRAMES * 2 * HARM_BINS];
        table_harmonics(&e, crate::wavetable::NUM_WT_BANKS, &mut got);
        let mut back = HarmEdit::blank();
        assert!(back.import(&got));
        assert!((0..HARM_FRAMES).all(|f| back.is_key(f)));
        for f in [0, 6, 15] {
            let ((l0, p0), (l1, p1)) = (d.frame(f), back.frame(f));
            assert!(close(&l0, &l1, 0.01), "frame {f} levels");
            for h in (0..HARM_BINS).filter(|&h| l0[h] > 0.05) {
                let dp = (p1[h] - p0[h] + 0.5).rem_euclid(1.0) - 0.5;
                assert!(dp.abs() < 0.01, "frame {f} harmonic {}: {} vs {}", h + 1, p1[h], p0[h]);
            }
        }
        assert!(!back.import(&got[1..]));
    }

    #[test]
    fn save_and_load_keep_everything_and_refuse_anything_else() {
        let mut d = HarmEdit::default();
        d.select(5);
        d.run(HarmOp::RandomAll);
        d.row = Row::Phases;
        d.run(HarmOp::RandomAll);
        let saved = d.save();
        assert_eq!(saved.len(), HARM_SAVE_LEN);
        let mut e = HarmEdit::default();
        assert!(e.load(&saved));
        for f in 0..HARM_FRAMES {
            assert_eq!(e.frame(f), d.frame(f));
            assert_eq!(e.is_key(f), d.is_key(f));
        }
        let mut bad = saved.clone();
        bad[0] = 2.0;
        assert!(!e.load(&bad) && !e.load(&saved[1..]));
        let mut none = saved.clone();
        none[3..3 + HARM_FRAMES].fill(0.0);
        assert!(!e.load(&none));
        let before = e.save();
        assert!(!e.load(&[f32::NAN; HARM_SAVE_LEN]));
        assert_eq!(e.save(), before);
        assert_eq!(HarmOp::from_u32(HARM_OPS.len() as u32 - 1), Some(HarmOp::FillRandom));
        assert_eq!(HarmOp::from_u32(HARM_OPS.len() as u32), None);
        assert_eq!(HARM_OPS[HARM_MENU], "SAW");
    }
}

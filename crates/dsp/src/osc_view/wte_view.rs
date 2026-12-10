//! The wavetable editor's canvas: the frame strip, the waveform of the current frame with its grid, the harmonic
//! levels and phases of the harmonics shown, and the overview bar of all harmonics with the part shown. A tap on
//! the strip picks a frame, a drag scrolls it, a drag after holding still moves the selection. Drawing on the
//! waveform goes through the X grid's brush (freehand without a grid) and snaps to the Y grid.

use super::wte::{Brush, Drag, Row, WtEdit, GRID_STEPS, WTE_BINS, WTE_CYCLE};
use super::{Gesture, Out, Pointer, Shape, Style};
use core::f32::consts::{PI, TAU};

const PAD: f32 = 4.0;
/// Strip height and the narrowest strip cell, in px (big enough for a finger).
const STRIP_H: f32 = 26.0;
const CELL_MIN: f32 = 14.0;
const GAP: f32 = 6.0;
const OVER_H: f32 = 14.0;
/// Shares of the height between strip and overview: the waveform, then the levels of what the bars leave.
const WAVE_SHARE: f32 = 0.38;
const LEVELS_SHARE: f32 = 0.66;
const BAR_GAP: f32 = 1.0;
/// Narrowest bar; more harmonics than fit share a bar (the loudest shows).
const BAR_MIN: f32 = 2.0;
/// Range of the dB level display.
pub const DB_RANGE: f32 = 60.0;
/// A press on the strip that moves less than this is a tap; held this long before moving it moves frames.
const SLOP: f32 = 6.0;
pub const HOLD_MS: f32 = 400.0;
/// Most points of the drawn waveform.
const WAVE_POINTS: usize = 1024;
const SEL_H: f32 = 3.0;

pub(super) struct Layout {
    left: f32,
    iw: f32,
    pub(super) strip: (f32, f32),
    pub(super) wave: (f32, f32),
    pub(super) levels: (f32, f32),
    pub(super) phases: (f32, f32),
    pub(super) over: (f32, f32),
}

impl Layout {
    pub(super) fn new(w: f32, h: f32) -> Self {
        let left = PAD;
        let iw = (w - 2.0 * PAD).max(1.0);
        let strip = (PAD, PAD + STRIP_H);
        let over = ((h - PAD - OVER_H).max(strip.1), (h - PAD).max(strip.1));
        let top = strip.1 + GAP;
        let avail = (over.0 - GAP - top - 2.0 * GAP).max(3.0);
        let wave = (top, top + WAVE_SHARE * avail);
        let bars = avail - (wave.1 - wave.0);
        let levels = (wave.1 + GAP, wave.1 + GAP + LEVELS_SHARE * bars);
        let phases = (levels.1 + GAP, levels.1 + GAP + (1.0 - LEVELS_SHARE) * bars);
        Self {
            left,
            iw,
            strip,
            wave,
            levels,
            phases,
            over,
        }
    }

    fn u(&self, x: f32) -> f32 {
        ((x - self.left) / self.iw).clamp(0.0, 1.0)
    }

    fn cell(&self, frames: usize) -> f32 {
        (self.iw / frames.max(1) as f32).max(CELL_MIN)
    }

    /// Frames the strip shows at once.
    fn visible(&self, frames: usize) -> f32 {
        self.iw / self.cell(frames)
    }

    fn bar_w(&self, count: usize) -> f32 {
        self.iw / count.max(1) as f32
    }
}

/// Height (0..1) a level shows at, linear or on the dB scale.
pub fn level_pos(v: f32, db: bool) -> f32 {
    if !db {
        return v.clamp(0.0, 1.0);
    }
    if v <= 0.0 {
        return 0.0;
    }
    (1.0 + 20.0 * v.log10() / DB_RANGE).clamp(0.0, 1.0)
}

/// The level a height (0..1) stands for: the inverse of `level_pos`.
pub fn level_at(y: f32, db: bool) -> f32 {
    let y = y.clamp(0.0, 1.0);
    if !db {
        return y;
    }
    if y <= 0.0 {
        0.0
    } else {
        10f32.powf((y - 1.0) * DB_RANGE / 20.0)
    }
}

fn row_val((top, bottom): (f32, f32), y: f32) -> f32 {
    ((bottom - y) / (bottom - top).max(1.0)).clamp(0.0, 1.0)
}

fn inside((a, b): (f32, f32), y: f32) -> bool {
    y >= a - 0.5 * GAP && y < b + 0.5 * GAP
}

/// Brush `b` at `u` (0..1 across its cell) for value `v`, the cell's edges `ends` for the interpolating ones.
fn brush_at(b: Brush, u: f32, v: f32, ends: (f32, f32)) -> f32 {
    match b {
        Brush::Flat | Brush::Mirror | Brush::Nudge => v,
        Brush::Sine => v * (TAU * u).sin(),
        Brush::SlopeUp => v * (2.0 * u - 1.0),
        Brush::SlopeDown => v * (1.0 - 2.0 * u),
        Brush::CurveUp => v * (0.5 * PI * u).sin(),
        Brush::CurveDown => v * (0.5 * PI * u).cos(),
        Brush::Peak => v.abs() * (PI * u).sin(),
        Brush::Valley => -v.abs() * (PI * u).sin(),
        Brush::Line => ends.0 + (ends.1 - ends.0) * u,
        Brush::Curve => ends.0 + (ends.1 - ends.0) * (0.5 - 0.5 * (PI * u).cos()),
    }
}

impl WtEdit {
    fn wave_val(&self, lay: &Layout, y: f32) -> f32 {
        let (top, bottom) = lay.wave;
        let mid = 0.5 * (top + bottom);
        let v = ((mid - y) / (0.5 * (bottom - top)).max(1.0)).clamp(-1.0, 1.0);
        match GRID_STEPS[self.grid.1] {
            0 => v,
            g => {
                let step = 2.0 / g as f32;
                (v / step).round() * step
            }
        }
    }

    fn bar_val(&self, row: Row, lay: &Layout, y: f32) -> f32 {
        let bars = if row == Row::Levels { lay.levels } else { lay.phases };
        let mut t = row_val(bars, y);
        if self.snap && row == Row::Levels {
            t = (t * 4.0).round() / 4.0;
        }
        if row == Row::Levels {
            level_at(t, self.db)
        } else {
            t
        }
    }

    fn bin_at(&self, lay: &Layout, x: f32) -> usize {
        let b = ((x - lay.left) / lay.bar_w(self.count)).max(0.0) as usize;
        self.first + b.min(self.count - 1)
    }

    fn strip_frame(&self, lay: &Layout, x: f32) -> usize {
        let f = self.strip_first + (x - lay.left).max(0.0) / lay.cell(self.frames());
        (f as usize).min(self.frames() - 1)
    }

    fn clamp_strip(&mut self, lay: &Layout) {
        let max = (self.frames() as f32 - lay.visible(self.frames())).max(0.0);
        self.strip_first = self.strip_first.clamp(0.0, max);
    }

    /// The analysed working cycle becomes the current frame (its loudest harmonic at most 1).
    fn commit_wave(&mut self) {
        let (mut l, mut p) = (vec![0.0; WTE_BINS], vec![0.0; WTE_BINS]);
        let w = std::mem::take(&mut self.wave);
        self.fft.analyze(&w, &mut l, &mut p);
        self.wave = w;
        let top = l.iter().fold(0.0_f32, |m, &v| m.max(v));
        if top > 1.0 {
            l.iter_mut().for_each(|v| *v /= top);
        }
        let r = self.cur * WTE_BINS..(self.cur + 1) * WTE_BINS;
        self.lv[r.clone()].copy_from_slice(&l);
        self.ph[r].copy_from_slice(&p);
        self.drawn = Some((self.cur, self.wave.clone(), l, p));
    }

    /// Draws on the working cycle from (`from`, `v0`) to (`at`, `v`) by the grid and brush.
    fn draw_wave(&mut self, from: usize, v0: f32, at: usize, v: f32) {
        let n = WTE_CYCLE;
        let gx = GRID_STEPS[self.grid.0];
        let (brush, w) = (self.brush, &mut self.wave);
        let mut touched = (from.min(at), from.max(at));
        if gx == 0 {
            let span = at as f32 - from as f32;
            for i in touched.0..=touched.1 {
                let t = if span == 0.0 {
                    1.0
                } else {
                    (i as f32 - from as f32) / span
                };
                w[i] = v0 + (v - v0) * t;
            }
        } else {
            let cell = |i: usize| i * gx / n;
            let (c0, c1) = (cell(from).min(cell(at)), cell(from).max(cell(at)));
            touched = (c0 * n / gx, ((c1 + 1) * n / gx).min(n) - 1);
            for c in c0..=c1 {
                let (a, b) = (c * n / gx, ((c + 1) * n / gx).min(n));
                let ends = (w[(a + n - 1) % n], w[b % n]);
                let len = (b - a).max(1) as f32;
                for i in a..b {
                    let u = (i - a) as f32 / len;
                    w[i] = if brush == Brush::Nudge {
                        (w[i] + v - v0).clamp(-1.0, 1.0)
                    } else {
                        brush_at(brush, u, v, ends)
                    };
                }
            }
        }
        if brush == Brush::Mirror {
            for i in touched.0..=touched.1 {
                w[n - 1 - i] = -w[i];
            }
        }
    }

    /// A pointer event at `xy` on a `size` px editor at `t_ms`: Edit when the table changed, View when only the view
    /// did.
    pub fn pointer(&mut self, phase: Pointer, xy: (f32, f32), size: (f32, f32), t_ms: f32) -> Gesture {
        let lay = Layout::new(size.0, size.1);
        let (x, y) = xy;
        match phase {
            Pointer::Down => {
                self.drag = Drag::None;
                if y < lay.strip.1 + 0.5 * GAP {
                    let frame = self.strip_frame(&lay, x);
                    self.drag = Drag::Strip {
                        x0: x,
                        y0: y,
                        t0: t_ms,
                        first: self.strip_first,
                        frame,
                        moved: false,
                        reorder: false,
                        to: frame,
                    };
                    return Gesture::None;
                }
                if y >= lay.over.0 - 0.5 * GAP {
                    self.drag = Drag::Overview;
                    self.scroll_to(lay.u(x) * WTE_BINS as f32 - 0.5 * self.count as f32);
                    return Gesture::View;
                }
                if inside(lay.wave, y) {
                    self.make_key(self.cur);
                    let (l, p) = self.frame(self.cur);
                    match self.drawn.take() {
                        Some((f, w, dl, dp)) if f == self.cur && dl == l && dp == p => self.wave = w,
                        _ => {
                            let mut w = std::mem::take(&mut self.wave);
                            self.fft.synth(&l, &p, &mut w);
                            self.wave = w;
                        }
                    }
                    let at = ((lay.u(x) * WTE_CYCLE as f32) as usize).min(WTE_CYCLE - 1);
                    let v = self.wave_val(&lay, y);
                    self.draw_wave(at, v, at, v);
                    self.commit_wave();
                    self.drag = Drag::Wave { at, v };
                    return Gesture::Edit;
                }
                let row = if inside(lay.levels, y) {
                    Row::Levels
                } else {
                    Row::Phases
                };
                let bin = self.bin_at(&lay, x);
                let v = self.bar_val(row, &lay, y);
                if self.mask.takes(bin) {
                    self.set(row, bin, v);
                }
                (self.row, self.cursor) = (row, bin);
                self.drag = Drag::Bars(row, bin, v);
                Gesture::Edit
            }
            Pointer::Move => match self.drag.clone() {
                Drag::None => Gesture::None,
                Drag::Overview => {
                    self.scroll_to(lay.u(x) * WTE_BINS as f32 - 0.5 * self.count as f32);
                    Gesture::View
                }
                Drag::Bars(row, b0, v0) => {
                    let v = self.bar_val(row, &lay, y);
                    let bin = self.bin_at(&lay, x);
                    let span = bin as f32 - b0 as f32;
                    for b in b0.min(bin)..=b0.max(bin) {
                        let t = if span == 0.0 {
                            1.0
                        } else {
                            (b as f32 - b0 as f32) / span
                        };
                        if self.mask.takes(b) {
                            self.set(row, b, v0 + (v - v0) * t);
                        }
                    }
                    self.cursor = bin;
                    self.drag = Drag::Bars(row, bin, v);
                    Gesture::Edit
                }
                Drag::Wave { at: a0, v: v0 } => {
                    let at = ((lay.u(x) * WTE_CYCLE as f32) as usize).min(WTE_CYCLE - 1);
                    let v = self.wave_val(&lay, y);
                    self.draw_wave(a0, v0, at, v);
                    self.commit_wave();
                    self.drag = Drag::Wave { at, v };
                    Gesture::Edit
                }
                Drag::Strip {
                    x0,
                    y0,
                    t0,
                    first,
                    frame,
                    mut moved,
                    mut reorder,
                    ..
                } => {
                    let cell = lay.cell(self.frames());
                    if !moved && (x - x0).hypot(y - y0) > SLOP {
                        moved = true;
                        reorder = t_ms - t0 >= HOLD_MS;
                        if reorder && !(self.sel.0..=self.sel.1).contains(&frame) {
                            let range = std::mem::replace(&mut self.range_mode, false);
                            self.select(frame);
                            self.range_mode = range;
                        }
                    }
                    let to = ((self.strip_first + (x - lay.left) / cell).round().max(0.0) as usize).min(self.frames());
                    if moved && !reorder {
                        self.strip_first = first - (x - x0) / cell;
                        self.clamp_strip(&lay);
                        self.follow = false;
                    }
                    self.drag = Drag::Strip {
                        x0,
                        y0,
                        t0,
                        first,
                        frame,
                        moved,
                        reorder,
                        to,
                    };
                    Gesture::View
                }
            },
            Pointer::Up | Pointer::Reset => {
                let drag = std::mem::replace(&mut self.drag, Drag::None);
                match drag {
                    Drag::Strip {
                        frame, moved: false, ..
                    } if phase == Pointer::Up => {
                        self.select(frame);
                        Gesture::View
                    }
                    Drag::Strip { reorder: true, to, .. } if phase == Pointer::Up => {
                        if self.move_selection_to(to) {
                            Gesture::Edit
                        } else {
                            Gesture::View
                        }
                    }
                    _ => Gesture::None,
                }
            }
        }
    }

    /// The editor for a `w` x `h` canvas into `out` (`ITEM_FLOATS` per item); returns the item count. A frame made
    /// from its neighbours draws grey.
    pub fn view(&mut self, w: f32, h: f32, out: &mut [f32]) -> usize {
        let lay = Layout::new(w, h);
        let mut o = Out { buf: out, n: 0 };
        let n = self.frames();
        let cell = lay.cell(n);
        if self.follow {
            let vis = lay.visible(n);
            let c = self.cur as f32;
            if c < self.strip_first {
                self.strip_first = c;
            } else if c + 1.0 > self.strip_first + vis {
                self.strip_first = c + 1.0 - vis.floor();
            }
            self.follow = false;
        }
        self.clamp_strip(&lay);
        let right = lay.left + lay.iw;
        let f0 = self.strip_first.floor() as usize;
        for f in f0..n {
            let x = lay.left + (f as f32 - self.strip_first) * cell;
            if x >= right {
                break;
            }
            let x1 = (x + cell - BAR_GAP).min(right);
            let x = x.max(lay.left);
            if x1 <= x {
                continue;
            }
            let style = match (f == self.cur, self.key[f]) {
                (true, _) => Style::WtCurrent,
                (false, true) => Style::WtFrame,
                (false, false) => Style::WtMorph,
            };
            let level = if self.key[f] || f == self.cur { 1.0 } else { 0.6 };
            o.put(
                Shape::Rect,
                [x, lay.strip.0, x1, lay.strip.1 - SEL_H - 1.0],
                style,
                level,
            );
            if (self.sel.0..=self.sel.1).contains(&f) {
                o.put(
                    Shape::Rect,
                    [x, lay.strip.1 - SEL_H, x1, lay.strip.1],
                    Style::HarmCursor,
                    1.0,
                );
            }
        }
        if let Drag::Strip { reorder: true, to, .. } = self.drag {
            let x = (lay.left + (to as f32 - self.strip_first) * cell).clamp(lay.left, right);
            o.put(Shape::Line, [x, lay.strip.0, x, lay.strip.1], Style::HarmCursor, 1.0);
        }
        let (l, p) = self.frame(self.cur);
        let own = self.key[self.cur];
        // Waveform with its grid
        let (top, bottom) = lay.wave;
        let mid = 0.5 * (top + bottom);
        let amp = 0.5 * (bottom - top);
        o.put(Shape::Line, [lay.left, mid, right, mid], Style::WtGrid, 1.0);
        let gx = GRID_STEPS[self.grid.0];
        for c in 1..gx {
            let x = lay.left + lay.iw * c as f32 / gx as f32;
            o.put(Shape::Line, [x, top, x, bottom], Style::WtGrid, 0.5);
        }
        let gy = GRID_STEPS[self.grid.1];
        for r in 1..gy {
            let y = top + (bottom - top) * r as f32 / gy as f32;
            o.put(Shape::Line, [lay.left, y, right, y], Style::WtGrid, 0.5);
        }
        let mut cyc = vec![0.0; WTE_CYCLE];
        self.fft.synth(&l, &p, &mut cyc);
        let pts = (lay.iw as usize).clamp(64, WAVE_POINTS);
        let at = |i: usize| {
            let s = cyc[(i * WTE_CYCLE / pts).min(WTE_CYCLE - 1)];
            (
                lay.left + lay.iw * i as f32 / pts as f32,
                mid - s.clamp(-1.0, 1.0) * amp,
            )
        };
        let wave_style = if own { Style::WtWave } else { Style::WtMorph };
        let mut prev = at(0);
        for i in 1..=pts {
            let q = if i == pts { (right, at(0).1) } else { at(i) };
            o.put(Shape::Line, [prev.0, prev.1, q.0, q.1], wave_style, 1.0);
            prev = q;
        }
        // Harmonic bars, a bar for each harmonic or for each group too narrow to show alone
        let bw = lay.bar_w(self.count);
        let group = if bw >= BAR_MIN {
            1
        } else {
            (BAR_MIN / bw).ceil() as usize
        };
        for (row, vals, (rt, rb)) in [(Row::Levels, &l, lay.levels), (Row::Phases, &p, lay.phases)] {
            o.put(Shape::Line, [lay.left, rb, right, rb], Style::WtGrid, 1.0);
            let style = match (own, row) {
                (false, _) => Style::WtMorph,
                (true, Row::Levels) => Style::HarmLevel,
                (true, Row::Phases) => Style::HarmPhase,
            };
            let mut b = self.first;
            while b < self.first + self.count {
                let end = (b + group).min(self.first + self.count);
                let loud = (b..end).max_by(|&i, &j| l[i].total_cmp(&l[j])).unwrap_or(b);
                let v = match row {
                    Row::Levels => level_pos(l[loud], self.db),
                    Row::Phases if l[loud] > 0.0 || group == 1 => vals[loud],
                    Row::Phases => 0.0,
                };
                if v > 0.0 {
                    let x = lay.left + (b - self.first) as f32 * bw;
                    let x1 = lay.left + (end - self.first) as f32 * bw - if group == 1 { BAR_GAP } else { 0.0 };
                    o.put(Shape::Rect, [x, rb - v * (rb - rt), x1.max(x + 1.0), rb], style, 1.0);
                }
                b = end;
            }
        }
        if (self.first..self.first + self.count).contains(&self.cursor) {
            let cx = lay.left + (self.cursor - self.first) as f32 * bw + 0.5 * bw;
            o.put(
                Shape::Line,
                [cx, lay.levels.0, cx, lay.phases.1],
                Style::HarmCursor,
                1.0,
            );
        }
        // Overview of every harmonic with the part shown
        let (ot, ob) = lay.over;
        o.put(Shape::Rect, [lay.left, ot, right, ob], Style::WtGrid, 1.0);
        let k = lay.iw / WTE_BINS as f32;
        let x0 = lay.left + self.first as f32 * k;
        let x1 = lay.left + (self.first + self.count) as f32 * k;
        o.put(Shape::Rect, [x0, ot, x1.max(x0 + 2.0), ob], Style::WtFrame, 1.0);
        o.n
    }

    /// Px point over harmonic bin `bin` at value `v` of `row` on a `w` x `h` editor (for tests and the shell's
    /// hints).
    #[cfg(test)]
    pub(super) fn bar_point(&self, w: f32, h: f32, row: Row, bin: usize, v: f32) -> (f32, f32) {
        let lay = Layout::new(w, h);
        let (top, bottom) = if row == Row::Levels { lay.levels } else { lay.phases };
        let t = if row == Row::Levels { level_pos(v, self.db) } else { v };
        (
            lay.left + (bin - self.first) as f32 * lay.bar_w(self.count) + 0.5 * lay.bar_w(self.count),
            bottom - t * (bottom - top),
        )
    }
}

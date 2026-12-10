//! Wavetable display for a canvas of any size: the cycle the oscillator plays (2D) or the table's frames as a
//! waterfall (3D), the table's own frames apart from those a morph made between them and the current frame on
//! top. Frame 0 sits at the front, the last frame at the back; the depth follows the canvas.

use super::{Out, Shape, Style};
use crate::wavetable::{morph_slot, view_frames, VIEW_MAX};
use crate::BassSynthEngine;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum WtView {
    /// The cycle as it plays, warps included.
    Wave = 0,
    /// Every frame, back to front.
    Frames = 1,
}
pub const WT_VIEWS: [&str; 2] = ["2D", "3D"];

impl WtView {
    /// The view a tap on the display or the view button turns to.
    pub fn next(self) -> Self {
        match self {
            Self::Wave => Self::Frames,
            Self::Frames => Self::Wave,
        }
    }
}

/// Margin in px.
const PAD: f32 = 6.0;
/// 3D: share of the inner width the frame axis runs right, and a frame's half height as a share of the inner
/// height (the axis runs up the rest).
const DEPTH_X: f32 = 0.26;
const AMP_3D: f32 = 0.17;
/// 2D: the cycle's half height as a share of the inner height.
const AMP_2D: f32 = 0.42;
/// Points of a drawn cycle: one per this many px of its width, within limits.
const PX_PER_POINT_2D: f32 = 2.0;
const PX_PER_POINT_3D: f32 = 3.0;
const POINTS_2D: (usize, usize) = (64, 512);
const POINTS_3D: (usize, usize) = (32, 256);
/// Levels of the table's own frames at the front and the back, of morph frames, and the current frame's mark.
const OWN_FRONT: f32 = 0.85;
const OWN_BACK: f32 = 0.3;
const MORPH_LEVEL: f32 = 0.45;
const MARK_R: f32 = 3.0;

fn points(span: f32, px: f32, (lo, hi): (usize, usize)) -> usize {
    ((span / px) as usize).clamp(lo, hi)
}

/// The frames the 3D view draws for a table of `frames` frames made from `real` of its own, at WT POS `pos`:
/// (current frame, [(frame, one of the table's own)], ascending). Every own frame is drawn while they are no more
/// than `VIEW_MAX`; the rest are spread evenly as `view_frames` picks them.
pub fn wt_draw_frames(frames: usize, real: usize, pos: f32) -> (usize, Vec<(usize, bool)>) {
    let frames = frames.max(1);
    let mut list = [0usize; VIEW_MAX];
    let (cur, n) = view_frames(frames, pos, &mut list);
    let morphed = real >= 2 && real < frames;
    let own: Vec<usize> = if morphed {
        (0..real).map(|k| morph_slot(k, real)).filter(|&f| f < frames).collect()
    } else {
        Vec::new()
    };
    let mut all = list[..n].to_vec();
    if real <= VIEW_MAX {
        all.extend(&own);
    }
    all.sort_unstable();
    all.dedup();
    (
        cur,
        all.into_iter().map(|f| (f, !morphed || own.contains(&f))).collect(),
    )
}

/// Line items through `pts`, one per pair of neighbours (the shell joins them into one path).
fn poly(o: &mut Out, pts: &[(f32, f32)], style: Style, level: f32) {
    for s in pts.windows(2) {
        o.put(Shape::Line, [s[0].0, s[0].1, s[1].0, s[1].1], style, level);
    }
}

/// The 3D stack: where phase `u` (0..1) at level `s` of the frame at depth `t` (0 front .. 1 back) lands.
struct Stack {
    dx: f32,
    dy: f32,
    ww: f32,
    amp: f32,
    base: f32,
}

impl Stack {
    fn new(w: f32, h: f32) -> Self {
        let (iw, ih) = ((w - 2.0 * PAD).max(1.0), (h - 2.0 * PAD).max(1.0));
        let dx = DEPTH_X * iw;
        let amp = AMP_3D * ih;
        Self {
            dx,
            dy: ih - 2.0 * amp,
            ww: iw - dx,
            amp,
            base: PAD + ih - amp,
        }
    }

    fn at(&self, t: f32, u: f32, s: f32) -> (f32, f32) {
        (PAD + t * self.dx + u * self.ww, self.base - t * self.dy - s * self.amp)
    }

    /// One cycle (`cyc` evenly spaced phases, closed back onto its start) at depth `t`.
    fn cycle(&self, o: &mut Out, cyc: &[f32], t: f32, style: Style, level: f32) {
        let n = cyc.len().max(1);
        let pts: Vec<(f32, f32)> = (0..=n).map(|i| self.at(t, i as f32 / n as f32, cyc[i % n])).collect();
        poly(o, &pts, style, level);
    }
}

/// The 2D view: the cycle oscillator `osc` plays, a centre line and the note-start phase.
pub(super) fn wave(e: &BassSynthEngine, osc: usize, w: f32, h: f32, o: &mut Out) {
    let span = (w - 2.0 * PAD).max(1.0);
    let n = points(span, PX_PER_POINT_2D, POINTS_2D);
    let mut cyc = vec![0.0; n];
    let mark = e.osc_cycle_preview(osc, &mut cyc);
    let mid = 0.5 * h;
    let amp = AMP_2D * (h - 2.0 * PAD).max(1.0);
    o.put(Shape::Line, [PAD, mid, PAD + span, mid], Style::WtGrid, 1.0);
    let x = |i: usize| PAD + span * i as f32 / n as f32;
    let pts: Vec<(f32, f32)> = (0..=n).map(|i| (x(i), mid - cyc[i % n] * amp)).collect();
    poly(o, &pts, Style::WtWave, 1.0);
    o.put(Shape::Line, [x(mark), 0.0, x(mark), h], Style::WtPhase, 1.0);
}

/// The 3D view of bank `bank` at WT POS `pos`: the floor, the frames back to front, the current frame last and
/// its mark on the frame axis.
pub(super) fn frames(e: &BassSynthEngine, bank: usize, pos: f32, w: f32, h: f32, o: &mut Out) {
    let count = e.wavetable_frames(bank).max(1);
    let (cur, list) = wt_draw_frames(count, e.wt_lib.real_frames(bank), pos);
    let st = Stack::new(w, h);
    let depth = |f: usize| if count > 1 { f as f32 / (count - 1) as f32 } else { 0.0 };
    for u in [0.0, 1.0] {
        let (a, b) = (st.at(0.0, u, 0.0), st.at(1.0, u, 0.0));
        o.put(Shape::Line, [a.0, a.1, b.0, b.1], Style::WtGrid, 1.0);
    }
    let mut cyc = vec![0.0; points(st.ww, PX_PER_POINT_3D, POINTS_3D)];
    for &(f, own) in list.iter().rev().filter(|(f, _)| *f != cur) {
        e.get_wavetable_preview(bank, f, &mut cyc);
        let t = depth(f);
        let (style, level) = if own {
            (Style::WtFrame, OWN_FRONT + (OWN_BACK - OWN_FRONT) * t)
        } else {
            (Style::WtMorph, MORPH_LEVEL)
        };
        st.cycle(o, &cyc, t, style, level);
    }
    e.get_wavetable_preview(bank, cur, &mut cyc);
    st.cycle(o, &cyc, depth(cur), Style::WtCurrent, 1.0);
    let m = st.at(depth(cur), 0.0, 0.0);
    o.put(Shape::Dot, [m.0, m.1, MARK_R, 0.0], Style::WtCurrent, 1.0);
}

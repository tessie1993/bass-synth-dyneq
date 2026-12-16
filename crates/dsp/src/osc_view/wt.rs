//! Wavetable display for a canvas of any size: the cycle the oscillator plays (2D), or the table's frames as a
//! waterfall (3D) of their waveforms or of their harmonic levels, the table's own frames apart from those a
//! morph made between them and the current frame on top. Frame 0 sits at the front, the last frame at the back;
//! the depth follows the canvas.

use super::{Out, Shape, Style};
use crate::math::fft_in_place;
use crate::wavetable::{morph_slot, view_frames, VIEW_MAX};
use crate::BassSynthEngine;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum WtView {
    /// The cycle as it plays, warps included.
    Wave = 0,
    /// Every frame, back to front.
    Frames = 1,
    /// Every frame's harmonic levels, back to front.
    Spectrum = 2,
}
pub const WT_VIEWS: [&str; 3] = ["2D", "3D", "SPEC"];

impl WtView {
    /// The view a tap on the display or the view button turns to.
    pub fn next(self) -> Self {
        match self {
            Self::Wave => Self::Frames,
            Self::Frames => Self::Spectrum,
            Self::Spectrum => Self::Wave,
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
/// Spectrum view: harmonics shown (on a log axis), the FFT that measures them and the dB below the loudest
/// harmonic of the drawn frames its floor stands for.
pub const SPEC_HARMONICS: usize = 64;
const SPEC_FFT: usize = 512;
const SPEC_DB: f32 = 60.0;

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

/// `wt_draw_frames` for a table whose key frames are `keys`: the keys are its own frames, the rest made.
pub fn wt_draw_frames_keyed(frames: usize, keys: &[bool], pos: f32) -> (usize, Vec<(usize, bool)>) {
    let frames = frames.max(1);
    let (cur, list) = wt_draw_frames(frames, frames, pos);
    let key = |f: usize| keys.get(f).copied().unwrap_or(false);
    let mut all: Vec<usize> = list.into_iter().map(|x| x.0).collect();
    if keys.iter().filter(|&&k| k).count() <= VIEW_MAX {
        all.extend((0..frames).filter(|&f| key(f)));
    }
    all.sort_unstable();
    all.dedup();
    (cur, all.into_iter().map(|f| (f, key(f))).collect())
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

/// Amplitudes of harmonics 1..=`out.len()` (at most `SPEC_FFT / 2 - 1`) of frame `frame` of bank `bank`: a full
/// scale sine reads 1.
pub fn frame_spectrum(e: &BassSynthEngine, bank: usize, frame: usize, out: &mut [f32]) {
    frame_harmonics(e, bank, frame, out, &mut []);
}

/// `frame_spectrum`, and the phases (0..1 of a turn) of as many harmonics as `phases` holds: harmonic h at
/// amplitude a and phase p is `a * sin(2 pi (h t + p))`.
pub fn frame_harmonics(e: &BassSynthEngine, bank: usize, frame: usize, amps: &mut [f32], phases: &mut [f32]) {
    let (mut re, mut im) = (vec![0.0; SPEC_FFT], vec![0.0; SPEC_FFT]);
    e.get_wavetable_preview(bank, frame, &mut re);
    fft_in_place(&mut re, &mut im, false);
    let g = 2.0 / SPEC_FFT as f32;
    for (h, o) in amps.iter_mut().enumerate().take(SPEC_FFT / 2 - 1) {
        *o = re[h + 1].hypot(im[h + 1]) * g;
    }
    for (h, o) in phases.iter_mut().enumerate().take(SPEC_FFT / 2 - 1) {
        let turn = (im[h + 1].atan2(re[h + 1]) + core::f32::consts::FRAC_PI_2) / core::f32::consts::TAU;
        *o = turn.rem_euclid(1.0);
    }
}

/// Where harmonic `h` (1-based) of `SPEC_HARMONICS` sits across a spectrum, 0..1 on a log axis.
pub fn spectrum_u(h: usize) -> f32 {
    (h.max(1) as f32).ln() / (SPEC_HARMONICS as f32).ln()
}

/// What the 3D views read for a bank, kept between calls: every frame's cycle (or its harmonics) is read once and
/// stays until what the bank holds changes, so a move of WT POS redraws from what is kept and reads only the frame
/// it newly highlights.
#[derive(Clone, Debug, Default)]
pub(super) struct Kept {
    /// Bank, view, width, height, frames, own frames, the table's keys, the library's content revision.
    key: (usize, u8, u32, u32, usize, usize, u64, u32),
    /// By frame: (one of the table's own, its cycle or its `SPEC_HARMONICS` amplitudes), `None` until it is drawn.
    frames: Vec<Option<(bool, Vec<f32>)>>,
}

impl Kept {
    /// The kept frames of `bank` at `size` in `view`; all of them are read again when the key moved on.
    fn of(&mut self, e: &BassSynthEngine, bank: usize, size: (f32, f32), view: WtView) {
        let count = e.wavetable_frames(bank).max(1);
        let keys = e.wt_doc_keys();
        let mut kh = 0xcbf2_9ce4_8422_2325_u64;
        for &k in keys.iter() {
            kh = (kh ^ k as u64).wrapping_mul(0x0100_0000_01b3);
        }
        let key = (
            bank,
            view as u8,
            size.0.to_bits(),
            size.1.to_bits(),
            count,
            e.wt_lib.real_frames(bank),
            kh ^ keys.len() as u64,
            e.wt_lib.content_rev(),
        );
        if key != self.key {
            self.key = key;
            self.frames.clear();
            self.frames.resize_with(count, || None);
        }
    }
}

/// The 3D views of bank `bank` at WT POS `pos`: the floor, the frames back to front, the current frame last
/// (its harmonics as stems in the spectrum view) and its mark on the frame axis. What each frame draws is read
/// from `kept`, which reads a frame the first time it is drawn.
#[allow(clippy::too_many_arguments)]
pub(super) fn frames(
    e: &BassSynthEngine,
    bank: usize,
    pos: f32,
    size: (f32, f32),
    view: WtView,
    o: &mut Out,
    kept: &mut Kept,
) {
    kept.of(e, bank, size, view);
    let count = e.wavetable_frames(bank).max(1);
    let keys = e.wt_doc_keys();
    let (cur, list) = if bank == crate::wavetable::NUM_WT_BANKS && keys.len() == count {
        wt_draw_frames_keyed(count, keys, pos)
    } else {
        wt_draw_frames(count, e.wt_lib.real_frames(bank), pos)
    };
    let st = Stack::new(size.0, size.1);
    let depth = |f: usize| if count > 1 { f as f32 / (count - 1) as f32 } else { 0.0 };
    for u in [0.0, 1.0] {
        let (a, b) = (st.at(0.0, u, -1.0), st.at(1.0, u, -1.0));
        o.put(Shape::Line, [a.0, a.1, b.0, b.1], Style::WtGrid, 1.0);
    }
    let levels = view == WtView::Spectrum;
    let n = points(st.ww, PX_PER_POINT_3D, POINTS_3D);
    for &(f, own) in &list {
        if kept.frames[f].is_none() {
            let vals = if levels {
                let mut a = vec![0.0; SPEC_HARMONICS];
                frame_spectrum(e, bank, f, &mut a);
                a
            } else {
                let mut cyc = vec![0.0; n];
                e.get_wavetable_preview(bank, f, &mut cyc);
                cyc
            };
            kept.frames[f] = Some((own, vals));
        }
    }
    // The spectrum's floor stands for the dB below the loudest harmonic of the frames drawn.
    let peak = if levels {
        list.iter()
            .filter_map(|&(f, _)| kept.frames[f].as_ref())
            .flat_map(|t| t.1.iter())
            .fold(1e-9_f32, |m, &v| m.max(v))
    } else {
        1.0
    };
    let level = |a: f32| (1.0 + 20.0 * (a / peak).max(1e-9).log10() / SPEC_DB).clamp(0.0, 1.0);
    let draw = |o: &mut Out, vals: &[f32], t: f32, style: Style, lvl: f32| {
        if levels {
            let pts: Vec<(f32, f32)> = vals
                .iter()
                .enumerate()
                .map(|(h, &v)| st.at(t, spectrum_u(h + 1), 2.0 * level(v) - 1.0))
                .collect();
            poly(o, &pts, style, lvl);
        } else {
            st.cycle(o, vals, t, style, lvl);
        }
    };
    for &(f, own) in list.iter().rev().filter(|tr| tr.0 != cur) {
        let t = depth(f);
        let (style, lvl) = if own {
            (Style::WtFrame, OWN_FRONT + (OWN_BACK - OWN_FRONT) * t)
        } else {
            (Style::WtMorph, MORPH_LEVEL)
        };
        if let Some((_, vals)) = kept.frames[f].as_ref() {
            draw(o, vals, t, style, lvl);
        }
    }
    let t = depth(cur);
    if let Some((_, vals)) = kept.frames.get(cur).and_then(|f| f.as_ref()) {
        draw(o, vals, t, Style::WtCurrent, 1.0);
        if levels {
            // A stem per harmonic above the floor: what the levelled values keep
            for (h, &v) in vals.iter().enumerate().filter(|(_, v)| level(**v) > 0.0) {
                let (a, b) = (
                    st.at(t, spectrum_u(h + 1), -1.0),
                    st.at(t, spectrum_u(h + 1), 2.0 * level(v) - 1.0),
                );
                o.put(Shape::Line, [a.0, a.1, b.0, b.1], Style::WtCurrent, 1.0);
            }
        }
    }
    let m = st.at(t, 0.0, -1.0);
    o.put(Shape::Dot, [m.0, m.1, MARK_R, 0.0], Style::WtCurrent, 1.0);
}

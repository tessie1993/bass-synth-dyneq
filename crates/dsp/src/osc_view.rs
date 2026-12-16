//! Oscillator display of the Sample, Granular and Spectral modes and the multisample envelope graph, as display
//! lists the web shell paints, plus the pointer gestures on them: marker drags, zoom and pan, envelope handles.
//! Positions on the display are fractions of the sample (0..1); pointer input is in the display's own pixels.

use crate::math::fft_in_place;
use crate::osc::{OscMode, OscParams, SampleLoop, SCAN_LOOP_START_SPAN};
use crate::osc_panel::{ms_id, osc_id, smp_id};
use crate::param_meta::{from_norm, meta, to_norm};
use crate::{BassSynthEngine, OSC_TELE_BASE, OSC_TELE_GRAINS, TELEMETRY_LEN};

mod harm;
mod wt;
mod wte;
pub mod wte_formula;
#[cfg(test)]
mod wte_tests;
mod wte_view;
pub use harm::{
    table_harmonics, HarmEdit, HarmOp, Row as HarmRow, HARM_BINS, HARM_FRAMES, HARM_FRAME_KINDS, HARM_MENU, HARM_OPS,
    HARM_SAVE_LEN,
};
pub use wt::{
    frame_harmonics, frame_spectrum, spectrum_u, wt_draw_frames, wt_draw_frames_keyed, WtView, SPEC_HARMONICS, WT_VIEWS,
};
pub use wte::{
    doc_floats, doc_keys, doc_text, Brush as WteBrush, Mask as WteMask, Row as WteRow, WtEdit, WteOp, GRID_STEPS,
    WTE_BINS, WTE_CYCLE, WTE_FRAME_KINDS, WTE_GROUPS, WTE_MAX_FRAMES, WTE_OPS, WTE_TEXTS, ZOOM_DEFAULT,
};
pub use wte_formula::{CompiledFormula, FormulaPreset, FormulaVars, FORMULA_PRESETS};
pub use wte_view::{level_at, level_pos, DB_RANGE, HOLD_MS};

/// Floats per display item: shape, x0, y0, x1, y1, style, level.
pub const ITEM_FLOATS: usize = 7;

/// RECT: corners (x0, y0) and (x1, y1). LINE: from (x0, y0) to (x1, y1). DOT: centre (x0, y0), radius x1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Shape {
    Rect = 0,
    Line = 1,
    Dot = 2,
}
pub const SHAPES: [&str; 3] = ["RECT", "LINE", "DOT"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Style {
    Wave = 0,
    Outside = 1,
    Marker = 2,
    LoopMarker = 3,
    LoopBand = 4,
    Position = 5,
    Playhead = 6,
    Grain = 7,
    Spectrum = 8,
    EnvLine = 9,
    /// A handle that moves along both axes.
    Handle = 10,
    /// A handle that moves along the time axis only.
    HandleX = 11,
    EnvDisabled = 12,
    /// Wavetable display: the played cycle, the table's own frames, frames a morph made, the current frame, the
    /// floor and centre lines, the note-start phase.
    WtWave = 13,
    WtFrame = 14,
    WtMorph = 15,
    WtCurrent = 16,
    WtGrid = 17,
    WtPhase = 18,
    /// Harmonic editor: level bars, phase bars, the cursor.
    HarmLevel = 19,
    HarmPhase = 20,
    HarmCursor = 21,
}
pub const STYLES: [&str; 22] = [
    "WAVE",
    "OUTSIDE",
    "MARKER",
    "LOOP_MARKER",
    "LOOP_BAND",
    "POSITION",
    "PLAYHEAD",
    "GRAIN",
    "SPECTRUM",
    "ENV_LINE",
    "HANDLE",
    "HANDLE_X",
    "ENV_DISABLED",
    "WT_WAVE",
    "WT_FRAME",
    "WT_MORPH",
    "WT_CURRENT",
    "WT_GRID",
    "WT_PHASE",
    "HARM_LEVEL",
    "HARM_PHASE",
    "HARM_CURSOR",
];

/// Pointer phases the shell forwards.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Pointer {
    Down = 0,
    Move = 1,
    Up = 2,
    /// The reset gesture (double click / double tap).
    Reset = 3,
}
pub const POINTERS: [&str; 4] = ["DOWN", "MOVE", "UP", "RESET"];

impl Pointer {
    pub fn from_u32(v: u32) -> Self {
        match v {
            0 => Self::Down,
            2 => Self::Up,
            3 => Self::Reset,
            _ => Self::Move,
        }
    }
}

/// What a pointer event started: nothing, a view change (zoom, pan) or a param edit (one undo step).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Gesture {
    None = 0,
    View = 1,
    Edit = 2,
}
pub const GESTURES: [&str; 3] = ["NONE", "VIEW", "EDIT"];

/// Spectrogram analysis: frames across the sample, FFT size.
const SPEC_FRAMES: usize = 128;
const SPEC_N: usize = 512;
const SPEC_BINS: usize = SPEC_N / 2;
/// Columns and rows of the drawn spectrogram, and the dB range it shows.
const SPEC_COLS: usize = 64;
const SPEC_ROWS: usize = 40;
const SPEC_DB: f32 = 72.0;
/// Narrowest visible part of the sample and of the frequency axis.
const MIN_SPAN: f32 = 1.0 / 512.0;
const MIN_FREQ_SPAN: f32 = 1.0 / 16.0;
/// Zoom factor per display height dragged, per wheel unit.
const DRAG_ZOOM: f32 = 4.0;
const WHEEL_ZOOM: f32 = 0.002;
/// Marker grab distance as a part of the display width; envelope handle grab radius in px.
const GRAB: f32 = 0.03;
const HANDLE_GRAB: f32 = 10.0;
const HANDLE_R: f32 = 3.5;
/// Shortest region and loop the marker drags leave.
const MIN_REGION: f32 = 0.001;
/// Px a press on the wavetable display may move and still be a tap (which turns the view).
const TAP_SLOP: f32 = 6.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Drag {
    None,
    Marker(u32),
    Band {
        p0: f32,
        ls: f32,
        le: f32,
    },
    View {
        u0: f32,
        v0: f32,
        p0: f32,
        span: f32,
        f0: f32,
        fspan: f32,
    },
    WtPos {
        v0: f32,
        val: f32,
        /// Where the press was, in px, and whether it has moved past `TAP_SLOP` (a drag, not a tap).
        at: (f32, f32),
        moved: bool,
    },
    Env {
        handle: usize,
        x0: f32,
        seg: f32,
    },
}

#[derive(Clone, Debug, Default)]
struct SourceCache {
    key: (usize, usize, usize),
    peak: f32,
    /// SPEC_FRAMES x SPEC_BINS levels 0..1, empty until a spectral view asks.
    spec: Vec<f32>,
}

/// Zoom, pan and gesture state of one oscillator display (kept by the host per oscillator).
#[derive(Clone, Debug)]
pub struct OscDisplay {
    /// Visible part of the sample.
    pub lo: f32,
    pub hi: f32,
    /// Visible part of the spectral frequency axis (log scale, 0 lowest bin .. 1 highest).
    pub f_lo: f32,
    pub f_hi: f32,
    /// What the wavetable display shows.
    pub wt: WtView,
    drag: Drag,
    cache: SourceCache,
    /// What the wavetable stack drew, kept until what it shows changes.
    stack: wt::Kept,
}

impl Default for OscDisplay {
    fn default() -> Self {
        Self {
            lo: 0.0,
            hi: 1.0,
            f_lo: 0.0,
            f_hi: 1.0,
            wt: WtView::Wave,
            drag: Drag::None,
            cache: SourceCache::default(),
            stack: wt::Kept::default(),
        }
    }
}

struct Out<'a> {
    buf: &'a mut [f32],
    n: usize,
}

impl Out<'_> {
    fn put(&mut self, shape: Shape, a: [f32; 4], style: Style, level: f32) {
        if let Some(o) = self.buf.get_mut(self.n * ITEM_FLOATS..(self.n + 1) * ITEM_FLOATS) {
            o.copy_from_slice(&[shape as u8 as f32, a[0], a[1], a[2], a[3], style as u8 as f32, level]);
            self.n += 1;
        }
    }
    fn vline(&mut self, x: f32, h: f32, style: Style) {
        self.put(Shape::Line, [x, 0.0, x, h], style, 1.0);
    }
}

fn markers_loop(p: &OscParams) -> bool {
    matches!(
        p.smp_loop,
        SampleLoop::Forward | SampleLoop::Reverse | SampleLoop::PingPong
    )
}

fn sample_based(mode: OscMode) -> bool {
    matches!(mode, OscMode::Sample | OscMode::Granular | OscMode::Spectral)
}

/// Where the position knob puts the playhead (or the loop start) when the sample does not scan by itself.
fn position(p: &OscParams) -> Option<f32> {
    match (p.mode, p.smp_loop) {
        (OscMode::Sample, SampleLoop::Scan) => Some(p.wt_pos * SCAN_LOOP_START_SPAN),
        (OscMode::Granular | OscMode::Spectral, SampleLoop::Scan) => {
            Some(p.smp_start + p.wt_pos.clamp(0.0, 1.0) * (p.smp_end - p.smp_start))
        }
        _ => None,
    }
}

impl OscDisplay {
    /// The display of oscillator `osc` as a page opens: OSC A shows its frames, the others their cycle.
    pub fn for_osc(osc: usize) -> Self {
        let wt = if osc == 0 { WtView::Frames } else { WtView::Wave };
        Self { wt, ..Self::default() }
    }

    /// The wavetable display of oscillator `osc` in its view (`wt`) for a `w` x `h` canvas into `out`
    /// (`ITEM_FLOATS` per item); returns the item count. Empty outside the Wavetable mode.
    pub fn wt_view(&mut self, e: &BassSynthEngine, osc: usize, w: f32, h: f32, out: &mut [f32]) -> usize {
        let Some(p) = e.params.osc_params.get(osc) else {
            return 0;
        };
        if p.mode != OscMode::Wavetable || !(w >= 1.0 && h >= 1.0) {
            return 0;
        }
        let mut o = Out { buf: out, n: 0 };
        match self.wt {
            WtView::Wave => wt::wave(e, osc, w, h, &mut o),
            view => wt::frames(e, p.bank, p.wt_pos, (w, h), view, &mut o, &mut self.stack),
        }
        o.n
    }

    fn span(&self) -> f32 {
        (self.hi - self.lo).max(MIN_SPAN)
    }

    fn x_of(&self, p: f32, w: f32) -> f32 {
        (p - self.lo) / self.span() * w
    }

    fn p_of(&self, u: f32) -> f32 {
        self.lo + u * self.span()
    }

    fn set_window(&mut self, lo: f32, span: f32) {
        let span = span.clamp(MIN_SPAN, 1.0);
        self.lo = lo.clamp(0.0, 1.0 - span);
        self.hi = self.lo + span;
    }

    fn set_freq_window(&mut self, lo: f32, span: f32) {
        let span = span.clamp(MIN_FREQ_SPAN, 1.0);
        self.f_lo = lo.clamp(0.0, 1.0 - span);
        self.f_hi = self.f_lo + span;
    }

    fn refresh_cache(&mut self, buf: &[f32], bank: usize, spectral: bool) {
        let key = (bank, buf.len(), buf.as_ptr() as usize);
        if self.cache.key != key || self.cache.peak <= 0.0 {
            let peak = buf.iter().fold(0.0_f32, |m, v| m.max(v.abs()));
            self.cache = SourceCache {
                key,
                peak: peak.max(1e-6),
                spec: Vec::new(),
            };
        }
        if spectral && self.cache.spec.is_empty() {
            self.cache.spec = spectrogram(buf);
        }
    }

    /// The display of oscillator `osc` for a `w` x `h` canvas into `out` (`ITEM_FLOATS` per item); returns the
    /// item count. Empty outside the Sample, Granular and Spectral modes.
    pub fn view(&mut self, e: &BassSynthEngine, osc: usize, w: f32, h: f32, out: &mut [f32]) -> usize {
        let Some(p) = e.params.osc_params.get(osc).copied() else {
            return 0;
        };
        if !sample_based(p.mode) {
            return 0;
        }
        let lib = &e.sample_lib;
        let bank = p.bank % lib.samples.len();
        let buf = &lib.samples[bank];
        if buf.is_empty() {
            return 0;
        }
        self.refresh_cache(buf, bank, p.mode == OscMode::Spectral);
        let mut o = Out { buf: out, n: 0 };
        if p.mode == OscMode::Spectral {
            self.draw_spectrum(w, h, &mut o);
        } else {
            self.draw_wave(buf, w, h, &mut o);
        }
        let (start, end) = (p.smp_start.min(p.smp_end), p.smp_start.max(p.smp_end));
        let xs = self.x_of(start, w);
        let xe = self.x_of(end, w);
        if xs > 0.0 {
            o.put(Shape::Rect, [0.0, 0.0, xs.min(w), h], Style::Outside, 1.0);
        }
        if xe < w {
            o.put(Shape::Rect, [xe.max(0.0), 0.0, w, h], Style::Outside, 1.0);
        }
        if markers_loop(&p) {
            let (xl, xr) = (self.x_of(p.smp_loop_start, w), self.x_of(p.smp_loop_end, w));
            o.put(Shape::Rect, [xl, 0.0, xr, h], Style::LoopBand, 1.0);
            o.vline(xl, h, Style::LoopMarker);
            o.vline(xr, h, Style::LoopMarker);
        }
        o.vline(xs, h, Style::Marker);
        o.vline(xe, h, Style::Marker);
        if let Some(pos) = position(&p) {
            o.vline(self.x_of(pos, w), h, Style::Position);
        }
        let mut t = vec![0.0; TELEMETRY_LEN];
        e.write_telemetry(&mut t);
        let head = t[OSC_TELE_BASE + osc];
        if head >= 0.0 {
            o.vline(self.x_of(head, w), h, Style::Playhead);
        }
        let g0 = OSC_TELE_BASE + 3 + osc * OSC_TELE_GRAINS;
        if p.mode == OscMode::Granular {
            for (i, &g) in t[g0..g0 + OSC_TELE_GRAINS]
                .iter()
                .enumerate()
                .filter(|(_, g)| **g >= 0.0)
            {
                let y = h * (i as f32 + 1.0) / (OSC_TELE_GRAINS as f32 + 1.0);
                o.put(Shape::Dot, [self.x_of(g, w), y, HANDLE_R, 0.0], Style::Grain, 1.0);
            }
        }
        o.n
    }

    fn draw_wave(&self, buf: &[f32], w: f32, h: f32, o: &mut Out) {
        let cols = (w.round() as usize).clamp(1, 1024);
        let len = buf.len();
        let gain = 0.45 * h / self.cache.peak;
        let mid = 0.5 * h;
        for c in 0..cols {
            let p0 = self.p_of(c as f32 / cols as f32);
            let p1 = self.p_of((c + 1) as f32 / cols as f32);
            let i0 = ((p0 * len as f32) as usize).min(len - 1);
            let i1 = ((p1 * len as f32) as usize).clamp(i0 + 1, len);
            let (lo, hi) = buf[i0..i1]
                .iter()
                .fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
            let x = c as f32 * w / cols as f32;
            let top = mid - hi * gain;
            let bottom = (mid - lo * gain).max(top + 1.0);
            o.put(
                Shape::Rect,
                [x, top, x + (w / cols as f32).max(1.0), bottom],
                Style::Wave,
                1.0,
            );
        }
    }

    fn draw_spectrum(&self, w: f32, h: f32, o: &mut Out) {
        let spec = &self.cache.spec;
        let cw = w / SPEC_COLS as f32;
        let rh = h / SPEC_ROWS as f32;
        let top_bin = (SPEC_BINS - 1) as f32;
        for c in 0..SPEC_COLS {
            let p = self.p_of((c as f32 + 0.5) / SPEC_COLS as f32);
            let f = ((p * (SPEC_FRAMES - 1) as f32).round() as usize).min(SPEC_FRAMES - 1);
            for r in 0..SPEC_ROWS {
                let t = self.f_lo + (self.f_hi - self.f_lo) * (r as f32 + 0.5) / SPEC_ROWS as f32;
                let bin = (top_bin.powf(t).round() as usize).clamp(1, SPEC_BINS - 1);
                let level = spec[f * SPEC_BINS + bin];
                if level > 0.05 {
                    let y = h - (r + 1) as f32 * rh;
                    o.put(
                        Shape::Rect,
                        [c as f32 * cw, y, (c + 1) as f32 * cw, y + rh],
                        Style::Spectrum,
                        level,
                    );
                }
            }
        }
    }

    /// A pointer event at (`x`, `y`) on a `w` x `h` display of oscillator `osc`: the gesture it starts and the
    /// param changes it makes, appended to `edits` as (id, value).
    pub fn pointer(
        &mut self,
        e: &BassSynthEngine,
        osc: usize,
        phase: Pointer,
        xy: (f32, f32),
        size: (f32, f32),
        edits: &mut Vec<(u32, f32)>,
    ) -> Gesture {
        let Some(p) = e.params.osc_params.get(osc).copied() else {
            return Gesture::None;
        };
        let u = (xy.0 / size.0.max(1.0)).clamp(0.0, 1.0);
        let v = (xy.1 / size.1.max(1.0)).clamp(0.0, 1.0);
        match phase {
            Pointer::Down => self.down(&p, osc, (u, v), xy),
            Pointer::Move => {
                if let Drag::WtPos { at, moved, .. } = &mut self.drag {
                    *moved = *moved || (xy.0 - at.0).hypot(xy.1 - at.1) > TAP_SLOP;
                    if !*moved {
                        return Gesture::None;
                    }
                }
                self.drag_to(&p, osc, u, v, edits);
                Gesture::None
            }
            Pointer::Up => {
                let tap = matches!(self.drag, Drag::WtPos { moved: false, .. });
                self.drag = Drag::None;
                if tap {
                    self.wt = self.wt.next();
                    return Gesture::View;
                }
                Gesture::None
            }
            Pointer::Reset => self.reset(&p, osc, u, edits),
        }
    }

    fn down(&mut self, p: &OscParams, osc: usize, (u, v): (f32, f32), at: (f32, f32)) -> Gesture {
        if p.mode == OscMode::Wavetable {
            self.drag = Drag::WtPos {
                v0: v,
                val: p.wt_pos,
                at,
                moved: false,
            };
            return Gesture::Edit;
        }
        if !sample_based(p.mode) {
            return Gesture::None;
        }
        let at = self.p_of(u);
        let tol = GRAB * self.span();
        let mut marks = vec![(smp_id(osc, 0), p.smp_start), (smp_id(osc, 1), p.smp_end)];
        if markers_loop(p) {
            marks.push((smp_id(osc, 3), p.smp_loop_start));
            marks.push((smp_id(osc, 4), p.smp_loop_end));
        }
        let near = marks
            .iter()
            .map(|&(id, m)| (id, (m - at).abs()))
            .filter(|m| m.1 <= tol)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((id, _)) = near {
            self.drag = Drag::Marker(id);
            return Gesture::Edit;
        }
        if markers_loop(p) && at > p.smp_loop_start && at < p.smp_loop_end {
            self.drag = Drag::Band {
                p0: at,
                ls: p.smp_loop_start,
                le: p.smp_loop_end,
            };
            return Gesture::Edit;
        }
        self.drag = Drag::View {
            u0: u,
            v0: v,
            p0: at,
            span: self.span(),
            f0: self.f_lo,
            fspan: self.f_hi - self.f_lo,
        };
        Gesture::View
    }

    fn drag_to(&mut self, p: &OscParams, osc: usize, u: f32, v: f32, edits: &mut Vec<(u32, f32)>) {
        let at = self.p_of(u).clamp(0.0, 1.0);
        match self.drag {
            Drag::None | Drag::Env { .. } => {}
            Drag::WtPos { v0, val, .. } => edits.push((osc_id(osc, 6), (val + v0 - v).clamp(0.0, 1.0))),
            Drag::Marker(id) => {
                let k = id - smp_id(osc, 0);
                let value = match k {
                    0 => at.min(p.smp_end - MIN_REGION),
                    1 => at.max(p.smp_start + MIN_REGION),
                    3 => at.clamp(p.smp_start, p.smp_loop_end - MIN_REGION),
                    _ => at.clamp(p.smp_loop_start + MIN_REGION, p.smp_end),
                };
                edits.push((id, value.clamp(0.0, 1.0)));
            }
            Drag::Band { p0, ls, le } => {
                let d = (at - p0).clamp(p.smp_start - ls, p.smp_end - le);
                edits.push((smp_id(osc, 3), ls + d));
                edits.push((smp_id(osc, 4), le + d));
            }
            Drag::View {
                u0,
                v0,
                p0,
                span,
                f0,
                fspan,
            } => {
                let zoom = 2.0_f32.powf((v - v0) * DRAG_ZOOM);
                if p.mode == OscMode::Spectral {
                    let anchor = f0 + (1.0 - v0) * fspan;
                    let fs = (fspan * zoom).clamp(MIN_FREQ_SPAN, 1.0);
                    self.set_freq_window(anchor - (1.0 - v0) * fs, fs);
                    self.set_window(p0 - u * span, span);
                } else {
                    let s = (span * zoom).clamp(MIN_SPAN, 1.0);
                    self.set_window(p0 - u0 * s - (u - u0) * s, s);
                }
            }
        }
    }

    fn reset(&mut self, p: &OscParams, osc: usize, u: f32, edits: &mut Vec<(u32, f32)>) -> Gesture {
        self.drag = Drag::None;
        let at = self.p_of(u);
        if markers_loop(p) && at > p.smp_loop_start && at < p.smp_loop_end {
            edits.push((smp_id(osc, 3), p.smp_start));
            edits.push((smp_id(osc, 4), p.smp_end));
            return Gesture::Edit;
        }
        self.set_window(0.0, 1.0);
        self.set_freq_window(0.0, 1.0);
        Gesture::View
    }

    /// A wheel turn of `dy` at `x` on a display `w` px wide: zooms the time axis around the point under the
    /// pointer.
    pub fn wheel(&mut self, x: f32, w: f32, dy: f32) {
        let u = (x / w.max(1.0)).clamp(0.0, 1.0);
        let at = self.p_of(u);
        let s = (self.span() * 2.0_f32.powf(dy * WHEEL_ZOOM)).clamp(MIN_SPAN, 1.0);
        self.set_window(at - u * s, s);
    }

    /// The multisample envelope graph of oscillator `osc` for a `w` x `h` canvas into `out`; returns the item
    /// count.
    pub fn env_view(&self, e: &BassSynthEngine, osc: usize, w: f32, h: f32, out: &mut [f32]) -> usize {
        let g = EnvGraph::new(e, osc, w, h);
        let mut o = Out { buf: out, n: 0 };
        let line = if g.enabled { Style::EnvLine } else { Style::EnvDisabled };
        for s in g.pts.windows(2) {
            o.put(Shape::Line, [s[0].0, s[0].1, s[1].0, s[1].1], line, 1.0);
        }
        if g.enabled {
            for hd in &g.handles {
                let (x, y) = g.pts[hd.point];
                let style = if hd.level.is_some() {
                    Style::Handle
                } else {
                    Style::HandleX
                };
                o.put(Shape::Dot, [x, y, HANDLE_R, 0.0], style, 1.0);
            }
        }
        o.n
    }

    /// A pointer event on the envelope graph (see `pointer`).
    pub fn env_pointer(
        &mut self,
        e: &BassSynthEngine,
        osc: usize,
        phase: Pointer,
        xy: (f32, f32),
        size: (f32, f32),
        edits: &mut Vec<(u32, f32)>,
    ) -> Gesture {
        let g = EnvGraph::new(e, osc, size.0, size.1);
        match phase {
            Pointer::Down => {
                if !g.enabled {
                    return Gesture::None;
                }
                let hit = g
                    .handles
                    .iter()
                    .enumerate()
                    .map(|(i, hd)| (i, (g.pts[hd.point].0 - xy.0).hypot(g.pts[hd.point].1 - xy.1)))
                    .filter(|d| d.1 <= HANDLE_GRAB)
                    .min_by(|a, b| a.1.total_cmp(&b.1));
                let Some((i, _)) = hit else { return Gesture::None };
                self.drag = Drag::Env {
                    handle: i,
                    x0: g.pts[g.handles[i].point - 1].0,
                    seg: g.seg,
                };
                Gesture::Edit
            }
            Pointer::Move => {
                if let Drag::Env { handle, x0, seg } = self.drag {
                    let hd = &g.handles[handle];
                    if let Some(m) = meta(hd.time) {
                        edits.push((hd.time, from_norm(m, (xy.0 - x0) / seg)));
                    }
                    if let Some(id) = hd.level {
                        edits.push((id, ((g.bottom - xy.1) / (g.bottom - g.top)).clamp(0.0, 1.0)));
                    }
                }
                Gesture::None
            }
            Pointer::Up | Pointer::Reset => {
                self.drag = Drag::None;
                Gesture::None
            }
        }
    }
}

struct EnvHandle {
    /// Index of the graph point the handle sits on.
    point: usize,
    /// Time param it sets from its distance to the previous point.
    time: u32,
    /// Level param it sets from its height.
    level: Option<u32>,
}

/// Envelope graph layout: delay, attack, hold, decay, a fixed sustain stretch, release; each time stage takes
/// up to `seg` px at its knob's full travel.
struct EnvGraph {
    pts: Vec<(f32, f32)>,
    handles: Vec<EnvHandle>,
    seg: f32,
    top: f32,
    bottom: f32,
    enabled: bool,
}

const ENV_PAD: f32 = 6.0;
const SUSTAIN_SEGS: f32 = 0.5;

impl EnvGraph {
    fn new(e: &BassSynthEngine, osc: usize, w: f32, h: f32) -> Self {
        let norm = |k: u32| meta(ms_id(osc, k)).map_or(0.0, |m| to_norm(m, e.get_param(ms_id(osc, k))));
        let synced = e.get_param(ms_id(osc, 2)) >= 0.5;
        let seg = ((w - 2.0 * ENV_PAD) / (5.0 + SUSTAIN_SEGS)).max(1.0);
        let (top, bottom) = (ENV_PAD, (h - ENV_PAD).max(ENV_PAD + 1.0));
        let sustain = e.get_param(ms_id(osc, 7)).clamp(0.0, 1.0);
        let ys = bottom - sustain * (bottom - top);
        let mut x = ENV_PAD;
        let mut pts = vec![(x, bottom)];
        let mut handles = Vec::new();
        let delay = (!synced).then_some((1, bottom, None));
        let stages = [
            (4, top, None),
            (5, top, None),
            (6, ys, Some(ms_id(osc, 7))),
            (0, ys, None),
            (8, bottom, None),
        ];
        for (k, y, level) in delay.into_iter().chain(stages) {
            if k == 0 {
                x += SUSTAIN_SEGS * seg;
                pts.push((x, y));
                continue;
            }
            x += norm(k) * seg;
            pts.push((x, y));
            handles.push(EnvHandle {
                point: pts.len() - 1,
                time: ms_id(osc, k),
                level,
            });
        }
        Self {
            pts,
            handles,
            seg,
            top,
            bottom,
            enabled: e.get_param(ms_id(osc, 0)) >= 0.5,
        }
    }
}

/// Levels 0..1 (`SPEC_DB` below the loudest bin) of `SPEC_FRAMES` Hann-windowed FFT frames across `buf`.
fn spectrogram(buf: &[f32]) -> Vec<f32> {
    let mut out = vec![0.0; SPEC_FRAMES * SPEC_BINS];
    let (mut re, mut im) = (vec![0.0; SPEC_N], vec![0.0; SPEC_N]);
    let win: Vec<f32> = (0..SPEC_N)
        .map(|i| 0.5 - 0.5 * (core::f32::consts::TAU * i as f32 / SPEC_N as f32).cos())
        .collect();
    let len = buf.len();
    for f in 0..SPEC_FRAMES {
        let centre = f * len.saturating_sub(1) / (SPEC_FRAMES - 1);
        let first = centre as isize - (SPEC_N / 2) as isize;
        for i in 0..SPEC_N {
            let at = first + i as isize;
            re[i] = if at >= 0 && (at as usize) < len {
                buf[at as usize] * win[i]
            } else {
                0.0
            };
            im[i] = 0.0;
        }
        fft_in_place(&mut re, &mut im, false);
        for b in 0..SPEC_BINS {
            out[f * SPEC_BINS + b] = re[b].hypot(im[b]);
        }
    }
    let peak = out.iter().fold(1e-9_f32, |m, v| m.max(*v));
    for v in &mut out {
        *v = (1.0 + 20.0 * (*v / peak).max(1e-9).log10() / SPEC_DB).clamp(0.0, 1.0);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::osc_panel::panel_id;

    const W: f32 = 240.0;
    const H: f32 = 104.0;

    fn engine(mode: f32) -> BassSynthEngine {
        let mut e = BassSynthEngine::new(48_000.0);
        e.set_param(osc_id(0, 0), 1.0);
        e.set_param(osc_id(0, 1), mode);
        e
    }

    fn items(d: &mut OscDisplay, e: &BassSynthEngine) -> Vec<[f32; ITEM_FLOATS]> {
        let mut buf = vec![0.0; 8192 * ITEM_FLOATS];
        let n = d.view(e, 0, W, H, &mut buf);
        buf.chunks(ITEM_FLOATS).take(n).map(|c| c.try_into().unwrap()).collect()
    }

    fn of(it: &[[f32; ITEM_FLOATS]], style: Style) -> Vec<[f32; ITEM_FLOATS]> {
        it.iter().filter(|i| i[5] == style as u8 as f32).copied().collect()
    }

    fn drag(
        d: &mut OscDisplay,
        e: &mut BassSynthEngine,
        from: (f32, f32),
        to: (f32, f32),
    ) -> (Gesture, Vec<(u32, f32)>) {
        let mut edits = Vec::new();
        let g = d.pointer(e, 0, Pointer::Down, from, (W, H), &mut edits);
        d.pointer(e, 0, Pointer::Move, to, (W, H), &mut edits);
        d.pointer(e, 0, Pointer::Up, to, (W, H), &mut edits);
        for &(id, v) in &edits {
            e.set_param(id, v);
        }
        (g, edits)
    }

    #[test]
    fn display_draws_played_sample_not_wavetable_frame() {
        let mut e = engine(1.0);
        for bank in [0.0, 1.0] {
            e.set_param(osc_id(0, 2), bank);
            let mut d = OscDisplay::default();
            let wave = of(&items(&mut d, &e), Style::Wave);
            assert_eq!(wave.len(), W as usize);
            // Each column spans the min..max of its own slice of the played buffer, scaled to its peak
            let buf = &e.sample_lib.samples[bank as usize];
            let peak = buf.iter().fold(0.0_f32, |m, v| m.max(v.abs()));
            let (mid, gain) = (0.5 * H, 0.45 * H / peak);
            for (c, col) in wave.iter().enumerate() {
                let (i0, i1) = (c * buf.len() / W as usize, (c + 1) * buf.len() / W as usize);
                let (lo, hi) = buf[i0..i1]
                    .iter()
                    .fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
                let top = mid - hi * gain;
                assert!(
                    (col[2] - top).abs() < 1e-3,
                    "bank {bank} column {c} top {} vs {top}",
                    col[2]
                );
                assert!(
                    (col[4] - (mid - lo * gain).max(top + 1.0)).abs() < 1e-3,
                    "bank {bank} column {c} bottom"
                );
            }
            let reach = wave
                .iter()
                .map(|c| (mid - c[2]).max(c[4] - mid))
                .fold(0.0_f32, f32::max);
            // A negative peak's column keeps its 1 px minimum height below the scale line
            assert!(
                reach >= 0.45 * H - 1e-3 && reach <= 0.45 * H + 1.0 + 1e-3,
                "the loudest column reaches the scale: {reach}"
            );
        }
        assert_eq!(
            items(&mut OscDisplay::default(), &engine(0.0)).len(),
            0,
            "wavetable mode draws its own frame"
        );
    }

    #[test]
    fn markers_follow_start_end_and_loop_params() {
        let mut e = engine(1.0);
        e.set_param(smp_id(0, 2), 0.0);
        e.set_param(smp_id(0, 0), 0.25);
        e.set_param(smp_id(0, 1), 0.75);
        let mut d = OscDisplay::default();
        let it = items(&mut d, &e);
        let xs: Vec<f32> = of(&it, Style::Marker).iter().map(|m| m[1]).collect();
        assert_eq!(xs, [60.0, 180.0]);
        assert!(of(&it, Style::LoopMarker).is_empty());
        e.set_param(smp_id(0, 2), 2.0);
        e.set_param(smp_id(0, 3), 0.5);
        let it = items(&mut d, &e);
        assert_eq!(of(&it, Style::LoopMarker).len(), 2);
        assert_eq!(of(&it, Style::LoopMarker)[0][1], 120.0);
        assert_eq!(of(&it, Style::Outside).len(), 2);
    }

    #[test]
    fn manual_position_line_follows_the_position_knob_inside_the_region() {
        let mut e = engine(2.0);
        e.set_param(smp_id(0, 2), 0.0);
        e.set_param(smp_id(0, 0), 0.5);
        e.set_param(osc_id(0, 6), 0.5);
        let it = items(&mut OscDisplay::default(), &e);
        assert_eq!(of(&it, Style::Position)[0][1], 0.75 * W);
        e.set_param(smp_id(0, 2), 2.0);
        assert!(of(&items(&mut OscDisplay::default(), &e), Style::Position).is_empty());
    }

    #[test]
    fn display_lists_active_grain_positions_and_the_playhead() {
        let mut e = engine(2.0);
        e.set_param(smp_id(0, 2), 2.0);
        e.set_param(panel_id(0, 8), 120.0);
        e.note_on(48, 1.0);
        let (mut l, mut r) = (vec![0.0; 2048], vec![0.0; 2048]);
        e.process_block(&mut l, &mut r);
        e.process_block(&mut l, &mut r);
        let it = items(&mut OscDisplay::default(), &e);
        assert!(of(&it, Style::Grain).len() >= 2);
        assert_eq!(of(&it, Style::Playhead).len(), 1);
    }

    #[test]
    fn spectral_display_comes_from_analysis() {
        let mut e = engine(3.0);
        e.set_param(osc_id(0, 2), 1.0);
        let mut d = OscDisplay::default();
        let spec = of(&items(&mut d, &e), Style::Spectrum);
        assert!(spec.len() > 50);
        assert!(spec.iter().all(|s| s[6] > 0.0 && s[6] <= 1.0));
        let low = spec.iter().filter(|s| s[2] > 0.5 * H).map(|s| s[6]).sum::<f32>();
        let high = spec.iter().filter(|s| s[2] < 0.25 * H).map(|s| s[6]).sum::<f32>();
        assert!(low > high, "a bass sample is louder low ({low}) than high ({high})");
        assert!(of(&items(&mut d, &e), Style::Wave).is_empty());
    }

    #[test]
    fn spectrum_follows_the_sample_a_silent_one_shows_nothing() {
        let mut e = engine(3.0);
        e.load_user_sample(0, &vec![0.0; 4096], 1.0);
        e.set_param(osc_id(0, 2), 4.0);
        assert!(of(&items(&mut OscDisplay::default(), &e), Style::Spectrum).is_empty());
    }

    #[test]
    fn dragging_a_marker_moves_it_and_keeps_the_order() {
        let mut e = engine(1.0);
        let mut d = OscDisplay::default();
        let (g, edits) = drag(&mut d, &mut e, (1.0, 50.0), (120.0, 50.0));
        assert_eq!(g, Gesture::Edit);
        assert_eq!(edits, [(smp_id(0, 0), 0.5)]);
        let (_, edits) = drag(&mut d, &mut e, (239.0, 50.0), (24.0, 50.0));
        assert_eq!(edits.len(), 1);
        assert!(
            (edits[0].1 - (0.5 + MIN_REGION)).abs() < 1e-6,
            "end stops past start: {edits:?}"
        );
    }

    #[test]
    fn marker_drag_between_loop_markers_moves_both() {
        let mut e = engine(1.0);
        e.set_param(smp_id(0, 2), 2.0);
        e.set_param(smp_id(0, 3), 0.25);
        e.set_param(smp_id(0, 4), 0.5);
        let mut d = OscDisplay::default();
        let (g, edits) = drag(&mut d, &mut e, (90.0, 50.0), (114.0, 50.0));
        assert_eq!(g, Gesture::Edit);
        assert_eq!(edits.len(), 2);
        assert!(
            (edits[0].1 - 0.35).abs() < 1e-5 && (edits[1].1 - 0.6).abs() < 1e-5,
            "{edits:?}"
        );
        let (_, edits) = drag(&mut d, &mut e, (114.0, 50.0), (239.0, 50.0));
        assert!(
            (edits[1].1 - 1.0).abs() < 1e-5 && (edits[0].1 - 0.75).abs() < 1e-5,
            "clamped to the region: {edits:?}"
        );
    }

    #[test]
    fn reset_gesture_sets_loop_to_region() {
        let mut e = engine(2.0);
        e.set_param(smp_id(0, 2), 4.0);
        e.set_param(smp_id(0, 0), 0.1);
        e.set_param(smp_id(0, 3), 0.3);
        e.set_param(smp_id(0, 4), 0.6);
        let mut d = OscDisplay::default();
        let mut edits = Vec::new();
        assert_eq!(
            d.pointer(&e, 0, Pointer::Reset, (100.0, 50.0), (W, H), &mut edits),
            Gesture::Edit
        );
        assert_eq!(edits, [(smp_id(0, 3), 0.1), (smp_id(0, 4), 1.0)]);
    }

    #[test]
    fn zoom_keeps_point_under_cursor() {
        let mut e = engine(1.0);
        let mut d = OscDisplay::default();
        let (g, edits) = drag(&mut d, &mut e, (60.0, 80.0), (60.0, 30.0));
        assert_eq!(g, Gesture::View);
        assert!(edits.is_empty());
        assert!(d.hi - d.lo < 0.5, "dragging up zooms in: {}..{}", d.lo, d.hi);
        assert!((d.p_of(0.25) - 0.25).abs() < 1e-5);
        d.wheel(180.0, W, -200.0);
        let before = d.p_of(0.75);
        d.wheel(180.0, W, 100.0);
        assert!((d.p_of(0.75) - before).abs() < 1e-4);
        let mut edits = Vec::new();
        d.pointer(&e, 0, Pointer::Reset, (10.0, 10.0), (W, H), &mut edits);
        assert_eq!((d.lo, d.hi), (0.0, 1.0));
    }

    #[test]
    fn spectral_vertical_drag_zooms_frequency() {
        let mut e = engine(3.0);
        let mut d = OscDisplay::default();
        drag(&mut d, &mut e, (120.0, 90.0), (120.0, 40.0));
        assert!(d.f_hi - d.f_lo < 0.5);
        assert_eq!((d.lo, d.hi), (0.0, 1.0));
    }

    #[test]
    fn wavetable_drag_scrubs_position() {
        let mut e = engine(0.0);
        e.set_param(osc_id(0, 6), 0.2);
        let mut d = OscDisplay::default();
        let (g, edits) = drag(&mut d, &mut e, (100.0, 80.0), (100.0, 28.0));
        assert_eq!(g, Gesture::Edit);
        assert!((edits[0].1 - 0.7).abs() < 1e-5, "{edits:?}");
    }

    fn wt_items(d: &mut OscDisplay, e: &BassSynthEngine, w: f32, h: f32) -> Vec<[f32; ITEM_FLOATS]> {
        let mut buf = vec![0.0; 32768 * ITEM_FLOATS];
        let n = d.wt_view(e, 0, w, h, &mut buf);
        buf.chunks(ITEM_FLOATS).take(n).map(|c| c.try_into().unwrap()).collect()
    }

    fn tap(d: &mut OscDisplay, e: &BassSynthEngine, from: (f32, f32), to: (f32, f32)) -> (Gesture, Vec<(u32, f32)>) {
        let mut edits = Vec::new();
        d.pointer(e, 0, Pointer::Down, from, (W, H), &mut edits);
        d.pointer(e, 0, Pointer::Move, to, (W, H), &mut edits);
        (d.pointer(e, 0, Pointer::Up, to, (W, H), &mut edits), edits)
    }

    /// Lowest and highest y of `items`.
    fn y_range(items: &[[f32; ITEM_FLOATS]]) -> (f32, f32) {
        items.iter().fold((f32::MAX, f32::MIN), |(lo, hi), i| {
            (lo.min(i[2]).min(i[4]), hi.max(i[2]).max(i[4]))
        })
    }

    fn morphed_engine(real: usize) -> BassSynthEngine {
        use crate::wavetable::{SizedTable, NUM_WT_BANKS, SIZED_OK, WT_MORPH_SPECTRAL};
        const CYCLE: usize = 2048;
        let pcm: Vec<f32> = (0..real * CYCLE)
            .map(|i| {
                let k = (i / CYCLE + 1) as f32;
                (core::f32::consts::TAU * k * (i % CYCLE) as f32 / CYCLE as f32).sin()
            })
            .collect();
        let mut e = engine(0.0);
        let t = SizedTable::build(&pcm, real, CYCLE, WT_MORPH_SPECTRAL).unwrap();
        assert_eq!(e.wt_lib.set_user_sized(1, &t), SIZED_OK);
        e.set_param(osc_id(0, 2), (NUM_WT_BANKS + 1) as f32);
        e
    }

    #[test]
    fn osc_a_opens_on_the_frames_and_the_others_on_the_cycle() {
        assert_eq!(OscDisplay::for_osc(0).wt, WtView::Frames);
        assert_eq!(OscDisplay::for_osc(1).wt, WtView::Wave);
        assert_eq!(OscDisplay::for_osc(2).wt, WtView::Wave);
        assert_eq!(WT_VIEWS.len(), WtView::Spectrum as usize + 1);
    }

    #[test]
    fn a_tap_turns_the_wavetable_view_and_a_drag_scrubs_without_turning_it() {
        let mut e = engine(0.0);
        e.set_param(osc_id(0, 6), 0.2);
        let mut d = OscDisplay::default();
        assert_eq!(tap(&mut d, &e, (100.0, 50.0), (100.0, 50.0)), (Gesture::View, vec![]));
        assert_eq!(d.wt, WtView::Frames);
        // A press that wanders less than the slop is still a tap and leaves WT POS alone
        assert_eq!(tap(&mut d, &e, (100.0, 50.0), (103.0, 46.0)), (Gesture::View, vec![]));
        assert_eq!(d.wt, WtView::Spectrum);
        tap(&mut d, &e, (100.0, 50.0), (100.0, 50.0));
        assert_eq!(d.wt, WtView::Wave);
        let (g, edits) = tap(&mut d, &e, (100.0, 80.0), (100.0, 28.0));
        assert_eq!(g, Gesture::None);
        assert_eq!(d.wt, WtView::Wave);
        assert!((edits[0].1 - 0.7).abs() < 1e-5, "{edits:?}");
        // The sample displays have no view to turn
        let mut s = OscDisplay::default();
        let mut e = engine(1.0);
        drag(&mut s, &mut e, (60.0, 50.0), (60.0, 50.0));
        assert_eq!(s.wt, WtView::Wave);
    }

    #[test]
    fn wavetable_display_is_drawn_only_in_wavetable_mode() {
        let e = engine(0.0);
        for view in [WtView::Wave, WtView::Frames] {
            let mut d = OscDisplay {
                wt: view,
                ..OscDisplay::default()
            };
            assert!(!wt_items(&mut d, &e, W, H).is_empty());
            assert!(wt_items(&mut d, &engine(1.0), W, H).is_empty());
            assert!(wt_items(&mut d, &e, 0.0, H).is_empty());
        }
    }

    #[test]
    fn the_2d_view_draws_the_played_cycle_across_the_canvas_and_the_note_start() {
        let mut e = engine(0.0);
        e.set_param(osc_id(0, 6), 0.5);
        let mut d = OscDisplay::default();
        for (w, h) in [(W, H), (520.0, 150.0)] {
            let it = wt_items(&mut d, &e, w, h);
            let wave = of(&it, Style::WtWave);
            assert_eq!(wave.len(), ((w - 12.0) / 2.0) as usize, "one segment per point, closed");
            assert_eq!(wave[0][1], 6.0);
            assert!((wave.last().unwrap()[3] - (w - 6.0)).abs() < 1e-3);
            assert_eq!(wave[0][2], wave.last().unwrap()[4], "the cycle closes on its start");
            let (lo, hi) = y_range(&wave);
            assert!(lo >= 0.0 && hi <= h && hi - lo > 0.3 * h, "{lo}..{hi} of {h}");
            let mut cyc = vec![0.0; wave.len()];
            e.osc_cycle_preview(0, &mut cyc);
            let amp = 0.42 * (h - 12.0);
            for (seg, s) in wave.iter().zip(&cyc) {
                assert!((seg[2] - (0.5 * h - s * amp)).abs() < 1e-3);
            }
            assert_eq!(of(&it, Style::WtPhase).len(), 1);
            assert_eq!(of(&it, Style::WtGrid).len(), 1);
        }
    }

    #[test]
    fn the_3d_view_stacks_every_frame_with_depth_that_follows_the_canvas() {
        let mut e = engine(0.0);
        e.set_param(osc_id(0, 6), 0.4);
        let mut d = OscDisplay::for_osc(0);
        let mut spans = Vec::new();
        for (w, h) in [(W, H), (W, 2.0 * H), (480.0, 2.0 * H)] {
            let it = wt_items(&mut d, &e, w, h);
            let frames = of(&it, Style::WtFrame);
            let cur = of(&it, Style::WtCurrent);
            assert!(
                of(&it, Style::WtMorph).is_empty(),
                "a factory table is all its own frames"
            );
            let segs = cur.len() - 1;
            assert_eq!(frames.len(), 15 * segs, "15 frames besides the current one");
            assert!(it.iter().all(|i| i[1] >= 0.0 && i[1] <= w && i[2] >= 0.0 && i[2] <= h));
            // Back to front, the current frame and its mark last
            let first_cur = it.iter().position(|i| i[5] == Style::WtCurrent as u8 as f32).unwrap();
            assert!(it[first_cur..].iter().all(|i| i[5] == Style::WtCurrent as u8 as f32));
            let first = |k: usize| frames[k * segs][2];
            assert!(first(0) < first(14), "the back frame is drawn first and sits higher");
            let lv: Vec<f32> = (0..15).map(|k| frames[k * segs][6]).collect();
            assert!(lv.windows(2).all(|p| p[0] < p[1]), "nearer frames are brighter: {lv:?}");
            let (lo, hi) = y_range(&of(&it, Style::WtGrid));
            spans.push((hi - lo, it.iter().map(|i| i[1]).fold(0.0_f32, f32::max)));
        }
        assert!(
            (spans[1].0 / spans[0].0 - (2.0 * H - 12.0) / (H - 12.0)).abs() < 1e-3,
            "{spans:?}"
        );
        assert!(
            spans[2].1 > 1.9 * spans[1].1,
            "the stack fills a wider canvas: {spans:?}"
        );
        // WT POS 0.4 of 16 frames is frame 6, at 6/15 of the way back
        let it = wt_items(&mut d, &e, W, H);
        let dot = of(&it, Style::WtCurrent)
            .into_iter()
            .find(|i| i[0] == Shape::Dot as u8 as f32)
            .unwrap();
        let (iw, ih) = (W - 12.0, H - 12.0);
        let (dx, amp) = (0.26 * iw, 0.17 * ih);
        let (x, y) = (6.0 + 0.4 * dx, 6.0 + ih - 0.4 * (ih - 2.0 * amp));
        assert!(
            (dot[1] - x).abs() < 1e-3 && (dot[2] - y).abs() < 1e-3,
            "{dot:?} vs {x}, {y}"
        );
    }

    #[test]
    fn a_morphed_table_shows_its_own_frames_apart_from_the_morph_frames() {
        let e = morphed_engine(4);
        let (cur, list) = wt_draw_frames(256, 4, 0.5);
        assert_eq!(cur, 128);
        let own: Vec<usize> = list.iter().filter(|f| f.1).map(|f| f.0).collect();
        assert_eq!(own, [0, 85, 170, 255]);
        assert!(list.len() >= 32 && list.windows(2).all(|p| p[0].0 < p[1].0));
        assert!(list.iter().any(|f| f.0 == cur && !f.1));
        let it = wt_items(&mut OscDisplay::for_osc(0), &e, W, H);
        let segs = of(&it, Style::WtCurrent).len() - 1;
        assert_eq!(of(&it, Style::WtFrame).len(), 4 * segs);
        assert_eq!(of(&it, Style::WtMorph).len(), (list.len() - 5) * segs);
        // A table without morph frames is all its own, a long one spread as the plain view picks it
        let (_, plain) = wt_draw_frames(100, 100, 0.0);
        assert_eq!(plain.len(), 32);
        assert!(plain.iter().all(|f| f.1));
        assert_eq!(wt_draw_frames(16, 16, 1.0).1.len(), 16);
    }

    #[test]
    fn a_kept_stack_draws_what_a_fresh_one_draws_and_reads_a_changed_table_again() {
        use crate::wavetable::{SizedTable, SIZED_OK, WT_MORPH_NONE};
        const CYCLE: usize = 2048;
        // A 256-frame table: WT POS moves a frame into the drawn list and out of it
        let mut e = morphed_engine(4);
        let mut d = OscDisplay::for_osc(0);
        for view in [WtView::Frames, WtView::Spectrum] {
            d.wt = view;
            for step in 0..=32 {
                let pos = step as f32 / 32.0;
                e.set_param(osc_id(0, 6), pos);
                let mut fresh = OscDisplay {
                    wt: view,
                    ..OscDisplay::default()
                };
                assert_eq!(
                    wt_items(&mut d, &e, W, H),
                    wt_items(&mut fresh, &e, W, H),
                    "{view:?} at {pos}"
                );
            }
        }
        // Another table in the same bank: what is kept is read again
        let pcm: Vec<f32> = (0..3 * CYCLE)
            .map(|i| (core::f32::consts::TAU * (i % CYCLE) as f32 / CYCLE as f32).sin())
            .collect();
        let t = SizedTable::build(&pcm, 3, CYCLE, WT_MORPH_NONE).unwrap();
        assert_eq!(e.wt_lib.set_user_sized(1, &t), SIZED_OK);
        let mut fresh = OscDisplay {
            wt: d.wt,
            ..OscDisplay::default()
        };
        assert_eq!(wt_items(&mut d, &e, W, H), wt_items(&mut fresh, &e, W, H));
    }

    /// A table of three frames, frame k a sine on harmonic k + 1, as bank 9 of OSC A.
    fn harmonic_engine() -> BassSynthEngine {
        use crate::wavetable::{SizedTable, NUM_WT_BANKS, SIZED_OK, WT_MORPH_NONE};
        const CYCLE: usize = 2048;
        let pcm: Vec<f32> = (0..3 * CYCLE)
            .map(|i| {
                let k = (i / CYCLE + 1) as f32;
                (core::f32::consts::TAU * k * (i % CYCLE) as f32 / CYCLE as f32).sin()
            })
            .collect();
        let mut e = engine(0.0);
        let t = SizedTable::build(&pcm, 3, CYCLE, WT_MORPH_NONE).unwrap();
        assert_eq!(e.wt_lib.set_user_sized(1, &t), SIZED_OK);
        e.set_param(osc_id(0, 2), (NUM_WT_BANKS + 1) as f32);
        e
    }

    #[test]
    fn frame_spectrum_reads_each_frames_harmonics() {
        let e = harmonic_engine();
        let bank = e.params.osc_params[0].bank;
        for f in 0..3 {
            let mut a = vec![0.0; SPEC_HARMONICS];
            frame_spectrum(&e, bank, f, &mut a);
            let top = a.iter().copied().fold(0.0_f32, f32::max);
            assert!(top > 0.5, "frame {f}: {top}");
            assert_eq!(a.iter().position(|&v| v == top), Some(f), "frame {f}: {:?}", &a[..4]);
            assert!(
                a.iter().enumerate().all(|(h, &v)| h == f || v < 1e-2 * top),
                "frame {f}: {a:?}"
            );
        }
    }

    #[test]
    fn the_spectrum_view_stacks_each_frames_harmonic_levels_and_the_current_frames_stems() {
        let mut e = harmonic_engine();
        e.set_param(osc_id(0, 6), 0.5);
        let mut d = OscDisplay {
            wt: WtView::Spectrum,
            ..OscDisplay::default()
        };
        let (w, h) = (320.0, 140.0);
        let it = wt_items(&mut d, &e, w, h);
        assert!(it.iter().all(|i| i[1] >= 0.0 && i[1] <= w && i[2] >= 0.0 && i[2] <= h));
        assert_eq!(
            of(&it, Style::WtFrame).len(),
            2 * (SPEC_HARMONICS - 1),
            "the two other frames"
        );
        let cur = of(&it, Style::WtCurrent);
        let lines: Vec<_> = cur.iter().filter(|i| i[0] == Shape::Line as u8 as f32).collect();
        let stems: Vec<_> = lines.iter().filter(|i| i[1] == i[3]).collect();
        // Frame 1 (WT POS 0.5) is harmonic 2 alone: one stem, at harmonic 2 on the log axis, full height
        assert_eq!(stems.len(), 1, "{stems:?}");
        let (iw, ih) = (w - 12.0, h - 12.0);
        let (dx, amp) = (0.26 * iw, 0.17 * ih);
        let t = 0.5;
        let x = 6.0 + t * dx + spectrum_u(2) * (iw - dx);
        assert!((stems[0][1] - x).abs() < 1e-3, "{} vs {x}", stems[0][1]);
        let floor = 6.0 + ih - amp + amp - t * (ih - 2.0 * amp);
        assert!((stems[0][2] - floor).abs() < 1e-3 && (stems[0][4] - (floor - 2.0 * amp)).abs() < 0.05);
        // The other frames peak at their own harmonic: frame 0 (front) at harmonic 1, frame 2 at harmonic 3
        let frames = of(&it, Style::WtFrame);
        let peak_x =
            |segs: &[[f32; ITEM_FLOATS]]| segs.iter().min_by(|a, b| a[2].total_cmp(&b[2])).map(|s| s[1]).unwrap();
        let (back, front) = frames.split_at(SPEC_HARMONICS - 1);
        assert!((peak_x(front) - 6.0).abs() < 1e-3);
        assert!((peak_x(back) - (6.0 + dx + spectrum_u(3) * (iw - dx))).abs() < 1e-3);
        assert!(spectrum_u(1) == 0.0 && (spectrum_u(SPEC_HARMONICS) - 1.0).abs() < 1e-6);
    }

    fn env_engine() -> BassSynthEngine {
        let mut e = engine(4.0);
        e.set_param(ms_id(0, 0), 1.0);
        for (k, v) in [(4, 50.0), (5, 50.0), (6, 200.0), (7, 0.5), (8, 300.0)] {
            e.set_param(ms_id(0, k), v);
        }
        e
    }

    fn handles(e: &BassSynthEngine) -> Vec<[f32; ITEM_FLOATS]> {
        let mut buf = vec![0.0; 64 * ITEM_FLOATS];
        let n = OscDisplay::default().env_view(e, 0, W, H, &mut buf);
        buf.chunks(ITEM_FLOATS)
            .take(n)
            .filter(|c| c[0] == Shape::Dot as u8 as f32)
            .map(|c| c.try_into().unwrap())
            .collect()
    }

    fn env_drag(e: &mut BassSynthEngine, at: (f32, f32), to: (f32, f32)) -> Vec<(u32, f32)> {
        let mut d = OscDisplay::default();
        let mut edits = Vec::new();
        assert_eq!(
            d.env_pointer(e, 0, Pointer::Down, at, (W, H), &mut edits),
            Gesture::Edit
        );
        d.env_pointer(e, 0, Pointer::Move, to, (W, H), &mut edits);
        edits
    }

    #[test]
    fn ms_env_handle_attack_moves_horizontally_only() {
        let mut e = env_engine();
        let h = handles(&e);
        assert_eq!(h.len(), 5);
        let attack = h[1];
        assert_eq!(attack[5], Style::HandleX as u8 as f32);
        let edits = env_drag(&mut e, (attack[1], attack[2]), (attack[1] + 20.0, attack[2] + 30.0));
        assert_eq!(edits.len(), 1);
        assert_eq!(edits[0].0, ms_id(0, 4));
        assert!(edits[0].1 > e.get_param(ms_id(0, 4)));
    }

    #[test]
    fn ms_env_sustain_handle_moves_both() {
        let mut e = env_engine();
        let decay = handles(&e)[3];
        assert_eq!(decay[5], Style::Handle as u8 as f32);
        let edits = env_drag(&mut e, (decay[1], decay[2]), (decay[1] - 5.0, 6.0));
        assert_eq!(edits.len(), 2);
        assert_eq!(edits[0].0, ms_id(0, 6));
        assert!(edits[0].1 < e.get_param(ms_id(0, 6)));
        assert_eq!(edits[1], (ms_id(0, 7), 1.0));
    }

    #[test]
    fn ms_env_graph_is_inert_without_override() {
        let mut e = env_engine();
        e.set_param(ms_id(0, 0), 0.0);
        assert!(handles(&e).is_empty());
        let mut d = OscDisplay::default();
        let mut edits = Vec::new();
        assert_eq!(
            d.env_pointer(&e, 0, Pointer::Down, (10.0, 90.0), (W, H), &mut edits),
            Gesture::None
        );
        e.set_param(ms_id(0, 0), 1.0);
        e.set_param(ms_id(0, 2), 1.0);
        assert_eq!(handles(&e).len(), 4, "a synced delay has no time handle");
    }
}

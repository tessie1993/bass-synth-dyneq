//! LFO graph editor on a canvas: the plot mapping, the pointer gestures and the draw lists the web shell strokes.
//! Pointer input is in canvas CSS pixels; every item of a draw list is in the same pixels.

use crate::lfo_edit::{LfoEditOp as Op, EDIT_REJECTED, VIEW_HEADER, VIEW_POINT_STRIDE};
use crate::modulation::{LFO_MAX_POINTS, NUM_LFOS};
use crate::BassSynthEngine;

/// Margin around the plot, pixels.
pub const PAD: f32 = 10.0;
/// Floats per draw item: shape, style, x0, y0, x1, y1, hue.
pub const ITEM_FLOATS: usize = 7;
/// Plots whose live parts the engine sends with its reports (the pane and the large editor).
pub const WATCH_SLOTS: usize = 2;

/// RECT fills (x0, y0)-(x1, y1); LINE runs (x0, y0)-(x1, y1), touching lines of one style make one path; DOT and
/// RING sit at (x0, y0) with radius x1; POLY items of one style in a row are the corners of one filled shape;
/// FRAME strokes a box; TEXT writes text x1 (`TEXTS`) at (x0, y0); GRADIENT fills the next POLY from y0 to y1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Shape {
    Rect = 0,
    Line = 1,
    Dot = 2,
    Ring = 3,
    Poly = 4,
    Frame = 5,
    Text = 6,
    Gradient = 7,
}
pub const SHAPES: [&str; 8] = ["RECT", "LINE", "DOT", "RING", "POLY", "FRAME", "TEXT", "GRADIENT"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Style {
    Grid = 0,
    Axis = 1,
    ShapeFill = 2,
    Shape = 3,
    Output = 4,
    BusRange = 5,
    Handle = 6,
    Point = 7,
    PointBus = 8,
    /// A selected point's ring; `hue` is the relative-drag tint (-1 none).
    SelRing = 9,
    Loop = 10,
    LoopFlag = 11,
    LoopText = 12,
    Phase = 13,
    SelectRect = 14,
    Path = 15,
    Chaos = 16,
    Live = 17,
    Trace = 18,
    TraceHeld = 19,
    LiveDot = 20,
}
pub const STYLES: [&str; 21] = [
    "GRID",
    "AXIS",
    "SHAPE_FILL",
    "SHAPE",
    "OUTPUT",
    "BUS_RANGE",
    "HANDLE",
    "POINT",
    "POINT_BUS",
    "SEL_RING",
    "LOOP",
    "LOOP_FLAG",
    "LOOP_TEXT",
    "PHASE",
    "SELECT_RECT",
    "PATH",
    "CHAOS",
    "LIVE",
    "TRACE",
    "TRACE_HELD",
    "LIVE_DOT",
];
pub const TEXTS: [&str; 1] = ["LOOP"];

/// Pointer phases.
pub const POINTER_DOWN: u32 = 0;
pub const POINTER_MOVE: u32 = 1;
pub const POINTER_UP: u32 = 2;
/// Pointer flags: touch, Shift, Cmd or Ctrl, Alt, and the SNAP button.
pub const FLAG_TOUCH: u32 = 1;
pub const FLAG_SHIFT: u32 = 2;
pub const FLAG_CMD: u32 = 4;
pub const FLAG_ALT: u32 = 8;
pub const FLAG_SNAP: u32 = 16;

const DOUBLE_MS: f64 = 420.0;
const DOUBLE_PX: f32 = 26.0;
const MOVE_PX: f32 = 4.0;
const FLAG_W: f32 = 26.0;

/// Canvas of `cw` x `ch` CSS pixels and the plot inside its margin; y up in graph units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plot {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub cw: f32,
    pub ch: f32,
}

impl Plot {
    pub fn new(cw: f32, ch: f32) -> Self {
        let ok = |v: f32| if v.is_finite() { v.max(0.0) } else { 0.0 };
        let (cw, ch) = (ok(cw), ok(ch));
        Self {
            x: PAD,
            y: PAD,
            w: (cw - 2.0 * PAD).max(1.0),
            h: (ch - 2.0 * PAD).max(1.0),
            cw,
            ch,
        }
    }

    pub fn px(&self, x: f32, y: f32) -> (f32, f32) {
        (self.x + x * self.w, self.y + (1.0 - y) * self.h)
    }

    /// Graph position of a pixel, inside 0..1.
    pub fn unit(&self, px: f32, py: f32) -> (f32, f32) {
        let f = |v: f32| if v.is_finite() { v } else { 0.0 };
        (
            ((f(px) - self.x) / self.w).clamp(0.0, 1.0),
            (1.0 - (f(py) - self.y) / self.h).clamp(0.0, 1.0),
        )
    }
}

/// A pixel coordinate on the centre of a device pixel row, for a sharp 1 px line.
pub fn crisp(v: f32) -> f32 {
    v.round() + 0.5
}

/// Tint of a selected point's ring in a relative drag by how far it follows (`weight` 0..1): red at 1, violet
/// at 0.5; -1 (the plain ring) when it does not move.
pub fn ring_hue(weight: f32) -> f32 {
    if weight > 0.0 {
        (560.0 * (1.0 - weight)).round()
    } else {
        -1.0
    }
}

/// What a press lands on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    None,
    Loop,
    Point(usize),
    Curve(usize),
}

/// Graph parts a hit test sees: points, curve handles (None where a segment has none) and the loop x.
pub struct Parts<'a> {
    pub points: &'a [(f32, f32)],
    pub handles: &'a [Option<(f32, f32)>],
    pub loop_x: Option<f32>,
}

/// The LOOP flag above the plot, then the nearest point, curve handle, and the loop line.
pub fn hit(parts: &Parts, plot: &Plot, px: f32, py: f32, touch: bool) -> Hit {
    let tol = if touch { 18.0 } else { 10.0 };
    let lx = parts.loop_x.map(|x| plot.px(x, 0.0).0);
    if let Some(lx) = lx {
        if py < PAD && px > lx - tol && px < lx + FLAG_W + tol / 2.0 {
            return Hit::Loop;
        }
    }
    let nearest = |list: &mut dyn Iterator<Item = Option<(f32, f32)>>, r: f32| {
        let mut best = None;
        let mut best_d = r * r;
        for (i, q) in list.enumerate() {
            let Some((x, y)) = q else { continue };
            let (qx, qy) = plot.px(x, y);
            let d = (qx - px).powi(2) + (qy - py).powi(2);
            if d <= best_d {
                best_d = d;
                best = Some(i);
            }
        }
        best
    };
    let pr = if touch { 18.0 } else { 11.0 };
    if let Some(i) = nearest(&mut parts.points.iter().map(|&p| Some(p)), pr) {
        return Hit::Point(i);
    }
    let hr = if touch { 15.0 } else { 9.0 };
    if let Some(i) = nearest(&mut parts.handles.iter().copied(), hr) {
        return Hit::Curve(i);
    }
    match lx {
        Some(lx) if (lx - px).abs() < tol => Hit::Loop,
        _ => Hit::None,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Drag {
    #[default]
    None,
    Paint(u8),
    Point {
        i: usize,
        relative: bool,
        unselect: bool,
    },
    Curve(usize),
    Loop,
    Rect {
        add: bool,
    },
}

/// One pointer on the LFO graph at a time.
#[derive(Clone, Copy, Debug, Default)]
pub struct LfoPointer {
    lfo: usize,
    drag: Drag,
    on: bool,
    start: (f32, f32, f32, f32),
    moved: bool,
    last_down: Option<(f64, f32, f32)>,
    rect: Option<[f32; 4]>,
}

/// A plot whose live parts the engine reports: LFO and canvas size (width 0: none).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LfoWatch {
    pub lfo: usize,
    pub w: f32,
    pub h: f32,
}

/// Graph type the editor shows: 0 graph, 1 Lorenz, 2 Rossler, 3 S&H, 4 path.
fn view_type(head: &[f32]) -> u8 {
    head[8] as u8
}

/// The engine's editor view decoded for drawing and hit tests.
struct View {
    head: [f32; VIEW_HEADER],
    points: Vec<(f32, f32)>,
    sel: Vec<bool>,
    bus: Vec<[bool; 3]>,
    ranges: Vec<[f32; 4]>,
    handles: Vec<Option<(f32, f32)>>,
    line: Vec<(f32, f32)>,
    output: Vec<f32>,
}

impl View {
    fn loop_x(&self) -> Option<f32> {
        (self.head[6] >= 0.0).then_some(self.head[6])
    }
}

fn put(out: &mut Vec<f32>, shape: Shape, style: Style, a: [f32; 4], hue: f32) {
    out.extend_from_slice(&[shape as u8 as f32, style as u8 as f32, a[0], a[1], a[2], a[3], hue]);
}

fn lines(out: &mut Vec<f32>, style: Style, plot: &Plot, pts: &[(f32, f32)]) {
    for w in pts.windows(2) {
        let (a, b) = (plot.px(w[0].0, w[0].1), plot.px(w[1].0, w[1].1));
        put(out, Shape::Line, style, [a.0, a.1, b.0, b.1], -1.0);
    }
}

fn vline(out: &mut Vec<f32>, style: Style, plot: &Plot, x: f32) {
    put(out, Shape::Line, style, [x, plot.y, x, plot.y + plot.h], -1.0);
}

impl BassSynthEngine {
    fn lfo_decoded(&self, lfo: usize, width: f32) -> Option<View> {
        let mut b = vec![0.0; VIEW_HEADER + 16 * LFO_MAX_POINTS + 2 * 8192];
        if self.lfo_view(lfo, width.clamp(16.0, 4096.0), &mut b) == 0 {
            return None;
        }
        let mut head = [0.0; VIEW_HEADER];
        head.copy_from_slice(&b[..VIEW_HEADER]);
        let n = head[0] as usize;
        let rec = |i: usize| &b[VIEW_HEADER + i * VIEW_POINT_STRIDE..VIEW_HEADER + (i + 1) * VIEW_POINT_STRIDE];
        let h0 = VIEW_HEADER + n * VIEW_POINT_STRIDE;
        let l0 = h0 + 2 * (n - 1);
        let o0 = l0 + 2 * head[1] as usize;
        Some(View {
            points: (0..n).map(|i| (rec(i)[0], rec(i)[1])).collect(),
            sel: (0..n).map(|i| rec(i)[3] > 0.0).collect(),
            bus: (0..n)
                .map(|i| [rec(i)[4] > 0.0, rec(i)[5] > 0.0, rec(i)[6] > 0.0])
                .collect(),
            ranges: (0..n).map(|i| [rec(i)[7], rec(i)[8], rec(i)[9], rec(i)[10]]).collect(),
            handles: (0..n - 1)
                .map(|i| (!b[h0 + 2 * i].is_nan()).then(|| (b[h0 + 2 * i], b[h0 + 2 * i + 1])))
                .collect(),
            line: b[l0..o0].chunks_exact(2).map(|p| (p[0], p[1])).collect(),
            output: b[o0..o0 + head[2] as usize].to_vec(),
            head,
        })
    }

    fn lfo_gesture_edit(&mut self, lfo: usize, op: Op, a: [f32; 5], res: &mut i32) -> i32 {
        let r = self.lfo_edit(lfo, op, a);
        if !matches!(op, Op::Select | Op::SelectRect) {
            *res = if r == EDIT_REJECTED || *res == EDIT_REJECTED {
                EDIT_REJECTED
            } else {
                (*res).max(r)
            };
        }
        r
    }

    /// A pointer event (`POINTER_*`) on the graph of LFO `lfo` drawn on a `w` x `h` canvas, at page time `t` ms.
    /// `tool` is the drawing tool (0 point), `shift_tool` the one Shift gives the point tool. Returns -1 when an
    /// edit was refused, 0 when the shape did not change, > 0 when it did.
    #[allow(clippy::too_many_arguments)]
    pub fn lfo_pointer(
        &mut self,
        lfo: usize,
        kind: u32,
        px: f32,
        py: f32,
        w: f32,
        h: f32,
        flags: u32,
        tool: u8,
        shift_tool: u8,
        t: f64,
    ) -> i32 {
        if lfo >= NUM_LFOS {
            return 0;
        }
        let plot = Plot::new(w, h);
        let (x, y) = plot.unit(px, py);
        let snap = ((flags & FLAG_SNAP != 0) != (flags & FLAG_ALT != 0)) as u8 as f32;
        let cmd = flags & FLAG_CMD != 0;
        let mut s = self.lfo_ptr;
        let mut res = 0;
        match kind {
            POINTER_DOWN => {
                let Some(view) = self.lfo_decoded(lfo, plot.w).filter(|v| view_type(&v.head) == 0) else {
                    return 0;
                };
                let parts = Parts {
                    points: &view.points,
                    handles: &view.handles,
                    loop_x: view.loop_x(),
                };
                let at = hit(&parts, &plot, px, py, flags & FLAG_TOUCH != 0);
                s = LfoPointer {
                    lfo,
                    on: true,
                    start: (px, py, x, y),
                    last_down: s.last_down.filter(|_| s.lfo == lfo),
                    ..Default::default()
                };
                let tool = if tool == 0 && flags & FLAG_SHIFT != 0 {
                    shift_tool
                } else {
                    tool
                };
                if flags & FLAG_SHIFT != 0 && cmd {
                    if let Hit::Point(i) = at {
                        self.lfo_gesture_edit(lfo, Op::Select, [i as f32, 0.0, 0.0, 0.0, 0.0], &mut res);
                        self.lfo_gesture_edit(lfo, Op::LoopbackAtSelection, [0.0; 5], &mut res);
                        self.lfo_ptr = s;
                        return res;
                    }
                }
                if tool != 0 {
                    s.drag = Drag::Paint(tool);
                    s.last_down = None;
                    self.lfo_gesture_edit(lfo, Op::Paint, [x, y, tool as f32, snap, 0.0], &mut res);
                    self.lfo_ptr = s;
                    return res;
                }
                let double = s
                    .last_down
                    .is_some_and(|(t0, x0, y0)| t - t0 < DOUBLE_MS && (x0 - px).hypot(y0 - py) < DOUBLE_PX);
                s.last_down = if double { None } else { Some((t, px, py)) };
                if double {
                    match at {
                        Hit::Point(i) => {
                            self.lfo_gesture_edit(lfo, Op::RemovePoints, [i as f32, 0.0, 0.0, 0.0, 0.0], &mut res);
                        }
                        Hit::Curve(i) => {
                            self.lfo_gesture_edit(lfo, Op::CurveReset, [i as f32, 0.0, 0.0, 0.0, 0.0], &mut res);
                        }
                        _ => {
                            let r = self.lfo_gesture_edit(lfo, Op::AddPoint, [x, y, snap, 0.0, 0.0], &mut res);
                            if r > 0 {
                                s.drag = Drag::Point {
                                    i: r as usize - 1,
                                    relative: false,
                                    unselect: false,
                                };
                            }
                        }
                    }
                    self.lfo_ptr = s;
                    return res;
                }
                s.drag = match at {
                    Hit::Point(i) => {
                        let sel = view.sel[i];
                        let mode = if sel {
                            2.0
                        } else if cmd {
                            1.0
                        } else {
                            0.0
                        };
                        self.lfo_gesture_edit(lfo, Op::Select, [i as f32, mode, 0.0, 0.0, 0.0], &mut res);
                        Drag::Point {
                            i,
                            relative: cmd,
                            unselect: cmd && sel,
                        }
                    }
                    Hit::Curve(i) => Drag::Curve(i),
                    Hit::Loop => Drag::Loop,
                    Hit::None => {
                        if !cmd {
                            self.lfo_gesture_edit(lfo, Op::Select, [-1.0, 0.0, 0.0, 0.0, 0.0], &mut res);
                        }
                        Drag::Rect { add: cmd }
                    }
                };
            }
            POINTER_MOVE if s.on && s.lfo == lfo => {
                let (sx, sy, ux, uy) = s.start;
                if !s.moved && (px - sx).hypot(py - sy) < MOVE_PX {
                    return 0;
                }
                s.moved = true;
                s.last_down = None;
                let alt = (flags & FLAG_ALT != 0) as u8 as f32;
                match s.drag {
                    Drag::Paint(tool) => {
                        self.lfo_gesture_edit(lfo, Op::Paint, [x, y, tool as f32, snap, 0.0], &mut res);
                    }
                    Drag::Point { i, relative, .. } => {
                        let rel = relative as u8 as f32;
                        self.lfo_gesture_edit(lfo, Op::MovePoint, [i as f32, x, y, snap, rel], &mut res);
                    }
                    Drag::Curve(i) => {
                        self.lfo_gesture_edit(lfo, Op::CurveDrag, [i as f32, y, alt, 0.0, 0.0], &mut res);
                    }
                    Drag::Loop => {
                        self.lfo_gesture_edit(lfo, Op::Loopback, [x, snap, 0.0, 0.0, 0.0], &mut res);
                    }
                    Drag::Rect { add } => {
                        s.rect = Some([ux, uy, x, y]);
                        let a = [ux, uy, x, y, add as u8 as f32];
                        self.lfo_gesture_edit(lfo, Op::SelectRect, a, &mut res);
                    }
                    Drag::None => {}
                }
            }
            POINTER_UP if s.on => {
                if let Drag::Point { i, unselect: true, .. } = s.drag {
                    if !s.moved {
                        self.lfo_gesture_edit(s.lfo, Op::Select, [i as f32, 1.0, 0.0, 0.0, 0.0], &mut res);
                    }
                }
                s = LfoPointer {
                    last_down: s.last_down,
                    lfo: s.lfo,
                    ..Default::default()
                };
            }
            _ => {}
        }
        self.lfo_ptr = s;
        res
    }

    /// The still parts of LFO `lfo`'s editor on a `w` x `h` canvas as draw items (`ITEM_FLOATS` each); returns
    /// the item count, 0 when `out` is too short (no partial list: later items carry the points and loop flag).
    /// The well behind them is the shell's.
    pub fn lfo_draw(&self, lfo: usize, w: f32, h: f32, out: &mut [f32]) -> usize {
        let plot = Plot::new(w, h);
        let Some(view) = self.lfo_decoded(lfo, plot.w) else {
            return 0;
        };
        let mut v = Vec::with_capacity(4096);
        let ty = view_type(&view.head);
        let (gx, gy) = (view.head[4].max(1.0) as usize, view.head[5].max(1.0) as usize);
        if ty == 0 {
            for i in 0..=gx {
                vline(
                    &mut v,
                    Style::Grid,
                    &plot,
                    crisp(plot.x + i as f32 / gx as f32 * plot.w),
                );
            }
            for i in 0..=gy {
                let y = crisp(plot.y + i as f32 / gy as f32 * plot.h);
                put(&mut v, Shape::Line, Style::Grid, [plot.x, y, plot.x + plot.w, y], -1.0);
            }
        }
        let (mx, my) = (crisp(plot.x + plot.w / 2.0), crisp(plot.y + plot.h / 2.0));
        put(
            &mut v,
            Shape::Line,
            Style::Axis,
            [plot.x, my, plot.x + plot.w, my],
            -1.0,
        );
        vline(&mut v, Style::Axis, &plot, mx);
        match ty {
            0 => self.lfo_draw_graph(lfo, &plot, &view, &mut v),
            4 => lines(&mut v, Style::Path, &plot, &view.line),
            1 | 2 => lines(&mut v, Style::Chaos, &plot, &view.line),
            _ => {}
        }
        if v.len() > out.len() {
            return 0;
        }
        let n = v.len() / ITEM_FLOATS;
        out[..v.len()].copy_from_slice(&v);
        n
    }

    fn lfo_draw_graph(&self, lfo: usize, plot: &Plot, view: &View, v: &mut Vec<f32>) {
        put(
            v,
            Shape::Gradient,
            Style::ShapeFill,
            [0.0, plot.y, 0.0, plot.y + plot.h],
            -1.0,
        );
        for &(x, y) in &view.line {
            let (a, b) = plot.px(x, y);
            put(v, Shape::Poly, Style::ShapeFill, [a, b, 0.0, 0.0], -1.0);
        }
        let bottom = plot.y + plot.h;
        put(
            v,
            Shape::Poly,
            Style::ShapeFill,
            [plot.x + plot.w, bottom, 0.0, 0.0],
            -1.0,
        );
        put(v, Shape::Poly, Style::ShapeFill, [plot.x, bottom, 0.0, 0.0], -1.0);
        lines(v, Style::Shape, plot, &view.line);
        let k = view.output.len();
        if k > 1 {
            let out: Vec<(f32, f32)> = view
                .output
                .iter()
                .enumerate()
                .map(|(i, &y)| (i as f32 / (k - 1) as f32, y))
                .collect();
            lines(v, Style::Output, plot, &out);
        }
        for (i, &(x, y)) in view.points.iter().enumerate() {
            let [ylo, yhi, xlo, xhi] = view.ranges[i];
            if view.bus[i][1] && yhi > ylo {
                let (px, y0) = plot.px(x, yhi);
                let y1 = plot.px(x, ylo).1;
                put(v, Shape::Rect, Style::BusRange, [px - 3.0, y0, px + 3.0, y1], -1.0);
            }
            if view.bus[i][0] && xhi > xlo {
                let (x0, py) = plot.px(xlo, y);
                let x1 = plot.px(xhi, y).0;
                put(v, Shape::Rect, Style::BusRange, [x0, py - 3.0, x1, py + 3.0], -1.0);
            }
        }
        for &(x, y) in view.handles.iter().flatten() {
            let (a, b) = plot.px(x, y);
            put(v, Shape::Dot, Style::Handle, [a, b, 3.0, 0.0], -1.0);
        }
        let s = self.lfo_ptr;
        let weights = match s.drag {
            Drag::Point { i, relative: true, .. } if s.on && s.lfo == lfo => {
                let mut w = vec![0.0; LFO_MAX_POINTS];
                let n = self.lfo_drag_weights(lfo, i, &mut w);
                w.truncate(n);
                w
            }
            _ => Vec::new(),
        };
        for (i, &(x, y)) in view.points.iter().enumerate() {
            let (a, b) = plot.px(x, y);
            let style = if view.bus[i].iter().any(|&on| on) {
                Style::PointBus
            } else {
                Style::Point
            };
            put(v, Shape::Dot, style, [a, b, 3.6, 0.0], -1.0);
            if view.sel[i] {
                let hue = ring_hue(weights.get(i).copied().unwrap_or(0.0));
                put(v, Shape::Ring, Style::SelRing, [a, b, 7.5, 0.0], hue);
            }
        }
        if let Some(lx) = view.loop_x() {
            let x = crisp(plot.px(lx, 0.0).0);
            vline(v, Style::Loop, plot, x);
            put(
                v,
                Shape::Rect,
                Style::LoopFlag,
                [x - 0.5, 1.0, x - 0.5 + FLAG_W, 11.0],
                -1.0,
            );
            put(v, Shape::Text, Style::LoopText, [x + 2.0, 9.0, 0.0, 0.0], -1.0);
        }
        let phase = view.head[7];
        if phase > 0.001 {
            let x = plot.px(phase, 0.0).0;
            let foot = plot.ch - 1.0;
            put(v, Shape::Poly, Style::Phase, [x, plot.y + plot.h - 1.0, 0.0, 0.0], -1.0);
            put(v, Shape::Poly, Style::Phase, [x - 4.0, foot, 0.0, 0.0], -1.0);
            put(v, Shape::Poly, Style::Phase, [x + 4.0, foot, 0.0, 0.0], -1.0);
        }
        if let (true, Some([x0, y0, x1, y1])) = (s.on && s.lfo == lfo, s.rect) {
            let (a, b) = (plot.px(x0, y0), plot.px(x1, y1));
            let box_ = [a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)];
            put(v, Shape::Frame, Style::SelectRect, box_, -1.0);
        }
    }

    /// The live parts of LFO `lfo` on a `w` x `h` canvas: the play line (graph), the tail (other types) and the
    /// live dot.
    fn lfo_live_items(&self, lfo: usize, w: f32, h: f32, v: &mut Vec<f32>) {
        let Some(p) = self.params.lfo_params.get(lfo) else {
            return;
        };
        let plot = Plot::new(w, h);
        let ty = if p.mode == crate::modulation::LfoMode::Custom {
            0
        } else {
            p.mode as u8
        };
        if ty == 0 {
            vline(
                v,
                Style::Live,
                &plot,
                plot.px(self.lfo_vis_x[lfo].clamp(0.0, 1.0), 0.0).0,
            );
        }
        let mut t = vec![0.0; 4096];
        let n = self.lfo_tails[lfo].write(p, self.lfo_vis_x[lfo], self.lfo_vis_y[lfo], &mut t);
        if n < 2 {
            return;
        }
        let tail: Vec<(f32, f32)> = t[2..n].chunks_exact(2).map(|q| (q[0], q[1])).collect();
        if ty != 0 && tail.len() > 1 {
            lines(v, if ty == 3 { Style::TraceHeld } else { Style::Trace }, &plot, &tail);
        }
        let (a, b) = plot.px(t[0], t[1]);
        put(v, Shape::Dot, Style::LiveDot, [a, b, 4.0, 0.0], -1.0);
    }

    /// Watches LFO `lfo` on a `w` x `h` canvas in plot `slot` (width 0 stops it): its live parts come with the
    /// engine's reports while it moves.
    pub fn lfo_watch(&mut self, slot: usize, lfo: usize, w: f32, h: f32) {
        if slot >= WATCH_SLOTS {
            return;
        }
        let next = if lfo < NUM_LFOS && w.is_finite() && w > 0.0 && h.is_finite() && h > 0.0 {
            LfoWatch { lfo, w, h }
        } else {
            LfoWatch::default()
        };
        if self.lfo_watch[slot] != next {
            self.lfo_watch[slot] = next;
            self.lfo_live_sent.clear();
        }
    }

    /// The live parts of the watched plots when they changed since the last call: per slot its item count, then
    /// the items of each slot (`ITEM_FLOATS` floats each). Returns the length, 0 when nothing moved or nothing is
    /// watched.
    pub fn lfo_live(&mut self, out: &mut [f32]) -> usize {
        let mut v = vec![0.0; WATCH_SLOTS];
        let mut any = false;
        for s in 0..WATCH_SLOTS {
            let wt = self.lfo_watch[s];
            if wt.w <= 0.0 {
                continue;
            }
            any = true;
            let at = v.len();
            self.lfo_live_items(wt.lfo, wt.w, wt.h, &mut v);
            v[s] = ((v.len() - at) / ITEM_FLOATS) as f32;
        }
        if !any || v == self.lfo_live_sent || v.len() > out.len() {
            if !any {
                self.lfo_live_sent.clear();
            }
            return 0;
        }
        out[..v.len()].copy_from_slice(&v);
        let n = v.len();
        self.lfo_live_sent = v;
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modulation::LfoTrig;

    fn engine() -> BassSynthEngine {
        let mut e = BassSynthEngine::new(48_000.0);
        let p = &mut e.params.lfo_params[0];
        p.graph = crate::modulation::LfoGraph::default();
        p.graph_on = true;
        p.trig = LfoTrig::Retrig;
        e
    }

    fn items(b: &[f32], n: usize) -> Vec<&[f32]> {
        b[..n * ITEM_FLOATS].chunks_exact(ITEM_FLOATS).collect()
    }

    fn graph_px(e: &BassSynthEngine, i: usize, plot: &Plot) -> (f32, f32) {
        let g = e.params.lfo_params[0].graph_view();
        plot.px(g.x[i], g.y[i])
    }

    #[test]
    fn the_plot_maps_graph_units_inside_its_margin_and_back() {
        let p = Plot::new(220.0, 120.0);
        assert_eq!((p.w, p.h), (200.0, 100.0));
        assert_eq!(p.px(0.0, 1.0), (10.0, 10.0));
        assert_eq!(p.px(1.0, 0.0), (210.0, 110.0));
        assert_eq!(p.unit(110.0, 60.0), (0.5, 0.5));
        assert_eq!(p.unit(-50.0, 500.0), (0.0, 0.0));
        assert_eq!(Plot::new(5.0, f32::NAN).w, 1.0);
        assert_eq!(crisp(10.2), 10.5);
    }

    #[test]
    fn a_relative_drag_tints_rings_from_red_to_violet() {
        assert_eq!(ring_hue(1.0), 0.0);
        assert_eq!(ring_hue(0.5), 280.0);
        assert_eq!(ring_hue(0.0), -1.0);
    }

    #[test]
    fn a_press_finds_the_flag_then_points_then_handles_then_the_loop_line() {
        let plot = Plot::new(220.0, 120.0);
        let pts = [(0.0, 0.0), (0.5, 1.0), (1.0, 0.0)];
        let handles = [Some((0.25, 0.5)), None];
        let parts = Parts {
            points: &pts,
            handles: &handles,
            loop_x: Some(0.75),
        };
        assert_eq!(hit(&parts, &plot, 110.0, 12.0, false), Hit::Point(1));
        assert_eq!(hit(&parts, &plot, 60.0, 60.0, false), Hit::Curve(0));
        assert_eq!(hit(&parts, &plot, 165.0, 5.0, false), Hit::Loop);
        assert_eq!(hit(&parts, &plot, 162.0, 80.0, false), Hit::Loop);
        assert_eq!(hit(&parts, &plot, 140.0, 80.0, false), Hit::None);
        assert_eq!(hit(&parts, &plot, 74.0, 60.0, false), Hit::None);
        assert_eq!(hit(&parts, &plot, 74.0, 60.0, true), Hit::Curve(0));
    }

    #[test]
    fn dragging_a_point_moves_it_and_a_short_wiggle_does_not() {
        let mut e = engine();
        let plot = Plot::new(220.0, 120.0);
        let (px, py) = graph_px(&e, 1, &plot);
        assert_eq!(e.lfo_pointer(0, POINTER_DOWN, px, py, 220.0, 120.0, 0, 0, 1, 0.0), 0);
        assert_eq!(e.lfo_sel[0], 0b10);
        assert_eq!(
            e.lfo_pointer(0, POINTER_MOVE, px + 2.0, py, 220.0, 120.0, 0, 0, 1, 10.0),
            0
        );
        assert!(e.lfo_pointer(0, POINTER_MOVE, px, py + 50.0, 220.0, 120.0, 0, 0, 1, 20.0) > 0);
        assert_eq!(e.params.lfo_params[0].graph_view().y[1], 0.5);
        e.lfo_pointer(0, POINTER_UP, px, py + 50.0, 220.0, 120.0, 0, 0, 1, 30.0);
        assert_eq!(e.lfo_pointer(0, POINTER_MOVE, px, py, 220.0, 120.0, 0, 0, 1, 40.0), 0);
    }

    #[test]
    fn a_double_press_adds_a_point_and_drags_it_and_one_on_a_point_removes_it() {
        let mut e = engine();
        let (w, h) = (220.0, 120.0);
        let n = e.params.lfo_params[0].graph_view().len();
        e.lfo_pointer(0, POINTER_DOWN, 60.0, 100.0, w, h, 0, 0, 1, 0.0);
        e.lfo_pointer(0, POINTER_UP, 60.0, 100.0, w, h, 0, 0, 1, 50.0);
        assert!(e.lfo_pointer(0, POINTER_DOWN, 62.0, 100.0, w, h, 0, 0, 1, 200.0) > 0);
        assert_eq!(e.params.lfo_params[0].graph_view().len(), n + 1);
        e.lfo_pointer(0, POINTER_MOVE, 62.0, 40.0, w, h, 0, 0, 1, 220.0);
        e.lfo_pointer(0, POINTER_UP, 62.0, 40.0, w, h, 0, 0, 1, 230.0);
        let g = e.params.lfo_params[0].graph_view();
        assert!(g.y[1] > 0.6);
        let (px, py) = Plot::new(w, h).px(g.x[1], g.y[1]);
        e.lfo_pointer(0, POINTER_DOWN, px, py, w, h, 0, 0, 1, 1000.0);
        e.lfo_pointer(0, POINTER_UP, px, py, w, h, 0, 0, 1, 1010.0);
        assert!(e.lfo_pointer(0, POINTER_DOWN, px, py, w, h, 0, 0, 1, 1100.0) > 0);
        assert_eq!(e.params.lfo_params[0].graph_view().len(), n);
        e.lfo_pointer(0, POINTER_UP, px, py, w, h, 0, 0, 1, 1110.0);
        e.lfo_pointer(0, POINTER_DOWN, px, py, w, h, 0, 0, 1, 2000.0);
        e.lfo_pointer(0, POINTER_UP, px, py, w, h, 0, 0, 1, 2010.0);
        e.lfo_pointer(0, POINTER_DOWN, px, py, w, h, 0, 0, 1, 2900.0);
        assert_eq!(e.params.lfo_params[0].graph_view().len(), n);
    }

    #[test]
    fn empty_ground_drags_a_selection_box_and_shift_paints_with_the_shift_tool() {
        let mut e = engine();
        let (w, h) = (220.0, 120.0);
        e.lfo_pointer(0, POINTER_DOWN, 80.0, 5.0, w, h, 0, 0, 1, 0.0);
        e.lfo_pointer(0, POINTER_MOVE, 140.0, 30.0, w, h, 0, 0, 1, 10.0);
        assert_eq!(e.lfo_sel[0], 0b10);
        let mut b = vec![0.0; 1 << 16];
        let n = e.lfo_draw(0, w, h, &mut b);
        let frame = items(&b, n)
            .into_iter()
            .find(|i| i[0] == Shape::Frame as u8 as f32)
            .unwrap()
            .to_vec();
        let want = [80.0, 10.0, 140.0, 30.0];
        assert!(frame[2..6].iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-3));
        e.lfo_pointer(0, POINTER_UP, 140.0, 30.0, w, h, 0, 0, 1, 20.0);
        let n = e.lfo_draw(0, w, h, &mut b);
        assert!(items(&b, n).iter().all(|i| i[0] != Shape::Frame as u8 as f32));
        assert!(e.lfo_pointer(0, POINTER_DOWN, 20.0, 30.0, w, h, FLAG_SHIFT, 0, 1, 500.0) > 0);
        assert_eq!(e.lfo_ptr.drag, Drag::Paint(1));
    }

    #[test]
    fn the_draw_list_is_in_pixels_with_grid_points_handles_and_the_loop_flag() {
        let mut e = engine();
        let (w, h) = (220.0, 120.0);
        e.params.lfo_params[0].trig = LfoTrig::Envelope;
        e.lfo_edit(0, Op::Select, [1.0, 0.0, 0.0, 0.0, 0.0]);
        e.lfo_edit(0, Op::LoopbackAtSelection, [0.0; 5]);
        let mut b = vec![0.0; 1 << 16];
        let n = e.lfo_draw(0, w, h, &mut b);
        let it = items(&b, n);
        let of = |s: Style| it.iter().filter(|i| i[1] == s as u8 as f32).count();
        let g = e.params.lfo_params[0].graph_view();
        assert_eq!(of(Style::Grid), g.grid_x as usize + g.grid_y as usize + 2);
        assert_eq!(of(Style::Point), g.len());
        assert_eq!(of(Style::SelRing), 1);
        assert_eq!(of(Style::LoopText), 1);
        let dot = it.iter().find(|i| i[1] == Style::Point as u8 as f32).unwrap();
        assert_eq!((dot[2], dot[3]), (10.0, 110.0));
        let grid = it.iter().find(|i| i[1] == Style::Grid as u8 as f32).unwrap();
        assert_eq!(grid[2], 10.5);
        e.params.lfo_params[0].mode = crate::modulation::LfoMode::ChaosLorenz;
        let n = e.lfo_draw(0, w, h, &mut b);
        let it = items(&b, n);
        assert!(it.iter().all(|i| i[1] != Style::Point as u8 as f32));
        assert!(it.iter().any(|i| i[1] == Style::Chaos as u8 as f32));
    }

    #[test]
    fn a_short_draw_buffer_is_rejected_instead_of_dropping_the_later_items() {
        let mut e = engine();
        let (w, h) = (220.0, 120.0);
        e.params.lfo_params[0].trig = LfoTrig::Envelope;
        e.lfo_edit(0, Op::Select, [1.0, 0.0, 0.0, 0.0, 0.0]);
        e.lfo_edit(0, Op::LoopbackAtSelection, [0.0; 5]);
        let mut big = vec![0.0; 1 << 16];
        let full = e.lfo_draw(0, w, h, &mut big);
        assert!(full > 0);
        let mut short = vec![0.0; full * ITEM_FLOATS - ITEM_FLOATS];
        assert_eq!(
            e.lfo_draw(0, w, h, &mut short),
            0,
            "no silent prefix with the points and loop flag missing"
        );
        let mut exact = vec![0.0; full * ITEM_FLOATS];
        assert_eq!(e.lfo_draw(0, w, h, &mut exact), full);
    }

    #[test]
    fn live_parts_are_sent_only_for_a_watched_plot_and_only_when_they_move() {
        let mut e = engine();
        let mut b = vec![0.0; 1 << 16];
        assert_eq!(e.lfo_live(&mut b), 0);
        e.lfo_watch(0, 0, 220.0, 120.0);
        e.lfo_vis_x[0] = 0.5;
        let n = e.lfo_live(&mut b);
        assert!(n > WATCH_SLOTS);
        assert_eq!(b[1], 0.0);
        let line = &b[WATCH_SLOTS..WATCH_SLOTS + ITEM_FLOATS];
        assert_eq!((line[1], line[2]), (Style::Live as u8 as f32, 110.0));
        assert_eq!(e.lfo_live(&mut b), 0);
        e.lfo_vis_x[0] = 0.25;
        assert!(e.lfo_live(&mut b) > 0);
        e.lfo_watch(0, 0, 0.0, 0.0);
        assert_eq!(e.lfo_live(&mut b), 0);
    }
}

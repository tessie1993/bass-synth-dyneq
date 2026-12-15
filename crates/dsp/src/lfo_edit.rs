//! LFO graph editor: point edits, selection, shape generators and drawing samples.

use crate::math::Rng;
use crate::modulation::{
    bend_segment, chaos_figure, nearest_loop_point, nearest_time_div, path_point, skew_phase, LfoGraph, LfoMode,
    LfoParams, LfoState, LfoTrig, LFO_BUSSES, LFO_BUS_PARAM_BASE, LFO_KNOB_MAX_HZ, LFO_MAX_HZ, LFO_MAX_POINTS,
    LFO_MIN_HZ, NUM_LFOS, SYNC_BEATS,
};
use crate::wavetable::{NUM_WT_BANKS, WT_FRAMES, WT_SIZE};
use crate::BassSynthEngine;

const BUF: usize = 2 * LFO_MAX_POINTS + 8;
const EPS: f32 = 1e-6;
/// Rate menu, slow to fast: the sync divisions the editor offers (the legacy 1/8T and 1/16T are triplets of 1/8 and 1/16).
const RATE_DIVS: [u8; 13] = [13, 12, 10, 0, 1, 2, 3, 4, 5, 7, 9, 11, 14];
/// Floats per point in the view: x, y, curve, selected, bus x, bus y, bus curve, y low, y high, x low, x high.
pub const VIEW_POINT_STRIDE: usize = 11;
pub const VIEW_HEADER: usize = 10;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pt {
    pub x: f32,
    pub y: f32,
    pub c: f32,
    pub b: u16,
}

/// Fixed-capacity point list for intermediate edits (a slice can hold up to two points per segment).
#[derive(Clone, Copy)]
pub struct Pts {
    n: usize,
    p: [Pt; BUF],
}

impl Default for Pts {
    fn default() -> Self {
        Self {
            n: 0,
            p: [Pt::default(); BUF],
        }
    }
}

impl Pts {
    pub fn of(g: &LfoGraph) -> Self {
        let mut o = Self::default();
        for i in 0..g.len() {
            o.push(Pt {
                x: g.x[i],
                y: g.y[i],
                c: g.curve[i],
                b: g.bus[i],
            });
        }
        o
    }

    pub fn push(&mut self, q: Pt) {
        if self.n < BUF {
            self.p[self.n] = q;
            self.n += 1;
        }
    }

    pub fn as_slice(&self) -> &[Pt] {
        &self.p[..self.n]
    }

    pub fn len(&self) -> usize {
        self.n
    }

    pub fn is_empty(&self) -> bool {
        self.n == 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LfoTool {
    Point = 0,
    Flat = 1,
    RampUp = 2,
    RampDown = 3,
}

impl LfoTool {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Flat,
            2 => Self::RampUp,
            3 => Self::RampDown,
            _ => Self::Point,
        }
    }
}

/// Editor operations, numbered for the wasm export.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LfoEditOp {
    Paint = 0,
    AddPoint = 1,
    RemovePoints = 2,
    MovePoint = 3,
    CurveDrag = 4,
    CurveReset = 5,
    FlipH = 6,
    FlipV = 7,
    Shift = 8,
    SnapAll = 9,
    Grid = 10,
    Select = 11,
    SelectRect = 12,
    Random = 13,
    Loopback = 14,
    LoopbackAtSelection = 15,
    ClearLoopback = 16,
    StartAtSelection = 17,
    WavetableToLfo = 18,
    AssignBus = 19,
    Default = 20,
    SetSync = 21,
    /// Flips rate option bit a[0]: 1 TRIP values, 2 DOT values, 4 Hz x10.
    ToggleRateOpt = 22,
}

impl LfoEditOp {
    pub fn from_u32(v: u32) -> Option<Self> {
        use LfoEditOp::*;
        const ALL: [LfoEditOp; 23] = [
            Paint,
            AddPoint,
            RemovePoints,
            MovePoint,
            CurveDrag,
            CurveReset,
            FlipH,
            FlipV,
            Shift,
            SnapAll,
            Grid,
            Select,
            SelectRect,
            Random,
            Loopback,
            LoopbackAtSelection,
            ClearLoopback,
            StartAtSelection,
            WavetableToLfo,
            AssignBus,
            Default,
            SetSync,
            ToggleRateOpt,
        ];
        ALL.get(v as usize).copied()
    }
}

/// Built-in quick LFO shapes for the LFO edit screen dropdown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum LfoQuickShape {
    InitTriangle = 0,
    Sine = 1,
    SawDown = 2,
    SawUp = 3,
    Square = 4,
    ExpDown = 5,
    RandomSH = 6,
    RandomSmooth = 7,
}

pub const LFO_QUICK_SHAPE_NAMES: [&str; 8] = [
    "Init Triangle",
    "Sine",
    "Saw Down",
    "Saw Up",
    "Square",
    "Exp Down",
    "Random S&H",
    "Random Smooth",
];

impl LfoQuickShape {
    pub fn from_u32(v: u32) -> Option<Self> {
        use LfoQuickShape::*;
        const ALL: [LfoQuickShape; 8] = [
            InitTriangle,
            Sine,
            SawDown,
            SawUp,
            Square,
            ExpDown,
            RandomSH,
            RandomSmooth,
        ];
        ALL.get(v as usize).copied()
    }
}

/// Rust-owned LFO shape clipboard for Copy Shape / Paste Shape.
#[derive(Clone, Debug, Default)]
pub struct LfoShapeClipboard {
    graph: Option<LfoGraph>,
}

impl LfoShapeClipboard {
    pub fn copy(&mut self, g: &LfoGraph) {
        self.graph = Some(*g);
    }

    pub fn paste(&self) -> Option<LfoGraph> {
        self.graph
    }

    pub fn has_shape(&self) -> bool {
        self.graph.is_some()
    }

    pub fn clear(&mut self) {
        self.graph = None;
    }
}

/// Generates a quick-shape `LfoGraph` preserving the grid of `grid`.
pub fn quick_shape(shape: LfoQuickShape, grid: &LfoGraph, rng: &mut Rng) -> LfoGraph {
    let mut buf = Pts::default();
    let push = |buf: &mut Pts, x: f32, y: f32, c: f32| {
        buf.push(Pt { x, y, c, b: 0 });
    };
    match shape {
        LfoQuickShape::InitTriangle => {
            push(&mut buf, 0.0, 0.0, 0.0);
            push(&mut buf, 0.5, 1.0, 0.0);
            push(&mut buf, 1.0, 0.0, 0.0);
        }
        LfoQuickShape::Sine => {
            // 5-point curved sine approximation fitted at each quarter-cycle midpoint.
            let c_up = fit_curve(0.5, 0.5 + 0.5 * (core::f32::consts::FRAC_PI_4).sin(), 1.0);
            let c_dn = fit_curve(1.0, 0.5 + 0.5 * (core::f32::consts::FRAC_PI_4).sin(), 0.5);
            let c_lo = fit_curve(0.5, 0.5 - 0.5 * (core::f32::consts::FRAC_PI_4).sin(), 0.0);
            let c_re = fit_curve(0.0, 0.5 - 0.5 * (core::f32::consts::FRAC_PI_4).sin(), 0.5);
            push(&mut buf, 0.0, 0.5, c_up);
            push(&mut buf, 0.25, 1.0, c_dn);
            push(&mut buf, 0.5, 0.5, c_lo);
            push(&mut buf, 0.75, 0.0, c_re);
            push(&mut buf, 1.0, 0.5, 0.0);
        }
        LfoQuickShape::SawDown => {
            push(&mut buf, 0.0, 1.0, 0.0);
            push(&mut buf, 1.0, 0.0, 0.0);
        }
        LfoQuickShape::SawUp => {
            push(&mut buf, 0.0, 0.0, 0.0);
            push(&mut buf, 1.0, 1.0, 0.0);
        }
        LfoQuickShape::Square => {
            push(&mut buf, 0.0, 1.0, 0.0);
            push(&mut buf, 0.5, 1.0, 0.0);
            push(&mut buf, 0.5, 0.0, 0.0);
            push(&mut buf, 1.0, 0.0, 0.0);
        }
        LfoQuickShape::ExpDown => {
            push(&mut buf, 0.0, 1.0, -0.7);
            push(&mut buf, 1.0, 0.0, 0.0);
        }
        LfoQuickShape::RandomSH => return random_shape(grid, rng, true),
        LfoQuickShape::RandomSmooth => return random_shape(grid, rng, false),
    }
    to_graph(&normalize(buf.as_slice(), false), grid).unwrap_or(*grid)
}

/// Resolves new `(grid_x, grid_y)` respecting optional X/Y grid link.
pub fn linked_grid(cur_x: u8, cur_y: u8, gx: f32, gy: f32, link: bool) -> (f32, f32) {
    let has_x = gx.is_finite() && gx >= 1.0;
    let has_y = gy.is_finite() && gy >= 1.0;
    if !link {
        return (
            if has_x { gx } else { cur_x as f32 },
            if has_y { gy } else { cur_y as f32 },
        );
    }
    match (has_x, has_y) {
        (true, false) => (gx, gx),
        (false, true) => (gy, gy),
        (true, true) => {
            if (gx.round() as u8) != cur_x {
                (gx, gx)
            } else {
                (gy, gy)
            }
        }
        (false, false) => (cur_x as f32, cur_y as f32),
    }
}

/// Serializes an `LfoGraph` to compact JSON (`{"version":1,"grid_x":...,"grid_y":...,"points":[[x,y,c],...]}`).
pub fn shape_to_json(g: &LfoGraph) -> String {
    let n = g.len();
    let mut s = String::with_capacity(64 + n * 32);
    s.push_str("{\"version\":1,\"grid_x\":");
    s.push_str(&g.grid_x.to_string());
    s.push_str(",\"grid_y\":");
    s.push_str(&g.grid_y.to_string());
    s.push_str(",\"points\":[");
    for i in 0..n {
        if i > 0 {
            s.push(',');
        }
        let x = fin(g.x[i], 0.0, 1.0);
        let y = fin(g.y[i], 0.0, 1.0);
        let c = fin(g.curve[i], -1.0, 1.0);
        s.push_str(&format!("[{x:.6},{y:.6},{c:.6}]"));
    }
    s.push_str("]}");
    s
}

/// Parses an `LfoGraph` from JSON produced by `shape_to_json`.
pub fn shape_from_json(json: &str, grid: &LfoGraph) -> Option<LfoGraph> {
    let bytes = json.as_bytes();
    let mut pos = 0usize;

    fn skip_ws(b: &[u8], p: &mut usize) {
        while *p < b.len() && b[*p].is_ascii_whitespace() {
            *p += 1;
        }
    }
    fn parse_str<'a>(b: &'a [u8], p: &mut usize) -> Option<&'a str> {
        skip_ws(b, p);
        if *p >= b.len() || b[*p] != b'"' {
            return None;
        }
        *p += 1;
        let start = *p;
        while *p < b.len() && b[*p] != b'"' {
            if b[*p] == b'\\' {
                *p += 2;
            } else {
                *p += 1;
            }
        }
        if *p >= b.len() {
            return None;
        }
        let s = core::str::from_utf8(&b[start..*p]).ok()?;
        *p += 1;
        Some(s)
    }
    fn parse_f32(b: &[u8], p: &mut usize) -> Option<f32> {
        skip_ws(b, p);
        let start = *p;
        if *p < b.len() && (b[*p] == b'-' || b[*p] == b'+') {
            *p += 1;
        }
        let mut digits = false;
        while *p < b.len() && b[*p].is_ascii_digit() {
            digits = true;
            *p += 1;
        }
        if *p < b.len() && b[*p] == b'.' {
            *p += 1;
            while *p < b.len() && b[*p].is_ascii_digit() {
                digits = true;
                *p += 1;
            }
        }
        if !digits {
            return None;
        }
        if *p < b.len() && (b[*p] == b'e' || b[*p] == b'E') {
            *p += 1;
            if *p < b.len() && (b[*p] == b'-' || b[*p] == b'+') {
                *p += 1;
            }
            let es = *p;
            while *p < b.len() && b[*p].is_ascii_digit() {
                *p += 1;
            }
            if *p == es {
                return None;
            }
        }
        let s = core::str::from_utf8(&b[start..*p]).ok()?;
        let v: f32 = s.parse().ok()?;
        v.is_finite().then_some(v)
    }
    fn skip_value(b: &[u8], p: &mut usize, depth: usize) -> Option<()> {
        if depth > 16 {
            return None;
        }
        skip_ws(b, p);
        if *p >= b.len() {
            return None;
        }
        match b[*p] {
            b'"' => {
                parse_str(b, p)?;
                Some(())
            }
            b'{' => {
                *p += 1;
                skip_ws(b, p);
                if *p < b.len() && b[*p] == b'}' {
                    *p += 1;
                    return Some(());
                }
                loop {
                    parse_str(b, p)?;
                    skip_ws(b, p);
                    if *p >= b.len() || b[*p] != b':' {
                        return None;
                    }
                    *p += 1;
                    skip_value(b, p, depth + 1)?;
                    skip_ws(b, p);
                    if *p < b.len() && b[*p] == b',' {
                        *p += 1;
                    } else if *p < b.len() && b[*p] == b'}' {
                        *p += 1;
                        return Some(());
                    } else {
                        return None;
                    }
                }
            }
            b'[' => {
                *p += 1;
                skip_ws(b, p);
                if *p < b.len() && b[*p] == b']' {
                    *p += 1;
                    return Some(());
                }
                loop {
                    skip_value(b, p, depth + 1)?;
                    skip_ws(b, p);
                    if *p < b.len() && b[*p] == b',' {
                        *p += 1;
                    } else if *p < b.len() && b[*p] == b']' {
                        *p += 1;
                        return Some(());
                    } else {
                        return None;
                    }
                }
            }
            b't' if b[*p..].starts_with(b"true") => {
                *p += 4;
                Some(())
            }
            b'f' if b[*p..].starts_with(b"false") => {
                *p += 5;
                Some(())
            }
            b'n' if b[*p..].starts_with(b"null") => {
                *p += 4;
                Some(())
            }
            _ => {
                parse_f32(b, p)?;
                Some(())
            }
        }
    }

    skip_ws(bytes, &mut pos);
    if pos >= bytes.len() || bytes[pos] != b'{' {
        return None;
    }
    pos += 1;
    let mut gx = grid.grid_x as f32;
    let mut gy = grid.grid_y as f32;
    let mut pts_found = false;
    let mut buf = Pts::default();

    skip_ws(bytes, &mut pos);
    if pos < bytes.len() && bytes[pos] == b'}' {
        return None;
    }
    loop {
        let key = parse_str(bytes, &mut pos)?;
        skip_ws(bytes, &mut pos);
        if pos >= bytes.len() || bytes[pos] != b':' {
            return None;
        }
        pos += 1;
        match key {
            "grid_x" => gx = parse_f32(bytes, &mut pos)?,
            "grid_y" => gy = parse_f32(bytes, &mut pos)?,
            "points" => {
                skip_ws(bytes, &mut pos);
                if pos >= bytes.len() || bytes[pos] != b'[' {
                    return None;
                }
                pos += 1;
                pts_found = true;
                skip_ws(bytes, &mut pos);
                if pos < bytes.len() && bytes[pos] == b']' {
                    pos += 1;
                } else {
                    loop {
                        skip_ws(bytes, &mut pos);
                        if pos >= bytes.len() || bytes[pos] != b'[' {
                            return None;
                        }
                        pos += 1;
                        let x = parse_f32(bytes, &mut pos)?;
                        skip_ws(bytes, &mut pos);
                        if pos >= bytes.len() || bytes[pos] != b',' {
                            return None;
                        }
                        pos += 1;
                        let y = parse_f32(bytes, &mut pos)?;
                        skip_ws(bytes, &mut pos);
                        let c = if pos < bytes.len() && bytes[pos] == b',' {
                            pos += 1;
                            parse_f32(bytes, &mut pos)?
                        } else {
                            0.0
                        };
                        skip_ws(bytes, &mut pos);
                        if pos >= bytes.len() || bytes[pos] != b']' {
                            return None;
                        }
                        pos += 1;
                        buf.push(Pt { x, y, c, b: 0 });
                        skip_ws(bytes, &mut pos);
                        if pos < bytes.len() && bytes[pos] == b',' {
                            pos += 1;
                        } else if pos < bytes.len() && bytes[pos] == b']' {
                            pos += 1;
                            break;
                        } else {
                            return None;
                        }
                    }
                }
            }
            _ => skip_value(bytes, &mut pos, 0)?,
        }
        skip_ws(bytes, &mut pos);
        if pos < bytes.len() && bytes[pos] == b',' {
            pos += 1;
        } else if pos < bytes.len() && bytes[pos] == b'}' {
            break;
        } else {
            return None;
        }
    }
    if !pts_found || buf.len() < 2 {
        return None;
    }
    let mut g_grid = *grid;
    if gx >= 1.0 && gy >= 1.0 {
        g_grid.set_grid(gx, gy);
    }
    let norm = normalize(buf.as_slice(), false);
    let mut cut = Pts::default();
    for q in &norm.as_slice()[..norm.len().min(LFO_MAX_POINTS)] {
        cut.push(*q);
    }
    to_graph(&normalize(cut.as_slice(), false), &g_grid)
}

/// Result of an edit: rejected (too many points or not possible), nothing changed, or changed with a value.
pub const EDIT_REJECTED: i32 = -1;
pub const EDIT_UNCHANGED: i32 = 0;

fn fin(v: f32, lo: f32, hi: f32) -> f32 {
    if v.is_finite() {
        v.clamp(lo, hi)
    } else {
        lo.max(0.0)
    }
}

/// Value on segment `i` at `x`.
pub fn seg_value(p: &[Pt], i: usize, x: f32) -> f32 {
    let (a, b) = (p[i], p[i + 1]);
    let w = b.x - a.x;
    let t = if w > 1e-9 { ((x - a.x) / w).clamp(0.0, 1.0) } else { 1.0 };
    a.y + (b.y - a.y) * bend_segment(t, a.c)
}

/// Value at `x`; at a vertical edge the right-hand point wins unless `from_left`.
pub fn eval_edge(g: &LfoGraph, x: f32, from_left: bool) -> f32 {
    let n = g.len();
    let i = (0..n)
        .take_while(|&k| if from_left { g.x[k] < x } else { g.x[k] <= x })
        .last();
    match i {
        None => g.y[0],
        Some(i) if i >= n - 1 => g.y[n - 1],
        Some(i) => {
            let w = g.x[i + 1] - g.x[i];
            let t = if w > 1e-9 {
                ((x - g.x[i]) / w).clamp(0.0, 1.0)
            } else {
                1.0
            };
            g.y[i] + (g.y[i + 1] - g.y[i]) * bend_segment(t, g.curve[i])
        }
    }
}

/// Curve whose bent segment from `ya` to `yb` passes through `ym` at its middle.
pub fn fit_curve(ya: f32, ym: f32, yb: f32) -> f32 {
    if (yb - ya).abs() <= 1e-6 {
        return 0.0;
    }
    let m = ((ym - ya) / (yb - ya)).clamp(0.02, 0.98);
    ((2.0 * m - 1.0) / 0.96).clamp(-1.0, 1.0)
}

/// The part of the shape between `a` and `b` (x unchanged); cut segments get a refitted curve.
pub fn slice(p: &[Pt], a: f32, b: f32, out: &mut Pts) {
    for i in 0..p.len().saturating_sub(1) {
        let lo = p[i].x.max(a);
        let hi = p[i + 1].x.min(b);
        if hi - lo <= 1e-9 {
            continue;
        }
        let (ya, yb) = (seg_value(p, i, lo), seg_value(p, i, hi));
        let whole = lo == p[i].x && hi == p[i + 1].x;
        let c = if whole {
            p[i].c
        } else {
            fit_curve(ya, seg_value(p, i, 0.5 * (lo + hi)), yb)
        };
        out.push(Pt {
            x: lo,
            y: ya,
            c,
            b: if lo == p[i].x { p[i].b } else { 0 },
        });
        out.push(Pt {
            x: hi,
            y: yb,
            c: 0.0,
            b: if hi == p[i + 1].x { p[i + 1].b } else { 0 },
        });
    }
}

/// Sorted, clamped, without duplicate points; `simplify` also drops points inside flat runs.
pub fn normalize(input: &[Pt], simplify: bool) -> Pts {
    let mut out = Pts::default();
    let mut last = 0.0_f32;
    for p in input {
        last = last.max(fin(p.x, 0.0, 1.0));
        let q = Pt {
            x: last,
            y: fin(p.y, 0.0, 1.0),
            c: fin(p.c, -1.0, 1.0),
            b: p.b,
        };
        let n = out.n;
        if n > 0 && (out.p[n - 1].x - q.x).abs() < EPS && (out.p[n - 1].y - q.y).abs() < EPS {
            out.p[n - 1].c = q.c;
            if out.p[n - 1].b == 0 {
                out.p[n - 1].b = q.b;
            }
            continue;
        }
        if n > 1 && (out.p[n - 2].x - q.x).abs() < EPS && (out.p[n - 1].x - q.x).abs() < EPS {
            out.p[n - 1] = q;
            continue;
        }
        out.push(q);
    }
    if simplify {
        let src = out;
        out = Pts::default();
        for i in 0..src.n {
            let flat = |o: &Pt| (o.y - src.p[i].y).abs() < EPS;
            let inner = out.n > 0 && i + 1 < src.n && flat(&out.p[out.n - 1]) && flat(&src.p[i + 1]);
            if !inner || src.p[i].b != 0 {
                out.push(src.p[i]);
            }
        }
    }
    if out.n < 2 {
        let y = if out.n > 0 { out.p[0].y } else { 0.0 };
        out = Pts::default();
        out.push(Pt {
            x: 0.0,
            y,
            c: 0.0,
            b: 0,
        });
        out.push(Pt {
            x: 1.0,
            y,
            c: 0.0,
            b: 0,
        });
    }
    let n = out.n;
    out.p[0].x = 0.0;
    out.p[n - 1].x = 1.0;
    out.p[n - 1].c = 0.0;
    out
}

/// The points as a graph on `grid`'s grid, or None past the point limit.
pub fn to_graph(p: &Pts, grid: &LfoGraph) -> Option<LfoGraph> {
    if p.n > LFO_MAX_POINTS || p.n < 2 {
        return None;
    }
    let mut tri = [(0.0_f32, 0.0_f32, 0.0_f32); LFO_MAX_POINTS];
    for (t, q) in tri.iter_mut().zip(p.as_slice()) {
        *t = (q.x, q.y, q.c);
    }
    let mut g = LfoGraph::from_points(&tri[..p.n]);
    for (i, q) in p.as_slice().iter().enumerate() {
        g.bus[i] = q.b;
    }
    g.grid_x = grid.grid_x;
    g.grid_y = grid.grid_y;
    Some(g)
}

/// Replace everything between x0 and x1 with one segment from ya to yb.
pub fn paint(g: &LfoGraph, x0: f32, x1: f32, ya: f32, yb: f32) -> Option<LfoGraph> {
    let src = Pts::of(g);
    let mut buf = Pts::default();
    slice(src.as_slice(), 0.0, x0, &mut buf);
    buf.push(Pt {
        x: x0,
        y: ya,
        c: 0.0,
        b: 0,
    });
    buf.push(Pt {
        x: x1,
        y: yb,
        c: 0.0,
        b: 0,
    });
    slice(src.as_slice(), x1, 1.0, &mut buf);
    to_graph(&normalize(buf.as_slice(), true), g)
}

pub fn flip_h(g: &LfoGraph) -> Option<LfoGraph> {
    let n = g.len();
    let mut buf = Pts::default();
    for i in (0..n).rev() {
        buf.push(Pt {
            x: 1.0 - g.x[i],
            y: g.y[i],
            c: if i > 0 { -g.curve[i - 1] } else { 0.0 },
            b: g.bus[i],
        });
    }
    to_graph(&normalize(buf.as_slice(), false), g)
}

pub fn flip_v(g: &LfoGraph) -> LfoGraph {
    let mut o = *g;
    for y in o.y[..g.len()].iter_mut() {
        *y = 1.0 - *y;
    }
    o
}

/// Rotate the shape right by dx (0..1), wrapping around.
pub fn shift(g: &LfoGraph, dx: f32) -> Option<LfoGraph> {
    let d = dx.rem_euclid(1.0);
    if !(EPS..=1.0 - EPS).contains(&d) {
        return Some(*g);
    }
    let src = Pts::of(g);
    let cut = 1.0 - d;
    let (mut head, mut tail) = (Pts::default(), Pts::default());
    slice(src.as_slice(), cut, 1.0, &mut head);
    slice(src.as_slice(), 0.0, cut, &mut tail);
    let mut buf = Pts::default();
    for q in head.as_slice() {
        buf.push(Pt { x: q.x - cut, ..*q });
    }
    for q in tail.as_slice() {
        buf.push(Pt { x: q.x + d, ..*q });
    }
    to_graph(&normalize(buf.as_slice(), false), g)
}

pub fn snap_value(v: f32, grid: u8) -> f32 {
    let n = grid.max(1) as f32;
    (v * n).round() / n
}

pub fn snap_all(g: &LfoGraph) -> Option<LfoGraph> {
    let mut buf = Pts::of(g);
    for q in buf.p[..buf.n].iter_mut() {
        q.x = snap_value(q.x, g.grid_x);
        q.y = snap_value(q.y, g.grid_y);
    }
    to_graph(&normalize(buf.as_slice(), false), g)
}

/// Inserts a point at (x, y), keeping the shape of the split segment; returns the graph and the new index.
pub fn add_point(g: &LfoGraph, x: f32, y: f32) -> Option<(LfoGraph, usize)> {
    let n = g.len();
    if n >= LFO_MAX_POINTS {
        return None;
    }
    let (x, y) = (fin(x, 0.0, 1.0), fin(y, 0.0, 1.0));
    let src = Pts::of(g);
    let at = (0..n).find(|&k| g.x[k] > x).unwrap_or(n - 1).max(1);
    let (mut left, mut right) = (Pts::default(), Pts::default());
    slice(src.as_slice(), g.x[at - 1], x, &mut left);
    slice(src.as_slice(), x, g.x[at], &mut right);
    let mut buf = Pts::default();
    for (k, q) in src.as_slice().iter().enumerate() {
        if k == at {
            buf.push(Pt {
                x,
                y,
                c: if right.is_empty() { 0.0 } else { right.p[0].c },
                b: 0,
            });
        }
        let c = if k == at - 1 && !left.is_empty() {
            left.p[0].c
        } else {
            q.c
        };
        buf.push(Pt { c, ..*q });
    }
    to_graph(&buf, g).map(|o| (o, at))
}

/// Removes the selected inner points (the ends stay); None when no inner point is selected.
pub fn remove_points(g: &LfoGraph, sel: u64) -> Option<LfoGraph> {
    let n = g.len();
    let inner = sel & !1 & !(1u64 << (n - 1));
    if inner == 0 || n <= 2 {
        return None;
    }
    let mut buf = Pts::default();
    for (k, q) in Pts::of(g).as_slice().iter().enumerate() {
        if inner & (1 << k) == 0 {
            buf.push(*q);
        }
    }
    to_graph(&buf, g)
}

/// Weight of selected point `k` in a relative (Cmd/Ctrl) drag of point `i`: 1 at `i`, falling linearly
/// with x distance to 0.5 at the farthest selected point.
pub fn relative_weight(g: &LfoGraph, i: usize, k: usize, sel: u64) -> f32 {
    let n = g.len();
    let far = (0..n)
        .filter(|&j| sel & (1 << j) != 0)
        .map(|j| (g.x[j] - g.x[i]).abs())
        .fold(0.0_f32, f32::max);
    if far <= EPS {
        1.0
    } else {
        1.0 - 0.5 * (g.x[k] - g.x[i]).abs() / far
    }
}

/// Moves point `i` to (x, y) and the other selected points by the same offset, or with `relative` by
/// that offset times `relative_weight`; x stays between neighbours.
pub fn move_points(g: &LfoGraph, i: usize, x: f32, y: f32, sel: u64, relative: bool) -> Option<LfoGraph> {
    let n = g.len();
    if i >= n {
        return None;
    }
    let mut o = *g;
    let nx = if i > 0 && i + 1 < n {
        fin(x, g.x[i - 1], g.x[i + 1])
    } else {
        g.x[i]
    };
    let (dx, dy) = (nx - g.x[i], fin(y, 0.0, 1.0) - g.y[i]);
    let sel = sel | (1 << i);
    let mut order = [0usize; LFO_MAX_POINTS];
    for (k, v) in order[..n].iter_mut().enumerate() {
        *v = if dx > 0.0 { n - 1 - k } else { k };
    }
    for &k in &order[..n] {
        if sel & (1 << k) == 0 {
            continue;
        }
        let w = if relative { relative_weight(g, i, k, sel) } else { 1.0 };
        o.y[k] = (g.y[k] + dy * w).clamp(0.0, 1.0);
        if k > 0 && k + 1 < n {
            o.x[k] = (g.x[k] + dx * w).clamp(o.x[k - 1], o.x[k + 1]);
        }
    }
    o.x[i] = nx;
    o.y[i] = fin(y, 0.0, 1.0);
    Some(o)
}

/// Bends segment `i` so its middle sits at `y`; `all` bends every segment the same way.
pub fn curve_drag(g: &LfoGraph, i: usize, y: f32, all: bool) -> Option<LfoGraph> {
    let n = g.len();
    if i + 1 >= n || (g.y[i + 1] - g.y[i]).abs() < 1e-6 {
        return None;
    }
    let c = fit_curve(g.y[i], fin(y, 0.0, 1.0), g.y[i + 1]);
    let mut o = *g;
    if all {
        o.curve[..n - 1].fill(c);
    } else {
        o.curve[i] = c;
    }
    Some(o)
}

/// Random shape on the grid: one flat step per column, or a curved point per column.
pub fn random_shape(grid: &LfoGraph, rng: &mut Rng, flat: bool) -> LfoGraph {
    let (gx, gy) = (grid.grid_x.max(1) as usize, grid.grid_y);
    let mut buf = Pts::default();
    let mut first = 0.0;
    for i in 0..gx {
        let y = snap_value(rng.next_f32(), gy);
        let x = i as f32 / gx as f32;
        if i == 0 {
            first = y;
        }
        if flat {
            buf.push(Pt { x, y, c: 0.0, b: 0 });
            buf.push(Pt {
                x: (i + 1) as f32 / gx as f32,
                y,
                c: 0.0,
                b: 0,
            });
        } else {
            buf.push(Pt {
                x,
                y,
                c: (rng.next_f32() * 2.0 - 1.0) * 0.8,
                b: 0,
            });
        }
    }
    if !flat {
        buf.push(Pt {
            x: 1.0,
            y: first,
            c: 0.0,
            b: 0,
        });
    }
    to_graph(&normalize(buf.as_slice(), flat), grid).unwrap_or(*grid)
}

/// A single-cycle frame (-1..1) as a 64-point line graph.
pub fn from_wave(frame: &[f32], grid: &LfoGraph) -> LfoGraph {
    let segs = LFO_MAX_POINTS - 1;
    let mut buf = Pts::default();
    let at = |i: usize| {
        frame
            .get((i * frame.len() / segs) % frame.len().max(1))
            .copied()
            .unwrap_or(0.0)
    };
    for i in 0..=segs {
        buf.push(Pt {
            x: i as f32 / segs as f32,
            y: 0.5 + 0.5 * at(i % segs),
            c: 0.0,
            b: 0,
        });
    }
    to_graph(&normalize(buf.as_slice(), false), grid).unwrap_or(*grid)
}

/// The shape as 16 identical wavetable frames of `WT_SIZE` samples, -1..1.
pub fn to_wave(g: &LfoGraph, out: &mut [f32]) -> usize {
    let len = WT_FRAMES * WT_SIZE;
    if out.len() < len {
        return 0;
    }
    for i in 0..WT_SIZE {
        let v = g.eval(i as f32 / WT_SIZE as f32) * 2.0 - 1.0;
        for f in 0..WT_FRAMES {
            out[f * WT_SIZE + i] = v;
        }
    }
    len
}

/// Line through the shape for drawing: the points plus samples inside curved segments, as (x, y) pairs.
/// `width` is the plot width in pixels. Returns the pair count.
pub fn polyline(g: &LfoGraph, width: f32, out: &mut [f32]) -> usize {
    let n = g.len();
    let mut k = 0;
    let mut put = |x: f32, y: f32, k: &mut usize| {
        if 2 * *k + 1 < out.len() {
            out[2 * *k] = x;
            out[2 * *k + 1] = y;
            *k += 1;
        }
    };
    for i in 0..n {
        put(g.x[i], g.y[i], &mut k);
        let w = if i + 1 < n { g.x[i + 1] - g.x[i] } else { 0.0 };
        if g.curve[i] == 0.0 || w <= 1e-4 {
            continue;
        }
        let steps = ((w * width) / 4.0).round().clamp(6.0, 40.0) as usize;
        for s in 1..steps {
            let x = g.x[i] + w * s as f32 / steps as f32;
            let t = (x - g.x[i]) / w;
            put(x, g.y[i] + (g.y[i + 1] - g.y[i]) * bend_segment(t, g.curve[i]), &mut k);
        }
    }
    k
}

/// One cycle of the Path LFO's 2D curve as 121 (x, y) pairs.
/// The chaos attractor's figure (`chaos_figure`) as (x, y) pairs; returns the pair count.
pub fn chaos_line(mode: LfoMode, out: &mut [f32]) -> usize {
    let fig = chaos_figure(mode);
    let n = fig.len().min(out.len() / 2);
    for (o, &(x, y)) in out.chunks_exact_mut(2).zip(&fig[..n]) {
        o.copy_from_slice(&[x, y]);
    }
    n
}

pub fn path_line(out: &mut [f32]) -> usize {
    let n = (out.len() / 2).min(121);
    for i in 0..n {
        let (x, y) = path_point(i as f32 / 120.0);
        out[2 * i] = x;
        out[2 * i + 1] = y;
    }
    n
}

/// `n` evenly spaced values of the shape, the last taken from the left.
pub fn sample(g: &LfoGraph, out: &mut [f32]) {
    let n = out.len();
    for (i, v) in out.iter_mut().enumerate() {
        let x = if n > 1 { i as f32 / (n - 1) as f32 } else { 0.0 };
        *v = eval_edge(g, x, i + 1 == n && n > 1);
    }
}

/// True when the output extras (depth, skew, steps, invert) change the drawn shape.
pub fn extras_active(p: &LfoParams) -> bool {
    p.depth < 0.999 || (p.skew.clamp(0.02, 0.98) - 0.5).abs() > 1e-3 || p.steps >= 2 || p.invert
}

/// The output after the extras, `out.len()` evenly spaced values.
pub fn output_curve(p: &LfoParams, g: &LfoGraph, out: &mut [f32]) {
    let n = out.len();
    for (i, v) in out.iter_mut().enumerate() {
        let x = if n > 1 { i as f32 / (n - 1) as f32 } else { 0.0 };
        let mut y = eval_edge(g, skew_phase(x, p.skew), i + 1 == n);
        if p.steps >= 2 {
            let s = (p.steps - 1) as f32;
            y = (y.clamp(0.0, 1.0) * s).round() / s;
        }
        if p.invert {
            y = 1.0 - y;
        }
        *v = y * p.depth.clamp(0.0, 1.0);
    }
}

/// Middle of segment `i` for the curve handle, or None for flat or vertical segments.
pub fn handle(g: &LfoGraph, i: usize) -> Option<(f32, f32)> {
    let (a, b) = (i, i + 1);
    if b >= g.len() || g.x[b] - g.x[a] < 1e-4 || (g.y[b] - g.y[a]).abs() < 1e-4 {
        return None;
    }
    let x = 0.5 * (g.x[a] + g.x[b]);
    Some((x, g.y[a] + (g.y[b] - g.y[a]) * bend_segment(0.5, g.curve[a])))
}

/// Same shape within 2e-3 per value.
pub fn same_points(a: &LfoGraph, b: &LfoGraph) -> bool {
    let n = a.len();
    n == b.len()
        && (0..n).all(|i| {
            (a.x[i] - b.x[i]).abs() <= 2e-3
                && (a.y[i] - b.y[i]).abs() <= 2e-3
                && (a.curve[i] - b.curve[i]).abs() <= 2e-3
        })
}

/// Beats of sync division `div` with trip/dot `td`.
pub fn rate_beats(div: u8, td: u8) -> f32 {
    let b = SYNC_BEATS[(div as usize).min(SYNC_BEATS.len() - 1)];
    match td {
        1 => b * 2.0 / 3.0,
        2 => b * 1.5,
        _ => b,
    }
}

/// The synced-rate menu, slow to fast: (div, trip/dot) pairs into `out`, with TRIP / DOT entries when
/// `rate_opts` offers them and the current value always present. Returns (count, index of the current).
pub fn rate_menu(p: &LfoParams, out: &mut [(u8, u8)]) -> (usize, usize) {
    let cur = match (p.sync_div, p.trip_dot) {
        (6, 0) => (5, 1),
        (8, 0) => (7, 1),
        c => c,
    };
    let mut n = 0;
    let mut push = |e: (u8, u8), n: &mut usize| {
        if *n < out.len() {
            out[*n] = e;
            *n += 1;
        }
    };
    for d in RATE_DIVS {
        if p.rate_opts & 2 != 0 {
            push((d, 2), &mut n);
        }
        push((d, 0), &mut n);
        if p.rate_opts & 1 != 0 {
            push((d, 1), &mut n);
        }
    }
    if let Some(i) = out[..n].iter().position(|&e| e == cur) {
        return (n, i);
    }
    let beats = rate_beats(cur.0, cur.1);
    let at = out[..n].iter().position(|e| rate_beats(e.0, e.1) < beats).unwrap_or(n);
    if n < out.len() {
        out.copy_within(at..n, at + 1);
        out[at] = cur;
        n += 1;
    }
    (n, at)
}

/// The synced rate nearest `hz` at `bpm`, among straight values and the TRIP / DOT values `rate_opts` offers.
pub fn nearest_sync(hz: f32, bpm: f32, rate_opts: u8) -> (u8, u8) {
    let beats = (bpm.max(1.0) / 60.0) / hz.max(1e-6);
    let mut best = (0, 0, f32::INFINITY);
    for d in RATE_DIVS {
        for td in 0..3u8 {
            if td > 0 && rate_opts & td == 0 {
                continue;
            }
            let err = (rate_beats(d, td) / beats).ln().abs();
            if err < best.2 {
                best = (d, td, err);
            }
        }
    }
    (best.0, best.1)
}

fn same_loop_point(old: &LfoGraph, i: usize, new: &LfoGraph) -> Option<usize> {
    if old.len() == new.len() {
        Some(i)
    } else {
        nearest_loop_point(new, old.x[i])
    }
}

fn bus_nibble(b: u16, axis: u8) -> u16 {
    (b >> (4 * axis as u16)) & 15
}

impl BassSynthEngine {
    fn lfo_view_graph(&self, lfo: usize) -> Option<LfoGraph> {
        self.params.lfo_params.get(lfo).map(LfoParams::graph_view)
    }

    /// Stores an edited graph: the LFO plays it from now on (a drawn-table LFO becomes Normal). The loopback
    /// stays on its point: the same index while the count holds, else the point nearest its x.
    fn lfo_store(&mut self, lfo: usize, g: LfoGraph) -> i32 {
        self.lfo_store_loop(lfo, g, same_loop_point)
    }

    /// `lfo_store` with `map` taking the loopback point (old graph, index, new graph) to its new index.
    fn lfo_store_loop(
        &mut self,
        lfo: usize,
        g: LfoGraph,
        map: impl Fn(&LfoGraph, usize, &LfoGraph) -> Option<usize>,
    ) -> i32 {
        let p = &mut self.params.lfo_params[lfo];
        let lp = p.loop_pt;
        if let Some(i) = p.loop_index() {
            p.loop_pt = map(&p.graph, i, &g)
                .filter(|&k| k + 1 < g.len())
                .map_or(0, |k| k as u8 + 1);
        }
        let changed = !p.graph_on || p.graph != g || p.mode == LfoMode::Custom || p.loop_pt != lp;
        p.graph = g;
        p.graph_on = true;
        if p.mode == LfoMode::Custom {
            p.mode = LfoMode::Normal;
        }
        changed as i32
    }

    fn lfo_store_opt(&mut self, lfo: usize, g: Option<LfoGraph>, clear_sel: bool) -> i32 {
        self.lfo_store_opt_loop(lfo, g, clear_sel, same_loop_point)
    }

    fn lfo_store_opt_loop(
        &mut self,
        lfo: usize,
        g: Option<LfoGraph>,
        clear_sel: bool,
        map: impl Fn(&LfoGraph, usize, &LfoGraph) -> Option<usize>,
    ) -> i32 {
        let Some(g) = g else { return EDIT_REJECTED };
        let r = self.lfo_store_loop(lfo, g, map);
        if clear_sel && r > 0 {
            self.lfo_sel[lfo] = 0;
        }
        r
    }

    fn first_selected(&self, lfo: usize, g: &LfoGraph) -> Option<usize> {
        let s = self.lfo_sel[lfo];
        (s != 0).then(|| s.trailing_zeros() as usize).filter(|&i| i < g.len())
    }

    /// Runs editor operation `op` on LFO `lfo`. See `LfoEditOp` for the arguments; returns
    /// `EDIT_REJECTED`, `EDIT_UNCHANGED`, or a positive value when something changed.
    pub fn lfo_edit(&mut self, lfo: usize, op: LfoEditOp, a: [f32; 5]) -> i32 {
        let Some(g) = self.lfo_view_graph(lfo) else {
            return EDIT_REJECTED;
        };
        let snap = |v: f32, on: f32, grid: u8| if on >= 0.5 { snap_value(v, grid) } else { v };
        let idx = |v: f32| {
            if v.is_finite() && v >= 0.0 {
                v as usize
            } else {
                usize::MAX
            }
        };
        match op {
            LfoEditOp::Paint => {
                let gx = g.grid_x.max(1) as f32;
                let cell = (fin(a[0], 0.0, 1.0) * gx).floor().min(gx - 1.0);
                let y = snap(fin(a[1], 0.0, 1.0), a[3], g.grid_y);
                let (ya, yb) = match LfoTool::from_u8(a[2] as u8) {
                    LfoTool::RampUp => (0.0, y),
                    LfoTool::RampDown => (y, 0.0),
                    _ => (y, y),
                };
                self.lfo_store_opt(lfo, paint(&g, cell / gx, (cell + 1.0) / gx, ya, yb), true)
            }
            LfoEditOp::AddPoint => {
                let x = snap(fin(a[0], 0.0, 1.0), a[2], g.grid_x);
                let y = snap(fin(a[1], 0.0, 1.0), a[2], g.grid_y);
                match add_point(&g, x, y) {
                    Some((o, at)) => {
                        self.lfo_store_loop(lfo, o, |_, i, _| Some(if at <= i { i + 1 } else { i }));
                        self.lfo_sel[lfo] = 1 << at;
                        at as i32 + 1
                    }
                    None => EDIT_REJECTED,
                }
            }
            LfoEditOp::RemovePoints => {
                let i = idx(a[0]);
                let sel = if i < LFO_MAX_POINTS {
                    1u64 << i
                } else {
                    self.lfo_sel[lfo]
                };
                let gone = sel & !1 & !(1u64 << (g.len() - 1));
                let map = |_: &LfoGraph, i: usize, _: &LfoGraph| {
                    (gone >> i & 1 == 0).then(|| i - (gone & ((1u64 << i) - 1)).count_ones() as usize)
                };
                self.lfo_store_opt_loop(lfo, remove_points(&g, sel), true, map)
            }
            LfoEditOp::MovePoint => {
                let x = snap(fin(a[1], 0.0, 1.0), a[3], g.grid_x);
                let y = snap(fin(a[2], 0.0, 1.0), a[3], g.grid_y);
                self.lfo_store_opt(
                    lfo,
                    move_points(&g, idx(a[0]), x, y, self.lfo_sel[lfo], a[4] >= 0.5),
                    false,
                )
            }
            LfoEditOp::CurveDrag => self.lfo_store_opt(lfo, curve_drag(&g, idx(a[0]), a[1], a[2] >= 0.5), false),
            LfoEditOp::CurveReset => {
                let i = idx(a[0]);
                if i + 1 >= g.len() {
                    return EDIT_REJECTED;
                }
                let mut o = g;
                o.curve[i] = 0.0;
                self.lfo_store(lfo, o)
            }
            LfoEditOp::FlipH => self.lfo_store_opt_loop(lfo, flip_h(&g), true, |old, i, new| {
                nearest_loop_point(new, 1.0 - old.x[i])
            }),
            LfoEditOp::FlipV => self.lfo_store(lfo, flip_v(&g)),
            LfoEditOp::Shift => {
                let d = a[0] / g.grid_x.max(1) as f32;
                self.lfo_store_opt_loop(lfo, shift(&g, d), true, |old, i, new| {
                    nearest_loop_point(new, (old.x[i] + d).rem_euclid(1.0))
                })
            }
            LfoEditOp::SnapAll => self.lfo_store_opt(lfo, snap_all(&g), true),
            LfoEditOp::Grid => self.lfo_set_grid(lfo, a[0], a[1]),
            LfoEditOp::Select => self.lfo_select(lfo, idx(a[0]), a[1] as u8, g.len()),
            LfoEditOp::SelectRect => self.lfo_select_rect(lfo, &g, a),
            LfoEditOp::Random => {
                let o = random_shape(&g, &mut self.rng, a[0] >= 0.5);
                self.lfo_store_opt(lfo, Some(o), true)
            }
            // the LOOP flag moves to the point nearest the pointer
            LfoEditOp::Loopback => {
                let p = &mut self.params.lfo_params[lfo];
                let lp = p.loop_index();
                p.set_loop_x(snap(fin(a[0], 0.0, 1.0), a[1], g.grid_x).min(0.995));
                (p.loop_index() != lp) as i32
            }
            // the last point means no loopback
            LfoEditOp::LoopbackAtSelection => match self.first_selected(lfo, &g) {
                Some(i) => {
                    if i + 1 < g.len() {
                        self.lfo_store(lfo, g);
                        let p = &mut self.params.lfo_params[lfo];
                        p.loop_pt = i as u8 + 1;
                        p.trig = LfoTrig::Envelope;
                    } else {
                        self.params.lfo_params[lfo].loop_pt = 0;
                    }
                    1
                }
                None => EDIT_REJECTED,
            },
            LfoEditOp::ClearLoopback => {
                let p = &mut self.params.lfo_params[lfo];
                let changed = p.loop_index().is_some();
                p.loop_pt = 0;
                changed as i32
            }
            LfoEditOp::StartAtSelection => match self.first_selected(lfo, &g).map(|i| g.x[i]) {
                Some(x) => {
                    let p = &mut self.params.lfo_params[lfo];
                    p.phase = p.snapped_phase(x);
                    1
                }
                None => EDIT_REJECTED,
            },
            LfoEditOp::WavetableToLfo => {
                let o = self.wavetable_frame_graph(idx(a[0]).min(2), &g);
                self.lfo_store_opt(lfo, Some(o), true)
            }
            LfoEditOp::AssignBus => self.lfo_assign_bus(lfo, &g, a[0] as u8, a[1]),
            LfoEditOp::SetSync => {
                let bpm = self.params.bpm;
                let p = &mut self.params.lfo_params[lfo];
                let on = a[0] >= 0.5;
                if p.bpm_sync == on {
                    return EDIT_UNCHANGED;
                }
                // DELAY and RISE keep their length: note values with BPM on, ms with it off
                let (delay_s, rise_s) = p.timing_secs(bpm, None);
                if on {
                    (p.sync_div, p.trip_dot) =
                        nearest_sync(LfoState::effective_rate_hz(p, bpm) / p.rate_scale, bpm, p.rate_opts);
                    p.delay_div = nearest_time_div(delay_s, bpm);
                    p.rise_div = nearest_time_div(rise_s, bpm);
                    p.timing_sync = true;
                } else {
                    let hz = (LfoState::effective_rate_hz(p, bpm) / p.rate_scale).clamp(LFO_MIN_HZ, LFO_MAX_HZ);
                    let x10 = hz > LFO_KNOB_MAX_HZ;
                    p.rate_opts = if x10 { p.rate_opts | 4 } else { p.rate_opts & !4 };
                    p.rate_hz = if x10 { hz / 10.0 } else { hz };
                    p.delay_ms = (delay_s * 1000.0).min(2000.0);
                    p.rise_ms = (rise_s * 1000.0).min(4000.0);
                }
                p.bpm_sync = on;
                1
            }
            LfoEditOp::ToggleRateOpt => {
                let bit = a[0] as u8;
                if !matches!(bit, 1 | 2 | 4) {
                    return EDIT_REJECTED;
                }
                let p = &mut self.params.lfo_params[lfo];
                p.rate_opts ^= bit;
                p.rate_opts as i32 + 1
            }
            LfoEditOp::Default => {
                self.lfo_sel[lfo] = 0;
                if self.load_factory_lfo_shape(lfo, 0, false) {
                    1
                } else {
                    self.lfo_store(
                        lfo,
                        LfoGraph {
                            grid_x: g.grid_x,
                            grid_y: g.grid_y,
                            ..LfoGraph::default()
                        },
                    )
                }
            }
        }
    }

    /// New grid; a graph the LFO plays is stored again, otherwise only the grid is kept for later edits.
    fn lfo_set_grid(&mut self, lfo: usize, gx: f32, gy: f32) -> i32 {
        self.lfo_set_grid_linked(lfo, gx, gy, false)
    }

    /// Sets the LFO grid, optionally linking X and Y when `link` is true.
    pub fn lfo_set_grid_linked(&mut self, lfo: usize, gx: f32, gy: f32, link: bool) -> i32 {
        let Some(p) = self.params.lfo_params.get_mut(lfo) else {
            return EDIT_REJECTED;
        };
        let (gx, gy) = linked_grid(p.graph.grid_x, p.graph.grid_y, gx, gy, link);
        if p.graph_on || p.mode == LfoMode::Custom {
            let mut g = p.graph_view();
            g.set_grid(gx, gy);
            return self.lfo_store(lfo, g);
        }
        let before = (p.graph.grid_x, p.graph.grid_y);
        p.graph.set_grid(gx, gy);
        (before != (p.graph.grid_x, p.graph.grid_y)) as i32
    }

    /// Applies a built-in quick shape preset to LFO `lfo`.
    pub fn lfo_apply_quick_shape(&mut self, lfo: usize, shape: LfoQuickShape) -> i32 {
        let Some(g) = self.lfo_view_graph(lfo) else {
            return EDIT_REJECTED;
        };
        let o = quick_shape(shape, &g, &mut self.rng);
        self.lfo_store_opt(lfo, Some(o), true)
    }

    /// Snapshots LFO `lfo`'s current shape for copying.
    pub fn lfo_copy_shape(&self, lfo: usize) -> Option<LfoGraph> {
        self.lfo_view_graph(lfo)
    }

    /// Pastes a copied shape onto LFO `lfo`.
    pub fn lfo_paste_shape(&mut self, lfo: usize, shape: &LfoGraph) -> i32 {
        if lfo >= NUM_LFOS {
            return EDIT_REJECTED;
        }
        self.lfo_store_opt(lfo, Some(*shape), true)
    }

    /// Exports LFO `lfo`'s current shape as JSON.
    pub fn lfo_export_json(&self, lfo: usize) -> Option<String> {
        self.lfo_view_graph(lfo).map(|g| shape_to_json(&g))
    }

    /// Imports an LFO shape from JSON into LFO `lfo`.
    pub fn lfo_import_json(&mut self, lfo: usize, json: &str) -> i32 {
        let Some(grid) = self.lfo_view_graph(lfo) else {
            return EDIT_REJECTED;
        };
        let Some(g) = shape_from_json(json, &grid) else {
            return EDIT_REJECTED;
        };
        self.lfo_store_opt(lfo, Some(g), true)
    }

    /// mode 0 selects only `i` (none when out of range), 1 toggles it, 2 adds it.
    fn lfo_select(&mut self, lfo: usize, i: usize, mode: u8, n: usize) -> i32 {
        let bit = if i < n { 1u64 << i } else { 0 };
        let s = &mut self.lfo_sel[lfo];
        let before = *s;
        *s = match mode {
            1 => *s ^ bit,
            2 => *s | bit,
            _ => bit,
        };
        (before != *s) as i32
    }

    /// Selects the points inside the box a[0..4] (x0, y0, x1, y1); a[4] >= 0.5 adds to the selection.
    fn lfo_select_rect(&mut self, lfo: usize, g: &LfoGraph, a: [f32; 5]) -> i32 {
        let (x0, x1) = (a[0].min(a[2]), a[0].max(a[2]));
        let (y0, y1) = (a[1].min(a[3]), a[1].max(a[3]));
        let mut m = if a[4] >= 0.5 { self.lfo_sel[lfo] } else { 0 };
        for i in 0..g.len() {
            if (x0..=x1).contains(&g.x[i]) && (y0..=y1).contains(&g.y[i]) {
                m |= 1 << i;
            }
        }
        let before = std::mem::replace(&mut self.lfo_sel[lfo], m);
        (before != m) as i32
    }

    /// The (`skip` + 1)th bus no point of the LFO uses yet (1-based), or None.
    pub fn lfo_next_free_bus(&self, lfo: usize, skip: usize) -> Option<u8> {
        let g = self.lfo_view_graph(lfo)?;
        let used = g.bus[..g.len()].iter().fold(0u16, |m, &b| {
            (0..3).fold(m, |m, ax| match bus_nibble(b, ax) {
                0 => m,
                k => m | 1 << k,
            })
        });
        (1..=LFO_BUSSES as u8).filter(|&k| used & (1 << k) == 0).nth(skip)
    }

    /// Puts the selected points' axis (0 X, 1 Y, 2 curve) on `bus` (1-based; 0 removes it, negative picks the
    /// next free bus). Returns the bus used.
    fn lfo_assign_bus(&mut self, lfo: usize, g: &LfoGraph, axis: u8, bus: f32) -> i32 {
        let sel = self.lfo_sel[lfo];
        if sel == 0 || axis > 2 {
            return EDIT_REJECTED;
        }
        let bus = if bus < 0.0 {
            match self.lfo_next_free_bus(lfo, 0) {
                Some(b) => b,
                None => return EDIT_REJECTED,
            }
        } else {
            (bus as usize).min(LFO_BUSSES) as u8
        };
        let mut o = *g;
        let shift = 4 * axis as u16;
        for i in 0..g.len() {
            if sel & (1 << i) != 0 {
                o.bus[i] = (o.bus[i] & !(15 << shift)) | ((bus as u16) << shift);
            }
        }
        self.lfo_store(lfo, o);
        bus.max(1) as i32
    }

    /// Matrix destination id of bus `bus` (1-based) of LFO `lfo`.
    pub fn lfo_bus_param(lfo: usize, bus: u8) -> u32 {
        LFO_BUS_PARAM_BASE + 8 * lfo as u32 + bus.saturating_sub(1) as u32
    }

    /// Bus number (1-based) of the matrix destination `id` on LFO `lfo`; 0 when `id` is not one of its busses.
    pub fn lfo_bus_of_param(lfo: usize, id: u32) -> u8 {
        let base = Self::lfo_bus_param(lfo, 1);
        if lfo < NUM_LFOS && (base..base + LFO_BUSSES as u32).contains(&id) {
            (id - base + 1) as u8
        } else {
            0
        }
    }

    /// Lowest and highest offset the matrix can put on each bus of `lfo`.
    pub fn lfo_bus_ranges(&self, lfo: usize) -> [(f32, f32); LFO_BUSSES] {
        let mut r = [(0.0_f32, 0.0_f32); LFO_BUSSES];
        for s in &self.params.mod_slots {
            if s.bypass || s.dest < LFO_BUS_PARAM_BASE {
                continue;
            }
            let k = (s.dest - LFO_BUS_PARAM_BASE) as usize;
            if k / 8 != lfo || k % 8 >= LFO_BUSSES {
                continue;
            }
            let amt = s.amount * s.output;
            let (lo, hi) = if s.bipolar {
                (-amt.abs(), amt.abs())
            } else {
                (amt.min(0.0), amt.max(0.0))
            };
            r[k % 8].0 += lo;
            r[k % 8].1 += hi;
        }
        r
    }

    /// The current frame (WT POS) of oscillator `osc`'s wavetable as a graph.
    fn wavetable_frame_graph(&self, osc: usize, grid: &LfoGraph) -> LfoGraph {
        let o = &self.params.osc_params[osc];
        let frames = self.wt_lib.frames(o.bank);
        let frame = (o.wt_pos.clamp(0.0, 1.0) * (frames - 1) as f32).round() as usize;
        let mut buf = [0.0_f32; WT_SIZE];
        self.wt_lib.preview_frame(o.bank, frame, &mut buf);
        from_wave(&buf, grid)
    }

    /// Renders LFO `lfo`'s shape as a wavetable for oscillator `osc`; returns the bank that oscillator plays it from.
    pub fn lfo_to_wavetable(&self, lfo: usize, osc: usize, out: &mut [f32]) -> Option<usize> {
        let g = self.lfo_view_graph(lfo)?;
        (to_wave(&g, out) > 0).then_some(NUM_WT_BANKS + 1 + osc.min(2))
    }

    /// Loads (x, y, curve) points, as a user shape; grid (gx, gy) >= 1 replaces the grid.
    pub fn lfo_load_points(&mut self, lfo: usize, pts: &[(f32, f32, f32)], gx: f32, gy: f32) -> i32 {
        let Some(mut grid) = self.lfo_view_graph(lfo) else {
            return EDIT_REJECTED;
        };
        if gx >= 1.0 && gy >= 1.0 {
            grid.set_grid(gx, gy);
        }
        let mut buf = Pts::default();
        for &(x, y, c) in pts {
            buf.push(Pt { x, y, c, b: 0 });
        }
        let norm = normalize(buf.as_slice(), false);
        let mut cut = Pts::default();
        for q in &norm.as_slice()[..norm.len().min(LFO_MAX_POINTS)] {
            cut.push(*q);
        }
        let g = to_graph(&normalize(cut.as_slice(), false), &grid);
        self.lfo_store_opt(lfo, g, true)
    }

    /// Copies every setting of LFO `src` (shape included) to LFO `dst`.
    pub fn copy_lfo(&mut self, src: usize, dst: usize) -> bool {
        if src >= NUM_LFOS || dst >= NUM_LFOS || src == dst {
            return false;
        }
        self.params.lfo_params[dst] = self.params.lfo_params[src];
        self.lfo_sel[dst] = 0;
        true
    }

    /// Matrix rows each LFO drives, as source or aux source (the tab badge).
    pub fn lfo_assignment_counts(&self) -> [u32; NUM_LFOS] {
        let mut c = [0; NUM_LFOS];
        for s in self.params.mod_slots.iter().filter(|s| s.dest != 0) {
            for src in [s.source, s.aux] {
                if let Some(i) = src.kind().lfo() {
                    c[i] += 1;
                }
            }
        }
        c
    }

    /// Bit per LFO with at least one matrix row.
    pub fn lfo_assigned_mask(&self) -> u32 {
        self.lfo_assignment_counts()
            .iter()
            .enumerate()
            .fold(0, |m, (i, &n)| if n > 0 { m | 1 << i } else { m })
    }

    /// Per point weight of a relative drag of point `i` (`relative_weight`; 0 off the selection). Returns the count.
    pub fn lfo_drag_weights(&self, lfo: usize, i: usize, out: &mut [f32]) -> usize {
        let Some(g) = self.lfo_view_graph(lfo) else { return 0 };
        let n = g.len().min(out.len());
        let sel = self.lfo_sel[lfo] | if i < n { 1 << i } else { 0 };
        for (k, o) in out[..n].iter_mut().enumerate() {
            *o = if i < n && sel >> k & 1 != 0 {
                relative_weight(&g, i, k, sel)
            } else {
                0.0
            };
        }
        n
    }

    /// LFOs the editor shows: 7-10 appear once LFO 6 (or any of them) is assigned.
    pub fn lfo_visible_count(&self) -> usize {
        if self.lfo_assigned_mask() & !0x1F != 0 {
            NUM_LFOS
        } else {
            6
        }
    }

    /// Every parameter id that belongs to LFO `lfo`.
    pub fn lfo_param_ids(lfo: usize, out: &mut [u32]) -> usize {
        let l = lfo as u32;
        let base = if l < 4 { 230 + 10 * l } else { 1100 + 10 * (l - 4) };
        let ids = (base..base + 10)
            .chain(1360 + 4 * l..1364 + 4 * l)
            .chain(1700 + 8 * l..1708 + 8 * l)
            .chain([1780 + l, 1790 + l])
            .chain(3720 + 4 * l..3724 + 4 * l)
            .chain(1200 + 16 * l..1216 + 16 * l);
        let mut n = 0;
        for (o, id) in out.iter_mut().zip(ids) {
            *o = id;
            n += 1;
        }
        n
    }

    /// Live traces of every LFO for the display: `NUM_LFOS + 1` offsets into `out` (LFO l spans offset l to l + 1),
    /// then per LFO its live dot (x, y) and its tail (`LfoTail::write`) as (x, y) pairs, all in 0..1.
    pub fn lfo_traces(&self, out: &mut [f32]) -> usize {
        if out.len() <= NUM_LFOS {
            return 0;
        }
        let mut at = NUM_LFOS + 1;
        for l in 0..NUM_LFOS {
            out[l] = at as f32;
            at += self.lfo_tails[l].write(
                &self.params.lfo_params[l],
                self.lfo_vis_x[l],
                self.lfo_vis_y[l],
                &mut out[at..],
            );
        }
        out[NUM_LFOS] = at as f32;
        at
    }

    /// Editor view of LFO `lfo`: header, points, handles, line (the path, the chaos figure or the graph) and output
    /// curve (see `VIEW_*`).
    /// Header: point count, line pairs, output samples, graph on, grid x, grid y, loop x (-1 = none),
    /// start phase, type (0 graph, 1 Lorenz, 2 Rossler, 3 S&H, 4 path), selection count.
    pub fn lfo_view(&self, lfo: usize, width: f32, out: &mut [f32]) -> usize {
        let (Some(p), Some(g)) = (self.params.lfo_params.get(lfo), self.lfo_view_graph(lfo)) else {
            return 0;
        };
        let n = g.len();
        let sel = self.lfo_sel[lfo] & ((1u128 << n) - 1) as u64;
        let pts_at = VIEW_HEADER;
        let handles_at = pts_at + n * VIEW_POINT_STRIDE;
        let line_at = handles_at + 2 * (n - 1);
        if out.len() < line_at + 2 {
            return 0;
        }
        let ranges = self.lfo_bus_ranges(lfo);
        let range = |b: u16| if b == 0 { (0.0, 0.0) } else { ranges[b as usize - 1] };
        for i in 0..n {
            let o = &mut out[pts_at + i * VIEW_POINT_STRIDE..pts_at + (i + 1) * VIEW_POINT_STRIDE];
            let (bx, by, bc) = (
                bus_nibble(g.bus[i], 0),
                bus_nibble(g.bus[i], 1),
                bus_nibble(g.bus[i], 2),
            );
            let (ry, rx) = (range(by), range(bx));
            o.copy_from_slice(&[
                g.x[i],
                g.y[i],
                g.curve[i],
                (sel >> i & 1) as f32,
                bx as f32,
                by as f32,
                bc as f32,
                (g.y[i] + ry.0).clamp(0.0, 1.0),
                (g.y[i] + ry.1).clamp(0.0, 1.0),
                (g.x[i] + rx.0).clamp(0.0, 1.0),
                (g.x[i] + rx.1).clamp(0.0, 1.0),
            ]);
        }
        for i in 0..n - 1 {
            let (hx, hy) = handle(&g, i).unwrap_or((f32::NAN, f32::NAN));
            out[handles_at + 2 * i] = hx;
            out[handles_at + 2 * i + 1] = hy;
        }
        let pairs = if p.mode == LfoMode::Path {
            path_line(&mut out[line_at..])
        } else if matches!(p.mode, LfoMode::ChaosLorenz | LfoMode::ChaosRossler) {
            chaos_line(p.mode, &mut out[line_at..])
        } else {
            polyline(&g, width, &mut out[line_at..])
        };
        let out_at = line_at + 2 * pairs;
        let samples = if extras_active(p) {
            ((width / 2.0).round() as usize).clamp(32, 2048) + 1
        } else {
            0
        };
        let samples = samples.min(out.len() - out_at);
        output_curve(p, &g, &mut out[out_at..out_at + samples]);
        let ty = if p.mode == LfoMode::Custom { 0 } else { p.mode as u8 };
        let loop_x = p.loop_x().filter(|_| p.trig == LfoTrig::Envelope).unwrap_or(-1.0);
        out[..VIEW_HEADER].copy_from_slice(&[
            n as f32,
            pairs as f32,
            samples as f32,
            p.graph_on as u8 as f32,
            g.grid_x as f32,
            g.grid_y as f32,
            loop_x,
            p.phase,
            ty as f32,
            sel.count_ones() as f32,
        ]);
        out_at + samples
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modulation::{LfoMode, LFO_BUS_PARAM_BASE};
    use crate::BassSynthEngine;

    fn g(pts: &[(f32, f32, f32)]) -> LfoGraph {
        LfoGraph::from_points(pts)
    }

    /// Engine whose LFOs all play the default triangle (0, 0) (0.5, 1) (1, 0).
    fn engine() -> BassSynthEngine {
        let mut e = BassSynthEngine::new(48000.0);
        for l in 0..NUM_LFOS {
            e.lfo_load_points(l, &[(0.0, 0.0, 0.0), (0.5, 1.0, 0.0), (1.0, 0.0, 0.0)], 8.0, 8.0);
        }
        e
    }

    fn xs(g: &LfoGraph) -> Vec<(f32, f32)> {
        (0..g.len()).map(|i| (g.x[i], g.y[i])).collect()
    }

    #[test]
    fn eval_edge_takes_the_right_side_unless_asked() {
        let sq = g(&[(0.0, 1.0, 0.0), (0.5, 1.0, 0.0), (0.5, 0.0, 0.0), (1.0, 0.0, 0.0)]);
        assert_eq!(eval_edge(&sq, 0.5, false), 0.0);
        assert_eq!(eval_edge(&sq, 0.5, true), 1.0);
        assert_eq!(eval_edge(&sq, 1.0, false), 0.0);
        for i in 0..50 {
            let x = i as f32 / 50.0;
            assert!((eval_edge(&sq, x, false) - sq.eval(x)).abs() < 1e-6);
        }
    }

    #[test]
    fn normalize_sorts_dedups_and_pins_the_ends() {
        let input = [
            Pt {
                x: 0.2,
                y: 0.5,
                c: 0.3,
                b: 0,
            },
            Pt {
                x: 0.1,
                y: 2.0,
                c: 5.0,
                b: 0,
            },
            Pt {
                x: 0.2,
                y: 1.0,
                c: 0.0,
                b: 0,
            },
            Pt {
                x: 0.2,
                y: 1.0,
                c: -0.4,
                b: 0,
            },
            Pt {
                x: 0.9,
                y: f32::NAN,
                c: 0.0,
                b: 0,
            },
        ];
        let n = normalize(&input, false);
        let v: Vec<_> = n.as_slice().iter().map(|p| (p.x, p.y, p.c)).collect();
        assert_eq!(v, vec![(0.0, 0.5, 0.3), (0.2, 1.0, -0.4), (1.0, 0.0, 0.0)]);
        let flat = [(0.0, 0.5), (0.3, 0.5), (0.6, 0.5), (1.0, 0.5)].map(|(x, y)| Pt { x, y, c: 0.0, b: 0 });
        assert_eq!(normalize(&flat, true).len(), 2);
        assert_eq!(normalize(&[], false).len(), 2);
    }

    #[test]
    fn paint_replaces_one_cell() {
        let tri = LfoGraph::default();
        let o = paint(&tri, 0.25, 0.5, 0.75, 0.75).unwrap();
        assert!((o.eval(0.3) - 0.75).abs() < 1e-6);
        assert!((o.eval(0.1) - tri.eval(0.1)).abs() < 1e-5);
        assert!((o.eval(0.8) - tri.eval(0.8)).abs() < 1e-5);
        let ramp = paint(&tri, 0.5, 0.75, 0.0, 1.0).unwrap();
        assert!((ramp.eval(0.625) - 0.5).abs() < 1e-5);
    }

    #[test]
    fn flips_and_shift_keep_the_shape() {
        let s = g(&[(0.0, 0.0, 0.5), (0.25, 1.0, 0.0), (1.0, 0.2, 0.0)]);
        let h = flip_h(&s).unwrap();
        let v = flip_v(&s);
        for i in 0..40 {
            let x = (i as f32 + 0.5) / 40.0;
            assert!((h.eval(x) - s.eval(1.0 - x)).abs() < 1e-4, "flip h at {x}");
            assert!((v.eval(x) - (1.0 - s.eval(x))).abs() < 1e-6);
        }
        assert_eq!(flip_h(&h).unwrap(), s);
        let sh = shift(&s, 0.25).unwrap();
        for i in 0..40 {
            let x = (i as f32 + 0.5) / 40.0;
            assert!(
                (sh.eval(x) - s.eval((x - 0.25).rem_euclid(1.0))).abs() < 1e-3,
                "shift at {x}"
            );
        }
        assert_eq!(shift(&s, 1.0).unwrap(), s);
    }

    #[test]
    fn snap_all_rounds_to_both_grids() {
        let mut s = g(&[(0.0, 0.13, 0.0), (0.37, 0.9, 0.0), (1.0, 0.4, 0.0)]);
        s.set_grid(4.0, 2.0);
        let o = snap_all(&s).unwrap();
        assert_eq!(xs(&o), vec![(0.0, 0.0), (0.25, 1.0), (1.0, 0.5)]);
    }

    #[test]
    fn add_move_and_remove_points() {
        let tri = LfoGraph::default();
        let (o, at) = add_point(&tri, 0.25, 0.9).unwrap();
        assert_eq!(at, 1);
        assert_eq!(xs(&o)[1], (0.25, 0.9));
        let m = move_points(&o, 1, 0.8, 0.1, 0, false).unwrap();
        assert_eq!(xs(&m)[1], (0.5, 0.1));
        let both = move_points(&o, 1, 0.2, 0.8, 0b100, false).unwrap();
        assert!((both.x[2] - 0.45).abs() < 1e-6 && (both.y[2] - 0.9).abs() < 1e-6);
        assert_eq!(remove_points(&o, 0b10).unwrap(), tri);
        assert!(remove_points(&o, 0b1).is_none());
        let mut full = LfoGraph::from_points(&[(0.0, 0.0, 0.0); LFO_MAX_POINTS]);
        full.x[LFO_MAX_POINTS - 1] = 1.0;
        assert!(add_point(&full, 0.5, 0.5).is_none());
    }

    #[test]
    fn curve_drag_moves_the_segment_middle() {
        let tri = LfoGraph::default();
        let o = curve_drag(&tri, 0, 0.8, false).unwrap();
        assert!((o.eval(0.25) - 0.8).abs() < 1e-3);
        assert_eq!(o.curve[1], 0.0);
        let all = curve_drag(&tri, 0, 0.8, true).unwrap();
        assert_eq!(all.curve[1], all.curve[0]);
        assert!(curve_drag(&g(&[(0.0, 0.5, 0.0), (1.0, 0.5, 0.0)]), 0, 0.9, false).is_none());
    }

    #[test]
    fn engine_ops_store_the_graph_and_leave_custom_mode() {
        let mut e = engine();
        e.params.lfo_params[2].graph_on = false;
        e.params.lfo_params[2].mode = LfoMode::Custom;
        assert_eq!(e.lfo_edit(2, LfoEditOp::FlipV, [0.0; 5]), 1);
        assert!(e.params.lfo_params[2].graph_on);
        assert_eq!(e.params.lfo_params[2].mode, LfoMode::Normal);
        e.lfo_load_points(2, &[(0.0, 0.0, 0.0), (0.5, 1.0, 0.0), (1.0, 0.0, 0.0)], 0.0, 0.0);
        assert_eq!(e.lfo_edit(2, LfoEditOp::AddPoint, [0.3, 0.3, 0.0, 0.0, 0.0]), 2);
        assert_eq!(e.lfo_sel[2], 0b10);
        assert!(e.lfo_edit(2, LfoEditOp::RemovePoints, [-1.0, 0.0, 0.0, 0.0, 0.0]) > 0);
        assert_eq!(e.lfo_sel[2], 0);
        assert_eq!(e.lfo_edit(2, LfoEditOp::Select, [1.0, 0.0, 0.0, 0.0, 0.0]), 1);
        assert_eq!(e.lfo_edit(2, LfoEditOp::Select, [1.0, 0.0, 0.0, 0.0, 0.0]), 0);
        assert_eq!(e.lfo_edit(2, LfoEditOp::SelectRect, [0.0, 0.0, 1.0, 1.0, 0.0]), 1);
        assert_eq!(e.lfo_sel[2].count_ones() as usize, e.params.lfo_params[2].graph.len());
    }

    #[test]
    fn paint_tools_and_snap() {
        let mut e = engine();
        e.lfo_edit(0, LfoEditOp::Grid, [4.0, 4.0, 0.0, 0.0, 0.0]);
        e.lfo_edit(0, LfoEditOp::Paint, [0.3, 0.6, 1.0, 1.0, 0.0]);
        let g = e.params.lfo_params[0].graph;
        assert!((g.eval(0.3) - 0.5).abs() < 1e-6, "flat snaps to the y grid");
        e.lfo_edit(0, LfoEditOp::Paint, [0.6, 1.0, 2.0, 0.0, 0.0]);
        assert!(
            (e.params.lfo_params[0].graph.eval(0.625) - 0.5).abs() < 1e-5,
            "ramp up across the cell"
        );
        assert_eq!(
            e.lfo_edit(0, LfoEditOp::Paint, [0.6, 1.0, 2.0, 0.0, 0.0]),
            EDIT_UNCHANGED
        );
    }

    #[test]
    fn grid_change_keeps_an_unplayed_graph_off() {
        let mut e = BassSynthEngine::new(48000.0);
        e.params.lfo_params[1].graph_on = false;
        e.params.lfo_params[1].mode = LfoMode::Normal;
        assert_eq!(e.lfo_edit(1, LfoEditOp::Grid, [16.0, 3.0, 0.0, 0.0, 0.0]), 1);
        assert!(!e.params.lfo_params[1].graph_on);
        assert_eq!(
            (e.params.lfo_params[1].graph.grid_x, e.params.lfo_params[1].graph.grid_y),
            (16, 3)
        );
        assert_eq!(e.lfo_edit(1, LfoEditOp::Grid, [0.0, 5.0, 0.0, 0.0, 0.0]), 1);
        assert_eq!(e.params.lfo_params[1].graph.grid_x, 16);
    }

    #[test]
    fn drag_weights_fall_with_distance_from_the_dragged_point() {
        let mut e = engine();
        e.params.lfo_params[0].graph = g(&[(0.0, 0.0, 0.0), (0.25, 1.0, 0.0), (0.5, 0.0, 0.0), (1.0, 1.0, 0.0)]);
        e.params.lfo_params[0].graph_on = true;
        e.lfo_sel[0] = 0b1110;
        let mut w = [9.0; 8];
        assert_eq!(e.lfo_drag_weights(0, 1, &mut w), 4);
        assert_eq!(w[..4], [0.0, 1.0, 1.0 - 0.5 * 0.25 / 0.75, 0.5]);
    }

    #[test]
    fn loopback_and_start_follow_the_selection() {
        let mut e = engine();
        assert_eq!(e.lfo_edit(0, LfoEditOp::LoopbackAtSelection, [0.0; 5]), EDIT_REJECTED);
        e.lfo_edit(0, LfoEditOp::Select, [1.0, 0.0, 0.0, 0.0, 0.0]);
        assert_eq!(e.lfo_edit(0, LfoEditOp::LoopbackAtSelection, [0.0; 5]), 1);
        assert_eq!(e.params.lfo_params[0].trig, LfoTrig::Envelope);
        assert_eq!(e.params.lfo_params[0].loop_x(), Some(0.5));
        e.lfo_edit(0, LfoEditOp::StartAtSelection, [0.0; 5]);
        assert_eq!(e.params.lfo_params[0].phase, 0.5);
        assert_eq!(e.lfo_edit(0, LfoEditOp::ClearLoopback, [0.0; 5]), 1);
        e.lfo_edit(0, LfoEditOp::Loopback, [0.5, 0.0, 0.0, 0.0, 0.0]);
        let last = e.params.lfo_params[0].graph_view().len() as f32 - 1.0;
        e.lfo_edit(0, LfoEditOp::Select, [last, 0.0, 0.0, 0.0, 0.0]);
        assert_eq!(e.lfo_edit(0, LfoEditOp::LoopbackAtSelection, [0.0; 5]), 1);
        assert_eq!(
            e.params.lfo_params[0].loop_x(),
            None,
            "the last point clears the loopback"
        );
        e.lfo_edit(0, LfoEditOp::Loopback, [0.99, 1.0, 0.0, 0.0, 0.0]);
        assert_eq!(
            e.params.lfo_params[0].loop_index(),
            Some(last as usize - 1),
            "the flag lands on the nearest point but the last"
        );
    }

    #[test]
    fn random_shapes_sit_on_the_grid() {
        let mut e = engine();
        e.lfo_edit(3, LfoEditOp::Grid, [8.0, 4.0, 0.0, 0.0, 0.0]);
        e.lfo_edit(3, LfoEditOp::Random, [1.0, 0.0, 0.0, 0.0, 0.0]);
        let f = e.params.lfo_params[3].graph;
        for i in 0..f.len() {
            assert!(((f.y[i] * 4.0).round() - f.y[i] * 4.0).abs() < 1e-5);
            assert_eq!(f.curve[i], 0.0);
        }
        e.lfo_edit(3, LfoEditOp::Random, [0.0; 5]);
        let c = e.params.lfo_params[3].graph;
        assert_eq!(c.len(), 9);
        assert_eq!(c.y[0], c.y[8]);
    }

    #[test]
    fn wavetable_round_trip() {
        let mut e = engine();
        let mut wave = vec![0.0; WT_FRAMES * WT_SIZE];
        assert_eq!(e.lfo_to_wavetable(0, 1, &mut wave), Some(NUM_WT_BANKS + 2));
        assert!((wave[WT_SIZE / 2] - 1.0).abs() < 1e-4 && (wave[0] + 1.0).abs() < 1e-4);
        assert_eq!(wave[5 * WT_SIZE + 7], wave[7]);
        e.params.osc_params[0].bank = 0;
        e.lfo_edit(4, LfoEditOp::WavetableToLfo, [0.0; 5]);
        let g = e.params.lfo_params[4].graph;
        assert_eq!(g.len(), LFO_MAX_POINTS);
        assert!(g.y[..g.len()].iter().any(|&y| (y - 0.5).abs() > 0.2));
    }

    #[test]
    fn bus_assignment_moves_points_in_the_mod_path() {
        let mut e = engine();
        e.lfo_edit(0, LfoEditOp::Select, [1.0, 0.0, 0.0, 0.0, 0.0]);
        assert_eq!(e.lfo_next_free_bus(0, 0), Some(1));
        assert_eq!(e.lfo_next_free_bus(0, 1), Some(2));
        assert_eq!(e.lfo_edit(0, LfoEditOp::AssignBus, [1.0, -1.0, 0.0, 0.0, 0.0]), 1);
        assert_eq!(e.lfo_next_free_bus(0, 0), Some(2));
        assert_eq!(e.lfo_edit(0, LfoEditOp::AssignBus, [0.0, -1.0, 0.0, 0.0, 0.0]), 2);
        let gr = e.params.lfo_params[0].graph;
        assert_eq!(gr.bus[1], 0x12);
        let mut off = [0.0; LFO_BUSSES];
        off[0] = -0.25;
        off[1] = 0.2;
        let m = gr.with_bus_offsets(&off);
        assert!((m.y[1] - 0.75).abs() < 1e-6 && (m.x[1] - 0.7).abs() < 1e-6);
        let mut blob = [0.0; crate::modulation::LFO_GRAPH_BLOB_LEN];
        let len = gr.write_blob(true, &mut blob);
        assert_eq!(LfoGraph::from_blob(&blob[..len]), Some((gr, true)));
        assert_eq!(LfoGraph::from_text(&gr.to_text()), Some(gr));
        assert_eq!(BassSynthEngine::lfo_bus_param(0, 2), LFO_BUS_PARAM_BASE + 1);
        assert!(crate::modulation::is_mod_dest(LFO_BUS_PARAM_BASE + 1));
    }

    #[test]
    fn view_reports_points_handles_and_bus_ranges() {
        let mut e = engine();
        e.lfo_edit(0, LfoEditOp::Select, [1.0, 0.0, 0.0, 0.0, 0.0]);
        e.lfo_edit(0, LfoEditOp::AssignBus, [1.0, -1.0, 0.0, 0.0, 0.0]);
        e.params.mod_slots[0] =
            crate::modulation::ModSlot::to(crate::modulation::ModSource::Macro1, LFO_BUS_PARAM_BASE, -0.4, false);
        let mut out = vec![0.0; 8192];
        let len = e.lfo_view(0, 200.0, &mut out);
        assert!(len > VIEW_HEADER);
        assert_eq!(out[0], 3.0);
        assert_eq!(out[9], 1.0);
        let p1 = &out[VIEW_HEADER + VIEW_POINT_STRIDE..VIEW_HEADER + 2 * VIEW_POINT_STRIDE];
        assert_eq!(p1[3], 1.0);
        assert_eq!(p1[5], 1.0);
        assert!((p1[7] - 0.6).abs() < 1e-6 && p1[8] == 1.0);
        let h = VIEW_HEADER + 3 * VIEW_POINT_STRIDE;
        assert!((out[h] - 0.25).abs() < 1e-6 && (out[h + 1] - 0.5).abs() < 1e-6);
        assert_eq!(out[2], 0.0, "no output curve without extras");
        e.params.lfo_params[0].depth = 0.5;
        e.lfo_view(0, 200.0, &mut out);
        assert!(out[2] > 32.0);
    }

    #[test]
    fn rate_menu_orders_and_keeps_the_current_value() {
        let mut p = LfoParams {
            rate_opts: 3,
            ..Default::default()
        };
        let mut out = [(0u8, 0u8); 64];
        let (n, cur) = rate_menu(&p, &mut out);
        assert_eq!(n, 39);
        assert_eq!(out[cur], (4, 0));
        assert_eq!(&out[..3], &[(13, 2), (13, 0), (13, 1)]);
        for w in out[..n].chunks(3).collect::<Vec<_>>().windows(2) {
            assert!(rate_beats(w[0][1].0, 0) > rate_beats(w[1][1].0, 0));
        }
        p.rate_opts = 0;
        p.sync_div = 6;
        let (n, cur) = rate_menu(&p, &mut out);
        assert_eq!((n, out[cur]), (14, (5, 1)));
        assert!(rate_beats(out[cur - 1].0, out[cur - 1].1) > rate_beats(5, 1));
    }

    #[test]
    fn copy_and_visibility() {
        let mut e = engine();
        e.params.lfo_params[1].rate_hz = 7.0;
        e.params.lfo_params[1].graph_on = true;
        assert!(e.copy_lfo(1, 8));
        assert_eq!(e.params.lfo_params[8].rate_hz, 7.0);
        assert!(e.params.lfo_params[8].graph_on);
        assert_eq!(e.lfo_visible_count(), 6);
        e.params.mod_slots[0] = crate::modulation::ModSlot::to(crate::modulation::ModSource::Lfo6, 182, 0.5, false);
        assert_eq!(e.lfo_visible_count(), 10);
        let mut ids = [0u32; 64];
        let n = BassSynthEngine::lfo_param_ids(5, &mut ids);
        assert!(ids[..n].contains(&1110) && ids[..n].contains(&1785) && ids[..n].contains(&1746));
    }

    #[test]
    fn load_points_caps_at_the_point_limit() {
        let mut e = engine();
        let pts: Vec<_> = (0..100).map(|i| (i as f32 / 99.0, (i % 2) as f32, 0.0)).collect();
        assert!(e.lfo_load_points(0, &pts, 4.0, 2.0) > 0);
        assert_eq!(e.params.lfo_params[0].graph.len(), LFO_MAX_POINTS);
        assert_eq!(e.params.lfo_params[0].graph.grid_y, 2);
    }

    #[test]
    fn quick_shapes_cover_all_eight_variants() {
        let mut e = engine();
        for idx in 0..8u32 {
            let shape = LfoQuickShape::from_u32(idx).expect("valid quick shape");
            let r = e.lfo_apply_quick_shape(0, shape);
            assert!(r >= 0, "quick shape {idx} rejected");
            let g = e.params.lfo_params[0].graph;
            assert!(g.len() >= 2 && g.len() <= LFO_MAX_POINTS);
            // Spot-check characteristic values
            match shape {
                LfoQuickShape::InitTriangle => {
                    assert!((g.eval(0.0) - 0.0).abs() < 1e-4 && (g.eval(0.5) - 1.0).abs() < 1e-4);
                }
                LfoQuickShape::Sine => {
                    assert!((g.eval(0.0) - 0.5).abs() < 1e-3);
                    assert!((g.eval(0.25) - 1.0).abs() < 1e-3);
                    assert!((g.eval(0.75) - 0.0).abs() < 1e-3);
                }
                LfoQuickShape::SawDown => {
                    assert!((g.eval(0.0) - 1.0).abs() < 1e-4 && (g.eval(0.5) - 0.5).abs() < 1e-4);
                }
                LfoQuickShape::SawUp => {
                    assert!((g.eval(0.0) - 0.0).abs() < 1e-4 && (g.eval(0.5) - 0.5).abs() < 1e-4);
                }
                LfoQuickShape::Square => {
                    assert!((g.eval(0.25) - 1.0).abs() < 1e-4 && (g.eval(0.75) - 0.0).abs() < 1e-4);
                }
                LfoQuickShape::ExpDown => {
                    assert!(g.eval(0.0) > 0.99 && g.eval(0.5) < 0.35);
                }
                LfoQuickShape::RandomSH | LfoQuickShape::RandomSmooth => {}
            }
        }
        assert!(LfoQuickShape::from_u32(8).is_none());
    }

    #[test]
    fn clipboard_grid_link_and_json_round_trip() {
        let mut e = engine();
        let mut clip = LfoShapeClipboard::default();
        assert!(!clip.has_shape());

        // Apply ExpDown to LFO 0, copy to clipboard, paste to LFO 1
        e.lfo_apply_quick_shape(0, LfoQuickShape::ExpDown);
        let copied = e.lfo_copy_shape(0).unwrap();
        clip.copy(&copied);
        assert!(clip.has_shape());
        assert!(e.lfo_paste_shape(1, &clip.paste().unwrap()) > 0);
        assert!(same_points(
            &e.params.lfo_params[0].graph,
            &e.params.lfo_params[1].graph
        ));

        // Grid X/Y link: changing X updates Y and changing Y updates X
        assert!(e.lfo_set_grid_linked(0, 8.0, 0.0, true) > 0);
        assert_eq!(e.params.lfo_params[0].graph.grid_x, 8);
        assert_eq!(e.params.lfo_params[0].graph.grid_y, 8);
        assert!(e.lfo_set_grid_linked(0, 0.0, 12.0, true) > 0);
        assert_eq!(e.params.lfo_params[0].graph.grid_x, 12);
        assert_eq!(e.params.lfo_params[0].graph.grid_y, 12);
        // Unlinked changes only the specified axis
        assert!(e.lfo_set_grid_linked(0, 4.0, 0.0, false) > 0);
        assert_eq!(e.params.lfo_params[0].graph.grid_x, 4);
        assert_eq!(e.params.lfo_params[0].graph.grid_y, 12);

        // JSON export/import round-trip
        let json = e.lfo_export_json(0).unwrap();
        assert!(json.contains("\"grid_x\":4") && json.contains("\"grid_y\":12"));
        assert!(e.lfo_import_json(2, &json) > 0);
        assert!(same_points(
            &e.params.lfo_params[0].graph,
            &e.params.lfo_params[2].graph
        ));
        assert_eq!(e.params.lfo_params[2].graph.grid_x, 4);
        assert_eq!(e.params.lfo_params[2].graph.grid_y, 12);
        // Malformed JSON is rejected cleanly
        assert_eq!(e.lfo_import_json(2, "not json"), EDIT_REJECTED);
        assert_eq!(e.lfo_import_json(2, "{\"points\":[]}"), EDIT_REJECTED);
    }
}

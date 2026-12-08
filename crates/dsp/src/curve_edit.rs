//! Editor of a point curve (`ModCurve`): the VELO and NOTE response curves and a matrix row's custom curve.
//! The shell forwards pointer events in canvas pixels with the canvas size and draws `view`.

use crate::lfo_edit::fit_curve;
use crate::matrix::{
    ModCurve, CURVE_FIELD_DELAY, CURVE_FIELD_FALL, CURVE_FIELD_RISE, MOD_CURVE_POINTS, MOD_DELAY_MAX_BEATS,
    MOD_DELAY_MAX_MS, MOD_SLEW_MAX_MS,
};
use crate::modulation::bend_segment;

/// Margin around the plot, pixels.
pub const PAD: f32 = 6.0;
/// Hit radius of points and curve handles for a mouse or pen, and for touch.
pub const HIT_MOUSE: f32 = 8.0;
pub const HIT_TOUCH: f32 = 18.0;
/// Header of `view`: polyline pairs, points, handles, the point or handle being dragged (-1 none), and whether
/// that is a handle.
pub const VIEW_HEAD: usize = 5;
/// Gesture flags.
pub const FLAG_ALL: u32 = 1;
pub const FLAG_TOUCH: u32 = 2;
/// Gesture kinds.
pub const GESTURE_DOWN: u32 = 0;
pub const GESTURE_MOVE: u32 = 1;
pub const GESTURE_UP: u32 = 2;
pub const GESTURE_DOUBLE: u32 = 3;
pub const GESTURE_INIT: u32 = 4;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Drag {
    #[default]
    None,
    Point(usize),
    Handle(usize, bool),
}

/// Canvas size in pixels; maps curve coordinates (0..1, y up) to pixels and back.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub w: f32,
    pub h: f32,
}

impl Frame {
    pub fn new(w: f32, h: f32) -> Self {
        let ok = |v: f32| {
            if v.is_finite() {
                v.max(2.0 * PAD + 1.0)
            } else {
                2.0 * PAD + 1.0
            }
        };
        Self { w: ok(w), h: ok(h) }
    }

    pub fn px(&self, x: f32, y: f32) -> (f32, f32) {
        (PAD + x * (self.w - 2.0 * PAD), PAD + (1.0 - y) * (self.h - 2.0 * PAD))
    }

    pub fn unit(&self, px: f32, py: f32) -> (f32, f32) {
        let f = |v: f32| if v.is_finite() { v } else { 0.0 };
        (
            ((f(px) - PAD) / (self.w - 2.0 * PAD)).clamp(0.0, 1.0),
            (1.0 - (f(py) - PAD) / (self.h - 2.0 * PAD)).clamp(0.0, 1.0),
        )
    }
}

fn len(c: &ModCurve) -> usize {
    (c.n as usize).clamp(2, MOD_CURVE_POINTS)
}

fn points(c: &ModCurve) -> Vec<(f32, f32, f32)> {
    (0..len(c)).map(|i| (c.x[i], c.y[i], c.c[i])).collect()
}

/// The curve with `pts` as its points, everything else (on, slew, delay) kept.
fn with_points(c: &ModCurve, pts: &[(f32, f32, f32)]) -> ModCurve {
    let g = ModCurve::from_points(pts);
    ModCurve {
        n: g.n,
        x: g.x,
        y: g.y,
        c: g.c,
        ..*c
    }
}

/// The straight diagonal: every value passes unchanged.
pub fn is_identity(c: &ModCurve) -> bool {
    let d = ModCurve::default();
    len(c) == 2 && c.x[..2] == d.x[..2] && c.y[..2] == d.y[..2] && c.c[0] == 0.0
}

/// Middle of segment `i` for its curve handle, or None for a flat or vertical segment.
pub fn handle(c: &ModCurve, i: usize) -> Option<(f32, f32)> {
    let (a, b) = (i, i + 1);
    if b >= len(c) || c.x[b] - c.x[a] < 1e-4 || (c.y[b] - c.y[a]).abs() < 1e-4 {
        return None;
    }
    let x = 0.5 * (c.x[a] + c.x[b]);
    Some((x, c.y[a] + (c.y[b] - c.y[a]) * bend_segment(0.5, c.c[a])))
}

/// What a press at a pixel lands on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    None,
    Point(usize),
    Handle(usize),
}

pub fn hit(c: &ModCurve, f: Frame, px: f32, py: f32, touch: bool) -> Hit {
    let r = if touch { HIT_TOUCH } else { HIT_MOUSE };
    let near = |x: f32, y: f32| {
        let (qx, qy) = f.px(x, y);
        let d = (qx - px).hypot(qy - py);
        (d <= r).then_some(d)
    };
    let mut best = (f32::INFINITY, Hit::None);
    for i in 0..len(c) {
        if let Some(d) = near(c.x[i], c.y[i]) {
            if d < best.0 {
                best = (d, Hit::Point(i));
            }
        }
    }
    if best.1 != Hit::None {
        return best.1;
    }
    for i in 0..len(c) - 1 {
        if let Some(d) = handle(c, i).and_then(|(x, y)| near(x, y)) {
            if d < best.0 {
                best = (d, Hit::Handle(i));
            }
        }
    }
    best.1
}

/// Adds a point at (x, y) inside the segment it falls in; None when the curve is full or x is on an end.
pub fn add_point(c: &ModCurve, x: f32, y: f32) -> Option<ModCurve> {
    let n = len(c);
    if n >= MOD_CURVE_POINTS || x <= 0.0 || x >= 1.0 {
        return None;
    }
    let at = (1..n).find(|&k| c.x[k] > x).unwrap_or(n - 1);
    let mut p = points(c);
    p.insert(at, (x, y.clamp(0.0, 1.0), c.c[at - 1]));
    Some(with_points(c, &p))
}

/// Removes inner point `i`; the ends stay.
pub fn remove_point(c: &ModCurve, i: usize) -> Option<ModCurve> {
    let n = len(c);
    if i == 0 || i + 1 >= n {
        return None;
    }
    let mut p = points(c);
    p.remove(i);
    Some(with_points(c, &p))
}

/// Point `i` to (x, y): x stays between its neighbours and the ends keep theirs.
pub fn move_point(c: &ModCurve, i: usize, x: f32, y: f32) -> Option<ModCurve> {
    let n = len(c);
    if i >= n {
        return None;
    }
    let mut o = *c;
    if i > 0 && i + 1 < n {
        o.x[i] = x.clamp(c.x[i - 1], c.x[i + 1]);
    }
    o.y[i] = y.clamp(0.0, 1.0);
    Some(o)
}

/// Bends segment `i` so its middle sits at `y`; `all` bends every segment the same way.
pub fn bend(c: &ModCurve, i: usize, y: f32, all: bool) -> Option<ModCurve> {
    let n = len(c);
    if i + 1 >= n || (c.y[i + 1] - c.y[i]).abs() < 1e-6 {
        return None;
    }
    let k = fit_curve(c.y[i], y.clamp(0.0, 1.0), c.y[i + 1]);
    let mut o = *c;
    if all {
        o.c[..n - 1].fill(k);
    } else {
        o.c[i] = k;
    }
    Some(o)
}

fn is_time(f: usize) -> bool {
    matches!(f, CURVE_FIELD_RISE | CURVE_FIELD_FALL | CURVE_FIELD_DELAY)
}

/// Value of custom curve field `f` (`CURVE_FIELD_*`) at knob position `pos` (0..1): RISE, FALL and DELAY on a
/// cubic taper up to their limits (DELAY in beats on a square taper with `sync`), the switches off below the
/// middle.
pub fn field_value(f: usize, pos: f32, sync: bool) -> f32 {
    let p = if pos.is_finite() { pos.clamp(0.0, 1.0) } else { 0.0 };
    match f {
        CURVE_FIELD_DELAY if sync => MOD_DELAY_MAX_BEATS * p * p,
        CURVE_FIELD_DELAY => MOD_DELAY_MAX_MS * p * p * p,
        CURVE_FIELD_RISE | CURVE_FIELD_FALL => MOD_SLEW_MAX_MS * p * p * p,
        _ => (p >= 0.5) as u8 as f32,
    }
}

/// Knob position of value `v` of field `f` (the inverse of `field_value`).
pub fn field_pos(f: usize, v: f32, sync: bool) -> f32 {
    let v = if v.is_finite() { v.max(0.0) } else { 0.0 };
    match f {
        CURVE_FIELD_DELAY if sync => (v / MOD_DELAY_MAX_BEATS).sqrt().min(1.0),
        CURVE_FIELD_DELAY => (v / MOD_DELAY_MAX_MS).cbrt().min(1.0),
        CURVE_FIELD_RISE | CURVE_FIELD_FALL => (v / MOD_SLEW_MAX_MS).cbrt().min(1.0),
        _ => (v >= 0.5) as u8 as f32,
    }
}

/// Readout of value `v` of field `f`.
pub fn field_text(f: usize, v: f32, sync: bool) -> String {
    if !is_time(f) {
        return if v >= 0.5 { "ON" } else { "OFF" }.into();
    }
    if f == CURVE_FIELD_DELAY && sync {
        return format!("{v:.2} beats");
    }
    if v >= 1000.0 {
        format!("{:.2} s", v / 1000.0)
    } else if v >= 10.0 {
        format!("{v:.0} ms")
    } else {
        format!("{v:.1} ms")
    }
}

/// Pointer gestures on one curve editor at a time.
#[derive(Clone, Copy, Debug, Default)]
pub struct CurveEdit {
    drag: Drag,
    target: usize,
}

impl CurveEdit {
    /// One forwarded event on curve `c` of editor `target`. Returns the new curve when it changed, and the
    /// result code: -1 nothing taken (press on empty ground, refused edit), 0 taken but unchanged, 1 changed.
    #[allow(clippy::too_many_arguments)]
    pub fn gesture(
        &mut self,
        target: usize,
        c: &ModCurve,
        kind: u32,
        f: Frame,
        px: f32,
        py: f32,
        flags: u32,
    ) -> (i32, Option<ModCurve>) {
        let touch = flags & FLAG_TOUCH != 0;
        let (x, y) = f.unit(px, py);
        let changed = |o: Option<ModCurve>| match o {
            Some(g) if g != *c => (1, Some(g)),
            Some(_) => (0, None),
            None => (-1, None),
        };
        match kind {
            GESTURE_DOWN => {
                self.target = target;
                self.drag = match hit(c, f, px, py, touch) {
                    Hit::Point(i) => Drag::Point(i),
                    Hit::Handle(i) => Drag::Handle(i, flags & FLAG_ALL != 0),
                    Hit::None => Drag::None,
                };
                (if self.drag == Drag::None { -1 } else { 0 }, None)
            }
            GESTURE_MOVE if self.target == target => match self.drag {
                Drag::Point(i) => changed(move_point(c, i, x, y)),
                Drag::Handle(i, all) => changed(bend(c, i, y, all)),
                Drag::None => (-1, None),
            },
            GESTURE_UP => {
                let was = self.drag != Drag::None;
                self.drag = Drag::None;
                (if was { 0 } else { -1 }, None)
            }
            GESTURE_DOUBLE => {
                self.drag = Drag::None;
                match hit(c, f, px, py, touch) {
                    Hit::Point(i) => changed(remove_point(c, i)),
                    Hit::Handle(i) => {
                        let mut g = *c;
                        g.c[i] = 0.0;
                        changed(Some(g))
                    }
                    Hit::None => changed(add_point(c, x, y)),
                }
            }
            GESTURE_INIT => {
                self.drag = Drag::None;
                changed(Some(with_points(c, &points(&ModCurve::default()))))
            }
            _ => (-1, None),
        }
    }

    /// Writes what the editor draws for a `f` sized canvas into `out` and returns the length: `VIEW_HEAD`
    /// header [polyline pairs, points, handles, dragged index or -1, dragged is a handle], the polyline
    /// (x, y pixel pairs), the points (x, y), then per segment its handle (x, y, 1) or (0, 0, 0) without one.
    pub fn view(&self, target: usize, c: &ModCurve, f: Frame, out: &mut [f32]) -> usize {
        let n = len(c);
        let line = ((f.w - 2.0 * PAD).round() as usize / 2).clamp(16, 256);
        let need = VIEW_HEAD + 2 * line + 2 * n + 3 * (n - 1);
        if out.len() < need {
            return 0;
        }
        let (dragged, is_handle) = match (self.target == target, self.drag) {
            (true, Drag::Point(i)) => (i as f32, 0.0),
            (true, Drag::Handle(i, _)) => (i as f32, 1.0),
            _ => (-1.0, 0.0),
        };
        out[..VIEW_HEAD].copy_from_slice(&[line as f32, n as f32, (n - 1) as f32, dragged, is_handle]);
        let mut o = VIEW_HEAD;
        for k in 0..line {
            let x = k as f32 / (line - 1) as f32;
            let (px, py) = f.px(x, c.eval(x));
            out[o] = px;
            out[o + 1] = py;
            o += 2;
        }
        for i in 0..n {
            let (px, py) = f.px(c.x[i], c.y[i]);
            out[o] = px;
            out[o + 1] = py;
            o += 2;
        }
        for i in 0..n - 1 {
            let h = handle(c, i).map(|(x, y)| f.px(x, y));
            let (px, py, on) = h.map_or((0.0, 0.0, 0.0), |(a, b)| (a, b, 1.0));
            out[o..o + 3].copy_from_slice(&[px, py, on]);
            o += 3;
        }
        o
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const F: Frame = Frame { w: 112.0, h: 112.0 };

    fn at(x: f32, y: f32) -> (f32, f32) {
        F.px(x, y)
    }

    #[test]
    fn frame_maps_pixels_and_back() {
        let (px, py) = at(0.25, 0.75);
        assert_eq!((px, py), (31.0, 31.0));
        let (x, y) = F.unit(px, py);
        assert!((x - 0.25).abs() < 1e-6 && (y - 0.75).abs() < 1e-6);
        assert_eq!(F.unit(-50.0, 500.0), (0.0, 0.0), "outside the plot clamps");
    }

    #[test]
    fn double_click_adds_then_removes_a_point_and_ends_stay() {
        let mut ed = CurveEdit::default();
        let c = ModCurve::default();
        assert!(is_identity(&c));
        let (px, py) = at(0.5, 0.2);
        let (r, g) = ed.gesture(0, &c, GESTURE_DOUBLE, F, px, py, 0);
        assert_eq!(r, 1);
        let g = g.unwrap();
        assert_eq!(g.n, 3);
        assert!((g.x[1] - 0.5).abs() < 1e-6 && (g.y[1] - 0.2).abs() < 1e-6);
        assert!((g.eval(0.5) - 0.2).abs() < 1e-5);
        assert!(!is_identity(&g));
        let (px, py) = at(1.0, 1.0);
        assert_eq!(
            ed.gesture(0, &g, GESTURE_DOUBLE, F, px, py, 0).0,
            -1,
            "an end point stays"
        );
        let (px, py) = at(0.5, 0.2);
        let (r, h) = ed.gesture(0, &g, GESTURE_DOUBLE, F, px, py, 0);
        assert_eq!(r, 1);
        assert!(is_identity(&h.unwrap()));
    }

    #[test]
    fn dragging_a_point_keeps_it_between_its_neighbours_and_ends_keep_their_x() {
        let mut ed = CurveEdit::default();
        let c = ModCurve::from_points(&[(0.0, 0.0, 0.0), (0.4, 0.5, 0.0), (0.7, 0.6, 0.0), (1.0, 1.0, 0.0)]);
        let (px, py) = at(0.4, 0.5);
        assert_eq!(ed.gesture(0, &c, GESTURE_DOWN, F, px + 2.0, py, 0).0, 0);
        let (px, py) = at(0.95, 0.1);
        let (r, g) = ed.gesture(0, &c, GESTURE_MOVE, F, px, py, 0);
        assert_eq!(r, 1);
        let g = g.unwrap();
        assert!((g.x[1] - 0.7).abs() < 1e-6, "stops at the next point");
        assert!((g.y[1] - 0.1).abs() < 1e-5);
        assert_eq!(
            ed.gesture(1, &g, GESTURE_MOVE, F, px, py, 0).0,
            -1,
            "another editor's drag"
        );
        assert_eq!(ed.gesture(0, &g, GESTURE_UP, F, px, py, 0).0, 0);
        let (px, py) = at(0.0, 0.0);
        ed.gesture(0, &g, GESTURE_DOWN, F, px, py, 0);
        let (px, py) = at(0.5, 0.3);
        let g2 = ed.gesture(0, &g, GESTURE_MOVE, F, px, py, 0).1.unwrap();
        assert_eq!(g2.x[0], 0.0);
        assert!((g2.y[0] - 0.3).abs() < 1e-5, "an end moves up and down only");
    }

    #[test]
    fn dragging_a_handle_bends_its_segment_or_every_segment() {
        let mut ed = CurveEdit::default();
        let c = ModCurve::from_points(&[(0.0, 0.0, 0.0), (0.5, 0.5, 0.0), (1.0, 1.0, 0.0)]);
        let (hx, hy) = handle(&c, 0).unwrap();
        let (px, py) = at(hx, hy);
        assert_eq!(hit(&c, F, px, py, false), Hit::Handle(0));
        ed.gesture(0, &c, GESTURE_DOWN, F, px, py, 0);
        let (px, py) = at(hx, 0.4);
        let g = ed.gesture(0, &c, GESTURE_MOVE, F, px, py, 0).1.unwrap();
        assert!(
            (g.eval(0.25) - 0.4).abs() < 0.02,
            "the middle follows the pointer: {}",
            g.eval(0.25)
        );
        assert_eq!(g.c[1], 0.0, "the other segment is left alone");
        ed.gesture(0, &c, GESTURE_UP, F, px, py, 0);
        let (px, py) = at(hx, hy);
        ed.gesture(0, &c, GESTURE_DOWN, F, px, py, FLAG_ALL);
        let (px, py) = at(hx, 0.4);
        let g = ed.gesture(0, &c, GESTURE_MOVE, F, px, py, 0).1.unwrap();
        assert_eq!(g.c[0], g.c[1], "every segment bends");
    }

    #[test]
    fn touch_reaches_further_and_empty_ground_takes_nothing() {
        let c = ModCurve::default();
        let (px, py) = at(1.0, 1.0);
        assert_eq!(hit(&c, F, px - 14.0, py, false), Hit::None);
        assert_eq!(hit(&c, F, px - 14.0, py, true), Hit::Point(1));
        let mut ed = CurveEdit::default();
        let (px, py) = at(0.2, 0.9);
        assert_eq!(ed.gesture(0, &c, GESTURE_DOWN, F, px, py, 0).0, -1);
    }

    #[test]
    fn init_restores_the_diagonal_and_keeps_the_other_settings() {
        let mut ed = CurveEdit::default();
        let mut c = ModCurve::from_points(&[(0.0, 0.3, 0.5), (0.6, 0.9, 0.0), (1.0, 0.2, 0.0)]);
        c.on = true;
        c.rise_ms = 40.0;
        let g = ed.gesture(0, &c, GESTURE_INIT, F, 0.0, 0.0, 0).1.unwrap();
        assert!(is_identity(&g));
        assert!(g.on && g.rise_ms == 40.0);
        assert_eq!(
            ed.gesture(0, &g, GESTURE_INIT, F, 0.0, 0.0, 0).0,
            0,
            "already the diagonal"
        );
    }

    #[test]
    fn field_knobs_taper_round_trip_and_read_out() {
        use crate::matrix::{CURVE_FIELD_LINK, CURVE_FIELD_ON};
        assert_eq!(field_value(CURVE_FIELD_RISE, 1.0, false), MOD_SLEW_MAX_MS);
        assert_eq!(field_value(CURVE_FIELD_RISE, 0.5, false), MOD_SLEW_MAX_MS / 8.0);
        assert_eq!(field_value(CURVE_FIELD_DELAY, 0.5, true), MOD_DELAY_MAX_BEATS / 4.0);
        for f in [CURVE_FIELD_RISE, CURVE_FIELD_FALL, CURVE_FIELD_DELAY] {
            for sync in [false, true] {
                for k in 0..=10 {
                    let p = k as f32 / 10.0;
                    let back = field_pos(f, field_value(f, p, sync), sync);
                    assert!((back - p).abs() < 1e-4, "field {f} sync {sync} at {p}: {back}");
                }
            }
        }
        assert_eq!(field_value(CURVE_FIELD_ON, 0.7, false), 1.0);
        assert_eq!(field_value(CURVE_FIELD_LINK, 0.2, false), 0.0);
        assert_eq!(field_text(CURVE_FIELD_RISE, 1250.0, false), "1.25 s");
        assert_eq!(field_text(CURVE_FIELD_FALL, 40.0, false), "40 ms");
        assert_eq!(field_text(CURVE_FIELD_FALL, 2.5, false), "2.5 ms");
        assert_eq!(field_text(CURVE_FIELD_DELAY, 2.0, true), "2.00 beats");
        assert_eq!(field_text(CURVE_FIELD_LINK, 1.0, false), "ON");
    }

    #[test]
    fn view_lists_line_points_and_handles_in_pixels() {
        let ed = CurveEdit::default();
        let c = ModCurve::from_points(&[(0.0, 0.0, 0.0), (0.5, 0.5, 0.0), (1.0, 0.5, 0.0)]);
        let mut out = [0.0_f32; 2048];
        let n = ed.view(0, &c, F, &mut out);
        let line = out[0] as usize;
        assert_eq!(line, 50);
        assert_eq!(&out[1..5], &[3.0, 2.0, -1.0, 0.0]);
        assert_eq!(n, VIEW_HEAD + 2 * line + 2 * 3 + 3 * 2);
        assert_eq!(&out[VIEW_HEAD..VIEW_HEAD + 2], &[PAD, F.h - PAD]);
        let pts = VIEW_HEAD + 2 * line;
        assert_eq!(&out[pts + 2..pts + 4], &[56.0, 56.0]);
        let hs = pts + 6;
        assert_eq!(out[hs + 2], 1.0);
        assert_eq!(out[hs + 5], 0.0, "a flat segment has no handle");
        assert_eq!(ed.view(0, &c, F, &mut out[..10]), 0, "too small a buffer");
    }
}

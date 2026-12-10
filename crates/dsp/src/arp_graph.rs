//! Arp pattern graph: the pattern's note events drawn on a grid of time (pattern ticks, two per 16th) against
//! step numbers, and the gestures that edit them. The shell forwards pointer events in canvas pixels and draws
//! `view`; the graph shows only while the arp SHAPE is Pattern.

use crate::arp::{ArpPattern, PatNote, PAT_NOTES, PAT_ROW_MAX, PAT_ROW_MIN, SHAPE_PATTERN};
use crate::curve_edit::{FLAG_ALL, FLAG_TOUCH, GESTURE_DOUBLE, GESTURE_DOWN, GESTURE_MOVE, GESTURE_UP};
use crate::BassSynthEngine;

/// Pattern ticks per 16th.
pub const TICKS_PER_STEP: u8 = 2;
/// Rows always shown: step numbers 1 to 8, widened to every row a note uses.
const ROWS_LO: i8 = 1;
const ROWS_HI: i8 = 8;
/// Pixels from a note's right end that resize it.
const EDGE: f32 = 6.0;
const EDGE_TOUCH: f32 = 14.0;
/// View header: [ticks, lowest row, highest row, grid lines, notes, dragged note or -1].
pub const VIEW_HEAD: usize = 6;
/// Per grid line: [x0, y0, x1, y1, kind] (0 a 16th, 1 a beat, 2 a row, 3 the row of step 1).
pub const LINE_STRIDE: usize = 5;
/// Per note: [x, y, w, h, accent, row].
pub const NOTE_STRIDE: usize = 6;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Drag {
    #[default]
    None,
    /// Note, tick and row offset of the press from the note's start.
    Move(usize, i32, i32),
    Resize(usize),
}

/// The grid on a `w` x `h` canvas for a pattern.
#[derive(Clone, Copy, Debug)]
struct Grid {
    ticks: i32,
    lo: i8,
    hi: i8,
    cw: f32,
    rh: f32,
}

impl Grid {
    fn of(p: &ArpPattern, w: f32, h: f32) -> Self {
        let ticks = p.length.max(1) as i32 * TICKS_PER_STEP as i32;
        let used = p.notes.iter().filter(|n| n.len > 0);
        let lo = used.clone().map(|n| n.row).min().unwrap_or(ROWS_LO).min(ROWS_LO);
        let hi = used.map(|n| n.row).max().unwrap_or(ROWS_HI).max(ROWS_HI);
        let ok = |v: f32| if v.is_finite() { v.max(1.0) } else { 1.0 };
        let rows = (hi - lo + 1) as f32;
        Self {
            ticks,
            lo,
            hi,
            cw: ok(w) / ticks as f32,
            rh: ok(h) / rows,
        }
    }

    fn x(&self, tick: i32) -> f32 {
        tick as f32 * self.cw
    }

    fn y(&self, row: i8) -> f32 {
        (self.hi - row) as f32 * self.rh
    }

    /// Tick and row under a pixel (the tick snapped down to a 16th when `snap`).
    fn at(&self, px: f32, py: f32, snap: bool) -> (i32, i8) {
        let f = |v: f32| if v.is_finite() { v } else { 0.0 };
        let mut t = (f(px) / self.cw).floor() as i32;
        if snap {
            t -= t.rem_euclid(TICKS_PER_STEP as i32);
        }
        let r = self.hi as i32 - (f(py) / self.rh).floor() as i32;
        (
            t.clamp(0, self.ticks - 1),
            r.clamp(PAT_ROW_MIN as i32, PAT_ROW_MAX as i32) as i8,
        )
    }

    fn note_hit(&self, p: &ArpPattern, px: f32, py: f32, touch: bool) -> Option<(usize, bool)> {
        let edge = if touch { EDGE_TOUCH } else { EDGE };
        p.notes.iter().enumerate().rev().find_map(|(i, n)| {
            if n.len == 0 {
                return None;
            }
            let (x0, x1) = (self.x(n.start as i32), self.x(n.start as i32 + n.len as i32));
            let y0 = self.y(n.row);
            let inside = px >= x0 && px < x1 + edge * 0.5 && py >= y0 && py < y0 + self.rh;
            inside.then_some((i, px >= x1 - edge))
        })
    }
}

/// Pointer gestures on the pattern graph.
#[derive(Clone, Copy, Debug, Default)]
pub struct ArpGraph {
    drag: Drag,
}

impl ArpGraph {
    /// One forwarded event (`curve_edit::GESTURE_*`; `FLAG_ALL` with a double click toggles the accent).
    /// -1 nothing taken, 0 taken but unchanged, 1 the pattern changed.
    #[allow(clippy::too_many_arguments)]
    pub fn gesture(&mut self, p: &mut ArpPattern, kind: u32, px: f32, py: f32, w: f32, h: f32, flags: u32) -> i32 {
        let g = Grid::of(p, w, h);
        let touch = flags & FLAG_TOUCH != 0;
        match kind {
            GESTURE_DOWN => {
                self.drag = match g.note_hit(p, px, py, touch) {
                    Some((i, true)) => Drag::Resize(i),
                    Some((i, false)) => {
                        let (t, r) = g.at(px, py, false);
                        let n = p.notes[i];
                        Drag::Move(i, t - n.start as i32, r as i32 - n.row as i32)
                    }
                    None => Drag::None,
                };
                if self.drag == Drag::None {
                    -1
                } else {
                    0
                }
            }
            GESTURE_MOVE => {
                let before = p.notes;
                match self.drag {
                    Drag::Move(i, dt, dr) => {
                        let (t, r) = g.at(px, py, false);
                        let n = p.notes[i];
                        let step = TICKS_PER_STEP as i32;
                        let start = (t - dt + step / 2).div_euclid(step) * step;
                        let start = start.clamp(0, (g.ticks - n.len as i32).max(0));
                        let row = (r as i32 - dr).clamp(PAT_ROW_MIN as i32, PAT_ROW_MAX as i32) as i8;
                        p.notes[i] = PatNote::new(start as u8, n.len, row, n.accent);
                    }
                    Drag::Resize(i) => {
                        let n = p.notes[i];
                        let step = TICKS_PER_STEP as i32;
                        let end = (px / g.cw / step as f32).round() as i32 * step;
                        let len = (end - n.start as i32).clamp(1, g.ticks - n.start as i32);
                        p.notes[i] = PatNote::new(n.start, len as u8, n.row, n.accent);
                    }
                    Drag::None => return -1,
                }
                (p.notes != before) as i32
            }
            GESTURE_UP => {
                let was = self.drag != Drag::None;
                self.drag = Drag::None;
                if was {
                    0
                } else {
                    -1
                }
            }
            GESTURE_DOUBLE => {
                self.drag = Drag::None;
                match g.note_hit(p, px, py, touch) {
                    Some((i, _)) if flags & FLAG_ALL != 0 => {
                        p.notes[i].accent = !p.notes[i].accent;
                        1
                    }
                    Some((i, _)) => {
                        p.notes[i] = PatNote::default();
                        1
                    }
                    None => {
                        let Some(free) = p.notes.iter().position(|n| n.len == 0) else {
                            return -1;
                        };
                        let (t, r) = g.at(px, py, true);
                        p.notes[free] = PatNote::new(t as u8, TICKS_PER_STEP, r, false);
                        1
                    }
                }
            }
            _ => -1,
        }
    }

    /// One forwarded event on the accent lane, a strip under the graph as wide as it (`w` pixels): a double
    /// click or double tap at `px` toggles the accent of the events sounding at that time, all on when any
    /// is off. -1 nothing taken, 1 the pattern changed.
    pub fn accent_gesture(&mut self, p: &mut ArpPattern, kind: u32, px: f32, w: f32) -> i32 {
        if kind != GESTURE_DOUBLE {
            return -1;
        }
        let g = Grid::of(p, w, 1.0);
        let (t, _) = g.at(px, 0.0, false);
        let hit: Vec<usize> = (0..PAT_NOTES)
            .filter(|&i| {
                let n = p.notes[i];
                n.len > 0 && (n.start as i32..n.start as i32 + n.len as i32).contains(&t)
            })
            .collect();
        if hit.is_empty() {
            return -1;
        }
        let on = hit.iter().any(|&i| !p.notes[i].accent);
        hit.iter().for_each(|&i| p.notes[i].accent = on);
        1
    }

    /// What the graph draws on a `w` x `h` canvas, into `out`: `VIEW_HEAD` header, the grid lines
    /// (`LINE_STRIDE` each), the notes (`NOTE_STRIDE` each). Returns the length, 0 when `out` is too short.
    pub fn view(&self, p: &ArpPattern, w: f32, h: f32, out: &mut [f32]) -> usize {
        let g = Grid::of(p, w, h);
        let steps = g.ticks / TICKS_PER_STEP as i32;
        let rows = (g.hi - g.lo + 1) as i32;
        let lines = (steps + 1 + rows + 1) as usize;
        let notes: Vec<usize> = (0..PAT_NOTES).filter(|&i| p.notes[i].len > 0).collect();
        let need = VIEW_HEAD + lines * LINE_STRIDE + notes.len() * NOTE_STRIDE;
        if out.len() < need {
            return 0;
        }
        let dragged = match self.drag {
            Drag::Move(i, _, _) | Drag::Resize(i) => i as f32,
            Drag::None => -1.0,
        };
        out[..VIEW_HEAD].copy_from_slice(&[
            g.ticks as f32,
            g.lo as f32,
            g.hi as f32,
            lines as f32,
            notes.len() as f32,
            dragged,
        ]);
        let mut o = VIEW_HEAD;
        let (wx, hy) = (g.x(g.ticks), g.y(g.lo - 1));
        for s in 0..=steps {
            let x = g.x(s * TICKS_PER_STEP as i32);
            let kind = if s % 4 == 0 { 1.0 } else { 0.0 };
            out[o..o + LINE_STRIDE].copy_from_slice(&[x, 0.0, x, hy, kind]);
            o += LINE_STRIDE;
        }
        for r in 0..=rows {
            let row = g.hi - r as i8 + 1;
            let y = r as f32 * g.rh;
            let kind = if row == 1 { 3.0 } else { 2.0 };
            out[o..o + LINE_STRIDE].copy_from_slice(&[0.0, y, wx, y, kind]);
            o += LINE_STRIDE;
        }
        for &i in &notes {
            let n = p.notes[i];
            out[o..o + NOTE_STRIDE].copy_from_slice(&[
                g.x(n.start as i32),
                g.y(n.row),
                n.len as f32 * g.cw,
                g.rh,
                n.accent as u8 as f32,
                n.row as f32,
            ]);
            o += NOTE_STRIDE;
        }
        o
    }
}

impl BassSynthEngine {
    /// The pattern graph shows: the arp SHAPE is Pattern.
    pub fn arp_graph_on(&self) -> bool {
        self.params.arp_params.shape == SHAPE_PATTERN
    }

    /// A pointer event on the pattern graph of the selected arp slot (see `ArpGraph::gesture`); -1 while the
    /// SHAPE is not Pattern.
    #[allow(clippy::too_many_arguments)]
    pub fn arp_graph_gesture(&mut self, kind: u32, px: f32, py: f32, w: f32, h: f32, flags: u32) -> i32 {
        if !self.arp_graph_on() {
            return -1;
        }
        let mut g = self.arp_graph;
        let r = g.gesture(&mut self.params.arp_params.pat, kind, px, py, w, h, flags);
        self.arp_graph = g;
        r
    }

    /// A pointer event on the accent lane under the pattern graph (`ArpGraph::accent_gesture`); -1 while the
    /// SHAPE is not Pattern.
    pub fn arp_accent_gesture(&mut self, kind: u32, px: f32, w: f32) -> i32 {
        if !self.arp_graph_on() {
            return -1;
        }
        let mut g = self.arp_graph;
        let r = g.accent_gesture(&mut self.params.arp_params.pat, kind, px, w);
        self.arp_graph = g;
        r
    }

    /// What the pattern graph draws (`ArpGraph::view`); 0 while the SHAPE is not Pattern, so the graph hides.
    pub fn arp_graph_view(&self, w: f32, h: f32, out: &mut [f32]) -> usize {
        if !self.arp_graph_on() {
            return 0;
        }
        self.arp_graph.view(&self.params.arp_params.pat, w, h, out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: f32 = 320.0;
    const H: f32 = 160.0;

    fn empty() -> ArpPattern {
        ArpPattern {
            notes: [PatNote::default(); PAT_NOTES],
            ..ArpPattern::default()
        }
    }

    /// Pixel in the middle of tick `t`, row `r`, on the default 1..8 rows of a 16-step pattern.
    fn px(t: i32, r: i8) -> (f32, f32) {
        let g = Grid::of(&empty(), W, H);
        (g.x(t) + 0.5 * g.cw, g.y(r) + 0.5 * g.rh)
    }

    #[test]
    fn graph_rows_are_step_numbers_and_widen_to_the_notes_used() {
        let g = Grid::of(&empty(), W, H);
        assert_eq!((g.ticks, g.lo, g.hi), (32, 1, 8));
        let mut p = empty();
        p.notes[0] = PatNote::new(0, 2, -2, false);
        p.notes[1] = PatNote::new(4, 2, 12, false);
        let g = Grid::of(&p, W, H);
        assert_eq!((g.lo, g.hi), (-2, 12));
        assert_eq!(g.at(px(5, 3).0, 0.0, false).1, 12, "the top row is the highest");
    }

    #[test]
    fn graph_add_move_resize_and_delete_an_event() {
        let mut a = ArpGraph::default();
        let mut p = empty();
        let (x, y) = px(5, 3);
        assert_eq!(a.gesture(&mut p, GESTURE_DOUBLE, x, y, W, H, 0), 1);
        assert_eq!(p.notes[0], PatNote::new(4, 2, 3, false), "snapped to the 16th");
        let (x, y) = px(4, 3);
        assert_eq!(a.gesture(&mut p, GESTURE_DOWN, x, y, W, H, 0), 0);
        let (x, y) = px(10, 5);
        assert_eq!(a.gesture(&mut p, GESTURE_MOVE, x, y, W, H, 0), 1);
        assert_eq!(p.notes[0], PatNote::new(10, 2, 5, false));
        a.gesture(&mut p, GESTURE_UP, x, y, W, H, 0);
        let g = Grid::of(&p, W, H);
        let (ex, ey) = (g.x(12) - 1.0, g.y(5) + 0.5 * g.rh);
        assert_eq!(a.gesture(&mut p, GESTURE_DOWN, ex, ey, W, H, 0), 0);
        assert_eq!(a.gesture(&mut p, GESTURE_MOVE, g.x(16), ey, W, H, 0), 1);
        assert_eq!(p.notes[0].len, 6, "the end lands on a 16th");
        a.gesture(&mut p, GESTURE_UP, 0.0, 0.0, W, H, 0);
        let (x, y) = px(11, 5);
        assert_eq!(a.gesture(&mut p, GESTURE_DOUBLE, x, y, W, H, FLAG_ALL), 1);
        assert!(p.notes[0].accent, "Alt double click toggles the accent");
        assert_eq!(a.gesture(&mut p, GESTURE_DOUBLE, x, y, W, H, 0), 1);
        assert_eq!(p.notes[0].len, 0, "a double click on an event removes it");
        assert_eq!(
            a.gesture(&mut p, GESTURE_DOWN, x, y, W, H, 0),
            -1,
            "empty ground takes nothing"
        );
    }

    #[test]
    fn a_moved_event_stays_inside_the_pattern() {
        let mut a = ArpGraph::default();
        let mut p = empty();
        p.notes[3] = PatNote::new(28, 4, 2, false);
        let (x, y) = px(29, 2);
        a.gesture(&mut p, GESTURE_DOWN, x, y, W, H, 0);
        let (x, y) = px(31, 2);
        a.gesture(&mut p, GESTURE_MOVE, x + 200.0, y, W, H, 0);
        assert_eq!(p.notes[3].start, 28, "the end stays at the pattern end");
    }

    #[test]
    fn view_lists_grid_lines_and_notes_and_hides_unless_the_shape_is_pattern() {
        let mut e = BassSynthEngine::new(48_000.0);
        let mut out = vec![0.0_f32; 4096];
        e.set_param(1900, 0.0);
        assert_eq!(e.arp_graph_view(W, H, &mut out), 0);
        assert!(!e.arp_graph_on());
        assert_eq!(e.arp_graph_gesture(GESTURE_DOUBLE, 10.0, 10.0, W, H, 0), -1);
        e.set_param(1900, SHAPE_PATTERN as f32);
        let n = e.arp_graph_view(W, H, &mut out);
        let notes = out[4] as usize;
        assert_eq!(notes, 16, "the default pattern");
        let lines = out[3] as usize;
        assert_eq!(lines, 17 + 9);
        assert_eq!(n, VIEW_HEAD + lines * LINE_STRIDE + notes * NOTE_STRIDE);
        assert_eq!(out[VIEW_HEAD + 4], 1.0, "the first line is a beat");
        let first = VIEW_HEAD + lines * LINE_STRIDE;
        assert_eq!(
            &out[first..first + 2],
            &[0.0, 7.0 * H / 8.0],
            "the first event: step 1 at tick 0"
        );
        assert_eq!(out[first + 4], 1.0, "accented");
        let (x, y) = (out[first] + 1.0, out[first + 1] + 1.0);
        assert_eq!(e.arp_graph_gesture(GESTURE_DOUBLE, x, y, W, H, 0), 1);
        assert_eq!(e.get_param(5100), 0.0, "the note parameter follows the edit");
    }

    #[test]
    fn a_double_tap_on_the_accent_lane_toggles_the_accent_of_the_events_at_that_time() {
        let mut a = ArpGraph::default();
        let mut p = empty();
        p.notes[0] = PatNote::new(4, 4, 1, false);
        p.notes[1] = PatNote::new(6, 2, 3, true);
        p.notes[2] = PatNote::new(12, 2, 2, false);
        let x = |t: i32| px(t, 1).0;
        assert_eq!(
            a.accent_gesture(&mut p, GESTURE_DOWN, x(6), W),
            -1,
            "a single press does nothing"
        );
        assert_eq!(a.accent_gesture(&mut p, GESTURE_DOUBLE, x(6), W), 1);
        assert!(p.notes[0].accent && p.notes[1].accent, "any off: all on");
        assert!(!p.notes[2].accent, "a later event keeps its accent");
        assert_eq!(a.accent_gesture(&mut p, GESTURE_DOUBLE, x(7), W), 1);
        assert!(!p.notes[0].accent && !p.notes[1].accent, "all on: all off");
        assert_eq!(a.accent_gesture(&mut p, GESTURE_DOUBLE, x(4), W), 1);
        assert!(
            p.notes[0].accent && !p.notes[1].accent,
            "only the events sounding at the tap"
        );
        assert_eq!(a.accent_gesture(&mut p, GESTURE_DOUBLE, x(20), W), -1, "no event there");
    }

    #[test]
    fn the_accent_lane_takes_touch_only_under_the_pattern_shape() {
        let mut e = BassSynthEngine::new(48_000.0);
        e.set_param(1900, 0.0);
        assert_eq!(e.arp_accent_gesture(GESTURE_DOUBLE, 1.0, W), -1);
        e.set_param(1900, SHAPE_PATTERN as f32);
        let before = e.get_param(5100);
        assert_eq!(e.arp_accent_gesture(GESTURE_DOUBLE, 1.0, W), 1);
        assert_ne!(e.get_param(5100), before, "the note parameter follows the accent");
    }
}

//! The MIX page, the MATRIX page and the filter panel: their readouts, switch rules, drawn geometry, and what a drag
//! or key on their faders, sliders, curve thumbnails and filter displays does to a value. The shell forwards the raw
//! events and draws what these return.

use crate::knob::{round_half_up, FLAG_SHIFT, GESTURE_DRAG, GESTURE_KEY, GESTURE_PRESS, GESTURE_RELEASE};
use crate::math::{freq_to_norm, norm_to_freq};
use crate::midi_map::MidiAction;
use crate::param_meta::{self, ParamMeta};
use crate::ui_law;
use crate::BassSynthEngine;

pub const FILTER_BASE: u32 = 180;
const FILTER_STRIDE: u32 = 10;
pub const FILTER_SERIES: u32 = 5;
const FILTER1_OUT: u32 = 2332;
pub const SLOT_CUTOFF: u32 = 2;
pub const SLOT_RES: u32 = 3;
/// Resonance at the top of a filter display.
pub const RES_MAX: f32 = 0.98;
/// Source routes up to this one feed a filter (F1, F2, both); the rest are MAIN, DIRECT, NONE.
const ROUTE_BOTH: f64 = 2.0;
const BAL_END: f32 = 0.001;
/// Grid lines of a filter display.
pub const PAD_GRID_HZ: [f32; 3] = [100.0, 1000.0, 10_000.0];
const DB_TOP: f32 = 22.0;
const DB_BOTTOM: f32 = -30.0;
const DB_SPAN: f32 = 30.0;
const DB_HEIGHT: f32 = 0.46;
const PAD_INSET_PX: f32 = 8.0;
const PAD_HANDLE_R: f32 = 5.5;
const PAD_HANDLE_RING: f32 = 2.0;
const PAD_MINI_LINE: f32 = 1.4;
const PAD_STEP_PX: usize = 2;
const STEREO_DB: f32 = 0.05;
pub const CANVAS_MIN_W: f32 = 40.0;
pub const CANVAS_MIN_H: f32 = 24.0;
const MAX_DPR: f32 = 2.0;
/// Below this a curve bend reads as linear.
const LINEAR_BEND: f32 = 0.005;
/// Below this the matrix row's aux curve reads as unused, and an output above it as full.
const AUX_OUTPUT_FULL: f32 = 0.999;
/// The CRV thumbnail's 24 x 24 view box: the curve spans 2..22 on both axes.
const THUMB_LO: f64 = 2.0;
const THUMB_SPAN: f64 = 20.0;
/// The OUT graph keeps this many px clear at each edge.
const GRAPH_PAD: f32 = 1.0;
const GRAPH_PAD_Y: f32 = 2.0;

/// The page control a drag or key moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    /// A vertical level fader on the level law (`ui_law::fader_pos`).
    Fader = 0,
    /// A horizontal slider on the param's taper; bipolar sliders snap to 0.
    Slider = 1,
    /// A matrix curve bend (-1..1) dragged up or down.
    Bend = 2,
}

impl Control {
    pub fn from_u32(v: u32) -> Option<Self> {
        [Self::Fader, Self::Slider, Self::Bend]
            .into_iter()
            .find(|c| *c as u32 == v)
    }
}

const FADER_FINE: f64 = 5.0;
const FADER_KEY: f64 = 0.02;
const FADER_KEY_FINE: f64 = 0.004;
const SLIDER_FINE: f64 = 0.2;
const SLIDER_SNAP: f64 = 0.015;
const SLIDER_GRID: f64 = 200.0;
const SLIDER_KEY: f64 = 0.05;
const SLIDER_KEY_FINE: f64 = 0.01;
const BEND_PX: f64 = 90.0;
const BEND_SNAP: f64 = 0.03;
const BEND_GRID: f64 = 100.0;
const BEND_KEY: f64 = 0.05;

/// A drag in progress on a page control: where it started (px), the control's length (px) and the start value in
/// the control's own units (a fader position, a slider fraction, a bend).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drag {
    start: f64,
    size: f64,
    from: f64,
}

fn fine(flags: u32, normal: f64, shift: f64) -> f64 {
    if flags & FLAG_SHIFT != 0 {
        shift
    } else {
        normal
    }
}

/// What a gesture (`knob::GESTURE_*`) on control `kind` of param `m`, now at `cur`, does. PRESS at `pos` px on a
/// control `size` px long starts `drag`; DRAG to `pos` px (up or right is `pos` growing) gives a value; RELEASE ends
/// the drag; KEY steps by `pos` (+1 / -1). Returns the new value, if any.
#[allow(clippy::too_many_arguments)]
pub fn control_gesture(
    kind: Control,
    m: &ParamMeta,
    cur: f32,
    drag: &mut Option<Drag>,
    gesture: u32,
    flags: u32,
    pos: f64,
    size: f64,
) -> Option<f32> {
    let bipolar = m.min < 0.0;
    let own = |v: f32| -> f64 {
        match kind {
            Control::Fader => ui_law::fader_pos(m, v) as f64,
            Control::Slider => param_meta::to_norm(m, v) as f64,
            Control::Bend => v as f64,
        }
    };
    match gesture {
        GESTURE_PRESS => {
            *drag = Some(Drag {
                start: pos,
                size: if size > 0.0 { size } else { 1.0 },
                from: own(cur),
            });
            None
        }
        GESTURE_RELEASE => {
            *drag = None;
            None
        }
        GESTURE_DRAG => {
            let d = (*drag)?;
            let moved = pos - d.start;
            Some(match kind {
                Control::Fader => {
                    ui_law::fader_value(m, (d.from + moved / (d.size * fine(flags, 1.0, FADER_FINE))) as f32)
                }
                Control::Slider => {
                    let mut v =
                        param_meta::from_norm(m, (d.from + moved / d.size * fine(flags, 1.0, SLIDER_FINE)) as f32)
                            as f64;
                    if bipolar && v.abs() < SLIDER_SNAP {
                        v = 0.0;
                    }
                    (round_half_up(v * SLIDER_GRID) / SLIDER_GRID) as f32
                }
                Control::Bend => {
                    let mut v = (d.from + moved / BEND_PX).clamp(-1.0, 1.0);
                    if v.abs() < BEND_SNAP {
                        v = 0.0;
                    }
                    (round_half_up(v * BEND_GRID) / BEND_GRID) as f32
                }
            })
        }
        GESTURE_KEY if pos != 0.0 => {
            let dir = pos.signum();
            Some(match kind {
                Control::Fader => {
                    ui_law::fader_value(m, (own(cur) + dir * fine(flags, FADER_KEY, FADER_KEY_FINE)) as f32)
                }
                Control::Slider => (cur as f64 + dir * fine(flags, SLIDER_KEY, SLIDER_KEY_FINE))
                    .clamp(m.min as f64, m.max as f64) as f32,
                Control::Bend => (cur as f64 + dir * BEND_KEY).clamp(-1.0, 1.0) as f32,
            })
        }
        _ => None,
    }
}

/// Drags in progress on page controls, by param id.
pub type Drags = Vec<(u32, Drag)>;

/// Param `slot` of filter `f` (0 or 1).
pub fn filter_param(f: u32, slot: u32) -> u32 {
    FILTER_BASE + f.min(1) * FILTER_STRIDE + slot
}

/// The enable switch of mixer channel `c`: SUB, OSC A-C, NOISE, FILTER 1, FILTER 2.
pub fn channel_enable_param(c: u32) -> u32 {
    match c {
        0 => 160,
        1..=3 => 100 + 20 * (c - 1),
        4 => 170,
        _ => filter_param(c - 5, 0),
    }
}

/// A switch param at `v` is on.
pub fn is_on(v: f32) -> bool {
    v >= 0.5
}

/// The entry a menu param at `v` shows.
pub fn menu_index(v: f32) -> i32 {
    round_half_up(v as f64) as i32
}

/// The next entry of `order` from the entry at `cur`, `dir` places on, wrapping.
pub fn cycle_step(order: &[u8], cur: f32, dir: i32) -> u8 {
    let n = order.len() as i32;
    if n == 0 {
        return 0;
    }
    let id = menu_index(cur);
    let i = order.iter().position(|&t| t as i32 == id).unwrap_or(0) as i32;
    order[(i + dir).rem_euclid(n) as usize]
}

/// The output menu entry of a source whose route is at `v`: FILTER for any filter route, then MAIN, DIRECT, NONE.
pub fn source_route_entry(v: f32) -> i32 {
    let e = menu_index(v);
    if e as f64 <= ROUTE_BOTH {
        0
    } else {
        e - ROUTE_BOTH as i32
    }
}

/// The filter balance knob shows while the source's route (at `v`) feeds a filter.
pub fn balance_shown(v: f32) -> bool {
    menu_index(v) as f64 <= ROUTE_BOTH
}

/// Filter 1's output menu entry: FILTER 2 in series, else 1 + its output (MAIN, DIRECT, NONE).
pub fn filter1_route_entry(series: f32, out: f32) -> i32 {
    if is_on(series) {
        0
    } else {
        1 + menu_index(out)
    }
}

/// The params entry `i` of Filter 1's output menu sets: (series, output if any).
pub fn filter1_route_pick(i: u32) -> (f32, Option<f32>) {
    if i == 0 {
        (1.0, None)
    } else {
        (0.0, Some((i - 1) as f32))
    }
}

/// Whether a `mix_filter_split` answer `m` says the channel feeds filter `f`.
pub fn split_feeds(m: f32, f: u32) -> bool {
    m >= 0.0 && (m as u32) & (1 << f.min(1)) != 0
}

/// Filter pan readout: C, or L / R and the percent off centre.
pub fn filter_pan_text(v: f32) -> String {
    let p = round_half_up((v as f64 - 0.5) * 200.0) as i64;
    match p {
        0 => "C".into(),
        p if p < 0 => format!("L{}", -p),
        p => format!("R{p}"),
    }
}

/// Mixer pan readout: C, or the signed percent.
pub fn mix_pan_text(v: f32) -> String {
    let n = round_half_up(v as f64 * 100.0) as i64;
    match n {
        0 => "C".into(),
        n if n > 0 => format!("+{n}"),
        n => format!("{n}"),
    }
}

/// A 0..1 value as a whole percent.
pub fn percent_text(v: f32) -> String {
    format!("{}%", round_half_up(v as f64 * 100.0) as i64)
}

/// Filter balance readout: F1 or F2 at the ends, else the split in percent.
pub fn balance_text(v: f32) -> String {
    if v < BAL_END {
        "F1".into()
    } else if v > 1.0 - BAL_END {
        "F2".into()
    } else {
        let v = v as f64;
        format!(
            "{}:{}",
            round_half_up((1.0 - v) * 100.0) as i64,
            round_half_up(v * 100.0) as i64
        )
    }
}

/// Matrix slider readout: the percent, signed on a bipolar slider.
pub fn slider_text(v: f32, bipolar: bool) -> String {
    let sign = if bipolar && v > 0.0 { "+" } else { "" };
    format!("{sign}{}", percent_text(v))
}

/// Curve bend readout: -1..1 as 0..100%.
pub fn bend_text(c: f32) -> String {
    format!("{}%", round_half_up(50.0 + c as f64 * 50.0) as i64)
}

/// The CRV thumbnail shows as linear (grey): no bend and no custom curve playing.
pub fn bend_linear(c: f32, custom_on: bool) -> bool {
    c.abs() < LINEAR_BEND && !custom_on
}

/// The matrix row's AUX button lights: an aux source, a reduced output, an aux curve or an inverted aux is set.
pub fn aux_in_use(aux: f32, out: f32, aux_curve: f32, inv: f32) -> bool {
    menu_index(aux) != 0 || out < AUX_OUTPUT_FULL || aux_curve.abs() > LINEAR_BEND || is_on(inv)
}

/// The OUT graph draws grey: the row is bypassed or has no source.
pub fn graph_dim(bypass: f32, src: f32) -> bool {
    is_on(bypass) || menu_index(src) == 0
}

/// A CSS percentage with one decimal.
pub fn css_pct(t: f32) -> String {
    format!("{:.1}%", t as f64 * 100.0)
}

/// A level fader at `v`, with a modulation range `modr` (lo, hi in knob fractions from the value): the thumb and
/// fill position, and the bottom and height of the modulation bar, as fractions of the track.
pub fn fader_view(m: &ParamMeta, v: f32, modr: Option<(f32, f32)>) -> (f32, Option<(f32, f32)>) {
    let t = ui_law::fader_pos(m, v);
    let bar = modr.map(|(lo, hi)| {
        let a = param_meta::to_norm(m, v);
        let at = |o: f32| ui_law::fader_pos(m, param_meta::from_norm(m, a + o));
        let l = at(lo);
        (l, at(hi) - l)
    });
    (t, bar)
}

/// A matrix slider at `v`: the fill's left edge and width and the thumb, as fractions of the track.
pub fn slider_view(m: &ParamMeta, v: f32) -> (f32, f32, f32) {
    let t = param_meta::to_norm(m, v);
    let a = if m.min < 0.0 { param_meta::to_norm(m, 0.0) } else { 0.0 };
    (a.min(t), (t - a).abs(), t)
}

/// Device pixel ratio a page canvas draws at.
pub fn canvas_dpr(raw: f32) -> f32 {
    if raw.is_finite() && raw > 0.0 {
        raw.min(MAX_DPR)
    } else {
        1.0
    }
}

/// Backing size of a canvas side laid out `rect` CSS px at `dpr`, at least `min`; a hidden canvas (no layout size)
/// keeps `current`.
pub fn canvas_side(rect: f32, dpr: f32, current: f32, min: f32) -> f32 {
    if rect > 0.0 {
        min.max((rect * dpr).round())
    } else {
        current
    }
}

/// Cutoff and resonance at a pointer `x`, `y` px from the top left of a filter display `w` x `h` px.
pub fn pad_point(x: f32, y: f32, w: f32, h: f32) -> (f32, f32) {
    let nx = (x / if w > 0.0 { w } else { 1.0 }).clamp(0.0, 1.0);
    let ny = (1.0 - y / if h > 0.0 { h } else { 1.0 }).clamp(0.0, 1.0);
    (norm_to_freq(nx), ny * RES_MAX)
}

/// The y px of `db` on a filter display `h` px tall: 0 dB in the middle, -30..+22 dB shown.
pub fn db_y(db: f32, h: f32) -> f32 {
    h * 0.5 - (db.clamp(DB_BOTTOM, DB_TOP) / DB_SPAN) * (h * DB_HEIGHT)
}

/// The cutoff / resonance handle of a filter display `w` x `h` px at `dpr`.
pub fn pad_handle(cutoff: f32, res: f32, w: f32, h: f32, dpr: f32) -> (f32, f32) {
    let x = freq_to_norm(cutoff) * w;
    let y = h - (res / RES_MAX) * (h - 2.0 * PAD_INSET_PX * dpr) - PAD_INSET_PX * dpr;
    (x, y)
}

/// Polyline (x, y px pairs, every 2 px) of channel `off` (0 left, `bins` right) of a dB curve on a `w` x `h`
/// display; a missing curve draws flat at 0 dB.
pub fn curve_trace(curve: Option<&[f32]>, bins: usize, off: usize, w: f32, h: f32, out: &mut Vec<f32>) {
    let wi = w.max(0.0) as usize;
    let span = (w - 1.0).max(1.0);
    for i in (0..wi).step_by(PAD_STEP_PX) {
        let db = match curve {
            Some(c) if bins >= 2 && c.len() >= off + bins => {
                let t = (i as f32 / span) * (bins - 1) as f32;
                let k = (t.floor() as usize).min(bins - 2);
                c[off + k] + (c[off + k + 1] - c[off + k]) * (t - k as f32)
            }
            _ => 0.0,
        };
        out.push(i as f32);
        out.push(db_y(db, h));
    }
}

/// Whether the left and right halves of a curve differ enough to draw both.
pub fn curve_stereo(curve: &[f32], bins: usize) -> bool {
    curve.len() >= 2 * bins && (0..bins).any(|k| (curve[k] - curve[bins + k]).abs() > STEREO_DB)
}

/// Floats before the traces in `pad_view`.
pub const PAD_HEAD: usize = 12;

/// A filter display `w` x `h` px at `dpr`, as floats: [lit, stereo, line width, handle radius (0: none), handle
/// x, y, handle ring width, grid count, grid x px (3), points per trace], then the left trace and, when stereo,
/// the right one (x, y px pairs). `trace` is the theme's line width in CSS px; a `mini` display has no grid or handle
/// and a thinner line.
#[allow(clippy::too_many_arguments)]
pub fn pad_view(
    curve: &[f32],
    bins: usize,
    lit: bool,
    cutoff: f32,
    res: f32,
    w: f32,
    h: f32,
    dpr: f32,
    mini: bool,
    trace: f32,
) -> Vec<f32> {
    let stereo = curve_stereo(curve, bins);
    let mut left = Vec::new();
    curve_trace(Some(curve), bins, 0, w, h, &mut left);
    let mut right = Vec::new();
    if stereo {
        curve_trace(Some(curve), bins, bins, w, h, &mut right);
    }
    let (hx, hy) = pad_handle(cutoff, res, w, h, dpr);
    let b = |x: bool| if x { 1.0 } else { 0.0 };
    let mut out = vec![
        b(lit),
        b(stereo),
        if mini { PAD_MINI_LINE } else { trace } * dpr,
        if mini { 0.0 } else { PAD_HANDLE_R * dpr },
        hx,
        hy,
        PAD_HANDLE_RING * dpr,
        if mini { 0.0 } else { PAD_GRID_HZ.len() as f32 },
    ];
    out.extend(PAD_GRID_HZ.map(|f| freq_to_norm(f) * w));
    out.push((left.len() / 2) as f32);
    out.extend(left);
    out.extend(right);
    out
}

/// SVG path of a CRV thumbnail through `ys` (0..1, evenly spread over x) in its 24 x 24 view box.
pub fn bend_path(ys: &[f32]) -> String {
    use std::fmt::Write;
    let mut d = String::new();
    let span = (ys.len().max(2) - 1) as f64;
    for (i, &y) in ys.iter().enumerate() {
        let x = i as f64 / span;
        let _ = write!(
            d,
            "{}{:.1} {:.1}",
            if i == 0 { 'M' } else { 'L' },
            THUMB_LO + x * THUMB_SPAN,
            THUMB_LO + THUMB_SPAN - y as f64 * THUMB_SPAN
        );
    }
    d
}

/// The OUT graph of a matrix row through `ys` (-1..1, evenly spread over x) on a `w` x `h` px canvas: x, y px
/// pairs, then the y of its zero line.
pub fn out_graph_points(ys: &[f32], w: f32, h: f32, out: &mut Vec<f32>) {
    let span = (ys.len().max(2) - 1) as f32;
    for (i, &y) in ys.iter().enumerate() {
        let x = i as f32 / span;
        out.push(GRAPH_PAD + x * (w - 2.0 * GRAPH_PAD));
        out.push(h / 2.0 - y * (h / 2.0 - GRAPH_PAD_Y));
    }
}

impl BassSynthEngine {
    /// A pointer on filter `f`'s display at page time `event_ms`: `x`, `y` px from its top left, `w` x `h` px.
    /// Queues the cutoff and resonance it points at.
    #[allow(clippy::too_many_arguments)]
    pub fn filter_pad_input(&mut self, f: u32, x: f32, y: f32, w: f32, h: f32, event_ms: f64) {
        let (cutoff, res) = pad_point(x, y, w, h);
        let at = self.input_frame(event_ms);
        self.queue_input(
            at,
            MidiAction::Param {
                id: filter_param(f, SLOT_CUTOFF),
                value: cutoff,
            },
        );
        self.queue_input(
            at,
            MidiAction::Param {
                id: filter_param(f, SLOT_RES),
                value: res,
            },
        );
    }

    /// Entry `i` of Filter 1's output menu at page time `event_ms`: series into Filter 2, or an output.
    pub fn filter1_route_input(&mut self, i: u32, event_ms: f64) {
        let (series, out) = filter1_route_pick(i);
        let at = self.input_frame(event_ms);
        self.queue_input(
            at,
            MidiAction::Param {
                id: FILTER_SERIES,
                value: series,
            },
        );
        if let Some(out) = out {
            self.queue_input(
                at,
                MidiAction::Param {
                    id: FILTER1_OUT,
                    value: out,
                },
            );
        }
    }

    /// A gesture on page control `kind` of param `id` at page time `event_ms` (`control_gesture`), run on the
    /// value the engine holds; `drags` keeps the drags in progress. True when it queued a value.
    #[allow(clippy::too_many_arguments)]
    pub fn page_control_input(
        &mut self,
        drags: &mut Drags,
        kind: u32,
        id: u32,
        gesture: u32,
        flags: u32,
        pos: f64,
        size: f64,
        event_ms: f64,
    ) -> bool {
        let (Some(kind), Some(m)) = (Control::from_u32(kind), param_meta::meta(id)) else {
            return false;
        };
        let at = drags.iter().position(|(d, _)| *d == id);
        let mut drag = at.map(|i| drags[i].1);
        let value = control_gesture(kind, m, self.get_param(id), &mut drag, gesture, flags, pos, size);
        match (at, drag) {
            (Some(i), Some(d)) => drags[i].1 = d,
            (Some(i), None) => {
                drags.swap_remove(i);
            }
            (None, Some(d)) => drags.push((id, d)),
            (None, None) => {}
        }
        let Some(value) = value else { return false };
        self.input_at(event_ms, MidiAction::Param { id, value });
        true
    }

    /// Flips whether channel `c` feeds filter `f` (the filter panel's IN switches).
    pub fn mix_toggle_filter_split(&mut self, c: usize, f: u32) {
        let (a, b) = self.mix_filter_split(c);
        if f == 0 {
            self.mix_set_filter_split(c, !a, b);
        } else {
            self.mix_set_filter_split(c, a, !b);
        }
    }

    /// Whether anything reaches filter `f`: an enabled source routed to it or, for Filter 2, an enabled Filter 1
    /// in series.
    pub fn filter_fed(&self, f: u32) -> bool {
        let f = f.min(1);
        let src = (0..crate::mixer::NUM_MIX_SOURCES).any(|c| {
            let (a, b) = self.mix_filter_split(c);
            is_on(self.get_param(channel_enable_param(c as u32))) && if f == 0 { a } else { b }
        });
        src || (f == 1 && is_on(self.get_param(FILTER_SERIES)) && is_on(self.get_param(filter_param(0, 0))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::param_meta::meta;

    #[test]
    fn filter_params_and_channel_switches() {
        assert_eq!(filter_param(0, 2), 182);
        assert_eq!(filter_param(1, 3), 193);
        assert_eq!(filter_param(7, 0), 190);
        assert_eq!(
            (0..7).map(channel_enable_param).collect::<Vec<_>>(),
            [160, 100, 120, 140, 170, 180, 190]
        );
        assert!(is_on(0.5) && !is_on(0.49));
        assert_eq!(menu_index(2.5), 3);
        assert_eq!(menu_index(1.49), 1);
    }

    #[test]
    fn filter_types_step_round_the_menu_order() {
        let order = [3u8, 0, 7, 1];
        assert_eq!(cycle_step(&order, 0.0, 1), 7);
        assert_eq!(cycle_step(&order, 1.0, 1), 3, "wraps forward");
        assert_eq!(cycle_step(&order, 3.0, -1), 1, "wraps back");
        assert_eq!(cycle_step(&order, 42.0, 1), 0, "unknown starts at the first");
        assert_eq!(cycle_step(&[], 1.0, 1), 0);
    }

    #[test]
    fn source_and_filter_routes_map_to_their_menu_entries() {
        assert_eq!(
            [0.0, 1.0, 2.0, 3.0, 4.0, 5.0].map(source_route_entry),
            [0, 0, 0, 1, 2, 3]
        );
        assert!(balance_shown(2.0) && !balance_shown(3.0));
        assert_eq!(filter1_route_entry(1.0, 2.0), 0);
        assert_eq!(filter1_route_entry(0.0, 0.0), 1);
        assert_eq!(filter1_route_entry(0.0, 2.0), 3);
        assert_eq!(filter1_route_pick(0), (1.0, None));
        assert_eq!(filter1_route_pick(3), (0.0, Some(2.0)));
        assert!(split_feeds(1.0, 0) && !split_feeds(1.0, 1));
        assert!(split_feeds(3.0, 1));
        assert!(!split_feeds(-1.0, 0), "not answered yet");
    }

    #[test]
    fn readouts_match_the_page() {
        assert_eq!(filter_pan_text(0.5), "C");
        assert_eq!(filter_pan_text(0.25), "L50");
        assert_eq!(filter_pan_text(1.0), "R100");
        assert_eq!(mix_pan_text(0.0), "C");
        assert_eq!(mix_pan_text(0.35), "+35");
        assert_eq!(mix_pan_text(-1.0), "-100");
        assert_eq!(percent_text(0.426), "43%");
        assert_eq!(balance_text(0.0), "F1");
        assert_eq!(balance_text(1.0), "F2");
        assert_eq!(balance_text(0.25), "75:25");
        assert_eq!(slider_text(0.5, true), "+50%");
        assert_eq!(slider_text(-0.5, true), "-50%");
        assert_eq!(slider_text(0.5, false), "50%");
        assert_eq!(bend_text(-1.0), "0%");
        assert_eq!(bend_text(0.0), "50%");
        assert_eq!(bend_text(0.5), "75%");
        assert_eq!(css_pct(0.4567), "45.7%");
    }

    #[test]
    fn matrix_row_rules() {
        assert!(bend_linear(0.004, false));
        assert!(!bend_linear(0.004, true));
        assert!(!bend_linear(0.2, false));
        assert!(!aux_in_use(0.0, 1.0, 0.0, 0.0));
        assert!(aux_in_use(3.0, 1.0, 0.0, 0.0));
        assert!(aux_in_use(0.0, 0.5, 0.0, 0.0));
        assert!(aux_in_use(0.0, 1.0, -0.2, 0.0));
        assert!(aux_in_use(0.0, 1.0, 0.0, 1.0));
        assert!(graph_dim(1.0, 4.0));
        assert!(graph_dim(0.0, 0.0));
        assert!(!graph_dim(0.0, 4.0));
    }

    #[test]
    fn matrix_sliders_reset_to_their_defaults() {
        let s = crate::matrix::slot_field_id(0, 2);
        let o = crate::matrix::slot_field_id(0, 8);
        assert_eq!(meta(s).unwrap().default, 0.0, "amount resets to 0");
        assert_eq!(meta(o).unwrap().default, 1.0, "output resets to full");
    }

    #[test]
    fn fader_and_slider_views_follow_their_laws() {
        let m = meta(2344).unwrap();
        let (t, bar) = fader_view(m, 0.0, None);
        assert_eq!(t, ui_law::fader_pos(m, 0.0));
        assert!(bar.is_none());
        let (_, bar) = fader_view(m, m.min, Some((0.0, 0.5)));
        let (lo, len) = bar.unwrap();
        assert_eq!(lo, 0.0);
        assert!(len > 0.0);
        let amt = meta(crate::matrix::slot_field_id(0, 2)).unwrap();
        let (l, w, t) = slider_view(amt, 0.5);
        assert!(amt.min < 0.0);
        assert!((l - 0.5).abs() < 1e-6 && (w - 0.25).abs() < 1e-6 && (t - 0.75).abs() < 1e-6);
        let (l, w, t) = slider_view(amt, -1.0);
        assert_eq!((l, t), (0.0, 0.0));
        assert!((w - 0.5).abs() < 1e-6);
    }

    #[test]
    fn canvases_size_to_their_layout() {
        assert_eq!(canvas_dpr(3.0), 2.0);
        assert_eq!(canvas_dpr(0.0), 1.0);
        assert_eq!(canvas_dpr(f32::NAN), 1.0);
        assert_eq!(canvas_side(100.4, 2.0, 7.0, CANVAS_MIN_W), 201.0);
        assert_eq!(canvas_side(10.0, 1.0, 7.0, CANVAS_MIN_W), 40.0);
        assert_eq!(canvas_side(0.0, 2.0, 7.0, CANVAS_MIN_W), 7.0, "hidden: keeps its size");
    }

    #[test]
    fn the_filter_pad_maps_a_pointer_to_cutoff_and_resonance() {
        let (c, r) = pad_point(0.0, 100.0, 200.0, 100.0);
        assert_eq!((c, r), (20.0, 0.0));
        let (c, r) = pad_point(400.0, -5.0, 200.0, 100.0);
        assert!((c - 20_000.0).abs() < 1.0);
        assert_eq!(r, RES_MAX);
        let (c, r) = pad_point(100.0, 50.0, 200.0, 100.0);
        assert!((c - norm_to_freq(0.5)).abs() < 1e-3);
        assert!((r - 0.49).abs() < 1e-6);
        let (_, r) = pad_point(0.0, 0.0, 0.0, 0.0);
        assert_eq!(r, RES_MAX, "a size of 0 reads as 1 px");
    }

    #[test]
    fn the_filter_display_maps_db_and_the_handle() {
        assert_eq!(db_y(0.0, 100.0), 50.0);
        assert!((db_y(-30.0, 100.0) - 96.0).abs() < 1e-4);
        assert_eq!(db_y(-90.0, 100.0), db_y(-30.0, 100.0), "clamped low");
        assert_eq!(db_y(40.0, 100.0), db_y(22.0, 100.0), "clamped high");
        let (x, y) = pad_handle(20.0, 0.0, 200.0, 100.0, 1.0);
        assert_eq!((x, y), (0.0, 92.0));
        let (_, y) = pad_handle(20.0, RES_MAX, 200.0, 100.0, 2.0);
        assert!((y - 16.0).abs() < 1e-4);
    }

    #[test]
    fn filter_curves_trace_every_two_px_and_show_stereo() {
        let bins = 4;
        let mut c = vec![0.0f32; 2 * bins];
        c[..bins].copy_from_slice(&[0.0, 30.0, 0.0, -30.0]);
        c[bins..].copy_from_slice(&[0.0, 30.0, 0.0, -30.0]);
        assert!(!curve_stereo(&c, bins));
        let mut out = Vec::new();
        curve_trace(Some(&c), bins, 0, 7.0, 100.0, &mut out);
        assert_eq!(out.len(), 8, "x = 0, 2, 4, 6");
        assert_eq!(out[0], 0.0);
        assert_eq!(out[1], 50.0);
        assert_eq!(out[6], 6.0);
        assert!((out[7] - db_y(-30.0, 100.0)).abs() < 1e-4);
        let mut flat = Vec::new();
        curve_trace(None, bins, 0, 4.0, 100.0, &mut flat);
        assert_eq!(flat, [0.0, 50.0, 2.0, 50.0]);
        c[bins + 1] = 20.0;
        assert!(curve_stereo(&c, bins));
        let v = pad_view(&c, bins, true, 1000.0, 0.5, 8.0, 50.0, 2.0, false, 2.0);
        assert_eq!(&v[..4], &[1.0, 1.0, 4.0, 11.0]);
        assert_eq!(v[7], 3.0);
        assert_eq!(v[11], 4.0);
        assert_eq!(v.len(), PAD_HEAD + 2 * 2 * 4);
        let mini = pad_view(&c, bins, false, 1000.0, 0.5, 8.0, 50.0, 1.0, true, 2.0);
        assert_eq!((mini[0], mini[2], mini[3], mini[7]), (0.0, PAD_MINI_LINE, 0.0, 0.0));
    }

    #[test]
    fn thumbnails_and_graphs_map_into_their_boxes() {
        assert_eq!(bend_path(&[0.0, 0.5, 1.0]), "M2.0 22.0L12.0 12.0L22.0 2.0");
        let mut out = Vec::new();
        out_graph_points(&[1.0, -1.0], 56.0, 32.0, &mut out);
        assert_eq!(out, [1.0, 2.0, 55.0, 30.0]);
    }

    #[test]
    fn faders_drag_and_step_on_the_level_law() {
        let m = meta(2344).unwrap();
        let mut d = None;
        assert_eq!(
            control_gesture(Control::Fader, m, 0.0, &mut d, GESTURE_DRAG, 0, 10.0, 0.0),
            None,
            "no drag yet"
        );
        control_gesture(Control::Fader, m, 0.0, &mut d, GESTURE_PRESS, 0, 100.0, 200.0);
        let t0 = ui_law::fader_pos(m, 0.0);
        let v = control_gesture(Control::Fader, m, 0.0, &mut d, GESTURE_DRAG, 0, 120.0, 0.0).unwrap();
        assert!((v - ui_law::fader_value(m, t0 + 0.1)).abs() < 1e-4);
        let fine = control_gesture(Control::Fader, m, 0.0, &mut d, GESTURE_DRAG, FLAG_SHIFT, 120.0, 0.0).unwrap();
        assert!((fine - ui_law::fader_value(m, t0 + 0.02)).abs() < 1e-4);
        control_gesture(Control::Fader, m, 0.0, &mut d, GESTURE_RELEASE, 0, 0.0, 0.0);
        assert!(d.is_none());
        let up = control_gesture(Control::Fader, m, 0.0, &mut d, GESTURE_KEY, 0, 1.0, 0.0).unwrap();
        assert!((up - ui_law::fader_value(m, t0 + 0.02)).abs() < 1e-4);
        let down = control_gesture(Control::Fader, m, 0.0, &mut d, GESTURE_KEY, FLAG_SHIFT, -1.0, 0.0).unwrap();
        assert!((down - ui_law::fader_value(m, t0 - 0.004)).abs() < 1e-4);
        assert_eq!(
            control_gesture(Control::Fader, m, 0.0, &mut d, GESTURE_KEY, 0, 0.0, 0.0),
            None
        );
    }

    #[test]
    fn sliders_drag_snap_and_step() {
        let m = meta(crate::matrix::slot_field_id(0, 2)).unwrap();
        let mut d = None;
        control_gesture(Control::Slider, m, 0.0, &mut d, GESTURE_PRESS, 0, 50.0, 100.0);
        let v = control_gesture(Control::Slider, m, 0.0, &mut d, GESTURE_DRAG, 0, 75.0, 0.0).unwrap();
        assert_eq!(v, param_meta::from_norm(m, 0.75));
        let v = control_gesture(Control::Slider, m, 0.0, &mut d, GESTURE_DRAG, 0, 50.5, 0.0).unwrap();
        assert_eq!(v, 0.0, "snaps to 0 near the middle");
        let v = control_gesture(Control::Slider, m, 0.0, &mut d, GESTURE_DRAG, FLAG_SHIFT, 75.0, 0.0).unwrap();
        assert!((v - 0.1).abs() < 1e-6, "fine drag: a fifth");
        let v = control_gesture(Control::Slider, m, 0.33, &mut d, GESTURE_DRAG, 0, 51.3, 0.0).unwrap();
        assert!((v * 200.0 - (v * 200.0).round()).abs() < 1e-4, "on the 1/200 grid");
        assert_eq!(
            control_gesture(Control::Slider, m, 0.98, &mut d, GESTURE_KEY, 0, 1.0, 0.0),
            Some(m.max)
        );
        let v = control_gesture(Control::Slider, m, 0.5, &mut d, GESTURE_KEY, FLAG_SHIFT, -1.0, 0.0).unwrap();
        assert!((v - 0.49).abs() < 1e-6);
    }

    #[test]
    fn bends_drag_snap_and_step() {
        let m = meta(crate::matrix::slot_field_id(0, 6)).unwrap();
        let mut d = None;
        control_gesture(Control::Bend, m, 0.0, &mut d, GESTURE_PRESS, 0, 0.0, 0.0);
        assert_eq!(
            control_gesture(Control::Bend, m, 0.0, &mut d, GESTURE_DRAG, 0, 45.0, 0.0),
            Some(0.5)
        );
        assert_eq!(
            control_gesture(Control::Bend, m, 0.0, &mut d, GESTURE_DRAG, 0, 2.0, 0.0),
            Some(0.0),
            "snaps"
        );
        assert_eq!(
            control_gesture(Control::Bend, m, 0.0, &mut d, GESTURE_DRAG, 0, 900.0, 0.0),
            Some(1.0)
        );
        assert_eq!(
            control_gesture(Control::Bend, m, 0.98, &mut d, GESTURE_KEY, 0, 1.0, 0.0),
            Some(1.0)
        );
        let v = control_gesture(Control::Bend, m, 0.5, &mut d, GESTURE_KEY, 0, -1.0, 0.0).unwrap();
        assert!((v - 0.45).abs() < 1e-6);
        assert_eq!(Control::from_u32(2), Some(Control::Bend));
        assert_eq!(Control::from_u32(3), None);
    }

    #[test]
    fn the_engine_runs_page_gestures_on_its_own_values() {
        let mut e = BassSynthEngine::new(48_000.0);
        let mut drags = Drags::new();
        let id = crate::matrix::slot_field_id(0, 6);
        assert!(!e.page_control_input(&mut drags, 2, id, GESTURE_PRESS, 0, 0.0, 0.0, 0.0));
        assert_eq!(drags.len(), 1);
        assert!(e.page_control_input(&mut drags, 2, id, GESTURE_DRAG, 0, 45.0, 0.0, 0.0));
        e.flush_inputs(&mut []);
        assert_eq!(e.get_param(id), 0.5);
        e.page_control_input(&mut drags, 2, id, GESTURE_RELEASE, 0, 0.0, 0.0, 0.0);
        assert!(drags.is_empty());
        assert!(!e.page_control_input(&mut drags, 9, id, GESTURE_KEY, 0, 1.0, 0.0, 0.0));
        e.filter_pad_input(1, 0.0, 0.0, 100.0, 50.0, 0.0);
        e.filter1_route_input(2, 0.0);
        e.flush_inputs(&mut []);
        assert_eq!(e.get_param(filter_param(1, SLOT_CUTOFF)), 20.0);
        assert_eq!(e.get_param(filter_param(1, SLOT_RES)), RES_MAX);
        assert_eq!(e.get_param(FILTER_SERIES), 0.0);
        assert_eq!(e.get_param(FILTER1_OUT), 1.0);
        e.filter1_route_input(0, 0.0);
        e.flush_inputs(&mut []);
        assert_eq!(e.get_param(FILTER_SERIES), 1.0);
    }

    #[test]
    fn split_switches_flip_one_filter_and_feeding_follows() {
        let mut e = BassSynthEngine::new(48_000.0);
        for c in 0..crate::mixer::NUM_MIX_SOURCES {
            e.mix_set_filter_split(c, false, false);
        }
        e.set_param(FILTER_SERIES, 0.0);
        assert!(!e.filter_fed(0) && !e.filter_fed(1));
        e.set_param(channel_enable_param(1), 1.0);
        e.mix_toggle_filter_split(1, 1);
        assert_eq!(e.mix_filter_split(1), (false, true));
        assert!(!e.filter_fed(0) && e.filter_fed(1));
        e.mix_toggle_filter_split(1, 1);
        assert_eq!(e.mix_filter_split(1), (false, false));
        e.set_param(FILTER_SERIES, 1.0);
        e.set_param(filter_param(0, 0), 1.0);
        assert!(e.filter_fed(1), "Filter 1 in series feeds Filter 2");
    }
}

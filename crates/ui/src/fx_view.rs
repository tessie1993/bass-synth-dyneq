//! FX rack page view laws: module display draw lists, meters, the sidechain preview, which controls show, menu
//! steps and popup placement. The shell paints the draw lists as they come.

use bass_synth_dsp::filter::FILTER_MENU_ORDER;
use bass_synth_dsp::fx::curve::FxCurve;
use bass_synth_dsp::labels::{MOD_SOURCE, SC_AUDIO_SOURCE, SC_DURATION, SC_MODE};
use bass_synth_dsp::math::freq_to_norm;
use bass_synth_dsp::param_meta::meta;
use bass_synth_dsp::sidechain as sc;
use bass_synth_dsp::{sc_history, telemetry};

/// Draw ops; a record is [op, style, a, b, c, d].
pub const OPS: [&str; 6] = ["BEGIN", "MOVE", "LINE", "STROKE", "FILL", "RECT"];
pub const RECORD: usize = 6;
const BEGIN: f32 = 0.0;
const MOVE: f32 = 1.0;
const LINE: f32 = 2.0;
const STROKE: f32 = 3.0;
const FILL: f32 = 4.0;
const RECT: f32 = 5.0;

pub const STYLES: [&str; 16] = [
    "GRID",
    "AXIS",
    "TRACE",
    "TRACE_ALT",
    "FADE",
    "FADE_ALT",
    "WELL",
    "GR",
    "BAND",
    "BAND_EDGE",
    "ACT_UP",
    "ACT_DOWN",
    "SC_TRACE",
    "SC_MARK",
    "SC_MARK_HOT",
    "SC_KEY",
];
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Style {
    Grid,
    Axis,
    Trace,
    TraceAlt,
    Fade,
    FadeAlt,
    Well,
    Gr,
    Band,
    BandEdge,
    ActUp,
    ActDown,
    ScTrace,
    ScMark,
    ScMarkHot,
    ScKey,
}

/// Module displays, by the name the control table gives them.
pub const DISPS: [&str; 8] = ["dist", "eq", "delay", "filter", "comp", "ott", "hyper", "reverb"];
pub const DISP_DIST: u32 = 0;
pub const DISP_EQ: u32 = 1;
pub const DISP_DELAY: u32 = 2;
pub const DISP_FILTER: u32 = 3;
pub const DISP_COMP: u32 = 4;
pub const DISP_OTT: u32 = 5;
pub const DISP_HYPER: u32 = 6;
pub const DISP_REVERB: u32 = 7;

const DIST_FILTER_MODE: u32 = 2070;
const COMP_THRESH: u32 = 1461;
const MB_PARAMS: [u32; 5] = [2080, 2081, 2082, 2083, 2084];
/// Hyper/Dimension display params: unison, rate, detune, dim_size, dim_mix, mix.
const HYPER_PARAMS: [u32; 6] = [2077, 2076, 277, 278, 279, 276];
/// Reverb display params: mode (room/plate/hall), size, predelay_ms, damp, low_cut, high_cut, mix, decay_s.
const REVERB_PARAMS: [u32; 8] = [2113, 1456, 2112, 1457, 2110, 2111, 1459, 2114];
const FX_FILTER_TYPE: u32 = 2126;
const CURVE_MAX: usize = 1024;
const COMP_METER_W: f32 = 12.0;
const COMP_GAP: f32 = 4.0;
const COMP_MIN_DB: f32 = -60.0;
const COMP_MAX_DB: f32 = 6.0;
const COMP_GR_MAX: f32 = 24.0;
const MB_RANGE_DB: f32 = 12.0;
const DIST_FILTER_GAP: f32 = 4.0;
const SC_FLOOR_DB: f32 = -24.0;
const SC_KEY_FLOOR_DB: f32 = -60.0;

#[derive(Default)]
struct Draw(Vec<f32>);

impl Draw {
    fn op(&mut self, op: f32, style: Style, v: [f32; 4]) {
        self.0
            .extend_from_slice(&[op, style as u8 as f32, v[0], v[1], v[2], v[3]]);
    }
    fn begin(&mut self) {
        self.op(BEGIN, Style::Grid, [0.0; 4]);
    }
    fn move_to(&mut self, x: f32, y: f32) {
        self.op(MOVE, Style::Grid, [x, y, 0.0, 0.0]);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.op(LINE, Style::Grid, [x, y, 0.0, 0.0]);
    }
    fn stroke(&mut self, s: Style) {
        self.op(STROKE, s, [0.0; 4]);
    }
    fn fill(&mut self, s: Style, y0: f32, y1: f32) {
        self.op(FILL, s, [y0, y1, 0.0, 0.0]);
    }
    fn rect(&mut self, s: Style, x: f32, y: f32, w: f32, h: f32) {
        self.op(RECT, s, [x, y, w, h]);
    }
    fn poly(&mut self, pts: impl Iterator<Item = (f32, f32)>) {
        for (i, (x, y)) in pts.enumerate() {
            if i == 0 {
                self.move_to(x, y);
            } else {
                self.line_to(x, y);
            }
        }
    }
}

fn fin(v: f32) -> f32 {
    if v.is_finite() {
        v
    } else {
        0.0
    }
}

/// x of point `i` of `n` across `w`.
fn spread(i: usize, n: usize, w: f32) -> f32 {
    i as f32 / (n.max(2) - 1) as f32 * w
}

/// A bar height: its size, or 1 px when it is empty.
fn bar(v: f32) -> f32 {
    let a = v.abs();
    if a > 0.0 {
        a
    } else {
        1.0
    }
}

/// Points of a preview curve `span` px wide: one per 2 px and one more, 2..1024.
pub fn curve_points(span: f32) -> usize {
    let n = (fin(span) / 2.0).ceil() + 1.0;
    (n.max(0.0) as usize).clamp(2, CURVE_MAX)
}

/// Param ids a display reads, in the order `draw` takes them.
pub fn params(disp: u32) -> &'static [u32] {
    match disp {
        DISP_DIST => &[DIST_FILTER_MODE],
        DISP_COMP => &[COMP_THRESH],
        DISP_OTT => &MB_PARAMS,
        DISP_HYPER => &HYPER_PARAMS,
        DISP_REVERB => &REVERB_PARAMS,
        _ => &[],
    }
}

/// Telemetry slot of a display's live meter.
pub fn meter(disp: u32) -> Option<usize> {
    match disp {
        DISP_COMP => Some(telemetry::FX_COMP_GR),
        DISP_OTT => Some(telemetry::FX_MULTIBAND_GAIN),
        _ => None,
    }
}

fn dist_half(w: f32, p: &[f32]) -> f32 {
    if p.first().copied().unwrap_or(0.0) >= 0.5 {
        w / 2.0
    } else {
        w
    }
}

fn comp_width(w: f32) -> f32 {
    w - COMP_METER_W - COMP_GAP
}

/// The two preview curves a display draws for a `w` px canvas: (FxCurve kind, points), 0 points for none.
pub fn curves(disp: u32, w: f32, p: &[f32]) -> [(u32, usize); 2] {
    let one = |k: FxCurve, span: f32| [(k as u32, curve_points(span)), (0, 0)];
    match disp {
        DISP_DIST => {
            let half = dist_half(w, p);
            let filter = if half < w {
                (FxCurve::DistFilter as u32, curve_points(w - half - DIST_FILTER_GAP))
            } else {
                (0, 0)
            };
            [(FxCurve::DistShape as u32, curve_points(2.0 * half)), filter]
        }
        DISP_EQ => one(FxCurve::Eq, w),
        DISP_DELAY => one(FxCurve::DelayFilter, w),
        DISP_FILTER => one(FxCurve::Filter, w),
        DISP_COMP => one(FxCurve::Comp, comp_width(w)),
        _ => [(0, 0); 2],
    }
}

/// dB range of a frequency-response display.
fn range_db(disp: u32) -> f32 {
    match disp {
        DISP_EQ => 20.0,
        DISP_DELAY => 24.0,
        _ => 30.0,
    }
}

/// y of `db` on a response plot `h` px tall spanning ±`range` dB.
pub fn response_y(db: f32, range: f32, h: f32) -> f32 {
    h / 2.0 - fin(db).clamp(-range, range) / range * (h / 2.0 - 3.0)
}

fn response(d: &mut Draw, x0: f32, w: f32, h: f32, db: &[f32], range: f32, trace: Style, fade: Style) {
    d.begin();
    d.move_to(x0, h / 2.0);
    d.line_to(x0 + w, h / 2.0);
    for f in [100.0, 1000.0, 10000.0] {
        let x = x0 + freq_to_norm(f) * w;
        d.move_to(x, 0.0);
        d.line_to(x, h);
    }
    d.stroke(Style::Grid);
    if db.len() < 2 {
        return;
    }
    d.begin();
    d.poly(
        db.iter()
            .enumerate()
            .map(|(i, &v)| (x0 + spread(i, db.len(), w), response_y(v, range, h))),
    );
    d.stroke(trace);
    d.line_to(x0 + w, h);
    d.line_to(x0, h);
    d.fill(fade, 0.0, h);
}

/// Compressor input/output dB to px on a `cw` x `h` plot.
pub fn comp_x(db: f32, cw: f32) -> f32 {
    (db - COMP_MIN_DB) / -COMP_MIN_DB * cw
}

pub fn comp_y(db: f32, h: f32) -> f32 {
    h - (fin(db).clamp(COMP_MIN_DB, COMP_MAX_DB) - COMP_MIN_DB) / (COMP_MAX_DB - COMP_MIN_DB) * h
}

/// Compressor gain-reduction meter in dB, 0..24.
pub fn comp_gr(v: f32) -> f32 {
    fin(v).clamp(0.0, COMP_GR_MAX)
}

/// Multiband activity meter in dB, -12..12.
pub fn mb_activity(v: f32) -> f32 {
    fin(v).clamp(-MB_RANGE_DB, MB_RANGE_DB)
}

/// Draw list of display `disp` on a `w` x `h` canvas: `p` the values of `params(disp)`, `meter` its telemetry
/// value (NaN for none), `c0` / `c1` the curves `curves` asked for.
pub fn draw(disp: u32, w: f32, h: f32, p: &[f32], meter: f32, c0: &[f32], c1: &[f32]) -> Vec<f32> {
    let mut d = Draw::default();
    let pv = |i: usize| fin(p.get(i).copied().unwrap_or(0.0));
    match disp {
        DISP_DIST => {
            let half = dist_half(w, p);
            d.begin();
            d.move_to(0.0, h / 2.0);
            d.line_to(half, h / 2.0);
            d.move_to(half / 2.0, 0.0);
            d.line_to(half / 2.0, h);
            d.stroke(Style::Grid);
            d.begin();
            d.poly(c0.iter().enumerate().map(|(i, &s)| {
                (
                    spread(i, c0.len(), half),
                    h / 2.0 - fin(s).clamp(-1.0, 1.0) * (h / 2.0 - 3.0),
                )
            }));
            d.stroke(Style::Trace);
            if half < w {
                let x0 = half + DIST_FILTER_GAP;
                response(
                    &mut d,
                    x0,
                    w - x0,
                    h,
                    c1,
                    range_db(disp),
                    Style::TraceAlt,
                    Style::FadeAlt,
                );
            }
        }
        DISP_EQ | DISP_DELAY | DISP_FILTER => {
            response(&mut d, 0.0, w, h, c0, range_db(disp), Style::Trace, Style::Fade);
        }
        DISP_COMP => {
            let cw = comp_width(w);
            let thr = pv(0).max(COMP_MIN_DB);
            d.begin();
            d.move_to(comp_x(COMP_MIN_DB, cw), comp_y(COMP_MIN_DB, h));
            d.line_to(comp_x(0.0, cw), comp_y(0.0, h));
            d.move_to(comp_x(thr, cw), 0.0);
            d.line_to(comp_x(thr, cw), h);
            d.stroke(Style::Grid);
            d.begin();
            d.poly(c0.iter().enumerate().map(|(i, &v)| {
                let input = COMP_MIN_DB * (1.0 - spread(i, c0.len(), 1.0));
                (comp_x(input, cw), comp_y(v, h))
            }));
            d.stroke(Style::Trace);
            d.rect(Style::Well, w - COMP_METER_W, 0.0, COMP_METER_W, h);
            d.rect(
                Style::Gr,
                w - COMP_METER_W,
                0.0,
                COMP_METER_W,
                comp_gr(meter) / COMP_GR_MAX * h,
            );
        }
        DISP_OTT => {
            let edges = [0.0, freq_to_norm(pv(0)) * w, freq_to_norm(pv(1)) * w, w];
            for b in 0..3 {
                let y = h / 2.0 - pv(2 + b) / MB_RANGE_DB * (h / 2.0 - 4.0);
                let (x, bw) = (edges[b] + 1.0, edges[b + 1] - edges[b] - 2.0);
                d.rect(Style::Band, x, y.min(h / 2.0), bw, bar(y - h / 2.0));
                d.rect(Style::BandEdge, x, y - 1.0, bw, 2.0);
            }
            d.begin();
            d.move_to(0.0, h / 2.0);
            d.line_to(w, h / 2.0);
            d.stroke(Style::Axis);
            let act = mb_activity(meter);
            let ay = h / 2.0 - act / MB_RANGE_DB * (h / 2.0 - 2.0);
            let s = if act >= 0.0 { Style::ActUp } else { Style::ActDown };
            d.rect(s, w - 5.0, ay.min(h / 2.0), 4.0, bar(ay - h / 2.0));
        }
        DISP_HYPER => {
            let unison = (pv(0).round() as usize).clamp(1, 7);
            let rate = pv(1).clamp(0.0, 1.0);
            let detune = pv(2).clamp(0.0, 1.0);
            let dim_size = pv(3).clamp(0.0, 1.0);
            let dim_mix = pv(4).clamp(0.0, 1.0);
            let mix = pv(5).clamp(0.0, 1.0);
            let phase_t = fin(meter);

            // Grid: center axis + quarter verticals
            d.begin();
            d.move_to(0.0, h * 0.5);
            d.line_to(w, h * 0.5);
            for k in 1..4 {
                let gx = w * (k as f32 / 4.0);
                d.move_to(gx, 0.0);
                d.line_to(gx, h);
            }
            d.stroke(Style::Grid);

            let n = curve_points(w).max(24);
            let amp = (0.2 + 0.75 * mix.max(dim_mix * 0.7)) * (h * 0.42);
            let speed = 0.5 + rate * 3.5;

            // Optional Dimension spatial echo halo
            if dim_mix > 0.01 {
                let dim_amp = dim_mix * (h * 0.36);
                let dim_cycles = 1.0 + dim_size * 3.0;
                d.begin();
                d.poly((0..n).map(|i| {
                    let u = spread(i, n, 1.0);
                    let env = (core::f32::consts::PI * u).sin();
                    let s = (core::f32::consts::TAU * (u * dim_cycles - phase_t * 0.35)).sin() * env;
                    (u * w, h * 0.5 - s * dim_amp)
                }));
                d.stroke(Style::TraceAlt);
            }

            // Multi-voice detuned phase waves
            for v in 0..unison {
                let offset = if unison > 1 {
                    v as f32 / (unison - 1) as f32 * 2.0 - 1.0
                } else {
                    0.0
                };
                let cycles = 1.5 + detune * (0.8 * offset.abs() + 0.4 * offset);
                let v_phase = phase_t * speed * (1.0 + 0.45 * detune * offset) + v as f32 * 0.75;
                let v_amp = amp * (1.0 - 0.12 * offset.abs());
                d.begin();
                d.poly((0..n).map(|i| {
                    let u = spread(i, n, 1.0);
                    let env = 0.25 + 0.75 * (core::f32::consts::PI * u).sin();
                    let s = (core::f32::consts::TAU * u * cycles + v_phase).sin() * env;
                    (u * w, h * 0.5 - s * v_amp)
                }));
                let style = if v == unison / 2 { Style::Trace } else { Style::TraceAlt };
                d.stroke(style);
            }
        }
        DISP_REVERB => {
            let mode = pv(0).round().clamp(0.0, 2.0) as u32;
            let size = pv(1).clamp(0.0, 1.0);
            let predelay_ms = pv(2).clamp(0.0, 250.0);
            let damp = pv(3).clamp(0.0, 1.0);
            let low_cut = pv(4).clamp(0.0, 1.0);
            let high_cut = pv(5).clamp(0.0, 1.0);
            let mix = pv(6).clamp(0.0, 1.0);
            let decay_s = if pv(7) > 0.05 {
                pv(7).clamp(0.2, 20.0)
            } else {
                0.4 + size * 6.0
            };

            let base_y = (h - 4.0).max(2.0);
            let top_y = 4.0_f32.min(base_y);
            let span_y = (base_y - top_y).max(1.0);

            // Time & amplitude reference grid
            d.begin();
            for row in 1..4 {
                let gy = top_y + span_y * (row as f32 / 4.0);
                d.move_to(0.0, gy);
                d.line_to(w, gy);
            }
            for col in 1..4 {
                let gx = w * (col as f32 / 4.0);
                d.move_to(gx, 0.0);
                d.line_to(gx, h);
            }
            d.stroke(Style::Grid);

            let pre_u = (predelay_ms / 250.0) * 0.30;
            let pre_x = pre_u * w;
            if pre_x > 1.0 {
                d.begin();
                d.move_to(pre_x, top_y);
                d.line_to(pre_x, base_y);
                d.stroke(Style::Axis);
            }

            // Mode character: 0=Room (compact), 1=Plate (fast dense), 2=Hall (bloom + longer tail)
            let (attack_u, tail_scale) = match mode {
                1 => (0.015, 0.95),
                2 => (0.08 + size * 0.06, 1.25),
                _ => (0.03, 0.72),
            };
            let cut_scale = (1.0 - 0.18 * low_cut - 0.12 * high_cut).clamp(0.55, 1.0);
            let peak_amp = (0.25 + 0.75 * mix) * cut_scale;
            // Normalized decay constant across the canvas
            let tau_main = ((0.12 + 0.45 * size + 0.035 * decay_s) * tail_scale).clamp(0.08, 1.2);
            let tau_hf = (tau_main * (1.0 - 0.65 * damp) * (1.0 - 0.35 * high_cut)).clamp(0.03, tau_main);

            let n = curve_points(w).max(24);
            let eval_env = |u: f32, tau: f32| -> f32 {
                if u < pre_u {
                    return 0.0;
                }
                let t = u - pre_u;
                let atk = (t / attack_u.max(1e-3)).min(1.0);
                let dec = (-t / tau).exp();
                (peak_amp * atk * dec).clamp(0.0, 1.0)
            };

            // Main reverb decay envelope
            d.begin();
            d.poly((0..n).map(|i| {
                let u = spread(i, n, 1.0);
                (u * w, base_y - eval_env(u, tau_main) * span_y)
            }));
            d.stroke(Style::Trace);
            d.line_to(w, base_y);
            d.line_to(0.0, base_y);
            d.fill(Style::Fade, top_y, base_y);

            // High-frequency damped decay envelope
            d.begin();
            d.poly((0..n).map(|i| {
                let u = spread(i, n, 1.0);
                (u * w, base_y - eval_env(u, tau_hf) * span_y)
            }));
            d.stroke(Style::TraceAlt);
            d.line_to(w, base_y);
            d.line_to(0.0, base_y);
            d.fill(Style::FadeAlt, top_y, base_y);
        }
        _ => {}
    }
    d.0
}

// --- sidechain ---

/// Sidechain mode of a MODE param value, 0..3.
pub fn sc_mode(v: f32) -> u32 {
    fin(v).round().clamp(0.0, (SC_MODE.len() - 1) as f32) as u32
}

/// Whether the preview draws the mode's curve (loop, trigger) rather than the history.
pub fn sc_uses_curve(mode: u32) -> bool {
    mode >= sc::MODE_LOOP as u32
}

/// Telemetry slot of module `m`'s sidechain: 0 gain reduction, 1 key level, 2 position, 3 history start,
/// 4 history end.
pub fn sc_tele(m: usize, k: u32) -> usize {
    match k {
        0..=2 => telemetry::SIDECHAIN + 3 * m + k as usize,
        3 => telemetry::SC_HISTORY + m * sc_history::LEN,
        _ => telemetry::SC_HISTORY + (m + 1) * sc_history::LEN,
    }
}

/// Telemetry length the sidechain previews need.
pub fn sc_tele_need() -> usize {
    (sc_tele(sc::SC_MODULES - 1, 2) + 1).max(sc_tele(sc::SC_MODULES - 1, 4))
}

pub fn sc_gr_text(gr: f32) -> String {
    if gr <= -0.05 {
        format!("{gr:.1} dB")
    } else {
        "0.0 dB".into()
    }
}

/// Whether the SC button glows.
pub fn sc_hot(gr: f32) -> bool {
    gr < -0.5
}

pub const SC_PARTS: [&str; 6] = ["ROW", "SOURCE", "TARGET", "LISTEN", "VIEW", "GRID"];

/// Whether sidechain part `part` (SC_PARTS) shows in `mode`; ROW is whether the closed row shows.
pub fn sc_part_shows(part: u32, mode: u32) -> bool {
    match part {
        1 | 3 => mode == sc::MODE_FOLLOW as u32 || mode == sc::MODE_TRIGGER as u32,
        _ => mode != sc::MODE_OFF as u32,
    }
}

/// Whether the control of sidechain field `f` shows in `mode`.
pub fn sc_field_shows(f: usize, mode: u32) -> bool {
    let modes: &[u32] = match f {
        sc::F_DURATION | sc::F_SHAPE | sc::F_DEPTH | sc::F_RECOVERY | sc::F_SMOOTH => &[2, 3],
        sc::F_AMOUNT => &[1, 2, 3],
        sc::F_THRESH => &[3],
        sc::F_ATTACK | sc::F_RELEASE => &[1],
        sc::F_HP | sc::F_LP | sc::F_GAIN => &[1, 3],
        _ => &[1, 2, 3],
    };
    modes.contains(&mode)
}

/// Name of sidechain source `v`: an audio source, a mod source from 32, else `#v`.
pub fn sc_source_name(v: i32) -> String {
    let audio = usize::try_from(v).ok().and_then(|i| SC_AUDIO_SOURCE.get(i));
    let m = usize::try_from(v)
        .ok()
        .and_then(|i| i.checked_sub(32))
        .and_then(|i| MOD_SOURCE.get(i))
        .filter(|n| !n.is_empty());
    match (audio, m) {
        (Some(n), _) | (None, Some(n)) => (*n).into(),
        _ => format!("#{v}"),
    }
}

/// The source a SRC param value names.
pub fn sc_source_key(v: f32) -> i32 {
    fin(v).round() as i32
}

/// Folded summary of a sidechain row.
pub fn sc_summary(mode: u32, duration: f32, src: f32) -> String {
    if mode == 0 {
        return "OFF".into();
    }
    let what = if mode == sc::MODE_LOOP as u32 {
        let i = fin(duration).round().clamp(0.0, (SC_DURATION.len() - 1) as f32) as usize;
        SC_DURATION[i].into()
    } else {
        sc_source_name(sc_source_key(src))
    };
    format!("{} · {what}", SC_MODE[mode as usize].to_uppercase())
}

/// y of `db` on the sidechain preview, 0 dB at the top and -24 dB at the bottom.
pub fn sc_y(db: f32, h: f32) -> f32 {
    2.0 + fin(db).clamp(SC_FLOOR_DB, 0.0) / SC_FLOOR_DB * (h - 4.0)
}

/// Key level bar height of the history preview.
pub fn sc_key_h(key_db: f32, h: f32) -> f32 {
    let t = (key_db - SC_KEY_FLOOR_DB) / -SC_KEY_FLOOR_DB;
    if t.is_finite() {
        t.clamp(0.0, 1.0) * (h - 4.0)
    } else {
        0.0
    }
}

/// Draw list of the sidechain preview: `series` the curve (`curve`) or history in dB, `pos` the playhead
/// (2 and up: running), `key` the key level in dB.
pub fn sc_draw(series: &[f32], curve: bool, w: f32, h: f32, pos: f32, key: f32) -> Vec<f32> {
    let mut d = Draw::default();
    d.begin();
    for db in [-6.0, -12.0, -18.0] {
        let y = sc_y(db, h) + 0.5;
        d.move_to(0.0, y);
        d.line_to(w, y);
    }
    d.stroke(Style::Grid);
    d.begin();
    d.poly(
        series
            .iter()
            .enumerate()
            .map(|(i, &v)| (spread(i, series.len(), w), sc_y(v, h))),
    );
    d.stroke(Style::ScTrace);
    if curve {
        let running = pos >= 2.0;
        let p = if running { pos - 2.0 } else { pos };
        if p >= 0.0 {
            let s = if running { Style::ScMarkHot } else { Style::ScMark };
            d.rect(s, (p * w).min(w - 2.0), 0.0, 2.0, h);
        }
    } else {
        let kh = sc_key_h(key, h);
        d.rect(Style::ScKey, w - 4.0, h - 2.0 - kh, 3.0, kh);
    }
    d.0
}

// --- controls ---

/// Params a control's visibility reads (at most two), and the rule.
fn vis_rule(id: u32) -> Option<(&'static [u32], fn(f32, f32) -> bool)> {
    let on: fn(f32, f32) -> bool = |a, _| a >= 0.5;
    let off: fn(f32, f32) -> bool = |a, _| a < 0.5;
    Some(match id {
        2071..=2073 | 2161 => (&[2070], on),
        2171..=2173 => (&[2170], on),
        284 => (&[2091], off),
        2092 => (&[2091], on),
        2090 => (&[2091, 2087], |a, b| a < 0.5 && b < 0.5),
        2093 => (&[2091, 2087], |a, b| a >= 0.5 && b < 0.5),
        1441 => (&[2152], off),
        2153 | 2158 => (&[2152], on),
        1446 => (&[2154], off),
        2155 | 2159 => (&[2154], on),
        1451 => (&[2156], off),
        2157 | 2160 => (&[2156], on),
        2114 => (&[2113], on),
        2112 => (&[2150], off),
        2151 => (&[2150], on),
        1462 | 1463 => (&[2167], |a, _| a < 1.5),
        2168 => (&[2167], |a, _| (0.5..1.5).contains(&a)),
        1471 => (&[2116], |a, _| a < 1.5),
        1476 => (&[2118], |a, _| a < 1.5),
        2141 => (&[2140], on),
        2181 => (&[2182], off),
        2183 => (&[2182], on),
        _ => return None,
    })
}

/// Params whose values decide whether FX control `id` shows; empty when it always shows.
pub fn ctl_deps(id: u32) -> &'static [u32] {
    vis_rule(id).map_or(&[], |r| r.0)
}

/// Whether FX control `id` shows, given the values `a`, `b` of `ctl_deps(id)`.
pub fn ctl_shows(id: u32, a: f32, b: f32) -> bool {
    vis_rule(id).is_none_or(|r| (r.1)(a, b))
}

/// Entry of a menu or segmented param `id` at `v`: steps from its minimum.
pub fn entry(id: u32, v: f32) -> u32 {
    let Some(m) = meta(id) else {
        return fin(v).round().max(0.0) as u32;
    };
    let step = if m.step > 0.0 { m.step } else { 1.0 };
    let last = ((m.max - m.min) / step).round().max(0.0);
    ((fin(v) - m.min) / step).round().clamp(0.0, last) as u32
}

fn entries(id: u32) -> u32 {
    meta(id).map_or(1, |m| entry(id, m.max) + 1)
}

/// The entry `pickParam` takes for a < or > press (`dir` sign) on menu param `id` at `v`, wrapping; the FX filter
/// type steps in menu order.
pub fn menu_step(id: u32, v: f32, dir: f32) -> u32 {
    let d: i64 = if dir < 0.0 { -1 } else { 1 };
    if id == FX_FILTER_TYPE {
        let n = FILTER_MENU_ORDER.len() as i64;
        let cur = fin(v).round();
        let at = FILTER_MENU_ORDER.iter().position(|&t| t as f32 == cur).unwrap_or(0) as i64;
        return entry(id, FILTER_MENU_ORDER[(at + d).rem_euclid(n) as usize] as f32);
    }
    let n = entries(id) as i64;
    (entry(id, v) as i64 + d).rem_euclid(n.max(1)) as u32
}

/// Rack bus (0 MAIN, 1, 2) of a BUS param value.
pub fn bus_of(v: f32) -> u32 {
    fin(v).round().clamp(0.0, 2.0) as u32
}

const MENU_MARGIN: f32 = 6.0;

/// Popup menu position on `axis` (0 left, 1 top) for an anchor spanning `lo..hi`, the menu `size` px and the
/// viewport `view` px: below the anchor, above it when it would not fit, inside the viewport.
pub fn menu_place(axis: u32, lo: f32, hi: f32, size: f32, view: f32) -> f32 {
    let p = if axis == 0 {
        lo.min(view - size - MENU_MARGIN)
    } else if hi + size + 8.0 > view {
        (view - size - MENU_MARGIN).min(lo - size - MENU_MARGIN)
    } else {
        hi + MENU_MARGIN
    };
    p.max(MENU_MARGIN)
}

/// Whether a canvas `px` wide at `dpr` no longer matches its `css` width.
pub fn canvas_stale(px: f32, css: f32, dpr: f32) -> bool {
    let dpr = if dpr > 0.0 { dpr.min(2.0) } else { 1.0 };
    (px / dpr - css).abs() > 1.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recs(d: &[f32]) -> Vec<&[f32]> {
        d.chunks(RECORD).collect()
    }

    fn with(d: &[f32], op: f32, s: Style) -> Vec<&[f32]> {
        recs(d)
            .into_iter()
            .filter(|r| r[0] == op && r[1] == s as u8 as f32)
            .collect()
    }

    #[test]
    fn names_match_codes() {
        assert_eq!(OPS[RECT as usize], "RECT");
        assert_eq!(STYLES[Style::ScKey as usize], "SC_KEY");
        assert_eq!(STYLES[Style::FadeAlt as usize], "FADE_ALT");
        assert_eq!(DISPS[DISP_OTT as usize], "ott");
        assert_eq!(SC_PARTS.len(), 6);
    }

    #[test]
    fn curve_points_follow_width() {
        assert_eq!(curve_points(0.0), 2);
        assert_eq!(curve_points(100.0), 51);
        assert_eq!(curve_points(101.0), 52);
        assert_eq!(curve_points(1e6), 1024);
        assert_eq!(curve_points(f32::NAN), 2);
    }

    #[test]
    fn displays_ask_for_their_curves() {
        assert_eq!(curves(DISP_EQ, 200.0, &[]), [(2, 101), (0, 0)]);
        assert_eq!(curves(DISP_COMP, 216.0, &[-20.0]), [(5, 101), (0, 0)]);
        assert_eq!(curves(DISP_DIST, 200.0, &[0.0]), [(0, 201), (0, 0)]);
        assert_eq!(curves(DISP_DIST, 200.0, &[1.0]), [(0, 101), (1, 49)]);
        assert_eq!(curves(DISP_OTT, 200.0, &[]), [(0, 0); 2]);
        assert_eq!(params(DISP_OTT).len(), 5);
        assert_eq!(meter(DISP_COMP), Some(telemetry::FX_COMP_GR));
        assert_eq!(meter(DISP_EQ), None);
    }

    #[test]
    fn response_maps_and_clamps() {
        assert_eq!(response_y(0.0, 20.0, 100.0), 50.0);
        assert_eq!(response_y(20.0, 20.0, 100.0), 3.0);
        assert_eq!(response_y(99.0, 20.0, 100.0), 3.0);
        assert_eq!(response_y(-99.0, 20.0, 100.0), 97.0);
        assert_eq!(response_y(f32::NAN, 20.0, 100.0), 50.0);
    }

    #[test]
    fn response_plot_strokes_then_fills() {
        let d = draw(DISP_EQ, 200.0, 100.0, &[], f32::NAN, &[0.0, 20.0, -20.0], &[]);
        let r = recs(&d);
        assert_eq!(with(&d, STROKE, Style::Grid).len(), 1);
        assert_eq!(with(&d, STROKE, Style::Trace).len(), 1);
        let fill = with(&d, FILL, Style::Fade);
        assert_eq!(fill[0][3], 100.0);
        let lines: Vec<_> = r.iter().filter(|r| r[0] == MOVE || r[0] == LINE).collect();
        assert!(lines.iter().any(|r| r[2] == 100.0 && r[3] == 3.0));
        assert!(lines.iter().any(|r| r[2] == 200.0 && r[3] == 97.0));
        let empty = draw(DISP_EQ, 200.0, 100.0, &[], f32::NAN, &[], &[]);
        assert!(with(&empty, STROKE, Style::Trace).is_empty());
    }

    #[test]
    fn dist_splits_for_its_filter() {
        let d = draw(DISP_DIST, 200.0, 100.0, &[1.0], f32::NAN, &[-2.0, 2.0], &[0.0, 0.0]);
        assert_eq!(with(&d, STROKE, Style::TraceAlt).len(), 1);
        assert!(recs(&d).iter().any(|r| r[0] == MOVE && r[2] == 0.0 && r[3] == 97.0));
        assert!(recs(&d).iter().any(|r| r[0] == LINE && r[2] == 100.0 && r[3] == 3.0));
        assert!(recs(&d).iter().any(|r| r[0] == MOVE && r[2] == 104.0));
        let solo = draw(DISP_DIST, 200.0, 100.0, &[0.0], f32::NAN, &[0.0, 0.0], &[]);
        assert!(with(&solo, STROKE, Style::TraceAlt).is_empty());
    }

    #[test]
    fn comp_meter_and_axes() {
        assert_eq!(comp_gr(30.0), 24.0);
        assert_eq!(comp_gr(-3.0), 0.0);
        assert_eq!(comp_gr(f32::NAN), 0.0);
        assert_eq!(comp_x(-60.0, 120.0), 0.0);
        assert_eq!(comp_x(0.0, 120.0), 120.0);
        assert_eq!(comp_y(6.0, 66.0), 0.0);
        assert_eq!(comp_y(-90.0, 66.0), 66.0);
        let d = draw(DISP_COMP, 136.0, 66.0, &[-80.0], 12.0, &[-60.0, 0.0], &[]);
        assert_eq!(with(&d, RECT, Style::Gr)[0][2..], [124.0, 0.0, 12.0, 33.0]);
        assert_eq!(with(&d, RECT, Style::Well)[0][2..], [124.0, 0.0, 12.0, 66.0]);
        assert!(recs(&d).iter().any(|r| r[0] == MOVE && r[2] == 0.0 && r[3] == 0.0));
    }

    #[test]
    fn multiband_bars() {
        assert_eq!(mb_activity(40.0), 12.0);
        assert_eq!(mb_activity(f32::NAN), 0.0);
        let d = draw(
            DISP_OTT,
            300.0,
            100.0,
            &[200.0, 2000.0, 12.0, 0.0, -12.0],
            -24.0,
            &[],
            &[],
        );
        let bands = with(&d, RECT, Style::Band);
        assert_eq!(bands.len(), 3);
        assert_eq!(bands[0][3..], [4.0, freq_to_norm(200.0) * 300.0 - 2.0, 46.0][..]);
        assert_eq!(bands[1][5], 1.0);
        assert_eq!(bands[2][3], 50.0);
        assert_eq!(with(&d, RECT, Style::ActDown)[0][2..], [295.0, 50.0, 4.0, 48.0]);
    }

    #[test]
    fn sidechain_laws() {
        assert_eq!(sc_y(0.0, 100.0), 2.0);
        assert_eq!(sc_y(-24.0, 100.0), 98.0);
        assert_eq!(sc_y(-50.0, 100.0), 98.0);
        assert_eq!(sc_key_h(0.0, 100.0), 96.0);
        assert_eq!(sc_key_h(-60.0, 100.0), 0.0);
        assert_eq!(sc_key_h(f32::NAN, 100.0), 0.0);
        assert_eq!(sc_gr_text(-3.24), "-3.2 dB");
        assert_eq!(sc_gr_text(-0.01), "0.0 dB");
        assert!(sc_hot(-1.0) && !sc_hot(-0.2));
        assert_eq!(sc_mode(2.4), 2);
        assert_eq!(sc_mode(9.0), 3);
        assert!(sc_uses_curve(2) && !sc_uses_curve(1));
        assert_eq!(sc_tele(1, 2), telemetry::SIDECHAIN + 5);
        assert_eq!(sc_tele(1, 4) - sc_tele(1, 3), sc_history::LEN);
        assert_eq!(sc_tele_need(), sc_tele(12, 4).max(sc_tele(12, 2) + 1));
        assert!(sc_tele_need() <= telemetry::LEN);
    }

    #[test]
    fn sidechain_preview_draws() {
        let d = sc_draw(&[0.0, -24.0], true, 100.0, 100.0, 2.5, 0.0);
        assert_eq!(with(&d, RECT, Style::ScMarkHot)[0][2..], [50.0, 0.0, 2.0, 100.0]);
        let d = sc_draw(&[0.0, -24.0], true, 100.0, 100.0, 1.0, 0.0);
        assert_eq!(with(&d, RECT, Style::ScMark)[0][2], 98.0);
        let d = sc_draw(&[0.0, -24.0], true, 100.0, 100.0, -1.0, 0.0);
        assert!(recs(&d).iter().all(|r| r[0] != RECT));
        let d = sc_draw(&[0.0, -24.0], false, 100.0, 100.0, 0.0, -30.0);
        assert_eq!(with(&d, RECT, Style::ScKey)[0][2..], [96.0, 50.0, 3.0, 48.0]);
        assert!(recs(&d).iter().any(|r| r[0] == MOVE && r[3] == 26.5));
    }

    #[test]
    fn sidechain_visibility_and_names() {
        assert!(!sc_part_shows(0, 0) && sc_part_shows(0, 2));
        assert!(sc_part_shows(1, 1) && !sc_part_shows(1, 2) && sc_part_shows(3, 3));
        assert!(sc_field_shows(sc::F_THRESH, 3) && !sc_field_shows(sc::F_THRESH, 1));
        assert!(sc_field_shows(sc::F_DURATION, 2) && !sc_field_shows(sc::F_DURATION, 1));
        assert!(sc_field_shows(sc::F_ATTACK, 1) && !sc_field_shows(sc::F_ATTACK, 3));
        assert_eq!(sc_source_name(2), "OSC A");
        assert_eq!(sc_source_name(33), MOD_SOURCE[1]);
        assert_eq!(sc_source_name(20), "#20");
        assert_eq!(sc_source_name(-3), "#-3");
        assert_eq!(sc_source_key(2.6), 3);
        assert_eq!(sc_summary(0, 0.0, 0.0), "OFF");
        assert_eq!(sc_summary(2, 1.0, 0.0), "LOOP · 1/8");
        assert_eq!(sc_summary(1, 0.0, 1.0), "FOLLOW · Previous module");
    }

    #[test]
    fn control_visibility() {
        assert_eq!(ctl_deps(2071), &[2070]);
        assert!(ctl_deps(272).is_empty() && ctl_shows(272, 0.0, 0.0));
        assert!(ctl_shows(2071, 1.0, 0.0) && !ctl_shows(2071, 0.0, 0.0));
        assert!(ctl_shows(2090, 0.0, 0.0) && !ctl_shows(2090, 0.0, 1.0));
        assert!(ctl_shows(2093, 1.0, 0.0) && !ctl_shows(2093, 1.0, 1.0));
        assert!(ctl_shows(2168, 1.0, 0.0) && !ctl_shows(2168, 0.0, 0.0) && !ctl_shows(2168, 2.0, 0.0));
        assert!(!ctl_shows(1471, 2.0, 0.0) && ctl_shows(1471, 1.0, 0.0));
        assert!(ctl_shows(2183, 1.0, 0.0) && !ctl_shows(2181, 1.0, 0.0));
    }

    #[test]
    fn menu_steps_wrap() {
        let m = meta(271).unwrap();
        let last = entry(271, m.max);
        assert_eq!(entry(271, m.min), 0);
        assert_eq!(menu_step(271, m.min, -1.0), last);
        assert_eq!(menu_step(271, m.max, 1.0), 0);
        assert_eq!(menu_step(271, m.min, 1.0), 1);
        let first = FILTER_MENU_ORDER[0] as f32;
        let second = FILTER_MENU_ORDER[1] as f32;
        assert_eq!(menu_step(FX_FILTER_TYPE, first, 1.0), entry(FX_FILTER_TYPE, second));
        let tail = *FILTER_MENU_ORDER.last().unwrap() as f32;
        assert_eq!(menu_step(FX_FILTER_TYPE, first, -1.0), entry(FX_FILTER_TYPE, tail));
        assert_eq!(bus_of(1.4), 1);
        assert_eq!(bus_of(7.0), 2);
        assert_eq!(bus_of(-1.0), 0);
    }

    #[test]
    fn menu_placement_and_canvas() {
        assert_eq!(menu_place(0, 100.0, 140.0, 50.0, 800.0), 100.0);
        assert_eq!(menu_place(0, 790.0, 800.0, 50.0, 800.0), 744.0);
        assert_eq!(menu_place(0, -10.0, 0.0, 50.0, 800.0), 6.0);
        assert_eq!(menu_place(1, 100.0, 120.0, 50.0, 800.0), 126.0);
        assert_eq!(menu_place(1, 700.0, 780.0, 50.0, 800.0), 644.0);
        assert!(canvas_stale(400.0, 100.0, 2.0) && !canvas_stale(200.0, 100.0, 2.0));
        assert!(!canvas_stale(200.0, 100.0, 3.0));
    }

    #[test]
    fn hyper_display_draws_multi_voice_animated_waves() {
        assert_eq!(DISPS[DISP_HYPER as usize], "hyper");
        assert_eq!(params(DISP_HYPER).len(), 6);
        assert_eq!(curves(DISP_HYPER, 200.0, &[]), [(0, 0); 2]);

        let p = [4.0, 0.6, 0.5, 0.4, 0.5, 0.8];
        let d0 = draw(DISP_HYPER, 200.0, 80.0, &p, 0.0, &[], &[]);
        let d1 = draw(DISP_HYPER, 200.0, 80.0, &p, 0.5, &[], &[]);
        assert_eq!(d0.len() % RECORD, 0);
        assert!(d0.iter().all(|v| v.is_finite()));
        assert_eq!(with(&d0, STROKE, Style::Grid).len(), 1);
        assert_eq!(with(&d0, STROKE, Style::Trace).len(), 1);
        // 3 outer unison voices + 1 dimension halo = 4 TraceAlt strokes
        assert_eq!(with(&d0, STROKE, Style::TraceAlt).len(), 4);
        // Animation phase moves the wave coordinates
        assert_ne!(d0, d1);
    }

    #[test]
    fn reverb_display_draws_decay_envelope_and_responds_to_params() {
        assert_eq!(DISPS[DISP_REVERB as usize], "reverb");
        assert_eq!(params(DISP_REVERB).len(), 8);
        assert_eq!(curves(DISP_REVERB, 200.0, &[]), [(0, 0); 2]);

        let plate = [1.0, 0.6, 50.0, 0.5, 0.1, 0.2, 0.7, 2.5];
        let hall = [2.0, 0.9, 120.0, 0.2, 0.0, 0.1, 0.9, 8.0];
        let d_plate = draw(DISP_REVERB, 200.0, 80.0, &plate, f32::NAN, &[], &[]);
        let d_hall = draw(DISP_REVERB, 200.0, 80.0, &hall, f32::NAN, &[], &[]);
        assert_eq!(d_plate.len() % RECORD, 0);
        assert!(d_plate.iter().all(|v| v.is_finite()));
        assert_eq!(with(&d_plate, STROKE, Style::Grid).len(), 1);
        assert_eq!(with(&d_plate, STROKE, Style::Axis).len(), 1);
        assert_eq!(with(&d_plate, STROKE, Style::Trace).len(), 1);
        assert_eq!(with(&d_plate, STROKE, Style::TraceAlt).len(), 1);
        assert_eq!(with(&d_plate, FILL, Style::Fade).len(), 1);
        assert_eq!(with(&d_plate, FILL, Style::FadeAlt).len(), 1);
        assert_ne!(d_plate, d_hall);
    }
}

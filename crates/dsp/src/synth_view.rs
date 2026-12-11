//! Synth page view laws: switch and menu reads, oscillator mode rules, the envelope graph in pixels with its
//! pointer and view state, the matrix depth slider, the mixer fader, popover placement, recording texts, the take
//! waveform, the scope trace and the folded card summaries.

use crate::envelope::{self, EnvParams, GRAPH_HANDLES, GRAPH_HEADER, GRAPH_LEN, GRAPH_MAX_GRID, GRAPH_NODES};
use crate::labels;
use crate::midi_map::MidiAction;
use crate::modulation::NUM_ENVS;
use crate::osc_view::Pointer;
use crate::pages_view::{is_on, menu_index, slider_view};
use crate::param_ids::param as pid;
use crate::param_meta::{self, meta};
use crate::ui_law::{self, Readout};
use crate::BassSynthEngine;
use std::fmt::Write;

/// A switch param at `v` is on.
pub fn on(v: f32) -> bool {
    is_on(v)
}

/// The entry a menu or stepper param at `v` shows.
pub fn index(v: f32) -> i32 {
    menu_index(v)
}

pub const OSC_MODE_WAVETABLE: i32 = 0;
pub const OSC_MODE_MULTISAMPLE: i32 = 4;
/// Asset import targets (asset-import.js ASSET_TARGET): page, wavetable, sample.
const DROP_PAGE: i32 = 0;
const DROP_WAVETABLE: i32 = 1;
const DROP_SAMPLE: i32 = 2;
/// Questions about an oscillator mode value: plays a wavetable, is the multisample mode, lists the sample banks,
/// the import target a file dropped on the oscillator takes.
pub const OSC_RULES: [&str; 4] = ["WAVETABLE", "MULTISAMPLE", "SAMPLE_BANKS", "DROP_TARGET"];

pub fn osc_rule(rule: u32, mode_v: f32) -> i32 {
    let m = index(mode_v);
    let sample_banks = matches!(m, 1 | 2);
    match rule {
        0 => (m == OSC_MODE_WAVETABLE) as i32,
        1 => (m == OSC_MODE_MULTISAMPLE) as i32,
        2 => sample_banks as i32,
        3 if sample_banks => DROP_SAMPLE,
        3 if m == OSC_MODE_MULTISAMPLE => DROP_PAGE,
        3 => DROP_WAVETABLE,
        _ => 0,
    }
}

/// The COARSE param of oscillator `o`.
pub fn osc_coarse_param(o: usize) -> u32 {
    3700 + o.min(2) as u32
}

/// Badge over the oscillator display: the frame in Wavetable mode, else the mode and the position.
pub fn osc_badge(mode_v: f32, wt_pos: f32, current: f32, frames: f32) -> String {
    let m = index(mode_v);
    if m == OSC_MODE_WAVETABLE {
        return format!("F {}/{}", current as i64 + 1, frames as i64);
    }
    let name = labels::OSC_MODE.get(m.max(0) as usize).copied().unwrap_or("");
    format!("{} · {}%", name.to_uppercase(), (wt_pos as f64 * 100.0).round() as i64)
}

// ---- Matrix depth slider: -100..100 steps of a -1..1 depth ----

pub const DEPTH_STEPS: f32 = 100.0;

pub fn depth_slider(v: f32) -> f32 {
    (v * DEPTH_STEPS).round()
}

pub fn depth_value(slider: f32) -> f32 {
    (slider / DEPTH_STEPS).clamp(-1.0, 1.0)
}

pub fn depth_text(v: f32) -> String {
    format!("{}%", depth_slider(v) as i64)
}

// ---- Mixer fader: the knob law on a horizontal track ----

/// Pointer x (px) the knob law drags with so that a pointer move across a `width` px track sweeps the range.
pub fn fader_knob_x(x: f64, width: f64) -> f64 {
    x * crate::knob::DRAG_PX / width.max(1.0)
}

/// Fill left and width, thumb, modulation bar left and width and dot, in % of the track (dot NaN when not shown).
/// `lo`, `hi`, `cur` are knob fractions from the value; NaN `lo` shows no bar.
pub fn fader_view(m: &param_meta::ParamMeta, v: f32, lo: f32, hi: f32, cur: f32) -> [f32; 6] {
    let (left, width, t) = slider_view(m, v);
    let c = |x: f32| (t + x).clamp(0.0, 1.0) * 100.0;
    let (ml, mw) = if lo.is_finite() && hi.is_finite() {
        (c(lo), c(hi) - c(lo))
    } else {
        (f32::NAN, f32::NAN)
    };
    let dot = if cur.is_finite() { c(cur) } else { f32::NAN };
    [left * 100.0, width * 100.0, t, ml, mw, dot]
}

// ---- Popovers ----

pub const POP_MARGIN: f32 = 6.0;
const POP_BAND_INSET: f32 = 4.0;
const POP_MIN_H: f32 = 160.0;
/// How long a popover keeps re-placing itself after it was rebuilt.
pub const POP_SETTLE_MS: u32 = 500;

/// Left edge of a menu `menu_w` px wide dropped under an anchor at `anchor_left`, inside a `win_w` px window.
pub fn drop_left(win_w: f32, menu_w: f32, anchor_left: f32) -> f32 {
    POP_MARGIN.max((win_w - menu_w - POP_MARGIN).min(anchor_left))
}

pub fn drop_top(anchor_bottom: f32) -> f32 {
    anchor_bottom + POP_MARGIN
}

fn pop_band(band_top: f32, band_bottom: f32) -> (f32, f32) {
    let top0 = POP_MARGIN.max(band_top + POP_BAND_INSET);
    (top0, (top0 + POP_MIN_H).max(band_bottom - POP_MARGIN))
}

/// Tallest a popover may be inside the visible band.
pub fn pop_max_h(band_top: f32, band_bottom: f32) -> f32 {
    let (a, b) = pop_band(band_top, band_bottom);
    b - a
}

/// Left and top of a `mw` x `mh` popover for an anchor at (`l`, `t`, `w`, `h`): below it when it fits, else above,
/// else centred on it inside the band; centred on it across, inside the window.
#[allow(clippy::too_many_arguments)]
pub fn pop_place(
    win_w: f32,
    band_top: f32,
    band_bottom: f32,
    l: f32,
    t: f32,
    w: f32,
    h: f32,
    mw: f32,
    mh: f32,
) -> [f32; 2] {
    let (top0, bot0) = pop_band(band_top, band_bottom);
    let bottom = t + h;
    let top = if bottom + POP_MARGIN + mh <= bot0 {
        bottom + POP_MARGIN
    } else if t - POP_MARGIN - mh >= top0 {
        t - POP_MARGIN - mh
    } else {
        top0.max((bot0 - mh).min(t + h / 2.0 - mh / 2.0))
    };
    [drop_left(win_w, mw, l + w / 2.0 - mw / 2.0), top]
}

// ---- Recording ----

/// m:ss.s
pub fn clock_text(sec: f64) -> String {
    let tenths = if sec.is_finite() {
        (sec.max(0.0) * 10.0).round() as u64
    } else {
        0
    };
    format!("{}:{:02}.{}", tenths / 600, (tenths % 600) / 10, tenths % 10)
}

fn seconds(frames: f64, rate: f64) -> f64 {
    if rate > 0.0 {
        frames / rate
    } else {
        0.0
    }
}

pub fn rec_time_text(frames: f64, rate: f64) -> String {
    clock_text(seconds(frames, rate))
}

const MB: f64 = 1_048_576.0;

/// A take's length and file size.
pub fn take_info_text(frames: f64, rate: f64, bytes: f64) -> String {
    format!("{} · {:.1} MB", rec_time_text(frames, rate), bytes / MB)
}

/// A user sample the browser decoded: its length and the slot it went to.
pub fn sample_loaded_text(frames: f64, rate: f64, slot: u32) -> String {
    format!("{:.2}s loaded as User {}", seconds(frames, rate), slot + 1)
}

/// Peak columns of a take for a `w` x `h` canvas: (x, top, bottom) per column; returns the column count.
pub fn take_wave(samples: &[f32], w: usize, h: f32, out: &mut [f32]) -> usize {
    let w = w.min(out.len() / 3);
    if samples.is_empty() || w == 0 {
        return 0;
    }
    let step = samples.len() as f64 / w as f64;
    let hop = ((step / 64.0).floor() as usize).max(1);
    let mid = h / 2.0;
    let amp = (mid - 1.0).max(0.0);
    for x in 0..w {
        let i0 = (x as f64 * step).floor() as usize;
        let i1 = (((x + 1) as f64 * step).floor() as usize).min(samples.len());
        let pk = (i0..i1)
            .step_by(hop)
            .fold(0f32, |pk, i| pk.max(samples[i].abs()))
            .min(1.0);
        out[3 * x] = x as f32 + 0.5;
        out[3 * x + 1] = mid - pk * amp;
        out[3 * x + 2] = mid + pk * amp + 1.0;
    }
    w
}

/// Share of the half height the scope trace spans at full scale.
const SCOPE_SPAN: f32 = 0.44;

/// The scope trace of `samples` across a `w` x `h` canvas: (x, y) per sample; returns the point count.
pub fn scope_points(samples: &[f32], w: f32, h: f32, out: &mut [f32]) -> usize {
    let n = samples.len().min(out.len() / 2);
    let last = (n.max(2) - 1) as f32;
    for (i, &s) in samples[..n].iter().enumerate() {
        out[2 * i] = i as f32 / last * w;
        out[2 * i + 1] = h * 0.5 - s.clamp(-1.0, 1.0) * h * SCOPE_SPAN;
    }
    n
}

// ---- Envelope graph ----

const ENV_PAD_X: f32 = 8.0;
const ENV_TOP: f32 = 12.0;
const ENV_BOTTOM: f32 = 10.0;
const ENV_HIT_PX: f32 = 8.0;
const ENV_HANDLE_PX: f32 = 6.0;
const ENV_BAR_W: f32 = 4.0;
const ENV_BAR_RIGHT: f32 = 6.0;
const ENV_BAR_MIN: f32 = 0.005;

/// Where the graph's 0..1 time and level axes sit on a `w` x `h` px canvas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EnvGeom {
    pub x0: f32,
    pub span: f32,
    pub y_top: f32,
    pub y_bot: f32,
}

impl EnvGeom {
    pub fn new(w: f32, h: f32) -> Self {
        EnvGeom {
            x0: ENV_PAD_X,
            span: w - 2.0 * ENV_PAD_X,
            y_top: ENV_TOP,
            y_bot: h - ENV_BOTTOM,
        }
    }

    pub fn xy(&self, x: f32, y: f32) -> (f32, f32) {
        (self.x0 + x * self.span, self.y_bot - y * (self.y_bot - self.y_top))
    }

    /// Drawn level at canvas y `py`.
    pub fn level(&self, py: f32) -> f32 {
        let h = self.y_bot - self.y_top;
        if h.abs() < 1e-6 {
            0.0
        } else {
            (self.y_bot - py) / h
        }
    }
}

const G_NODES: usize = GRAPH_HEADER;
const G_HANDLES: usize = G_NODES + 2 * GRAPH_NODES;
const G_GRID: usize = G_HANDLES + 3 * GRAPH_HANDLES;
const G_POLY: usize = G_GRID + GRAPH_MAX_GRID;
const POLY_MAX: usize = (GRAPH_LEN - G_POLY) / 2;

/// The curve handle (0 A, 1 D, 2 R) under canvas point (`px`, `py`) of graph `d`; -1 for none.
pub fn env_hit(d: &[f32], g: &EnvGeom, px: f32, py: f32) -> i32 {
    if d.len() < G_POLY {
        return -1;
    }
    (0..GRAPH_HANDLES)
        .find(|&i| {
            let (x, y) = g.xy(d[G_HANDLES + 3 * i], d[G_HANDLES + 3 * i + 1]);
            (px - x).abs() < ENV_HIT_PX && (py - y).abs() < ENV_HIT_PX
        })
        .map_or(-1, |i| i as i32)
}

/// Header of the pixel view (`env_view_px`): counts, the hot handle (-1 none), where each part starts, the fill's
/// base line and ends, and the handle size.
pub const ENV_VIEW: [&str; 13] = [
    "points",
    "grid",
    "overlay",
    "hot",
    "nodes",
    "handles",
    "gridAt",
    "polyAt",
    "overlayAt",
    "baseY",
    "left",
    "right",
    "handleSize",
];
const V_HEAD: usize = ENV_VIEW.len();
const V_NODES: usize = V_HEAD;
const V_HANDLES: usize = V_NODES + 2 * GRAPH_NODES;
const V_GRID: usize = V_HANDLES + 2 * GRAPH_HANDLES;
const V_POLY: usize = V_GRID + GRAPH_MAX_GRID;
const V_OVERLAY: usize = V_POLY + 2 * POLY_MAX;
pub const ENV_VIEW_LEN: usize = V_OVERLAY + 2 * POLY_MAX;

fn poly_px(src: &[f32], g: &EnvGeom, scale: f32, out: &mut [f32]) -> usize {
    let n = (src[0].max(0.0) as usize).min(POLY_MAX);
    for i in 0..n {
        let (x, y) = g.xy((src[G_POLY + 2 * i] * scale).min(1.0), src[G_POLY + 2 * i + 1]);
        out[2 * i] = x;
        out[2 * i + 1] = y;
    }
    n
}

/// Graph `d` (`envelope::graph`) in canvas px for a `w` x `h` canvas, with the amp envelope `overlay` behind it at
/// its own time scale and handle `hot` lit. Returns the float count, 0 when `d` or `out` is short.
pub fn env_view_px(d: &[f32], overlay: Option<&[f32]>, w: f32, h: f32, hot: i32, out: &mut [f32]) -> usize {
    if d.len() < GRAPH_LEN || out.len() < ENV_VIEW_LEN {
        return 0;
    }
    let g = EnvGeom::new(w, h);
    for i in 0..GRAPH_NODES {
        let (x, y) = g.xy(d[G_NODES + 2 * i], d[G_NODES + 2 * i + 1]);
        out[V_NODES + 2 * i] = x;
        out[V_NODES + 2 * i + 1] = y;
    }
    let half = ENV_HANDLE_PX / 2.0;
    for i in 0..GRAPH_HANDLES {
        let (x, y) = g.xy(d[G_HANDLES + 3 * i], d[G_HANDLES + 3 * i + 1]);
        out[V_HANDLES + 2 * i] = x - half;
        out[V_HANDLES + 2 * i + 1] = y - half;
    }
    let n_grid = (d[1].max(0.0) as usize).min(GRAPH_MAX_GRID);
    for i in 0..n_grid {
        out[V_GRID + i] = (g.x0 + d[G_GRID + i] * g.span).round() + 0.5;
    }
    let n = poly_px(d, &g, 1.0, &mut out[V_POLY..V_OVERLAY]);
    let n_over = match overlay {
        Some(a) if a.len() >= GRAPH_LEN && d[2] > 0.0 => poly_px(a, &g, a[2] / d[2], &mut out[V_OVERLAY..]),
        _ => 0,
    };
    let head = [
        n as f32,
        n_grid as f32,
        n_over as f32,
        hot as f32,
        V_NODES as f32,
        V_HANDLES as f32,
        V_GRID as f32,
        V_POLY as f32,
        V_OVERLAY as f32,
        g.y_bot,
        g.x0,
        g.x0 + g.span,
        ENV_HANDLE_PX,
    ];
    out[..V_HEAD].copy_from_slice(&head);
    ENV_VIEW_LEN
}

/// The live level bar at the right edge for envelope level `level`: x, y, width, height; None when too low to show.
pub fn env_level_bar(level: f32, w: f32, h: f32) -> Option<[f32; 4]> {
    let lv = level.clamp(0.0, 1.0);
    if lv.is_nan() || lv <= ENV_BAR_MIN {
        return None;
    }
    let g = EnvGeom::new(w, h);
    let bar_h = lv * (g.y_bot - g.y_top);
    Some([w - ENV_BAR_RIGHT, g.y_bot - bar_h, ENV_BAR_W, bar_h])
}

/// Tags over the graph: BPM, LOOP, BEATS.
pub fn env_tags(p: &EnvParams, beat_grid: bool) -> String {
    [(p.bpm_sync, "BPM"), (p.looping, "LOOP"), (beat_grid, "BEATS")]
        .iter()
        .filter(|t| t.0)
        .map(|t| t.1)
        .collect::<Vec<_>>()
        .join(" ")
}

/// Envelope panel view options the menu and the level label change.
pub const ENV_OPS: [&str; 3] = ["LEVEL_DB", "LOCK", "GRID"];
pub const ENV_OP_LEVEL_DB: u32 = 0;
pub const ENV_OP_LOCK: u32 = 1;
pub const ENV_OP_GRID: u32 = 2;

/// The envelope panel's view, held by the engine: levels in dB or %, the beat grid, the zoom lock and the unlocked
/// view width, and the handle under the pointer or being dragged. `rev` moves on every change.
#[derive(Clone, Debug, PartialEq)]
pub struct EnvView {
    pub level_db: bool,
    pub beat_grid: bool,
    pub zoom_locked: bool,
    view_ms: f32,
    hover: i32,
    drag: i32,
    zoom_from: Option<(f32, f32)>,
    pub rev: u32,
}

impl Default for EnvView {
    fn default() -> Self {
        EnvView {
            level_db: true,
            beat_grid: false,
            zoom_locked: true,
            view_ms: 0.0,
            hover: -1,
            drag: -1,
            zoom_from: None,
            rev: 0,
        }
    }
}

impl EnvView {
    /// Width (ms) the graph shows: 0 is the locked auto-fit view.
    pub fn view_ms(&self) -> f32 {
        if self.zoom_locked {
            0.0
        } else {
            self.view_ms
        }
    }

    /// The handle drawn lit: the one dragged, else the one under the pointer.
    pub fn hot(&self) -> i32 {
        if self.drag >= 0 {
            self.drag
        } else {
            self.hover
        }
    }

    pub fn flag(&self, op: u32) -> bool {
        match op {
            ENV_OP_LEVEL_DB => self.level_db,
            ENV_OP_LOCK => self.zoom_locked,
            ENV_OP_GRID => self.beat_grid,
            _ => false,
        }
    }

    /// LEVEL_DB and LOCK flip (a lock change goes back to the auto-fit view); GRID takes `arg` (on when >= 0.5).
    pub fn op(&mut self, op: u32, arg: f32) {
        let was = self.clone();
        match op {
            ENV_OP_LEVEL_DB => self.level_db = !self.level_db,
            ENV_OP_LOCK => {
                self.zoom_locked = !self.zoom_locked;
                self.view_ms = 0.0;
            }
            ENV_OP_GRID => self.beat_grid = is_on(arg),
            _ => {}
        }
        self.bump(&was);
    }

    fn bump(&mut self, was: &EnvView) {
        if *self != *was {
            self.rev = self.rev.wrapping_add(1);
        }
    }
}

fn to_canvas(v: f32, canvas: f32, rect: f32) -> f32 {
    if rect > 0.0 {
        v * canvas / rect
    } else {
        v
    }
}

/// Folded card headers `card_summary` writes.
pub const CARDS: [&str; 8] = ["SUB", "OSC", "NOISE", "ENV", "VOICE", "VOICING", "UNISON", "MASTER"];
const ENV_SUMMARY: [(u32, &str); 4] = [(0, "ATK"), (2, "DEC"), (3, "SUS"), (4, "REL")];

fn osc_id(o: usize, k: u32) -> u32 {
    100 + 20 * o.min(2) as u32 + k
}

impl BassSynthEngine {
    /// A pointer on ENV `env`'s graph at page time `event_ms`: (`x`, `y`) px inside a `rw` x `rh` px box drawn
    /// on a `cw` x `ch` px canvas. DOWN on a curve handle drags it, elsewhere starts a zoom drag (unlocked view
    /// only); MOVE drags, zooms or hovers; UP ends; RESET on a handle puts its curve back to linear.
    #[allow(clippy::too_many_arguments)]
    pub fn env_pointer(
        &mut self,
        env: usize,
        phase: u32,
        x: f32,
        y: f32,
        rw: f32,
        rh: f32,
        cw: f32,
        ch: f32,
        event_ms: f64,
    ) {
        let env = env.min(NUM_ENVS - 1);
        let p = self.params.env_params[env];
        let bpm = self.params.bpm;
        let was = self.env_view.clone();
        let mut d = [0.0f32; GRAPH_LEN];
        envelope::graph(env, &p, bpm, was.beat_grid, was.view_ms(), &mut d);
        let g = EnvGeom::new(cw, ch);
        let (px, py) = (to_canvas(x, cw, rw), to_canvas(y, ch, rh));
        let hit = env_hit(&d, &g, px, py);
        let mut set = None;
        let v = &mut self.env_view;
        match Pointer::from_u32(phase) {
            Pointer::Down => {
                if hit >= 0 {
                    v.drag = hit;
                } else if !v.zoom_locked {
                    v.zoom_from = Some((y, v.view_ms));
                }
            }
            Pointer::Move => {
                if let Some((y0, from)) = v.zoom_from {
                    v.view_ms = envelope::zoom_view(&p, bpm, from, y0 - y);
                } else if v.drag >= 0 {
                    let stage = v.drag as usize;
                    set = Some((
                        envelope::curve_id(env, stage),
                        envelope::curve_from_handle(env, &p, stage, g.level(py)),
                    ));
                } else {
                    v.hover = hit;
                }
            }
            Pointer::Up => {
                v.zoom_from = None;
                v.drag = -1;
            }
            Pointer::Reset => {
                if hit >= 0 {
                    let id = envelope::curve_id(env, hit as usize);
                    set = meta(id).map(|m| (id, m.default));
                }
            }
        }
        v.bump(&was);
        if let Some((id, value)) = set {
            self.input_at(event_ms, MidiAction::Param { id, value });
        }
    }

    /// ENV `env`'s graph in px for a `w` x `h` canvas (`env_view_px`), with the amp envelope behind any other.
    pub fn env_view_px(&self, env: usize, w: f32, h: f32, out: &mut [f32]) -> usize {
        let env = env.min(NUM_ENVS - 1);
        let v = &self.env_view;
        let graph = |e: usize, buf: &mut [f32; GRAPH_LEN]| {
            envelope::graph(
                e,
                &self.params.env_params[e],
                self.params.bpm,
                v.beat_grid,
                v.view_ms(),
                buf,
            );
        };
        let mut d = [0.0f32; GRAPH_LEN];
        graph(env, &mut d);
        let mut amp = [0.0f32; GRAPH_LEN];
        let overlay = (env > 0).then(|| {
            graph(0, &mut amp);
            &amp[..]
        });
        env_view_px(&d, overlay, w, h, v.hot(), out)
    }

    pub fn env_tags(&self, env: usize) -> String {
        env_tags(&self.params.env_params[env.min(NUM_ENVS - 1)], self.env_view.beat_grid)
    }

    fn readout(&self, id: u32, style: Readout) -> String {
        let mut s = String::new();
        if let Some(m) = meta(id) {
            ui_law::readout(m, self.get_param(id), style, &mut s);
        }
        s
    }

    fn on_off(&self, id: u32) -> &'static str {
        if on(self.get_param(id)) {
            "ON"
        } else {
            "OFF"
        }
    }

    fn name_of(&self, names: &[&'static str], id: u32) -> &'static str {
        let i = index(self.get_param(id));
        if i < 0 {
            ""
        } else {
            names.get(i as usize).copied().unwrap_or("")
        }
    }

    /// Folded header of card `card` (`CARDS`) for oscillator or envelope `i`: the parts joined with " · ". The OSC
    /// card's source name goes between `part` 0 and `part` 1, so it comes in two parts; every other card is part 0.
    pub fn card_summary(&self, card: u32, i: usize, part: u32) -> String {
        let fader = Readout::Fader;
        let knob = Readout::Knob;
        let parts: Vec<String> = match (card, part) {
            (0, 0) => vec![
                self.on_off(pid::SUB_ENABLED).into(),
                self.name_of(&labels::OSC_ROUTE, pid::SUB_ROUTE).into(),
                format!("OCT {}", index(self.get_param(pid::SUB_OCTAVE))),
                self.name_of(&labels::SUB_SHAPE, pid::SUB_SHAPE).into(),
                format!("LVL {}", self.readout(pid::SUB_LEVEL, knob)),
            ],
            (1, 0) => vec![
                self.on_off(osc_id(i, 0)).into(),
                self.name_of(&labels::OSC_MODE, osc_id(i, 1)).into(),
            ],
            (1, 1) => vec![
                self.name_of(&labels::OSC_ROUTE, osc_id(i, 19)).into(),
                format!("LVL {}", self.readout(osc_id(i, 18), knob)),
            ],
            (2, 0) => vec![
                self.on_off(pid::NOISE_ENABLED).into(),
                self.name_of(&labels::NOISE_TYPE, pid::NOISE_TYPE).into(),
                self.name_of(&labels::OSC_ROUTE, pid::NOISE_ROUTE).into(),
                format!("LVL {}", self.readout(pid::NOISE_LEVEL, knob)),
            ],
            (3, 0) => {
                let e = i.min(NUM_ENVS - 1);
                let p = &self.params.env_params[e];
                let mut parts = vec![format!("ENV {}", e + 1)];
                for (f, label) in ENV_SUMMARY {
                    let pos = envelope::knob_pos(e, p, f, self.get_param(envelope::knob_param(e, p, f)));
                    let mut s = String::new();
                    envelope::knob_readout(e, p, f, pos, self.env_view.level_db, &mut s);
                    parts.push(format!("{label} {s}"));
                }
                parts
            }
            (4, 0) => vec![
                if on(self.get_param(pid::MONO)) { "MONO" } else { "POLY" }.into(),
                if on(self.get_param(pid::LEGATO)) { "LEGATO" } else { "" }.into(),
                format!("PORTA {}", self.readout(pid::GLIDE_MS, knob)),
            ],
            (5, 0) => vec![
                if on(self.get_param(pid::MONO)) {
                    "MONO".into()
                } else {
                    format!("POLY {}", self.readout(pid::POLY, fader))
                },
                format!("PORTA {}", self.readout(pid::GLIDE_MS, fader)),
                self.name_of(&labels::STEAL_PRIORITY, pid::STEAL_PRIORITY).into(),
            ],
            (6, 0) => (0..3)
                .map(|o| format!("{} ×{}", ["A", "B", "C"][o], index(self.get_param(osc_id(o, 7)))))
                .collect(),
            (7, 0) => vec![
                format!("MAIN {}", self.readout(pid::MASTER_GAIN, fader)),
                self.readout(pid::BPM, fader),
            ],
            _ => Vec::new(),
        };
        let mut out = String::new();
        for p in parts.iter().filter(|p| !p.is_empty()) {
            if !out.is_empty() {
                out.push_str(" · ");
            }
            let _ = write!(out, "{p}");
        }
        out
    }
}

#[cfg(test)]
#[path = "synth_view_tests.rs"]
mod tests;

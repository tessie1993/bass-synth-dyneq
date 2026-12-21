//! The dynamic EQ editor's view laws: plot geometry and grid, the band matrix rows and cells, the meters and their
//! readouts, the band channel menu, and the Q wheel the engine runs on its own value.

use bass_synth_dsp::dynamic_eq::auto_eq::SPEC_BINS;
use bass_synth_dsp::dynamic_eq::EDGE_SLOPES_DB;
use bass_synth_dsp::labels::note_name;
use bass_synth_dsp::math::{freq_to_norm, norm_to_freq};
use bass_synth_dsp::midi_map::MidiAction;
use bass_synth_dsp::param_meta::{from_norm, meta, to_norm};
use bass_synth_dsp::ui_law::{eq_readout, EqReadout};
use bass_synth_dsp::BassSynthEngine;

const BAND_BASE: u32 = 500;
const BAND_STRIDE: u32 = 30;
pub const BANDS: u32 = 7;
pub const FIELD_ON: u32 = 0;
pub const FIELD_Q: u32 = 4;

/// Param id of field `field` of EQ band `band`.
pub fn band_param(band: u32, field: u32) -> u32 {
    BAND_BASE + band.min(BANDS - 1) * BAND_STRIDE + field
}

/// A band switch value as the engine reported it: true when on.
pub fn band_on(v: f32) -> bool {
    v >= 0.5
}

// --- Plot ---

const PAD_L: f32 = 38.0;
const PAD_R: f32 = 36.0;
const PAD_T: f32 = 14.0;
const PAD_B: f32 = 22.0;
const MIN_PLOT_PX: f32 = 40.0;
/// The gain axis spans +-PLOT_DB; the spectrum axis SPEC_FLOOR_DB..0.
const PLOT_DB: f32 = 24.0;
const SPEC_FLOOR_DB: f32 = -60.0;
const MIN_HZ: f32 = 20.0;
const MAX_HZ: f32 = 20_000.0;

/// The plot inside a canvas of `css_w` x `css_h` css px: [x, y, w, h].
pub fn plot_rect(css_w: f32, css_h: f32) -> [f32; 4] {
    [
        PAD_L,
        PAD_T,
        (css_w - PAD_L - PAD_R).max(MIN_PLOT_PX),
        (css_h - PAD_T - PAD_B).max(MIN_PLOT_PX),
    ]
}

/// X px of frequency `hz` on a plot starting at `x0`, `w` px wide.
pub fn plot_x(hz: f32, x0: f32, w: f32) -> f32 {
    x0 + freq_to_norm(hz.clamp(MIN_HZ, MAX_HZ)) * w
}

/// Frequency at `px`, the inverse of `plot_x` within the plot.
pub fn plot_freq(px: f32, x0: f32, w: f32) -> f32 {
    norm_to_freq(((px - x0) / w.max(1.0)).clamp(0.0, 1.0))
}

/// Y px of gain `db` on a plot starting at `y0`, `h` px tall.
pub fn plot_y(db: f32, y0: f32, h: f32) -> f32 {
    y0 + (PLOT_DB - db.clamp(-PLOT_DB, PLOT_DB)) / (2.0 * PLOT_DB) * h
}

/// Gain at `py`, the inverse of `plot_y` within the plot.
pub fn plot_db(py: f32, y0: f32, h: f32) -> f32 {
    let t = ((py - y0) / h.max(1.0)).clamp(0.0, 1.0);
    PLOT_DB - t * 2.0 * PLOT_DB
}

/// Y px of spectrum level `db`.
pub fn spec_y(db: f32, y0: f32, h: f32) -> f32 {
    y0 + db.clamp(SPEC_FLOOR_DB, 0.0) / SPEC_FLOOR_DB * h
}

/// Plot axes with ticks: gain grid and labels, spectrum labels, frequency grid, frequency labels.
pub const AXIS_GAIN: u32 = 0;
pub const AXIS_SPEC: u32 = 1;
pub const AXIS_FREQ_GRID: u32 = 2;
pub const AXIS_FREQ_LABEL: u32 = 3;

const GAIN_TICKS: [f32; 9] = [24.0, 18.0, 12.0, 6.0, 0.0, -6.0, -12.0, -18.0, -24.0];
const SPEC_TICKS: [f32; 7] = [0.0, -10.0, -20.0, -30.0, -40.0, -50.0, -60.0];
const FREQ_GRID: [f32; 13] = [
    20.0, 30.0, 40.0, 50.0, 100.0, 200.0, 300.0, 500.0, 1000.0, 2000.0, 5000.0, 10000.0, 20000.0,
];
const FREQ_LABELS: [f32; 10] = [
    20.0, 50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0, 5000.0, 10000.0, 20000.0,
];

fn ticks(axis: u32) -> &'static [f32] {
    match axis {
        AXIS_GAIN => &GAIN_TICKS,
        AXIS_SPEC => &SPEC_TICKS,
        AXIS_FREQ_GRID => &FREQ_GRID,
        AXIS_FREQ_LABEL => &FREQ_LABELS,
        _ => &[],
    }
}

pub fn tick_count(axis: u32) -> usize {
    ticks(axis).len()
}

/// Px of tick `i` of `axis` on the plot `rect` (y for the dB axes, x for the frequency axes); NaN past the end.
pub fn tick_px(axis: u32, i: usize, rect: [f32; 4]) -> f32 {
    let Some(&v) = ticks(axis).get(i) else {
        return f32::NAN;
    };
    let [x, y, w, h] = rect;
    match axis {
        AXIS_GAIN => plot_y(v, y, h),
        AXIS_SPEC => spec_y(v, y, h),
        _ => plot_x(v, x, w),
    }
}

/// True for the 0 dB line of the gain grid, drawn stronger.
pub fn tick_major(axis: u32, i: usize) -> bool {
    axis == AXIS_GAIN && ticks(axis).get(i) == Some(&0.0)
}

/// Label of tick `i` of `axis`: "+24", "-10", "500", "2k".
pub fn tick_label(axis: u32, i: usize) -> String {
    let Some(&v) = ticks(axis).get(i) else {
        return String::new();
    };
    match axis {
        AXIS_GAIN if v > 0.0 => format!("+{v}"),
        AXIS_FREQ_LABEL | AXIS_FREQ_GRID if v >= 1000.0 => format!("{}k", v / 1000.0),
        _ => format!("{v}"),
    }
}

// --- Band matrix ---

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CellText {
    Menu,
    Readout(EqReadout),
    Q,
}

/// Rows of the band matrix: label, band field, how a cell reads.
const MATRIX_ROWS: [(&str, u32, CellText); 8] = [
    ("Filter", 1, CellText::Menu),
    ("Frequency", 2, CellText::Readout(EqReadout::Freq)),
    ("Q", 4, CellText::Q),
    ("Gain", 3, CellText::Readout(EqReadout::Gain)),
    ("Dynamics", 8, CellText::Readout(EqReadout::Gain)),
    ("Attack", 11, CellText::Readout(EqReadout::Time)),
    ("Release", 12, CellText::Readout(EqReadout::Time)),
    ("Threshold", 9, CellText::Readout(EqReadout::Threshold)),
];

pub fn matrix_rows() -> usize {
    MATRIX_ROWS.len()
}

pub fn matrix_row_label(r: usize) -> &'static str {
    MATRIX_ROWS.get(r).map_or("", |row| row.0)
}

/// Band field of row `r`; u32::MAX for an unknown row.
pub fn matrix_row_field(r: usize) -> u32 {
    MATRIX_ROWS.get(r).map_or(u32::MAX, |row| row.1)
}

/// True when row `r` is a menu (the filter type), not a bar.
pub fn matrix_row_menu(r: usize) -> bool {
    MATRIX_ROWS.get(r).is_some_and(|row| row.2 == CellText::Menu)
}

/// Text of a bar cell of row `r` at `v`.
pub fn matrix_cell_text(r: usize, v: f32) -> String {
    let mut s = String::new();
    match MATRIX_ROWS.get(r).map(|row| row.2) {
        Some(CellText::Readout(kind)) => eq_readout(kind, v, &mut s),
        Some(CellText::Q) => s = bass_synth_dsp::knob::fixed2(v as f64),
        _ => {}
    }
    s
}

/// Fill of a bar cell on param `id` at `v`, in % of the cell: [left, width]. A bipolar param fills from the middle.
pub fn matrix_cell_fill(id: u32, v: f32) -> [f32; 2] {
    let Some(m) = meta(id) else {
        return [0.0, 0.0];
    };
    let pos = to_norm(m, v) * 100.0;
    if m.min < 0.0 && m.max > 0.0 {
        let centre = 50.0;
        [pos.min(centre), (pos - centre).abs()]
    } else {
        [0.0, pos]
    }
}

// --- Meters ---

const METER_FLOOR_DB: f32 = -60.0;
const GR_SPAN_DB: f32 = 24.0;
const DET_FLOOR_DB: f32 = -80.0;
const PITCH_MIN_HZ: f32 = 20.0;

fn fixed1(v: f32) -> String {
    if v == 0.0 {
        return "0.0".into();
    }
    format!("{v:.1}")
}

/// Height in % of a level meter at `db`.
pub fn meter_pct(db: f32) -> f32 {
    ((db - METER_FLOOR_DB) / -METER_FLOOR_DB * 100.0).clamp(0.0, 100.0)
}

/// Height in % of the gain reduction meter at `gr_db`.
pub fn gr_pct(gr_db: f32) -> f32 {
    (gr_db.abs() / GR_SPAN_DB * 100.0).clamp(0.0, 100.0)
}

/// Readout of a stereo level meter: the louder side, "-inf" when both are at the floor.
pub fn meter_text(l_db: f32, r_db: f32) -> String {
    if l_db <= METER_FLOOR_DB && r_db <= METER_FLOOR_DB {
        "-inf".into()
    } else {
        fixed1(l_db.max(r_db))
    }
}

pub fn gr_text(gr_db: f32) -> String {
    fixed1(gr_db)
}

/// Readout of the band detector level.
pub fn det_text(db: f32) -> String {
    if db <= DET_FLOOR_DB {
        "-inf".into()
    } else {
        format!("{} dB", fixed1(db))
    }
}

/// Readout of the tracked pitch: "110.0 Hz (A2)", "-- Hz" below 20 Hz.
pub fn pitch_text(hz: f32) -> String {
    if hz.is_nan() || hz < PITCH_MIN_HZ {
        return "-- Hz".into();
    }
    let midi = (69.0 + 12.0 * (hz / 440.0).log2()).round();
    let note = if (0.0..=127.0).contains(&midi) {
        note_name(midi as u8)
    } else {
        "--".into()
    };
    format!("{} Hz ({note})", fixed1(hz))
}

// --- Band channel menu ---

const CHANNELS_LR: [&str; 3] = ["L+R (Both)", "Left", "Right"];
const CHANNELS_MS: [&str; 3] = ["M+S (Both)", "Mid", "Side"];

/// The band channel menu's entries, one per line, as the M/S mode value `ms` names them.
pub fn channel_labels(ms: f32) -> String {
    let l = if ms >= 0.5 { CHANNELS_MS } else { CHANNELS_LR };
    l.join("\n")
}

/// The entry the menu shows for band channel value `ch`.
pub fn channel_index(ch: f32) -> u32 {
    if ch.is_nan() {
        return 0;
    }
    ch.round().clamp(0.0, 2.0) as u32
}

// --- Q wheel ---

const Q_WHEEL_FACTOR: f32 = 1.12;

/// Q after one wheel notch from `q` (`dy` < 0 widens Q up), within param `id`'s range.
pub fn q_wheel(id: u32, q: f32, dy: f32) -> f32 {
    let f = if dy < 0.0 { Q_WHEEL_FACTOR } else { 1.0 / Q_WHEEL_FACTOR };
    let next = q * f;
    meta(id).map_or(next, |m| next.clamp(m.min, m.max))
}

/// A wheel notch (`dy` as deltaY) over EQ band `band` at page time `event_ms`: steps its Q from the stored
/// value. Nothing for a band switched off. True when it queued a value.
pub fn eq_q_wheel_input(e: &mut BassSynthEngine, band: u32, dy: f32, event_ms: f64) -> bool {
    if band >= BANDS || !band_on(e.get_param(band_param(band, FIELD_ON))) {
        return false;
    }
    let id = band_param(band, FIELD_Q);
    let value = q_wheel(id, e.get_param(id), dy);
    e.input_at(event_ms, MidiAction::Param { id, value });
    true
}

// --- Menus ---

/// Entry a menu on param `id` shows at `v`: whole steps from its minimum, the inverse of
/// `BassSynthEngine::param_pick`. A param with no table entry (a sidechain source) reads as its whole value.
pub fn pick_index(id: u32, v: f32) -> u32 {
    if v.is_nan() {
        return 0;
    }
    match meta(id) {
        Some(m) => {
            let step = if m.step > 0.0 { m.step } else { 1.0 };
            ((v.clamp(m.min, m.max) - m.min) / step).round() as u32
        }
        None => v.round().max(0.0) as u32,
    }
}

/// Entry of the edge slope menu (`EDGE_SLOPES_DB`) nearest `db`.
pub fn edge_slope_index(db: f32) -> u32 {
    let mut best = 0;
    for (i, &s) in EDGE_SLOPES_DB.iter().enumerate() {
        if (s as f32 - db).abs() < (EDGE_SLOPES_DB[best] as f32 - db).abs() {
            best = i;
        }
    }
    best as u32
}

/// True when bit `bit` of the harmonic grid mask `v` is set.
pub fn harm_bit(v: f32, bit: u32) -> bool {
    bit < HARM_BITS && (v.round().max(0.0) as u32 & HARM_MASK) & (1 << bit) != 0
}

/// The harmonic grid mask `v` with bit `bit` flipped.
pub fn harm_flip(v: f32, bit: u32) -> f32 {
    let mask = v.round().max(0.0) as u32 & HARM_MASK;
    if bit >= HARM_BITS {
        return mask as f32;
    }
    (mask ^ (1 << bit)) as f32
}

const HARM_BITS: u32 = 6;
const HARM_MASK: u32 = (1 << HARM_BITS) - 1;

// --- Sliders ---

#[derive(Clone, Copy, Debug, PartialEq)]
enum SliderText {
    Readout(EqReadout),
    Q,
    Rms,
    Ms(usize),
    Pct(usize),
    Plain(usize),
    Semis,
    SignedSemis,
    Count,
    Hz,
}

const MOD_BASE: u32 = 720;
const MOD_STRIDE: u32 = 8;
const MODS: u32 = 4;
const SMOOTHNESS: u32 = 407;
const NONLINEAR: u32 = 408;
const DRY_WET: u32 = 401;
/// Input step of a log slider, which runs on 0..1.
const LOG_STEP: f32 = 0.001;
const RMS_PEAK_MS: f32 = 0.1;

/// The EQ editor's sliders and bars by param: input step (0 for a log slider) and readout.
fn slider(id: u32) -> Option<(f32, SliderText)> {
    use EqReadout::*;
    use SliderText::*;
    let band_end = BAND_BASE + BANDS * BAND_STRIDE;
    if (BAND_BASE..band_end).contains(&id) {
        return Some(match (id - BAND_BASE) % BAND_STRIDE {
            2 | 23 => (0.0, Readout(Freq)),
            3 | 8 | 10 => (0.1, Readout(Gain)),
            4 | 24 => (0.0, Q),
            9 => (0.5, Readout(Threshold)),
            11 => (1.0, Readout(Time)),
            12 => (5.0, Readout(Time)),
            13 | 17 | 25 => (0.01, Pct(0)),
            14 => (1.0, Rms),
            15 => (1.0, Ms(0)),
            16 => (0.5, Ms(1)),
            27 => (0.5, Semis),
            28 => (1.0, Count),
            _ => return None,
        });
    }
    if (MOD_BASE..MOD_BASE + MODS * MOD_STRIDE).contains(&id) {
        return Some(match (id - MOD_BASE) % MOD_STRIDE {
            4 => (0.05, Hz),
            5 => (0.01, Pct(0)),
            6 => (1.0, SignedSemis),
            _ => return None,
        });
    }
    match id {
        SMOOTHNESS => Some((0.1, Plain(1))),
        NONLINEAR => Some((0.01, Pct(1))),
        DRY_WET => Some((0.01, Pct(0))),
        _ => None,
    }
}

/// Attribute `k` of the range input of slider `id`: 0 min, 1 max, 2 step. NaN for an unknown slider.
pub fn slider_attr(id: u32, k: u32) -> f32 {
    let (Some((step, _)), Some(m)) = (slider(id), meta(id)) else {
        return f32::NAN;
    };
    let log = step == 0.0;
    match k {
        0 if log => 0.0,
        1 if log => 1.0,
        2 if log => LOG_STEP,
        0 => m.min,
        1 => m.max,
        2 => step,
        _ => f32::NAN,
    }
}

/// Where slider `id` sits for value `v` (its input's value).
pub fn slider_pos(id: u32, v: f32) -> f32 {
    match (slider(id), meta(id)) {
        (Some((step, _)), Some(m)) if step == 0.0 => to_norm(m, v),
        (_, Some(m)) => v.clamp(m.min, m.max),
        _ => v,
    }
}

/// Value of param `id` at slider position `pos`, the inverse of `slider_pos`.
pub fn slider_value(id: u32, pos: f32) -> f32 {
    match (slider(id), meta(id)) {
        (Some((step, _)), Some(m)) if step == 0.0 => from_norm(m, pos),
        (_, Some(m)) => pos.clamp(m.min, m.max),
        _ => pos,
    }
}

/// Readout of slider `id` at `v`.
pub fn slider_text(id: u32, v: f32) -> String {
    let Some((_, text)) = slider(id) else {
        return String::new();
    };
    let mut s = String::new();
    match text {
        SliderText::Readout(kind) => eq_readout(kind, v, &mut s),
        SliderText::Q => s = bass_synth_dsp::knob::fixed2(v as f64),
        SliderText::Rms if v <= RMS_PEAK_MS => s.push_str("Peak"),
        SliderText::Rms => s = format!("{v:.0} ms"),
        SliderText::Ms(d) => s = format!("{v:.d$} ms"),
        SliderText::Pct(d) => s = format!("{:.d$}%", v * 100.0),
        SliderText::Plain(d) => s = format!("{v:.d$}%"),
        SliderText::Semis => s = format!("{v:.1} st"),
        SliderText::SignedSemis => {
            let r = v.round();
            s = format!("{}{} st", if r >= 0.0 { "+" } else { "" }, r);
        }
        SliderText::Count => s = format!("{}", v.round()),
        SliderText::Hz => s = format!("{v:.2} Hz"),
    }
    s
}

/// Value of bar param `id` for a press `x` px into a bar `w` px wide.
pub fn bar_value(id: u32, x: f32, w: f32) -> f32 {
    let n = (x / w.max(1.0)).clamp(0.0, 1.0);
    meta(id).map_or(n, |m| from_norm(m, n))
}

// --- Plot gestures ---

const NODE_R: f32 = 22.0;
const NODE_R_TOUCH: f32 = 26.0;
const HANDLE_R: f32 = 14.0;
const HANDLE_R_TOUCH: f32 = 18.0;
const EDGE_GRAB_PX: f32 = 16.0;
/// An edge filter switched off is grabbed only by its tag at the top of the plot.
const EDGE_TAG_ZONE_PX: f32 = 26.0;
const WHISKER_GRAB_DB: f32 = 0.25;
const WHISKER_SHOWN_DB: f32 = 0.15;
const LIVE_DOT_DB: f32 = 0.08;
const TETHER_HZ: f32 = 1.5;

/// True when a press at (`px`, `py`) grabs the handle at (`x`, `y`).
pub fn hit_handle(px: f32, py: f32, x: f32, y: f32, touch: bool) -> bool {
    (px - x).hypot(py - y) <= if touch { HANDLE_R_TOUCH } else { HANDLE_R }
}

/// Distance of a press at (`px`, `py`) from the band node at (`x`, `y`); -1 out of its reach.
pub fn hit_node(px: f32, py: f32, x: f32, y: f32, touch: bool) -> f32 {
    let d = (px - x).hypot(py - y);
    if d <= if touch { NODE_R_TOUCH } else { NODE_R } {
        d
    } else {
        -1.0
    }
}

/// True when a press at (`px`, `py`) grabs the edge filter line at `x` (switched `on`) on a plot from `y0`.
pub fn hit_edge(px: f32, py: f32, x: f32, on: bool, y0: f32) -> bool {
    (px - x).abs() <= EDGE_GRAB_PX && (on || py <= y0 + EDGE_TAG_ZONE_PX)
}

/// True when a band's dynamic whisker is drawn (`grab` false) or can be grabbed (`grab` true) at `dyn_db`.
pub fn whisker(dyn_db: f32, grab: bool) -> bool {
    dyn_db.abs() >= if grab { WHISKER_GRAB_DB } else { WHISKER_SHOWN_DB }
}

/// True when the live gain dot of a band moving by `dyn_db` is drawn.
pub fn live_dot(dyn_db: f32) -> bool {
    dyn_db.abs() >= LIVE_DOT_DB
}

/// True when a band at `hz` that the pitch tracker moved to `eff_hz` draws its tether.
pub fn tether(eff_hz: f32, hz: f32) -> bool {
    eff_hz >= MIN_HZ && (eff_hz - hz).abs() > TETHER_HZ
}

/// X px of a band's Q handle (`side` 0 left, 1 right) around its node at `cx`.
pub fn q_handle_x(cx: f32, q: f32, side: u32) -> f32 {
    let d = bass_synth_dsp::ui_law::eq_q_handle_dist(q);
    if side == 0 {
        cx - d
    } else {
        cx + d
    }
}

/// Q of a band whose handle (`side` 0 left, 1 right) is dragged to `px` from its node at `cx`.
pub fn q_handle_drag(cx: f32, px: f32, side: u32) -> f32 {
    bass_synth_dsp::ui_law::eq_q_from_drag(if side == 0 { cx - px } else { px - cx })
}

/// Frequency of edge filter param `id` dragged to `px` on a plot from `x0`, `w` px wide, within its range.
pub fn edge_drag_freq(id: u32, px: f32, x0: f32, w: f32) -> f32 {
    let f = plot_freq(px, x0, w);
    meta(id).map_or(f, |m| f.clamp(m.min, m.max))
}

/// Dynamic gain of a band at `gain_db` whose whisker is dragged to `py`: the inverse of `eq_band_tip_db`.
pub fn whisker_dyn(py: f32, y0: f32, h: f32, gain_db: f32) -> f32 {
    (plot_db(py, y0, h) - gain_db).clamp(-PLOT_DB, PLOT_DB)
}

/// Auto-listen param `id` set to `v` (a band's frequency or Q), within its range.
pub fn listen_value(id: u32, v: f32) -> f32 {
    meta(id).map_or(v, |m| v.clamp(m.min, m.max))
}

// --- Plot drawing ---

/// X px of curve bin `i` on a plot from `x0`, `w` px wide.
pub fn bin_x(i: u32, x0: f32, w: f32) -> f32 {
    x0 + i as f32 / (SPEC_BINS - 1) as f32 * w
}

pub fn bins() -> usize {
    SPEC_BINS
}

const LABEL_GAP_PX: f32 = 4.0;
const FREQ_LABEL_GAP_PX: f32 = 5.0;

/// Where the label of tick `i` of `axis` sits on the plot `rect`: [x, y].
pub fn tick_label_at(axis: u32, i: usize, rect: [f32; 4]) -> [f32; 2] {
    let [x, y, w, h] = rect;
    let p = tick_px(axis, i, rect);
    match axis {
        AXIS_GAIN => [x - LABEL_GAP_PX, p],
        AXIS_SPEC => [x + w + LABEL_GAP_PX, p],
        _ => [p, y + h + FREQ_LABEL_GAP_PX],
    }
}

const TAG_W: f32 = 26.0;
const TAG_H: f32 = 15.0;
const TAG_INSET: f32 = 2.0;
const TAG_TOP: f32 = 3.0;

/// The tag of an edge filter line at `x` on the plot `rect`: [x, y, w, h, text x, text y].
pub fn edge_tag(x: f32, rect: [f32; 4]) -> [f32; 6] {
    let [x0, y0, w, _] = rect;
    let left = (x - TAG_W / 2.0).min(x0 + w - TAG_W - TAG_INSET).max(x0 + TAG_INSET);
    let top = y0 + TAG_TOP;
    [left, top, TAG_W, TAG_H, left + TAG_W / 2.0, top + TAG_H / 2.0]
}

/// Area guide kinds (`eq_area_text`): a keyboard strip, alternating ranges, or coloured regions.
const AREA_KEYS: u32 = 1;
const AREA_RANGES: u32 = 2;

/// Region `idx` (`lo_hz`..`hi_hz`) of an area guide of `kind` and `size`, at the `top` or bottom of the plot `rect`;
/// `black` marks a black key. [x, y, w, fill h, outline h, label x, label y, label shown, label max width].
#[allow(clippy::too_many_arguments)]
pub fn area_box(
    kind: u32,
    size: f32,
    top: bool,
    black: bool,
    lo_hz: f32,
    hi_hz: f32,
    idx: u32,
    rect: [f32; 4],
) -> [f32; 9] {
    let [x0, y0, w, h] = rect;
    let (a, b) = (plot_x(lo_hz, x0, w), plot_x(hi_hz, x0, w));
    let shown = |on: bool| if on { 1.0 } else { 0.0 };
    match kind {
        AREA_KEYS => {
            let strip = 10.0 + 8.0 * size;
            let y = if top { y0 } else { y0 + h - strip };
            let fill = if black { strip * 0.65 } else { strip };
            [
                a,
                y,
                (b - a).max(1.0),
                fill,
                strip,
                a + 2.0,
                y + strip - 4.0,
                shown(b - a >= 6.0),
                f32::MAX,
            ]
        }
        AREA_RANGES => [a, y0, b - a, h, h, a + 4.0, y0 + 16.0, 1.0, f32::MAX],
        _ => {
            let bw = (b - a).max(2.0);
            let ly = y0 + 14.0 + (idx % 2) as f32 * 14.0;
            [a, y0, bw, h, h, a + 4.0, ly, shown(bw > 26.0), bw - 6.0]
        }
    }
}

const SONO_FLOOR_DB: f32 = -68.0;
const SONO_SPAN_DB: f32 = 62.0;

/// Spectrum bin drawn on row `py` of a sonogram `h` px tall (low frequencies at the bottom).
pub fn sono_bin(py: u32, h: u32) -> u32 {
    let n = 1.0 - py as f32 / (h.max(2) - 1) as f32;
    (n * (SPEC_BINS - 1) as f32).round().clamp(0.0, (SPEC_BINS - 1) as f32) as u32
}

/// CSS colour of a sonogram pixel at `db`.
pub fn sono_color(db: f32) -> String {
    let mag = ((db - SONO_FLOOR_DB) / SONO_SPAN_DB).clamp(0.0, 1.0);
    let a = mag * 0.82;
    let (r, g, b, a) = if mag > 0.72 {
        (250.0, (215.0 - (mag - 0.72) * 200.0).round(), 70.0, a)
    } else if mag > 0.42 {
        let t = (mag - 0.42) / 0.3;
        (
            (55.0 + t * 190.0).round(),
            (145.0 + t * 65.0).round(),
            (150.0 - t * 90.0).round(),
            a,
        )
    } else if mag > 0.12 {
        let t = (mag - 0.12) / 0.3;
        (
            (25.0 + t * 30.0).round(),
            (65.0 + t * 80.0).round(),
            (105.0 + t * 45.0).round(),
            a,
        )
    } else {
        (20.0, 42.0, 60.0, 0.0)
    };
    format!("rgba({r},{g},{b},{a:.2})")
}

const MIN_CANVAS_W: f32 = 200.0;
const MIN_CANVAS_H: f32 = 180.0;

/// Backing store px of the plot canvas along `axis` (0 width, 1 height) for a box `css` px long at `dpr`.
pub fn canvas_px(css: f32, dpr: f32, axis: u32) -> f32 {
    let min = if axis == 0 { MIN_CANVAS_W } else { MIN_CANVAS_H };
    (css.floor().max(min) * dpr).floor()
}

// --- Phone layout ---

const MIN_PANE_H: f32 = 200.0;

/// Leading number of a CSS length ("12.5px"), 0 for "auto".
fn css_px(text: &str) -> f32 {
    let t = text.trim();
    let end = t
        .char_indices()
        .find(|&(i, c)| !(c.is_ascii_digit() || c == '.' || (i == 0 && (c == '-' || c == '+'))))
        .map_or(t.len(), |(i, _)| i);
    t[..end].parse().unwrap_or(0.0)
}

/// Top of the phone pane below sticky chrome so far at `acc`, past a bar at `r_top` css `css_top`, `r_h` px tall,
/// in a view `vh` px tall. Bars in the lower half do not count.
pub fn chrome_top(acc: f32, css_top: &str, r_top: f32, r_h: f32, vh: f32) -> f32 {
    if r_h <= 0.0 || r_top > vh / 2.0 {
        return acc;
    }
    acc.max(css_px(css_top) + r_h)
}

/// Bottom of the phone pane above docked chrome so far at `acc`, past a bar at `r_top`, `r_h` px tall.
pub fn chrome_bottom(acc: f32, r_top: f32, r_h: f32, vh: f32) -> f32 {
    if r_h > 0.0 && r_top > vh / 2.0 {
        acc.min(r_top)
    } else {
        acc
    }
}

/// Height of the phone pane between `top` and `bottom`.
pub fn pane_h(top: f32, bottom: f32) -> f32 {
    (bottom - top).max(MIN_PANE_H)
}

/// A CSS px length of `v`, whole px.
pub fn px_text(v: f32) -> String {
    format!("{}px", v.round())
}

/// Scroll of the band chip row (`view_w` wide, at `scroll`) that centres a chip at `left`, `w` wide; -1 when it
/// is centred already.
pub fn chip_scroll(left: f32, w: f32, view_w: f32, scroll: f32) -> f32 {
    let want = left - (view_w - w) / 2.0;
    if (scroll - want).abs() > 1.0 {
        want.max(0.0)
    } else {
        -1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    #[test]
    fn the_plot_maps_gain_and_frequency_to_px_and_back() {
        assert_eq!(plot_rect(400.0, 200.0), [38.0, 14.0, 326.0, 164.0]);
        assert_eq!(plot_rect(10.0, 10.0)[2..], [40.0, 40.0]);
        assert_eq!(plot_y(24.0, 10.0, 100.0), 10.0);
        assert_eq!(plot_y(0.0, 10.0, 100.0), 60.0);
        assert_eq!(plot_y(-40.0, 10.0, 100.0), 110.0);
        assert_eq!(plot_db(60.0, 10.0, 100.0), 0.0);
        assert_eq!(plot_db(500.0, 10.0, 100.0), -24.0);
        assert_eq!(plot_x(20.0, 5.0, 300.0), 5.0);
        assert!(close(plot_x(20_000.0, 5.0, 300.0), 305.0));
        assert!(close(plot_x(1.0, 5.0, 300.0), 5.0));
        assert!(close(plot_freq(plot_x(1000.0, 5.0, 300.0), 5.0, 300.0), 1000.0));
        assert_eq!(plot_freq(-50.0, 5.0, 300.0), 20.0);
        assert_eq!(spec_y(0.0, 10.0, 120.0), 10.0);
        assert_eq!(spec_y(-30.0, 10.0, 120.0), 70.0);
        assert_eq!(spec_y(-90.0, 10.0, 120.0), 130.0);
    }

    #[test]
    fn the_plot_grid_has_its_ticks_and_labels() {
        let rect = [0.0, 0.0, 300.0, 96.0];
        assert_eq!(tick_count(AXIS_GAIN), 9);
        assert_eq!(tick_px(AXIS_GAIN, 0, rect), 0.0);
        assert_eq!(tick_px(AXIS_GAIN, 4, rect), 48.0);
        assert!(tick_major(AXIS_GAIN, 4) && !tick_major(AXIS_GAIN, 3) && !tick_major(AXIS_SPEC, 0));
        assert_eq!(tick_label(AXIS_GAIN, 0), "+24");
        assert_eq!(tick_label(AXIS_GAIN, 4), "0");
        assert_eq!(tick_label(AXIS_GAIN, 8), "-24");
        assert_eq!(tick_label(AXIS_SPEC, 6), "-60");
        assert_eq!(tick_px(AXIS_SPEC, 6, rect), 96.0);
        assert_eq!(tick_label(AXIS_FREQ_LABEL, 0), "20");
        assert_eq!(tick_label(AXIS_FREQ_LABEL, 5), "1k");
        assert_eq!(tick_label(AXIS_FREQ_LABEL, 9), "20k");
        assert_eq!(tick_count(AXIS_FREQ_GRID), 13);
        assert!(tick_px(AXIS_FREQ_GRID, 13, rect).is_nan());
        assert_eq!(tick_count(9), 0);
    }

    #[test]
    fn matrix_cells_read_and_fill_from_the_param_law() {
        assert_eq!(matrix_rows(), 8);
        assert!(matrix_row_menu(0) && !matrix_row_menu(1));
        assert_eq!(matrix_row_label(2), "Q");
        assert_eq!(matrix_row_field(3), 3);
        assert_eq!(matrix_row_field(99), u32::MAX);
        assert_eq!(matrix_cell_text(1, 1500.0), "1.50 kHz");
        assert_eq!(matrix_cell_text(2, 0.707), "0.71");
        assert_eq!(matrix_cell_text(3, 3.0), "+3.0 dB");
        assert_eq!(matrix_cell_text(7, -60.0), "Silence");
        assert_eq!(matrix_cell_text(0, 2.0), "");
        let gain = band_param(0, 3);
        assert_eq!(matrix_cell_fill(gain, 0.0), [50.0, 0.0]);
        assert_eq!(matrix_cell_fill(gain, 12.0), [50.0, 25.0]);
        assert_eq!(matrix_cell_fill(gain, -24.0), [0.0, 50.0]);
        let thresh = band_param(2, 9);
        assert_eq!(matrix_cell_fill(thresh, -30.0), [0.0, 50.0]);
        assert_eq!(matrix_cell_fill(1, 0.0), [0.0, 0.0]);
    }

    #[test]
    fn meters_fill_and_read() {
        assert_eq!(meter_pct(0.0), 100.0);
        assert_eq!(meter_pct(-30.0), 50.0);
        assert_eq!(meter_pct(-96.0), 0.0);
        assert_eq!(meter_pct(6.0), 100.0);
        assert_eq!(gr_pct(-6.0), 25.0);
        assert_eq!(gr_pct(-48.0), 100.0);
        assert_eq!(meter_text(-60.0, -70.0), "-inf");
        assert_eq!(meter_text(-12.34, -60.0), "-12.3");
        assert_eq!(gr_text(0.0), "0.0");
        assert_eq!(gr_text(-3.25), "-3.2");
        assert_eq!(det_text(-80.0), "-inf");
        assert_eq!(det_text(-20.0), "-20.0 dB");
        assert_eq!(pitch_text(110.0), "110.0 Hz (A2)");
        assert_eq!(pitch_text(10.0), "-- Hz");
        assert_eq!(pitch_text(f32::NAN), "-- Hz");
    }

    #[test]
    fn the_channel_menu_names_its_entries_by_mode() {
        assert_eq!(channel_labels(0.0), "L+R (Both)\nLeft\nRight");
        assert_eq!(channel_labels(1.0), "M+S (Both)\nMid\nSide");
        assert_eq!(channel_index(1.0), 1);
        assert_eq!(channel_index(2.6), 2);
        assert_eq!(channel_index(-1.0), 0);
        assert_eq!(channel_index(f32::NAN), 0);
    }

    #[test]
    fn the_q_wheel_steps_by_a_factor_within_range() {
        let id = band_param(1, FIELD_Q);
        assert!(close(q_wheel(id, 1.0, -1.0), 1.12));
        assert!(close(q_wheel(id, 1.12, 1.0), 1.0));
        assert_eq!(q_wheel(id, 15.9, -1.0), 16.0);
        assert_eq!(q_wheel(id, 0.105, 1.0), 0.1);
    }

    #[test]
    fn the_engine_runs_the_q_wheel_on_its_own_value() {
        let mut e = BassSynthEngine::new(48_000.0);
        let on = band_param(2, FIELD_ON);
        let q = band_param(2, FIELD_Q);
        e.set_param(on, 0.0);
        e.set_param(q, 1.0);
        assert!(!eq_q_wheel_input(&mut e, 2, -1.0, f64::NAN), "a band switched off");
        e.set_param(on, 1.0);
        assert!(eq_q_wheel_input(&mut e, 2, -1.0, f64::NAN));
        let mut tel = vec![0.0; bass_synth_dsp::TELEMETRY_LEN];
        e.flush_inputs(&mut tel);
        assert!(close(e.get_param(q), 1.12));
        assert!(!eq_q_wheel_input(&mut e, BANDS, -1.0, f64::NAN));
    }

    #[test]
    fn menus_show_the_entry_of_the_value() {
        assert_eq!(pick_index(band_param(0, 1), 3.0), 3);
        assert_eq!(pick_index(band_param(0, 5), 1.0), 0);
        assert_eq!(pick_index(band_param(0, 5), 4.6), 4);
        assert_eq!(pick_index(421, 9.0), 6);
        assert_eq!(pick_index(99_999, 33.4), 33);
        assert_eq!(pick_index(band_param(0, 1), f32::NAN), 0);
        assert_eq!(edge_slope_index(12.0), 1);
        assert_eq!(edge_slope_index(60.0), 5, "a tie keeps the gentler slope");
        assert_eq!(edge_slope_index(200.0), 8);
        assert!(harm_bit(5.0, 2) && !harm_bit(5.0, 1) && !harm_bit(127.0, 6));
        assert_eq!(harm_flip(5.0, 1), 7.0);
        assert_eq!(harm_flip(127.0, 0), 62.0);
    }

    #[test]
    fn sliders_take_their_range_from_the_param_and_read_their_way() {
        let freq = band_param(0, 2);
        assert_eq!([0, 1, 2].map(|k| slider_attr(freq, k)), [0.0, 1.0, LOG_STEP]);
        let gain = band_param(1, 3);
        assert_eq!([0, 1, 2].map(|k| slider_attr(gain, k)), [-24.0, 24.0, 0.1]);
        assert_eq!([0, 1].map(|k| slider_attr(band_param(0, 24), k)), [0.0, 1.0]);
        assert_eq!([0, 1, 2].map(|k| slider_attr(724, k)), [0.05, 25.0, 0.05]);
        assert!(slider_attr(band_param(0, 1), 0).is_nan());
        assert!((slider_value(freq, slider_pos(freq, 1000.0)) / 1000.0 - 1.0).abs() < 1e-4);
        assert_eq!(slider_pos(gain, 30.0), 24.0);
        assert_eq!(slider_value(gain, -3.0), -3.0);
        assert_eq!(slider_text(freq, 1500.0), "1.50 kHz");
        assert_eq!(slider_text(band_param(0, 4), 0.707), "0.71");
        assert_eq!(slider_text(band_param(0, 14), 0.0), "Peak");
        assert_eq!(slider_text(band_param(0, 14), 12.0), "12 ms");
        assert_eq!(slider_text(band_param(0, 16), 2.5), "2.5 ms");
        assert_eq!(slider_text(band_param(0, 25), -0.5), "-50%");
        assert_eq!(slider_text(band_param(0, 27), 7.0), "7.0 st");
        assert_eq!(slider_text(band_param(0, 28), 3.2), "3");
        assert_eq!(slider_text(726, 4.4), "+4 st");
        assert_eq!(slider_text(726, -3.0), "-3 st");
        assert_eq!(slider_text(724, 2.0), "2.00 Hz");
        assert_eq!(slider_text(407, 5.0), "5.0%");
        assert_eq!(slider_text(408, 0.25), "25.0%");
        assert_eq!(slider_text(401, 0.5), "50%");
        assert_eq!(slider_text(1, 0.5), "");
        assert_eq!(bar_value(407, 50.0, 100.0), 10.0);
        assert_eq!(bar_value(407, 150.0, 100.0), 20.0);
        assert_eq!(bar_value(408, -5.0, 0.0), 0.0);
    }

    #[test]
    fn plot_gestures_grab_within_reach() {
        assert!(hit_handle(10.0, 0.0, 0.0, 0.0, false) && !hit_handle(15.0, 0.0, 0.0, 0.0, false));
        assert!(hit_handle(15.0, 0.0, 0.0, 0.0, true));
        assert_eq!(hit_node(3.0, 4.0, 0.0, 0.0, false), 5.0);
        assert_eq!(hit_node(24.0, 0.0, 0.0, 0.0, false), -1.0);
        assert_eq!(hit_node(24.0, 0.0, 0.0, 0.0, true), 24.0);
        assert!(hit_edge(110.0, 200.0, 100.0, true, 10.0));
        assert!(!hit_edge(110.0, 200.0, 100.0, false, 10.0));
        assert!(hit_edge(110.0, 30.0, 100.0, false, 10.0));
        assert!(!hit_edge(120.0, 30.0, 100.0, true, 10.0));
        assert!(whisker(0.2, false) && !whisker(0.2, true) && whisker(-0.3, true));
        assert!(live_dot(-0.1) && !live_dot(0.05));
        assert!(tether(110.0, 100.0) && !tether(101.0, 100.0) && !tether(10.0, 100.0));
        assert_eq!(
            q_handle_x(100.0, 4.0, 0),
            100.0 - bass_synth_dsp::ui_law::eq_q_handle_dist(4.0)
        );
        let d = bass_synth_dsp::ui_law::eq_q_handle_dist(4.0);
        assert!(close(q_handle_drag(100.0, 100.0 - d, 0), 4.0) && close(q_handle_drag(100.0, 100.0 + d, 1), 4.0));
        assert_eq!(
            q_handle_x(100.0, 4.0, 1),
            100.0 + bass_synth_dsp::ui_law::eq_q_handle_dist(4.0)
        );
    }

    #[test]
    fn drags_and_listening_stay_inside_their_ranges() {
        assert_eq!(edge_drag_freq(413, 300.0, 0.0, 300.0), 2000.0);
        assert_eq!(edge_drag_freq(416, 0.0, 0.0, 300.0), 200.0);
        assert!(close(edge_drag_freq(413, plot_x(500.0, 0.0, 300.0), 0.0, 300.0), 500.0));
        assert_eq!(whisker_dyn(60.0, 10.0, 100.0, 3.0), -3.0);
        assert_eq!(whisker_dyn(10.0, 10.0, 100.0, -12.0), 24.0);
        assert_eq!(whisker_dyn(110.0, 10.0, 100.0, 12.0), -24.0);
        assert_eq!(listen_value(419, 5.0), 20.0);
        assert_eq!(listen_value(420, 0.2), 0.5);
        assert_eq!(listen_value(420, 20.0), 16.0);
        assert_eq!(listen_value(420, 2.0), 2.0);
    }

    #[test]
    fn plot_drawing_places_curves_labels_tags_and_areas() {
        assert_eq!(bins(), 128);
        assert_eq!(bin_x(0, 5.0, 254.0), 5.0);
        assert_eq!(bin_x(127, 5.0, 254.0), 259.0);
        let rect = [38.0, 14.0, 300.0, 96.0];
        assert_eq!(tick_label_at(AXIS_GAIN, 0, rect), [34.0, 14.0]);
        assert_eq!(tick_label_at(AXIS_SPEC, 6, rect), [342.0, 110.0]);
        assert_eq!(tick_label_at(AXIS_FREQ_LABEL, 0, rect), [38.0, 115.0]);
        assert_eq!(edge_tag(38.0, rect), [40.0, 17.0, 26.0, 15.0, 53.0, 24.5]);
        assert_eq!(edge_tag(200.0, rect)[0], 187.0);
        assert_eq!(edge_tag(338.0, rect)[0], 310.0);
        let keys = area_box(AREA_KEYS, 1.0, false, true, 20.0, 20.0, 0, rect);
        assert_eq!(keys[..5], [38.0, 92.0, 1.0, 18.0 * 0.65, 18.0]);
        assert_eq!(keys[7], 0.0);
        assert_eq!(area_box(AREA_KEYS, 0.0, true, false, 20.0, 20_000.0, 0, rect)[7], 1.0);
        let ranges = area_box(AREA_RANGES, 0.0, true, false, 20.0, 20.0, 3, rect);
        assert_eq!(ranges[..7], [38.0, 14.0, 0.0, 96.0, 96.0, 42.0, 30.0]);
        let regions = area_box(3, 0.0, true, false, 20.0, 20.0, 1, rect);
        assert_eq!([regions[2], regions[6], regions[7]], [2.0, 42.0, 0.0]);
    }

    #[test]
    fn the_sonogram_maps_rows_to_bins_and_levels_to_colour() {
        assert_eq!(sono_bin(0, 128), 127);
        assert_eq!(sono_bin(127, 128), 0);
        assert_eq!(sono_color(-90.0), "rgba(20,42,60,0.00)");
        assert_eq!(sono_color(-6.0), "rgba(250,159,70,0.82)");
        assert!(sono_color(-40.0).starts_with("rgba(75,152,"));
    }

    #[test]
    fn canvas_and_phone_layout_sizes() {
        assert_eq!(canvas_px(150.7, 2.0, 0), 400.0);
        assert_eq!(canvas_px(300.7, 1.5, 0), 450.0);
        assert_eq!(canvas_px(100.0, 1.0, 1), 180.0);
        assert_eq!(chrome_top(0.0, "12.5px", 0.0, 40.0, 800.0), 52.5);
        assert_eq!(chrome_top(60.0, "auto", 0.0, 40.0, 800.0), 60.0);
        assert_eq!(chrome_top(0.0, "0px", 500.0, 40.0, 800.0), 0.0);
        assert_eq!(chrome_bottom(800.0, 700.0, 50.0, 800.0), 700.0);
        assert_eq!(chrome_bottom(800.0, 100.0, 50.0, 800.0), 800.0);
        assert_eq!(pane_h(100.0, 250.0), 200.0);
        assert_eq!(px_text(52.5), "53px");
        assert_eq!(chip_scroll(300.0, 40.0, 200.0, 0.0), 220.0);
        assert_eq!(chip_scroll(300.0, 40.0, 200.0, 220.5), -1.0);
        assert_eq!(chip_scroll(0.0, 40.0, 200.0, 10.0), 0.0);
    }
}

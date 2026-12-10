//! The dynamic EQ editor's view laws: plot geometry and grid, the band matrix rows and cells, the meters and their
//! readouts, the band channel menu, and the Q wheel the engine runs on its own value.

use crate::labels::note_name;
use crate::math::{freq_to_norm, norm_to_freq};
use crate::midi_map::MidiAction;
use crate::param_meta::{meta, to_norm};
use crate::ui_law::{eq_readout, EqReadout};
use crate::BassSynthEngine;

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
        Some(CellText::Q) => s = crate::knob::fixed2(v as f64),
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

impl BassSynthEngine {
    /// A wheel notch (`dy` as deltaY) over EQ band `band` at page time `event_ms`: steps its Q from the stored
    /// value. Nothing for a band switched off. True when it queued a value.
    pub fn eq_q_wheel_input(&mut self, band: u32, dy: f32, event_ms: f64) -> bool {
        if band >= BANDS || !band_on(self.get_param(band_param(band, FIELD_ON))) {
            return false;
        }
        let id = band_param(band, FIELD_Q);
        let value = q_wheel(id, self.get_param(id), dy);
        self.input_at(event_ms, MidiAction::Param { id, value });
        true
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
        assert!(!e.eq_q_wheel_input(2, -1.0, f64::NAN), "a band switched off");
        e.set_param(on, 1.0);
        assert!(e.eq_q_wheel_input(2, -1.0, f64::NAN));
        let mut tel = vec![0.0; crate::TELEMETRY_LEN];
        e.flush_inputs(&mut tel);
        assert!(close(e.get_param(q), 1.12));
        assert!(!e.eq_q_wheel_input(BANDS, -1.0, f64::NAN));
    }
}

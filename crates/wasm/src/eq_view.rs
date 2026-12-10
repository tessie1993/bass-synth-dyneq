//! The dynamic EQ editor's view laws (`bass_synth_dsp::eq_view`) and its Q wheel input. Text goes through the
//! rules text buffer (`WebAudioHost.ruleText`).

use crate::rules::put_text;
use crate::WasmHost;
use bass_synth_dsp::eq_view as v;

#[no_mangle]
pub extern "C" fn eq_plot_rect(css_w: f32, css_h: f32, k: u32) -> f32 {
    v::plot_rect(css_w, css_h).get(k as usize).copied().unwrap_or(0.0)
}

#[no_mangle]
pub extern "C" fn eq_plot_x(hz: f32, x0: f32, w: f32) -> f32 {
    v::plot_x(hz, x0, w)
}

#[no_mangle]
pub extern "C" fn eq_plot_freq(px: f32, x0: f32, w: f32) -> f32 {
    v::plot_freq(px, x0, w)
}

#[no_mangle]
pub extern "C" fn eq_plot_y(db: f32, y0: f32, h: f32) -> f32 {
    v::plot_y(db, y0, h)
}

#[no_mangle]
pub extern "C" fn eq_plot_db(py: f32, y0: f32, h: f32) -> f32 {
    v::plot_db(py, y0, h)
}

#[no_mangle]
pub extern "C" fn eq_spec_y(db: f32, y0: f32, h: f32) -> f32 {
    v::spec_y(db, y0, h)
}

#[no_mangle]
pub extern "C" fn eq_tick_count(axis: u32) -> u32 {
    v::tick_count(axis) as u32
}

#[no_mangle]
pub extern "C" fn eq_tick_px(axis: u32, i: u32, x: f32, y: f32, w: f32, h: f32) -> f32 {
    v::tick_px(axis, i as usize, [x, y, w, h])
}

#[no_mangle]
pub extern "C" fn eq_tick_major(axis: u32, i: u32) -> u32 {
    v::tick_major(axis, i as usize) as u32
}

#[no_mangle]
pub extern "C" fn eq_tick_label(axis: u32, i: u32) -> usize {
    put_text(v::tick_label(axis, i as usize))
}

#[no_mangle]
pub extern "C" fn eq_matrix_rows() -> u32 {
    v::matrix_rows() as u32
}

#[no_mangle]
pub extern "C" fn eq_matrix_row_label(r: u32) -> usize {
    put_text(v::matrix_row_label(r as usize).into())
}

#[no_mangle]
pub extern "C" fn eq_matrix_row_field(r: u32) -> u32 {
    v::matrix_row_field(r as usize)
}

#[no_mangle]
pub extern "C" fn eq_matrix_row_menu(r: u32) -> u32 {
    v::matrix_row_menu(r as usize) as u32
}

#[no_mangle]
pub extern "C" fn eq_matrix_cell_text(r: u32, value: f32) -> usize {
    put_text(v::matrix_cell_text(r as usize, value))
}

/// Fill of a bar cell on param `id` at `value`: `edge` 0 its left, 1 its width, in %.
#[no_mangle]
pub extern "C" fn eq_matrix_cell_fill(id: u32, value: f32, edge: u32) -> f32 {
    v::matrix_cell_fill(id, value)
        .get(edge as usize)
        .copied()
        .unwrap_or(0.0)
}

#[no_mangle]
pub extern "C" fn eq_band_on(value: f32) -> u32 {
    v::band_on(value) as u32
}

#[no_mangle]
pub extern "C" fn eq_meter_pct(db: f32) -> f32 {
    v::meter_pct(db)
}

#[no_mangle]
pub extern "C" fn eq_gr_pct(gr_db: f32) -> f32 {
    v::gr_pct(gr_db)
}

#[no_mangle]
pub extern "C" fn eq_meter_text(l_db: f32, r_db: f32) -> usize {
    put_text(v::meter_text(l_db, r_db))
}

#[no_mangle]
pub extern "C" fn eq_gr_text(gr_db: f32) -> usize {
    put_text(v::gr_text(gr_db))
}

#[no_mangle]
pub extern "C" fn eq_det_text(db: f32) -> usize {
    put_text(v::det_text(db))
}

#[no_mangle]
pub extern "C" fn eq_pitch_text(hz: f32) -> usize {
    put_text(v::pitch_text(hz))
}

/// The band channel menu's entries, one per line, for M/S mode value `ms`.
#[no_mangle]
pub extern "C" fn eq_channel_labels(ms: f32) -> usize {
    put_text(v::channel_labels(ms))
}

#[no_mangle]
pub extern "C" fn eq_channel_index(ch: f32) -> u32 {
    v::channel_index(ch)
}

/// A wheel notch over EQ band `band` at page time `event_ms` (`BassSynthEngine::eq_q_wheel_input`).
#[no_mangle]
pub unsafe extern "C" fn engine_eq_q_wheel(ptr: *mut WasmHost, band: u32, dy: f32, event_ms: f64) -> u32 {
    (*ptr).engine.eq_q_wheel_input(band, dy, event_ms) as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{engine_create, engine_destroy, engine_get_param, engine_inputs_flush, engine_set_param};
    use bass_synth_dsp::eq_view::{band_param, FIELD_ON, FIELD_Q};

    fn text(n: usize) -> String {
        unsafe { String::from_utf8_lossy(core::slice::from_raw_parts(crate::rules::rules_text_ptr(), n)).into_owned() }
    }

    #[test]
    fn the_bridge_passes_the_view_laws_through() {
        assert_eq!(eq_plot_rect(400.0, 200.0, 2), 326.0);
        assert_eq!(eq_plot_rect(400.0, 200.0, 9), 0.0);
        assert_eq!(eq_plot_y(0.0, 0.0, 100.0), 50.0);
        assert_eq!(text(eq_tick_label(3, 9)), "20k");
        assert_eq!(text(eq_matrix_row_label(0)), "Filter");
        assert_eq!(eq_matrix_cell_fill(band_param(0, 3), 12.0, 1), 25.0);
        assert_eq!(text(eq_meter_text(-70.0, -61.0)), "-inf");
        assert_eq!(text(eq_channel_labels(1.0)), "M+S (Both)\nMid\nSide");
        assert_eq!(eq_band_on(0.5), 1);
    }

    #[test]
    fn the_q_wheel_runs_in_the_engine() {
        unsafe {
            let e = engine_create(48_000.0);
            engine_set_param(e, band_param(0, FIELD_ON), 1.0);
            engine_set_param(e, band_param(0, FIELD_Q), 2.0);
            assert_eq!(engine_eq_q_wheel(e, 0, 1.0, f64::NAN), 1);
            engine_inputs_flush(e);
            assert!((engine_get_param(e, band_param(0, FIELD_Q)) - 2.0 / 1.12).abs() < 1e-4);
            engine_destroy(e);
        }
    }
}

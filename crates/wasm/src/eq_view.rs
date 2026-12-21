//! The dynamic EQ editor's view laws (`bass_synth_ui::eq_view`) and its Q wheel input. Text goes through the
//! rules text buffer (`WebAudioHost.ruleText`).

use crate::rules::put_text;
use crate::WasmHost;
use bass_synth_ui::eq_view as v;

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

#[no_mangle]
pub extern "C" fn eq_pick_index(id: u32, v: f32) -> u32 {
    v::pick_index(id, v)
}

#[no_mangle]
pub extern "C" fn eq_edge_slope_index(db: f32) -> u32 {
    v::edge_slope_index(db)
}

#[no_mangle]
pub extern "C" fn eq_harm_bit(mask: f32, bit: u32) -> u32 {
    v::harm_bit(mask, bit) as u32
}

#[no_mangle]
pub extern "C" fn eq_harm_flip(mask: f32, bit: u32) -> f32 {
    v::harm_flip(mask, bit)
}

#[no_mangle]
pub extern "C" fn eq_slider_attr(id: u32, k: u32) -> f32 {
    v::slider_attr(id, k)
}

#[no_mangle]
pub extern "C" fn eq_slider_pos(id: u32, value: f32) -> f32 {
    v::slider_pos(id, value)
}

#[no_mangle]
pub extern "C" fn eq_slider_value(id: u32, pos: f32) -> f32 {
    v::slider_value(id, pos)
}

#[no_mangle]
pub extern "C" fn eq_slider_text(id: u32, value: f32) -> usize {
    put_text(v::slider_text(id, value))
}

#[no_mangle]
pub extern "C" fn eq_bar_value(id: u32, x: f32, w: f32) -> f32 {
    v::bar_value(id, x, w)
}

#[no_mangle]
pub extern "C" fn eq_hit_handle(px: f32, py: f32, x: f32, y: f32, touch: u32) -> u32 {
    v::hit_handle(px, py, x, y, touch != 0) as u32
}

#[no_mangle]
pub extern "C" fn eq_hit_node(px: f32, py: f32, x: f32, y: f32, touch: u32) -> f32 {
    v::hit_node(px, py, x, y, touch != 0)
}

#[no_mangle]
pub extern "C" fn eq_hit_edge(px: f32, py: f32, x: f32, on: u32, y0: f32) -> u32 {
    v::hit_edge(px, py, x, on != 0, y0) as u32
}

#[no_mangle]
pub extern "C" fn eq_whisker(dyn_db: f32, grab: u32) -> u32 {
    v::whisker(dyn_db, grab != 0) as u32
}

#[no_mangle]
pub extern "C" fn eq_live_dot(dyn_db: f32) -> u32 {
    v::live_dot(dyn_db) as u32
}

#[no_mangle]
pub extern "C" fn eq_tether(eff_hz: f32, hz: f32) -> u32 {
    v::tether(eff_hz, hz) as u32
}

#[no_mangle]
pub extern "C" fn eq_q_handle_x(cx: f32, q: f32, side: u32) -> f32 {
    v::q_handle_x(cx, q, side)
}

#[no_mangle]
pub extern "C" fn eq_q_handle_drag(cx: f32, px: f32, side: u32) -> f32 {
    v::q_handle_drag(cx, px, side)
}

#[no_mangle]
pub extern "C" fn eq_edge_drag_freq(id: u32, px: f32, x0: f32, w: f32) -> f32 {
    v::edge_drag_freq(id, px, x0, w)
}

#[no_mangle]
pub extern "C" fn eq_whisker_dyn(py: f32, y0: f32, h: f32, gain_db: f32) -> f32 {
    v::whisker_dyn(py, y0, h, gain_db)
}

#[no_mangle]
pub extern "C" fn eq_listen_value(id: u32, value: f32) -> f32 {
    v::listen_value(id, value)
}

#[no_mangle]
pub extern "C" fn eq_bins() -> u32 {
    v::bins() as u32
}

#[no_mangle]
pub extern "C" fn eq_bin_x(i: u32, x0: f32, w: f32) -> f32 {
    v::bin_x(i, x0, w)
}

/// Label position of tick `i` of `axis` on the plot (x, y, w, h): `k` 0 x, 1 y.
#[no_mangle]
pub extern "C" fn eq_tick_label_at(axis: u32, i: u32, x: f32, y: f32, w: f32, h: f32, k: u32) -> f32 {
    v::tick_label_at(axis, i as usize, [x, y, w, h])
        .get(k as usize)
        .copied()
        .unwrap_or(f32::NAN)
}

/// Edge filter tag at line `lx` on the plot (x, y, w, h): `k` indexes `eq_view::edge_tag`.
#[no_mangle]
pub extern "C" fn eq_edge_tag(lx: f32, x: f32, y: f32, w: f32, h: f32, k: u32) -> f32 {
    v::edge_tag(lx, [x, y, w, h])
        .get(k as usize)
        .copied()
        .unwrap_or(f32::NAN)
}

/// Area guide region box (`eq_view::area_box`), item `k`; `flags` bit 0 top, bit 1 a black key.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub extern "C" fn eq_area_box(
    kind: u32,
    size: f32,
    flags: u32,
    lo_hz: f32,
    hi_hz: f32,
    idx: u32,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    k: u32,
) -> f32 {
    v::area_box(
        kind,
        size,
        flags & 1 != 0,
        flags & 2 != 0,
        lo_hz,
        hi_hz,
        idx,
        [x, y, w, h],
    )
    .get(k as usize)
    .copied()
    .unwrap_or(f32::NAN)
}

#[no_mangle]
pub extern "C" fn eq_sono_bin(py: u32, h: u32) -> u32 {
    v::sono_bin(py, h)
}

#[no_mangle]
pub extern "C" fn eq_sono_color(db: f32) -> usize {
    put_text(v::sono_color(db))
}

#[no_mangle]
pub extern "C" fn eq_canvas_px(css: f32, dpr: f32, axis: u32) -> f32 {
    v::canvas_px(css, dpr, axis)
}

/// `eq_view::chrome_top` with the bar's CSS top as the `len` bytes in the UI text buffer.
#[no_mangle]
pub extern "C" fn eq_chrome_top(acc: f32, len: usize, r_top: f32, r_h: f32, vh: f32) -> f32 {
    v::chrome_top(acc, &crate::ui_law::typed_text(len), r_top, r_h, vh)
}

#[no_mangle]
pub extern "C" fn eq_chrome_bottom(acc: f32, r_top: f32, r_h: f32, vh: f32) -> f32 {
    v::chrome_bottom(acc, r_top, r_h, vh)
}

#[no_mangle]
pub extern "C" fn eq_pane_h(top: f32, bottom: f32) -> f32 {
    v::pane_h(top, bottom)
}

#[no_mangle]
pub extern "C" fn eq_px_text(value: f32) -> usize {
    put_text(v::px_text(value))
}

#[no_mangle]
pub extern "C" fn eq_chip_scroll(left: f32, w: f32, view_w: f32, scroll: f32) -> f32 {
    v::chip_scroll(left, w, view_w, scroll)
}

/// A wheel notch over EQ band `band` at page time `event_ms` (`BassSynthEngine::eq_q_wheel_input`).
#[no_mangle]
pub unsafe extern "C" fn engine_eq_q_wheel(ptr: *mut WasmHost, band: u32, dy: f32, event_ms: f64) -> u32 {
    v::eq_q_wheel_input(&mut (*ptr).engine, band, dy, event_ms) as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{engine_create, engine_destroy, engine_get_param, engine_inputs_flush, engine_set_param};
    use bass_synth_ui::eq_view::{band_param, FIELD_ON, FIELD_Q};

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
    fn the_bridge_passes_the_editor_laws_through() {
        assert_eq!(eq_pick_index(band_param(0, 5), 3.0), 2);
        assert_eq!(eq_edge_slope_index(24.0), 3);
        assert_eq!((eq_harm_bit(2.0, 1), eq_harm_flip(2.0, 1)), (1, 0.0));
        assert_eq!(eq_slider_attr(band_param(0, 3), 2), 0.1);
        assert_eq!(
            eq_slider_value(band_param(0, 3), eq_slider_pos(band_param(0, 3), 6.0)),
            6.0
        );
        assert_eq!(text(eq_slider_text(band_param(0, 4), 2.0)), "2.00");
        assert_eq!(eq_bar_value(407, 25.0, 100.0), 5.0);
        assert_eq!(
            (
                eq_hit_handle(0.0, 0.0, 15.0, 0.0, 1),
                eq_hit_node(0.0, 0.0, 30.0, 0.0, 0)
            ),
            (1, -1.0)
        );
        assert_eq!(eq_hit_edge(0.0, 500.0, 10.0, 1, 0.0), 1);
        assert_eq!((eq_whisker(0.2, 1), eq_live_dot(0.1), eq_tether(30.0, 20.0)), (0, 1, 1));
        assert!(eq_q_handle_x(100.0, 1.0, 1) > 100.0);
        assert_eq!(eq_q_handle_drag(100.0, 100.0, 1), 16.0);
        assert_eq!(eq_edge_drag_freq(413, 0.0, 0.0, 100.0), 20.0);
        assert_eq!(eq_whisker_dyn(0.0, 0.0, 100.0, 20.0), 4.0);
        assert_eq!(eq_listen_value(420, 99.0), 16.0);
        assert_eq!((eq_bins(), eq_bin_x(127, 0.0, 10.0)), (128, 10.0));
        assert_eq!(eq_tick_label_at(0, 4, 10.0, 0.0, 100.0, 96.0, 0), 6.0);
        assert!(eq_tick_label_at(0, 4, 10.0, 0.0, 100.0, 96.0, 2).is_nan());
        assert_eq!(eq_edge_tag(0.0, 10.0, 0.0, 100.0, 96.0, 0), 12.0);
        assert_eq!(eq_area_box(2, 0.0, 1, 20.0, 20.0, 0, 10.0, 0.0, 100.0, 96.0, 1), 0.0);
        assert_eq!(eq_sono_bin(0, 64), 127);
        assert_eq!(text(eq_sono_color(-100.0)), "rgba(20,42,60,0.00)");
        assert_eq!(eq_canvas_px(100.0, 2.0, 0), 400.0);
        let n = crate::ui_law::put("8px");
        assert_eq!(eq_chrome_top(0.0, n, 0.0, 10.0, 600.0), 18.0);
        assert_eq!(eq_chrome_bottom(600.0, 550.0, 50.0, 600.0), 550.0);
        assert_eq!(eq_pane_h(0.0, 100.0), 200.0);
        assert_eq!(text(eq_px_text(9.4)), "9px");
        assert_eq!(eq_chip_scroll(0.0, 10.0, 10.0, 0.0), -1.0);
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

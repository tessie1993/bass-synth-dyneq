//! LFO editor exports: graph edits, drawing views and LFO utilities.
//! Buffers travel through the ext PCM buffer like the other blob exports.

use crate::ids::param_id_osc;
use crate::{WasmHost, EXT_PCM_MAX};
use bass_synth_dsp::factory_lfo::factory_lfo_shapes;
use bass_synth_dsp::lfo_edit::{self, LfoEditOp, LfoQuickShape, LfoShapeClipboard, EDIT_REJECTED};
use bass_synth_dsp::modulation::{LfoGraph, LFO_MAX_POINTS, LFO_TIME_DIVS, NUM_LFOS, SYNC_BEATS};
use bass_synth_dsp::wavetable::{WT_FRAMES, WT_SIZE};
use bass_synth_dsp::BassSynthEngine;
use std::cell::RefCell;

thread_local! {
    static CLIPBOARD: RefCell<LfoShapeClipboard> = RefCell::new(LfoShapeClipboard::default());
    static GRID_LINK: RefCell<[bool; NUM_LFOS]> = const { RefCell::new([false; NUM_LFOS]) };
}

fn ext(host: &WasmHost, len: usize) -> &[f32] {
    &host.ext_pcm[..len.min(EXT_PCM_MAX)]
}

/// Runs editor operation `op` (see `LfoEditOp`) on LFO `lfo` with arguments a..e.
/// Returns -1 when rejected (e.g. the 64-point limit), 0 when nothing changed, > 0 when the LFO changed.
#[no_mangle]
pub unsafe extern "C" fn engine_lfo_edit(
    ptr: *mut WasmHost,
    lfo: u32,
    op: u32,
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    e: f32,
) -> i32 {
    let host = &mut *ptr;
    match LfoEditOp::from_u32(op) {
        Some(LfoEditOp::Grid) if (lfo as usize) < NUM_LFOS => {
            let linked = GRID_LINK.with(|g| g.borrow()[lfo as usize]);
            host.engine.lfo_set_grid_linked(lfo as usize, a, b, linked)
        }
        Some(op) if (lfo as usize) < NUM_LFOS => host.engine.lfo_edit(lfo as usize, op, [a, b, c, d, e]),
        _ => EDIT_REJECTED,
    }
}

/// Writes the editor view of LFO `lfo` for a plot `width` pixels wide to the ext PCM buffer; returns its length.
/// Layout: `lfo_edit::VIEW_HEADER` header floats, then `VIEW_POINT_STRIDE` floats per point, (x, y) curve handle
/// per segment (NaN when none), the drawing line as (x, y) pairs, then the output curve after the extras.
#[no_mangle]
pub unsafe extern "C" fn engine_lfo_view(ptr: *mut WasmHost, lfo: u32, width: f32) -> usize {
    let host = &mut *ptr;
    host.engine.lfo_view(
        lfo as usize,
        width.clamp(16.0, 4096.0),
        &mut host.ext_pcm[..EXT_PCM_MAX],
    )
}

/// Writes every LFO's live dot and tail (`BassSynthEngine::lfo_traces`) to the ext PCM buffer; returns its length.
#[no_mangle]
pub unsafe extern "C" fn engine_lfo_traces(ptr: *mut WasmHost) -> usize {
    let host = &mut *ptr;
    host.engine.lfo_traces(&mut host.ext_pcm[..EXT_PCM_MAX])
}

/// Loads a point blob [_, grid x, grid y, n, x, y, curve, ...] of `len` floats into LFO `lfo` as a shape:
/// normalised, cut to the point limit, grid kept when the blob's is 0.
#[no_mangle]
pub unsafe extern "C" fn engine_lfo_load_points(ptr: *mut WasmHost, lfo: u32, len: usize) -> i32 {
    let host = &mut *ptr;
    let src = ext(host, len);
    if src.len() < 4 || (lfo as usize) >= NUM_LFOS {
        return EDIT_REJECTED;
    }
    let n = (src[3].max(0.0) as usize)
        .min((src.len() - 4) / 3)
        .min(4 * LFO_MAX_POINTS);
    let mut pts = [(0.0_f32, 0.0_f32, 0.0_f32); 4 * LFO_MAX_POINTS];
    for (i, p) in pts[..n].iter_mut().enumerate() {
        *p = (src[4 + 3 * i], src[5 + 3 * i], src[6 + 3 * i]);
    }
    let (gx, gy) = (src[1], src[2]);
    host.engine.lfo_load_points(lfo as usize, &pts[..n], gx, gy)
}

/// Samples the graph blob of `len` floats in the ext PCM buffer at `n` even steps into the same buffer.
#[no_mangle]
pub unsafe extern "C" fn engine_lfo_blob_curve(ptr: *mut WasmHost, len: usize, n: usize) -> usize {
    let host = &mut *ptr;
    let Some((g, _)) = LfoGraph::from_blob(ext(host, len)) else {
        return 0;
    };
    let n = n.clamp(2, 4096);
    lfo_edit::sample(&g, &mut host.ext_pcm[..n]);
    n
}

/// 1 when the graph blob of `len` floats in the ext PCM buffer has the same points as LFO `lfo`'s shape.
#[no_mangle]
pub unsafe extern "C" fn engine_lfo_matches(ptr: *mut WasmHost, lfo: u32, len: usize) -> u32 {
    let host = &*ptr;
    let (Some((g, _)), Some(p)) = (
        LfoGraph::from_blob(ext(host, len)),
        host.engine.params.lfo_params.get(lfo as usize),
    ) else {
        return 0;
    };
    lfo_edit::same_points(&g, &p.graph_view()) as u32
}

/// Index of the factory shape LFO `lfo` plays, or -1.
#[no_mangle]
pub unsafe extern "C" fn engine_lfo_factory_match(ptr: *mut WasmHost, lfo: u32) -> i32 {
    let Some(p) = (*ptr).engine.params.lfo_params.get(lfo as usize) else {
        return -1;
    };
    let cur = p.graph_view();
    factory_lfo_shapes()
        .iter()
        .position(|s| lfo_edit::same_points(&s.graph(), &cur))
        .map_or(-1, |i| i as i32)
}

/// Writes the beats per cycle of each LFO sync division to the ext PCM buffer; returns the count.
#[no_mangle]
pub unsafe extern "C" fn engine_lfo_sync_beats(ptr: *mut WasmHost) -> usize {
    let host = &mut *ptr;
    host.ext_pcm[..SYNC_BEATS.len()].copy_from_slice(&SYNC_BEATS);
    SYNC_BEATS.len()
}

/// Writes the sync divisions DELAY and RISE step through with BPM on (`LFO_TIME_DIVS`); returns the count.
#[no_mangle]
pub unsafe extern "C" fn engine_lfo_time_divs(ptr: *mut WasmHost) -> usize {
    let host = &mut *ptr;
    for (o, &d) in host.ext_pcm.iter_mut().zip(&LFO_TIME_DIVS) {
        *o = d as f32;
    }
    LFO_TIME_DIVS.len()
}

/// Writes LFO `lfo`'s synced-rate menu, slow to fast: [count, current index, then (div, trip/dot) per entry].
#[no_mangle]
pub unsafe extern "C" fn engine_lfo_rate_menu(ptr: *mut WasmHost, lfo: u32) -> usize {
    let host = &mut *ptr;
    let Some(p) = host.engine.params.lfo_params.get(lfo as usize) else {
        return 0;
    };
    let mut menu = [(0u8, 0u8); 64];
    let (n, cur) = lfo_edit::rate_menu(p, &mut menu);
    host.ext_pcm[0] = n as f32;
    host.ext_pcm[1] = cur as f32;
    for (i, &(d, t)) in menu[..n].iter().enumerate() {
        host.ext_pcm[2 + 2 * i] = d as f32;
        host.ext_pcm[3 + 2 * i] = t as f32;
    }
    2 + 2 * n
}

/// Copies every setting of LFO `src` to LFO `dst`. Returns 1 on success.
#[no_mangle]
pub unsafe extern "C" fn engine_lfo_copy(ptr: *mut WasmHost, src: u32, dst: u32) -> u32 {
    (*ptr).engine.copy_lfo(src as usize, dst as usize) as u32
}

/// Writes LFO `lfo`'s shape as a 16 x 1024 wavetable to the ext PCM buffer; returns the bank oscillator
/// `osc` plays it from, or -1.
#[no_mangle]
pub unsafe extern "C" fn engine_lfo_to_wavetable(ptr: *mut WasmHost, lfo: u32, osc: u32) -> i32 {
    let host = &mut *ptr;
    let (engine, out) = (&host.engine, &mut host.ext_pcm);
    engine
        .lfo_to_wavetable(lfo as usize, osc as usize, out)
        .map_or(-1, |b| b as i32)
}

/// Makes LFO `lfo`'s shape the content wavetable of oscillator `osc` and selects it there; 1 when it did, or -1.
#[no_mangle]
pub unsafe extern "C" fn engine_lfo_wavetable_apply(ptr: *mut WasmHost, lfo: u32, osc: u32) -> i32 {
    let host = &mut *ptr;
    let osc = osc.min(2);
    let Some(bank) = host
        .engine
        .lfo_to_wavetable(lfo as usize, osc as usize, &mut host.ext_pcm)
    else {
        return -1;
    };
    let table = &host.ext_pcm[..WT_FRAMES * WT_SIZE];
    host.engine.load_user_wavetable_slot(1 + osc as usize, table);
    host.engine.set_param(param_id_osc(osc, 2), bank as f32);
    1
}

/// Writes every parameter id of LFO `lfo` to the ext PCM buffer; returns the count.
#[no_mangle]
pub unsafe extern "C" fn engine_lfo_param_ids(ptr: *mut WasmHost, lfo: u32) -> usize {
    let host = &mut *ptr;
    if lfo as usize >= NUM_LFOS {
        return 0;
    }
    let mut ids = [0u32; 64];
    let n = BassSynthEngine::lfo_param_ids(lfo as usize, &mut ids);
    for (o, &id) in host.ext_pcm.iter_mut().zip(&ids[..n]) {
        *o = id as f32;
    }
    n
}

/// Writes the matrix row count of each LFO, then how many LFO tabs to show; returns NUM_LFOS + 1.
#[no_mangle]
pub unsafe extern "C" fn engine_lfo_assignments(ptr: *mut WasmHost) -> usize {
    let host = &mut *ptr;
    let counts = host.engine.lfo_assignment_counts();
    for (o, &c) in host.ext_pcm.iter_mut().zip(&counts) {
        *o = c as f32;
    }
    host.ext_pcm[NUM_LFOS] = host.engine.lfo_visible_count() as f32;
    NUM_LFOS + 1
}

/// Matrix destination id of the (`skip` + 1)th bus no point of LFO `lfo` uses, or 0 when there is none.
#[no_mangle]
pub unsafe extern "C" fn engine_lfo_next_bus_param(ptr: *mut WasmHost, lfo: u32, skip: u32) -> u32 {
    (*ptr)
        .engine
        .lfo_next_free_bus(lfo as usize, skip as usize)
        .map_or(0, |b| BassSynthEngine::lfo_bus_param(lfo as usize, b))
}

/// Matrix destination id of bus `bus` (1-based) of LFO `lfo`.
#[no_mangle]
pub extern "C" fn engine_lfo_bus_param(lfo: u32, bus: u32) -> u32 {
    BassSynthEngine::lfo_bus_param(lfo as usize, bus.min(255) as u8)
}

/// Bus number (1-based) of matrix destination `id` on LFO `lfo`, or 0 when it is not one of its busses.
#[no_mangle]
pub extern "C" fn engine_lfo_bus_of_param(lfo: u32, id: u32) -> u32 {
    BassSynthEngine::lfo_bus_of_param(lfo as usize, id) as u32
}

/// Writes the relative-drag weight of every point of LFO `lfo` for a drag of point `i` to the ext PCM buffer.
#[no_mangle]
pub unsafe extern "C" fn engine_lfo_drag_weights(ptr: *mut WasmHost, lfo: u32, i: u32) -> usize {
    let host = &mut *ptr;
    host.engine
        .lfo_drag_weights(lfo as usize, i as usize, &mut host.ext_pcm[..EXT_PCM_MAX])
}

/// 1 when LFO `lfo`'s output extras (depth, skew, steps, invert) change its shape.
#[no_mangle]
pub unsafe extern "C" fn engine_lfo_extras_active(ptr: *mut WasmHost, lfo: u32) -> u32 {
    (*ptr)
        .engine
        .params
        .lfo_params
        .get(lfo as usize)
        .is_some_and(lfo_edit::extras_active) as u32
}

#[no_mangle]
pub extern "C" fn engine_lfo_max_points() -> usize {
    LFO_MAX_POINTS
}

/// Host song position in beats, negative before the song start; HOST LFOs anchor their phase to it.
#[no_mangle]
pub unsafe extern "C" fn engine_set_song_position(ptr: *mut WasmHost, beats: f64) {
    (*ptr).engine.set_song_position(beats);
}

/// Applies built-in quick shape `shape` (`LfoQuickShape` 0..=7) to LFO `lfo`.
#[no_mangle]
pub unsafe extern "C" fn engine_lfo_quick_shape(ptr: *mut WasmHost, lfo: u32, shape: u32) -> i32 {
    let Some(s) = LfoQuickShape::from_u32(shape) else {
        return EDIT_REJECTED;
    };
    (*ptr).engine.lfo_apply_quick_shape(lfo as usize, s)
}

/// Copies LFO `lfo`'s current shape into the Rust LFO shape clipboard; returns 1 on success, -1 on error.
#[no_mangle]
pub unsafe extern "C" fn engine_lfo_copy_shape(ptr: *mut WasmHost, lfo: u32) -> i32 {
    let Some(g) = (*ptr).engine.lfo_copy_shape(lfo as usize) else {
        return EDIT_REJECTED;
    };
    CLIPBOARD.with(|c| c.borrow_mut().copy(&g));
    1
}

/// Pastes the Rust LFO shape clipboard into LFO `lfo`; returns >0 when changed, 0 when unchanged, -1 when empty/invalid.
#[no_mangle]
pub unsafe extern "C" fn engine_lfo_paste_shape(ptr: *mut WasmHost, lfo: u32) -> i32 {
    let Some(g) = CLIPBOARD.with(|c| c.borrow().paste()) else {
        return EDIT_REJECTED;
    };
    (*ptr).engine.lfo_paste_shape(lfo as usize, &g)
}

/// Sets the Grid X/Y link toggle for LFO `lfo`; when enabled, snaps Grid Y to Grid X immediately.
/// Returns 1 when linked, 0 when unlinked.
#[no_mangle]
pub unsafe extern "C" fn engine_lfo_set_grid_link(ptr: *mut WasmHost, lfo: u32, linked: u32) -> u32 {
    let idx = lfo as usize;
    if idx >= NUM_LFOS {
        return 0;
    }
    let on = linked != 0;
    GRID_LINK.with(|g| g.borrow_mut()[idx] = on);
    if on {
        let host = &mut *ptr;
        if let Some(p) = host.engine.params.lfo_params.get(idx) {
            let gx = p.graph.grid_x as f32;
            host.engine.lfo_set_grid_linked(idx, gx, gx, true);
        }
    }
    on as u32
}

/// Returns 1 when Grid X/Y link is enabled for LFO `lfo`, 0 otherwise.
#[no_mangle]
pub extern "C" fn engine_lfo_get_grid_link(lfo: u32) -> u32 {
    let idx = lfo as usize;
    if idx >= NUM_LFOS {
        return 0;
    }
    GRID_LINK.with(|g| g.borrow()[idx]) as u32
}

/// Exports LFO `lfo`'s shape as UTF-8 JSON into the host text buffer (`engine_text_ptr`); returns byte length.
#[no_mangle]
pub unsafe extern "C" fn engine_lfo_export_json(ptr: *mut WasmHost, lfo: u32) -> usize {
    let host = &mut *ptr;
    let Some(json) = host.engine.lfo_export_json(lfo as usize) else {
        return 0;
    };
    if json.len() > host.text.len() {
        host.text.resize(json.len(), 0);
    }
    host.text[..json.len()].copy_from_slice(json.as_bytes());
    json.len()
}

/// Imports an LFO shape from `len` UTF-8 JSON bytes in the host text buffer (`engine_text_ptr`) into LFO `lfo`.
#[no_mangle]
pub unsafe extern "C" fn engine_lfo_import_json(ptr: *mut WasmHost, lfo: u32, len: usize) -> i32 {
    let host = &mut *ptr;
    let n = len.min(host.text.len());
    let Ok(json) = core::str::from_utf8(&host.text[..n]).map(str::to_owned) else {
        return EDIT_REJECTED;
    };
    host.engine.lfo_import_json(lfo as usize, &json)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{engine_create, engine_destroy, engine_get_param, engine_text_ptr};

    #[test]
    fn an_lfo_shape_becomes_the_oscillators_wavetable() {
        unsafe {
            let h = engine_create(48_000.0);
            assert_eq!(engine_lfo_wavetable_apply(h, 0, 1), 1);
            assert_eq!(
                engine_get_param(h, param_id_osc(1, 2)),
                engine_lfo_to_wavetable(h, 0, 1) as f32
            );
            assert_eq!(engine_lfo_wavetable_apply(h, 99, 1), -1);
            engine_destroy(h);
        }
    }

    #[test]
    fn quick_shape_clipboard_grid_link_and_json_exports() {
        unsafe {
            let h = engine_create(48_000.0);
            assert!(engine_lfo_quick_shape(h, 0, LfoQuickShape::Square as u32) > 0);
            assert_eq!(engine_lfo_quick_shape(h, 0, 99), EDIT_REJECTED);

            // Copy LFO 0 -> Paste LFO 1
            assert_eq!(engine_lfo_copy_shape(h, 0), 1);
            assert!(engine_lfo_paste_shape(h, 1) > 0);

            // Grid link synchronizes X and Y through engine_lfo_edit(Grid)
            assert_eq!(engine_lfo_set_grid_link(h, 0, 1), 1);
            assert_eq!(engine_lfo_get_grid_link(0), 1);
            assert!(engine_lfo_edit(h, 0, LfoEditOp::Grid as u32, 8.0, 0.0, 0.0, 0.0, 0.0) > 0);
            let g0 = (*h).engine.params.lfo_params[0].graph;
            assert_eq!((g0.grid_x, g0.grid_y), (8, 8));

            // JSON export -> import into LFO 2
            let len = engine_lfo_export_json(h, 0);
            assert!(len > 10);
            let txt = core::str::from_utf8(core::slice::from_raw_parts(engine_text_ptr(h), len)).unwrap();
            assert!(txt.contains("\"points\""));
            assert!(engine_lfo_import_json(h, 2, len) > 0);
            assert!(lfo_edit::same_points(
                &(*h).engine.params.lfo_params[0].graph,
                &(*h).engine.params.lfo_params[2].graph
            ));

            engine_destroy(h);
        }
    }
}

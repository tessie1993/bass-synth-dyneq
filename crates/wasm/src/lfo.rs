//! LFO editor exports: graph edits, drawing views and LFO utilities.
//! Buffers travel through the ext PCM buffer like the other blob exports.

use crate::ids::param_id_osc;
use crate::{WasmHost, EXT_PCM_MAX};
use bass_synth_dsp::factory_lfo::factory_lfo_shapes;
use bass_synth_dsp::lfo_edit::{self, LfoEditOp, EDIT_REJECTED};
use bass_synth_dsp::modulation::{LfoGraph, LFO_MAX_POINTS, LFO_TIME_DIVS, NUM_LFOS, SYNC_BEATS};
use bass_synth_dsp::wavetable::{WT_FRAMES, WT_SIZE};
use bass_synth_dsp::BassSynthEngine;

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{engine_create, engine_destroy, engine_get_param};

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
}

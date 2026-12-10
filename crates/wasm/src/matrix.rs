//! Modulation matrix exports. Results that are more than one number land in the ext PCM buffer
//! (`engine_ext_pcm_ptr`); curve blobs are read from it the same way.

use crate::{WasmHost, EXT_PCM_MAX};
use bass_synth_dsp::matrix::{self, MatrixError};
use bass_synth_dsp::modulation::{self, ModSource};

fn src(v: u32) -> ModSource {
    ModSource::from_u8(v.min(255) as u8)
}

fn code<T>(r: Result<T, MatrixError>, ok: impl FnOnce(T) -> i32) -> i32 {
    r.map_or_else(MatrixError::code, ok)
}

#[no_mangle]
pub extern "C" fn mod_slot_param_id(slot: u32, field: u32) -> u32 {
    if field < 8 {
        matrix::slot_field_id(slot, field)
    } else {
        u32::MAX
    }
}

#[no_mangle]
pub extern "C" fn mod_slot_output_id(slot: u32) -> u32 {
    matrix::slot_field_id(slot, 8)
}

#[no_mangle]
pub extern "C" fn mod_slot_aux_curve_id(slot: u32) -> u32 {
    matrix::slot_field_id(slot, 9)
}

/// Lock Matrix: while on, the matrix keeps its rows through edits, preset and patch loads.
#[no_mangle]
pub unsafe extern "C" fn mod_lock_set(ptr: *mut WasmHost, on: u32) {
    (*ptr).engine.set_mod_locked(on != 0)
}

#[no_mangle]
pub unsafe extern "C" fn mod_lock_get(ptr: *mut WasmHost) -> u32 {
    (*ptr).engine.mod_locked() as u32
}

/// Matrix preferences: 0 limit mod depth on drop, 1 MPE Expr Y acts bi-directional.
#[no_mangle]
pub unsafe extern "C" fn mod_pref_set(ptr: *mut WasmHost, pref: u32, on: u32) {
    let e = &mut (*ptr).engine;
    match pref {
        0 => e.limit_drop_depth = on != 0,
        1 => e.expr_y_bipolar = on != 0,
        _ => {}
    }
}

/// Slot of a matrix parameter id (any of its 10 fields), or -1.
#[no_mangle]
pub extern "C" fn mod_slot_of_param(id: u32) -> i32 {
    match id {
        800..=1055 | 3000..=3255 => modulation::mod_slot_field(id).0 as i32,
        1820..=1851 => (id - 1820) as i32,
        2360..=2391 => (id - 2360) as i32,
        3256..=3287 => (id - 3256 + 32) as i32,
        3288..=3319 => (id - 3288 + 32) as i32,
        _ => -1,
    }
}

#[no_mangle]
pub extern "C" fn mod_slot_count() -> u32 {
    modulation::NUM_MOD_SLOTS as u32
}

#[no_mangle]
pub extern "C" fn mod_source_count() -> u32 {
    modulation::NUM_MOD_SOURCES as u32
}

/// 0 not a destination, 1 continuous, 2 button or selector.
#[no_mangle]
pub extern "C" fn mod_dest_kind(id: u32) -> u32 {
    matrix::dest_kind(id)
}

#[no_mangle]
pub extern "C" fn mod_dest_centred(id: u32) -> u32 {
    matrix::dest_centred(id) as u32
}

#[no_mangle]
pub unsafe extern "C" fn mod_find(ptr: *mut WasmHost, source: u32, dest: u32) -> i32 {
    (*ptr).engine.mod_find(src(source), dest).map_or(-1, |s| s as i32)
}

#[no_mangle]
pub unsafe extern "C" fn mod_free_slot(ptr: *mut WasmHost) -> i32 {
    (*ptr).engine.mod_free_slot().map_or(-1, |s| s as i32)
}

#[no_mangle]
pub unsafe extern "C" fn mod_slot_used(ptr: *mut WasmHost, slot: u32) -> u32 {
    (*ptr).engine.mod_slot_used(slot as usize) as u32
}

#[no_mangle]
pub unsafe extern "C" fn mod_clear(ptr: *mut WasmHost, slot: u32) {
    (*ptr).engine.mod_clear(slot as usize)
}

/// Drop a source on a control: the row's slot, or a negative `MatrixError` code.
#[no_mangle]
pub unsafe extern "C" fn mod_assign(ptr: *mut WasmHost, source: u32, dest: u32) -> i32 {
    code((*ptr).engine.mod_assign(src(source), dest), |s| s as i32)
}

/// Knob drag depth: the row's slot, -2 when the row was removed, or a negative `MatrixError` code.
#[no_mangle]
pub unsafe extern "C" fn mod_set_depth(ptr: *mut WasmHost, source: u32, dest: u32, depth: f32) -> i32 {
    code((*ptr).engine.mod_set_depth(src(source), dest, depth), |s| {
        s.map_or(-2, |s| s as i32)
    })
}

#[no_mangle]
pub unsafe extern "C" fn mod_move(ptr: *mut WasmHost, from: u32, to: u32) -> u32 {
    (*ptr).engine.mod_move(from as usize, to as usize) as u32
}

#[no_mangle]
pub unsafe extern "C" fn mod_sort(ptr: *mut WasmHost, by_dest: u32) {
    (*ptr).engine.mod_sort(by_dest != 0)
}

/// Create Vibrato: slot * 16 + LFO index, or a negative `MatrixError` code.
#[no_mangle]
pub unsafe extern "C" fn mod_vibrato(ptr: *mut WasmHost) -> i32 {
    code((*ptr).engine.mod_vibrato(), |(s, l)| (s * 16 + l) as i32)
}

/// Apply and Delete Macros: the number of rows removed, or a negative `MatrixError` code.
#[no_mangle]
pub unsafe extern "C" fn mod_apply_macros(ptr: *mut WasmHost) -> i32 {
    code((*ptr).engine.mod_apply_macros(), |n| n as i32)
}

/// Destination count per source id into the ext PCM buffer; returns the number of sources.
#[no_mangle]
pub unsafe extern "C" fn mod_source_counts(ptr: *mut WasmHost) -> usize {
    let host = &mut *ptr;
    host.engine.mod_source_counts(&mut host.ext_pcm)
}

/// Rows of a source as [slot, destination, bypassed, amount] into the ext PCM buffer; returns the row count.
#[no_mangle]
pub unsafe extern "C" fn mod_source_rows(ptr: *mut WasmHost, source: u32) -> usize {
    let host = &mut *ptr;
    host.engine.mod_source_rows(src(source), &mut host.ext_pcm)
}

/// Rows into a destination as [slot, source, bypassed, amount]; returns the row count.
#[no_mangle]
pub unsafe extern "C" fn mod_dest_rows(ptr: *mut WasmHost, dest: u32) -> usize {
    let host = &mut *ptr;
    host.engine.mod_dest_rows(dest, &mut host.ext_pcm)
}

#[no_mangle]
pub extern "C" fn mod_row_stride() -> u32 {
    matrix::MOD_ROW_STRIDE as u32
}

#[no_mangle]
pub unsafe extern "C" fn mod_source_bypass(ptr: *mut WasmHost, source: u32, on: u32) -> u32 {
    (*ptr).engine.mod_source_bypass(src(source), on != 0) as u32
}

#[no_mangle]
pub unsafe extern "C" fn mod_route_bypass(ptr: *mut WasmHost, source: u32, dest: u32, on: u32) -> u32 {
    (*ptr).engine.mod_route_bypass(src(source), dest, on != 0) as u32
}

/// Our source id for an imported preset source id (0 when there is none).
#[no_mangle]
pub extern "C" fn mod_import_source(id: u32) -> u32 {
    matrix::import_source(id) as u32
}

#[no_mangle]
pub unsafe extern "C" fn mod_source_remove(ptr: *mut WasmHost, source: u32) -> u32 {
    (*ptr).engine.mod_source_remove(src(source)) as u32
}

#[no_mangle]
pub unsafe extern "C" fn mod_dest_bypass(ptr: *mut WasmHost, dest: u32, on: u32) -> u32 {
    (*ptr).engine.mod_dest_bypass(dest, on != 0) as u32
}

#[no_mangle]
pub unsafe extern "C" fn mod_dest_remove(ptr: *mut WasmHost, dest: u32) -> u32 {
    (*ptr).engine.mod_dest_remove(dest) as u32
}

#[no_mangle]
pub unsafe extern "C" fn mod_macro_swap(ptr: *mut WasmHost, a: u32, b: u32) -> u32 {
    (*ptr).engine.macro_swap(a as usize, b as usize) as u32
}

#[no_mangle]
pub unsafe extern "C" fn mod_osc_copy(ptr: *mut WasmHost, osc: u32, with_mods: u32) {
    (*ptr).engine.osc_copy(osc as usize, with_mods != 0)
}

/// Rows placed, or a negative `MatrixError` code (nothing copied).
#[no_mangle]
pub unsafe extern "C" fn mod_osc_paste(ptr: *mut WasmHost, osc: u32) -> i32 {
    code((*ptr).engine.osc_paste(osc as usize), |n| n as i32)
}

#[no_mangle]
pub unsafe extern "C" fn mod_osc_clip_full(ptr: *mut WasmHost) -> u32 {
    (*ptr).engine.osc_clip_full() as u32
}

/// OSC "Init Module": every param but the enable to its default and its rows removed; returns the rows removed.
#[no_mangle]
pub unsafe extern "C" fn mod_osc_init(ptr: *mut WasmHost, osc: u32) -> u32 {
    (*ptr).engine.osc_init((osc as usize).min(2)) as u32
}

#[no_mangle]
pub unsafe extern "C" fn mod_osc_clear(ptr: *mut WasmHost, osc: u32) -> u32 {
    (*ptr).engine.osc_mods_clear(osc as usize) as u32
}

/// Source (aux = 0) or aux (aux = 1) curve blob of a slot into the ext PCM buffer; returns its length.
#[no_mangle]
pub unsafe extern "C" fn mod_curve_get(ptr: *mut WasmHost, slot: u32, aux: u32) -> usize {
    let host = &mut *ptr;
    host.engine.mod_curve_blob(slot as usize, aux != 0, &mut host.ext_pcm)
}

#[no_mangle]
pub unsafe extern "C" fn mod_curve_set(ptr: *mut WasmHost, slot: u32, aux: u32, len: usize) -> u32 {
    let host = &mut *ptr;
    let n = len.min(EXT_PCM_MAX);
    host.engine
        .set_mod_curve_blob(slot as usize, aux != 0, &host.ext_pcm[..n]) as u32
}

/// OUT column: `n` samples of the slot's output over its source range into the ext PCM buffer.
#[no_mangle]
pub unsafe extern "C" fn mod_out_graph(ptr: *mut WasmHost, slot: u32, n: u32) -> usize {
    let host = &mut *ptr;
    let n = (n as usize).clamp(2, EXT_PCM_MAX);
    host.engine.mod_out_graph(slot as usize, &mut host.ext_pcm[..n])
}

/// CRV column: `n` samples of the source (aux = 0) or aux curve into the ext PCM buffer.
#[no_mangle]
pub unsafe extern "C" fn mod_curve_graph(ptr: *mut WasmHost, slot: u32, aux: u32, n: u32) -> usize {
    let host = &mut *ptr;
    let n = (n as usize).clamp(2, EXT_PCM_MAX);
    host.engine
        .mod_curve_graph(slot as usize, aux != 0, &mut host.ext_pcm[..n])
}

/// Knob rings into the ext PCM buffer: [count, then per control id, low, high, current, source, active].
#[no_mangle]
pub unsafe extern "C" fn mod_view(ptr: *mut WasmHost) -> usize {
    let host = &mut *ptr;
    host.engine.mod_view(&mut host.ext_pcm)
}

/// Halo rows for the selected source tab into the ext PCM buffer; returns the row count.
#[no_mangle]
pub unsafe extern "C" fn mod_knob_view(ptr: *mut WasmHost, selected: u32) -> usize {
    let host = &mut *ptr;
    host.engine.mod_knob_view(src(selected), &mut host.ext_pcm)
}

#[no_mangle]
pub extern "C" fn mod_knob_route_stride() -> u32 {
    matrix::KNOB_ROUTE_STRIDE as u32
}

/// Depth drag on a knob for the selected source: like `mod_set_depth`, and the row's halo row (see
/// `mod_knob_view`) lands at the start of the ext PCM buffer.
#[no_mangle]
pub unsafe extern "C" fn mod_drag_depth(ptr: *mut WasmHost, source: u32, dest: u32, depth: f32) -> i32 {
    let host = &mut *ptr;
    let r = code(host.engine.mod_set_depth(src(source), dest, depth), |s| {
        s.map_or(-2, |s| s as i32)
    });
    if r >= 0 {
        let n = host.engine.mod_knob_view(src(source), &mut host.ext_pcm);
        let stride = matrix::KNOB_ROUTE_STRIDE;
        if let Some(k) = (0..n).find(|&k| host.ext_pcm[k * stride + 1] == r as f32) {
            host.ext_pcm.copy_within(k * stride..(k + 1) * stride, 0);
        }
    }
    r
}

#[no_mangle]
pub extern "C" fn mod_view_stride() -> u32 {
    matrix::MOD_VIEW_STRIDE as u32
}

/// Per-note expression: kind 0 pressure (poly aftertouch), 1 X bend (-1..1), 2 Y slide.
#[no_mangle]
pub unsafe extern "C" fn engine_note_expression(ptr: *mut WasmHost, note: u32, kind: u32, value: f32) {
    (*ptr).engine.set_note_expression((note & 0x7F) as u8, kind, value)
}

#[no_mangle]
pub unsafe extern "C" fn mix_set_filter_split(ptr: *mut WasmHost, channel: u32, f1: u32, f2: u32) {
    (*ptr).engine.mix_set_filter_split(channel as usize, f1 != 0, f2 != 0)
}

/// Bit 0: feeds filter 1, bit 1: feeds filter 2.
#[no_mangle]
pub unsafe extern "C" fn mix_filter_split(ptr: *mut WasmHost, channel: u32) -> u32 {
    let (a, b) = (*ptr).engine.mix_filter_split(channel as usize);
    a as u32 | (b as u32) << 1
}

#[no_mangle]
pub unsafe extern "C" fn mix_set_output(ptr: *mut WasmHost, channel: u32, kind: u32) {
    (*ptr).engine.mix_set_output(channel as usize, kind)
}

#[no_mangle]
pub unsafe extern "C" fn mix_balance_moved(ptr: *mut WasmHost, channel: u32) {
    (*ptr).engine.mix_balance_moved(channel as usize)
}

#[no_mangle]
pub unsafe extern "C" fn mix_route_moved(ptr: *mut WasmHost, channel: u32, loading: u32) {
    (*ptr).engine.mix_route_moved(channel as usize, loading != 0)
}

//! Synth undo / redo, the A-H slots and parameter locks of the main-thread engine (`bass_synth_dsp::history`).
//!
//! The history is its own host object next to the engine: `hist_create`, then every call takes it first and the
//! engine second. `hist_blob_*` carries it over to a new wasm instance.

use super::WasmHost;
use bass_synth_dsp::history::{is_live_param, ParamHistory};

#[derive(Default)]
pub struct HistHost {
    hist: ParamHistory,
    blob: Vec<f32>,
}

#[no_mangle]
pub extern "C" fn hist_create() -> *mut HistHost {
    Box::into_raw(Box::<HistHost>::default())
}

#[no_mangle]
pub unsafe extern "C" fn hist_destroy(h: *mut HistHost) {
    if !h.is_null() {
        drop(Box::from_raw(h));
    }
}

/// Records the engine as one undo step and forgets the redo steps.
#[no_mangle]
pub unsafe extern "C" fn hist_push(h: *mut HistHost, e: *const WasmHost) {
    (*h).hist.push(&(*e).engine);
}

/// Remembers the engine before an edit; `hist_push_mark` makes that state an undo step once the edit took.
#[no_mangle]
pub unsafe extern "C" fn hist_mark(h: *mut HistHost, e: *const WasmHost) {
    (*h).hist.mark(&(*e).engine);
}

#[no_mangle]
pub unsafe extern "C" fn hist_push_mark(h: *mut HistHost) -> u32 {
    (*h).hist.push_mark() as u32
}

/// Steps back; 1 when the engine changed (locked and live params keep their values).
#[no_mangle]
pub unsafe extern "C" fn hist_undo(h: *mut HistHost, e: *mut WasmHost) -> u32 {
    let host = &mut *e;
    let done = (*h).hist.undo(&mut host.engine);
    host.engine.write_telemetry(&mut host.telemetry);
    done as u32
}

#[no_mangle]
pub unsafe extern "C" fn hist_redo(h: *mut HistHost, e: *mut WasmHost) -> u32 {
    let host = &mut *e;
    let done = (*h).hist.redo(&mut host.engine);
    host.engine.write_telemetry(&mut host.telemetry);
    done as u32
}

/// which 0: undo steps available, 1: redo steps available.
#[no_mangle]
pub unsafe extern "C" fn hist_depth(h: *const HistHost, which: u32) -> u32 {
    let (u, r) = (*h).hist.depth();
    (if which == 0 { u } else { r }) as u32
}

/// 1 for params no undo step, slot or snapshot restores (transport, pitch wheel, HOLD).
#[no_mangle]
pub extern "C" fn hist_live(id: u32) -> u32 {
    is_live_param(id) as u32
}

/// Fills slots A and B from the engine at start-up.
#[no_mangle]
pub unsafe extern "C" fn hist_slots_init(h: *mut HistHost, e: *const WasmHost) {
    (*h).hist.init_slots(&(*e).engine);
}

/// Stores the engine in slot 0..7 (A-H) and makes it the active slot.
#[no_mangle]
pub unsafe extern "C" fn hist_slot_store(h: *mut HistHost, e: *const WasmHost, slot: i32) {
    (*h).hist.store_slot(&(*e).engine, slot);
}

/// Switches to slot 0..7; 1 when its contents were loaded into the engine (one undo step).
#[no_mangle]
pub unsafe extern "C" fn hist_slot_recall(h: *mut HistHost, e: *mut WasmHost, slot: i32) -> u32 {
    let host = &mut *e;
    let done = (*h).hist.recall_slot(&mut host.engine, slot);
    host.engine.write_telemetry(&mut host.telemetry);
    done as u32
}

#[no_mangle]
pub unsafe extern "C" fn hist_slot_active(h: *const HistHost) -> u32 {
    (*h).hist.active_slot() as u32
}

/// A/B compare; returns as `hist_slot_recall`.
#[no_mangle]
pub unsafe extern "C" fn hist_ab_toggle(h: *mut HistHost, e: *mut WasmHost) -> u32 {
    let host = &mut *e;
    let done = (*h).hist.toggle_ab(&mut host.engine);
    host.engine.write_telemetry(&mut host.telemetry);
    done as u32
}

#[no_mangle]
pub unsafe extern "C" fn hist_lock_get(h: *const HistHost, id: u32) -> u32 {
    (*h).hist.is_locked(id) as u32
}

/// Flips the lock of param `id`; returns the new state.
#[no_mangle]
pub unsafe extern "C" fn hist_lock_toggle(h: *mut HistHost, id: u32) -> u32 {
    (*h).hist.toggle_lock(id) as u32
}

/// Locks an id read from a patch file; 0 when it is not a param id.
#[no_mangle]
pub unsafe extern "C" fn hist_lock_add(h: *mut HistHost, id: f64) -> u32 {
    (*h).hist.add_lock(id) as u32
}

#[no_mangle]
pub unsafe extern "C" fn hist_locks_clear(h: *mut HistHost) {
    (*h).hist.clear_locks();
}

#[no_mangle]
pub unsafe extern "C" fn hist_lock_count(h: *const HistHost) -> u32 {
    (*h).hist.locks().len() as u32
}

/// Locked id number `index`, oldest lock first (0 past the end).
#[no_mangle]
pub unsafe extern "C" fn hist_lock_at(h: *const HistHost, index: u32) -> u32 {
    (*h).hist.locks().get(index as usize).copied().unwrap_or(0)
}

/// Remembers the locked values before a preset, patch or EQ action replaces the sound.
#[no_mangle]
pub unsafe extern "C" fn hist_locks_hold(h: *mut HistHost, e: *const WasmHost) {
    (*h).hist.hold_locks(&(*e).engine);
}

/// Puts the held values back into the engine; returns how many.
#[no_mangle]
pub unsafe extern "C" fn hist_locks_reapply(h: *mut HistHost, e: *mut WasmHost) -> u32 {
    let host = &mut *e;
    let n = (*h).hist.reapply_locks(&mut host.engine);
    host.engine.write_telemetry(&mut host.telemetry);
    n as u32
}

/// Serialises the history into the blob buffer (`hist_blob_ptr`); returns its length in floats.
#[no_mangle]
pub unsafe extern "C" fn hist_blob_save(h: *mut HistHost) -> usize {
    let h = &mut *h;
    h.blob = h.hist.save_blob();
    h.blob.len()
}

#[no_mangle]
pub unsafe extern "C" fn hist_blob_ptr(h: *mut HistHost) -> *mut f32 {
    (*h).blob.as_mut_ptr()
}

/// Sizes the blob buffer to `len` floats for `hist_blob_load` and returns it.
#[no_mangle]
pub unsafe extern "C" fn hist_blob_reserve(h: *mut HistHost, len: usize) -> *mut f32 {
    let h = &mut *h;
    h.blob.clear();
    h.blob.resize(len, 0.0);
    h.blob.as_mut_ptr()
}

/// Replaces the history with the first `len` floats of the blob buffer; 0 (nothing changed) when they do not fit
/// this engine.
#[no_mangle]
pub unsafe extern "C" fn hist_blob_load(h: *mut HistHost, len: usize) -> u32 {
    let h = &mut *h;
    let n = len.min(h.blob.len());
    h.hist.load_blob(&h.blob[..n]) as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{engine_create, engine_destroy, engine_get_param, engine_load_preset, engine_set_param};

    #[test]
    fn undo_redo_slots_and_locks_through_the_exports() {
        unsafe {
            let e = engine_create(48_000.0);
            let h = hist_create();
            hist_slots_init(h, e);
            engine_set_param(e, 0, 0.2);
            hist_push(h, e);
            engine_set_param(e, 0, 0.4);
            assert_eq!((hist_depth(h, 0), hist_depth(h, 1)), (1, 0));
            assert_eq!(hist_undo(h, e), 1);
            assert_eq!(engine_get_param(e, 0), 0.2);
            assert_eq!((hist_depth(h, 0), hist_depth(h, 1)), (0, 1));
            assert_eq!(hist_undo(h, e), 0);
            assert_eq!(hist_redo(h, e), 1);
            assert_eq!(engine_get_param(e, 0), 0.4);

            hist_mark(h, e);
            engine_set_param(e, 0, 0.6);
            assert_eq!(hist_push_mark(h), 1);
            assert_eq!(hist_push_mark(h), 0);
            assert_eq!(hist_depth(h, 0), 2);

            assert_eq!(hist_ab_toggle(h, e), 1);
            assert_eq!(hist_slot_active(h), 1);
            assert_eq!(hist_ab_toggle(h, e), 1);
            assert_eq!(hist_slot_active(h), 0);
            assert_eq!(engine_get_param(e, 0), 0.6);
            hist_slot_store(h, e, 6);
            assert_eq!(hist_slot_recall(h, e, 3), 0);
            assert_eq!(hist_slot_active(h), 3);

            assert_eq!(hist_lock_toggle(h, 0), 1);
            assert_eq!(hist_lock_add(h, 3.0), 1);
            assert_eq!(hist_lock_add(h, -2.0), 0);
            assert_eq!((hist_lock_count(h), hist_lock_at(h, 0), hist_lock_at(h, 1)), (2, 0, 3));
            assert_eq!((hist_lock_get(h, 3), hist_lock_get(h, 4)), (1, 0));
            engine_set_param(e, 3, 77.0);
            hist_locks_hold(h, e);
            engine_load_preset(e, 4);
            assert_eq!(hist_locks_reapply(h, e), 2);
            assert_eq!((engine_get_param(e, 0), engine_get_param(e, 3)), (0.6, 77.0));
            hist_locks_clear(h);
            assert_eq!(hist_lock_count(h), 0);
            assert_eq!(
                (hist_live(8), hist_live(1512), hist_live(1513), hist_live(0)),
                (1, 1, 1, 0)
            );

            hist_destroy(h);
            engine_destroy(e);
        }
    }

    #[test]
    fn the_blob_moves_the_history_to_another_host() {
        unsafe {
            let e = engine_create(48_000.0);
            let h = hist_create();
            engine_set_param(e, 0, 0.2);
            hist_push(h, e);
            engine_set_param(e, 0, 0.4);
            hist_lock_toggle(h, 140);
            let len = hist_blob_save(h);
            let saved = core::slice::from_raw_parts(hist_blob_ptr(h), len).to_vec();

            let e2 = engine_create(44_100.0);
            let h2 = hist_create();
            let dst = hist_blob_reserve(h2, len);
            core::ptr::copy_nonoverlapping(saved.as_ptr(), dst, len);
            assert_eq!(hist_blob_load(h2, len), 1);
            assert_eq!((hist_depth(h2, 0), hist_lock_get(h2, 140)), (1, 1));
            assert_eq!(hist_undo(h2, e2), 1);
            assert_eq!(engine_get_param(e2, 0), 0.2);
            assert_eq!(hist_blob_load(h2, len - 1), 0);
            assert_eq!(hist_depth(h2, 1), 1);

            for p in [h, h2] {
                hist_destroy(p);
            }
            for p in [e, e2] {
                engine_destroy(p);
            }
        }
    }
}

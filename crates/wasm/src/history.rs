//! Synth undo / redo, the A-H slots and parameter locks (`bass_synth_dsp::history`).
//!
//! The history is its own host object next to the engine: `hist_create`, then every call takes it first and the
//! engine second.

use super::WasmHost;
use bass_synth_dsp::history::{is_live_param, ParamHistory};

#[derive(Default)]
pub struct HistHost {
    hist: ParamHistory,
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

/// As `hist_push_mark`, but only when the engine differs from the marked state (a press that changed nothing).
#[no_mangle]
pub unsafe extern "C" fn hist_push_mark_changed(h: *mut HistHost, e: *const WasmHost) -> u32 {
    (*h).hist.push_mark_if_changed(&(*e).engine) as u32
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

/// Factory preset `index` as one undo step, keeping locked params; it becomes the sound edits are measured from.
/// Returns 0, with nothing changed, for an index outside the bank.
#[no_mangle]
pub unsafe extern "C" fn hist_preset_load(h: *mut HistHost, e: *mut WasmHost, index: u32) -> u32 {
    let host = &mut *e;
    let done = (*h).hist.load_preset(&mut host.engine, index as usize);
    host.engine.write_telemetry(&mut host.telemetry);
    done as u32
}

/// Takes the engine as the loaded preset's sound (after a patch load or a save).
#[no_mangle]
pub unsafe extern "C" fn hist_set_clean(h: *mut HistHost, e: *const WasmHost) {
    (*h).hist.set_clean(&(*e).engine);
}

/// 1 when the sound differs from the loaded preset.
#[no_mangle]
pub unsafe extern "C" fn hist_dirty(h: *const HistHost, e: *const WasmHost) -> u32 {
    (*h).hist.is_dirty(&(*e).engine) as u32
}

/// Param `id` back to its default as one undo step; 1 when it changed.
#[no_mangle]
pub unsafe extern "C" fn hist_reset_param(h: *mut HistHost, e: *mut WasmHost, id: u32) -> u32 {
    let host = &mut *e;
    let done = (*h).hist.reset_param(&mut host.engine, id);
    host.engine.write_telemetry(&mut host.telemetry);
    done as u32
}

/// The knob menu's "Reset Control": param `id` to its default as one undo step, locked or not; 1 when it changed.
#[no_mangle]
pub unsafe extern "C" fn hist_reset_control(h: *mut HistHost, e: *mut WasmHost, id: u32) -> u32 {
    let host = &mut *e;
    let done = (*h).hist.reset_control(&mut host.engine, id);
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

/// A mouse-wheel or arrow-key step on param `id` is about to change the engine: an undo step unless the last
/// stepped edit was on the same param (`ParamHistory::touch`). Returns 1 when a step was recorded.
#[no_mangle]
pub unsafe extern "C" fn hist_touch(h: *mut HistHost, e: *const WasmHost, id: u32) -> u32 {
    (*h).hist.touch(&(*e).engine, id) as u32
}

/// OSC module "Lock Module" / "Unlock Module"; returns 1 when the module is locked now.
#[no_mangle]
pub unsafe extern "C" fn hist_osc_lock_toggle(h: *mut HistHost, osc: u32) -> u32 {
    (*h).hist.osc_lock_toggle(osc as usize) as u32
}

/// 1 when every param of the oscillator is locked.
#[no_mangle]
pub unsafe extern "C" fn hist_osc_locked(h: *const HistHost, osc: u32) -> u32 {
    (*h).hist.osc_locked(osc as usize) as u32
}

/// Init Preset: an undo step, then the init patch with every lock removed.
#[no_mangle]
pub unsafe extern "C" fn hist_init_patch(h: *mut HistHost, e: *mut WasmHost) {
    let host = &mut *e;
    (*h).hist.init_patch(&mut host.engine);
    host.engine.write_telemetry(&mut host.telemetry);
}

/// The locked ids into the ext PCM buffer, oldest lock first; returns how many.
#[no_mangle]
pub unsafe extern "C" fn hist_locks_list(h: *const HistHost, e: *mut WasmHost) -> u32 {
    let host = &mut *e;
    let locks = (*h).hist.locks();
    let n = locks.len().min(host.ext_pcm.len());
    for (d, &id) in host.ext_pcm.iter_mut().zip(&locks[..n]) {
        *d = id as f32;
    }
    n as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{engine_create, engine_destroy, engine_get_param, engine_init_patch, engine_set_param};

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
            engine_init_patch(e);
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
    fn preset_loads_reset_and_the_edited_flag_through_the_exports() {
        unsafe {
            let e = engine_create(48_000.0);
            let h = hist_create();
            engine_init_patch(e);
            hist_set_clean(h, e);
            assert_eq!(hist_dirty(h, e), 0);
            engine_set_param(e, 3, 250.0);
            assert_eq!(hist_dirty(h, e), 1);

            let outside = bass_synth_dsp::presets::NUM_PRESETS as u32;
            assert_eq!(hist_preset_load(h, e, outside), 0);
            assert_eq!((hist_depth(h, 0), hist_dirty(h, e)), (0, 1));
            hist_init_patch(h, e);
            hist_set_clean(h, e);
            assert_eq!((hist_depth(h, 0), hist_dirty(h, e)), (1, 0));
            assert_eq!(hist_undo(h, e), 1);
            assert_eq!(engine_get_param(e, 3), 250.0);
            assert_eq!(hist_dirty(h, e), 1);

            let def = bass_synth_dsp::param_meta::meta(3).unwrap().default;
            hist_mark(h, e);
            assert_eq!(hist_push_mark_changed(h, e), 0);
            assert_eq!(hist_depth(h, 0), 0);
            assert_eq!(hist_reset_param(h, e, 3), 1);
            assert_eq!(engine_get_param(e, 3), def);
            assert_eq!(hist_reset_param(h, e, 3), 0);
            assert_eq!(hist_depth(h, 0), 1);
            assert_eq!(hist_undo(h, e), 1);
            assert_eq!(engine_get_param(e, 3), 250.0);

            hist_destroy(h);
            engine_destroy(e);
        }
    }

    #[test]
    fn module_locks_init_preset_and_stepped_edits_through_the_exports() {
        unsafe {
            let e = engine_create(48_000.0);
            let h = hist_create();
            assert_eq!(hist_osc_locked(h, 2), 0);
            assert_eq!(hist_osc_lock_toggle(h, 2), 1);
            assert_eq!(hist_osc_locked(h, 2), 1);
            let n = hist_locks_list(h, e) as usize;
            assert_eq!(n, hist_lock_count(h) as usize);
            let listed = &(&(*e).ext_pcm)[..n];
            assert!(listed.contains(&140.0) && listed.contains(&2547.0));
            assert_eq!(hist_osc_lock_toggle(h, 2), 0);
            assert_eq!(hist_lock_count(h), 0);

            hist_osc_lock_toggle(h, 0);
            engine_set_param(e, 103, 2.0);
            hist_init_patch(h, e);
            assert_eq!(hist_lock_count(h), 0);
            assert_eq!(engine_get_param(e, 103), 0.0);
            assert_eq!(hist_depth(h, 0), 1);

            assert_eq!(hist_touch(h, e, 3), 1);
            engine_set_param(e, 3, 5.0);
            assert_eq!(hist_touch(h, e, 3), 0);
            engine_set_param(e, 3, 9.0);
            assert_eq!(hist_depth(h, 0), 2);
            assert_eq!(hist_undo(h, e), 1);
            assert_eq!(engine_get_param(e, 3), 0.0);

            hist_lock_toggle(h, 3);
            engine_set_param(e, 3, 9.0);
            assert_eq!(hist_reset_param(h, e, 3), 0);
            assert_eq!(hist_reset_control(h, e, 3), 1);
            assert_eq!(engine_get_param(e, 3), 0.0);

            hist_destroy(h);
            engine_destroy(e);
        }
    }
}

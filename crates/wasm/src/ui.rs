//! The page's picture of the engine, for a wasm instance that runs no engine: the last snapshot
//! (`engine_params_snapshot`) plus, per param, the value a control was just set to until the engine has answered.

use crate::snapshot::{
    H_COUNT, H_DIRTY, H_GRAPHS, H_LEARN, H_LOCKS, H_MAGIC, H_PRESET, H_REDO, H_SLOT, H_UNDO, SNAP_HEAD, SNAP_MAGIC,
};
use bass_synth_dsp::history::param_ids;
use bass_synth_dsp::param_meta::meta;

pub struct UiModel {
    ids: &'static [u32],
    inbox: Vec<f32>,
    head: [f32; SNAP_HEAD],
    values: Vec<f32>,
    echo: Vec<f32>,
    echo_seq: Vec<u32>,
    echo_on: Vec<bool>,
    changed: Vec<u32>,
    ack: u32,
    ready: bool,
    /// Per oscillator: its pane (the multisample envelope) is open.
    pub(crate) panes: [bool; 3],
    /// Per filter: the values its curve was drawn from, and the curve.
    curves: [([u32; 11], Vec<f32>); 2],
}

impl UiModel {
    fn new() -> Self {
        let ids = param_ids();
        let n = ids.len();
        let mut head = [0.0; SNAP_HEAD];
        head[H_LEARN] = -1.0;
        Self {
            ids,
            inbox: vec![0.0; SNAP_HEAD + n],
            head,
            values: ids.iter().map(|&id| meta(id).map_or(0.0, |m| m.default)).collect(),
            echo: vec![0.0; n],
            echo_seq: vec![0; n],
            echo_on: vec![false; n],
            changed: Vec::with_capacity(n),
            ack: 0,
            ready: false,
            panes: [false; 3],
            curves: std::array::from_fn(|_| ([u32::MAX; 11], vec![0.0; crate::FILTER_CURVE_LEN])),
        }
    }

    fn row(&self, id: u32) -> Option<usize> {
        self.ids.binary_search(&id).ok()
    }

    fn shown(&self, row: usize) -> f32 {
        if self.echo_on[row] {
            self.echo[row]
        } else {
            self.values[row]
        }
    }

    fn commit(&mut self, len: usize, ack_seq: u32) -> bool {
        self.changed.clear();
        let n = self.ids.len();
        if len != SNAP_HEAD + n || self.inbox[H_MAGIC] != SNAP_MAGIC || self.inbox[H_COUNT] != n as f32 {
            return false;
        }
        self.head.copy_from_slice(&self.inbox[..SNAP_HEAD]);
        self.ack = ack_seq;
        self.ready = true;
        for row in 0..n {
            let before = self.shown(row);
            if self.echo_on[row] && ack_seq >= self.echo_seq[row] {
                self.echo_on[row] = false;
            }
            self.values[row] = self.inbox[SNAP_HEAD + row];
            if self.shown(row).to_bits() != before.to_bits() {
                self.changed.push(self.ids[row]);
            }
        }
        true
    }

    fn set_echo(&mut self, id: u32, value: f32, seq: u32) {
        if let (Some(row), true) = (self.row(id), value.is_finite()) {
            self.echo[row] = meta(id).map_or(value, |m| value.clamp(m.min, m.max));
            self.echo_seq[row] = seq;
            self.echo_on[row] = true;
        }
    }
}

#[no_mangle]
pub extern "C" fn ui_create() -> *mut UiModel {
    Box::into_raw(Box::new(UiModel::new()))
}

#[no_mangle]
pub unsafe extern "C" fn ui_destroy(m: *mut UiModel) {
    if !m.is_null() {
        drop(Box::from_raw(m));
    }
}

/// Where the page copies a snapshot before `ui_snapshot_commit`; holds `ui_snapshot_max` floats.
#[no_mangle]
pub unsafe extern "C" fn ui_snapshot_ptr(m: *mut UiModel) -> *mut f32 {
    (&mut *m).inbox.as_mut_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn ui_snapshot_max(m: *const UiModel) -> usize {
    (&*m).inbox.len()
}

/// Takes the `len` floats at `ui_snapshot_ptr` as the engine's state after command `ack_seq`. Returns 0 and
/// keeps the previous state when they are not a snapshot of this param table.
#[no_mangle]
pub unsafe extern "C" fn ui_snapshot_commit(m: *mut UiModel, len: usize, ack_seq: u32) -> u32 {
    (&mut *m).commit(len, ack_seq) as u32
}

/// The value to show for param `id`: its echo while one is pending, else the snapshot value (the param's
/// default before the first snapshot); 0 for an unknown id.
#[no_mangle]
pub unsafe extern "C" fn ui_param(m: *const UiModel, id: u32) -> f32 {
    let m = &*m;
    m.row(id).map_or(0.0, |row| m.shown(row))
}

/// Filter 1 or 2's display curve (as engine_filter_curve_ptr) from the values the page shows, drawn here so the audio
/// thread never renders it; redrawn only when one of the filter's ten values or the sample rate changes.
#[no_mangle]
pub unsafe extern "C" fn ui_filter_curve_ptr(m: *mut UiModel, filter_idx: u32, sample_rate: f32) -> *const f32 {
    use bass_synth_dsp::filter::{set_param, write_curve_db, FilterExtra, SynthFilterParams};
    let m = &mut *m;
    let base = 180 + 10 * filter_idx.min(1);
    let mut key = [sample_rate.to_bits(); 11];
    for slot in 0..10 {
        key[slot as usize] = ui_param(m, base + slot).to_bits();
    }
    let (have, curve) = &mut m.curves[filter_idx.min(1) as usize];
    if *have != key {
        *have = key;
        let (mut p, mut ex) = (SynthFilterParams::default(), FilterExtra::default());
        for slot in 0..10 {
            set_param(&mut p, &mut ex, slot, f32::from_bits(key[slot as usize]));
        }
        write_curve_db(&p, &ex, sample_rate, curve);
    }
    curve.as_ptr()
}

/// Shows `value` (clamped to the param's range) for param `id` until a snapshot is committed with `ack_seq >= seq`.
#[no_mangle]
pub unsafe extern "C" fn ui_echo(m: *mut UiModel, id: u32, value: f32, seq: u32) {
    (&mut *m).set_echo(id, value, seq);
}

/// Ids whose shown value changed in the last commit.
#[no_mangle]
pub unsafe extern "C" fn ui_changed_ptr(m: *const UiModel) -> *const u32 {
    (&*m).changed.as_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn ui_changed_len(m: *const UiModel) -> usize {
    (&*m).changed.len()
}

/// 1 once a snapshot has been committed.
#[no_mangle]
pub unsafe extern "C" fn ui_ready(m: *const UiModel) -> u32 {
    (&*m).ready as u32
}

#[no_mangle]
pub unsafe extern "C" fn ui_ack_seq(m: *const UiModel) -> u32 {
    (&*m).ack
}

#[no_mangle]
pub unsafe extern "C" fn ui_undo_depth(m: *const UiModel) -> u32 {
    (&*m).head[H_UNDO] as u32
}

#[no_mangle]
pub unsafe extern "C" fn ui_redo_depth(m: *const UiModel) -> u32 {
    (&*m).head[H_REDO] as u32
}

#[no_mangle]
pub unsafe extern "C" fn ui_active_slot(m: *const UiModel) -> u32 {
    (&*m).head[H_SLOT] as u32
}

#[no_mangle]
pub unsafe extern "C" fn ui_preset_index(m: *const UiModel) -> u32 {
    (&*m).head[H_PRESET] as u32
}

/// 1 when the sound differs from the loaded preset.
#[no_mangle]
pub unsafe extern "C" fn ui_preset_edited(m: *const UiModel) -> u32 {
    (&*m).head[H_DIRTY] as u32
}

/// The param waiting for a MIDI CC, or -1.
#[no_mangle]
pub unsafe extern "C" fn ui_learn_target(m: *const UiModel) -> i32 {
    (&*m).head[H_LEARN] as i32
}

/// Differs from its last value when an LFO graph or slot curve changed.
#[no_mangle]
pub unsafe extern "C" fn ui_graphs_version(m: *const UiModel) -> u32 {
    (&*m).head[H_GRAPHS] as u32
}

/// Differs from its last value when the locked params changed.
#[no_mangle]
pub unsafe extern "C" fn ui_locks_version(m: *const UiModel) -> u32 {
    (&*m).head[H_LOCKS] as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::{hist_create, hist_destroy, hist_lock_toggle, hist_push, hist_undo, HistHost};
    use crate::snapshot::{engine_params_snapshot, engine_params_snapshot_ptr};
    use crate::{engine_create, engine_destroy, engine_get_param, engine_init_patch, engine_set_param, WasmHost};

    unsafe fn sync(e: *const WasmHost, h: *const HistHost, m: *mut UiModel, ack: u32) -> Vec<u32> {
        let n = engine_params_snapshot(e, h);
        assert!(n <= ui_snapshot_max(m));
        core::ptr::copy_nonoverlapping(engine_params_snapshot_ptr(e), ui_snapshot_ptr(m), n);
        assert_eq!(ui_snapshot_commit(m, n, ack), 1);
        core::slice::from_raw_parts(ui_changed_ptr(m), ui_changed_len(m)).to_vec()
    }

    unsafe fn assert_mirrors(e: *const WasmHost, m: *const UiModel) {
        for &id in param_ids() {
            assert_eq!(
                ui_param(m, id).to_bits(),
                engine_get_param(e, id).to_bits(),
                "param {id}"
            );
        }
    }

    #[test]
    fn the_page_draws_each_filter_curve_the_engine_would() {
        use bass_synth_dsp::filter::{write_curve_db, CURVE_BINS};
        unsafe {
            let e = engine_create(48_000.0);
            let h = hist_create();
            let m = ui_create();
            for (id, v) in [(191, 3.0), (192, 900.0), (193, 0.6), (194, 0.3), (198, 0.3), (199, 1.0)] {
                engine_set_param(e, id, v);
            }
            sync(e, h, m, 0);
            for f in 0..2 {
                let eng = &(*e).engine;
                let p = if f == 0 {
                    &eng.filter1_params
                } else {
                    &eng.filter2_params
                };
                let mut want = vec![0.0; 2 * CURVE_BINS];
                write_curve_db(p, &eng.filter_extra[f], 48_000.0, &mut want);
                let got = std::slice::from_raw_parts(ui_filter_curve_ptr(m, f as u32, 48_000.0), 2 * CURVE_BINS);
                assert_eq!(got, &want[..], "filter {}", f + 1);
            }
            let before = std::slice::from_raw_parts(ui_filter_curve_ptr(m, 1, 48_000.0), 2 * CURVE_BINS).to_vec();
            engine_set_param(e, 192, 3_000.0);
            sync(e, h, m, 1);
            let after = std::slice::from_raw_parts(ui_filter_curve_ptr(m, 1, 48_000.0), 2 * CURVE_BINS);
            assert_ne!(after, &before[..]);
            ui_destroy(m);
            hist_destroy(h);
            engine_destroy(e);
        }
    }

    #[test]
    fn the_page_shows_each_envelope_knob_the_engine_would() {
        use crate::env::{
            env_knob_get, env_knob_param, env_knob_readout, ui_env_knob_get, ui_env_knob_param, ui_env_knob_readout,
        };
        use crate::ui_law::ui_text_ptr;
        unsafe {
            let e = engine_create(48_000.0);
            let h = hist_create();
            let m = ui_create();
            for (id, v) in [
                (200, 37.0),
                (202, 820.0),
                (203, 0.42),
                (214, 1300.0),
                (4600, 0.25),
                (4612, 1.0),
                (4615, 9.0),
            ] {
                engine_set_param(e, id, v);
            }
            sync(e, h, m, 0);
            let text = |n: usize| String::from_utf8(core::slice::from_raw_parts(ui_text_ptr(), n).to_vec()).unwrap();
            for env in 0..4 {
                for field in 0..8 {
                    assert_eq!(
                        ui_env_knob_param(m, env, field),
                        env_knob_param(e, env, field),
                        "env {env} field {field}"
                    );
                    let pos = env_knob_get(e, env, field);
                    assert_eq!(ui_env_knob_get(m, env, field), pos, "env {env} field {field}");
                    for db in 0..2 {
                        let want = {
                            let n = env_knob_readout(e, env, field, pos, db);
                            String::from_utf8((&(*e).text)[..n].to_vec()).unwrap()
                        };
                        assert_eq!(
                            text(ui_env_knob_readout(m, env, field, pos, db)),
                            want,
                            "env {env} field {field}"
                        );
                    }
                }
            }
            ui_destroy(m);
            hist_destroy(h);
            engine_destroy(e);
        }
    }

    #[test]
    fn the_model_follows_the_engine_through_the_exports() {
        unsafe {
            let e = engine_create(48_000.0);
            let h = hist_create();
            let m = ui_create();
            assert_eq!((ui_ready(m), ui_learn_target(m), ui_changed_len(m)), (0, -1, 0));
            assert_eq!(ui_param(m, 0), meta(0).unwrap().default);
            assert_eq!(ui_param(m, 4_000_000), 0.0);

            sync(e, h, m, 0);
            assert_eq!(ui_ready(m), 1);
            assert_mirrors(e, m);
            assert!(sync(e, h, m, 0).is_empty());

            engine_set_param(e, 3, 123.0);
            assert_eq!(sync(e, h, m, 1), [3]);
            assert_eq!((ui_param(m, 3), ui_ack_seq(m)), (123.0, 1));

            hist_push(h, e);
            engine_init_patch(e);
            let changed = sync(e, h, m, 2);
            assert!(!changed.is_empty());
            assert!(changed.windows(2).all(|w| w[0] < w[1]));
            assert_mirrors(e, m);
            assert_eq!((ui_undo_depth(m), ui_redo_depth(m), ui_preset_index(m)), (1, 0, 0));

            assert_eq!(hist_undo(h, e), 1);
            assert!(sync(e, h, m, 3).contains(&3));
            assert_mirrors(e, m);
            assert_eq!((ui_undo_depth(m), ui_redo_depth(m), ui_active_slot(m)), (0, 1, 0));

            let locks = ui_locks_version(m);
            hist_lock_toggle(h, 140);
            assert!(sync(e, h, m, 4).is_empty());
            assert_ne!(ui_locks_version(m), locks);

            ui_destroy(m);
            hist_destroy(h);
            engine_destroy(e);
        }
    }

    /// The page's order: worklet boot, the mixer's route syncs, a patch load, audio on, then a note.
    #[test]
    fn a_loaded_patch_stays_clean_through_the_page_sync() {
        use crate::history::{hist_set_clean, hist_slots_init};
        use crate::matrix::mix_route_moved;
        use crate::{
            engine_export_patch, engine_import_patch, engine_init_patch, engine_note_off, engine_note_on,
            engine_process, engine_refresh_telemetry,
        };
        unsafe fn route_syncs(e: *mut WasmHost) {
            for c in 0..5 {
                mix_route_moved(e, c, 0);
            }
        }
        unsafe {
            let e = engine_create(48_000.0);
            engine_init_patch(e);
            let h = hist_create();
            hist_slots_init(h, e);
            hist_set_clean(h, e);
            engine_refresh_telemetry(e);
            let m = ui_create();
            let mut ack = 0;
            sync(e, h, m, ack);
            assert_mirrors(e, m);
            assert_eq!(ui_preset_edited(m), 0, "boot");

            route_syncs(e);
            ack += 1;
            assert!(sync(e, h, m, ack).is_empty(), "the boot sound needs no route repair");
            assert_eq!(ui_preset_edited(m), 0, "boot after the mixer mounted");

            for (route, bal) in [(119, 2301), (139, 2302), (2404, 2300), (175, 2304)] {
                engine_set_param(e, route, 0.0);
                engine_set_param(e, bal, 0.5);
            }
            let n = engine_export_patch(e);
            engine_init_patch(e);
            assert_eq!(engine_import_patch(e, n), 1);
            hist_set_clean(h, e);
            ack += 1;
            sync(e, h, m, ack);
            route_syncs(e);
            ack += 1;
            assert!(sync(e, h, m, ack).is_empty(), "a loaded patch needs no route repair");
            assert_eq!(ui_preset_edited(m), 0, "loaded");
            assert_mirrors(e, m);

            engine_refresh_telemetry(e);
            for _ in 0..8 {
                engine_process(e, 128);
            }
            sync(e, h, m, ack);
            assert_eq!(ui_preset_edited(m), 0, "audio on");

            engine_note_on(e, 36, 0.9);
            for _ in 0..40 {
                engine_process(e, 128);
            }
            engine_note_off(e, 36);
            for _ in 0..40 {
                engine_process(e, 128);
            }
            sync(e, h, m, ack);
            assert_mirrors(e, m);
            assert_eq!(ui_preset_edited(m), 0, "after a note");

            ui_destroy(m);
            hist_destroy(h);
            engine_destroy(e);
        }
    }

    #[test]
    fn an_echo_shows_until_its_command_is_acknowledged() {
        unsafe {
            let e = engine_create(48_000.0);
            let m = ui_create();
            let none = core::ptr::null();
            engine_set_param(e, 0, 0.2);
            sync(e, none, m, 4);

            ui_echo(m, 0, 99.0, 6);
            assert_eq!(ui_param(m, 0), meta(0).unwrap().max);
            ui_echo(m, 0, 0.9, 6);
            ui_echo(m, 0, f32::NAN, 9);
            ui_echo(m, 4_000_000, 1.0, 9);
            assert_eq!(ui_param(m, 0), 0.9);

            engine_set_param(e, 0, 0.5);
            engine_set_param(e, 3, 77.0);
            assert_eq!(sync(e, none, m, 5), [3]);
            assert_eq!(ui_param(m, 0), 0.9);

            engine_set_param(e, 0, 0.9);
            assert!(sync(e, none, m, 6).is_empty());
            assert_eq!(ui_param(m, 0), engine_get_param(e, 0));

            ui_echo(m, 0, 1.4, 7);
            engine_set_param(e, 0, 1.25);
            assert_eq!(sync(e, none, m, 8), [0]);
            assert_eq!(ui_param(m, 0), 1.25);
            assert_mirrors(e, m);

            ui_destroy(m);
            engine_destroy(e);
        }
    }

    #[test]
    fn a_bad_snapshot_is_refused_and_changes_nothing() {
        unsafe {
            let e = engine_create(48_000.0);
            let m = ui_create();
            sync(e, core::ptr::null(), m, 1);
            engine_set_param(e, 0, 0.2);
            sync(e, core::ptr::null(), m, 2);
            let n = ui_snapshot_max(m);
            let inbox = ui_snapshot_ptr(m);
            *inbox.add(SNAP_HEAD) = 1.0;

            for len in [0, 1, SNAP_HEAD, n - 1, n + 1, usize::MAX] {
                assert_eq!(ui_snapshot_commit(m, len, 9), 0, "length {len}");
            }
            *inbox.add(H_MAGIC) = 0.0;
            assert_eq!(ui_snapshot_commit(m, n, 9), 0);
            *inbox.add(H_MAGIC) = SNAP_MAGIC;
            *inbox.add(H_COUNT) += 1.0;
            assert_eq!(ui_snapshot_commit(m, n, 9), 0);
            *inbox.add(H_COUNT) = f32::NAN;
            assert_eq!(ui_snapshot_commit(m, n, 9), 0);

            assert_eq!((ui_changed_len(m), ui_ack_seq(m), ui_ready(m)), (0, 2, 1));
            assert_mirrors(e, m);

            ui_destroy(m);
            engine_destroy(e);
        }
    }
}

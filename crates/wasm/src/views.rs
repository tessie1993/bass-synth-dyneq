//! What the page draws of the engine's state, computed by the engine from the params it holds and sent to the page
//! on request. The page holds no param value: it draws the param report (`engine_params_snapshot` and
//! `engine_params_changed`, at the telemetry rate) and these answers.

use crate::WasmHost;
use std::cell::RefCell;

thread_local! {
    static CURVE: RefCell<Vec<f32>> = RefCell::new(vec![0.0; crate::FILTER_CURVE_LEN]);
}

/// Filter 1 or 2's display curve in dB: log-spaced bins 20 Hz..20 kHz for the left channel, then as many for the
/// right (`filter::write_curve_db`), from the filter params the engine holds.
#[no_mangle]
pub unsafe extern "C" fn engine_filter_curve_ptr(ptr: *const WasmHost, filter_idx: u32) -> *const f32 {
    let e = &(*ptr).engine;
    let f = filter_idx.min(1) as usize;
    let p = if f == 0 {
        &e.params.filter1_params
    } else {
        &e.params.filter2_params
    };
    CURVE.with(|c| {
        let mut c = c.borrow_mut();
        bass_synth_dsp::filter::write_curve_db(p, &e.params.filter_extra[f], e.sample_rate, &mut c);
        c.as_ptr()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::{hist_create, hist_destroy, hist_lock_toggle, hist_push, hist_undo, HistHost};
    use crate::knob::{engine_knob_value, knob_target_env};
    use crate::snapshot::{
        engine_params_changed, engine_params_changed_ptr, engine_params_snapshot, engine_params_snapshot_ptr,
        param_snap_index, H_DIRTY, H_LOCKS, H_PRESET, H_REDO, H_SLOT, H_UNDO, SNAP_HEAD,
    };
    use crate::{engine_create, engine_destroy, engine_get_param, engine_init_patch, engine_set_param};
    use bass_synth_dsp::history::param_ids;

    /// One report as the worklet posts it: the snapshot and the ids that changed since the last one.
    unsafe fn report(e: *const WasmHost, h: *const HistHost) -> (Vec<f32>, Vec<u32>) {
        let n = engine_params_snapshot(e, h);
        let snap = core::slice::from_raw_parts(engine_params_snapshot_ptr(e), n).to_vec();
        let k = engine_params_changed(e);
        let ids = core::slice::from_raw_parts(engine_params_changed_ptr(e), k).to_vec();
        (snap, ids)
    }

    /// The page reads param `id` from the report at `param_snap_index`.
    fn shown(snap: &[f32], id: u32) -> f32 {
        let i = param_snap_index(id);
        assert!(i >= 0, "param {id}");
        snap[i as usize]
    }

    unsafe fn assert_shows_engine(e: *const WasmHost, snap: &[f32]) {
        for &id in param_ids() {
            assert_eq!(
                shown(snap, id).to_bits(),
                engine_get_param(e, id).to_bits(),
                "param {id}"
            );
        }
    }

    #[test]
    fn the_engine_draws_each_filter_curve_from_its_params() {
        use bass_synth_dsp::filter::{write_curve_db, CURVE_BINS};
        unsafe {
            let e = engine_create(48_000.0);
            for (id, v) in [(191, 3.0), (192, 900.0), (193, 0.6), (194, 0.3), (198, 0.3), (199, 1.0)] {
                engine_set_param(e, id, v);
            }
            for f in 0..2 {
                let eng = &(*e).engine;
                let p = if f == 0 {
                    &eng.params.filter1_params
                } else {
                    &eng.params.filter2_params
                };
                let mut want = vec![0.0; 2 * CURVE_BINS];
                write_curve_db(p, &eng.params.filter_extra[f], 48_000.0, &mut want);
                let got = std::slice::from_raw_parts(engine_filter_curve_ptr(e, f as u32), 2 * CURVE_BINS);
                assert_eq!(got, &want[..], "filter {}", f + 1);
            }
            let before = std::slice::from_raw_parts(engine_filter_curve_ptr(e, 1), 2 * CURVE_BINS).to_vec();
            engine_set_param(e, 192, 3_000.0);
            let after = std::slice::from_raw_parts(engine_filter_curve_ptr(e, 1), 2 * CURVE_BINS);
            assert_ne!(after, &before[..]);
            engine_destroy(e);
        }
    }

    #[test]
    fn each_envelope_knob_shows_the_position_of_the_engines_value() {
        use crate::env::{env_knob_get, env_knob_param, env_knob_readout};
        unsafe {
            let e = engine_create(48_000.0);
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
            for env in 0..4 {
                for field in 0..8 {
                    let pos = env_knob_get(e, env, field);
                    assert_eq!(
                        engine_knob_value(e, knob_target_env(env, field)),
                        pos,
                        "env {env} field {field}"
                    );
                    let p = &(*e).engine.params.env_params[env as usize];
                    let id = env_knob_param(e, env, field);
                    assert_eq!(id, bass_synth_dsp::envelope::knob_param(env as usize, p, field));
                    for db in 0..2 {
                        let mut want = String::new();
                        bass_synth_dsp::envelope::knob_readout(env as usize, p, field, pos, db != 0, &mut want);
                        let n = env_knob_readout(e, env, field, pos, db);
                        assert_eq!(String::from_utf8((&(*e).text)[..n].to_vec()).unwrap(), want);
                    }
                }
            }
            engine_destroy(e);
        }
    }

    #[test]
    fn the_report_follows_the_engine() {
        unsafe {
            let e = engine_create(48_000.0);
            let h = hist_create();
            let (snap, ids) = report(e, h);
            assert_eq!(ids, param_ids(), "the first report names every param");
            assert_shows_engine(e, &snap);
            assert!(report(e, h).1.is_empty());
            assert_eq!(param_snap_index(4_000_000), -1);
            assert_eq!(param_snap_index(param_ids()[0]), SNAP_HEAD as i32);

            engine_set_param(e, 3, 123.0);
            let (snap, ids) = report(e, h);
            assert_eq!(ids, [3]);
            assert_eq!(shown(&snap, 3), 123.0);

            hist_push(h, e);
            engine_init_patch(e);
            let (snap, ids) = report(e, h);
            assert!(!ids.is_empty());
            assert!(ids.windows(2).all(|w| w[0] < w[1]));
            assert_shows_engine(e, &snap);
            assert_eq!((snap[H_UNDO], snap[H_REDO], snap[H_PRESET]), (1.0, 0.0, 0.0));

            assert_eq!(hist_undo(h, e), 1);
            let (snap, ids) = report(e, h);
            assert!(ids.contains(&3));
            assert_shows_engine(e, &snap);
            assert_eq!((snap[H_UNDO], snap[H_REDO], snap[H_SLOT]), (0.0, 1.0, 0.0));

            let locks = snap[H_LOCKS];
            hist_lock_toggle(h, 140);
            let (snap, ids) = report(e, h);
            assert!(ids.is_empty());
            assert_ne!(snap[H_LOCKS], locks);

            hist_destroy(h);
            engine_destroy(e);
        }
    }

    /// The page's order: worklet boot, the mixer's route syncs, a patch load, audio on, then a note.
    #[test]
    fn a_loaded_patch_stays_clean_through_the_reports() {
        use crate::history::{hist_set_clean, hist_slots_init};
        use crate::matrix::mix_route_moved;
        use crate::{
            engine_export_patch, engine_import_patch, engine_note_off, engine_note_on, engine_process,
            engine_refresh_telemetry,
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
            let (snap, _) = report(e, h);
            assert_shows_engine(e, &snap);
            assert_eq!(snap[H_DIRTY], 0.0, "boot");

            route_syncs(e);
            let (snap, ids) = report(e, h);
            assert!(ids.is_empty(), "the boot sound needs no route repair");
            assert_eq!(snap[H_DIRTY], 0.0, "boot after the mixer mounted");

            for (route, bal) in [(119, 2301), (139, 2302), (2404, 2300), (175, 2304)] {
                engine_set_param(e, route, 0.0);
                engine_set_param(e, bal, 0.5);
            }
            let n = engine_export_patch(e);
            engine_init_patch(e);
            assert_eq!(engine_import_patch(e, n), 1);
            hist_set_clean(h, e);
            report(e, h);
            route_syncs(e);
            let (snap, ids) = report(e, h);
            assert!(ids.is_empty(), "a loaded patch needs no route repair");
            assert_eq!(snap[H_DIRTY], 0.0, "loaded");
            assert_shows_engine(e, &snap);

            engine_refresh_telemetry(e);
            for _ in 0..8 {
                engine_process(e, 128);
            }
            assert_eq!(report(e, h).0[H_DIRTY], 0.0, "audio on");

            engine_note_on(e, 36, 0.9);
            for _ in 0..40 {
                engine_process(e, 128);
            }
            engine_note_off(e, 36);
            for _ in 0..40 {
                engine_process(e, 128);
            }
            let (snap, _) = report(e, h);
            assert_shows_engine(e, &snap);
            assert_eq!(snap[H_DIRTY], 0.0, "after a note");

            hist_destroy(h);
            engine_destroy(e);
        }
    }

    #[test]
    fn the_report_shows_only_what_the_engine_holds() {
        unsafe {
            let e = engine_create(48_000.0);
            let none = core::ptr::null();
            engine_set_param(e, 0, 0.2);
            report(e, none);

            crate::engine_param_at(e, 0, 0.9, f64::NAN);
            let (snap, ids) = report(e, none);
            assert!(
                ids.is_empty(),
                "a queued input is not shown before the engine applies it"
            );
            assert_eq!(shown(&snap, 0), 0.2);

            crate::engine_process(e, 128);
            let (snap, ids) = report(e, none);
            assert_eq!(ids, [0]);
            assert_eq!(shown(&snap, 0), 0.9);

            engine_set_param(e, 0, 99.0);
            let (snap, _) = report(e, none);
            assert_eq!(
                shown(&snap, 0),
                engine_get_param(e, 0),
                "the engine's clamp, not the input"
            );
            assert_shows_engine(e, &snap);
            engine_destroy(e);
        }
    }

    #[test]
    fn a_report_names_each_change_once() {
        unsafe {
            let e = engine_create(48_000.0);
            report(e, core::ptr::null());
            engine_set_param(e, 0, 0.2);
            engine_set_param(e, 3, 50.0);
            engine_set_param(e, 0, 0.3);
            assert_eq!(report(e, core::ptr::null()).1, [0, 3]);
            engine_set_param(e, 3, 50.0);
            assert!(report(e, core::ptr::null()).1.is_empty(), "set to what it was");
            engine_destroy(e);
        }
    }
}

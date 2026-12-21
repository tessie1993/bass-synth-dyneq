//! The engine's parameter state as one f32 buffer for the page: a fixed head, then the value of every param in
//! param table order (the rows of `engine_table_ptr(0)`, ascending id).
//!
//! The buffer belongs to the calling thread and is sized on the first call; later calls do not allocate.

use crate::history::{hist_depth, hist_dirty, hist_lock_at, hist_lock_count, hist_slot_active, HistHost};
use crate::WasmHost;
use bass_synth_dsp::history::param_ids;
use bass_synth_dsp::modulation::{NUM_LFOS, NUM_MOD_SLOTS};
use bass_synth_dsp::BassSynthEngine;
use std::cell::RefCell;

pub const SNAP_MAGIC: f32 = 21331.0;
/// Floats before the first param value.
pub const SNAP_HEAD: usize = 10;
pub const H_MAGIC: usize = 0;
pub const H_COUNT: usize = 1;
/// Changes whenever an LFO graph or a slot curve does.
pub const H_GRAPHS: usize = 2;
pub const H_UNDO: usize = 3;
pub const H_REDO: usize = 4;
pub const H_SLOT: usize = 5;
/// Changes whenever the set of locked params does.
pub const H_LOCKS: usize = 6;
/// The param waiting for a CC, or -1.
pub const H_LEARN: usize = 7;
pub const H_PRESET: usize = 8;
/// 1 when the sound differs from the loaded preset.
pub const H_DIRTY: usize = 9;

const BLOB_MAX: usize = 512;
const SEED: u32 = 0x811C_9DC5;
/// A NaN payload no param value carries.
const UNSENT: u32 = 0x7FC0_5EED;

thread_local! {
    static BUF: RefCell<Vec<f32>> = RefCell::new(vec![0.0; SNAP_HEAD + param_ids().len()]);
    /// The values last reported to the page (bit patterns no value has before the first) and the ids that changed.
    static SENT: RefCell<(Vec<f32>, Vec<u32>)> = RefCell::new((
        vec![f32::from_bits(UNSENT); param_ids().len()],
        Vec::with_capacity(param_ids().len()),
    ));
}

fn mix(h: u32, word: u32) -> u32 {
    let h = (h ^ word).wrapping_mul(0x9E37_79B1);
    h ^ (h >> 15)
}

/// 24 bits, so the value is exact as an f32.
fn fold(h: u32) -> f32 {
    ((h ^ (h >> 24)) & 0x00FF_FFFF) as f32
}

fn graphs_version(e: &BassSynthEngine) -> f32 {
    let mut buf = [0.0_f32; BLOB_MAX];
    let mut h = SEED;
    for k in 0..NUM_LFOS + 2 * NUM_MOD_SLOTS {
        let n = match k.checked_sub(NUM_LFOS) {
            None => e.lfo_graph_blob(k, &mut buf),
            Some(c) => e.mod_curve_blob(c >> 1, c & 1 == 1, &mut buf),
        };
        h = mix(h, n as u32);
        for v in &buf[..n] {
            h = mix(h, v.to_bits());
        }
    }
    fold(h)
}

thread_local! {
    static LAST_HEAD: RefCell<[f32; SNAP_HEAD]> = const { RefCell::new([f32::NAN; SNAP_HEAD]) };
}

fn fill_head(host: &WasmHost, hist: *const HistHost, check_dirty: bool, head: &mut [f32; SNAP_HEAD]) -> bool {
    let ids = param_ids();
    head[H_MAGIC] = SNAP_MAGIC;
    head[H_COUNT] = ids.len() as f32;
    head[H_GRAPHS] = graphs_version(&host.engine);
    if !hist.is_null() {
        head[H_UNDO] = unsafe { hist_depth(hist, 0) } as f32;
        head[H_REDO] = unsafe { hist_depth(hist, 1) } as f32;
        head[H_SLOT] = unsafe { hist_slot_active(hist) } as f32;
        let n = unsafe { hist_lock_count(hist) };
        let mut h = mix(SEED, n);
        for i in 0..n {
            h = mix(h, unsafe { hist_lock_at(hist, i) });
        }
        head[H_LOCKS] = fold(h);
        if check_dirty {
            head[H_DIRTY] = unsafe { hist_dirty(hist, host) } as f32;
        }
    }
    head[H_LEARN] = host.midi.learn_target().map_or(-1.0, |id| id as f32);
    head[H_PRESET] = host.engine.active_preset as f32;
    LAST_HEAD.with(|last| {
        let last = last.borrow();
        (0..SNAP_HEAD).any(|i| i != H_DIRTY && last[i].to_bits() != head[i].to_bits())
    })
}

/// Fills the snapshot buffer from the engine and `hist` (may be null: history fields read 0); returns its
/// length in floats.
#[no_mangle]
pub unsafe extern "C" fn engine_params_snapshot(ptr: *const WasmHost, hist: *const HistHost) -> usize {
    let host = &*ptr;
    let ids = param_ids();
    let mut head = [0.0_f32; SNAP_HEAD];
    fill_head(host, hist, true, &mut head);
    LAST_HEAD.with(|last| *last.borrow_mut() = head);
    BUF.with(|b| {
        let mut b = b.borrow_mut();
        let len = b.len();
        let (dst_head, dst_vals) = b.split_at_mut(SNAP_HEAD);
        dst_head.copy_from_slice(&head);
        for (dst, &id) in dst_vals.iter_mut().zip(ids) {
            *dst = host.engine.get_param(id);
        }
        len
    })
}

/// Like `engine_params_snapshot` followed by `engine_params_changed`, but skips `hist_dirty` and returns 0 when
/// no param value or snapshot header field changed since the last call (keeps idle AudioWorklet ticks allocation-free).
#[no_mangle]
pub unsafe extern "C" fn engine_params_snapshot_if_changed(ptr: *const WasmHost, hist: *const HistHost) -> usize {
    let host = &*ptr;
    let ids = param_ids();
    let mut head = [0.0_f32; SNAP_HEAD];
    let head_moved = fill_head(host, hist, false, &mut head);
    let params_moved = BUF.with(|b| {
        let mut b = b.borrow_mut();
        let (_, dst_vals) = b.split_at_mut(SNAP_HEAD);
        SENT.with(|s| {
            let (sent, changed) = &mut *s.borrow_mut();
            changed.clear();
            for (row, (dst, &id)) in dst_vals.iter_mut().zip(ids).enumerate() {
                let v = host.engine.get_param(id);
                *dst = v;
                if sent[row].to_bits() != v.to_bits() {
                    sent[row] = v;
                    changed.push(id);
                }
            }
            !changed.is_empty()
        })
    });
    if !head_moved && !params_moved {
        return 0;
    }
    if !hist.is_null() {
        head[H_DIRTY] = hist_dirty(hist, ptr) as f32;
    }
    LAST_HEAD.with(|last| *last.borrow_mut() = head);
    BUF.with(|b| {
        let mut b = b.borrow_mut();
        b[..SNAP_HEAD].copy_from_slice(&head);
        b.len()
    })
}

#[no_mangle]
pub extern "C" fn engine_params_snapshot_ptr(_ptr: *const WasmHost) -> *const f32 {
    BUF.with(|b| b.borrow().as_ptr())
}

/// After `engine_params_snapshot`: the ids whose value differs from the snapshot this was last called after (every
/// id the first time), ascending, at `engine_params_changed_ptr`; returns the count. The page draws these.
#[no_mangle]
pub extern "C" fn engine_params_changed(_ptr: *const WasmHost) -> usize {
    let ids = param_ids();
    BUF.with(|b| {
        let b = b.borrow();
        SENT.with(|s| {
            let (sent, changed) = &mut *s.borrow_mut();
            changed.clear();
            for (row, &id) in ids.iter().enumerate() {
                let v = b[SNAP_HEAD + row];
                if sent[row].to_bits() != v.to_bits() {
                    sent[row] = v;
                    changed.push(id);
                }
            }
            changed.len()
        })
    })
}

#[no_mangle]
pub extern "C" fn engine_params_changed_len() -> usize {
    SENT.with(|s| s.borrow().1.len())
}

#[no_mangle]
pub extern "C" fn engine_params_changed_ptr(_ptr: *const WasmHost) -> *const u32 {
    SENT.with(|s| s.borrow().1.as_ptr())
}

#[no_mangle]
pub extern "C" fn ui_snap_head() -> usize {
    SNAP_HEAD
}

/// Index of param `id`'s value in a snapshot, -1 for an unknown id.
#[no_mangle]
pub extern "C" fn param_snap_index(id: u32) -> i32 {
    param_ids()
        .binary_search(&id)
        .map_or(-1, |row| (SNAP_HEAD + row) as i32)
}

/// Names of the head fields, for the page's SNAP table.
pub const HEAD_FIELDS: [(&str, usize); 8] = [
    ("GRAPHS", H_GRAPHS),
    ("UNDO", H_UNDO),
    ("REDO", H_REDO),
    ("SLOT", H_SLOT),
    ("LOCKS", H_LOCKS),
    ("LEARN", H_LEARN),
    ("PRESET", H_PRESET),
    ("DIRTY", H_DIRTY),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::{hist_create, hist_destroy, hist_lock_toggle, hist_push, hist_slot_store, hist_undo};
    use crate::midi::midi_learn_start;
    use crate::{engine_create, engine_destroy, engine_get_param, engine_init_patch, engine_set_param};

    const STEPPED: [f32; 16] = [
        1.0, 4.0, 4.0, 4.0, 0.0, 0.0, 0.0, 0.25, 1.0, 0.0, 0.75, 0.25, 0.0, 1.0, 0.0, 0.0,
    ];

    const BENT: [f32; 16] = [
        1.0, 20.0, 30.0, 0.0, 0.0, 0.0, 3.0, 0.0, 0.0, 0.0, 0.5, 0.9, 0.0, 1.0, 1.0, 0.0,
    ];

    unsafe fn take(e: *const WasmHost, h: *const HistHost) -> Vec<f32> {
        let n = engine_params_snapshot(e, h);
        core::slice::from_raw_parts(engine_params_snapshot_ptr(e), n).to_vec()
    }

    unsafe fn assert_matches_engine(e: *const WasmHost, snap: &[f32]) {
        let ids = param_ids();
        assert_eq!(snap.len(), SNAP_HEAD + ids.len());
        assert_eq!((snap[H_MAGIC], snap[H_COUNT]), (SNAP_MAGIC, ids.len() as f32));
        for (row, &id) in ids.iter().enumerate() {
            assert_eq!(
                snap[SNAP_HEAD + row].to_bits(),
                engine_get_param(e, id).to_bits(),
                "param {id}"
            );
        }
    }

    #[test]
    fn rows_follow_the_param_table() {
        let table = bass_synth_dsp::param_meta::param_table();
        let ids: Vec<u32> = table.iter().map(|m| m.id).collect();
        assert_eq!(ids, param_ids());
        assert!(ids.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn the_snapshot_is_the_engine_after_sets_a_preset_and_undo() {
        unsafe {
            let e = engine_create(48_000.0);
            let h = hist_create();
            let first = take(e, h);
            assert_matches_engine(e, &first);
            assert_eq!(
                (first[H_UNDO], first[H_REDO], first[H_SLOT], first[H_LEARN]),
                (0.0, 0.0, 0.0, -1.0)
            );
            assert_eq!(take(e, h), first);

            engine_set_param(e, 0, 0.2);
            engine_set_param(e, 3, 123.0);
            hist_push(h, e);
            engine_init_patch(e);
            let loaded = take(e, h);
            assert_matches_engine(e, &loaded);
            assert_eq!((loaded[H_UNDO], loaded[H_REDO], loaded[H_PRESET]), (1.0, 0.0, 0.0));

            assert_eq!(hist_undo(h, e), 1);
            let undone = take(e, h);
            assert_matches_engine(e, &undone);
            assert_eq!((undone[H_UNDO], undone[H_REDO]), (0.0, 1.0));
            assert_eq!(engine_get_param(e, 3), 123.0);

            hist_slot_store(h, e, 5);
            midi_learn_start(e, 182);
            let s = take(e, h);
            assert_eq!((s[H_SLOT], s[H_LEARN]), (5.0, 182.0));

            let bare = take(e, core::ptr::null());
            assert_matches_engine(e, &bare);
            assert_eq!(
                (bare[H_UNDO], bare[H_REDO], bare[H_SLOT], bare[H_LOCKS]),
                (0.0, 0.0, 0.0, 0.0)
            );

            hist_destroy(h);
            engine_destroy(e);
        }
    }

    #[test]
    fn graph_and_lock_versions_move_only_with_their_data() {
        unsafe {
            let e = engine_create(48_000.0);
            let h = hist_create();
            let a = take(e, h);
            engine_set_param(e, 0, 0.3);
            let b = take(e, h);
            assert_eq!((a[H_GRAPHS], a[H_LOCKS]), (b[H_GRAPHS], b[H_LOCKS]));

            assert!((*e).engine.set_lfo_graph_blob(2, &STEPPED));
            let c = take(e, h);
            assert_ne!(c[H_GRAPHS], b[H_GRAPHS]);
            assert_eq!(c[H_LOCKS], b[H_LOCKS]);

            assert!((*e).engine.set_mod_curve_blob(5, true, &BENT));
            let d = take(e, h);
            assert_ne!(d[H_GRAPHS], c[H_GRAPHS]);

            assert_eq!(hist_lock_toggle(h, 140), 1);
            let f = take(e, h);
            assert_ne!(f[H_LOCKS], d[H_LOCKS]);
            assert_eq!(f[H_GRAPHS], d[H_GRAPHS]);
            assert_eq!(hist_lock_toggle(h, 140), 0);
            assert_eq!(take(e, h)[H_LOCKS], d[H_LOCKS]);
            for v in [a[H_GRAPHS], c[H_GRAPHS], f[H_LOCKS]] {
                assert!(v >= 0.0 && v < 16_777_216.0 && v.fract() == 0.0);
            }

            hist_destroy(h);
            engine_destroy(e);
        }
    }

    #[test]
    fn the_head_says_whether_the_loaded_preset_was_edited() {
        unsafe {
            let e = engine_create(48_000.0);
            let h = hist_create();
            assert_eq!(take(e, h)[H_DIRTY], 0.0);
            crate::history::hist_init_patch(h, e);
            crate::history::hist_set_clean(h, e);
            assert_eq!(take(e, h)[H_DIRTY], 0.0);
            engine_set_param(e, 3, 321.0);
            assert_eq!(take(e, h)[H_DIRTY], 1.0);
            assert_eq!(take(e, core::ptr::null())[H_DIRTY], 0.0);
            hist_undo(h, e);
            assert_eq!(take(e, h)[H_DIRTY], 0.0);

            hist_destroy(h);
            engine_destroy(e);
        }
    }
}

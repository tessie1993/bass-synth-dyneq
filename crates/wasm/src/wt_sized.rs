//! Wavetables kept at their own frame count. The page builds the pyramid on its own instance
//! (`wt_build_*`, off the audio thread), then hands it to the worklet engine in slices
//! (`engine_wt_sized_*`): begin allocates the slot's pyramid, each slice is a bounded copy, commit
//! makes it the slot's content and the oscillators playing that slot crossfade to it.
//!
//! Safety: `b` must come from `wt_build_new` and not be freed; `ptr` is the engine host.

use super::WasmHost;
use bass_synth_dsp::wavetable::{SizedTable, WT_MAX_FRAMES};

/// Longest source a build takes: 256 frames of the longest cycle an import cuts (9999 samples).
const BUILD_MAX: usize = WT_MAX_FRAMES * 9999;

pub struct WtBuild {
    input: Vec<f32>,
    table: Option<SizedTable>,
}

#[no_mangle]
pub extern "C" fn wt_build_new() -> *mut WtBuild {
    Box::into_raw(Box::new(WtBuild {
        input: Vec::new(),
        table: None,
    }))
}

#[no_mangle]
pub unsafe extern "C" fn wt_build_free(b: *mut WtBuild) {
    if !b.is_null() {
        drop(Box::from_raw(b));
    }
}

/// Source buffer of `len` floats (`frames x cycle`); null past `BUILD_MAX`.
#[no_mangle]
pub unsafe extern "C" fn wt_build_input(b: *mut WtBuild, len: usize) -> *mut f32 {
    let w = &mut *b;
    if len > BUILD_MAX {
        return core::ptr::null_mut();
    }
    w.table = None;
    w.input = vec![0.0; len];
    w.input.as_mut_ptr()
}

/// Builds the pyramid of the source, filled to 256 frames by `morph` (`WT_MORPH_*`) when that
/// applies; returns the frames it holds (0 when the source holds no cycle).
#[no_mangle]
pub unsafe extern "C" fn wt_build_run(b: *mut WtBuild, frames: u32, cycle: u32, morph: u32) -> u32 {
    let w = &mut *b;
    w.table = SizedTable::build(&w.input, frames as usize, cycle as usize, morph);
    w.input = Vec::new();
    w.table.as_ref().map_or(0, |t| t.frames as u32)
}

/// The morph the built table took (0 none: one frame, a full table or no morph asked).
#[no_mangle]
pub unsafe extern "C" fn wt_build_morph(b: *const WtBuild) -> u32 {
    let w = &*b;
    w.table.as_ref().map_or(0, |t| t.morph)
}

/// Frames of the source the built table was made from.
#[no_mangle]
pub unsafe extern "C" fn wt_build_real(b: *const WtBuild) -> u32 {
    let w = &*b;
    w.table.as_ref().map_or(0, |t| t.real as u32)
}

#[no_mangle]
pub unsafe extern "C" fn wt_build_harm(b: *const WtBuild) -> u32 {
    let w = &*b;
    w.table.as_ref().map_or(0, |t| t.harm as u32)
}

#[no_mangle]
pub unsafe extern "C" fn wt_build_data_ptr(b: *const WtBuild) -> *const i16 {
    let w = &*b;
    w.table.as_ref().map_or(core::ptr::null(), |t| t.data.as_ptr())
}

#[no_mangle]
pub unsafe extern "C" fn wt_build_data_len(b: *const WtBuild) -> usize {
    let w = &*b;
    w.table.as_ref().map_or(0, |t| t.data.len())
}

#[no_mangle]
pub unsafe extern "C" fn wt_build_scale_ptr(b: *const WtBuild) -> *const f32 {
    let w = &*b;
    w.table.as_ref().map_or(core::ptr::null(), |t| t.scale.as_ptr())
}

#[no_mangle]
pub unsafe extern "C" fn wt_build_scale_len(b: *const WtBuild) -> usize {
    let w = &*b;
    w.table.as_ref().map_or(0, |t| t.scale.len())
}

/// Starts a table for user slot `slot` (0 the User bank, 1 + osc the content slot of OSC A/B/C)
/// as `wt_build_run`, `wt_build_harm`, `wt_build_morph` and `wt_build_real` describe it:
/// 1 ok, 0 over the engine's budget for such tables, 2 invalid.
#[no_mangle]
pub unsafe extern "C" fn engine_wt_sized_begin(
    ptr: *mut WasmHost,
    slot: u32,
    frames: u32,
    harm: u32,
    morph: u32,
    real: u32,
) -> u32 {
    let host = &mut *ptr;
    host.engine
        .wt_lib
        .sized_begin(slot as usize, frames as usize, harm as usize, morph, real as usize)
}

/// Samples in the arriving pyramid.
#[no_mangle]
pub unsafe extern "C" fn engine_wt_sized_len(ptr: *mut WasmHost) -> usize {
    let host = &*ptr;
    host.engine.wt_lib.sized_len()
}

/// Where the page writes samples `at..at + n` of the arriving pyramid; null out of range.
#[no_mangle]
pub unsafe extern "C" fn engine_wt_sized_at(ptr: *mut WasmHost, at: usize, n: usize) -> *mut i16 {
    let host = &mut *ptr;
    host.engine
        .wt_lib
        .sized_data(at, n)
        .map_or(core::ptr::null_mut(), |d| d.as_mut_ptr())
}

/// The call a slice rides on: 1 when samples `at..at + n` exist.
#[no_mangle]
pub unsafe extern "C" fn engine_wt_sized_written(ptr: *mut WasmHost, at: usize, n: usize) -> u32 {
    let host = &*ptr;
    at.checked_add(n)
        .is_some_and(|end| end <= host.engine.wt_lib.sized_len()) as u32
}

/// The step values (`n` floats in the ext PCM buffer); 1 when they fit the arriving pyramid.
#[no_mangle]
pub unsafe extern "C" fn engine_wt_sized_scales(ptr: *mut WasmHost, n: usize) -> u32 {
    let host = &mut *ptr;
    let n = n.min(host.ext_pcm.len());
    host.engine.wt_lib.sized_scales(&host.ext_pcm[..n]) as u32
}

/// 1 when the arriving table became its slot's content.
#[no_mangle]
pub unsafe extern "C" fn engine_wt_sized_commit(ptr: *mut WasmHost) -> u32 {
    let host = &mut *ptr;
    host.engine.wt_lib.sized_commit() as u32
}

/// Frames of wavetable bank `bank` as it plays now.
#[no_mangle]
pub unsafe extern "C" fn engine_wt_frames(ptr: *mut WasmHost, bank: u32) -> u32 {
    let host = &*ptr;
    host.engine.wavetable_frames(bank as usize) as u32
}

/// The `WT_MORPH_*` that filled wavetable bank `bank` as it plays now (0 none).
#[no_mangle]
pub unsafe extern "C" fn engine_wt_morph(ptr: *mut WasmHost, bank: u32) -> u32 {
    let host = &*ptr;
    host.engine.wt_lib.morph(bank as usize)
}

/// Frames wavetable bank `bank` was made from (fewer than it plays when a morph filled it).
#[no_mangle]
pub unsafe extern "C" fn engine_wt_real_frames(ptr: *mut WasmHost, bank: u32) -> u32 {
    let host = &*ptr;
    host.engine.wt_lib.real_frames(bank as usize) as u32
}

//! Wavetables kept at their own frame count. The page builds the table on its own instance and
//! its transfer plan hands out one message at a time (`wt_build_*`); the worklet applies each
//! message (`engine_wt_transfer_*`), checks it against the transfer it expects and answers. The page
//! passes the answer back to the plan. Slicing, order and completeness live in
//! `bass_synth_dsp::wavetable::transfer`; JS only carries bytes.
//!
//! Safety: `b` must come from `wt_build_new` and not be freed; `ptr` is the engine host.

use super::WasmHost;
use bass_synth_dsp::osc_view::WTE_CYCLE;
use bass_synth_dsp::wavetable::{
    transfer_reason, view_frames, SizedTable, TransferPlan, VIEW_MAX, WT_MAX_FRAMES, WT_MORPH_NONE,
};

/// Longest source a build takes: 256 frames of the longest cycle an import cuts (9999 samples).
const BUILD_MAX: usize = WT_MAX_FRAMES * 9999;

pub struct WtBuild {
    input: Vec<f32>,
    plan: Option<TransferPlan>,
    msg: Vec<u8>,
}

#[no_mangle]
pub extern "C" fn wt_build_new() -> *mut WtBuild {
    Box::into_raw(Box::new(WtBuild {
        input: Vec::new(),
        plan: None,
        msg: Vec::new(),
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
    w.plan = None;
    w.input = vec![0.0; len];
    w.input.as_mut_ptr()
}

/// Builds the table for the content slot of oscillator `osc` (user slot 1 + osc), filled to 256
/// frames by `morph` (`WT_MORPH_*`) when that applies, and starts its transfer; returns its frames
/// (0 when the source holds no whole cycle).
#[no_mangle]
pub unsafe extern "C" fn wt_build_run(b: *mut WtBuild, osc: u32, frames: u32, cycle: u32, morph: u32) -> u32 {
    let w = &mut *b;
    let table = SizedTable::build(&w.input, frames as usize, cycle as usize, morph);
    w.input = Vec::new();
    let slot = 1 + osc.min(2) as usize;
    w.plan = table.map(|t| TransferPlan::new(t, slot));
    w.plan.as_ref().map_or(0, |p| p.frames() as u32)
}

/// Builds the table the wavetable editor (`wt_edit`) makes, at its own frame count, for the user slot (slot 0)
/// and starts its transfer; returns its frames.
#[no_mangle]
pub unsafe extern "C" fn wt_build_edit(b: *mut WtBuild) -> u32 {
    let w = &mut *b;
    let mut pcm = vec![0.0_f32; WT_MAX_FRAMES * WTE_CYCLE];
    let frames = crate::wt_edit::with(|e| e.table(&mut pcm));
    let table = SizedTable::build(&pcm, frames, WTE_CYCLE, WT_MORPH_NONE);
    w.plan = table.map(|t| TransferPlan::new(t, 0));
    w.plan.as_ref().map_or(0, |p| p.frames() as u32)
}

/// Bytes of the next message to post to the worklet (at `wt_build_msg_ptr`); 0 when there is none.
#[no_mangle]
pub unsafe extern "C" fn wt_build_next(b: *mut WtBuild) -> usize {
    let w = &mut *b;
    let Some(p) = w.plan.as_mut() else {
        return 0;
    };
    if p.next(&mut w.msg) {
        w.msg.len()
    } else {
        0
    }
}

/// The morph the built table took (0 none: one frame, a full table or no morph asked).
#[no_mangle]
pub unsafe extern "C" fn wt_build_morph(b: *const WtBuild) -> u32 {
    let w = &*b;
    w.plan.as_ref().map_or(0, |p| p.morph())
}

/// Frames of the source the built table was made from.
#[no_mangle]
pub unsafe extern "C" fn wt_build_real(b: *const WtBuild) -> u32 {
    let w = &*b;
    w.plan.as_ref().map_or(0, |p| p.real() as u32)
}

#[no_mangle]
pub unsafe extern "C" fn wt_build_msg_ptr(b: *const WtBuild) -> *const u8 {
    let w = &*b;
    w.msg.as_ptr()
}

/// The worklet's answer to the last message.
#[no_mangle]
pub unsafe extern "C" fn wt_build_ack(b: *mut WtBuild, code: u32) {
    let w = &mut *b;
    if let Some(p) = w.plan.as_mut() {
        p.ack(code);
    }
}

/// 2 once the table plays, 0 while it travels (or without a table), else the refusal.
#[no_mangle]
pub unsafe extern "C" fn wt_build_result(b: *const WtBuild) -> u32 {
    let w = &*b;
    w.plan.as_ref().map_or(0, |p| p.result())
}

/// UTF-8 reason of a result for the page to show (empty when it played).
#[no_mangle]
pub extern "C" fn wt_build_reason_ptr(code: u32) -> *const u8 {
    transfer_reason(code).as_ptr()
}

#[no_mangle]
pub extern "C" fn wt_build_reason_len(code: u32) -> usize {
    transfer_reason(code).len()
}

/// Where the worklet puts a message of `len` bytes; null when it is too long (apply then refuses).
#[no_mangle]
pub unsafe extern "C" fn engine_wt_transfer_buf(ptr: *mut WasmHost, len: usize) -> *mut u8 {
    let host = &mut *ptr;
    host.engine
        .wt_lib
        .transfer_buf(len)
        .map_or(core::ptr::null_mut(), |d| d.as_mut_ptr())
}

/// Applies the message; the answer goes back to `wt_build_ack`.
#[no_mangle]
pub unsafe extern "C" fn engine_wt_transfer_apply(ptr: *mut WasmHost) -> u32 {
    let host = &mut *ptr;
    host.engine.wt_lib.transfer_apply()
}

/// What the wavetable view of bank `bank` at position `pos` draws, into the ext PCM buffer: frame
/// count, current frame, then the frames to draw, ascending. Returns how many floats it wrote.
#[no_mangle]
pub unsafe extern "C" fn engine_wt_view(ptr: *mut WasmHost, bank: u32, pos: f32) -> usize {
    let host = &mut *ptr;
    let frames = host.engine.wavetable_frames(bank as usize);
    let mut list = [0usize; VIEW_MAX];
    let (cur, n) = view_frames(frames, pos, &mut list);
    let out = &mut host.ext_pcm[..2 + n];
    out[0] = frames as f32;
    out[1] = cur as f32;
    for (o, &f) in out[2..].iter_mut().zip(&list[..n]) {
        *o = f as f32;
    }
    2 + n
}

/// The `WT_MORPH_*` that filled wavetable bank `bank` as it plays now (0 none).
#[no_mangle]
pub unsafe extern "C" fn engine_wt_morph(ptr: *mut WasmHost, bank: u32) -> u32 {
    let host = &*ptr;
    host.engine.wt_lib.morph(bank as usize)
}

/// Harmonic levels (loudest 1) of frame `frame` of wavetable bank `bank` as it plays now: harmonics
/// 1..=`n` (at most `WT_HARMONICS`) into the ext PCM buffer; returns how many.
#[no_mangle]
pub unsafe extern "C" fn engine_wt_harmonics(ptr: *mut WasmHost, bank: u32, frame: u32, n: u32) -> usize {
    let host = &mut *ptr;
    let n = (n as usize).min(crate::WT_HARMONICS);
    host.engine
        .wavetable_harmonics(bank as usize, frame as usize, &mut host.ext_pcm[..n]);
    n
}

/// Frames wavetable bank `bank` was made from (fewer than it plays when a morph filled it).
#[no_mangle]
pub unsafe extern "C" fn engine_wt_real_frames(ptr: *mut WasmHost, bank: u32) -> u32 {
    let host = &*ptr;
    host.engine.wt_lib.real_frames(bank as usize) as u32
}

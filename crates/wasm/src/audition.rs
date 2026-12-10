//! Browser audition of a content item: the shell sends the recording, the engine decides the rest.

use crate::{WasmHost, WT_TABLE_LEN};

/// Sizes the preview for the audition of a `frames`-long recording at `rate`; returns the frames kept.
#[no_mangle]
pub unsafe extern "C" fn engine_audition_load(ptr: *mut WasmHost, frames: u32, rate: f32) -> u32 {
    let p = &mut (*ptr).engine.preview;
    if p.load_audition(frames as usize, rate) {
        bass_synth_dsp::preview::audition_frames(frames as usize, rate) as u32
    } else {
        0
    }
}

/// Loads a short note of the wavetable in the ext PCM buffer as the audition; returns its frames.
#[no_mangle]
pub unsafe extern "C" fn engine_audition_wavetable(ptr: *mut WasmHost) -> u32 {
    let host = &mut *ptr;
    host.engine
        .preview
        .load_wavetable_audition(&host.ext_pcm[..WT_TABLE_LEN]) as u32
}

#[no_mangle]
pub unsafe extern "C" fn engine_audition_peak(ptr: *mut WasmHost) -> f32 {
    (*ptr).engine.preview.peak()
}

#[no_mangle]
pub unsafe extern "C" fn engine_audition_seconds(ptr: *mut WasmHost) -> f32 {
    (*ptr).engine.preview.seconds()
}

/// Plays the loaded audition once from its start.
#[no_mangle]
pub unsafe extern "C" fn engine_audition_start(ptr: *mut WasmHost) {
    (*ptr).engine.preview.start_audition();
}

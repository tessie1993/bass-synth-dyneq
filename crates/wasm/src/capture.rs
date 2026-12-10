//! Recording capture exports: the audio callback's output is collected by the engine and read out
//! in chunks by whichever thread runs `engine_process`.
//!
//! Safety: `ptr` must be a pointer returned by `engine_create` and not yet destroyed.

use crate::WasmHost;

#[no_mangle]
pub unsafe extern "C" fn capture_start(ptr: *mut WasmHost) {
    (*ptr).capture.start();
}

/// Starts a bounce take: the pattern plays from its start for `bars` bars, then stops, and the take
/// ends by itself `tail_bars` bars later. Returns its length in frames.
#[no_mangle]
pub unsafe extern "C" fn capture_bounce(ptr: *mut WasmHost, bars: f64, tail_bars: f64) -> f64 {
    let host = &mut *ptr;
    host.engine.start_bounce(&mut host.capture, bars, tail_bars) as f64
}

/// 1 while a take is running: a bounce take ends by itself.
#[no_mangle]
pub unsafe extern "C" fn capture_active(ptr: *const WasmHost) -> u32 {
    (*ptr).capture.is_active() as u32
}

/// Ends the take; one more `capture_take` hands out what is left.
#[no_mangle]
pub unsafe extern "C" fn capture_stop(ptr: *mut WasmHost) {
    (*ptr).capture.stop();
}

/// Frames now readable at `capture_ptr` (a whole chunk, or the rest after `capture_stop`); 0 when none is due.
#[no_mangle]
pub unsafe extern "C" fn capture_take(ptr: *mut WasmHost) -> usize {
    (*ptr).capture.take()
}

#[no_mangle]
pub unsafe extern "C" fn capture_ptr(ptr: *const WasmHost, ch: u32) -> *const f32 {
    let c = &(*ptr).capture;
    if ch == 0 {
        c.left().as_ptr()
    } else {
        c.right().as_ptr()
    }
}

/// Frames lost since `capture_start` because chunks were not taken in time.
#[no_mangle]
pub unsafe extern "C" fn capture_dropped(ptr: *const WasmHost) -> f64 {
    (*ptr).capture.dropped() as f64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{engine_create, engine_destroy, engine_note_on, engine_out_l_ptr, engine_out_r_ptr, engine_process};

    #[test]
    fn a_take_is_exactly_what_the_audio_callback_rendered() {
        unsafe {
            let h = engine_create(48_000.0);
            engine_note_on(h, 40, 0.9);
            engine_process(h, 128);
            assert_eq!(capture_take(h), 0);
            capture_start(h);
            let (mut want_l, mut want_r) = (Vec::new(), Vec::new());
            let (mut got_l, mut got_r) = (Vec::new(), Vec::new());
            let drain = |h: *mut WasmHost, l: &mut Vec<f32>, r: &mut Vec<f32>| {
                let n = capture_take(h);
                l.extend_from_slice(core::slice::from_raw_parts(capture_ptr(h, 0), n));
                r.extend_from_slice(core::slice::from_raw_parts(capture_ptr(h, 1), n));
                n
            };
            let blocks = 2 * 48_000 / 128 + 3;
            for _ in 0..blocks {
                engine_process(h, 128);
                want_l.extend_from_slice(core::slice::from_raw_parts(engine_out_l_ptr(h), 128));
                want_r.extend_from_slice(core::slice::from_raw_parts(engine_out_r_ptr(h), 128));
                let n = drain(h, &mut got_l, &mut got_r);
                assert!(n == 0 || n == bass_synth_dsp::capture::CHUNK_FRAMES);
            }
            capture_stop(h);
            engine_process(h, 128);
            assert!(drain(h, &mut got_l, &mut got_r) > 0);
            assert_eq!(drain(h, &mut got_l, &mut got_r), 0);
            assert_eq!(got_l.len(), blocks * 128);
            assert!(got_l == want_l && got_r == want_r);
            assert!(got_l.iter().any(|v| v.abs() > 0.01));
            assert_eq!(capture_dropped(h), 0.0);
            engine_destroy(h);
        }
    }
}

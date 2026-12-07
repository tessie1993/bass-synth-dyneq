//! Parameters the engine changed by itself while processing, for the host to mirror and show.

use crate::WasmHost;

/// The next parameter id the engine changed on its own since the last call, or -1 when there is none.
/// The host reads the new value with `engine_get_param`.
#[no_mangle]
pub unsafe extern "C" fn engine_param_notice(ptr: *mut WasmHost) -> i32 {
    (*ptr).engine.notices.take().map_or(-1, |id| id as i32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{engine_create, engine_destroy, engine_get_param, engine_process, engine_set_param};

    #[test]
    fn a_finished_one_shot_clip_is_reported_once() {
        unsafe {
            let e = engine_create(48_000.0);
            engine_set_param(e, 1933, bass_synth_dsp::clip::MODE_ONE_SHOT as f32);
            engine_set_param(e, 1, 240.0);
            engine_set_param(e, 8, 1.0);
            engine_process(e, 512);
            assert_eq!(engine_param_notice(e), -1);
            for _ in 0..600 {
                engine_process(e, 512);
            }
            assert_eq!(engine_get_param(e, 8), 0.0);
            assert_eq!(engine_param_notice(e), 8);
            assert_eq!(engine_param_notice(e), -1);
            engine_destroy(e);
        }
    }
}

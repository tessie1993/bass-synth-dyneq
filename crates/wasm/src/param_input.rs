//! Buttons, steppers and menus of a param: the engine works out the value (`params.rs`) and applies it at its sample.

use crate::WasmHost;

/// On/off button of param `id` at page time `event_ms`; 0 when `id` is not a param.
#[no_mangle]
pub unsafe extern "C" fn engine_param_toggle(ptr: *mut WasmHost, id: u32, event_ms: f64) -> u32 {
    (*ptr).engine.param_toggle(id, event_ms) as u32
}

/// Stepper of param `id` one step in the sign of `dir` at page time `event_ms`; 0 when nothing moves.
#[no_mangle]
pub unsafe extern "C" fn engine_param_step(ptr: *mut WasmHost, id: u32, dir: f32, event_ms: f64) -> u32 {
    (*ptr).engine.param_step(id, dir, event_ms) as u32
}

/// Menu entry `index` of param `id` at page time `event_ms`; 0 when there is no such entry.
#[no_mangle]
pub unsafe extern "C" fn engine_param_pick(ptr: *mut WasmHost, id: u32, index: u32, event_ms: f64) -> u32 {
    (*ptr).engine.param_pick(id, index, event_ms) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn param_inputs_reach_the_engine() {
        let ptr = crate::engine_create(48_000.0);
        let m = bass_synth_dsp::param_meta::param_table()
            .into_iter()
            .find(|m| m.kind == bass_synth_dsp::param_meta::Kind::Enum && m.max - m.min >= 2.0)
            .unwrap();
        unsafe {
            assert_eq!(engine_param_pick(ptr, m.id, 1, 0.0), 1);
            assert_eq!(engine_param_step(ptr, m.id, 1.0, 0.0), 1);
            assert_eq!(engine_param_toggle(ptr, m.id, 0.0), 1);
            assert_eq!(engine_param_pick(ptr, 99_999, 0, 0.0), 0);
            assert_eq!(engine_param_step(ptr, 99_999, 1.0, 0.0), 0);
            assert_eq!(engine_param_toggle(ptr, 99_999, 0.0), 0);
            (*ptr).engine.flush_inputs(&mut []);
            let flip = if m.min + 2.0 > (m.min + m.max) * 0.5 {
                m.min
            } else {
                m.max
            };
            assert_eq!((*ptr).engine.params.value(m.id), flip);
            crate::engine_destroy(ptr);
        }
    }
}

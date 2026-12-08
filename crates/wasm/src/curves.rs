//! Curve editors: the VELO and NOTE response curves and a matrix row's custom curve
//! (crates/dsp/src/curve_edit.rs, key_curves.rs). Targets: 0 VELO, 1 NOTE, 2 + 2 x row + (1 for the aux curve).

use crate::{write_text, WasmHost};

/// A pointer event on curve editor `target`: `kind` 0 down, 1 move, 2 up, 3 double click, 4 Init Graph; pixel
/// position on a `w` x `h` canvas; `flags` 1 bend every segment (Alt), 2 touch. -1 nothing taken, 0 unchanged,
/// 1 the curve changed.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn engine_curve_gesture(
    ptr: *mut WasmHost,
    target: u32,
    kind: u32,
    px: f32,
    py: f32,
    w: f32,
    h: f32,
    flags: u32,
) -> i32 {
    (*ptr).engine.curve_gesture(target as usize, kind, px, py, w, h, flags)
}

/// What curve editor `target` draws on a `w` x `h` canvas into the ext buffer (`CurveEdit::view`); returns the
/// length.
#[no_mangle]
pub unsafe extern "C" fn engine_curve_view(ptr: *mut WasmHost, target: u32, w: f32, h: f32) -> usize {
    let host = &mut *ptr;
    host.engine.curve_view(target as usize, w, h, &mut host.ext_pcm)
}

/// Sets field `field` (0 on, 1 rise, 2 fall, 3 link, 4 delay, 5 delay sync) of a matrix row curve from knob
/// position `pos` (0..1). Returns 0 when refused.
#[no_mangle]
pub unsafe extern "C" fn engine_curve_field_set(ptr: *mut WasmHost, target: u32, field: u32, pos: f32) -> u32 {
    (*ptr).engine.curve_field_set(target as usize, field as usize, pos) as u32
}

/// The fields of a matrix row curve into the ext buffer as [value, knob position] pairs; returns the length.
#[no_mangle]
pub unsafe extern "C" fn engine_curve_fields(ptr: *mut WasmHost, target: u32) -> usize {
    let host = &mut *ptr;
    host.engine.curve_fields(target as usize, &mut host.ext_pcm)
}

/// Readout of a matrix row curve field into the text buffer; returns its length.
#[no_mangle]
pub unsafe extern "C" fn engine_curve_field_text(ptr: *mut WasmHost, target: u32, field: u32) -> usize {
    let host = &mut *ptr;
    let t = host.engine.curve_field_text(target as usize, field as usize);
    write_text(host, &t)
}

/// VELO legato: the velocity source glides over the portamento time on overlapping mono notes.
#[no_mangle]
pub unsafe extern "C" fn engine_velo_legato_set(ptr: *mut WasmHost, on: u32) {
    (*ptr).engine.set_velo_legato(on != 0)
}

#[no_mangle]
pub unsafe extern "C" fn engine_velo_legato(ptr: *const WasmHost) -> u32 {
    (*ptr).engine.velo_legato() as u32
}

/// Matrix row `slot`'s source (`aux` 0) or aux (1) curve as an editor target.
#[no_mangle]
pub extern "C" fn engine_curve_target_of_row(slot: u32, aux: u32) -> u32 {
    (bass_synth_dsp::key_curves::TARGET_MOD_BASE as u32) + 2 * slot + (aux != 0) as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{engine_create, engine_destroy};

    #[test]
    fn a_velo_curve_is_drawn_and_read_back_through_the_exports() {
        unsafe {
            let e = engine_create(48_000.0);
            assert_eq!(engine_curve_gesture(e, 0, 3, 56.0, 20.0, 112.0, 112.0, 0), 1);
            let n = engine_curve_view(e, 0, 112.0, 112.0);
            assert!(n > 0);
            let host = &*e;
            assert_eq!(host.ext_pcm[1], 3.0, "three points");
            assert_eq!(
                engine_curve_gesture(e, 0, 4, 0.0, 0.0, 112.0, 112.0, 0),
                1,
                "Init Graph"
            );
            engine_velo_legato_set(e, 1);
            assert_eq!(engine_velo_legato(e), 1);
            let t = engine_curve_target_of_row(2, 1);
            assert_eq!(engine_curve_field_set(e, t, 1, 0.5), 1);
            assert_eq!(engine_curve_fields(e, t), 12);
            assert!(engine_curve_field_text(e, t, 1) > 0);
            assert_eq!(engine_curve_field_set(e, 0, 1, 0.5), 0);
            engine_destroy(e);
        }
    }
}

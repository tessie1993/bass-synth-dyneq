//! The control projection (`bass_synth_dsp::view`) for the worklet: after each block it asks for the patch list,
//! posts it when it is not empty, and projects again once the page has drawn it.
//!
//! Signals besides the param controls: `convReq` (rev: the CONVOLVE request token, 0 when none), `conv` (text:
//! the IMPULSE status line), `ms0`..`ms2` (rev: the multisample zone last played + 1), `rec` (text: the
//! recorder clock, empty when not recording). Watches (`engine_view_watch`): what 0 is telemetry value `index`
//! (sends `v`), 1 the display of oscillator `index` (playhead and grains, sends `rev`).

use crate::WasmHost;
use bass_synth_dsp::view::clock_text;
use bass_synth_dsp::{OSC_TELE_BASE, OSC_TELE_GRAINS};

pub const WATCH_TELEMETRY: u32 = 0;
pub const WATCH_OSC: u32 = 1;
const MS_KEYS: [&str; 3] = ["ms0", "ms1", "ms2"];

/// Projects the controls and signals; returns the byte length of the patch list at `engine_view_ptr` (0: nothing
/// changed).
#[no_mangle]
pub unsafe extern "C" fn engine_view_project(ptr: *mut WasmHost) -> usize {
    let host = &mut *ptr;
    let WasmHost {
        engine,
        telemetry,
        view,
        view_text,
        capture,
        ..
    } = host;
    view.project(engine, telemetry);
    let token = engine.conv_request().map_or(0, |r| r.token);
    view.signal_rev("convReq", token as u64);
    crate::conv::conv_status_line(engine, view_text);
    view.signal_text("conv", view_text);
    for (slot, key) in MS_KEYS.iter().enumerate() {
        view.signal_rev(key, (engine.ms_last_zone(slot) + 1) as u64);
    }
    view_text.clear();
    if capture.is_active() {
        clock_text(capture.frames() as f64 / engine.sample_rate as f64, view_text);
    }
    view.signal_text("rec", view_text);
    view.finish().len()
}

#[no_mangle]
pub unsafe extern "C" fn engine_view_ptr(ptr: *mut WasmHost) -> *const u8 {
    (*ptr).view.finish().as_ptr()
}

/// The next projection sends everything again.
#[no_mangle]
pub unsafe extern "C" fn engine_view_resend(ptr: *mut WasmHost) {
    (*ptr).view.resend();
}

/// Starts (`on` 1) or stops watching `what` (`WATCH_*`) number `index`, under the key that is the `len` bytes in
/// the text buffer. Returns 0 for an unknown `what`.
#[no_mangle]
pub unsafe extern "C" fn engine_view_watch(ptr: *mut WasmHost, len: usize, what: u32, index: u32, on: u32) -> u32 {
    let host = &mut *ptr;
    let key = String::from_utf8_lossy(&host.text[..len.min(host.text.len())]).into_owned();
    let i = index as usize;
    let ranges = match what {
        WATCH_TELEMETRY => vec![(i, 1)],
        WATCH_OSC if i < 3 => vec![
            (OSC_TELE_BASE + i, 1),
            (OSC_TELE_BASE + 3 + i * OSC_TELE_GRAINS, OSC_TELE_GRAINS),
        ],
        _ => return 0,
    };
    host.view.watch(&key, &ranges, on != 0);
    1
}

/// A step button of param `id` pressed at page time `event_ms`: `delta` now, then repeated while held.
#[no_mangle]
pub unsafe extern "C" fn engine_param_hold(ptr: *mut WasmHost, id: u32, delta: f32, event_ms: f64) -> u32 {
    (*ptr).engine.param_hold(id, delta, event_ms) as u32
}

#[no_mangle]
pub unsafe extern "C" fn engine_param_hold_end(ptr: *mut WasmHost, event_ms: f64) {
    (*ptr).engine.param_hold_end(event_ms)
}

/// The whole number or menu entry param `id` shows at `v` (`view::pick_of`), `i32::MIN` when it shows none.
#[no_mangle]
pub extern "C" fn ui_param_pick(id: u32, v: f32) -> i32 {
    bass_synth_dsp::param_meta::meta(id).map_or(i32::MIN, |m| bass_synth_dsp::view::pick_of(m, v))
}

/// The recorder clock (m:ss.s) of `sec` seconds into the shell text buffer; returns the byte length.
#[no_mangle]
pub extern "C" fn ui_clock_text(sec: f64) -> usize {
    let mut s = String::new();
    clock_text(sec, &mut s);
    crate::shell::put_shell(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{engine_create, engine_destroy, engine_process, engine_set_param};

    unsafe fn patches(e: *mut WasmHost) -> String {
        let n = engine_view_project(e);
        String::from_utf8(core::slice::from_raw_parts(engine_view_ptr(e), n).to_vec()).unwrap()
    }

    unsafe fn watch(e: *mut WasmHost, key: &str, what: u32, index: u32, on: u32) -> u32 {
        (&mut (*e).text)[..key.len()].copy_from_slice(key.as_bytes());
        engine_view_watch(e, key.len(), what, index, on)
    }

    #[test]
    fn the_worklet_gets_every_control_once_then_only_changes() {
        unsafe {
            let e = engine_create(48_000.0);
            engine_process(e, 128);
            assert!(patches(e).starts_with("[{\"id\":"));
            engine_process(e, 128);
            assert_eq!(patches(e), "");
            engine_set_param(e, 3, 200.0);
            engine_process(e, 128);
            let p = patches(e);
            assert!(p.starts_with("[{\"id\":3,") && p.matches("\"id\"").count() == 1, "{p}");
            engine_view_resend(e);
            assert!(patches(e).len() > 1000);
            engine_destroy(e);
        }
    }

    #[test]
    fn watches_send_only_while_on() {
        unsafe {
            let e = engine_create(48_000.0);
            patches(e);
            assert_eq!(watch(e, "osc0", WATCH_OSC, 0, 1), 1);
            let p = patches(e);
            assert!(
                p.starts_with("[{\"id\":\"osc0\",\"rev\":") && p.matches("\"id\"").count() == 1,
                "{p}"
            );
            assert_eq!(patches(e), "");
            assert_eq!(watch(e, "osc0", WATCH_OSC, 0, 0), 1);
            assert_eq!(watch(e, "x", 9, 0, 1), 0);
            engine_destroy(e);
        }
    }

    #[test]
    fn the_clock_text_goes_through_the_shell_buffer() {
        assert_eq!(ui_clock_text(65.4), "1:05.4".len());
    }
}

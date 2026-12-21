//! Control projection (`bass_synth_ui::view`) split cleanly across threads:
//! - **AudioWorklet side** (`engine_signals`, `engine_conv_status`): raw numeric signals only (5 floats + rare status
//!   text change). Zero JSON, zero SVG, zero dial strings, zero `ViewProjector` in the audio thread.
//! - **Main-thread UI side** (`ui_view_in`, `ui_view_project`, `ui_view_watch`, `ui_view_resend`): runs `ViewProjector`
//!   purely against the latest numeric snapshot, `mod_view`, telemetry, and signals.

use crate::WasmHost;
use bass_synth_dsp::{OSC_TELE_BASE, OSC_TELE_GRAINS};
use bass_synth_ui::view::{clock_text, ViewProjector};
use std::cell::RefCell;

pub const WATCH_TELEMETRY: u32 = 0;
pub const WATCH_OSC: u32 = 1;
const MS_KEYS: [&str; 3] = ["ms0", "ms1", "ms2"];

thread_local! {
    static UI_VIEW: RefCell<ViewProjector> = RefCell::new(ViewProjector::new());
    static UI_IN: RefCell<[Vec<f32>; 4]> = const { RefCell::new([Vec::new(), Vec::new(), Vec::new(), Vec::new()]) };
    static UI_CONV: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static UI_CLOCK: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Writes the 5 numeric engine signals into `host.signals`:
/// `[convReqToken, ms0Zone + 1, ms1Zone + 1, ms2Zone + 1, captureSeconds]`.
#[no_mangle]
pub unsafe extern "C" fn engine_signals(ptr: *mut WasmHost) -> usize {
    let host = &mut *ptr;
    let e = &mut host.engine;
    host.signals[0] = e.conv_request().map_or(0, |r| r.token) as f32;
    host.signals[1] = (e.ms_last_zone(0) + 1) as f32;
    host.signals[2] = (e.ms_last_zone(1) + 1) as f32;
    host.signals[3] = (e.ms_last_zone(2) + 1) as f32;
    host.signals[4] = if host.capture.is_active() {
        host.capture.frames() as f64 / e.sample_rate as f64
    } else {
        0.0
    } as f32;
    host.signals.len()
}

#[no_mangle]
pub unsafe extern "C" fn engine_signals_ptr(ptr: *const WasmHost) -> *const f32 {
    (*ptr).signals.as_ptr()
}

/// Writes the CONVOLVE status line when it changed since the last call; returns byte length (0 when unchanged).
#[no_mangle]
pub unsafe extern "C" fn engine_conv_signal(ptr: *mut WasmHost) -> usize {
    let host = &mut *ptr;
    crate::conv::conv_status_line(&host.engine, &mut host.view_text);
    if host.view_text == host.conv_sent {
        return 0;
    }
    host.conv_sent.clear();
    host.conv_sent.push_str(&host.view_text);
    host.view_text.len()
}

#[no_mangle]
pub unsafe extern "C" fn engine_conv_signal_ptr(ptr: *const WasmHost) -> *const u8 {
    (*ptr).conv_sent.as_ptr()
}

/// Reserves a main-thread float staging buffer for `ui_view_project` (0: snap values, 1: modView, 2: telemetry, 3: signals).
#[no_mangle]
pub extern "C" fn ui_view_in(slot: u32, len: usize) -> *mut f32 {
    UI_IN.with(|bufs| {
        let mut bufs = bufs.borrow_mut();
        let v = &mut bufs[(slot as usize).min(3)];
        v.resize(len, 0.0);
        v.as_mut_ptr()
    })
}

/// Reserves the main-thread byte buffer for an updated CONVOLVE status line.
#[no_mangle]
pub extern "C" fn ui_view_conv_in(len: usize) -> *mut u8 {
    UI_CONV.with(|buf| {
        let mut buf = buf.borrow_mut();
        buf.resize(len, 0);
        buf.as_mut_ptr()
    })
}

/// Projects UI control patches purely on the main thread from plain numeric buffers sent by the AudioWorklet.
/// Returns byte length of the JSON patch list at `ui_view_ptr` (0 when nothing changed).
#[no_mangle]
pub extern "C" fn ui_view_project(
    snap_len: usize,
    mod_len: usize,
    tele_len: usize,
    sig_len: usize,
    conv_len: usize,
) -> usize {
    UI_IN.with(|bufs| {
        let bufs = bufs.borrow();
        let snap = &bufs[0][..snap_len.min(bufs[0].len())];
        let mods = &bufs[1][..mod_len.min(bufs[1].len())];
        let tele = &bufs[2][..tele_len.min(bufs[2].len())];
        let sigs = &bufs[3][..sig_len.min(bufs[3].len())];
        UI_VIEW.with(|view| {
            let mut view = view.borrow_mut();
            view.project_snapshot(snap, mods, tele);
            if sigs.len() >= 5 {
                view.signal_rev("convReq", sigs[0].max(0.0) as u64);
                for (slot, key) in MS_KEYS.iter().enumerate() {
                    view.signal_rev(key, sigs[1 + slot].max(0.0) as u64);
                }
                UI_CLOCK.with(|clk| {
                    let mut clk = clk.borrow_mut();
                    clk.clear();
                    if sigs[4] > 0.0 {
                        clock_text(sigs[4] as f64, &mut clk);
                    }
                    view.signal_text("rec", &clk);
                });
            }
            if conv_len > 0 {
                UI_CONV.with(|conv| {
                    let conv = conv.borrow();
                    let s = String::from_utf8_lossy(&conv[..conv_len.min(conv.len())]);
                    view.signal_text("conv", &s);
                });
            }
            view.finish().len()
        })
    })
}

#[no_mangle]
pub extern "C" fn ui_view_ptr() -> *const u8 {
    UI_VIEW.with(|view| view.borrow_mut().finish().as_ptr())
}

/// The next main-thread projection sends every control and signal again.
#[no_mangle]
pub extern "C" fn ui_view_resend() {
    UI_VIEW.with(|view| view.borrow_mut().resend());
}

/// Starts (`on` 1) or stops watching `what` (`WATCH_*`) number `index`, under the key written to `ui_text_ptr`.
#[no_mangle]
pub extern "C" fn ui_view_watch(key_len: usize, what: u32, index: u32, on: u32) -> u32 {
    let key = crate::ui_law::read_ui_text(key_len);
    let i = index as usize;
    let ranges = match what {
        WATCH_TELEMETRY => vec![(i, 1)],
        WATCH_OSC if i < 3 => vec![
            (OSC_TELE_BASE + i, 1),
            (OSC_TELE_BASE + 3 + i * OSC_TELE_GRAINS, OSC_TELE_GRAINS),
        ],
        _ => return 0,
    };
    UI_VIEW.with(|view| view.borrow_mut().watch(&key, &ranges, on != 0));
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
    bass_synth_dsp::param_meta::meta(id).map_or(i32::MIN, |m| bass_synth_ui::view::pick_of(m, v))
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
    use crate::snapshot::{engine_params_snapshot, engine_params_snapshot_ptr, SNAP_HEAD};
    use crate::{
        engine_create, engine_destroy, engine_process, engine_set_param, engine_telemetry_len, engine_telemetry_ptr,
    };

    unsafe fn patches(e: *mut WasmHost) -> String {
        let slen = engine_params_snapshot(e, core::ptr::null());
        let sptr = engine_params_snapshot_ptr(e);
        let vals = core::slice::from_raw_parts(sptr.add(SNAP_HEAD), slen - SNAP_HEAD);
        let dst0 = ui_view_in(0, vals.len());
        core::ptr::copy_nonoverlapping(vals.as_ptr(), dst0, vals.len());

        let mlen = crate::matrix::mod_view(e);
        let mptr = (*e).ext_pcm.as_ptr();
        let dst1 = ui_view_in(1, mlen);
        core::ptr::copy_nonoverlapping(mptr, dst1, mlen);

        let tlen = engine_telemetry_len();
        let tptr = engine_telemetry_ptr(e);
        let dst2 = ui_view_in(2, tlen);
        core::ptr::copy_nonoverlapping(tptr, dst2, tlen);

        let glen = engine_signals(e);
        let gptr = engine_signals_ptr(e);
        let dst3 = ui_view_in(3, glen);
        core::ptr::copy_nonoverlapping(gptr, dst3, glen);

        let n = ui_view_project(vals.len(), mlen, tlen, glen, 0);
        String::from_utf8(core::slice::from_raw_parts(ui_view_ptr(), n).to_vec()).unwrap()
    }

    unsafe fn watch(key: &str, what: u32, index: u32, on: u32) -> u32 {
        let ptr = crate::ui_law::ui_text_ptr() as *mut u8;
        core::ptr::copy_nonoverlapping(key.as_bytes().as_ptr(), ptr, key.len());
        ui_view_watch(key.len(), what, index, on)
    }

    #[test]
    fn main_thread_gets_every_control_once_then_only_changes() {
        unsafe {
            ui_view_resend();
            let e = engine_create(48_000.0);
            engine_process(e, 128);
            assert!(patches(e).starts_with("[{\"id\":"));
            engine_process(e, 128);
            assert_eq!(patches(e), "");
            engine_set_param(e, 3, 200.0);
            engine_process(e, 128);
            let p = patches(e);
            assert!(p.starts_with("[{\"id\":3,") && p.matches("\"id\"").count() == 1, "{p}");
            ui_view_resend();
            assert!(patches(e).len() > 1000);
            engine_destroy(e);
        }
    }

    #[test]
    fn watches_send_only_while_on() {
        unsafe {
            ui_view_resend();
            let e = engine_create(48_000.0);
            patches(e);
            assert_eq!(watch("osc0", WATCH_OSC, 0, 1), 1);
            let p = patches(e);
            assert!(
                p.starts_with("[{\"id\":\"osc0\",\"rev\":") && p.matches("\"id\"").count() == 1,
                "{p}"
            );
            assert_eq!(patches(e), "");
            assert_eq!(watch("osc0", WATCH_OSC, 0, 0), 1);
            assert_eq!(watch("x", 9, 0, 1), 0);
            engine_destroy(e);
        }
    }

    #[test]
    fn the_clock_text_goes_through_the_shell_buffer() {
        assert_eq!(ui_clock_text(65.4), "1:05.4".len());
    }
}

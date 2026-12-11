//! The control projection (`bass_synth_dsp::view`) for the worklet: after each block it asks for the patch list,
//! posts it when it is not empty, and projects again once the page has drawn it.
//!
//! Signals besides the param controls: `convReq` (rev: the CONVOLVE request token, 0 when none), `conv` (text:
//! the IMPULSE status line), `ms0`..`ms2` (rev: the multisample zone last played + 1), `rec` (text: the
//! recorder clock, empty when not recording). Watches (`engine_view_watch`): what 0 is telemetry value `index`
//! (sends `v`), 1 the display of oscillator `index` (playhead and grains, sends `rev`).

use crate::WasmHost;
use bass_synth_dsp::view::{clock_text, ViewProjector};
use bass_synth_dsp::{OSC_TELE_BASE, OSC_TELE_GRAINS};
use std::cell::RefCell;

pub const WATCH_TELEMETRY: u32 = 0;
pub const WATCH_OSC: u32 = 1;
const MS_KEYS: [&str; 3] = ["ms0", "ms1", "ms2"];
/// Input slots of the page's projection (`ui_view_in`): the param values, the mod view, the telemetry.
const IN_PARAMS: u32 = 0;
const IN_MODS: u32 = 1;
const IN_TELEMETRY: u32 = 2;

thread_local! {
    // The page's own projector: its wasm instance has no engine, so it projects the values the worklet reports.
    static PAGE_VIEW: RefCell<ViewProjector> = RefCell::new(ViewProjector::new());
    static VIEW_IN: RefCell<[Vec<f32>; 3]> = const { RefCell::new([Vec::new(), Vec::new(), Vec::new()]) };
}

/// The telemetry ranges watch `what` (`WATCH_*`) number `i` covers, or None for an unknown `what`.
fn watch_ranges(what: u32, i: usize) -> Option<Vec<(usize, usize)>> {
    match what {
        WATCH_TELEMETRY => Some(vec![(i, 1)]),
        WATCH_OSC if i < 3 => Some(vec![
            (OSC_TELE_BASE + i, 1),
            (OSC_TELE_BASE + 3 + i * OSC_TELE_GRAINS, OSC_TELE_GRAINS),
        ]),
        _ => None,
    }
}

/// Appends the signals of this tick (convolution request and status, multisample zones, recorder clock) to the
/// patch list.
unsafe fn signal_patches(host: &mut WasmHost) {
    let WasmHost {
        engine,
        view,
        view_text,
        capture,
        ..
    } = host;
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
}

/// Projects the controls and signals; returns the byte length of the patch list at `engine_view_ptr` (0: nothing
/// changed).
#[no_mangle]
pub unsafe extern "C" fn engine_view_project(ptr: *mut WasmHost) -> usize {
    let host = &mut *ptr;
    host.view.project(&host.engine, &host.telemetry);
    signal_patches(host);
    host.view.finish().len()
}

/// Projects only the signals of this tick; returns the byte length of their patch list at `engine_view_ptr`
/// (0: nothing changed). The worklet uses this: the controls are projected on the page.
#[no_mangle]
pub unsafe extern "C" fn engine_view_signals(ptr: *mut WasmHost) -> usize {
    let host = &mut *ptr;
    host.view.begin();
    signal_patches(host);
    host.view.finish().len()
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
    let Some(ranges) = watch_ranges(what, index as usize) else {
        return 0;
    };
    host.view.watch(&key, &ranges, on != 0);
    1
}

/// Input slot `slot` (`IN_*`) of the page's projection as `n` floats: fill it, then call `ui_view_project`.
/// Valid until the next input call.
fn view_in(slot: usize, n: usize) -> *mut f32 {
    VIEW_IN.with(|b| {
        let mut b = b.borrow_mut();
        let s = &mut b[slot];
        s.clear();
        s.resize(n, 0.0);
        s.as_mut_ptr()
    })
}

/// The param values slot of the page's projection, `n` floats (one per row of `param_ids`).
#[no_mangle]
pub extern "C" fn ui_view_params_in(n: usize) -> *mut f32 {
    view_in(IN_PARAMS as usize, n)
}

/// The mod view slot of the page's projection, `n` floats (`mod_view`).
#[no_mangle]
pub extern "C" fn ui_view_mods_in(n: usize) -> *mut f32 {
    view_in(IN_MODS as usize, n)
}

/// The telemetry slot of the page's projection, `n` floats.
#[no_mangle]
pub extern "C" fn ui_view_telemetry_in(n: usize) -> *mut f32 {
    view_in(IN_TELEMETRY as usize, n)
}

/// Projects the controls from the values in the `ui_view_in` slots (`snap_len` params, `mods_len` mod view,
/// `tele_len` telemetry) in the page's own wasm instance; returns the byte length of the patch list in the shell
/// text buffer (0: nothing changed).
#[no_mangle]
pub extern "C" fn ui_view_project(snap_len: usize, mods_len: usize, tele_len: usize) -> usize {
    let out = VIEW_IN.with(|b| {
        let b = b.borrow();
        let snap = &b[IN_PARAMS as usize][..snap_len.min(b[IN_PARAMS as usize].len())];
        let mods = &b[IN_MODS as usize][..mods_len.min(b[IN_MODS as usize].len())];
        let tele = &b[IN_TELEMETRY as usize][..tele_len.min(b[IN_TELEMETRY as usize].len())];
        PAGE_VIEW.with(|v| {
            let mut v = v.borrow_mut();
            v.project_from(snap, mods, tele);
            v.finish().to_string()
        })
    });
    crate::shell::put_shell(out)
}

/// The next page projection sends every control and watched entry again.
#[no_mangle]
pub extern "C" fn ui_view_resend() {
    PAGE_VIEW.with(|v| v.borrow_mut().resend());
}

/// Starts (`on` 1) or stops watching `what` (`WATCH_*`) number `index` under the key in the UI text buffer, for
/// the page's projection. Returns 0 for an unknown `what`.
#[no_mangle]
pub extern "C" fn ui_view_watch(len: usize, what: u32, index: u32, on: u32) -> u32 {
    let key = crate::ui_law::typed_text(len);
    let Some(ranges) = watch_ranges(what, index as usize) else {
        return 0;
    };
    PAGE_VIEW.with(|v| v.borrow_mut().watch(&key, &ranges, on != 0));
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
    fn the_page_projection_sends_what_the_engine_projection_sends() {
        unsafe {
            let e = engine_create(48_000.0);
            engine_process(e, 128);
            let _ = engine_view_signals(e); // the signals have their own list; this test compares the controls
            let want = patches(e);
            let head = crate::snapshot::ui_snap_head();
            let n = crate::snapshot::engine_params_snapshot(e, core::ptr::null());
            let dst = ui_view_params_in(n - head);
            let snap = crate::snapshot::engine_params_snapshot_ptr(e);
            core::ptr::copy_nonoverlapping(snap.add(head), dst, n - head);
            let mut mods = vec![0.0f32; bass_synth_dsp::matrix::MOD_VIEW_LEN];
            let m = (*e).engine.mod_view(&mut mods);
            let dst = ui_view_mods_in(m);
            core::ptr::copy_nonoverlapping(mods.as_ptr(), dst, m);
            let t = &(*e).telemetry;
            let dst = ui_view_telemetry_in(t.len());
            core::ptr::copy_nonoverlapping(t.as_ptr(), dst, t.len());
            ui_view_resend();
            let len = ui_view_project(n - head, m, t.len());
            let got =
                String::from_utf8(core::slice::from_raw_parts(crate::shell::shell_text_ptr(), len).to_vec()).unwrap();
            if want != got {
                let w: Vec<char> = want.chars().collect();
                let g: Vec<char> = got.chars().collect();
                let i = w
                    .iter()
                    .zip(&g)
                    .position(|(a, b)| a != b)
                    .unwrap_or(w.len().min(g.len()));
                let lo = i.saturating_sub(120);
                panic!(
                    "first diff at char {i} (want {} chars, got {} chars)\nWANT: {:?}\nGOT:  {:?}",
                    w.len(),
                    g.len(),
                    w[lo..(i + 120).min(w.len())].iter().collect::<String>(),
                    g[lo..(i + 120).min(g.len())].iter().collect::<String>()
                );
            }
            assert_eq!(want, got);
            engine_destroy(e);
        }
    }

    #[test]
    fn signals_go_out_once_on_their_own() {
        unsafe {
            let e = engine_create(48_000.0);
            let n = engine_view_signals(e);
            let s = String::from_utf8(core::slice::from_raw_parts(engine_view_ptr(e), n).to_vec()).unwrap();
            assert!(s.contains("\"id\":\"convReq\"") && s.contains("\"id\":\"ms0\""), "{s}");
            assert_eq!(engine_view_signals(e), 0);
            engine_destroy(e);
        }
    }

    #[test]
    fn the_clock_text_goes_through_the_shell_buffer() {
        assert_eq!(ui_clock_text(65.4), "1:05.4".len());
    }
}

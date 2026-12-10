//! Oscillator displays on the audio side (`bass_synth_dsp::osc_view`): DISPLAY_ITEM lists in the ext PCM
//! buffer, and pointer gestures that answer with PARAM_VALUE pairs the page sets.

use crate::WasmHost;
use bass_synth_dsp::osc_view::{table_harmonics, Pointer, HARM_BINS, HARM_FRAMES, ITEM_FLOATS};

fn slot(osc: u32) -> usize {
    (osc as usize).min(2)
}

/// The Sample / Granular / Spectral display of oscillator `osc` for a `w` x `h` canvas: DISPLAY_ITEM records
/// in the ext PCM buffer; returns the item count (0 in the other modes).
#[no_mangle]
pub unsafe extern "C" fn engine_osc_view(ptr: *mut WasmHost, osc: u32, w: f32, h: f32) -> usize {
    let host = &mut *ptr;
    let n = host.ext_pcm.len() / ITEM_FLOATS * ITEM_FLOATS;
    host.osc_displays[slot(osc)].view(&host.engine, slot(osc), w, h, &mut host.ext_pcm[..n])
}

/// The Wavetable display of oscillator `osc` in its view for a `w` x `h` canvas: DISPLAY_ITEM records in the
/// ext PCM buffer; returns the item count (0 in the other modes).
#[no_mangle]
pub unsafe extern "C" fn engine_osc_wt_view(ptr: *mut WasmHost, osc: u32, w: f32, h: f32) -> usize {
    let host = &mut *ptr;
    let n = host.ext_pcm.len() / ITEM_FLOATS * ITEM_FLOATS;
    host.osc_displays[slot(osc)].wt_view(&host.engine, slot(osc), w, h, &mut host.ext_pcm[..n])
}

/// The WT_VIEW the Wavetable display of oscillator `osc` shows.
#[no_mangle]
pub unsafe extern "C" fn engine_osc_wt_mode(ptr: *const WasmHost, osc: u32) -> u32 {
    (*ptr).osc_displays[slot(osc)].wt as u32
}

/// Turns the Wavetable display of oscillator `osc` to its next view; returns that WT_VIEW.
#[no_mangle]
pub unsafe extern "C" fn engine_osc_wt_mode_next(ptr: *mut WasmHost, osc: u32) -> u32 {
    let d = &mut (*ptr).osc_displays[slot(osc)];
    d.wt = d.wt.next();
    d.wt as u32
}

/// The harmonics `harm_import` takes, read from wavetable bank `bank` as it plays: HARM_FRAMES frames spread
/// over its own, each HARM_BINS amplitudes then HARM_BINS phases, in the ext PCM buffer; returns the length.
#[no_mangle]
pub unsafe extern "C" fn engine_wt_harm_import(ptr: *mut WasmHost, bank: u32) -> usize {
    let host = &mut *ptr;
    let n = HARM_FRAMES * 2 * HARM_BINS;
    table_harmonics(&host.engine, bank as usize, &mut host.ext_pcm[..n]);
    n
}

/// The multisample envelope graph of oscillator `osc` as DISPLAY_ITEM records; returns the item count.
#[no_mangle]
pub unsafe extern "C" fn engine_ms_env_view(ptr: *mut WasmHost, osc: u32, w: f32, h: f32) -> usize {
    let host = &mut *ptr;
    let n = host.ext_pcm.len() / ITEM_FLOATS * ITEM_FLOATS;
    host.osc_displays[slot(osc)].env_view(&host.engine, slot(osc), w, h, &mut host.ext_pcm[..n])
}

fn put_edits(host: &mut WasmHost, edits: &[(u32, f32)]) -> usize {
    for (k, &(id, v)) in edits.iter().enumerate() {
        host.ext_pcm[2 * k] = id as f32;
        host.ext_pcm[2 * k + 1] = v;
    }
    edits.len()
}

/// Pointer event `phase` (POINTER code) at (`x`, `y`) on a `w` x `h` px display of oscillator `osc`
/// (`env` 1: its multisample envelope graph). Writes PARAM_VALUE pairs to set into the ext PCM buffer and
/// returns their count; `engine_osc_gesture` says what the event started.
#[no_mangle]
pub unsafe extern "C" fn engine_osc_pointer(
    ptr: *mut WasmHost,
    osc: u32,
    env: u32,
    phase: u32,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
) -> usize {
    let host = &mut *ptr;
    let mut edits = Vec::new();
    let d = &mut host.osc_displays[slot(osc)];
    let args = (Pointer::from_u32(phase), (x, y), (w, h));
    let g = if env != 0 {
        d.env_pointer(&host.engine, slot(osc), args.0, args.1, args.2, &mut edits)
    } else {
        d.pointer(&host.engine, slot(osc), args.0, args.1, args.2, &mut edits)
    };
    host.osc_gesture = g as u32;
    put_edits(host, &edits)
}

/// GESTURE code of the last `engine_osc_pointer` event: EDIT asks the page for one undo step first.
#[no_mangle]
pub unsafe extern "C" fn engine_osc_gesture(ptr: *const WasmHost) -> u32 {
    (*ptr).osc_gesture
}

/// A wheel turn of `dy` at `x` on a `w` px wide display of oscillator `osc` zooms its time axis.
#[no_mangle]
pub unsafe extern "C" fn engine_osc_wheel(ptr: *mut WasmHost, osc: u32, x: f32, w: f32, dy: f32) {
    (*ptr).osc_displays[slot(osc)].wheel(x, w, dy);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{engine_create, engine_destroy, engine_set_param};
    use bass_synth_dsp::osc_view::{Gesture, Style, WtView};

    #[test]
    fn display_and_marker_drag_go_through_the_exports() {
        unsafe {
            let h = engine_create(48_000.0);
            engine_set_param(h, 101, 1.0);
            let n = engine_osc_view(h, 0, 240.0, 104.0);
            let items = &(&*h).ext_pcm[..n * ITEM_FLOATS];
            assert!(
                items
                    .chunks(ITEM_FLOATS)
                    .filter(|i| i[5] == Style::Wave as u8 as f32)
                    .count()
                    == 240
            );
            assert_eq!(
                engine_osc_pointer(h, 0, 0, Pointer::Down as u32, 1.0, 50.0, 240.0, 104.0),
                0
            );
            assert_eq!(engine_osc_gesture(h), Gesture::Edit as u32);
            assert_eq!(
                engine_osc_pointer(h, 0, 0, Pointer::Move as u32, 60.0, 50.0, 240.0, 104.0),
                1
            );
            assert_eq!((&*h).ext_pcm[..2], [2200.0, 0.25]);
            assert_eq!(engine_osc_gesture(h), Gesture::None as u32);
            engine_osc_wheel(h, 0, 120.0, 240.0, -500.0);
            let d = &(&*h).osc_displays[0];
            assert!(d.hi - d.lo < 1.0);
            engine_destroy(h);
        }
    }

    #[test]
    fn wavetable_display_and_view_turns_go_through_the_exports() {
        unsafe {
            let h = engine_create(48_000.0);
            assert_eq!(engine_osc_wt_mode(h, 0), WtView::Frames as u32);
            assert_eq!(engine_osc_wt_mode(h, 1), WtView::Wave as u32);
            let count = |h, style: Style| {
                let n = engine_osc_wt_view(h, 0, 320.0, 140.0);
                (&*h).ext_pcm[..n * ITEM_FLOATS]
                    .chunks(ITEM_FLOATS)
                    .filter(|i| i[5] == style as u8 as f32)
                    .count()
            };
            assert!(count(h, Style::WtFrame) > 0 && count(h, Style::WtWave) == 0);
            assert_eq!(engine_osc_wt_mode_next(h, 0), WtView::Spectrum as u32);
            assert!(count(h, Style::WtFrame) > 0 && count(h, Style::WtWave) == 0);
            assert_eq!(engine_osc_wt_mode_next(h, 0), WtView::Wave as u32);
            assert!(count(h, Style::WtWave) > 0 && count(h, Style::WtFrame) == 0);
            engine_osc_pointer(h, 0, 0, Pointer::Down as u32, 100.0, 70.0, 320.0, 140.0);
            assert_eq!(
                engine_osc_pointer(h, 0, 0, Pointer::Up as u32, 101.0, 71.0, 320.0, 140.0),
                0
            );
            assert_eq!(engine_osc_gesture(h), Gesture::View as u32);
            assert_eq!(engine_osc_wt_mode(h, 0), WtView::Frames as u32);
            let n = engine_wt_harm_import(h, 0);
            assert_eq!(n, HARM_FRAMES * 2 * HARM_BINS);
            assert!((&*h).ext_pcm[..HARM_BINS].iter().any(|&a| a > 0.1));
            engine_set_param(h, 101, 1.0);
            assert_eq!(engine_osc_wt_view(h, 0, 320.0, 140.0), 0);
            engine_destroy(h);
        }
    }
}

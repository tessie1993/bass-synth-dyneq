//! Multisample instruments and patch assets on the audio side. An instrument arrives as transfer
//! messages (`bass_synth_dsp::transfer`, made by the page's `assets_xfer_*`): the UI layer puts each
//! message's bytes in the file buffer and calls `engine_xfer_apply`, which validates and applies it
//! and answers. The oscillator display and its label come from here as rectangles and text.
//!
//! Safety: `ptr` must be a pointer returned by `engine_create` and not yet destroyed.

use crate::WasmHost;
use bass_synth_dsp::multisample::VIEW_FLOATS;

fn text_arg(host: &WasmHost, len: usize) -> String {
    String::from_utf8_lossy(&host.text[..len.min(host.text.len())]).into_owned()
}

/// Applies the transfer message in the first `len` bytes of the file buffer: 1 it completed an
/// instrument (now playing), 0 accepted, -1 refused (`engine_xfer_reason` says why; what plays is
/// untouched).
#[no_mangle]
pub unsafe extern "C" fn engine_xfer_apply(ptr: *mut WasmHost, len: usize) -> i32 {
    let h = &mut *ptr;
    let n = len.min(h.patch_file.len());
    match h.engine.ms_apply(&h.patch_file[..n]) {
        Ok(true) => 1,
        Ok(false) => 0,
        Err(_) => -1,
    }
}

/// Writes why the last transfer message was refused into the text buffer; returns its length.
#[no_mangle]
pub unsafe extern "C" fn engine_xfer_reason(ptr: *mut WasmHost) -> usize {
    let h = &mut *ptr;
    let reason = h.engine.sample_lib.multi.refusal();
    crate::write_text(h, reason)
}

/// The Multisample display of oscillator `slot` for a `w` x `h` pixel canvas: rectangles of 5 floats
/// (x, y, width, height, style) in the ext PCM buffer; `wave` 1 shows the newest note's zone waveform.
/// Returns the rectangle count.
#[no_mangle]
pub unsafe extern "C" fn engine_ms_view(ptr: *mut WasmHost, slot: u32, w: f32, h_px: f32, wave: u32) -> usize {
    let h = &mut *ptr;
    let n = h.ext_pcm.len() / VIEW_FLOATS * VIEW_FLOATS;
    h.engine.ms_view(slot as usize, w, h_px, wave != 0, &mut h.ext_pcm[..n])
}

/// Writes the source label of oscillator `slot` in Multisample mode into the text buffer; returns its
/// length.
#[no_mangle]
pub unsafe extern "C" fn engine_ms_label(ptr: *mut WasmHost, slot: u32) -> usize {
    let h = &mut *ptr;
    let (text, _) = h.engine.ms_label(slot as usize);
    crate::write_text(h, &text)
}

/// 1 when the label of oscillator `slot` names a missing instrument.
#[no_mangle]
pub unsafe extern "C" fn engine_ms_label_missing(ptr: *mut WasmHost, slot: u32) -> u32 {
    let h = &*ptr;
    h.engine.ms_label(slot as usize).1 as u32
}

/// Switch to Single Sample (see `BassSynthEngine::ms_to_single_sample`); 1 when it switched.
#[no_mangle]
pub unsafe extern "C" fn engine_ms_to_single_sample(ptr: *mut WasmHost, osc: u32) -> u32 {
    let h = &mut *ptr;
    h.engine.ms_to_single_sample(osc as usize) as u32
}

/// Writes the asset report (`slot \t kind \t hash \t state \t name` lines) into the text buffer and
/// returns its length.
#[no_mangle]
pub unsafe extern "C" fn engine_asset_report(ptr: *mut WasmHost) -> usize {
    let host = &mut *ptr;
    let text = host.engine.asset_report();
    crate::write_text(host, &text)
}

/// Names an asset the page just loaded (the first `len` bytes of the text buffer): `what` 0 the
/// tuning, 1 the noise sample, 2 the content table of oscillator `index`, 3 the user table.
#[no_mangle]
pub unsafe extern "C" fn engine_asset_name(ptr: *mut WasmHost, what: u32, index: u32, len: usize) {
    use bass_synth_dsp::asset_ref::{wavetable_slot, SLOT_NOISE, SLOT_TUNING};
    let host = &mut *ptr;
    let name = text_arg(host, len);
    let slot = match what {
        0 => SLOT_TUNING.to_string(),
        1 => SLOT_NOISE.to_string(),
        2 => wavetable_slot(1 + index.min(2) as usize),
        _ => wavetable_slot(0),
    };
    host.engine.name_asset(&slot, &name);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::patch_file::patch_file_buf;
    use crate::{engine_create, engine_destroy, engine_text_ptr};
    use bass_synth_dsp::transfer::{begin_payload, frame, Header, KIND_BEGIN, KIND_END, KIND_SKIP};

    unsafe fn put(h: *mut WasmHost, b: &[u8]) {
        core::ptr::copy_nonoverlapping(b.as_ptr(), patch_file_buf(h, b.len()), b.len());
    }

    fn hr<'a>(h: *mut WasmHost) -> &'a mut WasmHost {
        unsafe { &mut *h }
    }

    #[test]
    fn transfer_messages_install_an_instrument_and_a_refusal_says_why() {
        unsafe {
            let h = engine_create(48_000.0);
            let mut zone = vec![0.0_f32; bass_synth_dsp::multisample::ZONE_FLOATS];
            zone[1] = 127.0;
            zone[2] = 1.0;
            zone[3] = 127.0;
            zone[4] = 60.0;
            zone[19] = 100.0;
            let mut begin = Vec::new();
            let b = begin_payload(1, 1, 0x1234, 0, "Strings", &zone);
            frame(
                Header {
                    kind: KIND_BEGIN,
                    id: 1,
                    seq: 0,
                },
                &b,
                &mut begin,
            );
            let mut skip = Vec::new();
            frame(
                Header {
                    kind: KIND_SKIP,
                    id: 1,
                    seq: 1,
                },
                &0u32.to_le_bytes(),
                &mut skip,
            );
            let mut end = Vec::new();
            let mut p = 1u32.to_le_bytes().to_vec();
            p.extend_from_slice(&0u64.to_le_bytes());
            frame(
                Header {
                    kind: KIND_END,
                    id: 1,
                    seq: 2,
                },
                &p,
                &mut end,
            );
            put(h, &end);
            assert_eq!(engine_xfer_apply(h, end.len()), -1);
            let n = engine_xfer_reason(h);
            assert_eq!(&hr(h).text[..n], b"no transfer is open");
            put(h, &begin);
            assert_eq!(engine_xfer_apply(h, begin.len()), 0);
            let l = engine_ms_label(h, 1);
            assert_eq!(&hr(h).text[..l], b"loading 100%");
            assert_eq!(engine_ms_label_missing(h, 1), 0);
            put(h, &skip);
            assert_eq!(engine_xfer_apply(h, skip.len()), 0);
            put(h, &end);
            assert_eq!(engine_xfer_apply(h, end.len()), 1);
            assert_eq!(hr(h).engine.sample_lib.multi.get(1).unwrap().name, "Strings");
            let r = engine_asset_report(h);
            assert_eq!(
                String::from_utf8_lossy(&hr(h).text[..r]),
                "ms1\tinstrument\t0000000000001234\tloaded\tStrings\n"
            );
            assert_eq!(engine_ms_view(h, 1, 128.0, 128.0, 0), 1);
            assert_eq!(engine_ms_to_single_sample(h, 1), 0);
            let name = b"Rain";
            core::ptr::copy_nonoverlapping(name.as_ptr(), engine_text_ptr(h), name.len());
            engine_asset_name(h, 1, 0, name.len());
            engine_destroy(h);
        }
    }
}

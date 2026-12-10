//! The wavetable editor's table on the audio side (`bass_synth_dsp::wt_doc`): its save as text goes in and out
//! through the patch file buffer, and the played cycles of any table come out for the editor to start from.

use super::WasmHost;
use bass_synth_dsp::osc_view::WTE_CYCLE;

/// Takes the first `len` bytes of the patch file buffer as the editor's table; returns the doc generation then,
/// 0 when refused.
#[no_mangle]
pub unsafe extern "C" fn engine_wt_doc_set(ptr: *mut WasmHost, len: usize) -> u32 {
    let host = &mut *ptr;
    let n = len.min(host.patch_file.len());
    let Ok(text) = core::str::from_utf8(&host.patch_file[..n]) else {
        return 0;
    };
    let text = text.to_owned();
    if host.engine.set_wt_doc(&text) {
        host.engine.wt_doc.gen.max(1)
    } else {
        0
    }
}

/// The editor's table into the patch file buffer; returns its length (0 without one).
#[no_mangle]
pub unsafe extern "C" fn engine_wt_doc_get(ptr: *mut WasmHost) -> usize {
    let host = &mut *ptr;
    let Some(doc) = host.engine.wt_doc().cloned() else {
        return 0;
    };
    host.patch_file.clear();
    host.patch_file.extend_from_slice(doc.as_bytes());
    doc.len()
}

/// Changes of the editor's table so far: the page loads it back when this moved past what it set.
#[no_mangle]
pub unsafe extern "C" fn engine_wt_doc_gen(ptr: *const WasmHost) -> u32 {
    (*ptr).engine.wt_doc.gen
}

/// Frames `first..` of wavetable bank `bank` as it plays, `WTE_CYCLE` samples each, into the ext PCM buffer, as
/// many as fit; returns how many (0 past the last).
#[no_mangle]
pub unsafe extern "C" fn engine_wt_cycles(ptr: *mut WasmHost, bank: u32, first: u32) -> u32 {
    let host = &mut *ptr;
    let bank = bank as usize;
    let frames = host.engine.wavetable_frames(bank);
    let first = first as usize;
    let n = frames.saturating_sub(first).min(host.ext_pcm.len() / WTE_CYCLE);
    for k in 0..n {
        let out = &mut host.ext_pcm[k * WTE_CYCLE..(k + 1) * WTE_CYCLE];
        host.engine.get_wavetable_preview(bank, first + k, out);
    }
    n as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::patch_file::patch_file_buf;
    use crate::{engine_create, engine_destroy};
    use bass_synth_dsp::osc_view::WtEdit;

    #[test]
    fn the_doc_and_the_cycles_go_through_the_exports() {
        unsafe {
            let h = engine_create(48_000.0);
            assert_eq!(engine_wt_doc_get(h), 0);
            let mut d = WtEdit::default();
            d.set_frames(5);
            let text = d.save_text();
            let p = patch_file_buf(h, text.len());
            core::ptr::copy_nonoverlapping(text.as_ptr(), p, text.len());
            let gen = engine_wt_doc_set(h, text.len());
            assert!(gen > 0);
            assert_eq!(engine_wt_doc_gen(h), gen);
            assert_eq!(engine_wt_doc_get(h), text.len());
            assert_eq!(&(&*h).patch_file[..text.len()], text.as_bytes());
            let p = patch_file_buf(h, 3);
            core::ptr::copy_nonoverlapping(b"bad".as_ptr(), p, 3);
            assert_eq!(engine_wt_doc_set(h, 3), 0);
            assert_eq!(engine_wt_doc_gen(h), gen);
            // A factory bank: its 16 frames come out whole, then nothing
            assert_eq!(engine_wt_cycles(h, 0, 0), 16);
            assert!((&*h).ext_pcm[..WTE_CYCLE].iter().any(|v| v.abs() > 0.1));
            assert_eq!(engine_wt_cycles(h, 0, 10), 6);
            assert_eq!(engine_wt_cycles(h, 0, 16), 0);
            engine_destroy(h);
        }
    }
}

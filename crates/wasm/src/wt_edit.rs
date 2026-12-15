//! The wavetable editor of the user wavetable (`bass_synth_dsp::osc_view::WtEdit`), held in the page's own wasm
//! instance: the shell forwards pointer events and op picks, paints the DISPLAY_ITEM list `wte_view` returns and
//! shows the texts `wte_text` gives; `wt_build_edit` builds the table it makes and the engine on the audio side
//! keeps its save (`engine_wt_doc_*`). Floats go in at `wte_in`, bytes at `wte_bytes_in`; floats come out at
//! `wte_out_ptr`, bytes at `wte_bytes_ptr`.

use bass_synth_dsp::osc_view::{
    Gesture, HarmEdit, Pointer, WtEdit, WteOp, FORMULA_PRESETS, HARM_BINS, ITEM_FLOATS, WTE_CYCLE, WTE_MAX_FRAMES,
};
use bass_synth_formats::wav::{encode as wav_encode, SampleFormat};
use std::cell::RefCell;

/// Most display items of one view, and most bytes of a save as text.
pub(crate) const VIEW_ITEMS: usize = 6144;
const BYTES_MAX: usize = 8 << 20;
const OUT_LEN: usize = WTE_MAX_FRAMES * WTE_CYCLE;

thread_local! {
    static EDIT: RefCell<WtEdit> = RefCell::new(WtEdit::default());
    static IN: RefCell<Vec<f32>> = const { RefCell::new(Vec::new()) };
    static BYTES: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static OUT: RefCell<Vec<f32>> = RefCell::new(vec![0.0; OUT_LEN.max(VIEW_ITEMS * ITEM_FLOATS)]);
}

pub(crate) fn with<R>(f: impl FnOnce(&mut WtEdit) -> R) -> R {
    EDIT.with(|e| f(&mut e.borrow_mut()))
}

fn input<R>(len: u32, f: impl FnOnce(&[f32]) -> R) -> R {
    IN.with(|b| {
        let b = b.borrow();
        f(&b[..(len as usize).min(b.len())])
    })
}

fn output(f: impl FnOnce(&mut [f32]) -> usize) -> usize {
    OUT.with(|b| f(&mut b.borrow_mut()))
}

fn put_bytes(s: &str) -> usize {
    BYTES.with(|b| {
        let mut b = b.borrow_mut();
        b.clear();
        b.extend_from_slice(s.as_bytes());
        b.len()
    })
}

/// Where the shell writes `len` floats for `wte_load`, `wte_load_pair` and `wte_import`; null past a full table.
#[no_mangle]
pub extern "C" fn wte_in(len: usize) -> *mut f32 {
    if len > OUT_LEN {
        return core::ptr::null_mut();
    }
    IN.with(|b| {
        let mut b = b.borrow_mut();
        b.clear();
        b.resize(len, 0.0);
        b.as_mut_ptr()
    })
}

/// Where the shell writes `len` bytes of text for `wte_load_text`; null past `BYTES_MAX`.
#[no_mangle]
pub extern "C" fn wte_bytes_in(len: usize) -> *mut u8 {
    if len > BYTES_MAX {
        return core::ptr::null_mut();
    }
    BYTES.with(|b| {
        let mut b = b.borrow_mut();
        b.clear();
        b.resize(len, 0);
        b.as_mut_ptr()
    })
}

/// Bytes `wte_save_text` and `wte_text` left.
#[no_mangle]
pub extern "C" fn wte_bytes_ptr() -> *const u8 {
    BYTES.with(|b| b.borrow().as_ptr())
}

/// Floats `wte_view` and `wte_table` left.
#[no_mangle]
pub extern "C" fn wte_out_ptr() -> *const f32 {
    OUT.with(|b| b.borrow().as_ptr())
}

/// A new editor: a saw on frame 1 turning into a square on frame 16; `seed` drives its random ops.
#[no_mangle]
pub extern "C" fn wte_reset(seed: u32) {
    with(|e| {
        *e = WtEdit::default();
        e.reseed(seed);
    });
}

/// Loads `len` floats of a save (this editor's or the 16 x 64 harmonic editor's); 1 when taken.
#[no_mangle]
pub extern "C" fn wte_load(len: u32) -> u32 {
    input(len, |v| with(|e| e.load(v))) as u32
}

/// Levels of the first and the last of 16 frames, `n` each (the two-frame editor of earlier versions); 1 when
/// taken.
#[no_mangle]
pub extern "C" fn wte_load_pair(n: u32) -> u32 {
    let n = (n as usize).min(HARM_BINS);
    input(2 * n as u32, |v| {
        if v.len() < 2 * n {
            return 0;
        }
        let h = HarmEdit::from_pair(&v[..n], &v[n..2 * n]);
        with(|e| e.load(&h.save())) as u32
    })
}

/// Loads `len` bytes of a save as text (`wte_save_text`); 1 when taken.
#[no_mangle]
pub extern "C" fn wte_load_text(len: u32) -> u32 {
    BYTES.with(|b| {
        let b = b.borrow();
        let text = core::str::from_utf8(&b[..(len as usize).min(b.len())]).unwrap_or("");
        with(|e| e.load_text(text)) as u32
    })
}

/// The save as text at `wte_bytes_ptr`; returns its length.
#[no_mangle]
pub extern "C" fn wte_save_text() -> usize {
    let s = with(|e| e.save_text());
    put_bytes(&s)
}

/// Takes the `frames` x `cycle` floats at `wte_in` as the table, with the `WT_MORPH_*` that filled it from `real`
/// frames of its own; 1 when taken.
#[no_mangle]
pub extern "C" fn wte_import(frames: u32, cycle: u32, morph: u32, real: u32) -> u32 {
    let len = (frames as usize).saturating_mul(cycle as usize) as u32;
    input(len, |v| {
        with(|e| e.import(v, frames as usize, cycle as usize, morph, real as usize))
    }) as u32
}

/// A pointer event (POINTER code) at (`x`, `y`) on a `w` x `h` px editor at `t_ms`: GESTURE EDIT when the table
/// changed, VIEW when only the view did.
#[no_mangle]
pub extern "C" fn wte_pointer(phase: u32, x: f32, y: f32, w: f32, h: f32, t_ms: f32) -> u32 {
    with(|e| e.pointer(Pointer::from_u32(phase), (x, y), (w, h), t_ms)) as u32
}

/// Runs WTE_OP `op`: GESTURE EDIT when the table changed, VIEW when only the view did.
#[no_mangle]
pub extern "C" fn wte_run(op: u32) -> u32 {
    WteOp::from_u32(op).map_or(0, |op| with(|e| e.run(op)) as u32)
}

/// 1 when WTE_OP `op` shows as on (a toggle, the morph, mask and brush in use).
#[no_mangle]
pub extern "C" fn wte_on(op: u32) -> u32 {
    WteOp::from_u32(op).is_some_and(|op| with(|e| e.is_on(op))) as u32
}

/// Sets the frame count (1..=256, the key frames spread over it); GESTURE EDIT when it changed.
#[no_mangle]
pub extern "C" fn wte_set_frames(n: u32) -> u32 {
    if with(|e| e.set_frames(n as usize)) {
        bass_synth_dsp::osc_view::Gesture::Edit as u32
    } else {
        0
    }
}

/// Steps the frame shown by `dir` (wrapping).
#[no_mangle]
pub extern "C" fn wte_step(dir: i32) {
    with(|e| e.step(dir));
}

#[no_mangle]
pub extern "C" fn wte_frames() -> u32 {
    with(|e| e.frames()) as u32
}

/// Text `kind` (WTE_TEXT code) at `wte_bytes_ptr`; returns its length.
#[no_mangle]
pub extern "C" fn wte_text(kind: u32) -> usize {
    let s = with(|e| e.text(kind as usize));
    put_bytes(&s)
}

/// The editor for a `w` x `h` canvas: DISPLAY_ITEM records at `wte_out_ptr`; returns the item count.
#[no_mangle]
pub extern "C" fn wte_view(w: f32, h: f32) -> usize {
    output(|o| with(|e| e.view(w, h, &mut o[..VIEW_ITEMS * ITEM_FLOATS])))
}

/// The table the frames make, frames x `WTE_CYCLE` floats at `wte_out_ptr`; returns the length.
#[no_mangle]
pub extern "C" fn wte_table() -> usize {
    output(|o| with(|e| e.table(o)) * WTE_CYCLE)
}

/// Evaluates `len` UTF-8 formula bytes written at `wte_bytes_in` across all frames of the editor.
/// Returns `Gesture::Edit` (2) on success; on error writes the UTF-8 error message to `wte_bytes_ptr`
/// and returns its negative byte length (`<= -1`).
#[no_mangle]
pub extern "C" fn wte_eval_formula(len: u32) -> i32 {
    let expr = BYTES.with(|b| {
        let b = b.borrow();
        let slice = &b[..(len as usize).min(b.len())];
        core::str::from_utf8(slice).map(str::to_owned)
    });
    let res = match expr {
        Ok(s) => with(|e| e.eval_formula(&s)),
        Err(_) => Err("formula is not valid UTF-8".into()),
    };
    match res {
        Ok(()) => Gesture::Edit as i32,
        Err(msg) => {
            let n = put_bytes(&msg);
            -(n.max(1) as i32)
        }
    }
}

/// Undoes the last wavetable edit; returns 1 when restored, 0 when the undo stack is empty.
#[no_mangle]
pub extern "C" fn wte_undo() -> i32 {
    with(|e| e.undo()) as i32
}

/// Redoes the last undone wavetable edit; returns 1 when restored, 0 when the redo stack is empty.
#[no_mangle]
pub extern "C" fn wte_redo() -> i32 {
    with(|e| e.redo()) as i32
}

/// 1 when the wavetable editor can undo, 0 otherwise.
#[no_mangle]
pub extern "C" fn wte_can_undo() -> u32 {
    with(|e| e.can_undo()) as u32
}

/// 1 when the wavetable editor can redo, 0 otherwise.
#[no_mangle]
pub extern "C" fn wte_can_redo() -> u32 {
    with(|e| e.can_redo()) as u32
}

/// Encodes all wavetable frames as a mono 32-bit float WAV file into `wte_bytes_ptr`;
/// returns the WAV byte length.
#[no_mangle]
pub extern "C" fn wte_export_wav(sample_rate: u32) -> i32 {
    let sr = if sample_rate == 0 {
        44_100
    } else {
        sample_rate.clamp(8_000, 192_000)
    };
    let pcm = with(|e| e.export_mono_pcm());
    let wav = wav_encode(&[&pcm], sr, SampleFormat::Float32);
    BYTES.with(|b| {
        let mut b = b.borrow_mut();
        *b = wav;
        b.len() as i32
    })
}

/// Number of built-in wavetable formula presets.
#[no_mangle]
pub extern "C" fn wte_formula_preset_count() -> u32 {
    FORMULA_PRESETS.len() as u32
}

/// Writes the name of built-in formula preset `idx` into `wte_bytes_ptr`; returns byte length.
#[no_mangle]
pub extern "C" fn wte_formula_preset_name(idx: u32) -> usize {
    FORMULA_PRESETS.get(idx as usize).map_or(0, |p| put_bytes(p.name))
}

/// Writes the expression of built-in formula preset `idx` into `wte_bytes_ptr`; returns byte length.
#[no_mangle]
pub extern "C" fn wte_formula_preset_expr(idx: u32) -> usize {
    FORMULA_PRESETS.get(idx as usize).map_or(0, |p| put_bytes(p.expr))
}

#[cfg(test)]
mod tests {
    use super::*;
    use bass_synth_dsp::osc_view::{Gesture, HarmOp};

    fn out(n: usize) -> Vec<f32> {
        unsafe { std::slice::from_raw_parts(wte_out_ptr(), n).to_vec() }
    }

    fn bytes(n: usize) -> String {
        unsafe { String::from_utf8(std::slice::from_raw_parts(wte_bytes_ptr(), n).to_vec()).unwrap() }
    }

    fn put(v: &[f32]) {
        unsafe { std::slice::from_raw_parts_mut(wte_in(v.len()), v.len()).copy_from_slice(v) }
    }

    fn put_text(s: &str) {
        unsafe { std::slice::from_raw_parts_mut(wte_bytes_in(s.len()), s.len()).copy_from_slice(s.as_bytes()) }
    }

    #[test]
    fn the_editor_goes_through_the_exports() {
        wte_reset(7);
        assert_eq!(wte_frames(), 16);
        assert_eq!(wte_set_frames(64), Gesture::Edit as u32);
        assert_eq!(wte_set_frames(64), 0);
        let n = wte_view(360.0, 520.0);
        assert!(n > 64 && n <= VIEW_ITEMS);
        wte_step(1);
        assert_eq!(bytes(wte_text(0)), "FRAME 2/64 · MORPH");
        assert_eq!(wte_run(WteOp::KeyFrame as u32), Gesture::Edit as u32);
        assert_eq!(wte_run(WteOp::DbScale as u32), Gesture::View as u32);
        assert_eq!(wte_on(WteOp::DbScale as u32), 1);
        assert_eq!(wte_run(999), 0);
        assert_eq!(
            wte_pointer(Pointer::Down as u32, 100.0, 300.0, 360.0, 520.0, 0.0),
            Gesture::Edit as u32
        );
        wte_pointer(Pointer::Up as u32, 100.0, 300.0, 360.0, 520.0, 1.0);
        assert_eq!(wte_table(), 64 * WTE_CYCLE);
        assert!(out(WTE_CYCLE).iter().any(|&v| v.abs() > 0.1));
        let saved = bytes(wte_save_text());
        wte_reset(7);
        put_text(&saved);
        assert_eq!(wte_load_text(saved.len() as u32), 1);
        assert_eq!(wte_frames(), 64);
        assert_eq!(bytes(wte_save_text()), saved);
        put_text("x");
        assert_eq!(wte_load_text(1), 0);
        // Saves of the harmonic editor and its two-frame forerunner
        let mut h = HarmEdit::default();
        h.select(3);
        h.run(HarmOp::RandomAll);
        put(&h.save());
        assert_eq!(wte_load(h.save().len() as u32), 1);
        assert_eq!(wte_frames(), 16);
        assert!(with(|e| e.is_key(3)));
        put(&[1.0, 0.0, 0.0, 1.0]);
        assert_eq!(wte_load_pair(2), 1);
        assert_eq!(with(|e| e.frame(15).0[1]), 1.0);
        // A played table read back
        let pcm: Vec<f32> = (0..3 * 256).map(|i| (i % 256) as f32 / 128.0 - 1.0).collect();
        put(&pcm);
        assert_eq!(wte_import(3, 256, 0, 3), 1);
        assert_eq!(wte_frames(), 3);
        assert!(wte_in(OUT_LEN + 1).is_null() && wte_bytes_in(BYTES_MAX + 1).is_null());
    }

    #[test]
    fn formula_undo_redo_and_wav_export_work() {
        wte_reset(11);
        assert_eq!(wte_can_undo(), 0);
        assert_eq!(wte_can_redo(), 0);
        assert!(wte_formula_preset_count() >= 8);
        assert!(wte_formula_preset_name(0) > 0);
        let expr_len = wte_formula_preset_expr(0);
        assert!(expr_len > 0);
        // Evaluate preset 0 directly from BYTES buffer
        assert_eq!(wte_eval_formula(expr_len as u32), Gesture::Edit as i32);
        assert_eq!(wte_can_undo(), 1);
        assert_eq!(wte_undo(), 1);
        assert_eq!(wte_can_redo(), 1);
        assert_eq!(wte_redo(), 1);
        // Invalid formula returns negative error length and writes message
        put_text("sin(");
        let err = wte_eval_formula(4);
        assert!(err < 0);
        assert!(!bytes((-err) as usize).is_empty());
        // Export WAV starts with RIFF..WAVE header
        let wav_len = wte_export_wav(48_000);
        assert!(wav_len > 44);
        let header = unsafe { std::slice::from_raw_parts(wte_bytes_ptr(), 12) };
        assert_eq!(&header[0..4], b"RIFF");
        assert_eq!(&header[8..12], b"WAVE");
    }
}

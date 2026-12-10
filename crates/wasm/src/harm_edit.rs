//! The harmonic editor of the user wavetable (`bass_synth_dsp::osc_view::HarmEdit`), held in the page's own wasm
//! instance: the shell forwards pointer events and menu picks, paints the DISPLAY_ITEM list `harm_view` returns
//! and sends the table `harm_table` builds to the audio side. Floats go in through `harm_in_ptr` and come out
//! through `harm_out_ptr`.

use bass_synth_dsp::osc_view::{HarmEdit, HarmOp, Pointer, HARM_BINS, HARM_FRAMES, HARM_SAVE_LEN, ITEM_FLOATS};
use bass_synth_dsp::wavetable::{WT_FRAMES, WT_SIZE};
use std::cell::RefCell;

/// Most display items of one view.
const VIEW_ITEMS: usize = HARM_FRAMES + 2 * HARM_BINS + 8;
const IN_LEN: usize = if HARM_SAVE_LEN > HARM_FRAMES * 2 * HARM_BINS {
    HARM_SAVE_LEN
} else {
    HARM_FRAMES * 2 * HARM_BINS
};

thread_local! {
    static EDIT: RefCell<HarmEdit> = RefCell::new(HarmEdit::default());
    static IN: RefCell<Vec<f32>> = RefCell::new(vec![0.0; IN_LEN]);
    static OUT: RefCell<Vec<f32>> = RefCell::new(vec![0.0; WT_FRAMES * WT_SIZE]);
}

fn with<R>(f: impl FnOnce(&mut HarmEdit) -> R) -> R {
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

/// Where the shell writes floats for `harm_load`, `harm_load_pair` and `harm_import` (`IN_LEN` of them).
#[no_mangle]
pub extern "C" fn harm_in_ptr() -> *mut f32 {
    IN.with(|b| b.borrow_mut().as_mut_ptr())
}

/// Where `harm_view`, `harm_table` and `harm_save` leave their floats.
#[no_mangle]
pub extern "C" fn harm_out_ptr() -> *const f32 {
    OUT.with(|b| b.borrow().as_ptr())
}

/// A new editor: a saw on the first frame turning into a square on the last; `seed` drives its random ops.
#[no_mangle]
pub extern "C" fn harm_reset(seed: u32) {
    with(|e| {
        *e = HarmEdit::default();
        e.reseed(seed);
    });
}

/// Loads `len` floats `harm_save` wrote; 1 when taken.
#[no_mangle]
pub extern "C" fn harm_load(len: u32) -> u32 {
    input(len, |v| with(|e| e.load(v))) as u32
}

/// Levels of the first and the last frame, `n` each, from the input (the two-frame editor of earlier versions).
#[no_mangle]
pub extern "C" fn harm_load_pair(n: u32) -> u32 {
    let n = (n as usize).min(HARM_BINS);
    input(2 * n as u32, |v| {
        if v.len() < 2 * n {
            return 0;
        }
        with(|e| *e = HarmEdit::from_pair(&v[..n], &v[n..2 * n]));
        1
    })
}

/// Takes `len` floats `engine_wt_harm_import` wrote: every frame a key; 1 when taken.
#[no_mangle]
pub extern "C" fn harm_import(len: u32) -> u32 {
    input(len, |v| with(|e| e.import(v))) as u32
}

/// A pointer event (POINTER code) at (`x`, `y`) on a `w` x `h` px editor: GESTURE EDIT when the table changed,
/// VIEW when only the view did.
#[no_mangle]
pub extern "C" fn harm_pointer(phase: u32, x: f32, y: f32, w: f32, h: f32) -> u32 {
    with(|e| e.pointer(Pointer::from_u32(phase), (x, y), (w, h))) as u32
}

/// Runs HARM_OP `op`: GESTURE EDIT when the table changed.
#[no_mangle]
pub extern "C" fn harm_run(op: u32) -> u32 {
    HarmOp::from_u32(op).map_or(0, |op| with(|e| e.run(op)) as u32)
}

/// Steps the frame shown by `dir` (wrapping).
#[no_mangle]
pub extern "C" fn harm_step(dir: i32) {
    with(|e| e.step(dir));
}

/// The frame shown.
#[no_mangle]
pub extern "C" fn harm_frame() -> u32 {
    with(|e| e.cur) as u32
}

/// 1 when frame `f` is a key frame (0 while it is made from its neighbours).
#[no_mangle]
pub extern "C" fn harm_is_key(f: u32) -> u32 {
    with(|e| e.is_key(f as usize)) as u32
}

/// The editor for a `w` x `h` canvas: DISPLAY_ITEM records at `harm_out_ptr`; returns the item count.
#[no_mangle]
pub extern "C" fn harm_view(w: f32, h: f32) -> usize {
    output(|o| with(|e| e.view(w, h, &mut o[..VIEW_ITEMS * ITEM_FLOATS])))
}

/// The table the frames make, `WT_FRAMES` x `WT_SIZE` floats at `harm_out_ptr`; returns the length.
#[no_mangle]
pub extern "C" fn harm_table() -> usize {
    output(|o| {
        with(|e| e.table(o));
        WT_FRAMES * WT_SIZE
    })
}

/// Everything the editor holds, for `harm_load`, at `harm_out_ptr`; returns the length.
#[no_mangle]
pub extern "C" fn harm_save() -> usize {
    output(|o| {
        let v = with(|e| e.save());
        o[..v.len()].copy_from_slice(&v);
        v.len()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use bass_synth_dsp::osc_view::{Gesture, HarmRow};

    fn out(n: usize) -> Vec<f32> {
        unsafe { std::slice::from_raw_parts(harm_out_ptr(), n).to_vec() }
    }

    fn put(v: &[f32]) {
        unsafe { std::slice::from_raw_parts_mut(harm_in_ptr(), v.len()).copy_from_slice(v) }
    }

    #[test]
    fn the_editor_goes_through_the_exports() {
        harm_reset(7);
        assert_eq!((harm_is_key(0), harm_is_key(1), harm_is_key(15)), (1, 0, 1));
        let n = harm_view(320.0, 200.0);
        assert!(n > HARM_FRAMES && n <= VIEW_ITEMS);
        harm_step(1);
        assert_eq!(harm_frame(), 1);
        assert_eq!(
            harm_pointer(Pointer::Down as u32, 100.0, 60.0, 320.0, 200.0),
            Gesture::Edit as u32
        );
        harm_pointer(Pointer::Up as u32, 100.0, 60.0, 320.0, 200.0);
        assert_eq!(harm_is_key(1), 1);
        assert_eq!(harm_run(HarmOp::KeyFrame as u32), Gesture::Edit as u32);
        assert_eq!(harm_is_key(1), 0);
        assert_eq!(harm_run(99), 0);
        assert_eq!(harm_table(), WT_FRAMES * WT_SIZE);
        assert!(out(WT_SIZE).iter().any(|&v| v.abs() > 0.1));
        let saved = out(harm_save());
        assert_eq!(saved.len(), HARM_SAVE_LEN);
        harm_reset(7);
        harm_run(HarmOp::ClearAll as u32);
        put(&saved);
        assert_eq!(harm_load(saved.len() as u32), 1);
        assert_eq!(out(harm_save()), saved);
        assert_eq!(harm_load(3), 0);
        put(&[1.0, 0.0, 0.0, 1.0]);
        assert_eq!(harm_load_pair(2), 1);
        let first = with(|e| e.frame(0).0);
        assert_eq!(&first[..2], &[1.0, 0.0]);
        assert_eq!(with(|e| e.frame(15).0)[1], 1.0);
        put(&vec![0.5; HARM_FRAMES * 2 * HARM_BINS]);
        assert_eq!(harm_import((HARM_FRAMES * 2 * HARM_BINS) as u32), 1);
        assert!((0..HARM_FRAMES as u32).all(|f| harm_is_key(f) == 1));
        assert_eq!(with(|e| e.row), HarmRow::Levels);
    }
}

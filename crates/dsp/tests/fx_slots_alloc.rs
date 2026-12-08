//! The FX rack with copies and latency compensation runs without taking memory: copies and
//! compensating delays are built by the edits, never by the audio path.

use bass_synth_dsp::fx::{M_COMP, M_DELAY, M_DIST, M_REVERB, X2_COMP_MODE};
use bass_synth_dsp::BassSynthEngine;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

thread_local! {
    static COUNTS: Cell<(usize, usize)> = const { Cell::new((0, 0)) };
}

fn bump(alloc: usize, free: usize) {
    let _ = COUNTS.try_with(|c| {
        let (a, f) = c.get();
        c.set((a + alloc, f + free));
    });
}

fn counts() -> (usize, usize) {
    COUNTS.with(|c| c.get())
}

struct Counting;

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        bump(1, 0);
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        bump(0, 1);
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        bump(1, 0);
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        bump(1, 1);
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

#[test]
fn slot_rack_with_copies_runs_without_allocating() {
    let mut e = BassSynthEngine::new(48_000.0);
    e.fx_rack_init();
    for (m, bus) in [(M_DIST, 0), (M_DELAY, 0), (M_COMP, 1), (M_REVERB, 2)] {
        assert!(e.fx_slot_add(m as usize, bus));
    }
    assert!(e.fx_slot_duplicate(0, 0));
    assert!(e.fx_slot_duplicate(0, 2));
    assert!(e.fx_slot_add(M_DIST as usize, 1));
    e.set_param(2000 + X2_COMP_MODE as u32, 2.0);
    e.set_param(2058, 0.5);
    e.set_param(2060, 0.5);
    let (mut l, mut r) = ([0.0_f32; 128], [0.0_f32; 128]);
    e.note_on(40, 1.0);
    e.process_block(&mut l, &mut r);
    let mut used = 0;
    let mut peak = 0.0_f32;
    for k in 0..300 {
        if k == 150 {
            e.note_on(47, 0.8);
        }
        let before = counts();
        e.process_block(&mut l, &mut r);
        let after = counts();
        used += after.0 - before.0;
        peak = l.iter().chain(&r).fold(peak, |m, v| m.max(v.abs()));
    }
    assert_eq!(used, 0);
    assert!(peak > 1e-4 && peak.is_finite());
}

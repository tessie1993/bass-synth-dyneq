//! The convolver's audio path takes no memory and gives none back: every buffer is sized when the
//! state is built, kernels arrive as `Arc`s made elsewhere, and a replaced kernel is parked until
//! the host collects it between blocks.

use bass_synth_dsp::fx::convolve::prepare::Shape;
use bass_synth_dsp::fx::convolve::rt::Convolver;
use bass_synth_dsp::fx::convolve::{builtin_kernel, IrSource};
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

fn run(c: &mut Convolver, n: usize, acc: &mut f32) -> (usize, usize) {
    let before = counts();
    for i in 0..n {
        let x = (i as f32 * 0.013).sin() * 0.5;
        let (l, r) = c.process(x, -x);
        *acc += l + r;
    }
    let after = counts();
    (after.0 - before.0, after.1 - before.1)
}

#[test]
fn the_convolver_neither_allocates_nor_frees_while_it_runs_and_swaps_kernels() {
    let sr = 48_000.0;
    let (a, _) = builtin_kernel(0, sr, &Shape::default());
    let (b, _) = builtin_kernel(1, sr, &Shape::default());
    let mut c = Convolver::new(sr);
    c.install(a.clone());
    let mut acc = 0.0;
    assert_eq!(run(&mut c, 20_000, &mut acc), (0, 0));
    c.install(b);
    assert_eq!(
        run(&mut c, 60_000, &mut acc),
        (0, 0),
        "through the crossfade and the old kernel's retirement"
    );
    c.install(a);
    assert_eq!(run(&mut c, 60_000, &mut acc), (0, 0));
    assert!(acc.is_finite());
}

#[test]
fn an_engine_with_the_convolver_in_the_rack_renders_without_allocating() {
    let sr = 48_000.0;
    let mut e = BassSynthEngine::new(sr);
    e.init_patch();
    // Preparation happens between blocks, as the worklet host does it.
    e.conv.inline = false;
    e.set_param(2176, 1.0);
    let serve = |e: &mut BassSynthEngine| {
        if let Some(req) = e.conv_request() {
            let i = match req.source {
                IrSource::Builtin(i) => i,
                IrSource::User(_) => 0,
            };
            let (k, rep) = builtin_kernel(i, sr, &req.shape);
            assert!(e.conv_install(req.token, k, rep));
        }
    };
    serve(&mut e);
    e.note_on(45, 0.9);
    let (mut l, mut r) = ([0.0_f32; 128], [0.0_f32; 128]);
    let mut allocs = 0;
    let mut peak = 0.0_f32;
    for block in 0..600 {
        if block == 200 {
            // DECAY moves: a new kernel, crossfaded in on the audio thread.
            e.set_param(2185, 0.4);
            serve(&mut e);
        }
        let before = counts().0;
        e.process_block(&mut l, &mut r);
        allocs += counts().0 - before;
        peak = l.iter().chain(&r).fold(peak, |m, v| m.max(v.abs()));
    }
    assert_eq!(allocs, 0);
    assert!(peak > 0.01 && peak.is_finite());
}

use bass_synth_dsp::math::Rng;
use bass_synth_dsp::osc::{OscParams, OscState, SampleLibrary};
use bass_synth_dsp::wavetable::{WavetableLibrary, NUM_WT_BANKS, NUM_WT_USER_SLOTS, WT_FRAMES, WT_SIZE};
use bass_synth_dsp::BassSynthEngine;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

thread_local! {
    static ALLOCS: Cell<usize> = const { Cell::new(0) };
}

fn count() {
    let _ = ALLOCS.try_with(|c| c.set(c.get() + 1));
}

fn allocs() -> usize {
    ALLOCS.with(|c| c.get())
}

struct Counting;

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count();
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        count();
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        count();
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

#[test]
fn loading_a_table_and_playing_it_allocate_nothing() {
    let mut wt = WavetableLibrary::new();
    let samples = SampleLibrary::new();
    let table: Vec<f32> = (0..WT_FRAMES * WT_SIZE)
        .map(|i| 1.0 - 2.0 * (i % WT_SIZE) as f32 / WT_SIZE as f32)
        .collect();
    let mut rng = Rng::new(7);
    let mut osc = OscState::new();
    let mut acc = 0.0_f32;

    let before = allocs();
    for slot in 0..NUM_WT_USER_SLOTS {
        wt.set_user_slot(slot, &table);
    }
    wt.set_user(&table);
    for b in 0..NUM_WT_BANKS + NUM_WT_USER_SLOTS {
        let bank = wt.bank(b);
        let (mut inc, mut phase) = (1e-5_f32, 0.0_f32);
        while inc < 0.6 {
            let cur = bank.cursor(phase, inc);
            acc += bank.read(&cur, phase);
            phase = (phase + 0.377).fract();
            inc *= 1.01;
        }
        let p = OscParams {
            bank: b,
            unison: 5,
            ..Default::default()
        };
        osc.note_on(&p, &mut rng, false);
        for _ in 0..2048 {
            acc += osc
                .process_sample(
                    &p, 110.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, &wt, &samples, 48_000.0, &mut rng,
                )
                .0;
        }
    }
    let after = allocs();

    assert_eq!(after - before, 0);
    assert!(acc.is_finite());
}

#[test]
fn an_engine_builds_banks_under_a_held_note_without_allocating() {
    let mut e = BassSynthEngine::new(48_000.0);
    e.init_patch();
    let table: Vec<f32> = (0..WT_FRAMES * WT_SIZE)
        .map(|i| (std::f32::consts::TAU * 3.0 * (i % WT_SIZE) as f32 / WT_SIZE as f32).sin())
        .collect();
    let (mut l, mut r) = ([0.0_f32; 128], [0.0_f32; 128]);
    let mut used = 0;
    let mut peak = 0.0_f32;
    let mut run = |e: &mut BassSynthEngine, blocks: usize, used: &mut usize| {
        for _ in 0..blocks {
            let before = allocs();
            e.process_block(&mut l, &mut r);
            *used += allocs() - before;
            peak = l.iter().chain(&r).fold(peak, |m, v| m.max(v.abs()));
        }
    };
    e.note_on(45, 0.9);
    run(&mut e, 1, &mut used);
    assert_eq!(e.wt_lib.lane_playing(0), Some(0));
    e.set_param(102, 3.0);
    run(&mut e, 40, &mut used);
    assert_eq!(e.wt_lib.lane_playing(0), Some(0), "bank 0 plays while bank 3 builds");
    let before = allocs();
    e.load_user_wavetable_slot(2, &table);
    used += allocs() - before;
    e.set_param(120, 1.0);
    e.set_param(121, 0.0);
    e.set_param(122, (NUM_WT_BANKS + 2) as f32);
    run(&mut e, 300, &mut used);

    assert_eq!(used, 0);
    assert!(peak.is_finite());
    assert_eq!(e.wt_lib.lane_playing(0), Some(3));
    assert_eq!(e.wt_lib.lane_playing(1), Some(NUM_WT_BANKS + 2));
    assert_eq!(e.wt_lib.lane_playing(2), None);
}

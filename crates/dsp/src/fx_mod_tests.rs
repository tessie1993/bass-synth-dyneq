//! FX parameters as matrix destinations.

use crate::fx::{fx_mod_spec, FxParams, FxRack, FX_MODULES};
use crate::modulation::{is_mod_dest, NUM_MOD_SLOTS};
use crate::BassSynthEngine;
use std::f32::consts::TAU;

const SR: f32 = 48_000.0;
const BLOCK: usize = 128;
/// On switches of the 13 modules (dist, hyper, ott, delay, chorus, flanger, phaser, reverb, comp, eq, shift, filter, util).
const ON: [u32; FX_MODULES] = [270, 275, 280, 283, 1440, 1445, 1450, 1455, 1460, 1470, 1480, 2053, 2054];

fn fx_ids() -> Vec<u32> {
    (270..=287).chain(1400..=1484).chain(2000..=2199).filter(|&id| is_mod_dest(id)).collect()
}

fn engine(setup: &[(u32, f32)]) -> BassSynthEngine {
    let mut e = BassSynthEngine::new(SR);
    e.init_patch();
    for &id in &ON {
        e.set_param(id, 0.0);
    }
    // LFO 1: free running sine at 2 Hz
    for (id, v) in [(234, 0.0), (233, 2.0), (232, 0.0)] {
        e.set_param(id, v);
    }
    for &(id, v) in setup {
        e.set_param(id, v);
    }
    e
}

fn route(e: &mut BassSynthEngine, slot: u32, src: f32, dest: u32, amount: f32) {
    let b = 800 + slot * 8;
    e.set_param(b, src);
    e.set_param(b + 1, dest as f32);
    e.set_param(b + 2, amount);
    e.set_param(b + 3, 1.0);
    assert_eq!(e.get_param(b + 1), dest as f32, "{dest} accepted as destination");
}

fn render(e: &mut BassSynthEngine, blocks: usize) -> Vec<f32> {
    let (mut l, mut r) = ([0.0_f32; BLOCK], [0.0_f32; BLOCK]);
    let mut out = Vec::with_capacity(blocks * BLOCK * 2);
    for _ in 0..blocks {
        e.process_block(&mut l, &mut r);
        for i in 0..BLOCK {
            out.push(l[i]);
            out.push(r[i]);
        }
    }
    out
}

fn mean_diff(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| (x - y).abs()).sum::<f32>() / a.len() as f32
}

#[test]
fn every_rack_module_follows_an_lfo_on_one_of_its_params() {
    // (module setup, destination)
    let cases: [(&[(u32, f32)], u32); 14] = [
        (&[(270, 1.0), (2070, 1.0)], 2072),
        (&[(275, 1.0)], 2076),
        (&[(280, 1.0)], 2080),
        (&[(283, 1.0), (286, 0.5)], 284),
        (&[(1440, 1.0), (1443, 1.0)], 2098),
        (&[(1445, 1.0)], 2104),
        (&[(1450, 1.0)], 2107),
        (&[(1455, 1.0), (1459, 0.5)], 2112),
        (&[(1460, 1.0), (1461, -40.0)], 1462),
        (&[(1470, 1.0), (1471, 12.0)], 1472),
        (&[(1480, 1.0)], 2026),
        (&[(2053, 1.0), (2128, 0.5)], 2127),
        (&[(2054, 1.0)], 2143),
        (&[(1455, 1.0), (2039, 1.0), (1459, 1.0)], 2058),
    ];
    for (setup, dest) in cases {
        let mut plain = engine(setup);
        let mut modded = engine(setup);
        route(&mut modded, 0, 4.0, dest, 0.8);
        plain.note_on(45, 1.0);
        modded.note_on(45, 1.0);
        let a = render(&mut plain, 200);
        let b = render(&mut modded, 200);
        let peak = b.iter().fold(0.0_f32, |m, v| m.max(v.abs()));
        assert!(b.iter().all(|v| v.is_finite()), "{dest}: finite");
        assert!(peak > 0.01 && peak <= 1.0, "{dest}: peak {peak}");
        let d = mean_diff(&a, &b);
        assert!(d > 1e-3, "{dest}: LFO changes the output ({d})");
    }
}

#[test]
fn every_fx_destination_moves_its_effective_value() {
    let ids = fx_ids();
    assert!(ids.len() >= 95, "{} FX destinations", ids.len());
    let mut setup: Vec<(u32, f32)> = ON.iter().map(|&id| (id, 1.0)).collect();
    setup.extend([(2140, 1.0), (2070, 1.0), (2058, 0.3), (2060, 0.3)]);
    for &id in &ids {
        let mut e = engine(&setup);
        let base = *e.fx_params.mod_target(id).unwrap();
        route(&mut e, 0, 4.0, id, 0.5);
        e.note_on(45, 1.0);
        let (mut l, mut r) = ([0.0_f32; BLOCK], [0.0_f32; BLOCK]);
        let mut moved = 0.0_f32;
        let spec = fx_mod_spec(id).unwrap();
        for _ in 0..120 {
            e.process_block(&mut l, &mut r);
            assert!(l.iter().chain(r.iter()).all(|v| v.is_finite()), "{id}: finite");
            let v = *e.fx_eff.mod_target(id).unwrap();
            assert!(v >= spec.min - 1e-3 && v <= spec.max + 1e-3, "{id}: {v} inside {}..{}", spec.min, spec.max);
            moved = moved.max((v - base).abs() / (spec.max - spec.min));
        }
        assert!(moved > 0.05, "{id}: effective value follows the LFO ({moved})");
    }
}

#[test]
fn discrete_fx_params_are_not_destinations() {
    let mut discrete: Vec<u32> = vec![270, 271, 275, 280, 283, 1440, 1444, 1445, 1450, 1455, 1460, 1466, 1470, 1478, 1480, 1484];
    discrete.extend(1400..=1430);
    discrete.extend(2000..=2012);
    discrete.extend(2032..=2044);
    discrete.extend([2048, 2049, 2053, 2054, 2055, 2056, 2070, 2077, 2078, 2086, 2087, 2091, 2092, 2093]);
    discrete.extend([2106, 2116, 2118, 2126, 2131, 2136, 2137, 2140]);
    let mut e = BassSynthEngine::new(SR);
    for id in discrete {
        assert!(!is_mod_dest(id), "{id} is discrete");
        e.set_param(801, id as f32);
        assert_eq!(e.get_param(801), 0.0, "{id} rejected by the matrix");
    }
}

/// Largest sample-to-sample step of the left channel after the first `skip` samples.
fn max_step(out: &[(f32, f32)], skip: usize) -> f32 {
    out.windows(2).skip(skip).map(|w| (w[1].0 - w[0].0).abs()).fold(0.0, f32::max)
}

/// The rack on a two-sine input while `id` follows a 0.5 Hz sine LFO through the same mapping the engine uses.
fn sweep(p: &FxParams, id: u32, amount: f32, n: usize) -> Vec<(f32, f32)> {
    let spec = fx_mod_spec(id).unwrap();
    let mut rack = FxRack::new(SR);
    (0..n)
        .map(|i| {
            let t = i as f32 / SR;
            let x = 0.3 * (TAU * 110.0 * t).sin() + 0.2 * (TAU * 880.0 * t).sin();
            let mut q = *p;
            q.apply_mod(id, &spec, amount * (TAU * 0.5 * t).sin());
            let o = rack.process_sample(x, x, &q, 0.0);
            assert!(o.0.is_finite() && o.1.is_finite());
            o
        })
        .collect()
}

fn bare() -> FxParams {
    let mut p = FxParams::default();
    p.dist_enabled = false;
    p.hyper_enabled = false;
    p.ott_enabled = false;
    p.mono_below_hz = 20.0;
    p
}

// The input moves at most 0.3*2pi*110/sr + 0.2*2pi*880/sr = 0.0273 per sample. A wet path at unity can
// at most double that, and a sweep that pitch-shifts the echoes by up to 2x doubles it again: 0.11.
// A discontinuity (jumping read head, coefficient step on a resonant filter) jumps by the signal
// amplitude, 0.3..1.0, an order of magnitude above.
const STEP_LIMIT: f32 = 0.11;

#[test]
fn delay_time_sweep_does_not_click() {
    let mut p = bare();
    p.delay_enabled = true;
    p.delay_mix = 0.5;
    p.delay_feedback = 0.4;
    for (id, amount) in [(284, 0.4), (2090, 0.4), (2088, 0.5)] {
        let mut q = p;
        q.x2[87] = 0.0;
        let out = sweep(&q, id, amount, 4 * SR as usize);
        let step = max_step(&out, 2400);
        assert!(step < STEP_LIMIT, "{id}: largest step {step}");
        let still = max_step(&sweep(&q, id, 0.0, 4 * SR as usize), 2400);
        assert!(step < still * 2.5, "{id}: {step} vs unmodulated {still}");
    }
}

#[test]
fn filter_cutoff_sweep_does_not_click() {
    let mut p = bare();
    p.x2[53] = 1.0;
    p.x2[128] = 0.6;
    for (id, amount) in [(2127, 1.0), (2072, 1.0), (2138, 1.0), (2139, 1.0), (2101, 1.0), (1472, 1.0)] {
        let mut q = p;
        q.x2[54] = 1.0;
        q.x2[70] = 1.0;
        q.dist_enabled = id == 2072;
        q.dist_drive = 0.0;
        q.dist_mix = 1.0;
        q.dist_split_hz = 20.0;
        q.ext[0] = if id == 2101 { 1.0 } else { 0.0 };
        q.ext[30] = if id == 1472 { 1.0 } else { 0.0 };
        q.ext[31] = 12.0;
        let out = sweep(&q, id, amount, 4 * SR as usize);
        let step = max_step(&out, 2400);
        assert!(step < STEP_LIMIT, "{id}: largest step {step}");
    }
}

/// Sub sine at 220 Hz through the engine while a 2 Hz square LFO (shape 7) drives `dest`: (modulated, unmodulated) largest step.
fn square_lfo_steps(setup: &[(u32, f32)], dest: u32, amount: f32) -> (f32, f32) {
    let run = |amount: f32| {
        let mut e = engine(setup);
        for (id, v) in [(100, 0.0), (160, 1.0), (161, 0.0), (162, 0.0), (163, 0.8), (231, 7.0)] {
            e.set_param(id, v);
        }
        route(&mut e, 0, 4.0, dest, amount);
        e.set_param(803, 0.0);
        e.note_on(57, 1.0);
        let out = render(&mut e, 1500);
        let frames: Vec<&[f32]> = out.chunks(2).collect();
        frames.windows(2).skip(9600).map(|w| (w[1][0] - w[0][0]).abs().max((w[1][1] - w[0][1]).abs())).fold(0.0, f32::max)
    };
    (run(amount), run(0.0))
}

// A 220 Hz sine moves by at most A*2pi*220/sr = 0.029*A per sample. Gliding the delay time pitch-shifts
// the echoes while it moves (a 88 ms jump spread over the tape glide is a ~3x speed-up at its fastest),
// so steps may grow a few times; a hard jump of the read head, of a filter state or a delay restarting
// from a stale buffer after its mix touched zero moves by up to the
// full 2*A, about 70 times the unmodulated step. 5x separates the two with room on both sides.
#[test]
fn square_lfo_on_delay_time_and_cutoff_does_not_click() {
    for (setup, dest, amount) in [
        (&[(283, 1.0), (286, 1.0), (2095, 1.0)][..], 284, 0.1),
        (&[(283, 1.0), (286, 1.0), (2095, 1.0), (2087, 0.0)][..], 2090, 0.1),
        (&[(2053, 1.0), (2128, 0.5), (2127, 400.0)][..], 2127, 0.6),
        (&[(283, 1.0), (286, 0.0), (2095, 1.0)][..], 286, 1.0),
    ] {
        let (step, still) = square_lfo_steps(setup, dest, amount);
        assert!(still > 0.005, "{dest}: signal present");
        assert!(step < still * 5.0, "{dest}: largest step {step} vs unmodulated {still}");
    }
}

#[test]
fn global_fx_follow_the_newest_voice_and_glide_on_handoff() {
    let mut e = engine(&[(2053, 1.0), (2401, 8.0), (2, 0.0)]);
    route(&mut e, 0, 12.0, 2127, 1.0);
    e.set_param(803, 0.0);
    let ln_t = |hz: f32| (hz / 20.0).ln() / 1000.0_f32.ln();
    let (mut l, mut r) = ([0.0_f32; 1], [0.0_f32; 1]);
    let mut run = |e: &mut BassSynthEngine, n: usize, track: &mut Vec<f32>| {
        for _ in 0..n {
            e.process_block(&mut l, &mut r);
            track.push(ln_t(e.fx_eff.x2[127]));
        }
    };
    let mut track = Vec::new();
    e.note_on(40, 1.0);
    run(&mut e, 4800, &mut track);
    let loud = *track.last().unwrap();
    e.note_on(47, 0.1);
    let from = track.len();
    run(&mut e, 4800, &mut track);
    let soft = *track.last().unwrap();
    // Velocity 1.0 then 0.1 on a unipolar slot: the newest note decides, it is not the sum of both
    assert!((loud - 1.0).abs() < 1e-3, "{loud}");
    let base = ln_t(1200.0);
    assert!((soft - (base + 0.1)).abs() < 1e-3, "{soft} vs {}", base + 0.1);
    let worst = track[from..].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
    assert!(worst < 0.012, "handoff glides instead of jumping: {worst} per sample");
    // Silence holds the last value instead of snapping back
    e.all_notes_off();
    run(&mut e, 9600, &mut track);
    assert!((track.last().unwrap() - soft).abs() < 1e-3);
}

#[test]
fn unmodulated_engine_keeps_fx_slots_idle() {
    let mut e = engine(&[]);
    assert!(e.fx_mod_raw.iter().chain(e.fx_mod_smooth.iter()).all(|v| *v == 0.0));
    route(&mut e, 3, 4.0, 2127, 0.5);
    e.note_on(40, 1.0);
    render(&mut e, 10);
    assert!(e.fx_mod_raw[3] != 0.0);
    e.set_param(800 + 3 * 8 + 4, 1.0);
    render(&mut e, 1);
    assert_eq!(e.fx_mod_smooth.iter().filter(|v| **v != 0.0).count(), 0);
    assert_eq!(NUM_MOD_SLOTS, e.fx_mod_raw.len());
}

//! FX parameters as matrix destinations.

use crate::fx::{fx_mod_spec, fx_switch_spec, FxParams, FxRack, FX_MODULES};
use crate::modulation::{is_mod_dest, NUM_MOD_SLOTS};
use crate::BassSynthEngine;
use std::f32::consts::TAU;

const SR: f32 = 48_000.0;
const BLOCK: usize = 128;
/// On switches of the 14 modules (dist, hyper, ott, delay, chorus, flanger, phaser, reverb, comp, eq, shift, filter, util,
/// convolve).
const ON: [u32; FX_MODULES] = [
    270, 275, 280, 283, 1440, 1445, 1450, 1455, 1460, 1470, 1480, 2053, 2054, 2176,
];

fn fx_ids() -> Vec<u32> {
    (270..=287)
        .chain(1400..=1484)
        .chain(2000..=2199)
        .filter(|&id| is_mod_dest(id))
        .collect()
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
    let cases: [(&[(u32, f32)], u32); 15] = [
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
        (&[(2176, 1.0), (2188, 0.5)], 2179),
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
    let ids: Vec<u32> = fx_ids().into_iter().filter(|&id| fx_mod_spec(id).is_some()).collect();
    assert!(ids.len() >= 95, "{} FX destinations", ids.len());
    let mut setup: Vec<(u32, f32)> = ON.iter().map(|&id| (id, 1.0)).collect();
    setup.extend([(2140, 1.0), (2070, 1.0), (2058, 0.3), (2060, 0.3)]);
    for &id in &ids {
        let mut e = engine(&setup);
        let base = *e.params.fx_params.mod_target(id).unwrap();
        route(&mut e, 0, 4.0, id, 1.0);
        e.note_on(45, 1.0);
        let (mut l, mut r) = ([0.0_f32; BLOCK], [0.0_f32; BLOCK]);
        let mut moved = 0.0_f32;
        let spec = fx_mod_spec(id).unwrap();
        for _ in 0..120 {
            e.process_block(&mut l, &mut r);
            assert!(l.iter().chain(r.iter()).all(|v| v.is_finite()), "{id}: finite");
            let v = *e.fx_eff.mod_target(id).unwrap();
            assert!(
                v >= spec.min - 1e-3 && v <= spec.max + 1e-3,
                "{id}: {v} inside {}..{}",
                spec.min,
                spec.max
            );
            moved = moved.max((v - base).abs() / (spec.max - spec.min));
        }
        assert!(moved > 0.05, "{id}: effective value follows the LFO ({moved})");
    }
}

#[test]
fn fx_buttons_and_selectors_are_destinations_but_rack_order_is_not() {
    let mut switches: Vec<u32> = vec![270, 271, 275, 280, 283, 1440, 1445, 1450, 1455, 1460, 1470, 1480];
    switches.extend(1420..=1430);
    switches.extend(2000..=2013);
    switches.extend(2032..=2045);
    switches.extend([
        2053, 2054, 2055, 2056, 2057, 2070, 2077, 2078, 2086, 2087, 2091, 2092, 2093,
    ]);
    switches.extend([2176, 2182, 2183]);
    switches.extend([2106, 2116, 2118, 2126, 2136, 2137, 2140]);
    let mut e = BassSynthEngine::new(SR);
    for id in switches {
        assert!(
            is_mod_dest(id) && fx_switch_spec(id).is_some(),
            "{id} is a switch destination"
        );
        e.set_param(801, id as f32);
        assert_eq!(e.get_param(801), id as f32, "{id} accepted by the matrix");
    }
    let mut excluded: Vec<u32> = (1400..=1410).collect();
    excluded.extend([1444, 1466, 1478, 1484, 2048, 2049, 2050, 2131]);
    // The impulse and the controls that reshape it are prepared off the audio thread.
    excluded.extend([2177, 2178, 2180, 2184, 2185, 2186]);
    for id in excluded {
        assert!(!is_mod_dest(id), "{id} is not a destination");
        e.set_param(801, id as f32);
        assert_eq!(e.get_param(801), 0.0, "{id} rejected by the matrix");
    }
}

/// Dist on at full drive and mix (stateless at split 20 Hz, no filter) on a sub sine.
fn dist_rig() -> BassSynthEngine {
    let mut e = engine(&[(270, 1.0), (272, 1.0), (273, 1.0), (274, 20.0), (2070, 0.0), (271, 1.0)]);
    for (id, v) in [(100, 0.0), (160, 1.0), (161, 0.0), (162, 0.0), (163, 0.8)] {
        e.set_param(id, v);
    }
    e
}

#[test]
fn square_lfo_on_a_module_bypass_toggles_it_at_the_lfo_rate() {
    let mut plain = dist_rig();
    let mut modded = dist_rig();
    modded.set_param(231, 7.0);
    route(&mut modded, 0, 4.0, 2000, 1.0);
    modded.set_param(803, 0.0);
    plain.note_on(45, 1.0);
    modded.note_on(45, 1.0);
    let (mut edges, mut last) = (0, 0.0);
    let (mut on_diff, mut off_diff, mut n_on, mut n_off) = (0.0, 0.0, 0, 0);
    let mut peak = 0.0_f32;
    for _ in 0..(SR as usize / BLOCK) {
        let a = render(&mut plain, 1);
        let b = render(&mut modded, 1);
        peak = b.iter().fold(peak, |m, v| m.max(v.abs()));
        assert!(b.iter().all(|v| v.is_finite()));
        let byp = modded.fx_eff.x2[0];
        if byp != last {
            edges += 1;
            last = byp;
        } else if byp >= 0.5 {
            off_diff += mean_diff(&a, &b);
            n_off += 1;
        } else {
            on_diff += mean_diff(&a, &b);
            n_on += 1;
        }
    }
    assert!((3..=5).contains(&edges), "2 Hz square for 1 s: {edges} switches");
    let (on_diff, off_diff) = (on_diff / n_on as f32, off_diff / n_off as f32);
    assert!(
        off_diff > 20.0 * on_diff.max(1e-5),
        "bypassed half differs from the dist sound: {off_diff} vs {on_diff}"
    );
    assert!(peak <= 1.0, "{peak}");
    assert_eq!(modded.get_param(2000), 0.0, "the stored bypass is untouched");
    assert!(!modded.export_patch().contains("\n2000=1\n"));
}

#[test]
fn hysteresis_keeps_a_noisy_slow_ramp_from_chattering() {
    let mut e = dist_rig();
    for (id, v) in [
        (231, 9.0),
        (233, 0.25),
        (240, 3.0),
        (242, 0.0),
        (244, 0.0),
        (243, 300.0),
    ] {
        e.set_param(id, v);
    }
    route(&mut e, 0, 4.0, 2000, 1.0);
    e.set_param(803, 0.0);
    route(&mut e, 1, 5.0, 2000, 0.04);
    e.note_on(45, 1.0);
    let mut flips = 0;
    let mut last = 0.0;
    for _ in 0..(3.5 * SR) as usize / BLOCK {
        render(&mut e, 1);
        if e.fx_eff.x2[0] != last {
            flips += 1;
            last = e.fx_eff.x2[0];
        }
    }
    assert_eq!(flips, 1, "one rise through the threshold is one switch");
}

#[test]
fn ramp_on_a_selector_visits_every_step_and_leaves_the_stored_value() {
    let mut e = dist_rig();
    e.set_param(271, 0.0);
    for (id, v) in [(231, 9.0), (233, 0.5)] {
        e.set_param(id, v);
    }
    route(&mut e, 0, 4.0, 271, 1.0);
    e.set_param(803, 0.0);
    e.note_on(45, 1.0);
    let mut seen = [false; 12];
    for _ in 0..(2.0 * SR) as usize / BLOCK {
        let out = render(&mut e, 1);
        assert!(out.iter().all(|v| v.is_finite() && v.abs() <= 1.0));
        seen[e.fx_eff.dist_type as usize] = true;
    }
    assert!(seen.iter().all(|&s| s), "{seen:?}");
    assert_eq!(e.get_param(271), 0.0);
    let mut d = dist_rig();
    for (id, v) in [(231, 9.0), (233, 0.5), (2077, 0.0)] {
        d.set_param(id, v);
    }
    route(&mut d, 0, 4.0, 2077, 1.0);
    d.set_param(803, 0.0);
    d.note_on(45, 1.0);
    let mut hyp = [false; 8];
    for _ in 0..(2.0 * SR) as usize / BLOCK {
        render(&mut d, 1);
        hyp[d.fx_eff.x2[77] as usize] = true;
    }
    assert!(hyp.iter().all(|&s| s), "hyper unison {hyp:?}");
}

/// Largest sample-to-sample step of the left channel after the first `skip` samples.
fn max_step(out: &[(f32, f32)], skip: usize) -> f32 {
    out.windows(2)
        .skip(skip)
        .map(|w| (w[1].0 - w[0].0).abs())
        .fold(0.0, f32::max)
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
    for (id, amount) in [
        (2127, 1.0),
        (2072, 1.0),
        (2138, 1.0),
        (2139, 1.0),
        (2101, 1.0),
        (1472, 1.0),
    ] {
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
        frames
            .windows(2)
            .skip(9600)
            .map(|w| (w[1][0] - w[0][0]).abs().max((w[1][1] - w[0][1]).abs()))
            .fold(0.0, f32::max)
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
fn square_lfo_on_buttons_and_selectors_does_not_click() {
    for (setup, dest) in [
        (&[(270, 1.0), (272, 1.0), (273, 1.0), (274, 20.0)][..], 2000),
        (&[(270, 1.0), (272, 1.0), (273, 1.0), (274, 20.0)][..], 270),
        (&[(270, 1.0), (272, 1.0), (273, 1.0), (274, 20.0), (271, 0.0)][..], 271),
        (&[(2054, 1.0)][..], 2136),
        (&[(2054, 1.0), (2142, 0.0)][..], 2140),
        (&[(2053, 1.0), (2127, 600.0), (2128, 0.6)][..], 2126),
        (&[(1460, 1.0), (1461, -40.0)][..], 2040),
    ] {
        let (step, still) = square_lfo_steps(setup, dest, 1.0);
        let mut other = setup.to_vec();
        other.push((dest, fx_switch_spec(dest).unwrap().max));
        let still = still.max(square_lfo_steps(&other, dest, 0.0).1);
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
    let worst = track[from..]
        .windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .fold(0.0, f32::max);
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

fn delay_mix_track(exact: bool, setup: impl Fn(&mut BassSynthEngine)) -> Vec<f32> {
    let mut e = engine(&[(283, 1.0), (286, 0.0), (2401, 8.0), (2, 0.0)]);
    e.set_param(1852, if exact { 1.0 } else { 0.0 });
    setup(&mut e);
    let (mut l, mut r) = ([0.0_f32; 1], [0.0_f32; 1]);
    let mut track = Vec::new();
    for n in 0..9600 {
        if n == 4800 {
            e.note_on(47, 0.1);
        }
        e.process_block(&mut l, &mut r);
        track.push(e.fx_eff.delay_mix);
    }
    track
}

#[test]
fn disable_smoothing_makes_fx_modulation_sample_exact() {
    assert_eq!(BassSynthEngine::new(SR).get_param(1852), 0.0);
    let square = |e: &mut BassSynthEngine| {
        for (id, v) in [(231, 7.0), (233, 50.0)] {
            e.set_param(id, v);
        }
        route(e, 0, 4.0, 286, 1.0);
        e.set_param(803, 0.0);
        e.note_on(40, 1.0);
    };
    let step = |t: &[f32]| t[100..4700].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
    let (smooth, exact) = (delay_mix_track(false, square), delay_mix_track(true, square));
    assert!(step(&smooth) < 0.02, "default glides: {}", step(&smooth));
    assert!(step(&exact) > 0.99, "exact jumps in one sample: {}", step(&exact));
    let velo = |e: &mut BassSynthEngine| {
        route(e, 0, 12.0, 286, 1.0);
        e.set_param(803, 0.0);
        e.note_on(40, 1.0);
    };
    let t = delay_mix_track(true, velo);
    assert!((t[4799] - 1.0).abs() < 1e-6, "follows the note exactly: {}", t[4799]);
    let hand = t[4799..].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
    assert!(hand < 0.012, "a new note glides in: {hand}");
    assert!(
        (t[4800 + 960] - 0.1).abs() < 1e-3,
        "and lands on its value: {}",
        t[4800 + 960]
    );
}

#[test]
fn fx_knobs_ramp_instead_of_stepping() {
    for (id, from, to, field) in [
        (2127_u32, 200.0_f32, 8000.0_f32, 2127_u32),
        (1461, -40.0, -10.0, 1461),
        (2142, 0.0, 2.0, 2142),
    ] {
        let mut e = engine(&[(2053, 1.0), (1460, 1.0), (2054, 1.0), (id, from)]);
        e.note_on(45, 1.0);
        let (mut l, mut r) = ([0.0_f32; 1], [0.0_f32; 1]);
        for _ in 0..2400 {
            e.process_block(&mut l, &mut r);
        }
        e.set_param(id, to);
        let mut track = Vec::new();
        for _ in 0..2400 {
            e.process_block(&mut l, &mut r);
            track.push(*e.fx_eff.mod_target(field).unwrap());
        }
        let ramp = (crate::KNOB_SMOOTH_S * SR) as usize;
        assert_eq!(*track.last().unwrap(), to, "{id} lands on the knob");
        assert!(
            (track[0] - from).abs() < (to - from).abs() * 0.05,
            "{id} starts near the old value: {}",
            track[0]
        );
        assert!(
            track[ramp / 2] != from && track[ramp / 2] != to,
            "{id} is between the two half way"
        );
        let worst = track.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
        assert!(worst < (to - from).abs() * 0.05, "{id} steps by {worst}");
    }
}

//! The dynamic EQ as matrix destination and source.

use crate::dynamic_eq::{eq_mod_spec, EQ_MOD_SOURCES, NUM_EQ_BANDS};
use crate::modulation::{is_mod_dest, lfo_param_id};
use crate::BassSynthEngine;

const SR: f32 = 48_000.0;

fn engine() -> BassSynthEngine {
    let mut e = BassSynthEngine::new(SR);
    e.init_patch();
    for (k, v) in [
        (0, 0.0),
        (1, 0.0),
        (2, 1.0),
        (3, 7.0),
        (4, 0.0),
        (6, 0.0),
        (7, 0.0),
        (8, 0.0),
        (9, 0.0),
    ] {
        e.set_param(lfo_param_id(0, k), v);
    }
    e
}

fn route(e: &mut BassSynthEngine, slot: u32, src: f32, dest: u32, amount: f32, bipolar: bool) {
    let b = 800 + slot * 8;
    e.set_param(b, src);
    e.set_param(b + 1, dest as f32);
    e.set_param(b + 2, amount);
    e.set_param(b + 3, if bipolar { 1.0 } else { 0.0 });
    assert_eq!(e.get_param(b + 1), dest as f32, "{dest} accepted as destination");
}

fn run(e: &mut BassSynthEngine, samples: usize, mut each: impl FnMut(&BassSynthEngine, f32)) {
    let (mut l, mut r) = ([0.0_f32; 1], [0.0_f32; 1]);
    for _ in 0..samples {
        e.process_block(&mut l, &mut r);
        each(e, l[0]);
    }
}

#[test]
fn every_dynamic_eq_parameter_is_a_destination() {
    for b in 0..NUM_EQ_BANDS as u32 {
        for k in [
            0, 2, 3, 4, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 20, 22, 23, 24, 25, 26, 27,
        ] {
            assert!(is_mod_dest(500 + b * 30 + k), "band {b} field {k}");
        }
        for k in [1, 5, 6, 18, 21, 28, 29] {
            assert!(
                !is_mod_dest(500 + b * 30 + k),
                "band {b} selector {k} stays a plain param"
            );
        }
    }
    for id in [
        401, 402, 403, 404, 405, 406, 408, 410, 411, 412, 413, 415, 416, 419, 420,
    ] {
        assert!(is_mod_dest(id), "{id}");
    }
    // 407 smooths the analyzer curve only: nothing audible to modulate
    for id in [400, 407, 409, 414, 417, 418, 421, 422] {
        assert!(!is_mod_dest(id), "{id}");
    }
    assert!(eq_mod_spec(502).is_none() && eq_mod_spec(503).is_none() && eq_mod_spec(508).is_none());
}

#[test]
fn modulated_band_filters_follow_every_sample() {
    let changes = |dest: u32| {
        let mut e = engine();
        e.set_param(lfo_param_id(0, 3), 40.0);
        e.set_param(lfo_param_id(0, 1), 1.0);
        e.set_param(560, 1.0);
        route(&mut e, 0, 4.0, dest, 0.3, true);
        e.note_on(45, 1.0);
        let (mut last, mut n) = (0.0_f32, 0);
        run(&mut e, 4800, |e, _| {
            let f = e.eq.band_eff_freq_hz[2];
            if f != last {
                n += 1;
            }
            last = f;
        });
        n
    };
    let n = changes(532 + 30);
    assert!(n > 4700, "band 3 frequency is redesigned every sample: {n} of 4800");
}

#[test]
fn threshold_and_q_modulation_change_the_band() {
    let gr = |amt: f32| {
        let mut e = engine();
        for (id, v) in [
            (560, 1.0),
            (561, 0.0),
            (562, 220.0),
            (567, 1.0),
            (568, -12.0),
            (569, -30.0),
            (10, 1.0),
        ] {
            e.set_param(id, v);
        }
        route(&mut e, 0, 8.0, 569, amt, false);
        e.note_on(57, 1.0);
        let mut acc = 0.0;
        run(&mut e, 9600, |e, _| acc += e.eq.band_dyn_gain_db[2]);
        acc / 9600.0
    };
    let (plain, raised) = (gr(0.0), gr(0.45));
    assert!(plain < -1.0, "band compresses below its threshold: {plain}");
    assert!(
        raised > plain * 0.5,
        "a higher threshold compresses less: {plain} -> {raised}"
    );
}

#[test]
fn band_on_switch_fades_instead_of_clicking() {
    let mut e = engine();
    for (id, v) in [(590, 0.0), (591, 0.0), (592, 220.0), (593, 18.0), (594, 1.0)] {
        e.set_param(id, v);
    }
    e.set_param(lfo_param_id(0, 3), 3.0);
    route(&mut e, 0, 4.0, 590, 1.0, false);
    e.note_on(57, 1.0);
    let (mut peak_on, mut peak_off, mut last, mut worst, mut i) = (0.0_f32, 1.0_f32, 0.0_f32, 0.0_f32, 0usize);
    let mut win = 0.0_f32;
    run(&mut e, 48_000, |_, x| {
        worst = worst.max((x - last).abs());
        last = x;
        win = win.max(x.abs());
        i += 1;
        if i % 2400 == 0 {
            if i > 4800 {
                peak_on = peak_on.max(win);
                peak_off = peak_off.min(win);
            }
            win = 0.0;
        }
    });
    assert!(
        peak_on > peak_off * 2.0,
        "the band switches on and off: {peak_off} .. {peak_on}"
    );
    assert!(worst < 0.2, "no step between samples: {worst}");
}

#[test]
fn eq_gain_reduction_level_and_input_are_sources() {
    let mut e = engine();
    for (id, v) in [
        (560, 1.0),
        (561, 0.0),
        (562, 220.0),
        (567, 1.0),
        (568, -12.0),
        (569, -40.0),
        (283, 1.0),
        (286, 0.0),
    ] {
        e.set_param(id, v);
    }
    route(&mut e, 0, 38.0, 286, 1.0, false);
    route(&mut e, 1, 50.0, 285, 0.5, false);
    e.note_on(57, 1.0);
    let mut seen = [0.0_f32; EQ_MOD_SOURCES];
    let (mut mix, mut fb) = (0.0_f32, 0.0_f32);
    run(&mut e, 9600, |e, _| {
        for (s, v) in seen.iter_mut().zip(e.eq.mod_src.iter()) {
            *s = s.max(*v);
        }
        mix = mix.max(e.fx_eff.delay_mix);
        fb = fb.max(e.fx_eff.delay_feedback);
    });
    assert!(seen[2] > 0.2 && seen[2] <= 1.0, "band 3 gain reduction: {}", seen[2]);
    assert!(
        seen[NUM_EQ_BANDS + 2] > 0.3,
        "band 3 detector level: {}",
        seen[NUM_EQ_BANDS + 2]
    );
    assert!(seen[2 * NUM_EQ_BANDS] > 0.3, "input level: {}", seen[2 * NUM_EQ_BANDS]);
    assert!(
        seen[0] == 0.0 && seen[NUM_EQ_BANDS + 1] == 0.0,
        "idle bands stay at zero"
    );
    assert!(mix > 0.2, "gain reduction drives the delay mix: {mix}");
    assert!(fb > 0.35 + 0.1, "input level drives the feedback: {fb}");
}

#[test]
fn eq_param_writes_leave_pitch_tracked_bands_and_modulators_alone() {
    let render = |touch: bool| {
        let mut e = engine();
        for (id, v) in [
            (530, 1.0),
            (531, 0.0),
            (532, 1000.0),
            (533, 12.0),
            (590, 1.0),
            (592, 3000.0),
            (593, 6.0),
        ] {
            e.set_param(id, v);
        }
        for (id, v) in [(720, 1.0), (721, 3.0), (722, 1.0), (723, 0.0), (725, 1.0)] {
            e.set_param(id, v);
        }
        for (id, v) in [(728, 1.0), (729, 1.0), (730, 3.0), (731, 1.0), (732, 4.0), (733, 0.5)] {
            e.set_param(id, v);
        }
        e.note_on(45, 1.0);
        let (mut l, mut r) = ([0.0_f32; 64], [0.0_f32; 64]);
        let mut out = Vec::new();
        for _ in 0..150 {
            if touch {
                let q = e.get_param(544);
                e.set_param(544, q);
            }
            e.process_block(&mut l, &mut r);
            out.extend_from_slice(&l);
        }
        (out, e.eq.band_eff_freq_hz[1])
    };
    let (plain, f_plain) = render(false);
    let (touched, f_touched) = render(true);
    assert!((f_plain - 110.0).abs() < 1.0, "band 2 tracks A2: {f_plain}");
    assert!(
        (f_touched - f_plain).abs() < 0.01,
        "a param write moves the tracked band: {f_plain} -> {f_touched}"
    );
    let worst = plain
        .iter()
        .zip(&touched)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f32, f32::max);
    assert!(worst < 1e-6, "a param write changes the sound by {worst}");
}

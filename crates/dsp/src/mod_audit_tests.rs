//! Modulation behaviour checked against the reference synth's manual (matrix, envelopes, LFOs, sources).

use super::*;
use crate::math::Rng;
use crate::modulation::{lfo_param_id, EnvParams, LfoGraph, LfoMode, LfoParams, LfoState, LfoTrig, LFO_GRAPH_BLOB_LEN};

const SR: f32 = 48_000.0;
const WIN: usize = 240;

fn rig() -> BassSynthEngine {
    let mut e = BassSynthEngine::new(SR);
    e.init_patch();
    for (id, v) in [(400, 0.0), (0, 0.25), (118, 1.0), (107, 1.0)] {
        e.set_param(id, v);
    }
    e
}

/// Amounts on OSC A level are given in level units here; 100% is the 1.25 knob range.
fn slot(e: &mut BassSynthEngine, s: u32, src: f32, dest: f32, amt: f32, bip: bool) {
    slot_raw(e, s, src, dest, if dest == 118.0 { amt / 1.25 } else { amt }, bip);
}

fn slot_raw(e: &mut BassSynthEngine, s: u32, src: f32, dest: f32, amt: f32, bip: bool) {
    let b = 800 + s * 8;
    e.set_param(b, src);
    e.set_param(b + 1, dest);
    e.set_param(b + 2, amt);
    e.set_param(b + 3, if bip { 1.0 } else { 0.0 });
}

fn render(e: &mut BassSynthEngine, samples: usize) -> Vec<f32> {
    let mut out = Vec::with_capacity(samples);
    let (mut l, mut r) = ([0.0_f32; WIN], [0.0_f32; WIN]);
    while out.len() < samples {
        let n = (samples - out.len()).min(WIN);
        e.process_block(&mut l[..n], &mut r[..n]);
        out.extend_from_slice(&l[..n]);
    }
    out
}

fn peaks(buf: &[f32]) -> Vec<f32> {
    buf.chunks(WIN)
        .map(|c| c.iter().fold(0.0_f32, |a, &x| a.max(x.abs())))
        .collect()
}

/// Peak of OSC A at level 1 on A4: the unit for `levels`.
fn unit_peak() -> f32 {
    let mut e = rig();
    e.note_on(69, 1.0);
    render(&mut e, 4800);
    let p = peaks(&render(&mut e, 9600));
    p.iter().sum::<f32>() / p.len() as f32
}

/// OSC A level per 5 ms window while A4 is held, after `setup` (OSC A level knob given by the setup).
fn levels(setup: impl FnOnce(&mut BassSynthEngine), secs: f32) -> Vec<f32> {
    let unit = unit_peak();
    let mut e = rig();
    setup(&mut e);
    e.note_on(69, 1.0);
    peaks(&render(&mut e, (secs * SR) as usize))
        .iter()
        .map(|p| p / unit)
        .collect()
}

fn at(lv: &[f32], secs: f32) -> f32 {
    lv[((secs * SR) as usize / WIN).min(lv.len() - 1)]
}

fn steady_level(setup: impl FnOnce(&mut BassSynthEngine)) -> f32 {
    let lv = levels(setup, 0.3);
    lv[20..].iter().sum::<f32>() / (lv.len() - 20) as f32
}

fn hz_lfo(e: &mut BassSynthEngine, l: usize, shape: f32, hz: f32) {
    for (k, v) in [
        (0, 0.0),
        (1, shape),
        (2, 1.0),
        (3, hz),
        (4, 0.0),
        (6, 0.0),
        (7, 0.0),
        (8, 0.0),
        (9, 0.0),
    ] {
        e.set_param(lfo_param_id(l, k), v);
    }
}

fn set_graph(e: &mut BassSynthEngine, l: usize, pts: &[(f32, f32, f32)]) {
    let mut blob = [0.0; LFO_GRAPH_BLOB_LEN];
    let len = LfoGraph::from_points(pts).write_blob(true, &mut blob);
    assert!(e.set_lfo_graph_blob(l, &blob[..len]));
}

fn near(a: f32, b: f32, tol: f32) -> bool {
    (a - b).abs() <= tol
}

// --- the level probe itself ---

#[test]
fn probe_is_linear_in_osc_level() {
    let half = steady_level(|e| e.set_param(118, 0.5));
    let full = steady_level(|e| e.set_param(118, 1.0));
    assert!(near(full, 1.0, 0.02) && near(half, 0.5, 0.02), "{half} {full}");
}

// --- matrix ---

#[test]
fn m01_unipolar_lfo_moves_the_knob_from_its_value_up_by_the_amount() {
    let lv = levels(
        |e| {
            e.set_param(118, 0.1);
            hz_lfo(e, 0, 9.0, 1.0);
            slot(e, 0, 4.0, 118.0, 0.8, false);
        },
        1.0,
    );
    for t in [0.25_f32, 0.5, 0.75] {
        assert!(near(at(&lv, t), 0.1 + 0.8 * t, 0.03), "saw-up at {t}: {}", at(&lv, t));
    }
}

#[test]
fn m02_bipolar_swings_half_the_amount_both_ways_around_the_knob() {
    let lvl = |m: f32| {
        steady_level(|e| {
            e.set_param(118, 0.5);
            e.set_param(10, m);
            slot(e, 0, 8.0, 118.0, 0.8, true);
        })
    };
    let (lo, mid, hi) = (lvl(0.0), lvl(0.5), lvl(1.0));
    assert!(
        near(lo, 0.1, 0.02) && near(mid, 0.5, 0.02) && near(hi, 0.9, 0.02),
        "{lo} {mid} {hi}"
    );
}

#[test]
fn m03_negative_amount_inverts_the_source() {
    let l = steady_level(|e| {
        e.set_param(118, 0.8);
        e.set_param(10, 1.0);
        slot(e, 0, 8.0, 118.0, -0.5, false);
    });
    assert!(near(l, 0.3, 0.02), "{l}");
}

#[test]
fn m04_several_sources_on_one_destination_add_up() {
    let l = steady_level(|e| {
        e.set_param(118, 0.1);
        e.set_param(10, 1.0);
        e.set_param(11, 1.0);
        slot(e, 0, 8.0, 118.0, 0.3, false);
        slot(e, 1, 9.0, 118.0, 0.25, false);
    });
    assert!(near(l, 0.65, 0.02), "{l}");
}

#[test]
fn m05_summed_modulation_stops_at_the_knob_maximum() {
    let l = steady_level(|e| {
        e.set_param(118, 1.25);
        e.set_param(10, 1.0);
        slot_raw(e, 0, 8.0, 118.0, 1.0, false);
    });
    assert!(l <= 1.26, "level must not pass the knob maximum: {l}");
}

#[test]
fn m06_full_amount_spans_the_whole_knob_for_level() {
    let l = steady_level(|e| {
        e.set_param(118, 0.0);
        e.set_param(10, 1.0);
        slot_raw(e, 0, 8.0, 118.0, 1.0, false);
    });
    assert!(near(l, 1.25, 0.03), "0 + 100% should reach the 1.25 maximum: {l}");
}

#[test]
fn m06b_full_amount_spans_fine_pan_and_pitch_and_stops_at_their_ends() {
    let pitch = |setup: &[(u32, f32)], amt: f32, dest: f32| {
        let mut e = rig();
        e.set_param(10, 1.0);
        for &(id, v) in setup {
            e.set_param(id, v);
        }
        slot(&mut e, 0, 8.0, dest, amt, false);
        e.note_on(57, 1.0);
        render(&mut e, 4800);
        let buf = render(&mut e, 48_000);
        let mut best = (0.0, 0.0);
        for c in -2600..=2600 {
            let hz = 220.0 * 2.0_f32.powf(c as f32 / 1200.0);
            if hz > 300.0 || hz < 150.0 {
                continue;
            }
            let a = tone_amp(&buf, hz);
            if a > best.0 {
                best = (a, c as f32);
            }
        }
        best.1
    };
    assert!(
        near(pitch(&[(105, -100.0)], 1.0, 105.0), 100.0, 3.0),
        "fine -100 ct + 100% reaches +100 ct"
    );
    assert!(
        near(pitch(&[(105, 50.0)], 1.0, 105.0), 100.0, 3.0),
        "fine stops at +100 ct"
    );
    let pan = |base: f32, amt: f32| {
        let mut e = rig();
        e.set_param(10, 1.0);
        e.set_param(117, base);
        slot(&mut e, 0, 8.0, 117.0, amt, false);
        e.note_on(57, 1.0);
        render(&mut e, 4800);
        let (mut l, mut r) = ([0.0_f32; 4800], [0.0_f32; 4800]);
        e.process_block(&mut l, &mut r);
        let p = |b: &[f32]| b.iter().fold(0.0_f32, |a, x| a.max(x.abs()));
        (p(&l), p(&r))
    };
    let ratio = |(l, r): (f32, f32)| l / r;
    let (right, left) = (ratio(pan(1.0, 0.0)), ratio(pan(-1.0, 0.0)));
    assert!(right < 0.5 * left, "{right} {left}");
    assert!(
        near(ratio(pan(-1.0, 1.0)), right, 0.02 * left),
        "hard left + 100% is hard right"
    );
    assert!(
        near(ratio(pan(1.0, -1.0)), left, 0.02 * left),
        "hard right - 100% is hard left"
    );
}

#[test]
fn m06c_every_span_matches_the_parameter_range() {
    use crate::modulation::mod_span;
    assert_eq!(mod_span(4), 48.0);
    assert_eq!(mod_span(105), 2.0);
    assert_eq!(mod_span(117), 2.0);
    assert_eq!(mod_span(118), 1.25);
    assert_eq!(mod_span(163), 1.25);
    assert_eq!(mod_span(164), 2.0);
    assert_eq!(mod_span(402), 48.0);
    assert!(near(mod_span(502) / 12.0, (20_000.0_f32 / 20.0).log2(), 1e-4));
    assert_eq!(mod_span(503), 48.0);
    assert_eq!(mod_span(508), 48.0);
}

#[test]
fn m07_curve_bends_the_source_and_zero_is_linear() {
    let lvl = |c: f32| {
        steady_level(|e| {
            e.set_param(118, 0.0);
            e.set_param(10, 0.5);
            slot(e, 0, 8.0, 118.0, 1.0, false);
            e.set_param(806, c);
        })
    };
    let (neg, lin, pos) = (lvl(-0.5), lvl(0.0), lvl(0.5));
    assert!(near(lin, 0.5, 0.02), "{lin}");
    assert!(
        near(pos, 0.5_f32.powf(0.5), 0.02) && near(neg, 0.5_f32.powf(2.0), 0.02),
        "{neg} {pos}"
    );
}

#[test]
fn m08_aux_source_scales_and_has_its_own_curve() {
    let lvl = |aux_val: f32, aux_curve: f32, inv: f32| {
        steady_level(|e| {
            e.set_param(118, 0.0);
            e.set_param(10, 1.0);
            e.set_param(11, aux_val);
            slot(e, 0, 8.0, 118.0, 0.8, false);
            e.set_param(805, 9.0);
            e.set_param(807, inv);
            e.set_param(2360, aux_curve);
        })
    };
    assert!(near(lvl(0.5, 0.0, 0.0), 0.4, 0.02));
    assert!(near(lvl(0.5, 0.5, 0.0), 0.8 * 0.5_f32.sqrt(), 0.02));
    assert!(near(lvl(0.25, 0.0, 1.0), 0.6, 0.02), "INV uses 1 - aux");
    assert!(lvl(0.0, 0.0, 0.0) < 0.01, "aux at zero silences the modulation");
}

#[test]
fn m09_output_scales_the_final_modulation() {
    let l = steady_level(|e| {
        e.set_param(118, 0.0);
        e.set_param(10, 1.0);
        slot(e, 0, 8.0, 118.0, 0.8, true);
        e.set_param(1820, 0.5);
    });
    assert!(
        near(l, 0.2, 0.02),
        "bipolar 0.8 at source max, output 50%: (1 - 0.5) * 0.8 * 0.5 = {l}"
    );
}

#[test]
fn m10_bypass_and_remove_disable_the_row() {
    let base = |f: &dyn Fn(&mut BassSynthEngine)| {
        steady_level(|e| {
            e.set_param(118, 0.2);
            e.set_param(10, 1.0);
            slot(e, 0, 8.0, 118.0, 0.6, false);
            f(e);
        })
    };
    assert!(near(base(&|_| {}), 0.8, 0.02));
    assert!(near(base(&|e| e.set_param(804, 1.0)), 0.2, 0.02), "bypass");
    assert!(near(base(&|e| e.set_param(800, 0.0)), 0.2, 0.02), "source removed");
}

#[test]
fn m11_macro_as_destination_feeds_a_slot_that_uses_it_as_aux() {
    let l = steady_level(|e| {
        e.set_param(118, 0.0);
        e.set_param(10, 1.0);
        e.set_param(11, 0.0);
        slot(e, 0, 8.0, 118.0, 1.0, false);
        e.set_param(805, 9.0);
        e.set_param(1800, 0.5);
        slot(e, 1, 25.0, 11.0, 1.0, false);
    });
    assert!(near(l, 0.5, 0.02), "mod wheel -> macro 2 -> aux of slot 1: {l}");
}

#[test]
fn m12_velocity_and_fixed_sources() {
    let unit = unit_peak();
    let vel = |v: f32| {
        let mut e = rig();
        e.set_param(118, 0.0);
        slot(&mut e, 0, 12.0, 118.0, 1.0, false);
        e.note_on(69, v);
        render(&mut e, 4800);
        let p = peaks(&render(&mut e, 4800));
        p.iter().sum::<f32>() / p.len() as f32 / unit
    };
    assert!(near(vel(0.5), 0.5, 0.02) && near(vel(1.0), 1.0, 0.02));
    let fixed = steady_level(|e| {
        e.set_param(118, 0.0);
        slot(e, 0, 34.0, 118.0, 0.7, false);
    });
    assert!(near(fixed, 0.7, 0.02));
}

#[test]
fn m13_note_source_runs_over_the_keyboard() {
    let mut e = rig();
    e.set_param(118, 0.0);
    slot(&mut e, 0, 13.0, 182.0, 1.0, false);
    e.set_param(1852, 1.0);
    e.set_param(286, 0.0);
    slot(&mut e, 1, 13.0, 286.0, 1.0, false);
    let mut note = |n: u8| {
        e.note_on(n, 1.0);
        render(&mut e, 4800);
        e.fx_eff.delay_mix
    };
    assert_eq!(note(0), 0.0);
    assert!((note(127) - 1.0).abs() < 1e-5);
}

// --- envelopes ---

#[test]
fn e01_env2_as_source_follows_its_stages() {
    let lv = levels(
        |e| {
            e.set_param(118, 0.0);
            for (id, v) in [
                (210, 100.0),
                (211, 0.0),
                (212, 200.0),
                (213, 0.5),
                (214, 100.0),
                (216, 0.0),
            ] {
                e.set_param(id, v);
            }
            slot(e, 0, 2.0, 118.0, 1.0, false);
        },
        0.6,
    );
    assert!(
        near(at(&lv, 0.05), 0.525, 0.03),
        "linear attack half way (window peak): {}",
        at(&lv, 0.05)
    );
    assert!(
        near(at(&lv, 0.1), 1.0, 0.04),
        "peak at the attack time: {}",
        at(&lv, 0.1)
    );
    assert!(near(at(&lv, 0.5), 0.5, 0.02), "sustain: {}", at(&lv, 0.5));
}

#[test]
fn e02_env1_as_a_source_outputs_the_drawn_level() {
    let mut e = rig();
    for (id, v) in [(200, 0.5), (202, 50.0), (203, 0.5)] {
        e.set_param(id, v);
    }
    slot(&mut e, 0, 1.0, 118.0, 1.0, false);
    e.note_on(69, 1.0);
    render(&mut e, 14_400);
    assert!(
        near(e.env_vis[0], 0.5, 0.01),
        "ENV 1 telemetry shows the sustain level the editor draws: {}",
        e.env_vis[0]
    );
    let unit = unit_peak();
    let mut a = rig();
    for (id, v) in [(200, 0.5), (202, 50.0), (203, 0.5), (118, 1.0)] {
        a.set_param(id, v);
    }
    a.note_on(69, 1.0);
    render(&mut a, 14_400);
    let amp = peaks(&render(&mut a, 4800)).iter().sum::<f32>() / 20.0 / unit;
    let mut b = rig();
    for (id, v) in [(200, 0.5), (202, 50.0), (203, 0.5), (118, 0.0)] {
        b.set_param(id, v);
    }
    slot(&mut b, 0, 1.0, 118.0, 1.0, false);
    b.note_on(69, 1.0);
    render(&mut b, 14_400);
    let modded = peaks(&render(&mut b, 4800)).iter().sum::<f32>() / 20.0 / unit;
    assert!(
        near(modded / amp, 0.5, 0.02),
        "ENV 1 -> level at sustain 50% must be 50%: {}",
        modded / amp
    );
}

#[test]
fn e03_release_reaches_zero_in_the_release_time() {
    let mut e = rig();
    for (id, v) in [(210, 1.0), (213, 1.0), (214, 200.0)] {
        e.set_param(id, v);
    }
    e.set_param(204, 400.0);
    slot(&mut e, 0, 2.0, 118.0, 0.0001, false);
    e.note_on(69, 1.0);
    render(&mut e, 4800);
    e.note_off(69);
    render(&mut e, (0.19 * SR) as usize);
    let v = e.voices.iter().find(|v| v.active).unwrap();
    assert!(
        v.envs[1].value > 0.0 && v.envs[1].value < 0.01,
        "near zero just before 200 ms: {}",
        v.envs[1].value
    );
    render(&mut e, (0.02 * SR) as usize);
    let v = e.voices.iter().find(|v| v.active).unwrap();
    assert_eq!(v.envs[1].value, 0.0);
}

#[test]
fn e04_hold_keeps_the_peak() {
    let mut e = rig();
    for (id, v) in [(210, 10.0), (211, 100.0), (212, 100.0), (213, 0.0)] {
        e.set_param(id, v);
    }
    slot(&mut e, 0, 2.0, 118.0, 0.0001, false);
    e.note_on(69, 1.0);
    render(&mut e, (0.09 * SR) as usize);
    assert_eq!(e.voices.iter().find(|v| v.active).unwrap().envs[1].value, 1.0);
    render(&mut e, (0.05 * SR) as usize);
    assert!(e.voices.iter().find(|v| v.active).unwrap().envs[1].value < 1.0);
}

// --- LFOs ---

const DT: f32 = 1.0 / 1000.0;

fn tick_n(st: &mut LfoState, p: &LfoParams, n: usize) -> Vec<f32> {
    let mut rng = Rng::new(9);
    (0..n).map(|_| st.tick(p, 120.0, DT, 1.0, &mut rng)).collect()
}

fn plain(shape: u8, hz: f32) -> LfoParams {
    LfoParams {
        shape,
        rate_hz: hz,
        bpm_sync: false,
        ..Default::default()
    }
}

#[test]
fn l01_retrig_restarts_at_the_phase_knob() {
    let p = LfoParams {
        phase: 0.25,
        ..plain(9, 1.0)
    };
    let mut st = LfoState::default();
    st.note_on(&p);
    tick_n(&mut st, &p, 400);
    st.note_on(&p);
    let v = tick_n(&mut st, &p, 1)[0];
    assert!(near(v, 0.25, 0.01), "{v}");
}

#[test]
fn l02_bpm_divisions_triplet_and_dotted() {
    let rate = |div: u8, td: u8| {
        LfoState::effective_rate_hz(
            &LfoParams {
                sync_div: div,
                trip_dot: td,
                ..Default::default()
            },
            120.0,
        )
    };
    assert!(near(rate(2, 0), 0.5, 1e-4), "1 bar at 120 = 0.5 Hz");
    assert!(near(rate(7, 0), 8.0, 1e-4), "1/16 = 8 Hz");
    assert!(near(rate(5, 1), 6.0, 1e-4), "1/8T = 6 Hz");
    assert!(near(rate(4, 2), 4.0 / 3.0, 1e-4), "1/4 dotted");
}

#[test]
fn l03_engine_lfo_runs_at_the_synced_rate() {
    let mut e = rig();
    for (k, v) in [(0, 0.0), (1, 9.0), (2, 1.0), (4, 1.0), (5, 7.0)] {
        e.set_param(lfo_param_id(0, k), v);
    }
    slot(&mut e, 0, 4.0, 118.0, 0.0001, false);
    e.note_on(69, 1.0);
    let mut wraps = 0;
    let mut last = 0.0;
    for _ in 0..(SR as usize / 48) {
        render(&mut e, 48);
        if e.lfo_vis_x[0] < last {
            wraps += 1;
        }
        last = e.lfo_vis_x[0];
    }
    assert!((7..=8).contains(&wraps), "1/16 at 120 BPM for 1 s: {wraps}");
}

#[test]
fn l04_delay_holds_then_rise_fades_in() {
    let p = LfoParams {
        delay_ms: 200.0,
        rise_ms: 200.0,
        ..plain(9, 5.0)
    };
    let mut st = LfoState::default();
    st.note_on(&p);
    let out = tick_n(&mut st, &p, 700);
    assert!(
        out[..195].iter().all(|v| v.abs() < 1e-4),
        "left-most point of saw-up held during delay"
    );
    let span = |a: usize, b: usize| out[a..b].iter().cloned().fold(0.0_f32, f32::max);
    assert!(
        span(250, 350) < 0.6 && span(250, 350) > 0.15,
        "rising: {}",
        span(250, 350)
    );
    assert!(span(450, 700) > 0.95, "full shape after the rise");
}

#[test]
fn l05_smooth_softens_jumps() {
    let edge = |smooth: f32| {
        let p = LfoParams {
            smooth,
            ..plain(7, 1.0)
        };
        let mut st = LfoState::default();
        st.note_on(&p);
        let out = tick_n(&mut st, &p, 1000);
        out[500..].iter().position(|&v| v < 0.1).unwrap_or(500)
    };
    assert!(edge(0.0) <= 1);
    assert!(edge(0.5) > 10, "smoothed edge takes time: {}", edge(0.5));
}

#[test]
fn l06_envelope_mode_plays_once_and_loopback_repeats() {
    let p = LfoParams {
        trig: LfoTrig::Envelope,
        ..plain(9, 2.0)
    };
    let mut st = LfoState::default();
    st.note_on(&p);
    let out = tick_n(&mut st, &p, 1500);
    assert!(out[600..].iter().all(|v| near(*v, 1.0, 1e-3)));
    let mut lp = LfoParams {
        graph: crate::modulation::LfoGraph::from_points(&[(0.0, 0.0, 0.0), (0.5, 0.5, 0.0), (1.0, 1.0, 0.0)]),
        graph_on: true,
        ..p
    };
    lp.set_loop_x(0.5);
    let mut st = LfoState::default();
    st.note_on(&lp);
    let out = tick_n(&mut st, &lp, 1500);
    let lo = out[600..].iter().cloned().fold(1.0_f32, f32::min);
    assert!(near(lo, 0.5, 0.02));
}

#[test]
fn l07_free_mode_ignores_note_timing() {
    let x_after = |gap: usize| {
        let mut e = rig();
        hz_lfo(&mut e, 0, 9.0, 1.0);
        e.set_param(lfo_param_id(0, 2), 0.0);
        e.set_param(1704, 0.0);
        slot(&mut e, 0, 4.0, 118.0, 0.0001, false);
        render(&mut e, gap);
        e.note_on(69, 1.0);
        render(&mut e, 480);
        e.lfo_vis_x[0]
    };
    let (a, b) = (x_after(4800), x_after(19_200));
    assert!(near(b - a, 0.3, 0.02), "FREE keeps running between notes: {a} {b}");
}

#[test]
fn l08_mono_lfo_is_shared_and_poly_lfos_are_per_voice() {
    let phases = |mono: f32| {
        let mut e = rig();
        hz_lfo(&mut e, 0, 9.0, 1.0);
        e.set_param(1701, mono);
        slot(&mut e, 0, 4.0, 118.0, 0.0001, false);
        e.note_on(57, 1.0);
        render(&mut e, 14_400);
        e.note_on(64, 1.0);
        render(&mut e, 4800);
        let v: Vec<f32> = e.voices.iter().filter(|v| v.active).map(|v| v.lfos[0].x_vis).collect();
        (v[0], v[1])
    };
    let (a, b) = phases(1.0);
    assert!(near(a, b, 1e-6), "MONO: one LFO for all voices: {a} {b}");
    let (a, b) = phases(0.0);
    assert!(
        near((a - b).abs(), 0.3, 0.02),
        "poly: the older voice is 0.3 cycles ahead: {a} {b}"
    );
}

#[test]
fn l09_lfo_rate_is_a_destination() {
    let wraps = |amt: f32| {
        let mut e = rig();
        hz_lfo(&mut e, 0, 9.0, 2.0);
        e.set_param(1360 + 3, 0.0);
        e.set_param(10, 1.0);
        slot(&mut e, 0, 4.0, 118.0, 0.0001, false);
        slot(&mut e, 1, 8.0, 233.0, amt, false);
        e.note_on(69, 1.0);
        let (mut n, mut last) = (0, 0.0);
        for _ in 0..1000 {
            render(&mut e, 48);
            if e.lfo_vis_x[0] < last {
                n += 1;
            }
            last = e.lfo_vis_x[0];
        }
        n
    };
    assert!((1..=2).contains(&wraps(0.0)));
    let one_oct = modulation::lfo_rate_knob(4.0) - modulation::lfo_rate_knob(2.0);
    assert!(
        (3..=4).contains(&wraps(one_oct)),
        "+1 octave doubles the rate: {}",
        wraps(one_oct)
    );
}

#[test]
fn l10_full_amount_on_lfo_rate_spans_the_knob() {
    let p = LfoParams {
        bpm_sync: false,
        rate_hz: modulation::LFO_MIN_HZ,
        ..Default::default()
    };
    let top = modulation::lfo_rate_mod_mul(&p, 1.0) * p.rate_hz;
    assert!(near(top, modulation::LFO_KNOB_MAX_HZ, 1e-3), "{top}");
    let synced = LfoParams {
        sync_div: 13,
        trip_dot: 0,
        ..Default::default()
    };
    let j = 7.0 - crate::modulation::sync_beats(&synced).log2();
    assert!(
        near(modulation::lfo_rate_mod_mul(&synced, 1.0), (14.0 - j).exp2(), 1e-3),
        "synced: to the fastest value"
    );
}

#[test]
fn l11_sample_and_hold_steps_once_per_cycle() {
    let p = LfoParams {
        mode: LfoMode::SampleAndHold,
        ..plain(0, 4.0)
    };
    let mut st = LfoState::default();
    st.note_on(&p);
    let out = tick_n(&mut st, &p, 1000);
    let changes = out.windows(2).filter(|w| w[0] != w[1]).count();
    assert!((3..=4).contains(&changes), "4 Hz S&H over 1 s: {changes}");
    assert!(out.iter().all(|v| (0.0..=1.0).contains(v)));
}

#[test]
fn l12_chaos_stays_in_range_and_does_not_repeat() {
    for mode in [LfoMode::ChaosLorenz, LfoMode::ChaosRossler] {
        let p = LfoParams { mode, ..plain(0, 2.0) };
        let mut st = LfoState::default();
        st.note_on(&p);
        let out = tick_n(&mut st, &p, 8000);
        assert!(out.iter().all(|v| (0.0..=1.0).contains(v)), "{mode:?}");
        let diff: f32 = (0..1000).map(|i| (out[3000 + i] - out[6000 + i]).abs()).sum::<f32>() / 1000.0;
        assert!(diff > 0.02, "{mode:?} must not loop: {diff}");
    }
}

#[test]
fn l13_path_has_separate_x_and_y_sources() {
    let trace = |src: f32| {
        levels(
            |e| {
                e.set_param(118, 0.0);
                hz_lfo(e, 0, 0.0, 1.0);
                e.set_param(lfo_param_id(0, 0), LfoMode::Path as u8 as f32);
                slot(e, 0, src, 118.0, 1.0, false);
            },
            1.0,
        )
    };
    let (x, y) = (trace(4.0), trace(62.0));
    let win = WIN as f32 / SR;
    let span = |axis: usize, i: usize| {
        let t0 = i as f32 * win - 0.005;
        (0..=16)
            .map(|k| <[f32; 2]>::from(modulation::path_point((t0 + k as f32 * (win + 0.005) / 16.0).max(0.0)))[axis])
            .fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)))
    };
    let mut apart = 0.0_f32;
    for i in 2..x.len() - 1 {
        for (axis, name, lv) in [(0, "x", &x), (1, "y", &y)] {
            let (lo, hi) = span(axis, i);
            assert!(
                lv[i] > lo - 0.04 && lv[i] < hi + 0.04,
                "LFO 1 {name} at {:.3} s: {} outside {lo}..{hi}",
                i as f32 * win,
                lv[i]
            );
        }
        apart = apart.max((x[i] - y[i]).abs());
    }
    assert!(apart > 0.5, "the two outputs are separate signals: {apart}");
}

/// The user-reported symptom: the audible modulation must follow the drawn LFO 1 graph.
fn audio_vs_graph(pts: &[(f32, f32, f32)], cfg: impl Fn(&mut BassSynthEngine)) -> (f32, Vec<f32>, Vec<f32>) {
    let g = LfoGraph::from_points(pts);
    let secs = 2.0;
    let lv = levels(
        |e| {
            e.set_param(118, 0.0);
            hz_lfo(e, 0, 9.0, 1.0);
            set_graph(e, 0, pts);
            slot(e, 0, 4.0, 118.0, 1.0, false);
            cfg(e);
        },
        secs,
    );
    let expect: Vec<f32> = (0..lv.len())
        .map(|i| g.eval((((i as f32 + 0.5) * WIN as f32 / SR) % 1.0).clamp(0.0, 1.0)))
        .collect();
    let mut worst = 0.0_f32;
    for i in 1..lv.len() - 1 {
        let local = expect[i - 1].max(expect[i]).max(expect[i + 1]);
        let jump = (expect[i + 1] - expect[i - 1]).abs() > 0.02;
        if !jump {
            worst = worst.max((lv[i] - local).abs());
        }
    }
    (worst, lv, expect)
}

#[test]
fn l14_audio_follows_the_drawn_graph_in_every_trigger_and_voice_mode() {
    let shape = [
        (0.0, 0.0, 0.0),
        (0.25, 1.0, 0.5),
        (0.5, 0.3, 0.0),
        (0.5, 0.8, 0.0),
        (0.75, 0.8, 0.0),
        (1.0, 0.1, -0.4),
    ];
    let cases: [(&str, Box<dyn Fn(&mut BassSynthEngine)>); 5] = [
        ("retrig", Box::new(|_| {})),
        ("free host", Box::new(|e| e.set_param(232, 0.0))),
        ("mono lfo", Box::new(|e| e.set_param(1701, 1.0))),
        ("mono voice", Box::new(|e| e.set_param(2, 1.0))),
        (
            "bpm 1 bar at 240",
            Box::new(|e| {
                e.set_param(1, 240.0);
                e.set_param(234, 1.0);
                e.set_param(235, 2.0);
            }),
        ),
    ];
    for (name, cfg) in cases.iter() {
        let (worst, lv, ex) = audio_vs_graph(&shape, cfg);
        assert!(
            worst < 0.04,
            "{name}: audio level departs from the graph by {worst}\n{:?}\n{:?}",
            &lv[..40],
            &ex[..40]
        );
    }
}

#[test]
fn l15_telemetry_dot_tracks_the_played_value() {
    let mut e = rig();
    e.set_param(118, 0.0);
    hz_lfo(&mut e, 0, 9.0, 1.0);
    set_graph(&mut e, 0, &[(0.0, 0.2, 0.0), (0.5, 0.9, 0.3), (1.0, 0.2, 0.0)]);
    slot(&mut e, 0, 4.0, 118.0, 1.0, false);
    e.note_on(69, 1.0);
    for _ in 0..20 {
        render(&mut e, 2000);
        let g = e.params.lfo_params[0].graph;
        assert!(near(e.lfo_vis_y[0], g.eval(e.lfo_vis_x[0]), 1e-4));
    }
}

#[test]
fn l16_shape_param_change_is_heard_when_no_graph_is_drawn() {
    let lvl = |shape: f32| {
        let lv = levels(
            |e| {
                e.set_param(118, 0.0);
                hz_lfo(e, 0, shape, 1.0);
                slot(e, 0, 4.0, 118.0, 1.0, false);
            },
            1.0,
        );
        at(&lv, 0.25)
    };
    assert!(near(lvl(9.0), 0.25, 0.03) && near(lvl(8.0), 0.75, 0.03));
}

#[test]
fn l17_unrouted_lfo_keeps_its_phase_when_it_gets_routed() {
    let mut e = rig();
    hz_lfo(&mut e, 0, 9.0, 1.0);
    e.note_on(69, 1.0);
    render(&mut e, 24_000);
    let before = e.lfo_vis_x[0];
    slot(&mut e, 0, 4.0, 118.0, 0.5, false);
    render(&mut e, 48);
    assert!(near(e.lfo_vis_x[0], before, 0.02), "{before} -> {}", e.lfo_vis_x[0]);
}

#[test]
fn n01_matrix_has_64_slots() {
    assert_eq!(modulation::NUM_MOD_SLOTS, 64);
    let mut e = rig();
    e.set_param(118, 0.0);
    e.set_param(10, 1.0);
    let id = |k| modulation::mod_slot_param_id(63, k);
    assert_eq!((id(0), id(7)), (3248, 3255));
    for (k, v) in [(0, 8.0), (1, 118.0), (2, 0.5), (3, 0.0)] {
        e.set_param(id(k), v);
    }
    e.set_param(3256 + 31, 0.5);
    e.set_param(3288 + 31, 0.25);
    assert_eq!(
        (
            e.params.mod_slots[63].dest,
            e.params.mod_slots[63].output,
            e.params.mod_slots[63].aux_curve
        ),
        (118, 0.5, 0.25)
    );
    e.note_on(69, 1.0);
    let lv = peaks(&render(&mut e, 4800));
    assert!(lv[10..].iter().all(|&p| p > 0.005), "slot 64 is heard: {lv:?}");
    let text = e.export_patch();
    assert!(text.starts_with(crate::patch::PATCH_MAGIC) && text.contains("\n3249=118\n"));
    let mut f = rig();
    assert!(f.import_patch(&text));
    assert_eq!(f.params.mod_slots[63].dest, 118);
    assert!(f.import_patch(
        &text
            .lines()
            .filter(|l| !matches!(
                l.split('=').next().and_then(|k| k.parse::<u32>().ok()),
                Some(3000..=3319)
            ))
            .map(|l| format!("{l}\n"))
            .collect::<String>()
    ));
    assert_eq!(
        f.params.mod_slots[63].dest, 0,
        "a patch without the upper slots clears them"
    );
}

#[test]
fn n02_envelope_times_are_destinations() {
    assert!(modulation::is_mod_dest(210) && modulation::is_mod_dest(212));
    assert!((200..=206).chain(290..=296).all(modulation::is_mod_dest) && !modulation::is_mod_dest(207));
    let decay_level = |amt: f32| {
        at(
            &levels(
                |e| {
                    e.set_param(118, 0.0);
                    for (id, v) in [(210, 0.5), (212, 400.0), (213, 0.0), (10, 1.0)] {
                        e.set_param(id, v);
                    }
                    slot(e, 0, 2.0, 118.0, 1.0, false);
                    slot_raw(e, 1, 8.0, 212.0, amt, false);
                },
                0.5,
            ),
            0.2,
        )
    };
    let (plain, longer, shorter) = (decay_level(0.0), decay_level(0.3), decay_level(-0.3));
    assert!(
        longer > plain * 2.0 && shorter < plain * 0.3,
        "{shorter} {plain} {longer}"
    );
    let full = env_with_mod(
        &EnvParams {
            attack_ms: 0.5,
            decay_ms: 5.0,
            release_ms: 8000.0,
            hold_ms: 0.0,
            ..EnvParams::default()
        },
        &[1.0, 1.0, 1.0, -1.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    );
    // Time law: a full knob of modulation spans 0..32 s
    assert!(near(full.attack_ms, 32_000.0, 1.0) && near(full.decay_ms, 32_000.0, 1.0) && full.release_ms == 0.0);
    assert!(near(full.hold_ms, 32_000.0, 1e-3) && full.sustain == 0.0);
}

#[test]
fn n03_lfo_shape_controls_are_destinations() {
    assert!(modulation::is_mod_dest(239) && modulation::is_mod_dest(237));
    assert!([236, 237, 238, 239, 1156, 1157, 1158, 1159]
        .into_iter()
        .all(modulation::is_mod_dest));
    let lfo_level = |dest: f32, amt: f32, t: f32| {
        at(
            &levels(
                |e| {
                    e.set_param(118, 0.0);
                    hz_lfo(e, 0, 9.0, 1.0);
                    e.set_param(232, 1.0);
                    e.set_param(10, 1.0);
                    slot(e, 0, 4.0, 118.0, 1.0, false);
                    slot_raw(e, 1, 8.0, dest, amt, false);
                },
                0.6,
            ),
            t,
        )
    };
    let plain = lfo_level(237.0, 0.0, 0.2);
    assert!(near(plain, 0.2, 0.03), "saw up after 0.2 s: {plain}");
    assert!(
        near(lfo_level(237.0, 0.25, 0.2), 0.45, 0.03),
        "phase offset by a quarter"
    );
    assert!(lfo_level(238.0, 0.25, 0.3) < 0.02, "delay 500 ms holds the start value");
    assert!(lfo_level(239.0, 0.25, 0.3) < 0.1, "1 s rise fades the shape in");
    let mut m = [0.0; modulation::LFO_MOD_FIELDS];
    m[..4].copy_from_slice(&[1.0, 0.0, 1.0, 1.0]);
    let q = LfoParams {
        bpm_sync: false,
        ..LfoParams::default()
    };
    assert_eq!(q.timing_secs(120.0, Some(&m)), (2.0, 4.0), "100% spans each knob");
}

#[test]
fn l18_free_lfo_has_no_jump_when_its_rate_modulation_ends() {
    let mut e = rig();
    hz_lfo(&mut e, 0, 1.0, 1.0);
    e.set_param(lfo_param_id(0, 2), 0.0);
    e.set_param(1704, 0.0);
    for (id, v) in [(210, 1.0), (212, 300.0), (213, 0.0)] {
        e.set_param(id, v);
    }
    slot(&mut e, 0, 4.0, 118.0, 0.5, false);
    slot(&mut e, 1, 2.0, 233.0, 0.3, false);
    e.note_on(69, 1.0);
    let mut worst = 0.0_f32;
    let mut last = None;
    for _ in 0..48_000 / 16 {
        render(&mut e, 16);
        let y = e.lfo_vis_y[0];
        if let Some(p) = last {
            worst = worst.max((y - p as f32).abs());
        }
        last = Some(y);
    }
    assert!(
        worst < 0.05,
        "a 1 Hz sine moves < 0.01 per 16 samples even at 3 oct up; worst step {worst}"
    );
}

#[test]
fn l19_free_ping_pong_voices_share_the_clock_direction() {
    let mut e = rig();
    hz_lfo(&mut e, 0, 9.0, 1.0);
    e.set_param(lfo_param_id(0, 2), 0.0);
    e.set_param(1700, 2.0);
    slot(&mut e, 0, 4.0, 118.0, 0.0001, false);
    e.note_on(57, 1.0);
    render(&mut e, 72_000);
    e.note_on(64, 1.0);
    render(&mut e, 24_000);
    let ys: Vec<f32> = e.voices.iter().filter(|v| v.active).map(|v| v.lfos[0].y_vis).collect();
    assert!(
        near(ys[0], ys[1], 1e-3),
        "FREE ignores note timing, so both voices read the same point: {ys:?}"
    );
}

// --- sources, ranges and scope ---

fn tone_amp(buf: &[f32], hz: f32) -> f32 {
    let w = std::f32::consts::TAU * hz / SR;
    let (mut re, mut im) = (0.0_f64, 0.0_f64);
    for (i, &x) in buf.iter().enumerate() {
        re += (x * (w * i as f32).cos()) as f64;
        im += (x * (w * i as f32).sin()) as f64;
    }
    (2.0 * (re * re + im * im).sqrt() / buf.len() as f64) as f32
}

/// OSC A level of two held notes (A3, E4) as a ratio, after `setup`.
fn two_voice_ratio(setup: impl FnOnce(&mut BassSynthEngine), vel: (f32, f32)) -> f32 {
    let mut e = rig();
    e.set_param(2, 0.0);
    setup(&mut e);
    e.note_on(57, vel.0);
    e.note_on(64, vel.1);
    render(&mut e, 4800);
    let buf = render(&mut e, 48_000);
    tone_amp(&buf, 220.0) / tone_amp(&buf, 329.627_56)
}

#[test]
fn s01_velocity_is_per_voice_and_the_mod_wheel_is_global() {
    let velo = two_voice_ratio(
        |e| {
            e.set_param(118, 0.0);
            slot(e, 0, 12.0, 118.0, 1.0, false);
        },
        (0.3, 1.0),
    );
    assert!(near(velo, 0.3, 0.03), "each voice reads its own velocity: {velo}");
    let wheel = two_voice_ratio(
        |e| {
            e.set_param(118, 0.0);
            e.set_param(1800, 0.5);
            slot(e, 0, 25.0, 118.0, 1.0, false);
        },
        (0.3, 1.0),
    );
    assert!(
        near(wheel, 1.0, 0.03),
        "the mod wheel is one value for every voice: {wheel}"
    );
}

#[test]
fn s02_unipolar_runs_from_the_knob_and_bipolar_half_the_amount_around_it() {
    let span = |bip: bool| {
        let lv = levels(
            |e| {
                e.set_param(118, 0.5);
                hz_lfo(e, 0, 9.0, 1.0);
                slot(e, 0, 4.0, 118.0, if bip { 0.8 } else { 0.4 }, bip);
            },
            1.0,
        );
        let s = &lv[4..lv.len() - 4];
        (
            s.iter().cloned().fold(9.0_f32, f32::min),
            s.iter().cloned().fold(0.0_f32, f32::max),
        )
    };
    let (lo, hi) = span(false);
    assert!(near(lo, 0.5, 0.03) && near(hi, 0.9, 0.03), "unipolar {lo}..{hi}");
    let (lo, hi) = span(true);
    assert!(near(lo, 0.1, 0.03) && near(hi, 0.9, 0.03), "bipolar {lo}..{hi}");
}

#[test]
fn s03_negative_modulation_stops_at_the_knob_minimum() {
    let l = steady_level(|e| {
        e.set_param(118, 0.3);
        e.set_param(10, 1.0);
        slot(e, 0, 8.0, 118.0, -1.0, false);
    });
    assert!(l < 0.01, "{l}");
}

#[test]
fn s04_a_global_destination_gets_one_value_however_many_voices_play() {
    let eff = |notes: &[u8]| {
        let mut e = rig();
        e.set_param(2, 0.0);
        for (id, v) in [(400, 1.0), (500, 1.0), (502, 1000.0), (503, 0.0), (10, 1.0)] {
            e.set_param(id, v);
        }
        slot(&mut e, 0, 8.0, 502.0, 0.05, false);
        for &n in notes {
            e.note_on(n, 1.0);
        }
        render(&mut e, 4800);
        e.eq.band_eff_freq_hz[0]
    };
    let (one, three) = (eff(&[57]), eff(&[57, 61, 64]));
    assert!(one > 1010.0, "the slot moves the band: {one}");
    assert!(
        near(three / one, 1.0, 1e-3),
        "three voices must not triple a global modulation: {one} vs {three}"
    );
}

fn osc_a_amp(setup: impl FnOnce(&mut BassSynthEngine)) -> f32 {
    let mut e = rig();
    setup(&mut e);
    e.note_on(69, 1.0);
    render(&mut e, 4800);
    tone_amp(&render(&mut e, 24_000), 440.0)
}

#[test]
fn s05_oscillator_outputs_are_audio_rate_sources() {
    // OSC A at 440 Hz, its level driven sample by sample by OSC B (+17 st, 1174.66 Hz): amplitude modulation
    let am = |b_on: f32| {
        let mut e = rig();
        e.set_param(118, 0.0);
        for (id, v) in [(120, b_on), (123, 1.0), (124, 5.0), (138, 1.0)] {
            e.set_param(id, v);
        }
        slot(&mut e, 0, 56.0, 118.0, 1.0, false);
        e.note_on(69, 1.0);
        render(&mut e, 4800);
        let buf = render(&mut e, 24_000);
        (tone_amp(&buf, 440.0), tone_amp(&buf, 440.0 + 1174.659))
    };
    let full = osc_a_amp(|_| {});
    let (carrier, side) = am(1.0);
    assert!(
        carrier > 0.1 * full && carrier < 0.6 * full,
        "the positive half of OSC B scales OSC A: {carrier} of {full}"
    );
    assert!(
        side > 0.05 * carrier,
        "sideband at 440 + 1174.66 Hz: {side} vs {carrier}"
    );
    let (off, _) = am(0.0);
    assert!(off < 0.01 * full, "a silent OSC B gives nothing: {off}");

    let mut e = rig();
    for id in [120, 140, 160, 170, 172, 180] {
        e.set_param(id, 1.0);
    }
    e.set_param(171, 0.0);
    e.set_param(174, 0.0);
    for k in 0..7 {
        slot_raw(&mut e, k, 55.0 + k as f32, 183.0, 0.0, false);
    }
    e.note_on(57, 1.0);
    render(&mut e, 4800);
    let v = e.voices.iter().find(|v| v.active).unwrap();
    assert!(v.follow.iter().all(|f| (0.0..=1.0).contains(f)), "{:?}", v.follow);
    assert!(
        v.follow[..6].iter().filter(|&&f| f != 0.5).count() >= 4,
        "the outputs are the samples, 0.5 at rest: {:?}",
        v.follow
    );
}

#[test]
fn s06_voice_and_expression_sources_exist() {
    let pair = |src: f32, expr: &dyn Fn(&mut BassSynthEngine)| {
        let mut e = rig();
        e.set_param(2, 0.0);
        e.set_param(118, 0.0);
        slot(&mut e, 0, src, 118.0, 1.0, false);
        e.note_on(57, 1.0);
        e.note_on(64, 1.0);
        expr(&mut e);
        render(&mut e, 4800);
        let buf = render(&mut e, 48_000);
        (tone_amp(&buf, 220.0), tone_amp(&buf, 329.627_56))
    };
    let (a, b) = pair(51.0, &|e| {
        e.set_note_expression(57, 0, 0.3);
        e.set_note_expression(64, 0, 1.0);
    });
    assert!(near(a / b, 0.3, 0.03), "poly aftertouch is per note: {}", a / b);
    let (a, b) = pair(52.0, &|e| e.set_note_expression(57, 1, 1.0));
    assert!(
        b < 0.01 * a && a > 0.0,
        "MPE X is signed: a centred note adds nothing, full bend the whole amount"
    );
    let (a, b) = pair(53.0, &|e| e.set_note_expression(64, 2, 0.5));
    assert!(a < 0.01 * b && b > 0.0, "MPE Y slide on one note only");
    let (a, b) = pair(54.0, &|_| {});
    assert!(a < 0.01 * b && b > 0.0, "voice index: first voice 0, second above");
}

#[test]
fn s07_curve_editor_has_rise_and_fall_smoothing() {
    let unit = unit_peak();
    let mut e = rig();
    e.set_param(118, 0.0);
    e.set_param(10, 0.0);
    slot(&mut e, 0, 8.0, 118.0, 1.0, false);
    let mut c = crate::matrix::ModCurve::default();
    c.on = true;
    c.rise_ms = 200.0;
    let mut blob = [0.0; crate::matrix::MOD_CURVE_BLOB_LEN];
    let n = c.write_blob(&mut blob);
    assert!(e.set_mod_curve_blob(0, false, &blob[..n]));
    e.note_on(69, 1.0);
    render(&mut e, 4800);
    e.set_param(10, 1.0);
    let lv: Vec<f32> = peaks(&render(&mut e, 19_200)).iter().map(|p| p / unit).collect();
    assert!(
        near(at(&lv, 0.1), 0.5, 0.08) && near(at(&lv, 0.35), 1.0, 0.03),
        "RISE 200 ms: {} {}",
        at(&lv, 0.1),
        at(&lv, 0.35)
    );
    e.set_param(10, 0.0);
    let lv: Vec<f32> = peaks(&render(&mut e, 2400)).iter().map(|p| p / unit).collect();
    assert!(
        at(&lv, 0.03) < 0.02,
        "no FALL time drops within the 5 ms controller glide: {}",
        at(&lv, 0.03)
    );
}

#[test]
fn s09_pitch_bend_source_is_the_wheel_position() {
    let lvl = |wheel: f32, range: f32| {
        steady_level(|e| {
            e.set_param(118, 0.5);
            slot(e, 0, 27.0, 118.0, 0.5, false);
            e.set_param(1510, range);
            e.set_param(1511, range);
            e.set_param(1512, wheel);
        })
    };
    assert!(
        near(lvl(1.0, 2.0), 1.0, 0.02),
        "full wheel with a 2 semitone range: {}",
        lvl(1.0, 2.0)
    );
    assert!(near(lvl(1.0, 12.0), 1.0, 0.02), "the range does not scale the source");
    assert!(near(lvl(0.0, 2.0), 0.5, 0.02), "centred wheel adds nothing");
    assert!(near(lvl(-1.0, 12.0), 0.0, 0.02), "down swings below the knob");
}

#[test]
fn m07b_crv_on_a_bipolar_slot_keeps_the_knob_in_the_middle() {
    let lvl = |m: f32| {
        steady_level(|e| {
            e.set_param(118, 0.5);
            e.set_param(10, m);
            slot(e, 0, 8.0, 118.0, 0.8, true);
            e.set_param(806, 0.7);
        })
    };
    assert!(near(lvl(0.5), 0.5, 0.02), "centre stays at the knob: {}", lvl(0.5));
    assert!(near(lvl(1.0), 0.9, 0.02) && near(lvl(0.0), 0.1, 0.02));
    let bent = 0.5 + 0.4 * 0.5_f32.powf(4.0_f32.powf(-0.7));
    assert!(near(lvl(0.75), bent, 0.02), "{} vs {bent}", lvl(0.75));
}

#[test]
fn s08_velocity_and_note_sources_follow_a_drawn_graph() {
    use crate::key_curves::{KEY_NOTE, KEY_VELO};
    let velo = ModCurve::from_points(&[(0.0, 0.1, 0.0), (0.5, 0.9, 0.0), (1.0, 0.3, 0.0)]);
    let note = ModCurve::from_points(&[(0.0, 0.8, 0.0), (0.5, 0.2, 0.4), (1.0, 0.6, 0.0)]);
    let level = |src: f32, key: u8, vel: f32| {
        let peak = |knob: f32, routed: bool| {
            let mut e = rig();
            e.set_param(crate::param_ids::param::VELO_AMP, 0.0);
            e.key_curves.curves[KEY_VELO] = velo;
            e.key_curves.curves[KEY_NOTE] = note;
            e.set_param(118, knob);
            if routed {
                slot(&mut e, 0, src, 118.0, 1.0, false);
            }
            e.note_on(key, vel);
            render(&mut e, 4800);
            render(&mut e, 9600).iter().fold(0.0_f32, |a, &x| a.max(x.abs()))
        };
        peak(0.0, true) / peak(1.0, false)
    };
    for v in [0.2_f32, 0.5, 0.8, 1.0] {
        let (got, want) = (level(12.0, 69, v), velo.eval(v));
        assert!(near(got, want, 0.03), "VELO {v}: {got} vs the drawn {want}");
    }
    for key in [36_u8, 64, 100] {
        let (got, want) = (level(13.0, key, 1.0), note.eval(key as f32 / 127.0));
        assert!(near(got, want, 0.03), "NOTE {key}: {got} vs the drawn {want}");
    }
}

fn block_render(block: usize, setup: &dyn Fn(&mut BassSynthEngine)) -> Vec<f32> {
    let mut e = rig();
    setup(&mut e);
    e.note_on(45, 1.0);
    let total = 48_000;
    let mut out = Vec::with_capacity(total * 2 + block * 2);
    let (mut l, mut r) = (vec![0.0_f32; block], vec![0.0_f32; block]);
    let mut second = false;
    while out.len() < total * 2 {
        if !second && out.len() >= 2 * 24_576 {
            e.note_on(52, 0.8);
            second = true;
        }
        e.process_block(&mut l, &mut r);
        for i in 0..block {
            out.push(l[i]);
            out.push(r[i]);
        }
    }
    out.truncate(total * 2);
    out
}

#[test]
fn modulation_is_independent_of_the_block_size() {
    let setups: [(&str, &dyn Fn(&mut BassSynthEngine)); 4] = [
        ("fx param", &|e| {
            hz_lfo(e, 0, 0.0, 3.7);
            for (id, v) in [(283, 1.0), (286, 0.6), (285, 0.5)] {
                e.set_param(id, v);
            }
            slot_raw(e, 0, 4.0, 284.0, 0.4, true);
        }),
        ("fx switch", &|e| {
            hz_lfo(e, 0, 7.0, 5.3);
            for (id, v) in [(270, 1.0), (272, 1.0), (273, 1.0), (274, 20.0)] {
                e.set_param(id, v);
            }
            slot_raw(e, 0, 4.0, 270.0, 1.0, true);
            slot_raw(e, 1, 4.0, 271.0, 0.5, false);
        }),
        ("filter cutoff", &|e| {
            hz_lfo(e, 0, 1.0, 6.1);
            for (id, v) in [(180, 1.0), (182, 400.0), (183, 0.5)] {
                e.set_param(id, v);
            }
            slot_raw(e, 0, 4.0, 182.0, 0.5, false);
        }),
        ("dynamic eq", &|e| {
            hz_lfo(e, 0, 7.0, 4.3);
            for (id, v) in [
                (400, 1.0),
                (560, 1.0),
                (562, 300.0),
                (563, 9.0),
                (567, 1.0),
                (568, -12.0),
                (569, -40.0),
                (590, 0.0),
                (593, 12.0),
                (283, 1.0),
                (286, 0.4),
            ] {
                e.set_param(id, v);
            }
            slot_raw(e, 0, 4.0, 564.0, 0.5, true);
            slot_raw(e, 1, 4.0, 590.0, 1.0, false);
            slot_raw(e, 2, 38.0, 284.0, 0.5, false);
        }),
    ];
    for (name, setup) in setups {
        let a = block_render(32, setup);
        let b = block_render(128, setup);
        assert!(a.iter().any(|x| x.abs() > 0.01), "{name}: audible");
        let first = a.iter().zip(&b).position(|(p, q)| p != q);
        assert_eq!(
            first, None,
            "{name}: 32 vs 128 frame blocks, first difference (interleaved index)"
        );
    }
}

#[test]
fn m05b_slots_and_knob_are_summed_then_clamped_once() {
    let sum = |knob: f32, a: f32, b: f32| {
        steady_level(|e| {
            e.set_param(118, knob);
            slot(e, 0, 34.0, 118.0, a, false);
            slot(e, 1, 34.0, 118.0, b, false);
        })
    };
    assert!(
        near(sum(0.8, 0.8, -0.6), 1.0, 0.02),
        "past the top, then back: {}",
        sum(0.8, 0.8, -0.6)
    );
    assert!(
        near(sum(0.2, -0.6, 0.5), 0.1, 0.02),
        "below zero, then back: {}",
        sum(0.2, -0.6, 0.5)
    );
    assert!(
        near(sum(0.8, 0.8, 0.0), 1.25, 0.02),
        "the total stops at the knob maximum"
    );
}

fn slot_timing(e: &mut BassSynthEngine, s: usize, f: impl FnOnce(&mut crate::matrix::ModCurve)) {
    let mut c = e.mod_curves[s][0];
    f(&mut c);
    let mut blob = [0.0; crate::matrix::MOD_CURVE_BLOB_LEN];
    let n = c.write_blob(&mut blob);
    assert!(e.set_mod_curve_blob(s, false, &blob[..n]));
}

#[test]
fn s10_slot_delay_holds_the_output_after_note_on() {
    let lv = levels(
        |e| {
            e.set_param(118, 0.0);
            slot(e, 0, 34.0, 118.0, 1.0, false);
            slot_timing(e, 0, |c| c.delay = 100.0);
        },
        0.3,
    );
    assert!(
        at(&lv, 0.05) < 0.01 && near(at(&lv, 0.2), 1.0, 0.03),
        "100 ms: {} {}",
        at(&lv, 0.05),
        at(&lv, 0.2)
    );
    let lv = levels(
        |e| {
            e.params.bpm = 120.0;
            e.set_param(118, 0.0);
            slot(e, 0, 34.0, 118.0, 1.0, false);
            slot_timing(e, 0, |c| {
                c.delay = 0.25;
                c.delay_sync = true;
            });
        },
        0.3,
    );
    assert!(
        at(&lv, 0.1) < 0.01 && near(at(&lv, 0.2), 1.0, 0.03),
        "1/16 at 120 BPM is 125 ms: {} {}",
        at(&lv, 0.1),
        at(&lv, 0.2)
    );
}

#[test]
fn s11_linked_fall_follows_rise() {
    let unit = unit_peak();
    let drop = |link: bool| {
        let mut e = rig();
        e.set_param(118, 0.0);
        e.set_param(10, 1.0);
        slot(&mut e, 0, 8.0, 118.0, 1.0, false);
        slot_timing(&mut e, 0, |c| {
            c.on = true;
            c.rise_ms = 200.0;
            c.link = link;
        });
        e.note_on(69, 1.0);
        render(&mut e, 19_200);
        e.set_param(10, 0.0);
        let lv: Vec<f32> = peaks(&render(&mut e, 4800)).iter().map(|p| p / unit).collect();
        at(&lv, 0.05)
    };
    assert!(drop(false) < 0.02, "unlinked: no FALL time");
    assert!(
        near(drop(true), 0.75, 0.06),
        "linked: FALL is 200 ms too: {}",
        drop(true)
    );
}

// --- matrix fixes: macro chains, NOTE range, controller smoothing, global modulation without voices ---

/// FX modulation applied sample by sample (Disable Smoothing) with DELAY MIX at 0 as a probe.
fn fx_probe(sr: f32) -> BassSynthEngine {
    let mut e = BassSynthEngine::new(sr);
    e.init_patch();
    for (id, v) in [(400, 0.0), (1852, 1.0), (286, 0.0)] {
        e.set_param(id, v);
    }
    e
}

fn probe(e: &BassSynthEngine) -> f32 {
    e.fx_eff.delay_mix
}

#[test]
fn fix1_macro_reads_a_modulated_macro_whatever_the_slot_order() {
    for order in [[0, 1, 2], [2, 1, 0]] {
        let lvl = steady_level(|e| {
            e.set_param(118, 0.0);
            slot_raw(e, order[0], 34.0, 11.0, 0.8, false);
            slot_raw(e, order[1], 9.0, 10.0, 1.0, false);
            slot(e, order[2], 8.0, 118.0, 1.0, false);
        });
        assert!(
            near(lvl, 0.8, 0.03),
            "Fixed -> Macro 2 -> Macro 1 -> OSC A level, order {order:?}: {lvl}"
        );
    }
    let lvl = steady_level(|e| {
        e.set_param(118, 0.0);
        slot_raw(e, 0, 34.0, 12.0, 1.0, false);
        slot_raw(e, 1, 10.0, 11.0, 0.5, false);
        slot_raw(e, 2, 9.0, 10.0, 1.0, false);
        slot(e, 3, 8.0, 118.0, 1.0, false);
    });
    assert!(near(lvl, 0.5, 0.03), "three-macro chain: {lvl}");
    // A loop between two macros stays bounded and does not feed back across samples
    let mut e = fx_probe(SR);
    slot_raw(&mut e, 0, 8.0, 11.0, 1.0, false);
    slot_raw(&mut e, 1, 9.0, 10.0, 0.5, false);
    slot_raw(&mut e, 2, 8.0, 286.0, 1.0, false);
    e.set_param(10, 0.2);
    e.note_on(45, 1.0);
    render(&mut e, 4800);
    let a = probe(&e);
    render(&mut e, 4800);
    assert!(
        a.is_finite() && (0.0..=1.0).contains(&a) && probe(&e) == a,
        "macro loop is stable: {a} {}",
        probe(&e)
    );
}

#[test]
fn fix2_note_source_spans_the_whole_midi_range() {
    for n in [0u8, 12, 60, 108, 127] {
        let mut e = fx_probe(SR);
        slot_raw(&mut e, 0, 13.0, 286.0, 1.0, false);
        e.note_on(n, 1.0);
        render(&mut e, 4800);
        let want = n as f32 / 127.0;
        assert!(near(probe(&e), want, 1e-3), "note {n}: {} vs {want}", probe(&e));
    }
}

#[test]
fn fix3_controller_sources_glide_over_5_ms_at_any_rate() {
    for sr in [44_100.0, 96_000.0] {
        // (source, its param, value that drives the slot to 1)
        for (src, id, on) in [
            (8.0, 10, 1.0),
            (24.0, 17, 1.0),
            (25.0, 1800, 1.0),
            (26.0, 1801, 1.0),
            (27.0, 4, 24.0),
        ] {
            let mut e = fx_probe(sr);
            slot_raw(&mut e, 0, src, 286.0, 1.0, false);
            e.note_on(45, 1.0);
            render(&mut e, (0.05 * sr) as usize);
            assert!(probe(&e) < 1e-3, "src {src} at rest");
            e.set_param(id, on);
            render(&mut e, 1);
            assert!(
                probe(&e) < 0.05,
                "src {src} @ {sr}: no step on the first sample: {}",
                probe(&e)
            );
            render(&mut e, (0.005 * sr) as usize - 1);
            assert!(
                near(probe(&e), 0.632, 0.04),
                "src {src} @ {sr}: one time constant after 5 ms: {}",
                probe(&e)
            );
            render(&mut e, (0.05 * sr) as usize);
            assert!(near(probe(&e), 1.0, 2e-3), "src {src} @ {sr}: settles: {}", probe(&e));
        }
    }
}

#[test]
fn fix4_global_sources_drive_fx_without_a_voice() {
    for (src, id) in [(8.0, 10), (25.0, 1800), (26.0, 1801)] {
        let mut e = fx_probe(SR);
        slot_raw(&mut e, 0, src, 286.0, 1.0, false);
        render(&mut e, 2400);
        assert!(probe(&e) < 1e-3);
        e.set_param(id, 0.7);
        render(&mut e, 4800);
        assert!(
            near(probe(&e), 0.7, 2e-3),
            "src {src}, no note ever played: {}",
            probe(&e)
        );
        e.note_on(45, 1.0);
        render(&mut e, 2400);
        e.note_off(45);
        render(&mut e, 48_000);
        assert_eq!(e.active_voice_count(), 0);
        e.set_param(id, 0.2);
        render(&mut e, 4800);
        assert!(
            near(probe(&e), 0.2, 2e-3),
            "src {src}, after the voice ended: {}",
            probe(&e)
        );
    }
    // Mono LFO: keeps moving the FX param with no voice
    let mut e = fx_probe(SR);
    hz_lfo(&mut e, 0, 0.0, 5.0);
    e.set_param(1701, 1.0);
    slot_raw(&mut e, 0, 4.0, 286.0, 1.0, false);
    let mut seen = Vec::new();
    for _ in 0..40 {
        render(&mut e, 240);
        seen.push(probe(&e));
    }
    let (lo, hi) = seen.iter().fold((1.0_f32, 0.0_f32), |(a, b), &v| (a.min(v), b.max(v)));
    assert!(
        lo < 0.1 && hi > 0.9,
        "mono LFO sweeps the delay mix with no voice: {lo}..{hi}"
    );
    // A per-voice source holds its last value after the voice ends
    let mut e = fx_probe(SR);
    slot_raw(&mut e, 0, 12.0, 286.0, 1.0, false);
    e.note_on(45, 0.6);
    render(&mut e, 2400);
    e.note_off(45);
    render(&mut e, 48_000);
    assert_eq!(e.active_voice_count(), 0);
    assert!(near(probe(&e), 0.6, 2e-3), "velocity holds: {}", probe(&e));
}

/// RMS of the delay tail through the dynamic EQ after the only note has ended; `slot_src` drives EQ output gain.
fn eq_tail_rms(slot_src: Option<(f32, f32)>, macro_in_tail: Option<f32>) -> f32 {
    let mut e = BassSynthEngine::new(SR);
    e.init_patch();
    for (id, v) in [
        (400, 1.0),
        (283, 1.0),
        (284, 120.0),
        (285, 0.8),
        (286, 0.6),
        (204, 5.0),
        (0, 0.3),
    ] {
        e.set_param(id, v);
    }
    if let Some((src, amt)) = slot_src {
        slot_raw(&mut e, 0, src, 404.0, amt, false);
    }
    e.note_on(45, 1.0);
    render(&mut e, 2400);
    e.note_off(45);
    render(&mut e, 9600);
    assert_eq!(e.active_voice_count(), 0);
    if let Some(m) = macro_in_tail {
        e.set_param(10, m);
    }
    render(&mut e, 2400);
    let tail = render(&mut e, 19_200);
    (tail.iter().map(|x| x * x).sum::<f32>() / tail.len() as f32).sqrt()
}

#[test]
fn fix4_dynamic_eq_modulation_holds_and_follows_global_sources_in_tails() {
    let plain = eq_tail_rms(None, None);
    assert!(plain > 1e-4, "delay tail audible: {plain}");
    // Velocity -> output gain -12 dB: held through the tail instead of snapping back
    let held = eq_tail_rms(Some((12.0, -0.25)), None) / plain;
    assert!(
        held > 0.2 && held < 0.32,
        "per-voice EQ modulation holds after the voice: {held}"
    );
    // Macro 1 moved while only the tail plays still reaches the EQ
    let moved = eq_tail_rms(Some((8.0, -0.25)), Some(1.0)) / plain;
    assert!(
        moved > 0.2 && moved < 0.32,
        "global source drives the EQ with no voice: {moved}"
    );
}

#[test]
fn fix5_pitch_bend_is_signed_rests_at_zero_uni_adds_x_times_a_bi_x_times_a_half() {
    let pb = |st: f32, bip: bool| {
        let mut e = fx_probe(SR);
        e.set_param(286, 0.5);
        slot_raw(&mut e, 0, 27.0, 286.0, 0.5, bip);
        e.set_param(4, st);
        e.note_on(45, 1.0);
        render(&mut e, 4800);
        probe(&e)
    };
    for bip in [false, true] {
        let gain = if bip { 0.25 } else { 0.5 };
        for (st, x) in [(0.0, 0.0), (24.0, 1.0), (-24.0, -1.0), (12.0, 0.5), (-12.0, -0.5)] {
            let want = 0.5 + gain * x;
            assert!(
                near(pb(st, bip), want, 1e-3),
                "{st} st (bipolar {bip}): {} vs {want}",
                pb(st, bip)
            );
        }
    }
}

#[test]
fn fix6_mono_lfo_rate_and_shape_follow_the_newest_voice() {
    let mut e = rig();
    e.set_param(2, 0.0);
    e.set_param(204, 5.0);
    hz_lfo(&mut e, 0, 0.0, 2.0);
    e.set_param(1701, 1.0);
    slot_raw(&mut e, 0, 4.0, 286.0, 0.1, false);
    slot_raw(&mut e, 1, 12.0, 233.0, 0.5, false);
    slot_raw(&mut e, 2, 12.0, 236.0, 0.5, false);
    e.note_on(40, 0.5);
    render(&mut e, 480);
    e.note_on(52, 1.0);
    render(&mut e, 480);
    e.note_off(40);
    render(&mut e, 9600);
    e.note_on(64, 0.1);
    render(&mut e, 480);
    let newest = e
        .voices
        .iter()
        .enumerate()
        .filter(|(_, v)| v.active)
        .max_by_key(|(_, v)| v.age)
        .map(|(i, v)| (i, v.note))
        .unwrap();
    assert_eq!(newest.1, 64);
    assert!(
        e.voices[newest.0 + 1..].iter().any(|v| v.active),
        "an older voice is iterated after the newest one"
    );
    let want = 0.1 * 0.5;
    assert!(
        near(e.mono_lfo_rate_knob[0], want, 1e-4),
        "rate from the newest voice: {}",
        e.mono_lfo_rate_knob[0]
    );
    assert!(
        near(e.mono_lfo_mod[0][0], want, 1e-4),
        "shape mod from the newest voice: {}",
        e.mono_lfo_mod[0][0]
    );
}

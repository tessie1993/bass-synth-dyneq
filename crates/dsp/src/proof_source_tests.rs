//! Every modulation source moves a destination the way its name says, and the LFO shapes, modes,
//! trigger modes, rates, sync values, delay, rise, smooth and phase are measured.

use crate::math::Rng;
use crate::modulation::{lfo_param_id, LfoParams, LfoState, NUM_MOD_SOURCES, SYNC_BEATS};
use crate::proof_rig::*;
use crate::BassSynthEngine;

const NOTE: u8 = 69;
const NOTE_HI: u8 = 93;

/// OSC A alone at level 0.3; `src` at full scale raises it by 0.625.
fn src_rig(src: u32) -> BassSynthEngine {
    let mut e = fresh();
    set_all(&mut e, &[(400, 0.0), (0, 0.25), (118, 0.3), (107, 1.0), (204, 400.0)]);
    row(&mut e, 0, src, 118, 0.5, false);
    e
}

/// Peak of the left channel 60 to 110 ms from now.
fn level(e: &mut BassSynthEngine) -> f32 {
    take(e, 2880);
    peak(&left(&take(e, 2400)))
}

fn played(e: &mut BassSynthEngine, note: u8, velocity: f32) -> f32 {
    e.note_on(note, velocity);
    level(e)
}

/// The high condition must be louder than the low one by the factor `want`.
fn expect(lines: &mut Vec<String>, name: &str, lo: f32, hi: f32, want: f32) {
    if !(lo.is_finite() && hi.is_finite() && hi > lo * want) {
        lines.push(format!(
            "SOURCE|{name}|level at the low condition {lo}|at the high condition {hi}|expected a ratio above {want}"
        ));
    }
}

fn pan_run(src: u32, setup: &[(u32, f32)], amount: f32) -> Vec<f32> {
    let mut e = fresh();
    set_all(&mut e, &[(0, 0.25), (118, 0.3)]);
    set_all(&mut e, setup);
    row(&mut e, 0, src, 117, amount, false);
    e.note_on(57, 1.0);
    take(&mut e, 9600)
}

/// A source with no simple stimulus is live when a row from it onto OSC A pan changes the output.
fn expect_alive(lines: &mut Vec<String>, name: &str, src: u32, setup: &[(u32, f32)]) {
    let d = max_diff(&pan_run(src, setup, 0.0), &pan_run(src, setup, 0.8));
    if !(d > 1e-4) {
        lines.push(format!(
            "SOURCE|{name}|a row at 80% onto OSC A pan changes the output by {d}"
        ));
    }
}

fn note_series(src: u32) -> Vec<f32> {
    let mut e = src_rig(src);
    e.set_param(204, 5.0);
    (0..6)
        .map(|_| {
            let v = played(&mut e, NOTE, 1.0);
            e.note_off(NOTE);
            take(&mut e, 4800);
            v
        })
        .collect()
}

#[test]
fn c1_every_source_moves_a_destination_as_its_name_says() {
    let mut lines = Vec::new();
    let mut seen: Vec<u32> = Vec::new();

    for (i, (src, base)) in [(1u32, 200u32), (2, 210), (3, 220), (14, 290)].into_iter().enumerate() {
        let run = |sustain: f32| {
            let mut e = src_rig(src);
            set_all(&mut e, &[(base + 2, 10.0), (base + 3, sustain)]);
            played(&mut e, NOTE, 1.0)
        };
        expect(
            &mut lines,
            &format!("ENV {} (sustain 0.1 / 1)", i + 1),
            run(0.1),
            run(1.0),
            1.5,
        );
        seen.push(src);
    }

    for l in 0..10 {
        let run = |phase: f32| {
            let mut e = src_rig(lfo_src(l));
            for (k, v) in [
                (0, 0.0),
                (1, 9.0),
                (2, 1.0),
                (3, 0.5),
                (4, 0.0),
                (6, 0.0),
                (7, phase),
                (8, 0.0),
                (9, 0.0),
            ] {
                e.set_param(lfo_param_id(l, k), v);
            }
            played(&mut e, NOTE, 1.0)
        };
        expect(
            &mut lines,
            &format!("LFO {} (slow saw started at 0.1 / 0.8)", l + 1),
            run(0.1),
            run(0.8),
            1.5,
        );
        seen.push(lfo_src(l));
    }

    for m in 0..8 {
        let run = |v: f32| {
            let mut e = src_rig(macro_src(m));
            e.set_param(10 + m as u32, v);
            played(&mut e, NOTE, 1.0)
        };
        expect(
            &mut lines,
            &format!("Macro {} (0.1 / 0.9)", m + 1),
            run(0.1),
            run(0.9),
            1.5,
        );
        seen.push(macro_src(m));
    }

    let vel = |v: f32| played(&mut src_rig(SRC_VELOCITY), NOTE, v);
    expect(&mut lines, "Velocity (0.2 / 1)", vel(0.2), vel(1.0), 1.5);
    seen.push(SRC_VELOCITY);

    let key = |n: u8| played(&mut src_rig(SRC_NOTE), n, 1.0);
    expect(&mut lines, "Note (24 / 108)", key(24), key(108), 1.4);
    seen.push(SRC_NOTE);

    for (name, src, id) in [
        ("Mod Wheel", SRC_MOD_WHEEL, 1800u32),
        ("Aftertouch", SRC_AFTERTOUCH, 1801),
    ] {
        let run = |v: f32| {
            let mut e = src_rig(src);
            e.set_param(id, v);
            played(&mut e, NOTE, 1.0)
        };
        expect(&mut lines, &format!("{name} (0.1 / 0.9)"), run(0.1), run(0.9), 1.5);
        seen.push(src);
    }

    let bend = |v: f32| {
        let mut e = src_rig(27);
        e.set_param(1512, v);
        played(&mut e, NOTE, 1.0)
    };
    expect(&mut lines, "Pitch Bend (wheel 0 / +1)", bend(0.0), bend(1.0), 1.5);
    expect(&mut lines, "Pitch Bend (wheel -1 / 0)", bend(-1.0), bend(0.0), 1.5);
    seen.push(27);

    for src in [28u32, 29, 30] {
        let v = note_series(src);
        let (lo, hi) = (v.iter().cloned().fold(f32::MAX, f32::min), peak(&v));
        expect(
            &mut lines,
            &format!("Note-On Random, source {src} (6 notes)"),
            lo,
            hi,
            1.1,
        );
        seen.push(src);
    }

    for src in [31u32, 32] {
        let v = note_series(src);
        expect(
            &mut lines,
            &format!("Note-On Alternate, source {src} (notes 1 and 2)"),
            v[0].min(v[1]),
            v[0].max(v[1]),
            1.5,
        );
        if (v[2] - v[0]).abs() > 0.05 * v[0].abs().max(1e-6) {
            lines.push(format!(
                "SOURCE|Note-On Alternate, source {src}|note 3 should repeat note 1|levels {v:?}"
            ));
        }
        seen.push(src);
    }

    let rel = |rv: f32| {
        let mut e = src_rig(33);
        e.note_on(NOTE, 1.0);
        take(&mut e, 2400);
        e.note_off_velocity(NOTE, rv);
        level(&mut e)
    };
    expect(&mut lines, "Release Velocity (0.1 / 1)", rel(0.1), rel(1.0), 1.5);
    seen.push(33);

    expect(
        &mut lines,
        "Fixed (no row / row)",
        played(&mut src_rig(0), NOTE, 1.0),
        played(&mut src_rig(SRC_FIXED), NOTE, 1.0),
        1.5,
    );
    seen.push(SRC_FIXED);

    let voices = |extra: &[u8]| {
        let mut e = src_rig(35);
        e.note_on(NOTE, 1.0);
        for &n in extra {
            e.note_on(n, 1.0);
        }
        take(&mut e, 2880);
        tone_amp(&left(&take(&mut e, 4800)), 440.0)
    };
    expect(
        &mut lines,
        "Active Voices (1 / 4 notes, level of the first)",
        voices(&[]),
        voices(&[61, 66, 75]),
        1.3,
    );
    seen.push(35);

    let second = |with_first: bool| {
        let mut e = src_rig(54);
        e.set_param(2401, 2.0);
        if with_first {
            e.note_on(NOTE, 1.0);
        }
        e.note_on(76, 1.0);
        take(&mut e, 2880);
        tone_amp(&left(&take(&mut e, 4800)), 659.26)
    };
    expect(
        &mut lines,
        "Voice Index (a note as first / second voice)",
        second(false),
        second(true),
        1.2,
    );
    seen.push(54);

    for (name, src, kind) in [
        ("Poly Aftertouch", 51u32, 0u32),
        ("Note Expression X", 52, 1),
        ("Note Expression Y", 53, 2),
    ] {
        let run = |v: f32| {
            let mut e = src_rig(src);
            e.note_on(NOTE, 1.0);
            e.set_note_expression(NOTE, kind, v);
            level(&mut e)
        };
        expect(&mut lines, &format!("{name} (0.1 / 0.9)"), run(0.1), run(0.9), 1.5);
        seen.push(src);
    }

    // White noise beside OSC A, so the top bands (band 7 sits at 5 kHz) have something to act on
    let mut eq: Vec<(u32, f32)> = vec![(400, 1.0), (170, 1.0), (171, 0.0), (172, 0.5), (174, 0.0)];
    for band in 0..7u32 {
        let b = 500 + 30 * band;
        eq.extend([
            (b, 1.0),
            (b + 2, 80.0 * 2.0_f32.powi(band as i32)),
            (b + 3, 6.0),
            (b + 7, 1.0),
            (b + 8, -12.0),
            (b + 9, -50.0),
        ]);
    }
    for src in 36..=50u32 {
        let name = match src {
            36..=42 => format!("EQ band {} gain reduction", src - 35),
            43..=49 => format!("EQ band {} level", src - 42),
            _ => "EQ input level".to_string(),
        };
        expect_alive(&mut lines, &name, src, &eq);
        seen.push(src);
    }

    let all_on: [(u32, f32); 9] = [
        (120, 1.0),
        (140, 1.0),
        (160, 1.0),
        (163, 0.5),
        (170, 1.0),
        (172, 0.3),
        (180, 1.0),
        (190, 1.0),
        (139, 1.0),
    ];
    for (i, name) in ["OSC A", "OSC B", "OSC C", "Sub", "Noise", "Filter 1", "Filter 2"]
        .into_iter()
        .enumerate()
    {
        let src = 55 + i as u32;
        expect_alive(&mut lines, &format!("{name} follower"), src, &all_on);
        seen.push(src);
    }

    for l in 0..10 {
        let path: [(u32, f32); 3] = [
            (lfo_param_id(l, 0), 4.0),
            (lfo_param_id(l, 4), 0.0),
            (lfo_param_id(l, 3), 5.0),
        ];
        let src = 62 + l as u32;
        expect_alive(&mut lines, &format!("LFO {} Y in path mode", l + 1), src, &path);
        let d = max_diff(&pan_run(src, &path, 0.8), &pan_run(lfo_src(l), &path, 0.8));
        if !(d > 1e-4) {
            lines.push(format!(
                "SOURCE|LFO {} Y in path mode|same output as the X source ({d})",
                l + 1
            ));
        }
        seen.push(src);
    }

    for src in 1..NUM_MOD_SOURCES as u32 {
        if !seen.contains(&src) {
            lines.push(format!("SOURCE|source {src}|no check covers it"));
        }
    }
    assert!(lines.is_empty(), "{} lines\n{}", lines.len(), lines.join("\n"));
}

fn hz_params(shape: u8, hz: f32) -> LfoParams {
    LfoParams {
        shape,
        rate_hz: hz,
        bpm_sync: false,
        ..Default::default()
    }
}

fn ticks(p: &LfoParams, bpm: f32, dt: f32, n: usize) -> Vec<f32> {
    let mut st = LfoState::default();
    let mut rng = Rng::new(9);
    st.note_on(p);
    (0..n).map(|_| st.tick(p, bpm, dt, 1.0, &mut rng)).collect()
}

fn low_high(x: &[f32]) -> (f32, f32) {
    (
        x.iter().cloned().fold(f32::MAX, f32::min),
        x.iter().cloned().fold(f32::MIN, f32::max),
    )
}

#[test]
fn d1_every_shape_cycles_at_the_hz_rate_inside_0_to_1() {
    let mut lines = Vec::new();
    for shape in 0..14u8 {
        let out = ticks(&hz_params(shape, 5.0), 120.0, 1e-3, 800);
        let (lo, hi) = low_high(&out);
        let off_cycle = (200..600).filter(|&i| (out[i] - out[i + 200]).abs() > 0.02).count();
        if !(lo >= -1e-4 && hi <= 1.0001 && hi - lo >= 0.3 && off_cycle <= 6) {
            lines.push(format!(
                "SHAPE|{shape}|range {lo}..{hi}|{off_cycle} of 400 samples differ one 200 ms cycle later"
            ));
        }
    }
    assert!(lines.is_empty(), "{}", lines.join("\n"));
}

/// OSC A alone, LFO `l` (square, 10 Hz, retrigger, no sync) raising its level from 0.2 by 0.75.
fn lfo_engine(l: usize, fields: &[(u32, f32)]) -> BassSynthEngine {
    let mut e = fresh();
    set_all(
        &mut e,
        &[(400, 0.0), (0, 0.25), (118, 0.2), (107, 1.0), (200, 0.5), (203, 1.0)],
    );
    for (k, v) in [
        (0, 0.0),
        (1, 7.0),
        (2, 1.0),
        (3, 10.0),
        (4, 0.0),
        (6, 0.0),
        (7, 0.0),
        (8, 0.0),
        (9, 0.0),
    ] {
        e.set_param(lfo_param_id(l, k), v);
    }
    for &(k, v) in fields {
        e.set_param(lfo_param_id(l, k), v);
    }
    row(&mut e, 0, lfo_src(l), 118, 0.6, false);
    e
}

/// Level per millisecond of the next `ms` milliseconds.
fn level_trace(e: &mut BassSynthEngine, ms: usize) -> Vec<f32> {
    envelope(&left(&take(e, ms * 48)), 48)
}

fn swing(env: &[f32]) -> f32 {
    let (lo, hi) = low_high(env);
    (hi - lo) / hi.max(1e-9)
}

/// Seconds between rising edges of the level, skipping the first 20 ms.
fn level_period(e: &mut BassSynthEngine, ms: usize) -> Option<f32> {
    let env = level_trace(e, ms);
    let env = &env[20..];
    let (lo, hi) = low_high(env);
    if hi <= 0.0 || hi - lo < 0.2 * hi {
        return None;
    }
    let mid = 0.5 * (lo + hi);
    let rises: Vec<usize> = (1..env.len()).filter(|&i| env[i - 1] < mid && env[i] >= mid).collect();
    if rises.len() < 2 {
        return None;
    }
    Some((rises[rises.len() - 1] - rises[0]) as f32 * 0.001 / (rises.len() - 1) as f32)
}

fn expect_period(lines: &mut Vec<String>, name: &str, e: &mut BassSynthEngine, want: f32, tol: f32) {
    e.note_on(NOTE_HI, 1.0);
    match level_period(e, 600) {
        Some(got) if (got / want - 1.0).abs() <= tol => {}
        got => lines.push(format!(
            "RATE|{name}|expected a period of {want} s|measured {got:?} from the output level"
        )),
    }
}

#[test]
fn d2_every_lfo_mode_moves_its_destination_on_the_first_and_last_lfo() {
    let mut lines = Vec::new();
    for l in [0usize, 9] {
        for mode in 0..=5u32 {
            let mut e = lfo_engine(l, &[(0, mode as f32), (1, 1.0)]);
            e.note_on(NOTE_HI, 1.0);
            let mut vis = Vec::new();
            let mut env = Vec::new();
            for _ in 0..300 {
                env.extend(level_trace(&mut e, 1));
                vis.push(e.lfo_vis_x[l]);
            }
            let (lo, hi) = low_high(&vis);
            let moved = swing(&env[20..]);
            if !(lo >= -1e-4 && hi <= 1.0001 && hi - lo > 0.05 && moved > 0.1) {
                lines.push(format!(
                    "MODE|LFO {} mode {mode}|value range {lo}..{hi}|output level swing {moved}",
                    l + 1
                ));
            }
        }
    }
    assert!(lines.is_empty(), "{}", lines.join("\n"));
}

#[test]
fn d3_trigger_modes_restart_run_free_or_play_once() {
    let mut lines = Vec::new();
    let at_second_note = |trig: f32| {
        let mut e = lfo_engine(0, &[(1, 9.0), (2, trig), (3, 2.0)]);
        e.set_param(1704, 0.0);
        e.note_on(60, 1.0);
        take(&mut e, 9600);
        e.note_on(64, 1.0);
        take(&mut e, 240);
        e.lfo_vis_x[0]
    };
    let (free, retrig) = (at_second_note(0.0), at_second_note(1.0));
    if !(retrig < 0.1) {
        lines.push(format!(
            "TRIG|retrigger|2 Hz saw 5 ms after a second note reads {retrig}, expected about 0.01"
        ));
    }
    if !(free > 0.3 && free < 0.5) {
        lines.push(format!(
            "TRIG|free|2 Hz saw 205 ms after the first note reads {free}, expected about 0.41"
        ));
    }
    let late = |trig: f32| {
        let mut e = lfo_engine(0, &[(1, 9.0), (2, trig), (3, 2.0)]);
        e.note_on(60, 1.0);
        take(&mut e, 36_000);
        let a = e.lfo_vis_x[0];
        take(&mut e, 4800);
        (a, e.lfo_vis_x[0])
    };
    let (a, b) = late(2.0);
    if !((a - b).abs() < 1e-3) {
        lines.push(format!("TRIG|envelope|still moving after its one cycle: {a} then {b}"));
    }
    let (a, b) = late(1.0);
    if !((a - b).abs() > 0.05) {
        lines.push(format!("TRIG|retrigger|stopped cycling: {a} then {b}"));
    }
    assert!(lines.is_empty(), "{}", lines.join("\n"));
}

#[test]
fn d4_hz_rates_x10_and_rate_scale_give_the_period_they_name() {
    let mut lines = Vec::new();
    for l in [0usize, 5] {
        for hz in [4.0_f32, 10.0, 25.0, 60.0, 100.0] {
            let mut e = lfo_engine(l, &[(3, hz)]);
            expect_period(&mut lines, &format!("LFO {} at {hz} Hz", l + 1), &mut e, 1.0 / hz, 0.03);
        }
    }
    let mut e = lfo_engine(0, &[(3, 6.0)]);
    e.set_param(1790, 4.0);
    expect_period(&mut lines, "6 Hz with x10", &mut e, 1.0 / 60.0, 0.03);
    let mut e = lfo_engine(0, &[(3, 10.0)]);
    e.set_param(3710, 2.0);
    expect_period(&mut lines, "10 Hz with rate scale 2", &mut e, 0.05, 0.03);
    assert!(lines.is_empty(), "{}", lines.join("\n"));
}

#[test]
fn d5_every_sync_value_runs_at_its_note_length() {
    let mut lines = Vec::new();
    for div in 0..SYNC_BEATS.len() {
        for (td, mul) in [(0u8, 1.0_f32), (1, 2.0 / 3.0), (2, 1.5)] {
            for bpm in [90.0_f32, 140.0] {
                let want = 60.0 / bpm * SYNC_BEATS[div] * mul;
                let p = LfoParams {
                    shape: 9,
                    sync_div: div as u8,
                    trip_dot: td,
                    bpm_sync: true,
                    ..Default::default()
                };
                let dt = want / 400.0;
                let out = ticks(&p, bpm, dt, 2200);
                let wraps: Vec<usize> = (1..out.len()).filter(|&i| out[i] < out[i - 1] - 0.5).collect();
                let got = if wraps.len() >= 2 {
                    (wraps[wraps.len() - 1] - wraps[0]) as f32 * dt / (wraps.len() - 1) as f32
                } else {
                    f32::NAN
                };
                if !((got / want - 1.0).abs() < 0.01) {
                    lines.push(format!(
                        "SYNC|division {div} ({} beats), triplet/dotted {td}, {bpm} BPM|expected {want} s|measured {got} s over {} cycles",
                        SYNC_BEATS[div],
                        wraps.len()
                    ));
                }
            }
        }
    }
    // (division, triplet/dotted): the ones short enough to hear within the render, at 240 BPM
    for (div, td) in [(5u32, 0u32), (6, 0), (7, 0), (8, 0), (9, 0), (11, 0), (7, 1), (7, 2)] {
        let mut e = lfo_engine(0, &[(4, 1.0), (5, div as f32)]);
        e.set_param(1, 240.0);
        e.set_param(1703, td as f32);
        let mul = [1.0, 2.0 / 3.0, 1.5][td as usize];
        let want = 0.25 * SYNC_BEATS[div as usize] * mul;
        expect_period(
            &mut lines,
            &format!("division {div}, triplet/dotted {td} at 240 BPM"),
            &mut e,
            want,
            0.04,
        );
    }
    assert!(lines.is_empty(), "{} lines\n{}", lines.len(), lines.join("\n"));
}

#[test]
fn d6_delay_rise_smooth_and_phase_shape_the_start() {
    let mut lines = Vec::new();

    let mut e = lfo_engine(0, &[(3, 50.0), (8, 100.0)]);
    e.note_on(NOTE_HI, 1.0);
    let env = level_trace(&mut e, 300);
    let (early, late) = (swing(&env[25..90]), swing(&env[150..290]));
    if !(early < 0.1 && late > 0.4) {
        lines.push(format!(
            "DELAY|100 ms|level swing {early} inside the delay (expected none), {late} after it"
        ));
    }

    let mut e = lfo_engine(0, &[(3, 50.0), (9, 200.0)]);
    e.note_on(NOTE_HI, 1.0);
    let env = level_trace(&mut e, 300);
    let (early, late) = (swing(&env[10..40]), swing(&env[250..290]));
    if !(late > 0.4 && early < 0.7 * late) {
        lines.push(format!(
            "RISE|200 ms|level swing {early} at 10..40 ms, {late} after the rise"
        ));
    }

    let steepest = |smooth: f32| {
        let mut e = lfo_engine(0, &[(3, 20.0), (6, smooth)]);
        e.note_on(NOTE_HI, 1.0);
        let env = level_trace(&mut e, 300);
        (51..290).map(|i| (env[i] - env[i - 1]).abs()).fold(0.0_f32, f32::max)
    };
    let (sharp, soft) = (steepest(0.0), steepest(0.8));
    if !(soft < 0.6 * sharp) {
        lines.push(format!(
            "SMOOTH|0.8|largest level step per ms {soft}, without smoothing {sharp}"
        ));
    }

    let start = |phase: f32| {
        let mut e = lfo_engine(0, &[(1, 9.0), (3, 2.0), (7, phase)]);
        e.note_on(NOTE_HI, 1.0);
        let env = level_trace(&mut e, 20);
        env[5..15].iter().sum::<f32>() / 10.0
    };
    let (zero, late) = (start(0.0), start(0.75));
    if !(late > 1.8 * zero) {
        lines.push(format!(
            "PHASE|0.75|a saw started at 0.75 gives level {late}, started at 0 gives {zero}"
        ));
    }
    assert!(lines.is_empty(), "{}", lines.join("\n"));
}

fn correlation(a: &[f32], b: &[f32]) -> f32 {
    let n = a.len().min(b.len()) as f32;
    let (ma, mb) = (a.iter().sum::<f32>() / n, b.iter().sum::<f32>() / n);
    let cov: f32 = a.iter().zip(b).map(|(x, y)| (x - ma) * (y - mb)).sum();
    let va: f32 = a.iter().map(|x| (x - ma) * (x - ma)).sum();
    let vb: f32 = b.iter().map(|y| (y - mb) * (y - mb)).sum();
    cov / (va * vb).sqrt().max(1e-12)
}

#[test]
fn d7_an_lfo_is_per_voice_unless_it_is_set_to_mono() {
    // Two notes half an LFO cycle apart: per voice their levels alternate, in mono they move together.
    let together = |mono: f32| {
        let mut e = lfo_engine(0, &[]);
        e.set_param(1701, mono);
        e.note_on(81, 1.0);
        take(&mut e, 2400);
        e.note_on(88, 1.0);
        take(&mut e, 480);
        let out = left(&take(&mut e, 19_200));
        let (a, b): (Vec<f32>, Vec<f32>) = out
            .chunks(480)
            .map(|c| (tone_amp(c, 880.0), tone_amp(c, 1318.51)))
            .unzip();
        correlation(&a, &b)
    };
    let (poly, mono) = (together(0.0), together(1.0));
    assert!(
        poly < -0.5 && mono > 0.5,
        "VOICES|correlation of the two notes' levels: per voice {poly} (expected near -1), mono {mono} (expected near 1)"
    );
}

#[test]
fn d8_a_row_is_unipolar_from_the_knob_or_bipolar_around_it() {
    let range = |amount: f32, bipolar: bool| {
        let mut e = lfo_engine(0, &[(1, 1.0)]);
        e.set_param(118, 0.5);
        row(&mut e, 0, lfo_src(0), 118, amount, bipolar);
        e.note_on(NOTE_HI, 1.0);
        let env = level_trace(&mut e, 300);
        low_high(&env[50..])
    };
    let (_, knob) = range(0.0, false);
    let (uni_lo, uni_hi) = range(0.4, false);
    let (bi_lo, bi_hi) = range(0.4, true);
    assert!(
        uni_lo > 0.9 * knob && uni_hi > 1.6 * knob,
        "POLARITY|unipolar|level {uni_lo}..{uni_hi} around a knob level of {knob}, expected about 1x..2x"
    );
    assert!(
        bi_lo < 0.7 * knob && bi_hi > 1.3 * knob && bi_hi < 1.7 * knob,
        "POLARITY|bipolar|level {bi_lo}..{bi_hi} around a knob level of {knob}, expected about 0.5x..1.5x"
    );
}

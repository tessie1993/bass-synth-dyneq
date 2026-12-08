//! Oscillator, sub and noise features, measured on the output.

use crate::osc::NUM_WARP_MODES;
use crate::proof_rig::*;
use crate::BassSynthEngine;
use std::f32::consts::TAU;

const NOTE: u8 = 45;
const HZ: f32 = 110.0;

/// Only oscillator `o` sounds, one voice wide, centred, with no EQ, filter or effect after it.
fn osc_rig(o: u32) -> BassSynthEngine {
    let mut e = fresh();
    set_all(&mut e, &[(400, 0.0), (0, 0.25), (100, 0.0), (120, 0.0), (140, 0.0)]);
    let b = 100 + 20 * o;
    set_all(
        &mut e,
        &[
            (b, 1.0),
            (b + 7, 1.0),
            (b + 12, 0.0),
            (b + 17, 0.0),
            (b + 18, 0.8),
            (b + 19, 0.0),
        ],
    );
    e
}

fn held(e: &mut BassSynthEngine, note: u8, samples: usize) -> Vec<f32> {
    e.note_on(note, 1.0);
    take(e, samples)
}

fn clean(out: &[f32]) -> bool {
    all_finite(out) && peak(out) <= 1.0001
}

fn differ(lines: &mut Vec<String>, tag: &str, name: &str, a: &[f32], b: &[f32]) {
    let d = max_diff(a, b);
    if !(d > 1e-3 && clean(a) && clean(b)) {
        lines.push(format!(
            "{tag}|{name}|output change {d}|peaks {} and {}",
            peak(a),
            peak(b)
        ));
    }
}

/// The left channel after its first 50 ms plays `want_hz`, with a real fundamental.
fn pitch(lines: &mut Vec<String>, name: &str, out: &[f32], want_hz: f32) {
    let x = left(out);
    let x = &x[2400..];
    let got = f0_near(x, want_hz);
    let off = cents(got, want_hz);
    let fund = tone_amp(x, want_hz) / rms(x).max(1e-9);
    if !(off.abs() < 5.0 && fund > 0.3) {
        lines.push(format!(
            "PITCH|{name}|expected {want_hz} Hz|measured {got} Hz ({off} cents)|fundamental over rms {fund}"
        ));
    }
}

fn sides(out: &[f32]) -> (f32, f32) {
    (rms(&left(out)), rms(&right(out)))
}

fn report(lines: Vec<String>) {
    assert!(lines.is_empty(), "{} lines\n{}", lines.len(), lines.join("\n"));
}

#[test]
fn e1_every_oscillator_mode_sounds_on_every_oscillator() {
    let mut lines = Vec::new();
    for o in 0..3u32 {
        let table = held(&mut osc_rig(o), NOTE, 4800);
        for mode in 0..=4u32 {
            let mut e = osc_rig(o);
            e.set_param(101 + 20 * o, mode as f32);
            let out = held(&mut e, NOTE, 4800);
            let d = max_diff(&table, &out);
            if !(clean(&out) && peak(&out) > 0.01 && (mode == 0 || d > 1e-3)) {
                lines.push(format!(
                    "MODE|OSC {} mode {mode}|peak {}|differs from wavetable mode by {d}",
                    o + 1,
                    peak(&out)
                ));
            }
        }
    }
    report(lines);
}

/// The FM, PD, AM and RM warps read another oscillator: it runs here, routed nowhere.
fn warp_rig(o: u32) -> BassSynthEngine {
    let mut e = osc_rig(o);
    let partner = if o == 1 { 0 } else { 1 };
    set_all(&mut e, &[(100 + 20 * partner, 1.0), (119 + 20 * partner, 5.0)]);
    e
}

#[test]
fn e2_every_warp_mode_in_both_slots_changes_the_sound_and_stays_clean() {
    let mut lines = Vec::new();
    for o in 0..3u32 {
        for (slot, mode_id, amount_id) in [(1, 113 + 20 * o, 114 + 20 * o), (2, 115 + 20 * o, 116 + 20 * o)] {
            for mode in 1..NUM_WARP_MODES as u32 {
                let run = |amount: f32| {
                    let mut e = warp_rig(o);
                    e.set_param(mode_id, mode as f32);
                    e.set_param(amount_id, amount);
                    held(&mut e, NOTE, 4800)
                };
                let (dry, wet) = (run(0.0), run(0.7));
                let d = max_diff(&dry, &wet);
                if !(clean(&dry) && clean(&wet) && peak(&wet) > 1e-3 && d > 1e-3) {
                    lines.push(format!(
                        "WARP|OSC {} warp {slot} mode {mode}|peak at 70% {}|change against 0% {d}",
                        o + 1,
                        peak(&wet)
                    ));
                }
            }
        }
    }
    report(lines);
}

#[test]
fn e3_wavetable_position_changes_the_spectrum_in_every_bank() {
    // User bank (8): frame n is harmonic n + 1.
    let user: Vec<f32> = (0..16 * 1024)
        .map(|i| (TAU * (i % 1024) as f32 / 1024.0 * (i / 1024 + 1) as f32).sin())
        .collect();
    let mut lines = Vec::new();
    for bank in 0..=8u32 {
        let spectrum = |pos: f32| {
            let mut e = osc_rig(0);
            e.load_user_wavetable(&user);
            e.set_param(102, bank as f32);
            e.set_param(106, pos);
            let out = left(&held(&mut e, NOTE, 9600));
            (harmonics(&out[2400..], HZ, 16), peak(&out), clean(&out))
        };
        let (first, p0, ok0) = spectrum(0.0);
        let (last, p1, ok1) = spectrum(1.0);
        let d = spec_dist(&first, &last);
        if !(ok0 && ok1 && p0 > 0.01 && p1 > 0.01 && d > 0.05) {
            lines.push(format!(
                "WTPOS|bank {bank}|harmonic balance moves by {d} between position 0 and 1|peaks {p0} and {p1}"
            ));
        }
    }
    report(lines);
}

fn unison(pairs: &[(u32, f32)]) -> Vec<f32> {
    let mut e = osc_rig(0);
    set_all(&mut e, &[(107, 4.0), (108, 0.5), (109, 0.6), (110, 0.0)]);
    set_all(&mut e, pairs);
    held(&mut e, NOTE, 9600)
}

#[test]
fn e4_unison_count_detune_blend_spread_mode_range_and_stack() {
    let mut lines = Vec::new();
    let mut prev = unison(&[(107, 1.0)]);
    for n in [2u32, 3, 4, 8, 16] {
        let cur = unison(&[(107, n as f32)]);
        differ(
            &mut lines,
            "UNISON",
            &format!("{n} voices against the count before"),
            &prev,
            &cur,
        );
        if peak(&cur) < 0.01 {
            lines.push(format!("UNISON|{n} voices|silent, peak {}", peak(&cur)));
        }
        prev = cur;
    }
    differ(
        &mut lines,
        "UNISON",
        "detune 0.1 / 0.6",
        &unison(&[(108, 0.1)]),
        &unison(&[(108, 0.6)]),
    );
    for n in [3.0_f32, 4.0, 7.0] {
        differ(
            &mut lines,
            "UNISON",
            &format!("blend 0 / 1 with {n} voices"),
            &unison(&[(107, n), (109, 0.0)]),
            &unison(&[(107, n), (109, 1.0)]),
        );
    }
    let narrow = unison(&[(110, 0.0)]);
    let wide = unison(&[(110, 1.0)]);
    let (dn, dw) = (
        max_diff(&left(&narrow), &right(&narrow)),
        max_diff(&left(&wide), &right(&wide)),
    );
    if !(dn < 1e-4 && dw > 1e-3) {
        lines.push(format!(
            "UNISON|spread|left and right differ by {dn} at spread 0 (expected 0) and {dw} at spread 1"
        ));
    }
    let linear = unison(&[(107, 5.0), (2501, 0.0)]);
    for mode in 1..=4u32 {
        differ(
            &mut lines,
            "UNISON",
            &format!("unison mode {mode} against mode 0"),
            &linear,
            &unison(&[(107, 5.0), (2501, mode as f32)]),
        );
    }
    differ(
        &mut lines,
        "UNISON",
        "unison range 2 / 24 st",
        &unison(&[(2502, 2.0)]),
        &unison(&[(2502, 24.0)]),
    );
    let flat = unison(&[(1810, 0.0)]);
    for stack in 1..=8u32 {
        differ(
            &mut lines,
            "UNISON",
            &format!("stack {stack} against stack 0"),
            &flat,
            &unison(&[(1810, stack as f32)]),
        );
    }
    report(lines);
}

#[test]
fn e5_phase_sets_the_start_and_phase_random_varies_it() {
    // The first 10 ms of a note, and of the same note again once the voice is idle.
    let starts = |phase: f32, rand: f32| {
        let mut e = osc_rig(0);
        set_all(&mut e, &[(111, phase), (112, rand), (204, 5.0)]);
        let a = held(&mut e, 57, 480);
        e.note_off(57);
        take(&mut e, 24_000);
        let b = held(&mut e, 57, 480);
        (a, b)
    };
    let (zero, again) = starts(0.0, 0.0);
    let (half, _) = starts(0.5, 0.0);
    let (r1, r2) = starts(0.0, 1.0);
    let mut lines = Vec::new();
    let (same, moved, random) = (max_diff(&zero, &again), max_diff(&zero, &half), max_diff(&r1, &r2));
    if !(same < 1e-3) {
        lines.push(format!(
            "PHASE|no random|the same note starts differently the second time ({same})"
        ));
    }
    if !(moved > 1e-2) {
        lines.push(format!("PHASE|phase 0 / 0.5|the start changes by {moved}"));
    }
    if !(random > 1e-2) {
        lines.push(format!("PHASE|random 1|two notes start the same ({random})"));
    }
    report(lines);
}

#[test]
fn e6_octave_semitone_fine_and_coarse_give_the_right_fundamental() {
    let mut lines = Vec::new();
    for o in 0..3u32 {
        let b = 100 + 20 * o;
        let name = ["A", "B", "C"][o as usize];
        // (octave, semitone, fine cents, coarse semitones)
        let cases: [(f32, f32, f32, f32); 20] = [
            (0.0, 0.0, 0.0, 0.0),
            (-2.0, 0.0, 0.0, 0.0),
            (-1.0, 0.0, 0.0, 0.0),
            (1.0, 0.0, 0.0, 0.0),
            (2.0, 0.0, 0.0, 0.0),
            (3.0, 0.0, 0.0, 0.0),
            (0.0, -12.0, 0.0, 0.0),
            (0.0, -5.0, 0.0, 0.0),
            (0.0, 7.0, 0.0, 0.0),
            (0.0, 12.0, 0.0, 0.0),
            (0.0, 0.0, -100.0, 0.0),
            (0.0, 0.0, -50.0, 0.0),
            (0.0, 0.0, 50.0, 0.0),
            (0.0, 0.0, 100.0, 0.0),
            (0.0, 0.0, 0.0, -24.0),
            (0.0, 0.0, 0.0, -7.0),
            (0.0, 0.0, 0.0, 0.5),
            (0.0, 0.0, 0.0, 5.0),
            (0.0, 0.0, 0.0, 19.0),
            (1.0, 3.0, 25.0, -2.0),
        ];
        for (oct, semi, fine, coarse) in cases {
            let mut e = osc_rig(o);
            set_all(
                &mut e,
                &[(b + 3, oct), (b + 4, semi), (b + 5, fine), (3700 + o, coarse)],
            );
            let out = held(&mut e, NOTE, 14_400);
            let st = 12.0 * oct + semi + fine / 100.0 + coarse;
            pitch(
                &mut lines,
                &format!("OSC {name} octave {oct} semitone {semi} fine {fine} ct coarse {coarse} st"),
                &out,
                HZ * 2.0_f32.powf(st / 12.0),
            );
        }
        // The ends of the octave switch, from notes that keep the result in range.
        for (note, hz, oct) in [(81u8, 880.0_f32, -4.0_f32), (33, 55.0, 4.0)] {
            let mut e = osc_rig(o);
            e.set_param(b + 3, oct);
            let out = held(&mut e, note, 14_400);
            pitch(
                &mut lines,
                &format!("OSC {name} octave {oct}"),
                &out,
                hz * 2.0_f32.powf(oct),
            );
        }
    }
    report(lines);
}

fn sub_rig(pairs: &[(u32, f32)]) -> BassSynthEngine {
    let mut e = fresh();
    set_all(
        &mut e,
        &[
            (400, 0.0),
            (0, 0.25),
            (100, 0.0),
            (160, 1.0),
            (162, 0.0),
            (163, 0.8),
            (164, 0.0),
        ],
    );
    set_all(&mut e, pairs);
    e
}

#[test]
fn e7_sub_shapes_octaves_level_pan_and_routes() {
    let mut lines = Vec::new();
    let sine = held(&mut sub_rig(&[(161, 0.0)]), 57, 14_400);
    for shape in 0..=5u32 {
        let out = held(&mut sub_rig(&[(161, shape as f32)]), 57, 14_400);
        pitch(&mut lines, &format!("Sub shape {shape}"), &out, 220.0);
        if shape > 0 {
            differ(
                &mut lines,
                "SUB",
                &format!("shape {shape} against shape 0"),
                &sine,
                &out,
            );
        }
        if !(clean(&out) && peak(&out) > 0.01) {
            lines.push(format!("SUB|shape {shape}|peak {}", peak(&out)));
        }
    }
    for oct in -3..=2i32 {
        let out = held(&mut sub_rig(&[(161, 2.0), (162, oct as f32)]), 57, 14_400);
        pitch(
            &mut lines,
            &format!("Sub octave {oct}"),
            &out,
            220.0 * 2.0_f32.powi(oct),
        );
    }
    let loud = |level: f32| rms(&held(&mut sub_rig(&[(163, level)]), 57, 9600)[4800..]);
    let (off, half, full) = (loud(0.0), loud(0.4), loud(0.8));
    if !(off < 1e-4 && full > 1.8 * half && full < 2.2 * half) {
        lines.push(format!(
            "SUB|level|rms {off} at 0 (expected silence), {half} at 0.4, {full} at 0.8 (expected twice)"
        ));
    }
    // MONO BELOW (on at 120 Hz by default) folds the low sub's sides together: off here, so the pan law shows
    let (ll, lr) = sides(&held(&mut sub_rig(&[(287, 20.0), (164, -1.0)]), 57, 9600));
    let (rl, rr) = sides(&held(&mut sub_rig(&[(287, 20.0), (164, 1.0)]), 57, 9600));
    if !(ll > 4.0 * lr && rr > 4.0 * rl) {
        lines.push(format!(
            "SUB|pan|pan -1 gives left {ll} right {lr}, pan +1 gives left {rl} right {rr}"
        ));
    }
    // The sub goes through FILTER 1 (the Init patch routes it to MAIN), which is nearly closed
    let filtered: [(u32, f32); 4] = [(161, 2.0), (180, 1.0), (182, 100.0), (2404, 0.0)];
    for route in 0..=5u32 {
        let mut setup = filtered.to_vec();
        setup.push((2404, route as f32));
        let p = peak(&held(&mut sub_rig(&setup), 57, 9600));
        if (route == 5) != (p < 1e-4) {
            lines.push(format!("SUB|route {route}|peak {p} (only route 5, none, is silent)"));
        }
    }
    let mut direct = filtered.to_vec();
    direct.push((165, 1.0));
    differ(
        &mut lines,
        "SUB",
        "direct out past a closed filter",
        &held(&mut sub_rig(&filtered), 57, 9600),
        &held(&mut sub_rig(&direct), 57, 9600),
    );
    report(lines);
}

fn noise_rig(pairs: &[(u32, f32)]) -> BassSynthEngine {
    let mut e = fresh();
    set_all(
        &mut e,
        &[(400, 0.0), (0, 0.25), (100, 0.0), (170, 1.0), (172, 0.8), (177, 0.0)],
    );
    set_all(&mut e, pairs);
    e
}

#[test]
fn e8_noise_types_level_pitch_color_one_shot_pan_and_routes() {
    let mut lines = Vec::new();
    let mut prev: Option<Vec<f32>> = None;
    for kind in 0..=3u32 {
        let out = held(&mut noise_rig(&[(171, kind as f32)]), 57, 4800);
        if !(clean(&out) && peak(&out) > 1e-3) {
            lines.push(format!("NOISE|type {kind}|peak {}", peak(&out)));
        }
        if let Some(p) = &prev {
            differ(
                &mut lines,
                "NOISE",
                &format!("type {kind} against type {}", kind - 1),
                p,
                &out,
            );
        }
        prev = Some(out);
    }
    let silent = peak(&held(&mut noise_rig(&[(172, 0.0)]), 57, 4800));
    if !(silent < 1e-4) {
        lines.push(format!("NOISE|level 0|peak {silent}"));
    }
    // Pitch and color may each act on some types only: every type is tried.
    for (name, id) in [("pitch", 173u32), ("color", 176)] {
        let change = |kind: u32| {
            let run = |v: f32| held(&mut noise_rig(&[(171, kind as f32), (id, v)]), 57, 4800);
            max_diff(&run(0.0), &run(1.0))
        };
        let by_type: Vec<f32> = (0..=3).map(change).collect();
        if !by_type.iter().any(|&d| d > 1e-3) {
            lines.push(format!("NOISE|{name} 0 / 1|output change per type {by_type:?}"));
        }
    }
    // White noise: the default SUB CLICK type decays on its own whatever ONE-SHOT says
    let tail = |one_shot: f32| rms(&held(&mut noise_rig(&[(171, 0.0), (174, one_shot)]), 57, 19_200)[28_800..]);
    let (sustained, shot) = (tail(0.0), tail(1.0));
    if !(sustained > 1e-3 && shot < 0.1 * sustained) {
        lines.push(format!(
            "NOISE|one-shot|rms 300 to 400 ms into the note: {shot} one-shot, {sustained} sustained"
        ));
    }
    let (ll, lr) = sides(&held(&mut noise_rig(&[(177, -1.0)]), 57, 9600));
    let (rl, rr) = sides(&held(&mut noise_rig(&[(177, 1.0)]), 57, 9600));
    if !(ll > 4.0 * lr && rr > 4.0 * rl) {
        lines.push(format!(
            "NOISE|pan|pan -1 gives left {ll} right {lr}, pan +1 gives left {rl} right {rr}"
        ));
    }
    for route in 0..=5u32 {
        let p = peak(&held(&mut noise_rig(&[(175, route as f32)]), 57, 9600));
        if (route == 5) != (p < 1e-4) {
            lines.push(format!("NOISE|route {route}|peak {p} (only route 5, none, is silent)"));
        }
    }
    report(lines);
}

#[test]
fn e8_sample_noise_and_tuning_file_reach_the_output() {
    let shape = [(171, 4.0), (173, 0.5), (174, 0.0)];
    let silent = peak(&held(&mut noise_rig(&shape), 57, 4800));
    assert!(silent < 1e-4, "sample noise without a sample: peak {silent}");
    let tone: Vec<f32> = (0..4800).map(|i| (TAU * i as f32 / 240.0).sin() * 0.5).collect();
    let mut e = noise_rig(&shape);
    e.load_noise_sample(&tone, &[], 48_000.0);
    let out = held(&mut e, 57, 4800);
    assert!(clean(&out) && peak(&out) > 1e-3, "sample noise peak {}", peak(&out));

    let mut e = fresh();
    let mut offsets = [0.0f32; 128];
    offsets[57] = 12.0;
    e.set_tuning(&offsets);
    e.note_on(57, 1.0);
    let _ = take(&mut e, 256);
    assert!(
        (e.last_pitch_hz - 440.0).abs() < 1.0,
        "tuned note 57 plays {} Hz",
        e.last_pitch_hz
    );
    e.set_tuning(&[]);
    let _ = take(&mut e, 256);
    assert!(
        (e.last_pitch_hz - 220.0).abs() < 1.0,
        "untuned note 57 plays {} Hz",
        e.last_pitch_hz
    );
}

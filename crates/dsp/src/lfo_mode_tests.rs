//! LFO types, triggers, second outputs, rates and transport, checked on the engine.

use super::*;
use crate::lfo_edit::{LfoEditOp, EDIT_UNCHANGED};
use crate::modulation::{
    lfo_param_id, path_point, ref_rate_hz, ref_sync_div, LfoMode, LfoParams, LfoState, LfoTrig, ModSource, SourceKind,
    SYNC_BEATS,
};

const SR: f32 = 48_000.0;
const MS: usize = 48;

fn eng() -> BassSynthEngine {
    let mut e = BassSynthEngine::new(SR);
    e.init_patch();
    e.params.mono_mode = false;
    e.set_param(1, 120.0);
    e
}

/// LFO `l` as type `mode`, trigger `trig`, at `hz` (unsynced), legacy shape `shape`, full depth, no extras.
fn lfo(e: &mut BassSynthEngine, l: usize, mode: f32, trig: f32, hz: f32, shape: f32) {
    for (k, v) in [
        (0, mode),
        (1, shape),
        (2, trig),
        (3, hz),
        (4, 0.0),
        (6, 0.0),
        (7, 0.0),
        (8, 0.0),
        (9, 0.0),
    ] {
        e.set_param(lfo_param_id(l, k), v);
    }
    e.set_param(1780 + l as u32, 0.0);
    e.set_param(1360 + 4 * l as u32, 1.0);
}

fn route(e: &mut BassSynthEngine, slot: u32, src: u8, dest: u32) {
    let b = 800 + slot * 8;
    for (k, v) in [(0, src as f32), (1, dest as f32), (2, 0.5), (3, 0.0)] {
        e.set_param(b + k, v);
    }
}

fn run(e: &mut BassSynthEngine, ms: usize) {
    let (mut l, mut r) = ([0.0_f32; MS], [0.0_f32; MS]);
    for _ in 0..ms {
        e.process_block(&mut l, &mut r);
    }
}

fn voice_lfos(e: &BassSynthEngine, l: usize) -> Vec<LfoState> {
    let mut v: Vec<_> = e.voices.iter().filter(|v| v.active).collect();
    v.sort_by_key(|v| v.age);
    v.iter().map(|v| v.lfos[l]).collect()
}

#[test]
fn lfo_y_sources_follow_the_existing_ids() {
    for i in 0..10u8 {
        let s = ModSource::from_u8(62 + i);
        assert_eq!((s as u8, s.kind()), (62 + i, SourceKind::LfoY(i as usize)));
        assert_eq!(s.kind().lfo(), Some(i as usize));
    }
    assert_eq!(
        ModSource::from_u8(61),
        ModSource::Filter2,
        "51..=61 stay the matrix sources before LFO Y"
    );
    assert_eq!(ModSource::from_u8(72), ModSource::None);
    let mut e = eng();
    e.set_param(800, 71.0);
    assert_eq!(e.get_param(800), 71.0);
}

#[test]
fn y_output_is_the_other_axis() {
    for mode in [4.0, 1.0, 2.0, 0.0, 3.0] {
        let mut e = eng();
        lfo(&mut e, 0, mode, 1.0, 1.5, 1.0);
        route(&mut e, 0, 62, 182);
        e.note_on(45, 1.0);
        let mut differs = false;
        for _ in 0..400 {
            run(&mut e, 1);
            let s = voice_lfos(&e, 0)[0];
            match mode as u8 {
                4 => {
                    let (px, py) = path_point(s.phase as f32);
                    assert!(
                        (s.value - px).abs() < 1e-4 && (s.y_out - py).abs() < 1e-4,
                        "Path: main is x, LFO Y is y"
                    );
                }
                1 | 2 => assert!(
                    (s.y_out - s.y_vis.clamp(0.0, 1.0)).abs() < 1e-5,
                    "chaos Y is the second axis"
                ),
                _ => assert_eq!(s.y_out, s.value, "Normal and S&H have one output"),
            }
            differs |= (s.y_out - s.value).abs() > 0.05;
        }
        assert_eq!(differs, mode == 4.0 || mode == 1.0 || mode == 2.0, "mode {mode}");
    }
}

#[test]
fn lfo_y_moves_a_destination_end_to_end() {
    let level = |src: u8, at_ms: usize| {
        let mut e = eng();
        for (id, v) in [(400, 0.0), (0, 0.25), (118, 0.1), (107, 1.0)] {
            e.set_param(id, v);
        }
        lfo(&mut e, 0, 4.0, 1.0, 1.0, 0.0);
        let b = 800;
        for (k, v) in [(0, src as f32), (1, 118.0), (2, 0.8 / 1.25), (3, 0.0)] {
            e.set_param(b + k, v);
        }
        e.note_on(69, 1.0);
        run(&mut e, at_ms);
        let (mut l, mut r) = ([0.0_f32; 480], [0.0_f32; 480]);
        e.process_block(&mut l, &mut r);
        l.iter().fold(0.0_f32, |a, &x| a.max(x.abs()))
    };
    // Path at 1 Hz: x (the main output) peaks a quarter cycle in and dips at three quarters; y (LFO Y) dips
    // at a quarter and peaks at a half
    let (x_q1, x_q3) = (level(4, 245), level(4, 745));
    let (y_q1, y_q2) = (level(62, 245), level(62, 495));
    assert!(x_q1 > 2.5 * x_q3, "LFO 1: {x_q1} vs {x_q3}");
    assert!(y_q2 > 2.5 * y_q1, "LFO 1 Y: {y_q1} vs {y_q2}");
}

#[test]
fn hz_times_ten_reaches_1000_hz_and_the_reference_taper_matches() {
    let p = LfoParams {
        rate_hz: 100.0,
        rate_opts: 4,
        bpm_sync: false,
        ..Default::default()
    };
    assert_eq!(LfoState::effective_rate_hz(&p, 120.0), 1000.0);
    assert_eq!(
        LfoState::effective_rate_hz(&LfoParams { rate_hz: 150.0, ..p }, 120.0),
        1000.0
    );
    assert_eq!(
        LfoState::effective_rate_hz(&LfoParams { rate_opts: 3, ..p }, 120.0),
        100.0
    );
    let mut e = eng();
    e.set_param(1790, 7.0);
    assert_eq!(e.get_param(1790), 7.0);
    assert_eq!(e.params.lfo_params[0].hz_scale(), 10.0);

    assert_eq!(
        (ref_rate_hz(1.0, false), ref_rate_hz(1.0, true), ref_rate_hz(0.5, false)),
        (100.0, 1000.0, 6.25)
    );
    // Synced rates stored by the reference synth (debug presets): 4 bars, 1 bar, 1/2, 1/32
    for (stored, step, beats) in [
        (0.21085, 3.0, 16.0),
        (1.62693, 5.0, 4.0),
        (3.37359, 6.0, 2.0),
        (26.0308, 10.0, 0.125),
    ] {
        assert!((ref_rate_hz(step / 14.0, false) - stored).abs() < 1e-3, "step {step}");
        assert_eq!(SYNC_BEATS[ref_sync_div(stored) as usize], beats, "{stored}");
    }
    assert_eq!(SYNC_BEATS[ref_sync_div(0.0) as usize], 128.0);
    assert_eq!(
        SYNC_BEATS[ref_sync_div(ref_rate_hz(12.0 / 14.0, false)) as usize],
        0.03125
    );
}

#[test]
fn host_phase_follows_the_song_position_before_and_after_the_start() {
    let mut e = eng();
    lfo(&mut e, 0, 0.0, 0.0, 1.0, 0.0);
    e.set_param(1704, 1.0);
    e.set_param(lfo_param_id(0, 4), 1.0);
    e.set_param(lfo_param_id(0, 5), 4.0);
    let step = |e: &mut BassSynthEngine| {
        let (mut l, mut r) = ([0.0_f32; 1], [0.0_f32; 1]);
        e.process_block(&mut l, &mut r);
        e.lfo_free_phase[0]
    };
    for (pos, phase) in [(-1.25, 0.75), (2.5, 0.5), (-0.5, 0.5), (0.0, 0.0)] {
        e.set_song_position(pos);
        assert!((step(&mut e) - phase).abs() < 1e-3, "beat {pos}");
    }
    // anchored to the bar: 1/4 -> 1 bar at beat 2.5 jumps from half a cycle to 5/8
    e.set_song_position(2.5);
    assert!((step(&mut e) - 0.5).abs() < 1e-3);
    e.set_param(lfo_param_id(0, 5), 2.0);
    assert!((step(&mut e) - 0.625).abs() < 1e-3, "HOST jumps to the bar cycle");
    e.set_param(1704, 0.0);
    let before = step(&mut e);
    e.set_param(lfo_param_id(0, 5), 4.0);
    assert!(
        (step(&mut e) - before).abs() < 1e-3,
        "without HOST a rate change keeps the phase"
    );
    e.set_param(1704, 1.0);
    // HOST in Hz: the phase is song time x rate, so a rate change jumps it
    e.set_param(lfo_param_id(0, 4), 0.0);
    e.set_song_position(2.5);
    assert!((step(&mut e) - 0.25).abs() < 1e-3, "1.25 s at 1 Hz");
    e.set_param(lfo_param_id(0, 3), 2.0);
    assert!((step(&mut e) - 0.5).abs() < 1e-3, "1.25 s at 2 Hz");
    e.set_song_position(-0.5);
    assert!((step(&mut e) - 0.5).abs() < 1e-3, "-0.25 s at 2 Hz");
}

#[test]
fn bpm_switch_picks_the_nearest_division_at_the_tempo() {
    let mut e = eng();
    let set = |e: &mut BassSynthEngine, hz: f32, opts: f32| {
        e.set_param(lfo_param_id(0, 4), 0.0);
        e.set_param(lfo_param_id(0, 3), hz);
        e.set_param(1790, opts);
        assert_eq!(e.lfo_edit(0, LfoEditOp::SetSync, [1.0, 0.0, 0.0, 0.0, 0.0]), 1);
        assert!(e.params.lfo_params[0].bpm_sync);
        (e.params.lfo_params[0].sync_div, e.params.lfo_params[0].trip_dot)
    };
    assert_eq!(set(&mut e, 1.9, 0.0), (4, 0), "120 BPM, 1.9 Hz: a beat");
    assert_eq!(
        e.lfo_edit(0, LfoEditOp::SetSync, [1.0, 0.0, 0.0, 0.0, 0.0]),
        EDIT_UNCHANGED
    );
    assert_eq!(set(&mut e, 3.0, 0.0), (5, 0), "2/3 beat without TRIP: 1/8");
    assert_eq!(set(&mut e, 3.0, 1.0), (4, 1), "with TRIP: 1/4T");
    assert_eq!(set(&mut e, 30.0, 4.0), (14, 0), "300 Hz: the fastest, 1/128");
    e.set_param(1, 90.0);
    assert_eq!(set(&mut e, 0.375, 0.0), (2, 0), "90 BPM, 0.375 Hz: a bar");
    assert_eq!(e.lfo_edit(0, LfoEditOp::SetSync, [0.0; 5]), 1);
    assert!(
        !e.params.lfo_params[0].bpm_sync && (e.params.lfo_params[0].rate_hz - 0.375).abs() < 1e-4,
        "back to Hz at the synced rate"
    );
}

#[test]
fn free_phase_is_shared_by_every_voice() {
    let mut e = eng();
    lfo(&mut e, 0, 0.0, 0.0, 2.0, 0.0);
    route(&mut e, 0, 4, 182);
    e.note_on(45, 1.0);
    run(&mut e, 130);
    e.note_on(52, 1.0);
    for _ in 0..50 {
        run(&mut e, 3);
        let s = voice_lfos(&e, 0);
        assert_eq!(s.len(), 2);
        assert!((s[0].phase - s[1].phase).abs() < 1e-6 && (s[0].phase - e.lfo_free_phase[0]).abs() < 0.01);
    }
}

#[test]
fn chaos_retriggers_drifts_per_voice_and_moves_together_in_mono() {
    // type and trigger are independent: a RETRIG chaos LFO restarts near its attractor's start on each note
    let p = LfoParams {
        mode: LfoMode::ChaosLorenz,
        trig: LfoTrig::Retrig,
        rate_hz: 2.0,
        bpm_sync: false,
        ..Default::default()
    };
    let mut st = LfoState::with_seed(3);
    let mut rng = crate::math::Rng::new(1);
    st.note_on(&p);
    for _ in 0..3000 {
        st.tick(&p, 120.0, 1e-3, 1.0, &mut rng);
    }
    for _ in 0..3 {
        st.note_on(&p);
        st.tick(&p, 120.0, 1e-5, 1.0, &mut rng);
        assert!((0.3..0.55).contains(&st.y_vis), "restarted: {}", st.y_vis);
        for _ in 0..1234 {
            st.tick(&p, 120.0, 1e-3, 1.0, &mut rng);
        }
    }
    let free = LfoParams {
        trig: LfoTrig::Free,
        ..p
    };
    let before = st.y_vis;
    st.note_on(&free);
    st.tick(&free, 120.0, 1e-5, 1.0, &mut rng);
    assert!((st.y_vis - before).abs() < 0.01, "FREE chaos keeps its state");

    let spread = |mono: bool| {
        let mut e = eng();
        lfo(&mut e, 0, 1.0, 1.0, 2.0, 0.0);
        e.set_param(1701, if mono { 1.0 } else { 0.0 });
        route(&mut e, 0, 4, 182);
        e.note_on(45, 1.0);
        e.note_on(52, 1.0);
        let mut most = 0.0_f32;
        for _ in 0..300 {
            run(&mut e, 2);
            let s = voice_lfos(&e, 0);
            most = most.max((s[0].x_vis - s[1].x_vis).abs());
        }
        most
    };
    assert!(spread(false) > 0.05, "polyphonic chaos drifts per note");
    assert_eq!(spread(true), 0.0, "MONO chaos is one LFO");
}

#[test]
fn phase_sets_the_retrigger_start() {
    let mut e = eng();
    lfo(&mut e, 0, 0.0, 1.0, 1.0, 0.0);
    e.set_param(lfo_param_id(0, 7), 0.25);
    route(&mut e, 0, 4, 182);
    for note in [45, 52] {
        e.note_on(note, 1.0);
        run(&mut e, 1);
        let s = *voice_lfos(&e, 0).last().unwrap();
        assert!((s.phase - 0.251).abs() < 1e-3, "{}", s.phase);
        assert!((s.value - 0.502).abs() < 0.01, "triangle at a quarter: {}", s.value);
    }
}

fn sh_values(smooth: f32) -> Vec<f32> {
    let p = LfoParams {
        mode: LfoMode::SampleAndHold,
        trig: LfoTrig::Retrig,
        rate_hz: 10.0,
        smooth,
        bpm_sync: false,
        ..Default::default()
    };
    let mut st = LfoState::default();
    let mut rng = crate::math::Rng::new(7);
    st.note_on(&p);
    (0..1000).map(|_| st.tick(&p, 120.0, 1e-3, 1.0, &mut rng)).collect()
}

#[test]
fn sample_and_hold_holds_each_step_and_smooth_rounds_it() {
    let raw = sh_values(0.0);
    let changes = raw.windows(2).filter(|w| w[0] != w[1]).count();
    assert!((9..=10).contains(&changes), "10 Hz for 1 s: {changes} steps");
    for step in raw.chunks(100) {
        assert!(step[2..98].windows(2).all(|w| w[0] == w[1]), "a step holds");
    }
    let smooth = sh_values(0.4);
    let jump = |v: &[f32]| v.windows(2).fold(0.0_f32, |a, w| a.max((w[1] - w[0]).abs()));
    assert!(jump(&smooth) < 0.5 * jump(&raw), "{} vs {}", jump(&smooth), jump(&raw));
    assert!(
        smooth.windows(2).filter(|w| w[0] != w[1]).count() > 200,
        "SMOOTH glides between steps"
    );
}

#[test]
fn delayed_vibrato_on_pitch() {
    let mut e = eng();
    lfo(&mut e, 0, 0.0, 1.0, 5.0, 1.0);
    e.set_param(lfo_param_id(0, 9), 1000.0);
    route(&mut e, 0, 4, 4);
    e.note_on(57, 1.0);
    let peak = |e: &mut BassSynthEngine, ms: usize| {
        let mut p = 0.0_f32;
        for _ in 0..ms {
            run(e, 1);
            p = p.max(voice_lfos(e, 0)[0].value);
        }
        p
    };
    let early = peak(&mut e, 200);
    run(&mut e, 800);
    let late = peak(&mut e, 200);
    assert!(
        early < 0.25 && late > 0.95,
        "RISE 1/2 note at 120 BPM: {early} then {late}"
    );
}

#[test]
fn eighth_note_sample_and_hold_with_smooth_on_cutoff() {
    let mut e = eng();
    lfo(&mut e, 0, 3.0, 1.0, 1.0, 0.0);
    e.set_param(lfo_param_id(0, 4), 1.0);
    e.set_param(lfo_param_id(0, 5), 5.0);
    e.set_param(lfo_param_id(0, 6), 0.3);
    route(&mut e, 0, 4, 182);
    e.note_on(45, 1.0);
    let mut v = Vec::new();
    for _ in 0..2000 {
        run(&mut e, 1);
        v.push(voice_lfos(&e, 0)[0].value);
    }
    let (lo, hi) = v.iter().fold((1.0_f32, 0.0_f32), |(a, b), &x| (a.min(x), b.max(x)));
    let jump = v.windows(2).fold(0.0_f32, |a, w| a.max((w[1] - w[0]).abs()));
    assert!(
        hi - lo > 0.2 && jump < 0.1,
        "8 smoothed steps in 2 s: range {lo}..{hi}, jump {jump}"
    );
    // settled at the end of each 250 ms step
    for k in 1..8 {
        let end = k * 250 - 1;
        assert!((v[end] - v[end - 5]).abs() < 0.01, "step {k} settles");
    }
}

#[test]
fn rossler_free_at_a_fifth_of_a_hertz_stays_bounded() {
    let p = LfoParams {
        mode: LfoMode::ChaosRossler,
        trig: LfoTrig::Free,
        rate_hz: 0.2,
        bpm_sync: false,
        ..Default::default()
    };
    let mut st = LfoState::with_seed(5);
    let mut rng = crate::math::Rng::new(1);
    let (mut lo, mut hi) = (1.0_f32, 0.0_f32);
    for _ in 0..120_000 {
        let v = st.tick(&p, 120.0, 1e-3, 1.0, &mut rng);
        assert!(v.is_finite() && (0.0..=1.0).contains(&v) && (0.0..=1.0).contains(&st.y_out));
        (lo, hi) = (lo.min(v), hi.max(v));
    }
    assert!(hi - lo > 0.3, "it wanders: {lo}..{hi}");
}

#[test]
fn envelope_loopback_works_with_every_direction() {
    let xs = |direction: u8| {
        let mut p = LfoParams {
            trig: LfoTrig::Envelope,
            direction,
            rate_hz: 1.0,
            bpm_sync: false,
            ..Default::default()
        };
        p.set_loop_x(0.5);
        let mut st = LfoState::default();
        let mut rng = crate::math::Rng::new(1);
        st.note_on(&p);
        (0..2000)
            .map(|_| (st.tick(&p, 120.0, 1e-3, 1.0, &mut rng), st.x_vis).1)
            .collect::<Vec<f32>>()
    };
    let near = |a: f32, b: f32| (a - b).abs() < 0.01;
    let fwd = xs(0);
    assert!(near(fwd[249], 0.25) && near(fwd[1249], 0.75) && near(fwd[1749], 0.75) && fwd[1760] > fwd[1740]);
    let rev = xs(1);
    assert!(
        near(rev[249], 0.75) && near(rev[1249], 0.25) && rev[1760] < rev[1740],
        "reverse loops the start half"
    );
    let pp = xs(2);
    assert!(
        near(pp[999], 1.0) && near(pp[1249], 0.75) && pp[1260] < pp[1240],
        "bounces back from the end"
    );
    assert!(
        near(pp[1499], 0.5) && near(pp[1749], 0.75) && pp[1760] > pp[1740],
        "and forth from the loop point"
    );
}

#[test]
fn global_lfo_scale_speeds_up_every_lfo() {
    let mut e = eng();
    e.set_param(3710, 2.0);
    assert!(e.params.lfo_params.iter().all(|p| p.rate_scale == 2.0) && e.get_param(3710) == 2.0);
    e.set_param(lfo_param_id(3, 4), 0.0);
    e.set_param(lfo_param_id(3, 3), 1.0);
    assert_eq!(LfoState::effective_rate_hz(&e.params.lfo_params[3], 120.0), 2.0);
    e.set_param(lfo_param_id(3, 4), 1.0);
    e.set_param(lfo_param_id(3, 5), 4.0);
    assert_eq!(
        LfoState::effective_rate_hz(&e.params.lfo_params[3], 120.0),
        4.0,
        "a beat at 120 BPM, twice as fast"
    );
    e.set_param(lfo_param_id(3, 4), 0.0);
    e.lfo_edit(3, LfoEditOp::SetSync, [1.0, 0.0, 0.0, 0.0, 0.0]);
    assert_eq!(
        (e.params.lfo_params[3].sync_div, e.params.lfo_params[3].trip_dot),
        (3, 0),
        "1 Hz knob: 1/2 note before scaling"
    );
    let mut b = BassSynthEngine::new(SR);
    assert!(b.import_patch(&e.export_patch()));
    assert_eq!(b.params.lfo_params[9].rate_scale, 2.0);
    e.set_param(3710, 100.0);
    assert_eq!(e.get_param(3710), 8.0);
}

#[test]
fn rise_starts_from_the_left_most_point_in_every_direction() {
    for direction in 0..3 {
        let p = LfoParams {
            shape: 3,
            rise_ms: 1000.0,
            direction,
            bpm_sync: false,
            rate_hz: 1.0,
            ..Default::default()
        };
        let mut st = LfoState::default();
        let mut rng = crate::math::Rng::new(1);
        st.note_on(&p);
        let first = st.tick(&p, 120.0, 1e-3, 1.0, &mut rng);
        assert!(first < 0.01, "direction {direction}: {first}");
    }
}

fn route_amt(e: &mut BassSynthEngine, slot: u32, src: u8, dest: u32, amt: f32) {
    let b = 800 + slot * 8;
    for (k, v) in [(0, src as f32), (1, dest as f32), (2, amt), (3, 0.0)] {
        e.set_param(b + k, v);
    }
}

fn newest(e: &BassSynthEngine, l: usize) -> LfoState {
    *voice_lfos(e, l).last().unwrap()
}

#[test]
fn free_phase_knob_offsets_the_shared_clock_like_matrix_phase() {
    let val = |phase: f32, matrix: bool| {
        let mut e = eng();
        lfo(&mut e, 0, 0.0, 0.0, 1.0, 9.0);
        e.set_param(1704, 0.0);
        e.set_param(lfo_param_id(0, 7), phase);
        route(&mut e, 0, 4, 182);
        if matrix {
            route_amt(&mut e, 1, 34, lfo_param_id(0, 7), 0.25);
        }
        run(&mut e, 100);
        e.note_on(45, 1.0);
        run(&mut e, 10);
        newest(&e, 0).value
    };
    let (a, b, c) = (val(0.0, false), val(0.25, false), val(0.0, true));
    assert!(
        ((b - a).rem_euclid(1.0) - 0.25).abs() < 0.01,
        "PHASE 0.25 moves a FREE saw a quarter on: {a} {b}"
    );
    assert!((b - c).abs() < 1e-3, "knob and matrix PHASE agree: {b} {c}");
}

#[test]
fn reverse_envelope_loops_the_drawn_region() {
    let mut p = LfoParams {
        trig: LfoTrig::Envelope,
        direction: 1,
        shape: 1,
        rate_hz: 1.0,
        bpm_sync: false,
        ..Default::default()
    };
    p.set_loop_x(0.25);
    let mut st = LfoState::default();
    let mut rng = crate::math::Rng::new(1);
    st.note_on(&p);
    let xs: Vec<f32> = (0..4000)
        .map(|_| (st.tick(&p, 120.0, 1e-3, 1.0, &mut rng), st.x_vis).1)
        .collect();
    let (lo, hi) = xs[1100..]
        .iter()
        .fold((1.0_f32, 0.0_f32), |(a, b), &x| (a.min(x), b.max(x)));
    assert!(
        lo < 0.01 && hi > 0.24 && hi <= 0.2501,
        "reverse plays 1 -> 0, then loops lb (0.25) -> 0: {lo}..{hi}"
    );
}

#[test]
fn slow_cycles_keep_their_length() {
    let dt = 1.0 / SR;
    for (div, bpm) in [(13u8, 120.0_f32), (13, 40.0)] {
        let p = LfoParams {
            trig: LfoTrig::Envelope,
            sync_div: div,
            ..Default::default()
        };
        let nominal = (SYNC_BEATS[div as usize] * 60.0 / bpm) as f64;
        let mut st = LfoState::default();
        let mut rng = crate::math::Rng::new(1);
        st.note_on(&p);
        let mut n = 0u64;
        while st.x_vis < 1.0 && n < (nominal * 2.0 * SR as f64) as u64 {
            st.tick(&p, bpm, dt, 1.0, &mut rng);
            n += 1;
        }
        let err = (n as f64 / SR as f64 / nominal - 1.0).abs();
        assert!(err < 1e-3, "32 bars at {bpm} BPM: {err}");
    }
    // FREE (HOST off) at 0.05 Hz for 200 s on the engine clock: 10 cycles
    let mut e = eng();
    lfo(&mut e, 0, 0.0, 0.0, 0.05, 9.0);
    e.set_param(1704, 0.0);
    let (mut wraps, mut prev) = (0u32, e.lfo_free_phase[0]);
    let (mut l, mut r) = ([0.0_f32; 480], [0.0_f32; 480]);
    for _ in 0..200 * 100 {
        e.process_block(&mut l, &mut r);
        let ph = e.lfo_free_phase[0];
        wraps += (ph < prev) as u32;
        prev = ph;
    }
    let cycles = wraps as f64 + prev;
    assert!((cycles / 10.0 - 1.0).abs() < 1e-3, "0.05 Hz for 200 s: {cycles} cycles");
}

#[test]
fn mono_free_lfo_keeps_delay_and_rise_through_new_notes() {
    let mut e = eng();
    lfo(&mut e, 0, 0.0, 0.0, 1.0, 9.0);
    e.set_param(1701, 1.0);
    e.set_param(lfo_param_id(0, 9), 1000.0);
    route(&mut e, 0, 4, 182);
    e.note_on(45, 1.0);
    run(&mut e, 2900);
    let before = e.mono_lfos[0].value;
    e.note_on(52, 1.0);
    run(&mut e, 1);
    let after = e.mono_lfos[0].value;
    assert!(
        (before - after).abs() < 0.05,
        "no fade restart on a new poly note: {before} -> {after}"
    );
}

#[test]
fn mono_retrig_lfo_restarts_with_each_new_voice() {
    // "Retriggers the LFO, causing the LFO to start with a new note."
    let mut e = eng();
    lfo(&mut e, 0, 0.0, 1.0, 1.0, 9.0);
    e.set_param(1701, 1.0);
    route(&mut e, 0, 4, 182);
    e.note_on(45, 1.0);
    run(&mut e, 500);
    assert!(e.mono_lfos[0].phase > 0.4);
    e.note_on(52, 1.0);
    run(&mut e, 1);
    assert!(e.mono_lfos[0].phase < 0.01, "{}", e.mono_lfos[0].phase);
}

#[test]
fn mono_chaos_lfos_have_their_own_seeds() {
    let mut e = eng();
    for l in 0..2 {
        lfo(&mut e, l, 1.0, 1.0, 2.0, 0.0);
        e.set_param(1701 + 8 * l as u32, 1.0);
    }
    route(&mut e, 0, 4, 182);
    route(&mut e, 1, 5, 192);
    e.note_on(45, 1.0);
    let mut most = 0.0_f32;
    for _ in 0..200 {
        run(&mut e, 10);
        most = most.max((e.mono_lfos[0].value - e.mono_lfos[1].value).abs());
    }
    assert!(most > 0.05, "MONO Lorenz LFO 1 and 2 drift apart: {most}");
}

#[test]
fn envelope_waits_at_its_start_during_delay() {
    let p = LfoParams {
        trig: LfoTrig::Envelope,
        shape: 9,
        rate_hz: 2.0,
        bpm_sync: false,
        delay_ms: 600.0,
        ..Default::default()
    };
    let mut st = LfoState::default();
    let mut rng = crate::math::Rng::new(1);
    st.note_on(&p);
    let v: Vec<f32> = (0..1200).map(|_| st.tick(&p, 120.0, 1e-3, 1.0, &mut rng)).collect();
    assert!(v[..599].iter().all(|&x| x == 0.0));
    assert!((v[700] - 0.2).abs() < 0.01, "100 ms into a 500 ms saw: {}", v[700]);
    assert!(v[1050] > 0.89 && v[1150] > 0.99, "{} {}", v[1050], v[1150]);
}

#[test]
fn free_smooth_starts_fresh_on_a_reused_voice() {
    let p = LfoParams {
        trig: LfoTrig::Free,
        shape: 7,
        rate_hz: 0.5,
        bpm_sync: false,
        smooth: 1.0,
        ..Default::default()
    };
    let mut st = LfoState::default();
    let mut rng = crate::math::Rng::new(1);
    st.note_on(&p);
    for _ in 0..2000 {
        st.set_free_position(0.1, false);
        st.tick(&p, 120.0, 1e-3, 1.0, &mut rng);
    }
    assert!(st.value > 0.9);
    st.note_on(&p);
    st.set_free_position(0.7, false);
    let first = st.tick(&p, 120.0, 1.0 / SR, 1.0, &mut rng);
    assert!(first < 0.1, "the new note starts on the clock's value: {first}");
}

#[test]
fn reference_sync_decode_follows_the_knob_labels() {
    for (knob, beats) in [
        (0.0, 128.0),
        (0.125, 64.0),
        (0.25, 16.0),
        (0.375, 4.0),
        (0.5, 1.0),
        (0.625, 0.5),
        (0.75, 0.125),
        (0.875, 0.03125),
    ] {
        assert_eq!(
            SYNC_BEATS[ref_sync_div(ref_rate_hz(knob, false)) as usize],
            beats,
            "knob {knob}"
        );
    }
}

#[test]
fn hz_knob_is_100_times_knob_to_the_fourth_and_old_rates_move_to_x10() {
    let meta = crate::param_meta::param_table();
    let m = meta.iter().find(|m| m.id == 233).unwrap();
    assert_eq!((m.min, m.max), (modulation::LFO_MIN_HZ, 100.0));
    assert_eq!(ref_rate_hz(0.5, false), 6.25);
    let mut e = eng();
    e.set_param(233, 150.0);
    assert_eq!(e.get_param(233), 100.0);
    let text = e.export_patch();
    let with = |rate: &str, opts: &str| {
        let t: String = text
            .lines()
            .map(|l| match l.split_once('=') {
                Some(("233", _)) => format!("233={rate}\n"),
                Some(("1790", _)) => format!("1790={opts}\n"),
                _ => format!("{l}\n"),
            })
            .collect();
        let mut b = eng();
        assert!(b.import_patch(&t));
        (
            b.params.lfo_params[0].rate_hz,
            b.params.lfo_params[0].rate_opts & 4,
            LfoState::effective_rate_hz(
                &LfoParams {
                    bpm_sync: false,
                    ..b.params.lfo_params[0]
                },
                120.0,
            ),
        )
    };
    assert_eq!(with("500", "0"), (50.0, 4, 500.0), "a saved 500 Hz becomes 50 Hz x10");
    assert_eq!(
        with("150", "4"),
        (100.0, 4, 1000.0),
        "x10 already on: the old clamp at 1 kHz stays"
    );
    assert_eq!(with("40", "0"), (40.0, 0, 40.0));
}

#[test]
fn rossler_sub_steps_keep_speeding_up_past_600_hz() {
    let crossings = |rate: f32| {
        let p = LfoParams {
            mode: LfoMode::ChaosRossler,
            trig: LfoTrig::Free,
            rate_hz: rate / 10.0,
            rate_opts: 4,
            bpm_sync: false,
            ..Default::default()
        };
        let mut st = LfoState::with_seed(3);
        let mut rng = crate::math::Rng::new(1);
        let (mut n, mut was) = (0u32, false);
        for _ in 0..SR as usize {
            let v = st.tick(&p, 120.0, 1.0 / SR, 1.0, &mut rng);
            assert!(v.is_finite());
            n += (v > 0.5 && !was) as u32;
            was = v > 0.5;
        }
        n as f32
    };
    let r = crossings(1000.0) / crossings(500.0);
    assert!((1.8..2.2).contains(&r), "1 kHz cycles twice as often as 500 Hz: {r}");
}

#[test]
fn envelope_sample_and_hold_and_path_play_one_cycle_then_hold() {
    let mut rng = crate::math::Rng::new(3);
    let sh = LfoParams {
        mode: LfoMode::SampleAndHold,
        trig: LfoTrig::Envelope,
        rate_hz: 10.0,
        bpm_sync: false,
        ..Default::default()
    };
    let mut st = LfoState::default();
    st.note_on(&sh);
    let v: Vec<f32> = (0..1000).map(|_| st.tick(&sh, 120.0, 1e-3, 1.0, &mut rng)).collect();
    assert_eq!(v.windows(2).filter(|w| w[0] != w[1]).count(), 0, "one step, held");
    let path = LfoParams {
        mode: LfoMode::Path,
        trig: LfoTrig::Envelope,
        rate_hz: 10.0,
        bpm_sync: false,
        ..Default::default()
    };
    let mut sp = LfoState::default();
    sp.note_on(&path);
    let pv: Vec<f32> = (0..1000).map(|_| sp.tick(&path, 120.0, 1e-3, 1.0, &mut rng)).collect();
    assert!(
        pv[50] != pv[0] && pv[150..].windows(2).all(|w| w[0] == w[1]),
        "Path stops after one 100 ms cycle"
    );
}

#[test]
fn smooth_flushes_subnormals() {
    let p = LfoParams {
        trig: LfoTrig::Envelope,
        shape: 7,
        rate_hz: 1.0,
        bpm_sync: false,
        smooth: 1.0,
        ..Default::default()
    };
    let mut st = LfoState::default();
    let mut rng = crate::math::Rng::new(1);
    st.note_on(&p);
    for _ in 0..(SR as usize * 60) {
        let v = st.tick(&p, 120.0, 1.0 / SR, 1.0, &mut rng);
        assert!(v == 0.0 || v.is_normal(), "{v:e}");
    }
    assert_eq!(st.value, 0.0);
}

#[test]
fn delay_and_rise_are_note_values_with_bpm_and_old_patches_keep_ms() {
    let mut e = eng();
    lfo(&mut e, 0, 0.0, 1.0, 2.0, 0.0);
    e.set_param(lfo_param_id(0, 9), 500.0);
    e.lfo_edit(0, LfoEditOp::SetSync, [1.0, 0.0, 0.0, 0.0, 0.0]);
    let p = e.params.lfo_params[0];
    assert!(p.timing_sync && p.rise_div > 0);
    assert_eq!(e.get_param(3721), p.rise_div as f32);
    assert!(
        (p.timing_secs(120.0, None).1 - 0.5).abs() < 1e-6,
        "500 ms at 120 BPM is a 1/4"
    );
    assert!((p.timing_secs(60.0, None).1 - 1.0).abs() < 1e-6, "a 1/4 at 60 BPM");
    e.lfo_edit(0, LfoEditOp::SetSync, [0.0, 0.0, 0.0, 0.0, 0.0]);
    assert_eq!(e.params.lfo_params[0].rise_ms, 500.0, "back to ms");
    // A patch saved before the note values (no 3720.. lines) keeps its ms with BPM on
    e.set_param(lfo_param_id(0, 4), 1.0);
    let old: String = e
        .export_patch()
        .lines()
        .filter(|l| !l.starts_with("372") && !l.starts_with("373"))
        .map(|l| format!("{l}\n"))
        .collect();
    let mut b = eng();
    assert!(b.import_patch(&old));
    assert!(b.params.lfo_params[0].bpm_sync && !b.params.lfo_params[0].timing_sync);
    assert_eq!(b.params.lfo_params[0].timing_secs(60.0, None).1, 0.5);
    assert!(eng().params.lfo_params[0].timing_sync, "new patches use note values");
}

#[test]
fn relative_drag_falls_off_linearly_to_half_at_the_farthest_point() {
    let mut e = eng();
    e.lfo_load_points(
        0,
        &[
            (0.0, 0.5, 0.0),
            (0.25, 0.5, 0.0),
            (0.5, 0.5, 0.0),
            (0.75, 0.5, 0.0),
            (1.0, 0.5, 0.0),
        ],
        8.0,
        8.0,
    );
    for (i, mode) in [(1.0, 0.0), (2.0, 2.0), (3.0, 2.0)] {
        e.lfo_edit(0, LfoEditOp::Select, [i, mode, 0.0, 0.0, 0.0]);
    }
    let mut plain = e.params.lfo_params[0];
    e.lfo_edit(0, LfoEditOp::MovePoint, [1.0, 0.25, 0.9, 0.0, 1.0]);
    let y = e.params.lfo_params[0].graph.y;
    let close = |a: f32, b: f32| (a - b).abs() < 1e-5;
    assert!(
        close(y[1], 0.9) && close(y[2], 0.8) && close(y[3], 0.7) && y[4] == 0.5,
        "{:?}",
        &y[..5]
    );
    plain.graph = crate::lfo_edit::move_points(&plain.graph, 1, 0.25, 0.9, 0b1110, false).unwrap();
    assert!(
        plain.graph.y[1..4].iter().all(|&v| close(v, 0.9)),
        "a plain drag moves every selected point the same"
    );
}

#[test]
fn bus_offsets_are_read_without_copying_the_graph() {
    let mut p = LfoParams {
        graph_on: true,
        bpm_sync: false,
        rate_hz: 1.0,
        ..Default::default()
    };
    p.graph = modulation::LfoGraph::from_points(&[(0.0, 0.2, 0.0), (0.3, 0.8, 0.4), (0.6, 0.1, 0.0), (1.0, 0.5, 0.0)]);
    p.graph.bus[1] = 1 | (2 << 4) | (3 << 8);
    p.graph.bus[2] = 2 << 4;
    let mut m = [0.0_f32; modulation::LFO_MOD_FIELDS];
    let b = modulation::LFO_MOD_BUS;
    m[b..b + 3].copy_from_slice(&[0.2, -0.3, 0.5]);
    let moved = p.graph.with_bus_offsets(&[0.2, -0.3, 0.5, 0.0, 0.0, 0.0, 0.0, 0.0]);
    for i in 0..=100 {
        let x = i as f32 / 100.0;
        assert!(
            (p.graph.eval_with_bus(x, &m[b..b + modulation::LFO_BUSSES]) - moved.eval(x)).abs() < 1e-6,
            "{x}"
        );
    }
    let (mut a, mut b) = (LfoState::default(), LfoState::default());
    let mut rng = crate::math::Rng::new(1);
    let q = LfoParams { graph: moved, ..p };
    a.note_on(&p);
    b.note_on(&q);
    for _ in 0..500 {
        let va = a.tick_mod(&p, Some(&m), 120.0, 1e-3, 1.0, &mut rng);
        assert!((va - b.tick(&q, 120.0, 1e-3, 1.0, &mut rng)).abs() < 1e-6);
    }
}

#[test]
fn idle_display_leaves_the_mono_lfos_alone() {
    let mut e = eng();
    lfo(&mut e, 0, 0.0, 0.0, 2.0, 9.0);
    e.set_param(1704, 0.0);
    let before = e.mono_lfos[0];
    let mut seen = Vec::new();
    for _ in 0..20 {
        run(&mut e, 20);
        seen.push(e.lfo_vis_x[0]);
    }
    assert!(seen.windows(2).any(|w| w[0] != w[1]), "the idle display still runs");
    assert_eq!(
        (e.mono_lfos[0].phase, e.mono_lfos[0].value),
        (before.phase, before.value)
    );
}

#[test]
fn rate_options_bus_ids_and_extras_come_from_the_engine() {
    let mut e = eng();
    assert_eq!(e.lfo_edit(2, LfoEditOp::ToggleRateOpt, [4.0, 0.0, 0.0, 0.0, 0.0]), 5);
    assert_eq!(e.lfo_edit(2, LfoEditOp::ToggleRateOpt, [1.0, 0.0, 0.0, 0.0, 0.0]), 6);
    assert_eq!(e.lfo_edit(2, LfoEditOp::ToggleRateOpt, [4.0, 0.0, 0.0, 0.0, 0.0]), 2);
    assert_eq!(
        e.lfo_edit(2, LfoEditOp::ToggleRateOpt, [3.0, 0.0, 0.0, 0.0, 0.0]),
        crate::lfo_edit::EDIT_REJECTED
    );
    assert_eq!(e.get_param(1792), 1.0);
    assert_eq!(
        BassSynthEngine::lfo_bus_of_param(2, BassSynthEngine::lfo_bus_param(2, 5)),
        5
    );
    assert_eq!(
        BassSynthEngine::lfo_bus_of_param(3, BassSynthEngine::lfo_bus_param(2, 5)),
        0
    );
    assert!(!crate::lfo_edit::extras_active(&e.params.lfo_params[2]));
    e.set_param(1362 + 8, 4.0);
    assert!(crate::lfo_edit::extras_active(&e.params.lfo_params[2]));
}

#[test]
fn swing_division_is_a_global_param() {
    let mut e = eng();
    assert_eq!(e.get_param(3711), 3.0, "1/16 by default");
    e.set_param(3711, 2.0);
    let mut b = BassSynthEngine::new(SR);
    assert!(b.import_patch(&e.export_patch()));
    assert_eq!(b.get_param(3711), 2.0);
    e.set_param(3711, 99.0);
    assert_eq!(e.get_param(3711), 6.0);
}

/// Loop range of LFO `l`'s x after a few cycles in ENVELOPE mode at 1 Hz.
fn loop_range(e: &BassSynthEngine, l: usize) -> (f32, f32) {
    let p = e.params.lfo_params[l].clone();
    let mut st = LfoState::default();
    let mut rng = crate::math::Rng::new(1);
    st.note_on(&p);
    let xs: Vec<f32> = (0..4000)
        .map(|_| (st.tick(&p, 120.0, 1e-3, 1.0, &mut rng), st.x_vis).1)
        .collect();
    xs[1100..]
        .iter()
        .fold((1.0_f32, 0.0_f32), |(a, b), &x| (a.min(x), b.max(x)))
}

#[test]
fn moving_the_loopback_point_moves_the_loop() {
    let mut e = eng();
    lfo(&mut e, 0, 0.0, 2.0, 1.0, 0.0);
    e.params.lfo_params[0].graph =
        modulation::LfoGraph::from_points(&[(0.0, 0.0, 0.0), (0.25, 1.0, 0.0), (0.5, 0.3, 0.0), (1.0, 0.6, 0.0)]);
    e.params.lfo_params[0].graph_on = true;
    e.lfo_edit(0, LfoEditOp::Select, [2.0, 0.0, 0.0, 0.0, 0.0]);
    e.lfo_edit(0, LfoEditOp::LoopbackAtSelection, [0.0; 5]);
    assert_eq!(e.get_param(3723), 3.0);
    let (lo, hi) = loop_range(&e, 0);
    assert!((lo - 0.5).abs() < 0.01 && hi > 0.99, "{lo}..{hi}");
    e.lfo_edit(0, LfoEditOp::MovePoint, [2.0, 0.75, 0.3, 0.0, 0.0]);
    let (lo, _) = loop_range(&e, 0);
    assert!((lo - 0.75).abs() < 0.01, "the loop follows its point: {lo}");
    assert_eq!(e.get_param(1702), 0.75);
}

#[test]
fn adding_and_removing_points_keeps_the_loopback_on_its_point() {
    let mut e = eng();
    e.params.lfo_params[0].graph =
        modulation::LfoGraph::from_points(&[(0.0, 0.0, 0.0), (0.25, 1.0, 0.0), (0.5, 0.3, 0.0), (1.0, 0.6, 0.0)]);
    e.params.lfo_params[0].graph_on = true;
    e.set_param(3723, 3.0);
    assert_eq!(e.lfo_edit(0, LfoEditOp::AddPoint, [0.1, 0.5, 0.0, 0.0, 0.0]), 2);
    assert_eq!(
        (e.params.lfo_params[0].loop_index(), e.params.lfo_params[0].loop_x()),
        (Some(3), Some(0.5))
    );
    e.lfo_edit(0, LfoEditOp::AddPoint, [0.8, 0.5, 0.0, 0.0, 0.0]);
    assert_eq!(
        e.params.lfo_params[0].loop_index(),
        Some(3),
        "a point after it leaves the index"
    );
    e.lfo_edit(0, LfoEditOp::RemovePoints, [1.0, 0.0, 0.0, 0.0, 0.0]);
    assert_eq!(
        (e.params.lfo_params[0].loop_index(), e.params.lfo_params[0].loop_x()),
        (Some(2), Some(0.5))
    );
    e.lfo_edit(0, LfoEditOp::RemovePoints, [2.0, 0.0, 0.0, 0.0, 0.0]);
    assert_eq!(
        e.params.lfo_params[0].loop_x(),
        None,
        "removing the loopback point removes the loop"
    );
}

#[test]
fn old_loopback_x_lands_on_the_nearest_point() {
    let mut e = eng();
    e.params.lfo_params[1].graph =
        modulation::LfoGraph::from_points(&[(0.0, 0.0, 0.0), (0.3, 1.0, 0.0), (0.6, 0.3, 0.0), (1.0, 0.6, 0.0)]);
    e.params.lfo_params[1].graph_on = true;
    e.set_param(3723 + 4, 2.0);
    let text = e.export_patch();
    let old: String = text
        .lines()
        .filter(|l| !l.starts_with("3727="))
        .map(|l| {
            if l.starts_with("1710=") {
                "1710=0.55\n".into()
            } else {
                format!("{l}\n")
            }
        })
        .collect();
    let mut b = BassSynthEngine::new(SR);
    assert!(b.import_patch(&old));
    assert_eq!(
        b.params.lfo_params[1].loop_x(),
        Some(0.6),
        "x 0.55 lands on the point at 0.6"
    );
    assert!(b.import_patch(&text));
    assert_eq!(b.params.lfo_params[1].loop_x(), Some(0.3), "the stored point wins");
    // a legacy shape becomes its graph so the loop has a point to sit on
    let legacy: String = old
        .lines()
        .map(|l| {
            if l.starts_with("1781=") {
                "1781=0\n".into()
            } else {
                format!("{l}\n")
            }
        })
        .filter(|l| !l.starts_with("L1="))
        .collect();
    assert!(b.import_patch(&legacy));
    assert!(b.params.lfo_params[1].graph_on && b.params.lfo_params[1].loop_x().is_some());
}

#[test]
fn rate_modulation_moves_the_knob_along_its_curve() {
    let p = LfoParams {
        bpm_sync: false,
        rate_hz: 2.0,
        ..Default::default()
    };
    let t = modulation::lfo_rate_knob(2.0);
    for k in [-0.2_f32, 0.1, 0.3] {
        let want = 0.01 + 99.99 * (t + k).powi(4);
        let got = 2.0 * modulation::lfo_rate_mod_mul(&p, k);
        assert!(
            (got - want).abs() < 1e-3 * want,
            "the halo's reach t + {k} is the rate played: {got} vs {want}"
        );
    }
    assert!(
        (2.0 * modulation::lfo_rate_mod_mul(&p, -1.0) - modulation::LFO_MIN_HZ).abs() < 1e-6,
        "stops at the knob"
    );
    let synced = LfoParams {
        sync_div: 4,
        ..Default::default()
    };
    assert!(
        (modulation::lfo_rate_mod_mul(&synced, 1.0 / 14.0) - 2.0).abs() < 1e-4,
        "1/14 is one note value"
    );
}

#[test]
fn rate_rows_load_as_saved() {
    let mut e = eng();
    lfo(&mut e, 0, 0.0, 1.0, 2.0, 0.0);
    route(&mut e, 0, 4, 233);
    e.set_param(802, 0.2);
    lfo(&mut e, 1, 0.0, 1.0, 1.0, 0.0);
    e.set_param(lfo_param_id(1, 4), 1.0);
    route(&mut e, 1, 4, 243);
    e.set_param(810, 0.3);
    let mut b = BassSynthEngine::new(SR);
    assert!(b.import_patch(&e.export_patch()));
    assert_eq!(b.get_param(802), 0.2);
}

#[test]
fn chaos_display_draws_the_figure_and_an_audio_clocked_tail() {
    use crate::lfo_edit::{VIEW_HEADER, VIEW_POINT_STRIDE};
    use crate::modulation::{chaos_figure, CHAOS_FIGURE_POINTS, NUM_LFOS};
    let mut e = eng();
    lfo(&mut e, 0, 1.0, 1.0, 4.0, 0.0);
    lfo(&mut e, 1, 0.0, 1.0, 1.0, 0.0);
    let mut buf = vec![0.0_f32; 8192];
    assert!(e.lfo_view(0, 200.0, &mut buf) > 0);
    let n = buf[0] as usize;
    assert_eq!(buf[1] as usize, CHAOS_FIGURE_POINTS, "the view's line is the figure");
    let line_at = VIEW_HEADER + n * VIEW_POINT_STRIDE + 2 * (n - 1);
    let fig: Vec<f32> = chaos_figure(LfoMode::ChaosLorenz)
        .iter()
        .flat_map(|&(x, y)| [x, y])
        .collect();
    assert_eq!(&buf[line_at..line_at + fig.len()], &fig[..]);

    e.note_on(45, 1.0);
    run(&mut e, 500);
    let len = e.lfo_traces(&mut buf);
    assert_eq!(buf[NUM_LFOS] as usize, len);
    let t = &buf[buf[0] as usize..buf[1] as usize];
    assert_eq!(
        t[..2],
        [e.lfo_vis_x[0].clamp(0.0, 1.0), e.lfo_vis_y[0].clamp(0.0, 1.0)],
        "the live dot"
    );
    // two cycles at 4 Hz: one point per 1/32 cycle
    assert!(t.len() >= 2 + 2 * 60, "{}", t.len());
    assert!(t.iter().all(|v| (0.0..=1.0).contains(v)));
    let step = t[2..]
        .chunks_exact(2)
        .collect::<Vec<_>>()
        .windows(2)
        .map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]))
        .fold(0.0, f32::max);
    assert!(step < 0.15, "tail step {step}");
    assert_eq!(buf[2] - buf[1], 2.0, "a graph LFO: the dot alone");
}

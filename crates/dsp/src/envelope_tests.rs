// Serum 2 envelope model. Tags: [MAN] Serum 2 manual, [RE] measured from presets / the hosted plugin,
// [CL] changelog, [INF] inferred here.
use super::*;
use crate::presets::{load_preset, NUM_PRESETS};
use crate::BassSynthEngine;

const SR: f32 = 48_000.0;

fn ms(v: f32) -> usize {
    (v * 0.001 * SR).round() as usize
}

fn run_env(p: &EnvParams, off_at: usize, total: usize) -> Vec<f32> {
    render(p, SR, off_at, total, false)
}

fn render(p: &EnvParams, sr: f32, off_at: usize, total: usize, amp: bool) -> Vec<f32> {
    let mut st = EnvState::default();
    st.note_on(true);
    (0..total)
        .map(|n| {
            if n == off_at {
                st.note_off();
            }
            st.process(p, sr, amp)
        })
        .collect()
}

fn near(a: f32, b: f32, tol: f32) -> bool {
    (a - b).abs() <= tol
}

// [RE] OSU sweeps: seconds = 32·knob⁵ (0.25 → 31 ms, 0.5 → 1.00 s, 0.75 → 7.59 s).
#[test]
fn stage_times_follow_the_quintic_knob_law() {
    assert!(near(knob_to_ms(0.25), 31.25, 1e-3));
    assert!(near(knob_to_ms(0.5), 1000.0, 1e-2));
    assert!(near(knob_to_ms(0.75), 7593.75, 0.1));
    assert_eq!(knob_to_ms(1.0), TIME_MAX_MS);
    for k in [0.0, 0.1, 0.33, 0.8, 1.0] {
        assert!(near(ms_to_knob(knob_to_ms(k)), k, 1e-5));
    }
    let p = EnvParams::default();
    assert!(near(knob_pos(1, &p, F_ATTACK, 1000.0), 0.5, 1e-5));
    assert!(near(knob_value(1, &p, F_RELEASE, 0.25), 31.25, 1e-3));
}

// [MAN] p.186: ATK to the peak, HOLD at the peak, DEC down to SUS, REL from the note-off level.
#[test]
fn stages_take_their_times_and_land_on_their_levels() {
    let p = EnvParams {
        attack_ms: 10.0,
        hold_ms: 20.0,
        decay_ms: 100.0,
        sustain: 0.25,
        release_ms: 50.0,
        ..EnvParams::default()
    };
    let v = run_env(&p, ms(300.0), ms(400.0));
    assert!(
        v[ms(10.0) - 3] < 1.0 && near(v[ms(10.0) + 1], 1.0, 1e-6),
        "peak after ATK"
    );
    assert!(near(v[ms(29.0)], 1.0, 1e-6), "HOLD keeps the peak");
    assert!(near(v[ms(130.0) + 2], 0.25, 1e-6), "SUS after ATK+HOLD+DEC");
    assert!(v[ms(325.0)] > 0.0 && v[ms(325.0)] < 0.25, "releasing");
    assert_eq!(v[ms(350.0) + 2], 0.0, "END after REL");
}

// [RE] MCP/OSS: one 0..100 curve per A/D/R, Init attack 50 and decay/release 66.6.
// [INF] shape (the function is not published): power curves, rising t^(1/e) and falling 1-(1-t)^e with
// e = 16^((c-50)/50). This family also holds the old engine's shapes exactly, so patches migrate unchanged.
#[test]
fn curves_bend_each_stage_around_a_straight_line_at_50() {
    for rising in [true, false] {
        assert!(near(curve_progress(0.5, 50.0, rising), 0.5, 1e-6));
        assert!(curve_progress(0.5, 100.0, rising) > 0.95 && curve_progress(0.5, 0.0, rising) < 0.05);
        for c in [0.0, 20.0, 50.0, 66.6, 100.0] {
            assert_eq!(curve_progress(0.0, c, rising), 0.0);
            assert!(near(curve_progress(1.0, c, rising), 1.0, 1e-6));
            let back = curve_from_midpoint(curve_progress(0.5, c, rising), rising);
            assert!(near(back, c, 0.05), "handle inverse at {c}: {back}");
        }
    }
    assert!(near(curve_progress(0.5, CURVE_FALL_DEFAULT, false), 0.825, 0.005));
    let base = EnvParams {
        attack_ms: 100.0,
        decay_ms: 100.0,
        sustain: 0.0,
        release_ms: 100.0,
        ..EnvParams::default()
    };
    let lin = run_env(
        &EnvParams {
            atk_curve: 50.0,
            dec_curve: 50.0,
            ..base
        },
        usize::MAX,
        ms(200.0),
    );
    assert!(near(lin[ms(50.0)], 0.5, 0.01) && near(lin[ms(150.0)], 0.5, 0.01));
    let a = run_env(
        &EnvParams {
            atk_curve: 80.0,
            ..base
        },
        usize::MAX,
        ms(200.0),
    );
    let d = run_env(&base, usize::MAX, ms(200.0));
    assert!(a[ms(50.0)] > 0.7, "attack curve above 50 rises fast first");
    assert!(
        near(a[ms(150.0)], d[ms(150.0)], 1e-6),
        "attack curve leaves the decay alone"
    );
    assert!(
        near(d[ms(150.0)], 1.0 - curve_progress(0.5, 66.6, false), 0.01),
        "default decay curve"
    );
    let sus = EnvParams { sustain: 1.0, ..base };
    let r1 = run_env(&sus, ms(300.0), ms(400.0));
    let r2 = run_env(&EnvParams { rel_curve: 20.0, ..sus }, ms(300.0), ms(400.0));
    assert!(near(r1[ms(150.0)], r2[ms(150.0)], 1e-6) && r2[ms(350.0)] > r1[ms(350.0)] + 0.2);
}

// [MAN] p.184 Init readouts ATK 1.0 ms, HOLD 0, DEC 1.00 s, SUS 0.0 dB, REL 15 ms; [RE] ENV 2-4 attack 0.5 ms.
#[test]
fn init_patch_has_the_serum_envelope_defaults() {
    let mut e = BassSynthEngine::new(SR);
    e.init_patch();
    let got: Vec<f32> = [200, 201, 202, 203, 204, 205, 2410, 2411, 2412]
        .map(|id| e.get_param(id))
        .to_vec();
    assert_eq!(got, vec![1.0, 0.0, 1000.0, 1.0, 15.0, 0.0, 50.0, 66.6, 66.6]);
    for env in 1..4 {
        assert_eq!(e.get_param(base_id(env)), 0.5);
        assert_eq!(e.get_param(extra_id(env, X_START)), 0.0);
        assert_eq!(e.get_param(extra_id(env, X_BPM)), 0.0);
    }
}

// [RE] OSU: SUS and START/END display stored², in dB (40·log10) or %; [MAN] video: the SUS readout toggles.
#[test]
fn levels_read_out_on_the_amplitude_law() {
    let p = EnvParams::default();
    let read = |field: u32, pos: f32, db: bool| {
        let mut s = String::new();
        knob_readout(0, &p, field, pos, db, &mut s);
        s
    };
    assert_eq!(read(F_SUSTAIN, 1.0, true), "0.0 dB");
    assert_eq!(read(F_SUSTAIN, 1.0, false), "100%");
    assert_eq!(read(F_SUSTAIN, 0.5, true), "-12.0 dB");
    assert_eq!(read(F_SUSTAIN, 0.5, false), "25%");
    assert_eq!(read(6, 0.0, true), "-inf dB");
    assert_eq!(read(F_ATTACK, ms_to_knob(1.0), true), "1.0 ms");
    assert_eq!(read(F_RELEASE, ms_to_knob(15.0), true), "15 ms");
    assert_eq!(read(F_DECAY, 0.5, true), "1.00 s");
    let mut st = EnvState::default();
    st.note_on(true);
    let amp = (0..ms(20.0))
        .map(|_| {
            st.process(
                &EnvParams {
                    sustain: 0.5,
                    decay_ms: 1.0,
                    ..p
                },
                SR,
                true,
            )
        })
        .last();
    assert!(near(amp.unwrap(), 0.25, 1e-6), "ENV 1 drives the amp with level²");
}

// [CL] 2.0.22 START/END: a restart leaves from START, the release lands on END and stays there.
#[test]
fn start_and_end_levels_bound_the_envelope() {
    let p = EnvParams {
        attack_ms: 10.0,
        decay_ms: 10.0,
        sustain: 0.5,
        release_ms: 10.0,
        start: 0.3,
        end: 0.2,
        ..EnvParams::default()
    };
    let v = run_env(&p, ms(100.0), ms(200.0));
    assert!(near(v[0], 0.3, 0.01), "attack leaves from START");
    assert!(near(v[ms(150.0)], 0.2, 1e-6), "release lands on END");
}

// [MAN] REL runs from wherever the envelope is when the note ends.
#[test]
fn release_leaves_from_the_current_level() {
    let p = EnvParams {
        attack_ms: 100.0,
        atk_curve: 50.0,
        release_ms: 100.0,
        rel_curve: 50.0,
        ..EnvParams::default()
    };
    let v = run_env(&p, ms(40.0), ms(200.0));
    let at_off = v[ms(40.0) - 1];
    assert!(near(at_off, 0.4, 0.01));
    assert!((v[ms(40.0)] - at_off).abs() < 0.01, "no jump at note-off");
    assert!(near(v[ms(90.0)], at_off * 0.5, 0.01), "linear release from that level");
    assert_eq!(v[ms(141.0)], 0.0);
}

// [MAN] p.187 BPM|MS: times become note values at the host tempo; MS→BPM snaps to the nearest one.
#[test]
fn bpm_mode_times_follow_the_tempo() {
    let p = EnvParams {
        bpm_sync: true,
        divs: [14, 0, 11, 20],
        ..EnvParams::default()
    };
    let at120 = p.resolved(120.0);
    assert_eq!(at120.times_ms(), [500.0, 0.0, 250.0, 2000.0]);
    assert_eq!(p.resolved(60.0).attack_ms, 1000.0);
    assert_eq!(
        nearest_division(230.0, 120.0),
        11,
        "230 ms at 120 BPM is closest to 1/8"
    );
    let ms_mode = EnvParams {
        attack_ms: 230.0,
        hold_ms: 0.0,
        decay_ms: 1000.0,
        release_ms: 15.0,
        ..EnvParams::default()
    };
    let on = ms_mode.bpm_switch(2, true, 120.0);
    assert_eq!(on[4], (extra_id(2, X_BPM), 1.0), "the mode flag goes last");
    assert_eq!(&on[..4], &[(4624, 11.0), (4625, 0.0), (4626, 17.0), (4627, 1.0)]);
    let off = p.bpm_switch(2, false, 120.0);
    assert_eq!(&off[..4], &[(220, 500.0), (221, 0.0), (222, 250.0), (224, 2000.0)]);
    assert_eq!(off[4], (extra_id(2, X_BPM), 0.0));
    let mut s = String::new();
    knob_readout(0, &p, F_ATTACK, 14.0 / DIV_MAX as f32, true, &mut s);
    assert_eq!(s, "1/4");
    assert_eq!(knob_param(0, &p, F_ATTACK), extra_id(0, X_DIV));
}

#[test]
fn matrix_time_modulation_moves_the_knob() {
    let p = EnvParams {
        attack_ms: 1000.0,
        ..EnvParams::default()
    };
    let m = p.with_mod(&[0.25, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0]);
    assert!(near(m.attack_ms, 7593.75, 0.5));
    assert_eq!(m.decay_ms, 0.0);
}

#[test]
fn params_round_trip_and_clamp() {
    let mut envs = [EnvParams::default(); NUM_ENVS];
    for (id, v, want) in [
        (200, 40_000.0, 32_000.0),
        (292, 0.0, 0.0),
        (2416, 120.0, 100.0),
        (4630, 0.7, 0.7),
        (4633, 1.0, 1.0),
        (4637, 99.0, DIV_MAX as f32),
        (206, -0.5, -0.5),
    ] {
        assert!(set_param(&mut envs, id, v));
        assert_eq!(get_param(&envs, id), Some(want), "{id}");
    }
    assert!(!set_param(&mut envs, 230, 1.0) && get_param(&envs, 4640).is_none());
}

#[test]
fn graph_points_handles_and_drag() {
    let p = EnvParams {
        attack_ms: 100.0,
        hold_ms: 0.0,
        decay_ms: 200.0,
        sustain: 0.5,
        release_ms: 100.0,
        ..EnvParams::default()
    };
    let mut out = vec![0.0; GRAPH_LEN];
    let len = graph(1, &p, 120.0, false, 0.0, &mut out);
    let n = out[0] as usize;
    assert!(len <= GRAPH_LEN && n == 3 * GRAPH_SEG_POINTS + 4);
    let total = out[2];
    assert!(near(total, 400.0 + 100.0, 1e-3), "times plus a quarter for the sustain");
    assert!(
        near(out[GRAPH_HEADER + 2], 100.0 / total, 1e-6) && out[GRAPH_HEADER + 3] == 1.0,
        "peak node"
    );
    let h = GRAPH_HEADER + 2 * GRAPH_NODES;
    assert_eq!(out[h + 2], curve_id(1, 0) as f32);
    assert!(near(out[h + 1], 0.5, 1e-6), "linear attack handle at half height");
    let dec_y = out[h + 4];
    assert!(near(dec_y, 1.0 - 0.5 * curve_progress(0.5, 66.6, false), 1e-5));
    assert!(
        near(curve_from_handle(1, &p, 1, dec_y), 66.6, 0.05),
        "handle at its own place keeps the curve"
    );
    assert!(
        curve_from_handle(1, &p, 1, 0.52) > 75.0,
        "dragging the decay handle down bends it harder"
    );
    let grid = out[1] as usize;
    assert!(grid > 2 && grid <= 12);
    assert!(graph(1, &p, 120.0, true, 0.0, &mut out) > 0 && near(out[h + 3 * GRAPH_HANDLES], 125.0 / total, 1e-5));
}

// ---- Old patches and factory presets ----

#[test]
fn legacy_curves_map_to_the_same_serum_shape() {
    assert_eq!(legacy_curve(0.0, true), 50.0);
    assert!(near(legacy_curve(0.0, false), 69.8, 0.3));
    assert!(legacy_curve(-0.4, false) > legacy_curve(0.0, false));
}

fn env_time_ids() -> Vec<u32> {
    (0..NUM_ENVS)
        .flat_map(|e| (0..6).map(move |k| base_id(e) + k))
        .collect()
}

#[test]
fn factory_presets_keep_their_envelope_times_and_shapes() {
    let mut e = BassSynthEngine::new(SR);
    for i in 0..NUM_PRESETS {
        e.apply_preset(i);
        let p = load_preset(i);
        let mut old = LegacyEnvs::factory_init();
        for &(id, v) in p.params {
            old.take(id, v);
        }
        for id in env_time_ids() {
            let (env, k) = env_of(id).unwrap();
            assert_eq!(e.get_param(id), old.base[env][k as usize], "{} param {id}", p.name);
        }
        for env in 0..NUM_ENVS {
            let q = e.env_params[env];
            for (k, rising) in [(0, true), (1, false), (2, false)] {
                let c = (old.base[env][6] + old.curves[env][k]).clamp(-1.0, 1.0);
                let worst = (0..=32)
                    .map(|n| n as f32 / 32.0)
                    .map(|t| (curve_progress(t, q.stage_curve(k), rising) - legacy_progress(t, c, rising)).abs())
                    .fold(0.0_f32, f32::max);
                assert!(worst < 1e-4, "{} ENV {} stage {k}: {worst}", p.name, env + 1);
            }
        }
    }
}

fn with_lines(text: &str, set: &[(u32, f32)]) -> String {
    text.lines()
        .map(|l| match l.split_once('=').and_then(|(k, _)| k.parse::<u32>().ok()) {
            Some(id) => match set.iter().find(|(i, _)| *i == id) {
                Some((_, v)) => format!("{id}={v}"),
                None => l.to_string(),
            },
            None => l.to_string(),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn bsp5_patches_migrate_their_envelopes() {
    let mut e = BassSynthEngine::new(SR);
    e.init_patch();
    let text = e.export_patch().replacen(crate::patch::PATCH_MAGIC, "BSP5", 1);
    let old = with_lines(
        &text,
        &[
            (212, 350.0),
            (213, 0.72),
            (216, 0.2),
            (2410, 0.0),
            (2411, 0.0),
            (2412, 0.0),
            (2413, 0.0),
            (2414, -0.6),
            (2415, 0.0),
        ],
    );
    let mut f = BassSynthEngine::new(SR);
    assert!(f.import_patch(&old));
    assert_eq!(
        (f.get_param(212), f.get_param(213), f.get_param(216)),
        (350.0, 0.72, 0.0)
    );
    assert_eq!(f.get_param(2410), 50.0);
    assert_eq!(f.get_param(2413), legacy_curve(0.2, true));
    assert_eq!(
        f.get_param(2414),
        legacy_curve(-0.4, false),
        "global curve folds into each stage"
    );
    let mut g = BassSynthEngine::new(SR);
    assert!(g.import_patch(&f.export_patch()));
    for id in env_time_ids()
        .into_iter()
        .chain(2410..=2421)
        .chain(EXTRA_PARAM_BASE..=EXTRA_PARAM_END)
    {
        assert_eq!(g.get_param(id), f.get_param(id), "BSP6 round trip {id}");
    }
}

// ---- Note-on retrigger matrix: MONO / POLY × LEGATO × Legato Inverted × steal × LFO trigger ----

fn engine(mono: bool, legato: bool, poly: f32) -> BassSynthEngine {
    let mut e = BassSynthEngine::new(SR);
    e.init_patch();
    for (id, v) in [
        (2, if mono { 1.0 } else { 0.0 }),
        (18, if legato { 1.0 } else { 0.0 }),
        (2401, poly),
        (210, 5.0), // ENV 2: 5 ms attack, 50 ms decay to 0
        (212, 50.0),
        (213, 0.0),
        (2412 + 1, 50.0),
        (232, 1.0), // LFO 1 RETRIG at 2 Hz from phase 0.25
        (234, 0.0),
        (233, 2.0),
        (237, 0.25),
    ] {
        e.set_param(id, v);
    }
    e
}

fn run(e: &mut BassSynthEngine, samples: usize) {
    let mut left = [0.0; 128];
    let mut right = [0.0; 128];
    let mut left_n = samples;
    while left_n > 0 {
        let n = left_n.min(128);
        e.process_block(&mut left[..n], &mut right[..n]);
        left_n -= n;
    }
}

fn voice_of(e: &BassSynthEngine, note: u8) -> usize {
    e.voices.iter().position(|v| v.active && v.note == note).expect("voice")
}

/// ENV 2 level 3 ms after a second note played over a held first one.
fn env2_after_overlap(mono: bool, legato: bool, inverted: bool, poly: f32) -> f32 {
    let mut e = engine(mono, legato, poly);
    e.set_param(1807, if inverted { 1.0 } else { 0.0 });
    e.note_on(45, 1.0);
    run(&mut e, ms(200.0));
    e.note_on(52, 1.0);
    run(&mut e, ms(3.0));
    e.voices[voice_of(&e, 52)].envs[1].value
}

// [MAN]/[S1] LEGATO decides whether envelopes retrigger on overlapping notes; Legato Inverted flips that
// for one envelope; with MONO off LEGATO is paraphonic; [CL] 2.0.17 POLY 1 behaves like MONO.
#[test]
fn legato_and_legato_inverted_decide_the_retrigger() {
    for (mono, poly) in [(true, 8.0), (false, 8.0), (false, 1.0)] {
        let r = |legato, inv| env2_after_overlap(mono, legato, inv, poly) > 0.3;
        let case = format!("mono {mono} poly {poly}");
        assert!(r(false, false), "{case}: no LEGATO retriggers");
        assert!(!r(true, false), "{case}: LEGATO holds the envelope");
        assert!(r(true, true), "{case}: Legato Inverted retriggers under LEGATO");
        assert!(!r(false, true), "{case}: Legato Inverted holds without LEGATO");
    }
}

// [CL] 2.0.21 Voice Steal Retrigger: a stolen or retriggered voice continues from its level unless set.
#[test]
fn voice_steal_continues_from_the_current_level_unless_retrigger_is_set() {
    for (mono, poly) in [(false, 2.0), (true, 8.0), (false, 1.0)] {
        for restart in [false, true] {
            let mut e = engine(mono, false, poly);
            e.set_param(extra_id(0, X_STEAL), if restart { 1.0 } else { 0.0 });
            e.set_param(200, 10.0);
            for n in [45, 47] {
                e.note_on(n, 1.0);
                run(&mut e, ms(50.0));
            }
            e.note_on(49, 1.0);
            run(&mut e, 1);
            let lvl = e.voices[voice_of(&e, 49)].envs[0].value;
            if restart {
                assert!(lvl < 0.05, "mono {mono} poly {poly}: restarts from START, got {lvl}");
            } else {
                assert!(
                    lvl > 0.95,
                    "mono {mono} poly {poly}: continues from its level, got {lvl}"
                );
            }
        }
    }
}

#[test]
fn a_fresh_poly_voice_starts_from_start() {
    let mut e = engine(false, false, 8.0);
    e.set_param(extra_id(1, X_START), 0.5);
    e.note_on(45, 1.0);
    run(&mut e, 1);
    assert!(near(e.voices[voice_of(&e, 45)].envs[1].value, 0.5, 0.05));
}

/// LFO 1 phase of the voice playing the second note, right after it, and the MONO LFO's.
fn lfo_after_second_note(mono: bool, legato: bool, trig: f32, lfo_mono: bool) -> (f32, f32, f32) {
    let mut e = engine(mono, legato, 8.0);
    e.set_param(232, trig);
    e.set_param(1701, if lfo_mono { 1.0 } else { 0.0 });
    // A MONO LFO only runs while it is routed
    e.mod_slots[0] = crate::modulation::ModSlot::to(crate::modulation::ModSource::Lfo1, 118, 0.1, false);
    e.note_on(45, 1.0);
    run(&mut e, ms(30.0));
    e.note_on(52, 1.0);
    let v = voice_of(&e, 52);
    (
        e.voices[v].lfos[0].phase as f32,
        e.mono_lfos[0].phase as f32,
        e.lfo_free_phase[0] as f32,
    )
}

// RETRIG restarts on a new note and not on a legato one; ENVELOPE mode is the same one-shot.
#[test]
fn retrig_and_envelope_lfos_restart_on_new_notes_only() {
    for trig in [1.0, 2.0] {
        for mono in [true, false] {
            let (fresh, _, _) = lfo_after_second_note(mono, false, trig, false);
            assert_eq!(fresh, 0.25, "trig {trig} mono {mono}: a new note restarts the LFO");
            let (held, _, _) = lfo_after_second_note(mono, true, trig, false);
            assert!(
                held != 0.25,
                "trig {trig} mono {mono}: a legato note keeps the LFO running"
            );
        }
    }
}

// A MONO-flagged RETRIG LFO restarts on each note that starts a voice and not on legato notes.
#[test]
fn mono_lfo_restarts_on_new_voices_not_on_legato_notes() {
    for mono in [true, false] {
        assert_eq!(lfo_after_second_note(mono, false, 1.0, true).1, 0.25, "mono {mono}");
        assert!(
            lfo_after_second_note(mono, true, 1.0, true).1 != 0.25,
            "mono {mono} legato"
        );
    }
}

// FREE follows the shared clock (offset by PHASE, here 0.25) and never resets on note-on.
#[test]
fn free_lfo_never_resets_on_note_on() {
    for mono in [true, false] {
        for legato in [true, false] {
            let (phase, _, clock) = lfo_after_second_note(mono, legato, 0.0, false);
            let want = (clock + 0.25).fract();
            assert!(
                phase != 0.25 && near(phase, want, 2e-3),
                "mono {mono} legato {legato}: {phase} vs {want}"
            );
        }
    }
}

// [INF] no evidence either way: falling back to a held MONO note glides back without a retrigger.
#[test]
fn mono_note_off_back_to_a_held_note_does_not_retrigger() {
    for (mono, poly) in [(true, 8.0), (false, 1.0)] {
        let mut e = engine(mono, false, poly);
        e.note_on(45, 1.0);
        run(&mut e, ms(200.0));
        e.note_on(52, 1.0);
        run(&mut e, ms(200.0));
        e.note_off(52);
        run(&mut e, ms(3.0));
        let v = &e.voices[0];
        assert!(
            v.active && v.note == 45,
            "mono {mono} poly {poly}: back to the held note"
        );
        assert!(v.envs[1].value < 0.01, "no retrigger");
    }
}

// ---- Review fixes ----

// f64 stage position: a 32 s stage keeps its length to well under 0.1 % at any rate.
#[test]
fn long_stages_keep_their_length_at_high_rates() {
    for (sr, len) in [
        (96_000.0_f32, 32_000.0_f32),
        (48_000.0, 20_000.0),
        (192_000.0, 20_000.0),
        (192_000.0, 32_000.0),
    ] {
        let want = len as f64 * 0.001 * sr as f64;
        let n = (want * 1.05) as usize;
        let a = EnvParams {
            attack_ms: len,
            atk_curve: 50.0,
            ..EnvParams::default()
        };
        let got = render(&a, sr, usize::MAX, n, false)
            .iter()
            .position(|&x| x >= 1.0)
            .unwrap()
            + 1;
        assert!(
            (got as f64 - want).abs() / want < 1e-3,
            "attack {len} ms at {sr}: {got} vs {want}"
        );
        let d = EnvParams {
            attack_ms: 0.0,
            decay_ms: len,
            sustain: 0.0,
            dec_curve: 50.0,
            ..EnvParams::default()
        };
        let got = render(&d, sr, usize::MAX, n, false)
            .iter()
            .skip(1)
            .position(|&x| x <= 0.0)
            .unwrap()
            + 1;
        assert!(
            (got as f64 - want).abs() / want < 1e-3,
            "decay {len} ms at {sr}: {got} vs {want}"
        );
    }
}

// [MAN] p.186: REL runs "to zero". ENV 1 ignores END, so the voice ends silent rather than cut at END.
#[test]
fn env1_releases_to_zero_whatever_end_says() {
    let p = EnvParams {
        attack_ms: 1.0,
        sustain: 1.0,
        release_ms: 20.0,
        end: 0.5,
        ..EnvParams::default()
    };
    let mut st = EnvState::default();
    st.note_on(true);
    for _ in 0..ms(50.0) {
        st.process(&p, SR, true);
    }
    st.note_off();
    let mut last = 1.0;
    while st.is_active() {
        last = st.process(&p, SR, true);
    }
    assert_eq!(last, 0.0);
    assert_eq!(st.value, 0.0, "ENV 1 lands on 0");
    assert!(
        near(run_env(&p, ms(50.0), ms(100.0))[ms(90.0)], 0.5, 1e-6),
        "other envelopes still land on END"
    );
    let mut out = vec![0.0; GRAPH_LEN];
    graph(0, &p, 120.0, false, 0.0, &mut out);
    assert_eq!(out[GRAPH_HEADER + 11], 0.0, "ENV 1 graph ends at 0");
    graph(1, &p, 120.0, false, 0.0, &mut out);
    assert_eq!(out[GRAPH_HEADER + 11], 0.5);
    assert!(near(
        curve_from_handle(0, &p, 2, 1.0 - curve_progress(0.5, 66.6, false)),
        66.6,
        0.05
    ));

    // In the engine: no step at the end of the voice larger than the steps it makes while sustaining.
    let mut e = BassSynthEngine::new(SR);
    e.init_patch();
    e.set_param(extra_id(0, X_END), 0.5);
    e.note_on(45, 1.0);
    let (mut l, mut r) = (vec![0.0; ms(100.0)], vec![0.0; ms(100.0)]);
    e.process_block(&mut l, &mut r);
    let step = |v: &[f32]| v.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0_f32, f32::max);
    let held = step(&l);
    let vi = voice_of(&e, 45);
    e.note_off(45);
    let (mut one_l, mut one_r) = ([0.0_f32; 1], [0.0_f32; 1]);
    let mut tail = vec![l[l.len() - 1]];
    let mut amp_at_cut = None;
    for _ in 0..ms(60.0) {
        let (was, amp) = (e.voices[vi].active, e.voices[vi].envs[0].value.powi(2));
        e.process_block(&mut one_l, &mut one_r);
        tail.push(one_l[0]);
        if was && !e.voices[vi].active {
            amp_at_cut = Some(amp);
        }
    }
    let amp = amp_at_cut.expect("voice ended");
    assert!(amp < 1e-4, "amp {amp} when the voice ends");
    assert!(step(&tail) <= held, "release steps {} vs sustained {held}", step(&tail));
}

// Below -120 dB the amp lands on 0 and frees the voice; no subnormal levels on the way.
#[test]
fn slow_curved_release_ends_below_minus_120_db() {
    let p = EnvParams {
        attack_ms: 0.0,
        sustain: 1.0,
        release_ms: 32_000.0,
        rel_curve: 100.0,
        ..EnvParams::default()
    };
    let v = render(&p, SR, 10, (22.0 * SR) as usize, true);
    let end = v.iter().rposition(|&x| x != 0.0).unwrap();
    assert!(end < (12.0 * SR) as usize, "ended at {} s", end as f32 / SR);
    assert!(v[end] >= AMP_FLOOR * 0.5 && v[end + 1] == 0.0);
    assert!(v.iter().all(|x| *x == 0.0 || x.abs() >= f32::MIN_POSITIVE));
}

#[test]
fn default_note_values_never_give_zero_attack_or_release() {
    let p = EnvParams {
        bpm_sync: true,
        ..EnvParams::default()
    };
    for bpm in [20.0, 120.0, 999.0] {
        let q = p.resolved(bpm);
        assert!(
            q.attack_ms > 0.0 && q.release_ms > 0.0 && q.decay_ms > 0.0,
            "{bpm} BPM: {:?}",
            q.times_ms()
        );
    }
}

// The fast paths (linear, whole exponents, the default 66.6 table) match the power curve.
#[test]
fn precomputed_curves_match_the_power_law() {
    for c in [50.0, 66.6, 62.5, 69.81, 75.0, 87.5, 100.0, 62.0, 10.0] {
        let p = EnvParams {
            attack_ms: 0.0,
            decay_ms: 100.0,
            sustain: 0.0,
            dec_curve: c,
            ..EnvParams::default()
        };
        let v = run_env(&p, usize::MAX, ms(101.0));
        for k in [10, 25, 50, 75, 90] {
            let t = k as f32 / 100.0;
            let want = 1.0 - curve_progress(t, c, false);
            assert!(
                near(v[ms(k as f32)], want, 2e-4),
                "curve {c} at {t}: {} vs {want}",
                v[ms(k as f32)]
            );
        }
    }
}

fn macro_env_engine(mono: bool, dest: u32, amt: f32) -> BassSynthEngine {
    let mut e = BassSynthEngine::new(SR);
    e.init_patch();
    e.set_param(2, if mono { 1.0 } else { 0.0 });
    e.set_param(10, 1.0);
    e.mod_slots[0] = crate::modulation::ModSlot::to(crate::modulation::ModSource::Macro1, dest, amt, false);
    run(&mut e, ms(50.0));
    e
}

// DELAY modulation counts from note-on, poly and mono: the first sample already sees it.
#[test]
fn delay_modulation_holds_off_the_attack_from_note_on() {
    for mono in [false, true] {
        let mut e = macro_env_engine(mono, 215, 0.5); // ENV 2 DELAY + 1000 ms
        e.set_param(210, 1.0);
        e.note_on(45, 1.0);
        run(&mut e, 1);
        assert_eq!(e.voices[0].envs[1].value, 0.0, "mono {mono}: first sample delayed");
        run(&mut e, ms(995.0) - 1);
        assert_eq!(e.voices[0].envs[1].value, 0.0, "mono {mono}: still delayed at 995 ms");
        run(&mut e, ms(10.0));
        assert!(e.voices[0].envs[1].value > 0.99, "mono {mono}: attack done at 1005 ms");
    }
}

// HOLD modulation applied mid-hold moves the end of the hold either way.
#[test]
fn hold_modulation_moves_a_running_hold() {
    for (hold, amt, held) in [(100.0, 0.5, true), (1000.0, -0.5, false)] {
        let mut e = BassSynthEngine::new(SR);
        e.init_patch();
        for (id, v) in [(220, 1.0), (221, hold), (222, 10.0), (223, 0.0)] {
            e.set_param(id, v);
        }
        e.note_on(45, 1.0);
        run(&mut e, ms(10.0));
        assert_eq!(e.voices[0].envs[2].value, 1.0, "holding");
        e.mod_slots[0] = crate::modulation::ModSlot::to(crate::modulation::ModSource::Macro1, 221, amt, false);
        e.set_param(10, 1.0);
        run(&mut e, ms(200.0));
        assert_eq!(
            e.voices[0].envs[2].value == 1.0,
            held,
            "hold {hold} ms modulated by {amt}"
        );
    }
}

fn old_log(ms: f32, lo: f32, hi: f32, o: f32) -> f32 {
    let r = (hi / lo).ln();
    lo * ((((ms.max(lo) / lo).ln() / r) + o).clamp(0.0, 1.0) * r).exp()
}

fn old_end(p: &EnvParams, field: u32, reach: f32) -> f32 {
    match field {
        F_ATTACK => old_log(p.attack_ms, 0.5, 5000.0, reach),
        F_HOLD => (p.hold_ms + reach * 2000.0).clamp(0.0, 2000.0),
        F_DECAY => old_log(p.decay_ms, 5.0, 8000.0, reach),
        _ => old_log(p.release_ms, 5.0, 8000.0, reach),
    }
}

fn time_of(p: &EnvParams, field: u32) -> f32 {
    p.times_ms()[STAGE_FIELDS.iter().position(|&f| f == field).unwrap()]
}

// Matrix rows on envelope times keep the old reach: at full source they land where the old log law did.
#[test]
fn factory_env_time_rows_keep_their_old_reach() {
    let mut e = BassSynthEngine::new(SR);
    let mut rows = 0;
    for i in 0..NUM_PRESETS {
        let p = load_preset(i);
        e.apply_preset(i);
        for (n, md) in p.mods.iter().enumerate() {
            let Some((env, k)) = env_of(md.dest).filter(|&(_, k)| STAGE_FIELDS.contains(&k)) else {
                continue;
            };
            let reach = if md.bipolar { 0.5 * md.amt } else { md.amt };
            let ep = e.env_params[env];
            let slot = &e.mod_slots[n];
            let mut m = [0.0; ENV_MOD_FIELDS];
            m[k as usize] = if slot.bipolar { 0.5 * slot.amount } else { slot.amount };
            let (now, was) = (time_of(&ep.with_mod(&m), k), old_end(&ep, k, reach));
            assert!(
                (now - was).abs() <= 0.05 * was.max(1.0),
                "{} ENV {} field {k}: {now} ms vs old {was} ms",
                p.name,
                env + 1
            );
            rows += 1;
        }
    }
    assert!(rows > 0);
    let kick = (0..NUM_PRESETS).find(|&i| load_preset(i).name == "Synth Kick").unwrap();
    e.apply_preset(kick);
    e.set_param(11, 1.0);
    run(&mut e, ms(50.0));
    e.note_on(36, 1.0);
    run(&mut e, 64);
    let v = &e.voices[voice_of(&e, 36)];
    let dec = e.env_params[2].with_mod(&v.env_mod[2]).decay_ms;
    assert!(
        near(dec, 412.0, 4.0),
        "Synth Kick ENV 3 decay at full MACRO 2: {dec} ms"
    );
}

// A BSP5 bipolar macro→decay row keeps its old reach in one step, not doubled on top; other bipolar rows
// double (BSP7); Lock Matrix keeps the loaded rows.
#[test]
fn bsp5_bipolar_env_time_row_keeps_its_reach() {
    use crate::modulation::{ModSlot, ModSource};
    let mut e = BassSynthEngine::new(SR);
    e.init_patch();
    e.mod_slots[0] = ModSlot::to(ModSource::Macro1, 212, 0.3, true);
    e.mod_slots[1] = ModSlot::to(ModSource::Macro1, 202, 0.2, false);
    e.mod_slots[2] = ModSlot::to(ModSource::Macro1, 118, 0.2, true);
    let text = with_lines(
        &e.export_patch().replacen(crate::patch::PATCH_MAGIC, "BSP5", 1),
        &[(212, 350.0)],
    );
    let mut f = BassSynthEngine::new(SR);
    assert!(f.import_patch(&text));
    let ep = f.env_params[1];
    assert_eq!(ep.decay_ms, 350.0);
    let s = f.mod_slots[0];
    assert!(s.bipolar && near(s.amount, 2.0 * legacy_mod_offset(&ep, F_DECAY, 0.3), 1e-6));
    let top = ep.with_mod(&[0.0, 0.0, 0.5 * s.amount, 0.0, 0.0, 0.0, 0.0]).decay_ms;
    assert!(near(top, old_log(350.0, 5.0, 8000.0, 0.3), 2.0), "full macro: {top} ms");
    f.set_param(10, 1.0);
    run(&mut f, ms(50.0));
    f.note_on(45, 1.0);
    run(&mut f, 64);
    assert!(
        near(f.voices[0].env_mod[1][2], 0.5 * s.amount, 1e-5),
        "the matrix sweeps +amount/2 at full macro"
    );
    let uni = f.mod_slots[1].amount;
    assert!(near(
        f.env_params[0].with_mod(&[0.0, 0.0, uni, 0.0, 0.0, 0.0, 0.0]).decay_ms,
        old_log(1000.0, 5.0, 8000.0, 0.2),
        5.0
    ));
    assert!(near(f.mod_slots[2].amount, 0.4, 1e-6), "other bipolar rows double");

    let mut g = BassSynthEngine::new(SR);
    g.init_patch();
    g.mod_slots[0] = ModSlot::to(ModSource::Macro2, 222, 0.7, false);
    g.set_mod_locked(true);
    assert!(g.import_patch(&text));
    assert_eq!(
        (g.mod_slots[0].dest, g.mod_slots[0].amount),
        (222, 0.7),
        "Lock Matrix keeps the rows"
    );
}

// Old poly voices restarted from 0 on every reuse: migrated patches and presets get Voice Steal Retrigger.
#[test]
fn migrated_patches_restart_stolen_voices() {
    let mut e = BassSynthEngine::new(SR);
    e.init_patch();
    let text = e.export_patch().replacen(crate::patch::PATCH_MAGIC, "BSP5", 1);
    for mono in [false, true] {
        let mut f = BassSynthEngine::new(SR);
        assert!(f.import_patch(&with_lines(&text, &[(2, if mono { 1.0 } else { 0.0 })])));
        assert_eq!(
            f.get_param(extra_id(0, X_STEAL)),
            if mono { 0.0 } else { 1.0 },
            "mono {mono}"
        );
        if mono {
            continue;
        }
        f.set_param(2401, 2.0);
        f.set_param(200, 20.0);
        f.set_param(2410, 50.0);
        for n in [45, 47] {
            f.note_on(n, 1.0);
            run(&mut f, ms(100.0));
        }
        f.note_on(49, 1.0);
        run(&mut f, 1);
        assert!(
            f.voices[voice_of(&f, 49)].envs[0].value < 0.05,
            "stolen voice restarts from 0"
        );
    }
    for i in 0..NUM_PRESETS {
        e.apply_preset(i);
        assert_eq!(
            e.env_params.iter().all(|p| p.steal_restart),
            !e.mono_mode,
            "{}",
            load_preset(i).name
        );
    }
}

// A NaN in an old patch's envelope line keeps the factory value and never reaches the audio.
#[test]
fn nan_envelope_lines_in_old_patches_are_ignored() {
    let mut e = BassSynthEngine::new(SR);
    e.init_patch();
    let text = e.export_patch().replacen(crate::patch::PATCH_MAGIC, "BSP5", 1);
    for line in ["203=NaN", "2411=NaN", "206=NaN", "200=inf"] {
        let id = line.split('=').next().unwrap();
        let swap = |with: Option<&str>| -> String {
            text.lines()
                .filter_map(|l| {
                    if l.split('=').next() == Some(id) {
                        with.map(str::to_string)
                    } else {
                        Some(l.to_string())
                    }
                })
                .collect::<Vec<_>>()
                .join("\n")
        };
        let mut absent = BassSynthEngine::new(SR);
        assert!(absent.import_patch(&swap(None)));
        let mut f = BassSynthEngine::new(SR);
        assert!(f.import_patch(&swap(Some(line))));
        let id: u32 = id.parse().unwrap();
        assert_eq!(f.get_param(id), absent.get_param(id), "{line} reads as an absent line");
        f.note_on(45, 1.0);
        let (mut l, mut r) = (vec![0.0; ms(100.0)], vec![0.0; ms(100.0)]);
        f.process_block(&mut l, &mut r);
        f.note_off(45);
        let (mut l2, mut r2) = (vec![0.0; ms(100.0)], vec![0.0; ms(100.0)]);
        f.process_block(&mut l2, &mut r2);
        assert!(l.iter().chain(&l2).all(|x| x.is_finite()), "{line}");
        assert!(l.iter().any(|x| *x != 0.0), "{line}: still plays");
    }
}

#[test]
fn mod_ring_and_zoom_come_from_the_engine() {
    let p = EnvParams {
        attack_ms: 1000.0,
        ..EnvParams::default()
    };
    assert!(near(knob_mod_pos(1, &p, F_ATTACK, 0.0, 120.0), 0.5, 1e-5));
    assert!(near(knob_mod_pos(1, &p, F_ATTACK, 0.25, 120.0), 0.75, 1e-5));
    assert_eq!(knob_mod_pos(1, &p, F_ATTACK, 0.8, 120.0), 1.0);
    assert!(near(knob_mod_pos(1, &p, F_DELAY, 0.25, 120.0), 0.25, 1e-6));
    let b = EnvParams {
        bpm_sync: true,
        divs: [14, 0, 11, 20],
        ..EnvParams::default()
    };
    let up = knob_mod_pos(1, &b, F_ATTACK, 0.1, 120.0);
    let want = nearest_division(knob_to_ms(ms_to_knob(500.0) + 0.1), 120.0);
    assert!(near(up, want as f32 / DIV_MAX as f32, 1e-6) && want > 14);

    let auto = auto_view_ms(&p, 120.0);
    assert!(
        near(zoom_view(&p, 120.0, 0.0, 80.0), auto * 0.5, 1e-3),
        "drag up zooms in"
    );
    assert!(
        near(zoom_view(&p, 120.0, 100.0, -80.0), 200.0, 1e-3),
        "drag down zooms out"
    );
    let mut out = vec![0.0; GRAPH_LEN];
    graph(1, &p, 120.0, false, 2.0 * auto, &mut out);
    assert!(
        near(out[GRAPH_HEADER + 10], 0.5, 1e-6) && out[2] == 2.0 * auto,
        "unlocked view keeps its width"
    );
}

// Automation and MIDI see envelope times on the knob law and levels as drawn; readouts match the panel.
#[test]
fn param_meta_carries_the_envelope_taper() {
    use crate::param_meta::{format_value, from_norm, meta, to_norm, Taper};
    for env in 0..NUM_ENVS {
        for f in [F_ATTACK, F_HOLD, F_DECAY, F_RELEASE] {
            let m = meta(base_id(env) + f).unwrap();
            assert_eq!(m.taper, Taper::Time5);
            assert!(near(to_norm(m, 1000.0), 0.5, 1e-5) && near(from_norm(m, 0.25), 31.25, 1e-3));
        }
        assert_eq!(meta(base_id(env) + F_SUSTAIN).unwrap().taper, Taper::Level2);
        assert_eq!(meta(extra_id(env, X_END)).unwrap().taper, Taper::Level2);
    }
    let m = meta(203).unwrap();
    let (mut a, mut b) = (String::new(), String::new());
    assert!(format_value(m, 0.5, &mut a));
    knob_readout(0, &EnvParams::default(), F_SUSTAIN, 0.5, false, &mut b);
    assert_eq!(a, b);
    for n in [0.0, 0.3, 0.77, 1.0] {
        assert!(near(to_norm(m, from_norm(m, n)), n, 1e-5));
    }
}

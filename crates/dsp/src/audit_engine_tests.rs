use crate::audit_tests::{peak, render};
use crate::filter::{StereoSynthFilter, SynthFilterParams, SynthFilterType};
use crate::modulation::{EnvParams, EnvState, ModSlot, ModSource};
use crate::osc::OscRoute;
use crate::*;

const SR: f32 = 48_000.0;

fn run_env(p: &EnvParams, hold_samples: usize, total: usize) -> Vec<f32> {
    let mut st = EnvState::default();
    st.note_on(true);
    (0..total)
        .map(|n| {
            if n == hold_samples {
                st.note_off();
            }
            st.process(p, SR, false)
        })
        .collect()
}

fn ms(v: f32) -> usize {
    (v * 0.001 * SR) as usize
}

// Manual p.186: DEC is "the time for the run-down from the attack level to the sustain level".
#[test]
fn decay_lands_on_sustain_after_the_decay_time() {
    let p = EnvParams {
        attack_ms: 10.0,
        hold_ms: 20.0,
        decay_ms: 200.0,
        sustain: 0.4,
        release_ms: 100.0,
        ..EnvParams::default()
    };
    let out = run_env(&p, usize::MAX, ms(400.0));
    assert!((out[ms(10.0) + 2] - 1.0).abs() < 1e-3, "attack peaks after ATK");
    assert!((out[ms(29.0)] - 1.0).abs() < 1e-3, "HOLD keeps full level");
    assert!(out[ms(30.0 + 100.0)] > 0.41, "still decaying half way");
    assert!(
        (out[ms(30.0 + 200.0) + 4] - 0.4).abs() < 1e-3,
        "sustain reached at ATK+HOLD+DEC, got {}",
        out[ms(230.0) + 4]
    );
}

// Manual p.186: REL is "the time for the level to decay from the sustain level to zero".
#[test]
fn release_reaches_zero_after_the_release_time_and_frees_the_envelope() {
    let p = EnvParams {
        attack_ms: 1.0,
        decay_ms: 5.0,
        sustain: 1.0,
        release_ms: 100.0,
        ..EnvParams::default()
    };
    let mut st = EnvState::default();
    st.note_on(true);
    for _ in 0..ms(50.0) {
        st.process(&p, SR, false);
    }
    st.note_off();
    let mut tail = Vec::new();
    for _ in 0..ms(100.0) + 4 {
        tail.push(st.process(&p, SR, false));
    }
    assert!(tail[ms(50.0)] > 0.01, "audible half way through the release");
    assert_eq!(*tail.last().unwrap(), 0.0);
    assert!(!st.is_active(), "the voice is free once REL has elapsed");
}

// Manual p.186: attack, decay and release curves are separate.
#[test]
fn attack_decay_and_release_curves_are_independent() {
    let base = EnvParams {
        attack_ms: 100.0,
        hold_ms: 0.0,
        decay_ms: 100.0,
        sustain: 0.0,
        release_ms: 100.0,
        ..EnvParams::default()
    };
    let a = run_env(&base, usize::MAX, ms(200.0));
    let b = run_env(
        &EnvParams {
            atk_curve: 90.0,
            ..base
        },
        usize::MAX,
        ms(200.0),
    );
    assert!(b[ms(50.0)] > a[ms(50.0)] + 0.1, "attack curve bends the attack");
    assert!(
        (b[ms(150.0)] - a[ms(150.0)]).abs() < 1e-4,
        "attack curve leaves the decay alone"
    );
    let c = run_env(
        &EnvParams {
            dec_curve: 20.0,
            ..base
        },
        usize::MAX,
        ms(200.0),
    );
    assert!((c[ms(50.0)] - a[ms(50.0)]).abs() < 1e-4);
    assert!(c[ms(150.0)] > a[ms(150.0)] + 0.1, "decay curve bends the decay");
    let sus = EnvParams { sustain: 1.0, ..base };
    let d = run_env(&sus, ms(300.0), ms(400.0));
    let e = run_env(&EnvParams { rel_curve: 20.0, ..sus }, ms(300.0), ms(400.0));
    assert!((e[ms(150.0)] - d[ms(150.0)]).abs() < 1e-4);
    assert!(e[ms(350.0)] > d[ms(350.0)] + 0.1, "release curve bends the release");
}

fn init_engine() -> BassSynthEngine {
    let mut eng = BassSynthEngine::new(SR);
    eng.init_patch();
    eng
}

fn rms(buf: &[f32]) -> f32 {
    (buf.iter().map(|x| x * x).sum::<f32>() / buf.len().max(1) as f32).sqrt()
}

// Manual p.31/144/145: Init has only OSC A, routed to FILTER 1 which is not enabled; the rest route to Main.
#[test]
fn init_patch_matches_the_reference_init_preset() {
    let mut eng = BassSynthEngine::new(SR);
    eng.apply_preset(3);
    eng.init_patch();
    assert_eq!(eng.get_param(100), 1.0);
    for id in [120, 140, 160, 170, 180, 190, 1500, 1929, 270, 275, 280, 283] {
        assert_eq!(eng.get_param(id), 0.0, "param {id} should be off in Init");
    }
    assert_eq!(eng.get_param(119), OscRoute::Filter1 as u8 as f32);
    for id in [139, 159, 175, 2404] {
        assert_eq!(eng.get_param(id), OscRoute::MainFx as u8 as f32, "route {id}");
    }
    assert_eq!(
        eng.get_param(181),
        SynthFilterType::Ladder6 as u8 as f32,
        "Init filter type is MG Low 6 (manual p.142)"
    );
    assert!(eng.params.mod_slots.iter().all(|s| s.source == ModSource::None));
    assert_eq!(eng.get_param(2400), 0.0, "no velocity to amp until it is assigned");
    assert_eq!(eng.get_param(2), 0.0);
    let same = {
        let mut other = BassSynthEngine::new(SR);
        other.apply_preset(7);
        other.init_patch();
        other.export_patch()
    };
    assert_eq!(
        eng.export_patch(),
        same,
        "Init does not depend on the preset loaded before it"
    );
    eng.note_on(45, 0.9);
    let (l, _) = render(&mut eng, 4800);
    assert!(peak(&l) > 0.05);
}

// Manual p.214 "Create Velo->Amp Assignment": velocity only scales the amp when assigned.
#[test]
fn velocity_does_not_change_level_unless_velo_amp_is_raised() {
    let level = |vel: f32, amt: f32| {
        let mut eng = init_engine();
        eng.set_param(2400, amt);
        eng.note_on(45, vel);
        let (l, _) = render(&mut eng, 9600);
        rms(&l[4800..])
    };
    let (soft, hard) = (level(0.2, 0.0), level(1.0, 0.0));
    assert!((soft / hard - 1.0).abs() < 0.02, "soft {soft} vs hard {hard}");
    let (soft, hard) = (level(0.2, 1.0), level(1.0, 1.0));
    assert!(
        soft / hard < 0.4,
        "with VELO->AMP at 100% a soft note is quieter ({soft} vs {hard})"
    );
}

// Manual p.216: POLY sets the number of simultaneous notes.
#[test]
fn poly_count_limits_simultaneous_voices() {
    let mut eng = init_engine();
    eng.set_param(2401, 8.0);
    for n in 0..8 {
        eng.note_on(40 + n, 0.8);
    }
    render(&mut eng, 256);
    assert_eq!(eng.active_voice_count(), 8);
    eng.set_param(2401, 3.0);
    eng.all_notes_off();
    render(&mut eng, 9600);
    assert_eq!(eng.active_voice_count(), 0);
    for n in 0..6 {
        eng.note_on(40 + n, 0.8);
    }
    render(&mut eng, 256);
    assert_eq!(eng.active_voice_count(), 3);
    eng.set_param(2401, 99.0);
    assert_eq!(eng.get_param(2401), MAX_VOICES as f32);
    assert!(MAX_VOICES >= 16);
}

// Manual p.217: same-note stacking is the default, "Limit Same Note Poly to 1" is an option.
#[test]
fn same_note_stacks_unless_limited() {
    let run = |limit: f32| {
        let mut eng = init_engine();
        eng.set_param(204, 2000.0);
        eng.set_param(2402, limit);
        eng.note_on(48, 0.8);
        render(&mut eng, 256);
        eng.note_off(48);
        eng.note_on(48, 0.8);
        render(&mut eng, 256);
        eng.active_voice_count()
    };
    assert_eq!(run(0.0), 2, "the released note keeps ringing under the new one");
    assert_eq!(run(1.0), 1);
}

// Manual p.217 Voice Steal Priority table.
#[test]
fn voice_steal_priority_picks_the_documented_victim() {
    let survivors = |priority: f32| {
        let mut eng = init_engine();
        eng.set_param(2401, 3.0);
        eng.set_param(2403, priority);
        for (n, vel) in [(50u8, 0.9), (40, 0.3), (60, 0.6)] {
            eng.note_on(n, vel);
            render(&mut eng, 64);
        }
        eng.note_on(45, 0.5);
        render(&mut eng, 64);
        let mut notes = eng.active_notes();
        notes.sort();
        notes
    };
    assert_eq!(
        survivors(0.0),
        vec![40, 45, 60],
        "Newest: the earliest played note goes"
    );
    assert_eq!(
        survivors(1.0),
        vec![40, 45, 50],
        "Oldest: the most recently played note goes"
    );
    assert_eq!(survivors(2.0), vec![45, 50, 60], "Highest: the lowest note goes");
    assert_eq!(survivors(3.0), vec![40, 45, 50], "Lowest: the highest note goes");
    assert_eq!(survivors(4.0), vec![45, 50, 60], "Velocity: the softest note goes");
}

// Manual p.210: Active Voices = active voices / POLY count.
#[test]
fn active_voices_source_is_relative_to_the_poly_count() {
    let level = |poly: f32| {
        let mut eng = init_engine();
        eng.set_param(2401, poly);
        eng.set_param(118, 0.0);
        eng.params.mod_slots[0] = ModSlot::to(ModSource::ActiveVoices, 118, 1.0, false);
        eng.note_on(45, 1.0);
        let (l, _) = render(&mut eng, 9600);
        rms(&l[4800..])
    };
    let (two, eight) = (level(2.0), level(8.0));
    assert!(
        two > eight * 3.0,
        "1 of 2 voices is a larger value than 1 of 8 ({two} vs {eight})"
    );
}

// Manual p.145: SUB can be routed to Filter, Main, Direct or None like any other source.
#[test]
fn sub_follows_its_route() {
    let level = |route: OscRoute| {
        let mut eng = init_engine();
        eng.set_param(100, 0.0);
        eng.set_param(160, 1.0);
        eng.set_param(162, 0.0);
        eng.set_param(2404, route as u8 as f32);
        eng.set_param(180, 1.0);
        eng.set_param(181, SynthFilterType::SvfHp24 as u8 as f32);
        eng.set_param(182, 8000.0);
        eng.set_param(187, 0.0);
        eng.set_param(400, 0.0);
        eng.note_on(33, 1.0);
        let (l, _) = render(&mut eng, 9600);
        rms(&l[4800..])
    };
    let main = level(OscRoute::MainFx);
    assert!(main > 0.05, "Main bypasses the filters ({main})");
    assert!(
        level(OscRoute::Filter1) < main * 0.05,
        "Filter 1 high-passes the sub away"
    );
    assert!(level(OscRoute::DirectOut) > 0.05);
    assert!(level(OscRoute::None) < 1e-5);
    let mut eng = init_engine();
    eng.set_param(165, 1.0);
    assert_eq!(
        eng.get_param(2404),
        OscRoute::DirectOut as u8 as f32,
        "the old Direct Out switch still works"
    );
    eng.set_param(2404, OscRoute::MainFx as u8 as f32);
    assert_eq!(eng.get_param(165), 0.0);
}

fn filter_gain_db(kind: SynthFilterType, cutoff: f32, freq: f32) -> f32 {
    filter_gain_db_res(kind, cutoff, freq, 0.0)
}

fn filter_gain_db_res(kind: SynthFilterType, cutoff: f32, freq: f32, resonance: f32) -> f32 {
    let p = SynthFilterParams {
        enabled: true,
        kind,
        cutoff_hz: cutoff,
        resonance,
        drive: 0.0,
        fat: 0.0,
        mix: 1.0,
        keytrack: 0.0,
    };
    let mut f = StereoSynthFilter::new();
    let n = 24_000;
    let mut acc = 0.0_f32;
    for i in 0..n {
        let x = (std::f32::consts::TAU * freq * i as f32 / SR).sin() * 0.01;
        let (y, _) = f.process_sample(x, x, &p, 0.0, 0.0, 48.0, SR);
        if i >= n / 2 {
            acc += y * y;
        }
    }
    10.0 * (acc / (n / 2) as f32 / (0.01 * 0.01 * 0.5)).log10()
}

// Manual p.135-136: MG Low / Low / High come in 6, 12, 18 and 24 dB per octave; Band/Peak/Notch in 12 and 24.
#[test]
fn normal_filter_family_has_every_documented_slope() {
    for (kind, db_per_oct) in [
        (SynthFilterType::MgLow6, 6.0),
        (SynthFilterType::MgLow12, 12.0),
        (SynthFilterType::MgLow18, 18.0),
        (SynthFilterType::MgLow24, 24.0),
        (SynthFilterType::Ladder6, 6.0),
        (SynthFilterType::Ladder12, 12.0),
        (SynthFilterType::Ladder18, 18.0),
        (SynthFilterType::Ladder24, 24.0),
        (SynthFilterType::SvfLp6, 6.0),
        (SynthFilterType::SvfLp12, 12.0),
        (SynthFilterType::SvfLp18, 18.0),
        (SynthFilterType::SvfLp24, 24.0),
    ] {
        let slope = filter_gain_db(kind, 100.0, 800.0) - filter_gain_db(kind, 100.0, 1600.0);
        assert!(
            (slope - db_per_oct).abs() < 1.5,
            "{kind:?}: {slope} dB/oct, expected {db_per_oct}"
        );
    }
    for (kind, db_per_oct) in [
        (SynthFilterType::SvfHp6, 6.0),
        (SynthFilterType::SvfHp12, 12.0),
        (SynthFilterType::SvfHp18, 18.0),
        (SynthFilterType::SvfHp24, 24.0),
    ] {
        let slope = filter_gain_db(kind, 4000.0, 1000.0) - filter_gain_db(kind, 4000.0, 500.0);
        assert!(
            (slope - db_per_oct).abs() < 1.5,
            "{kind:?}: {slope} dB/oct, expected {db_per_oct}"
        );
    }
    let n12 = filter_gain_db(SynthFilterType::SvfNotch, 1000.0, 1300.0);
    let n24 = filter_gain_db(SynthFilterType::SvfNotch24, 1000.0, 1300.0);
    assert!(
        n24 < n12 - 1.0,
        "the 24 dB notch is deeper next to the centre ({n24} vs {n12})"
    );
    let p12 = filter_gain_db_res(SynthFilterType::SvfPeak, 1000.0, 1000.0, 0.6);
    let p24 = filter_gain_db_res(SynthFilterType::SvfPeak24, 1000.0, 1000.0, 0.6);
    assert!(p24 > p12 + 2.0, "the 24 dB peak is taller ({p24} vs {p12})");
    for v in 0..=27u8 {
        assert_eq!(SynthFilterType::from_u8(v) as u8, v);
    }
}

const AUDIT_VALUES: [(u32, f32); 9] = [
    (2400, 0.35),
    (2401, 5.0),
    (2402, 1.0),
    (2403, 3.0),
    (2404, 4.0),
    (2410, 12.5),
    (2414, 40.0),
    (2421, 87.5),
    (181, 23.0),
];

#[test]
fn patch_round_trips_the_audit_params() {
    let mut eng = init_engine();
    for (id, v) in AUDIT_VALUES {
        eng.set_param(id, v);
    }
    let mut other = BassSynthEngine::new(SR);
    assert!(other.import_patch(&eng.export_patch()));
    for (id, v) in AUDIT_VALUES {
        assert_eq!(other.get_param(id), v, "param {id}");
    }
}

// A patch saved before these params existed keeps the velocity response and voice reuse it was made with.
#[test]
fn patches_without_the_audit_params_keep_their_old_response() {
    let eng = BassSynthEngine::new(SR);
    let text: String = eng
        .export_patch()
        .lines()
        .filter(|l| !l.starts_with("24") && !l.starts_with("2305"))
        .map(|l| format!("{l}\n"))
        .collect();
    let mut other = init_engine();
    assert!(other.import_patch(&text));
    assert_eq!(other.get_param(2400), LEGACY_VELO_AMP);
    assert_eq!(other.get_param(2402), 1.0);
    assert_eq!(
        other.get_param(2404),
        if other.get_param(165) >= 0.5 { 4.0 } else { 0.0 }
    );
}

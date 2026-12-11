//! Pins the numbers of the dynamic EQ research notes (ticket #71): analyser resolution in the bass, Remove
//! resonances on harmonic input, aliasing of SATURATION and ANALOG, auto EQ readiness, keyed SEPARATE, the
//! Logarithmic transfer law and the Auto (opto) release.

use super::auto_eq::{bin_freq, AutoEqAnalyzer, LOW_SPLIT_HZ, LO_FRAME, SPEC_BINS};
use super::detector::{map_level_to_dynamic_gain, TransferShape, TRANSFER_RANGE_DB};
use super::filters::{design_biquad, BiquadState, EqFilterType};
use super::*;
use crate::math::{fft_in_place, Rng};
use std::f32::consts::{PI, TAU};

const Z: [f32; NUM_EQ_BANDS] = [0.0; NUM_EQ_BANDS];

fn quiet_eq(sr: f32) -> DynamicEq {
    let mut eq = DynamicEq::new(sr);
    eq.params.hp_enabled = false;
    eq.params.safety_limiter = false;
    for b in &mut eq.params.bands {
        b.enabled = false;
        b.gain_db = 0.0;
        b.dynamics.dynamic_gain_db = 0.0;
    }
    eq.refresh_eq_curves();
    eq
}

/// Band-limited saw at `f0`, peak about 0.5.
fn saw(f0: f32, sr: f32, n: usize) -> f32 {
    let t = n as f32 / sr;
    let mut x = 0.0;
    let mut k = 1;
    while (k as f32) * f0 < 0.45 * sr {
        x += (TAU * f0 * k as f32 * t).sin() / k as f32;
        k += 1;
    }
    x * 0.5 * 2.0 / PI
}

/// Raw input spectrum of `sig` after `secs` seconds (no display smoothing).
fn input_spectrum(sr: f32, secs: f32, sig: impl Fn(usize) -> f32) -> [f32; SPEC_BINS] {
    let mut a = AutoEqAnalyzer::new(sr);
    a.smoothness_pct = 0.0;
    for n in 0..(secs * sr) as usize {
        a.push_input(sig(n));
    }
    a.input_db
}

fn peak_bin(spec: &[f32; SPEC_BINS]) -> usize {
    (0..SPEC_BINS).max_by(|&a, &b| spec[a].total_cmp(&spec[b])).unwrap()
}

fn nearest_bin(f: f32) -> usize {
    (0..SPEC_BINS)
        .min_by(|&a, &b| (bin_freq(a) / f).ln().abs().total_cmp(&(bin_freq(b) / f).ln().abs()))
        .unwrap()
}

fn cents(a: f32, b: f32) -> f32 {
    1200.0 * (a / b).log2()
}

#[test]
fn e1_reads_within_50_cents() {
    for sr in [48_000.0, 44_100.0] {
        let spec = input_spectrum(sr, 1.0, |n| 0.5 * (TAU * 41.2 * n as f32 / sr).sin());
        let f = bin_freq(peak_bin(&spec));
        assert!(cents(f, 41.2).abs() <= 50.0, "{sr} Hz: E1 reads {f} Hz");
    }
}

#[test]
fn sines_from_30_hz_to_1_khz_peak_within_one_display_bin() {
    for sr in [48_000.0, 44_100.0] {
        let mut f = 30.0_f32;
        while f <= 1000.0 {
            let spec = input_spectrum(sr, 0.6, |n| 0.5 * (TAU * f * n as f32 / sr).sin());
            let (got, want) = (peak_bin(&spec), nearest_bin(f));
            assert!(
                got.abs_diff(want) <= 1,
                "{sr} Hz: {f} Hz sine peaks at {} Hz",
                bin_freq(got)
            );
            f *= 1.13;
        }
    }
}

#[test]
fn a_bass_saw_keeps_its_fundamental_and_octave_apart() {
    for sr in [48_000.0, 44_100.0] {
        for f0 in [41.2, 55.0, 82.4] {
            let spec = input_spectrum(sr, 1.0, |n| saw(f0, sr, n));
            let (k1, k2) = (nearest_bin(f0), nearest_bin(2.0 * f0));
            let p1 = spec[k1 - 1..=k1 + 1].iter().fold(-96.0_f32, |m, &v| m.max(v));
            let p2 = spec[k2 - 1..=k2 + 1].iter().fold(-96.0_f32, |m, &v| m.max(v));
            let dip = spec[k1..=k2].iter().fold(6.0_f32, |m, &v| m.min(v));
            assert!(
                p1.min(p2) - dip >= 20.0,
                "{sr} Hz, saw at {f0} Hz: f0 {p1} dB, 2f0 {p2} dB, dip {dip} dB"
            );
        }
    }
}

fn analysed(sr: f32, pitch: f32, sig: impl Fn(usize) -> f32) -> AutoEqAnalyzer {
    let mut a = AutoEqAnalyzer::new(sr);
    a.start_analyze_target(true);
    for n in 0..(1.5 * sr) as usize {
        a.push_input(sig(n));
    }
    a.start_analyze_target(false);
    a.note_pitch_hz = Some(pitch);
    a
}

#[test]
fn remove_resonances_leaves_a_clean_saw_alone() {
    let sr = 48_000.0;
    for f0 in [41.2, 55.0, 82.4, 110.0] {
        let bands = analysed(sr, f0, |n| saw(f0, sr, n)).solve_remove_resonances();
        let at: Vec<f32> = bands.iter().map(|b| b.freq_hz).collect();
        assert!(at.is_empty(), "saw at {f0} Hz: notches at {at:?}");
    }
}

#[test]
fn remove_resonances_finds_a_ringing_band_on_a_saw() {
    let sr = 48_000.0;
    for f0 in [55.0, 110.0] {
        let ring = design_biquad(EqFilterType::BandPass, 300.0, 8.0, 0.0, sr);
        let mut st = BiquadState::default();
        let mut rng = Rng::new(5);
        let noise: Vec<f32> = (0..(1.5 * sr) as usize)
            .map(|_| st.process(rng.next_bipolar(), &ring) * 0.5)
            .collect();
        let bands = analysed(sr, f0, |n| saw(f0, sr, n) + noise[n]).solve_remove_resonances();
        assert_eq!(bands.len(), 1, "saw at {f0} Hz: {bands:?}");
        let k = nearest_bin(bands[0].freq_hz);
        assert!(
            k.abs_diff(nearest_bin(300.0)) <= 1,
            "saw at {f0} Hz: band at {} Hz",
            bands[0].freq_hz
        );
    }
}

/// Worst component below 16 kHz that is not a harmonic of `f`, in dB re the fundamental.
fn worst_alias_db(out: &[f32], f: f32, sr: f32) -> f32 {
    let n = out.len();
    let mut re: Vec<f32> = out
        .iter()
        .enumerate()
        .map(|(i, &x)| {
            let p = TAU * i as f32 / n as f32;
            let w = 0.35875 - 0.48829 * p.cos() + 0.14128 * (2.0 * p).cos() - 0.01168 * (3.0 * p).cos();
            x * w
        })
        .collect();
    let mut im = vec![0.0; n];
    fft_in_place(&mut re, &mut im, false);
    let mag = |k: usize| (re[k] * re[k] + im[k] * im[k]).sqrt();
    let df = sr / n as f32;
    let fund = mag((f / df).round() as usize);
    let mut worst = 0.0_f32;
    for k in 1..(16_000.0 / df) as usize {
        let fk = k as f32 * df;
        let near_harmonic = (fk / f).round() >= 1.0 && (fk - (fk / f).round() * f).abs() < 10.0 * df;
        if fk > 20.0 && !near_harmonic {
            worst = worst.max(mag(k));
        }
    }
    20.0 * (worst / fund).log10()
}

/// Worst alias of a sine at `f`, -6 dBFS, through `eq`.
fn alias_through(eq: &mut DynamicEq, f: f32, sr: f32) -> f32 {
    let mut out = Vec::new();
    for n in 0..(8192 + 16_384) {
        let x = 0.5 * (std::f64::consts::TAU * f as f64 * n as f64 / sr as f64).sin() as f32;
        let (l, _) = eq.process_sample(x, x, 55.0, 0.0, &Z, &Z, &Z);
        if n >= 8192 {
            out.push(l);
        }
    }
    worst_alias_db(&out, f, sr)
}

#[test]
fn full_saturation_aliases_below_minus_80_db() {
    let sr = 48_000.0;
    let mut eq = quiet_eq(sr);
    eq.params.soft_saturation = 1.0;
    eq.refresh_eq_curves();
    let a = alias_through(&mut eq, 3170.0, sr);
    assert!(a <= -80.0, "worst alias {a} dB");
}

#[test]
fn full_analog_aliases_below_minus_80_db() {
    let sr = 48_000.0;
    let mut eq = quiet_eq(sr);
    eq.params.analog = 1.0;
    let b = &mut eq.params.bands[2];
    b.enabled = true;
    b.freq_hz = 7100.0;
    b.gain_db = 12.0;
    eq.refresh_eq_curves();
    let a = alias_through(&mut eq, 7100.0, sr);
    assert!(a <= -80.0, "worst alias {a} dB");
}

fn with_target(eq: &mut DynamicEq) {
    eq.analyzer.start_analyze_target(true);
    for n in 0..48_000 {
        let x = saw(65.4, 48_000.0, n);
        eq.process_sample(x, x, 65.4, 0.0, &Z, &Z, &Z);
    }
    eq.analyzer.start_analyze_target(false);
}

#[test]
fn auto_eq_actions_that_are_not_ready_change_nothing() {
    let mut eq = quiet_eq(48_000.0);
    assert!(eq.analyzer.source_has_data && !eq.analyzer.target_has_data);
    assert!(!eq.auto_eq_ready(AUTO_EQUALIZE) && !eq.auto_eq_ready(AUTO_SEPARATE));
    assert!(eq.auto_eq_ready(AUTO_REMOVE_RESONANCES));
    let before: Vec<bool> = eq.params.bands.iter().map(|b| b.enabled).collect();
    assert!(!eq.trigger_auto_eq(AUTO_EQUALIZE));
    assert!(!eq.trigger_auto_eq(AUTO_SEPARATE));
    assert_eq!(before, eq.params.bands.iter().map(|b| b.enabled).collect::<Vec<_>>());

    with_target(&mut eq);
    assert!(eq.auto_eq_ready(AUTO_EQUALIZE));
    assert!(
        !eq.auto_eq_ready(AUTO_SEPARATE),
        "SEPARATE needs a key for the competing source"
    );
    assert!(!eq.trigger_auto_eq(AUTO_SEPARATE));
    assert_eq!(before, eq.params.bands.iter().map(|b| b.enabled).collect::<Vec<_>>());
    eq.sc_src[6] = 9;
    assert!(eq.auto_eq_ready(AUTO_SEPARATE));
    assert!(eq.trigger_auto_eq(AUTO_EQUALIZE));
}

#[test]
fn equalize_clears_the_detector_state_separate_left_behind() {
    let mut eq = quiet_eq(48_000.0);
    with_target(&mut eq);
    eq.sc_src[6] = 9;
    assert!(eq.trigger_auto_eq(AUTO_SEPARATE));
    assert_eq!(eq.separate_key(), 9);
    assert!(eq
        .params
        .bands
        .iter()
        .any(|b| b.dynamics.shape == TransferShape::Logarithmic));

    assert!(eq.trigger_auto_eq(AUTO_EQUALIZE));
    assert_eq!(eq.separate_key(), 0, "EQUALIZE must not keep the competing-source key");
    assert!(
        eq.params
            .bands
            .iter()
            .all(|b| b.dynamics.shape != TransferShape::Logarithmic),
        "EQUALIZE must not keep SEPARATE's transfer shape"
    );
}

#[test]
fn bands_the_solver_leaves_unused_lose_their_sidechain_key() {
    let mut eq = quiet_eq(48_000.0);
    with_target(&mut eq);
    eq.analyzer.max_bands = 1;
    for i in 0..NUM_EQ_BANDS {
        eq.sc_src[i] = 9;
        eq.sc_level[i] = true;
    }
    assert!(eq.trigger_auto_eq(AUTO_EQUALIZE));
    let unused: Vec<usize> = (0..NUM_EQ_BANDS).filter(|&i| !eq.params.bands[i].enabled).collect();
    assert!(!unused.is_empty(), "one solved band leaves the rest unused");
    for i in unused {
        assert_eq!(eq.sc_src[i], 0, "band {i} keeps a stale key");
        assert!(!eq.sc_level[i], "band {i} keeps a stale sidechain level flag");
    }
}

#[test]
fn a_short_reference_clip_does_not_read_its_bass_too_quiet() {
    let sr = 48_000.0;
    let span = 16 * LO_FRAME;
    let sig = |n: usize| saw(80.0, sr, n);
    let short_pcm: Vec<f32> = (0..span + 128).map(sig).collect();
    let long_pcm: Vec<f32> = (0..4 * span).map(sig).collect();
    let mut short = AutoEqAnalyzer::new(sr);
    short.analyze_external_source_pcm(&short_pcm);
    let mut long = AutoEqAnalyzer::new(sr);
    long.analyze_external_source_pcm(&long_pcm);
    assert!(short.source_has_data && long.source_has_data);
    let split = (0..SPEC_BINS).find(|&i| bin_freq(i) >= LOW_SPLIT_HZ).unwrap();
    for i in 0..split {
        assert!(
            long.source_db[i] - short.source_db[i] < 6.0,
            "low bin {i}: short {} vs long {}",
            short.source_db[i],
            long.source_db[i]
        );
    }
}

#[test]
fn separate_cuts_only_while_the_competing_source_plays() {
    let sr = 48_000.0;
    let mut eq = quiet_eq(sr);
    with_target(&mut eq);
    eq.analyzer.load_source_profile(4);
    eq.sc_src[0] = 9;
    assert!(eq.trigger_auto_eq(AUTO_SEPARATE));
    let cut: Vec<usize> = (0..NUM_EQ_BANDS).filter(|&i| eq.params.bands[i].enabled).collect();
    assert!(!cut.is_empty());
    for &i in &cut {
        let b = &eq.params.bands[i];
        assert_eq!(b.gain_db, 0.0, "band {i} has a static cut");
        assert!(
            b.dynamics.dynamic_gain_db < -1.0,
            "band {i}: {}",
            b.dynamics.dynamic_gain_db
        );
        assert_eq!(eq.sc_src[i], 9, "band {i} is not keyed by the competing source");
    }
    for k in 0..NUM_EQ_BANDS {
        eq.sc_key[k] = [0.0, 0.0];
    }
    let run = |eq: &mut DynamicEq, key: bool, secs: f32| {
        for n in 0..(secs * sr) as usize {
            let x = saw(65.4, sr, n);
            for &i in &cut {
                let s = if key {
                    0.5 * (TAU * eq.params.bands[i].freq_hz * n as f32 / sr).sin()
                } else {
                    0.0
                };
                eq.sc_key[i] = [s, s];
            }
            eq.process_sample(x, x, 65.4, 0.0, &Z, &Z, &Z);
        }
    };
    run(&mut eq, false, 0.5);
    for &i in &cut {
        assert!(
            eq.band_dyn_gain_db[i].abs() < 0.05,
            "band {i} cuts {} dB with no source",
            eq.band_dyn_gain_db[i]
        );
    }
    run(&mut eq, true, 0.5);
    for &i in &cut {
        let full = eq.params.bands[i].dynamics.dynamic_gain_db;
        assert!(
            eq.band_dyn_gain_db[i] < 0.5 * full,
            "band {i}: {} dB of {full} dB while the source plays",
            eq.band_dyn_gain_db[i]
        );
    }
    run(&mut eq, false, 5.0);
    for &i in &cut {
        assert!(
            eq.band_dyn_gain_db[i].abs() < 0.05,
            "band {i} still cuts {} dB",
            eq.band_dyn_gain_db[i]
        );
    }
}

#[test]
fn logarithmic_is_db_linear_with_a_slope_independent_of_the_threshold() {
    let log = TransferShape::Logarithmic;
    for thr in [-60.0, -48.0, -24.0, -12.0, 0.0] {
        let g = |over: f32| map_level_to_dynamic_gain(thr + over, thr, -12.0, log);
        assert!(g(-1.0).abs() < 1e-6, "{thr}: below the threshold");
        for over in [3.0, 6.0, 12.0, 18.0] {
            let want = -12.0 * over / TRANSFER_RANGE_DB;
            assert!(
                (g(over) - want).abs() < 1e-4,
                "{thr} +{over} dB: {} want {want}",
                g(over)
            );
        }
        assert!((g(TRANSFER_RANGE_DB) + 12.0).abs() < 1e-4 && (g(40.0) + 12.0).abs() < 1e-4);
    }
    // The notes' example: threshold -24 dB, Dynamic Gain -12 dB, detector at -12 dBFS.
    assert!((map_level_to_dynamic_gain(-12.0, -24.0, -12.0, log) + 6.0).abs() < 1e-4);
    // A bass 24 dB over a -48 dB threshold gets the whole Dynamic Gain without reaching 0 dBFS.
    assert!((map_level_to_dynamic_gain(-24.0, -48.0, -12.0, log) + 12.0).abs() < 1e-4);
}

/// Time for the band's dynamic gain to recover from 90 % to 10 % of its value after a burst of `burst_s`.
fn auto_release_s(burst_s: f32) -> f32 {
    let sr = 48_000.0;
    let mut eq = quiet_eq(sr);
    let b = &mut eq.params.bands[1];
    b.enabled = true;
    b.freq_hz = 200.0;
    b.dynamics.dynamic_gain_db = -12.0;
    b.dynamics.threshold_db = -40.0;
    b.dynamics.attack_ms = 0.0;
    b.dynamics.release_ms = 0.0;
    b.dynamics.rms_ms = 0.0;
    eq.refresh_eq_curves();
    let tone = |n: usize| 0.5 * (TAU * 200.0 * n as f32 / sr).sin();
    for n in 0..(burst_s * sr) as usize {
        eq.process_sample(tone(n), tone(n), 55.0, 0.0, &Z, &Z, &Z);
    }
    let g0 = eq.band_dyn_gain_db[1];
    let (mut t90, mut t10) = (None, None);
    for n in 0..(4.0 * sr) as usize {
        eq.process_sample(0.0, 0.0, 55.0, 0.0, &Z, &Z, &Z);
        let g = eq.band_dyn_gain_db[1];
        if t90.is_none() && g > 0.9 * g0 {
            t90 = Some(n);
        }
        if t10.is_none() && g > 0.1 * g0 {
            t10 = Some(n);
            break;
        }
    }
    (t10.unwrap_or(usize::MAX) - t90.unwrap_or(0)) as f32 / sr
}

#[test]
fn auto_release_lengthens_with_how_long_the_band_worked() {
    let short = auto_release_s(0.05);
    let long = auto_release_s(3.0);
    assert!(short < 0.3, "after a 50 ms burst: {short} s");
    assert!(long > 3.0 * short, "after 3 s: {long} s, after 50 ms: {short} s");
}

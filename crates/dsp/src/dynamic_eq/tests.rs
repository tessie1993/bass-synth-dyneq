use super::auto_eq::SPEC_BINS;
use super::detector::{map_level_to_dynamic_gain, TransferShape};
use super::filters::{design_edge_filter, EqFilterType};
use super::*;
use crate::math::{norm_to_freq, Rng};

const SR: f32 = 48_000.0;

fn quiet_eq() -> DynamicEq {
    let mut eq = DynamicEq::new(SR);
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

const Z: [f32; NUM_EQ_BANDS] = [0.0; NUM_EQ_BANDS];

#[test]
fn edge_filters_are_butterworth_at_every_slope() {
    for slope in [6, 12, 18, 24, 30, 36, 42, 48, 72, 96, 120] {
        for is_hp in [true, false] {
            let cas = design_edge_filter(is_hp, 1000.0, slope, SR);
            let at_fc = cas.mag_db(1000.0, SR);
            assert!(
                (at_fc + 3.01).abs() < 0.1,
                "{slope} dB/oct hp={is_hp}: {at_fc} dB at cutoff"
            );
            let worst = (0..400)
                .map(|i| cas.mag_db(20.0 * 1000f32.powf(i as f32 / 399.0), SR))
                .fold(f32::MIN, f32::max);
            assert!(worst < 0.01, "{slope} dB/oct hp={is_hp} peaks at {worst} dB");
        }
    }
}

fn pitch_tracked_eq() -> DynamicEq {
    let mut eq = quiet_eq();
    eq.params.bands[1].enabled = true;
    eq.params.bands[1].freq_hz = 1000.0;
    eq.params.bands[1].gain_db = 12.0;
    eq.params.mods[0] = EqModulatorParams {
        enabled: true,
        mode: EqModMode::PitchTrack,
        target_band: 1,
        target_param: EqModTarget::BandFreq,
        rate_hz: 1.0,
        depth: 1.0,
        pitch_offset_st: 0.0,
    };
    eq.params.bands[3].enabled = true;
    eq.params.bands[3].gain_db = 6.0;
    eq.params.mods[1] = EqModulatorParams {
        enabled: true,
        mode: EqModMode::Lfo,
        target_band: 3,
        target_param: EqModTarget::BandGain,
        rate_hz: 5.0,
        depth: 0.5,
        pitch_offset_st: 0.0,
    };
    eq.refresh_eq_curves();
    eq
}

#[test]
fn refreshing_curves_keeps_the_running_control_state() {
    let mut off = [0.0_f32; NUM_EQ_BANDS];
    off[3] = 4.0;
    let run = |refresh: bool| {
        let mut eq = pitch_tracked_eq();
        let mut rng = Rng::new(7);
        let mut out = Vec::new();
        for n in 0..4800 {
            if refresh && n % 7 == 3 {
                eq.refresh_eq_curves();
            }
            let x = rng.next_bipolar() * 0.2;
            out.push(eq.process_sample(x, x, 220.0, 0.0, &Z, &off, &Z).0);
        }
        (out, eq.band_eff_freq_hz[1])
    };
    let (plain, f_plain) = run(false);
    let (touched, f_touched) = run(true);
    assert!(
        (f_plain - 220.0).abs() < 1.0 && (f_touched - 220.0).abs() < 1.0,
        "{f_plain} {f_touched}"
    );
    let worst = plain
        .iter()
        .zip(&touched)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f32, f32::max);
    assert!(worst < 1e-6, "refresh changed the output by {worst}");
}

#[test]
fn level_keys_are_not_mid_side_encoded() {
    let mut eq = quiet_eq();
    eq.params.ms_mode = true;
    let b = &mut eq.params.bands[0];
    b.enabled = true;
    b.filter_type = EqFilterType::Peak;
    b.freq_hz = 500.0;
    b.dynamics.dynamic_gain_db = -12.0;
    b.dynamics.threshold_db = -40.0;
    b.dynamics.link_channels = 0.0;
    eq.sc_src[0] = 1;
    eq.sc_level[0] = true;
    eq.sc_key[0] = [0.5, 0.5];
    eq.refresh_eq_curves();
    for _ in 0..9600 {
        eq.process_sample(0.1, 0.05, 55.0, 0.0, &Z, &Z, &Z);
    }
    let rt = &eq.bands[0];
    assert!(rt.smoothed_dyn_l < -3.0, "mid detector: {}", rt.smoothed_dyn_l);
    assert!(
        (rt.smoothed_dyn_r - rt.smoothed_dyn_l).abs() < 0.1,
        "side detector: {} vs {}",
        rt.smoothed_dyn_r,
        rt.smoothed_dyn_l
    );
}

fn bin_of(f: f32) -> usize {
    (0..SPEC_BINS)
        .min_by(|&a, &b| {
            let fa = (norm_to_freq(a as f32 / (SPEC_BINS - 1) as f32) / f).ln().abs();
            let fb = (norm_to_freq(b as f32 / (SPEC_BINS - 1) as f32) / f).ln().abs();
            fa.partial_cmp(&fb).unwrap()
        })
        .unwrap()
}

#[test]
fn summary_curves_follow_each_band_channel() {
    let mut eq = quiet_eq();
    let b = &mut eq.params.bands[2];
    b.enabled = true;
    b.freq_hz = 1000.0;
    b.gain_db = 9.0;
    b.channel = BandChannel::RightOrSide;
    let b = &mut eq.params.bands[4];
    b.enabled = true;
    b.freq_hz = 4000.0;
    b.gain_db = -6.0;
    b.channel = BandChannel::Both;
    eq.refresh_eq_curves();
    let (k1, k4) = (bin_of(1000.0), bin_of(4000.0));
    assert!(
        eq.static_curve_db[k1].abs() < 0.5,
        "L/M curve at 1 kHz: {}",
        eq.static_curve_db[k1]
    );
    assert!(
        eq.dynamic_curve_db[k1].abs() < 0.5,
        "L/M live curve at 1 kHz: {}",
        eq.dynamic_curve_db[k1]
    );
    assert!(eq.curve_rs_db[k1] > 8.0, "R/S curve at 1 kHz: {}", eq.curve_rs_db[k1]);
    assert!(
        eq.curve_rs_db[SPEC_BINS + k1] > 8.0,
        "R/S live curve at 1 kHz: {}",
        eq.curve_rs_db[SPEC_BINS + k1]
    );
    assert!(eq.static_curve_db[k4] < -5.0 && eq.curve_rs_db[k4] < -5.0);
}

struct Spectra {
    out: [f32; SPEC_BINS],
    input: [f32; SPEC_BINS],
    target: [f32; SPEC_BINS],
}

fn noise_spectra(eq: &mut DynamicEq) -> Spectra {
    eq.analyzer.start_analyze_target(true);
    let mut rng = Rng::new(11);
    for _ in 0..48_000 {
        let x = rng.next_bipolar() * 0.25;
        eq.process_sample(x, x, 55.0, 0.0, &Z, &Z, &Z);
    }
    Spectra {
        out: eq.analyzer.live_db,
        input: eq.analyzer.input_db,
        target: eq.analyzer.target_db,
    }
}

#[test]
fn display_shows_the_output_while_auto_eq_analyses_the_input() {
    let (k1, k4) = (bin_of(1000.0), bin_of(4000.0));
    let flat = noise_spectra(&mut quiet_eq());

    let mut boosted = quiet_eq();
    boosted.params.bands[2].enabled = true;
    boosted.params.bands[2].freq_hz = 1000.0;
    boosted.params.bands[2].gain_db = 12.0;
    boosted.refresh_eq_curves();
    let b = noise_spectra(&mut boosted);
    assert!(
        b.out[k1] - flat.out[k1] > 8.0,
        "display shows the boost: {} -> {}",
        flat.out[k1],
        b.out[k1]
    );
    assert!(
        (b.input[k1] - flat.input[k1]).abs() < 2.0,
        "boost leaks into the input analysis: {} -> {}",
        flat.input[k1],
        b.input[k1]
    );
    assert!(
        (b.target[k1] - flat.target[k1]).abs() < 2.0,
        "boost leaks into the target: {} -> {}",
        flat.target[k1],
        b.target[k1]
    );

    let mut listening = quiet_eq();
    listening.params.auto_listen_active = true;
    listening.params.auto_listen_freq_hz = 1000.0;
    listening.params.auto_listen_q = 8.0;
    listening.refresh_eq_curves();
    let l = noise_spectra(&mut listening);
    assert!(
        flat.out[k4] - l.out[k4] > 8.0,
        "display shows the auditioned band: {} -> {}",
        flat.out[k4],
        l.out[k4]
    );
    assert!(
        (l.input[k4] - flat.input[k4]).abs() < 2.0,
        "auto-listen leaks into the input analysis: {} -> {}",
        flat.input[k4],
        l.input[k4]
    );
    assert!(
        (l.target[k4] - flat.target[k4]).abs() < 2.0,
        "auto-listen leaks into the target: {} -> {}",
        flat.target[k4],
        l.target[k4]
    );
}

#[test]
fn linear_and_squared_shapes_stay_proportional_at_a_0_db_threshold() {
    for shape in [TransferShape::Linear, TransferShape::Squared] {
        let just_over = map_level_to_dynamic_gain(0.5, 0.0, -12.0, shape);
        assert!(
            just_over > -3.0,
            "{shape:?}: 0.5 dB over a 0 dB threshold gives {just_over}"
        );
        let well_over = map_level_to_dynamic_gain(9.0, 0.0, -12.0, shape);
        assert!(
            well_over < just_over - 3.0,
            "{shape:?}: deeper overs act more: {just_over} {well_over}"
        );
        let near = map_level_to_dynamic_gain(0.5, -0.01, -12.0, shape);
        assert!(
            (near - just_over).abs() < 0.5,
            "{shape:?}: continuous in the threshold: {near} {just_over}"
        );
        let typical = map_level_to_dynamic_gain(-6.0, -24.0, -12.0, shape);
        let lin = |db: f32| crate::math::db_to_lin(db);
        let p = if shape == TransferShape::Linear { 1.0 } else { 0.5 };
        let expect = -12.0 * (lin(-6.0).powf(p) - lin(-24.0).powf(p)) / (1.0 - lin(-24.0).powf(p));
        assert!(
            (typical - expect).abs() < 1e-3,
            "{shape:?}: thresholds below -12 dB keep their curve: {typical} {expect}"
        );
    }
}

#[test]
fn pitch_track_drives_gain_targets_by_distance_from_the_band() {
    let gain_at = |pitch: f32| {
        let mut eq = quiet_eq();
        eq.params.bands[1].enabled = true;
        eq.params.bands[1].freq_hz = 220.0;
        eq.params.mods[0] = EqModulatorParams {
            enabled: true,
            mode: EqModMode::PitchTrack,
            target_band: 1,
            target_param: EqModTarget::BandGain,
            rate_hz: 1.0,
            depth: 1.0,
            pitch_offset_st: 0.0,
        };
        eq.process_sample(0.0, 0.0, pitch, 0.0, &Z, &Z, &Z);
        (eq.bands[1].effective_gain, eq.band_eff_freq_hz[1])
    };
    let (g0, f0) = gain_at(220.0);
    let (g1, f1) = gain_at(440.0);
    let (g2, _) = gain_at(110.0);
    assert!(g0.abs() < 1e-3, "on the band: {g0}");
    assert!((g1 - 9.0).abs() < 0.1, "an octave above: {g1}");
    assert!((g2 + 9.0).abs() < 0.1, "an octave below: {g2}");
    assert!(
        (f0 - 220.0).abs() < 0.5 && (f1 - 220.0).abs() < 0.5,
        "frequency stays put: {f0} {f1}"
    );
}

#[test]
fn sidechain_listen_plays_the_detector_with_dynamics_off() {
    let mut eq = quiet_eq();
    let b = &mut eq.params.bands[0];
    b.enabled = true;
    b.freq_hz = 1000.0;
    b.dynamics.enabled = false;
    eq.sc_listen = 1;
    eq.refresh_eq_curves();
    let mut rng = Rng::new(3);
    let mut peak = 0.0_f32;
    for _ in 0..4800 {
        let x = rng.next_bipolar() * 0.3;
        let (l, _) = eq.process_sample(x, x, 55.0, 0.0, &Z, &Z, &Z);
        peak = peak.max(l.abs());
    }
    assert!(peak > 0.02, "listen is silent: {peak}");
}

/// The cache refreshed lazily inside the follower must match one refreshed eagerly by the
/// control tick (`update_filters`) bit for bit, across randomized dynamics params.
#[test]
fn detector_coefficients_refresh_lazily_to_the_same_values_as_the_control_tick() {
    use super::detector::{BandDetector, BandDynamicsParams, DetectorMode};

    let mut rng = Rng::new(0xC0FF_EE01);
    let mut lazy = BandDetector::new();
    let mut ticked = BandDetector::new();
    lazy.reset();
    ticked.reset();

    for block in 0..64 {
        let mut p = BandDynamicsParams::default();
        // Entire-spectrum mode keeps the pre-filter out of the comparison so only the
        // follower's cached coefficients are exercised.
        p.mode = DetectorMode::EntireSpectrum;
        p.bp_enabled = false;
        p.detector_delay_ms = 0.0;
        p.rms_ms = if block % 4 == 0 { 0.0 } else { rng.next_f32() * 100.0 };
        p.peak_hold_ms = rng.next_f32() * 200.0;
        p.attack_ms = if block % 3 == 0 { 0.0 } else { rng.next_f32() * 500.0 };
        p.release_ms = if block % 3 == 1 { 0.0 } else { rng.next_f32() * 2000.0 };
        p.level_gain_db = rng.next_bipolar() * 24.0;
        p.transient_mix = rng.next_f32();
        p.threshold_db = -60.0 + rng.next_f32() * 60.0;
        p.dynamic_gain_db = -24.0 + rng.next_f32() * 48.0;
        p.link_channels = rng.next_f32();
        p.shape = TransferShape::from_u8((rng.next_u32() % 3) as u8);

        // Eager path: the control tick refreshes the cache before the block is rendered.
        ticked.update_filters(EqFilterType::Peak, 1000.0, 1.0, &p, SR);
        for _ in 0..37 {
            let x = rng.next_bipolar() * 0.5;
            let y = rng.next_bipolar() * 0.5;
            let a = lazy.process_sample(x, y, &p, SR);
            let b = ticked.process_sample(x, y, &p, SR);
            assert_eq!(a.0.to_bits(), b.0.to_bits(), "left differs in block {block}");
            assert_eq!(a.1.to_bits(), b.1.to_bits(), "right differs in block {block}");
        }
    }
}

fn bass_note_target(eq: &mut DynamicEq) {
    let f0 = 65.4_f32;
    eq.analyzer.start_analyze_target(true);
    for n in 0..72_000 {
        let t = n as f32 / SR;
        let mut x = 0.0;
        for h in 1..=10 {
            x += (std::f32::consts::TAU * f0 * h as f32 * t).sin() * 0.4 / (h as f32).powf(1.6);
        }
        eq.process_sample(x, x, f0, 0.0, &Z, &Z, &Z);
    }
    eq.analyzer.start_analyze_target(false);
}

#[test]
fn equalize_keeps_a_bass_fundamental_and_leaves_empty_bands_alone() {
    for profile in 0..5 {
        let mut eq = quiet_eq();
        bass_note_target(&mut eq);
        eq.analyzer.load_source_profile(profile);
        eq.trigger_auto_eq(0);
        let fund = eq.static_curve_db[bin_of(65.4)];
        assert!(fund > -6.0, "profile {profile}: fundamental cut by {fund} dB");
        for f in [3000.0, 6000.0, 12_000.0] {
            let g = eq.static_curve_db[bin_of(f)];
            assert!(
                g < 3.0,
                "profile {profile}: {f} Hz holds no content but is boosted {g} dB"
            );
        }
    }
}

#[test]
fn equalize_lifts_weak_bands_of_the_input_only_a_little() {
    for profile in 0..5 {
        let mut eq = quiet_eq();
        bass_note_target(&mut eq);
        eq.analyzer.load_source_profile(profile);
        eq.trigger_auto_eq(0);
        let t = eq.analyzer.target_db;
        let peak = t.iter().fold(-96.0_f32, |m, &v| m.max(v));
        for i in 0..SPEC_BINS {
            if t[i] < peak - 24.0 {
                let g = eq.static_curve_db[i];
                assert!(
                    g < 8.0,
                    "profile {profile}: bin {i} sits {} dB under the peak but is lifted {g} dB",
                    peak - t[i]
                );
            }
        }
    }
}

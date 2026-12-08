use super::*;

pub(crate) fn params(kind: SynthFilterType, cutoff_hz: f32, resonance: f32, var: f32) -> SynthFilterParams {
    SynthFilterParams {
        enabled: true,
        kind,
        cutoff_hz,
        resonance,
        drive: 0.0,
        fat: var,
        mix: 1.0,
        keytrack: 0.0,
    }
}

/// Complex response at `freqs` from a small impulse (the drive stage stays linear).
pub(crate) fn response(p: &SynthFilterParams, sr: f32, n: usize, freqs: &[f32]) -> Vec<(f32, f32)> {
    let mut f = StereoSynthFilter::new();
    let amp = 1e-3;
    let mut h = Vec::with_capacity(n);
    for i in 0..n {
        let x = if i == 0 { amp } else { 0.0 };
        h.push(f.process_sample(x, x, p, 0.0, 0.0, 48.0, sr).0 / amp);
    }
    freqs
        .iter()
        .map(|&fr| {
            let w = std::f64::consts::TAU * fr as f64 / sr as f64;
            let (mut re, mut im) = (0.0_f64, 0.0_f64);
            for (i, &v) in h.iter().enumerate() {
                re += v as f64 * (w * i as f64).cos();
                im -= v as f64 * (w * i as f64).sin();
            }
            (re as f32, im as f32)
        })
        .collect()
}

pub(crate) fn mag_db(p: &SynthFilterParams, sr: f32, freqs: &[f32]) -> Vec<f32> {
    response(p, sr, 32_768, freqs)
        .iter()
        .map(|(r, i)| 10.0 * (r * r + i * i).max(1e-30).log10())
        .collect()
}

/// Frequency of the largest magnitude on a 1/96-octave grid between lo and hi.
pub(crate) fn peak_hz(p: &SynthFilterParams, sr: f32, lo: f32, hi: f32) -> f32 {
    let steps = ((hi / lo).log2() * 96.0) as usize;
    let freqs: Vec<f32> = (0..=steps).map(|i| lo * 2f32.powf(i as f32 / 96.0)).collect();
    let m = mag_db(p, sr, &freqs);
    let (i, _) = m
        .iter()
        .enumerate()
        .fold((0, f32::MIN), |a, (i, &v)| if v > a.1 { (i, v) } else { a });
    freqs[i]
}

pub(crate) fn cents(a: f32, b: f32) -> f32 {
    1200.0 * (a / b).log2()
}

/// Steady-state RMS gain (dB) for a sine of amplitude `amp`.
pub(crate) fn sine_gain_db(p: &SynthFilterParams, sr: f32, freq: f32, amp: f32) -> f32 {
    let mut f = StereoSynthFilter::new();
    let n = (sr * 0.5) as usize;
    let (mut acc, mut accx) = (0.0_f64, 0.0_f64);
    for i in 0..n {
        let x = (std::f32::consts::TAU * freq * i as f32 / sr).sin() * amp;
        let (y, _) = f.process_sample(x, x, p, 0.0, 0.0, 48.0, sr);
        if i >= n / 2 {
            acc += (y * y) as f64;
            accx += (x * x) as f64;
        }
    }
    10.0 * (acc / accx).max(1e-30).log10() as f32
}

fn assert_peak_tracks_cutoff(kind: SynthFilterType, tol_cents: f32) {
    for sr in [44_100.0, 48_000.0] {
        for fc in [100.0, 1000.0, 5000.0, 12_000.0] {
            let pk = peak_hz(&params(kind, fc, 0.9, 0.0), sr, fc / 4.0, (fc * 4.0).min(sr * 0.49));
            let c = cents(pk, fc);
            assert!(
                c.abs() < tol_cents,
                "{kind:?} sr {sr} cutoff {fc}: resonance at {pk:.0} Hz ({c:+.0} cents)"
            );
        }
    }
}

// The legacy ladders keep their original tuning (resonance below the cutoff) so old patches sound the same;
// their resonance still follows the cutoff octave for octave.
#[test]
fn legacy_ladder_resonance_follows_the_cutoff() {
    for k in [T::MgLow6, T::MgLow12, T::MgLow18, T::MgLow24, T::Acid18] {
        for sr in [44_100.0, 48_000.0] {
            let a = peak_hz(&params(k, 200.0, 0.9, 0.0), sr, 25.0, 1600.0);
            let b = peak_hz(&params(k, 800.0, 0.9, 0.0), sr, 100.0, 6400.0);
            assert!(
                (cents(b, a) - 2400.0).abs() < 150.0,
                "{k:?} sr {sr}: {a:.0} Hz -> {b:.0} Hz"
            );
        }
    }
}

// The search grid steps 1/96 octave (12.5 cents) from fc / 4, so the cutoff is a grid point: a peak tuned to the
// cutoff is found exactly on it, and one more than about 6 cents off lands on a neighbouring point. The fine
// measurement is in the ladder tests.
#[test]
fn new_ladders_resonate_on_the_cutoff() {
    for k in [
        T::Ladder6,
        T::Ladder12,
        T::Ladder18,
        T::Ladder24,
        T::MgLadder,
        T::EmsLadder,
        T::AcidLadder,
        T::GermanLp,
    ] {
        assert_peak_tracks_cutoff(k, 1.0);
    }
}

#[test]
fn peak_24_stays_within_a_few_db_of_peak_12() {
    for res in [0.3, 0.6, 0.98] {
        let p12 = mag_db(&params(SynthFilterType::SvfPeak, 1000.0, res, 0.0), 48_000.0, &[1000.0])[0];
        let p24 = mag_db(
            &params(SynthFilterType::SvfPeak24, 1000.0, res, 0.0),
            48_000.0,
            &[1000.0],
        )[0];
        assert!(
            p24 > p12 + 2.0 && p24 < p12 + 4.0,
            "res {res}: peak 12 {p12:.1} dB, peak 24 {p24:.1} dB"
        );
    }
}

/// Level (dB re. input amplitude) of the `freq` component in the second half of `y`.
pub(crate) fn tone_db(y: &[f32], freq: f32, sr: f32, amp: f32) -> f32 {
    let h = &y[y.len() / 2..];
    let w = std::f64::consts::TAU * freq as f64 / sr as f64;
    let (mut re, mut im) = (0.0_f64, 0.0_f64);
    for (i, &v) in h.iter().enumerate() {
        re += v as f64 * (w * i as f64).cos();
        im += v as f64 * (w * i as f64).sin();
    }
    let a = 2.0 * (re * re + im * im).sqrt() / h.len() as f64;
    20.0 * (a / amp as f64).max(1e-12).log10() as f32
}

pub(crate) fn run_sine(p: &SynthFilterParams, sr: f32, freq: f32, amp: f32, n: usize) -> Vec<f32> {
    let mut f = StereoSynthFilter::new();
    (0..n)
        .map(|i| {
            f.process_sample(
                (std::f32::consts::TAU * freq * i as f32 / sr).sin() * amp,
                0.0,
                p,
                0.0,
                0.0,
                48.0,
                sr,
            )
            .0
        })
        .collect()
}

// Manual p.137: Ring Mod applies ring modulation to the input at the cutoff frequency.
#[test]
fn ring_mod_outputs_sum_and_difference_without_the_input() {
    for res in [0.0, 0.5] {
        let y = run_sine(
            &params(SynthFilterType::RingModI, 1000.0, res, 0.0),
            48_000.0,
            300.0,
            0.1,
            48_000,
        );
        let (dry, lo, hi) = (
            tone_db(&y, 300.0, 48_000.0, 0.1),
            tone_db(&y, 700.0, 48_000.0, 0.1),
            tone_db(&y, 1300.0, 48_000.0, 0.1),
        );
        assert!(dry < -40.0, "res {res}: input leaks at {dry:.1} dB");
        assert!(
            (lo - hi).abs() < 1.0 && lo > -9.0,
            "res {res}: sidebands {lo:.1} / {hi:.1} dB"
        );
    }
}

pub(crate) fn fingerprint(kind: u8) -> (f32, f32) {
    let p = SynthFilterParams {
        enabled: true,
        kind: SynthFilterType::from_u8(kind),
        cutoff_hz: 700.0,
        resonance: 0.6,
        drive: 0.3,
        fat: 0.4,
        mix: 0.8,
        keytrack: 0.5,
    };
    let mut f = StereoSynthFilter::new();
    let (mut a, mut b) = (0.0_f64, 0.0_f64);
    for i in 0..4000 {
        let x = ((i as f32 * 110.0 / 48_000.0).fract() * 2.0 - 1.0) * 0.5;
        let m = (i as f32 * 0.003).sin() * 0.7;
        let (l, r) = f.process_sample(x, -x * 0.5, &p, m, 0.05, 60.0, 48_000.0);
        a += (l.abs() + r.abs()) as f64;
        b += (l * r) as f64 * (i % 7) as f64;
    }
    (a as f32, b as f32)
}

// Reference renders of the first 28 types.
const LEGACY_FINGERPRINTS: [(f32, f32); 28] = [
    (1200.6219, -376.0188),
    (999.8784, -247.0169),
    (2463.9890, -1389.9856),
    (2489.5510, -1524.0331),
    (458.9965, -149.0062),
    (749.7444, -405.7886),
    (2373.4785, -1260.3374),
    (2900.5471, -2760.4336),
    (2632.9463, -1535.4410),
    (1764.6719, -796.2051),
    (1726.0038, -684.6528),
    (1747.0000, -828.8890),
    (582.5088, -203.8281),
    (646.5814, -245.7159),
    (1170.0270, -311.8111),
    (811.2375, -181.9167),
    (1552.4319, -716.4958),
    (2428.4250, -1293.6091),
    (1077.2780, -333.7050),
    (3280.2554, -2205.8708),
    (1348.7772, -489.2232),
    (1089.3859, -300.3789),
    (2370.3838, -1234.5381),
    (2385.4299, -1279.0040),
    (481.0167, -145.9049),
    (421.2421, -102.0326),
    (2306.5823, -1193.8756),
    (5186.5479, -15721.0361),
];

#[test]
fn legacy_types_render_as_before() {
    for (k, &(a0, b0)) in LEGACY_FINGERPRINTS.iter().enumerate() {
        if k == 27 {
            continue;
        }
        let (a, b) = fingerprint(k as u8);
        assert!((a - a0).abs() < 1e-3 * a0.abs() + 0.01, "type {k}: {a} vs {a0}");
        assert!((b - b0).abs() < 1e-3 * b0.abs() + 0.01, "type {k}: {b} vs {b0}");
    }
}

use SynthFilterType as T;
const SR: f32 = 48_000.0;

fn db(kind: T, fc: f32, res: f32, var: f32, f: &[f32]) -> Vec<f32> {
    mag_db(&params(kind, fc, res, var), SR, f)
}

fn db1(kind: T, fc: f32, res: f32, var: f32, f: f32) -> f32 {
    db(kind, fc, res, var, &[f])[0]
}

fn log_grid(lo: f32, hi: f32, per_oct: f32) -> Vec<f32> {
    let n = ((hi / lo).log2() * per_oct) as usize;
    (0..=n).map(|i| lo * (i as f32 / per_oct).exp2()).collect()
}

#[test]
fn every_type_is_named_and_round_trips() {
    for v in 0..NUM_FILTER_TYPES as u8 {
        let k = T::from_u8(v);
        assert_eq!(k as u8, v);
        let i = k.info();
        assert!(!i.name.is_empty() && !i.var.is_empty());
        assert!(
            ["Normal", "Multi", "Flanges", "Misc", "New", "Legacy"].contains(&i.group),
            "{}",
            i.name
        );
    }
    assert_eq!(T::from_u8(NUM_FILTER_TYPES as u8), T::MgLow12);
}

#[test]
fn every_type_is_bounded_finite_and_passes_signal() {
    for v in 0..NUM_FILTER_TYPES as u8 {
        let kind = T::from_u8(v);
        for (cut, res, var) in [
            (40.0, 0.98, 1.0),
            (800.0, 0.5, 0.5),
            (16_000.0, 0.98, 0.0),
            (800.0, 0.98, 0.9),
        ] {
            for sr in [44_100.0, 48_000.0] {
                let mut f = StereoSynthFilter::new();
                let p = SynthFilterParams {
                    drive: 0.6,
                    ..params(kind, cut, res, var)
                };
                let ex = FilterExtra { pan: 0.2, clean: false };
                let mut peak = 0.0_f32;
                for i in 0..12_000 {
                    let x = ((110.0 * i as f32 / sr).fract() * 2.0 - 1.0) * 0.8;
                    let m = if i > 6000 { (i as f32 * 0.02).sin() * 3.0 } else { 0.0 };
                    let (yl, yr) = f.process(x, x, &p, &ex, m, 0.0, 48.0, sr);
                    assert!(yl.is_finite() && yr.is_finite(), "{kind:?} non-finite");
                    peak = peak.max(yl.abs()).max(yr.abs());
                }
                assert!(peak <= 4.0, "{kind:?} cut {cut} res {res} var {var}: peak {peak}");
                if cut == 800.0 {
                    assert!(peak > 0.02, "{kind:?} silent: {peak}");
                }
            }
        }
    }
}

#[test]
fn dual_svf_types_put_the_second_filter_at_freq() {
    let duals = [
        T::DualLh,
        T::DualLb,
        T::DualLp,
        T::DualLn,
        T::DualHb,
        T::DualHp,
        T::DualHn,
        T::DualBp,
        T::DualBn,
        T::DualPp,
        T::DualPn,
        T::DualNn,
    ];
    let grid = log_grid(40.0, 16_000.0, 3.0);
    for k in duals {
        let a = db(k, 1000.0, 0.5, 0.3, &grid);
        let b = db(k, 1000.0, 0.5, 0.7, &grid);
        let moved = a.iter().zip(&b).map(|(x, y)| (x - y).abs()).fold(0.0, f32::max);
        assert!(moved > 6.0, "{k:?}: FREQ moves the response by only {moved:.1} dB");
    }
    // LH with the high-pass two octaves below the low-pass is a band-pass between them.
    let lh = db(T::DualLh, 2000.0, 0.0, 0.25, &[50.0, 700.0, 16_000.0]);
    assert!(lh[1] > lh[0] + 20.0 && lh[1] > lh[2] + 20.0, "LH {lh:?}");
    // NN: notches at the cutoff and at FREQ (+3 octaves).
    let nn = db(T::DualNn, 500.0, 0.0, 0.875, &[500.0, 1414.0, 4000.0]);
    assert!(nn[0] < -20.0 && nn[2] < -20.0 && nn[1] > -6.0, "NN {nn:?}");
    let pp = db(T::DualPp, 500.0, 0.5, 0.875, &[500.0, 1414.0, 4000.0]);
    assert!(pp[0] > pp[1] + 3.0 && pp[2] > pp[1] + 3.0, "PP {pp:?}");
}

#[test]
fn morph_types_travel_through_their_three_states() {
    let f = [125.0, 1000.0, 8000.0];
    let lph0 = db(T::MorphLph, 1000.0, 0.5, 0.0, &f);
    let lph5 = db(T::MorphLph, 1000.0, 0.5, 0.5, &f);
    let lph1 = db(T::MorphLph, 1000.0, 0.5, 1.0, &f);
    assert!(
        lph0[2] < -30.0 && lph1[0] < -30.0 && lph5[1] > 6.0,
        "LPH {lph0:?} {lph5:?} {lph1:?}"
    );
    let lnh = db(T::MorphLnh, 1000.0, 0.3, 0.5, &f);
    assert!(lnh[1] < -20.0 && lnh[0] > -3.0 && lnh[2] > -3.0, "LNH {lnh:?}");
    let bpn0 = db(T::MorphBpn, 1000.0, 0.3, 0.0, &f);
    let bpn1 = db(T::MorphBpn, 1000.0, 0.3, 1.0, &f);
    assert!(bpn0[0] < bpn0[1] - 15.0 && bpn1[1] < -20.0, "BPN {bpn0:?} {bpn1:?}");
}

#[test]
fn flanges_comb_flange_and_phase_with_a_filter_in_the_feedback() {
    // Combs ring at the cutoff and its harmonics.
    for k in [T::CmbL, T::CmbH, T::CmbHl] {
        let var = if k == T::CmbL {
            1.0
        } else if k == T::CmbH {
            0.0
        } else {
            0.5
        };
        let m = db(k, 500.0, 0.8, var, &[500.0, 750.0]);
        assert!(m[0] > m[1] + 10.0, "{k:?} {m:?}");
    }
    // LP FREQ / HP FREQ damp the upper / lower teeth.
    let open = db1(T::CmbL, 500.0, 0.8, 1.0, 4000.0);
    let shut = db1(T::CmbL, 500.0, 0.8, 0.2, 4000.0);
    assert!(open > shut + 6.0, "Cmb L: LP FREQ {open:.1} vs {shut:.1}");
    let open = db1(T::CmbH, 500.0, 0.8, 0.0, 500.0);
    let shut = db1(T::CmbH, 500.0, 0.8, 0.8, 500.0);
    assert!(open > shut + 6.0, "Cmb H: HP FREQ {open:.1} vs {shut:.1}");
    // Flangers and phasers notch when mixed 50 % with the dry signal (manual: "Set the MIX knob to 50%").
    let grid = log_grid(60.0, 8000.0, 24.0);
    for k in [T::FlgL, T::FlgH, T::PhsL, T::PhsH, T::FlgHl, T::PhsHl] {
        let var = if matches!(k, T::FlgL | T::PhsL) {
            1.0
        } else if matches!(k, T::FlgH | T::PhsH) {
            0.0
        } else {
            1.0
        };
        let p = SynthFilterParams {
            mix: 0.5,
            ..params(k, 500.0, 0.0, var)
        };
        let m = mag_db(&p, SR, &grid);
        let lo = m.iter().cloned().fold(f32::MAX, f32::min);
        assert!(lo < -18.0, "{k:?}: deepest notch {lo:.1} dB");
    }
}

#[test]
fn eq_types_go_from_pass_filter_through_flat_to_shelf() {
    for (k, cut_f, band_f) in [
        (T::LowEq6, 8000.0, 31.0),
        (T::LowEq12, 8000.0, 62.0),
        (T::HighEq6, 31.0, 16_000.0),
        (T::HighEq12, 62.0, 16_000.0),
        (T::BandEq12, 62.0, 1000.0),
    ] {
        let at0 = db(k, 1000.0, 0.0, 0.0, &[cut_f, band_f]);
        let flat = db(k, 1000.0, 0.0, 0.5, &log_grid(30.0, 16_000.0, 2.0));
        let at1 = db(k, 1000.0, 0.0, 1.0, &[band_f]);
        assert!(at0[1] < -20.0 && at0[0] > -3.0, "{k:?} DB 0: {at0:?}");
        assert!(flat.iter().all(|v| v.abs() < 0.5), "{k:?} DB centre not flat");
        assert!(at1[0] > 18.0, "{k:?} DB max: {at1:?}");
    }
}

#[test]
fn ring_mod_x2_spreads_two_carriers() {
    let y = run_sine(&params(T::RingModX2, 2000.0, 0.0, 0.5), SR, 300.0, 0.1, 48_000);
    assert!(tone_db(&y, 300.0, SR, 0.1) < -40.0);
    // carriers 1414 and 2828 Hz: 2828 - 1414 +/- 300
    let side = tone_db(&y, 1714.2, SR, 0.1);
    assert!(side > -15.0, "sideband {side:.1}");
    let y0 = run_sine(&params(T::RingModX2, 2000.0, 0.0, 0.0), SR, 300.0, 0.1, 48_000);
    assert!(
        tone_db(&y0, 1714.2, SR, 0.1) < side - 20.0,
        "SPREAD 0 puts both carriers together"
    );
}

#[test]
fn samphold_minus_is_the_input_less_samphold() {
    let (mut a, mut b) = (StereoSynthFilter::new(), StereoSynthFilter::new());
    let pa = SynthFilterParams {
        drive: 0.0,
        ..params(T::SampHold, 3000.0, 0.3, 0.0)
    };
    let pb = SynthFilterParams {
        kind: T::SampHoldMinus,
        ..pa
    };
    for i in 0..2000 {
        let x = (i as f32 * 0.031).sin() * 0.3;
        let ya = a.process_sample(x, x, &pa, 0.0, 0.0, 48.0, SR).0;
        let yb = b.process_sample(x, x, &pb, 0.0, 0.0, 48.0, SR).0;
        assert!((ya + yb - x.tanh()).abs() < 1e-5);
    }
}

#[test]
fn combs_allpasses_and_reverb_smear_and_damp() {
    let tail = |k: T, res: f32, var: f32| {
        let p = params(k, 400.0, res, var);
        let mut f = StereoSynthFilter::new();
        let mut e = 0.0;
        let mut hf = 0.0;
        let mut prev = 0.0;
        for i in 0..24_000 {
            let y = f
                .process_sample(if i == 0 { 0.5 } else { 0.0 }, 0.0, &p, 0.0, 0.0, 48.0, SR)
                .0;
            if i > 2400 {
                e += y * y;
                hf += (y - prev) * (y - prev);
            }
            prev = y;
        }
        (e, hf / e.max(1e-20))
    };
    for k in [T::Combs, T::Allpasses, T::Reverb] {
        let (e, bright) = tail(k, 0.85, 0.0);
        let (_, dull) = tail(k, 0.85, 0.9);
        assert!(e > 1e-4, "{k:?} has no tail ({e})");
        assert!(dull < bright * 0.7, "{k:?}: DAMP does not soften ({bright} vs {dull})");
    }
    let flat = db(T::Allpasses, 400.0, 0.5, 0.0, &log_grid(50.0, 10_000.0, 3.0));
    assert!(
        flat.iter().all(|v| v.abs() < 1.0),
        "undamped allpasses are flat: {flat:?}"
    );
}

#[test]
fn french_german_and_add_bass_low_passes() {
    let f = db(T::FrenchLp, 500.0, 0.3, 0.0, &[4000.0, 8000.0]);
    assert!(f[0] - f[1] > 10.0, "French LP slope {f:?}");
    let b0 = db1(T::FrenchLp, 500.0, 0.3, 0.0, 500.0);
    let b1 = db1(T::FrenchLp, 500.0, 0.3, 1.0, 500.0);
    assert!((b0 - b1).abs() > 2.0, "BOEUF changes the resonance {b0} {b1}");
    let g = db(T::GermanLp, 250.0, 0.0, 0.0, &[2000.0, 4000.0]);
    assert!((g[0] - g[1] - 24.0).abs() < 1.5, "German LP slope {g:?}");
    let a0 = db1(T::AddBass, 300.0, 0.0, 0.0, 4800.0);
    let a1 = db1(T::AddBass, 300.0, 0.0, 1.0, 4800.0);
    assert!(a0 < -30.0 && a1 > -3.0, "Add Bass THRU {a0} {a1}");
}

#[test]
fn formants_shift_with_formnt() {
    let grid = log_grid(150.0, 6000.0, 24.0);
    for k in [T::FormantI, T::Formant2, T::Formant3] {
        let first_peak = |var: f32| {
            let m = db(k, 800.0, 0.6, var, &grid);
            let i = (1..m.len() - 1).find(|&i| m[i] > m[i - 1] && m[i] > m[i + 1]).unwrap();
            grid[i]
        };
        let (a, b) = (first_peak(0.5), first_peak(1.0));
        assert!((b / a - 2.0).abs() < 0.25, "{k:?}: first formant {a} -> {b}");
    }
}

#[test]
fn bandreject_width_widens_the_notch() {
    let m = db(T::Bandreject, 1000.0, 0.0, 0.5, &[1000.0, 60.0, 16_000.0]);
    assert!(m[0] < -30.0 && m[1] > -3.0 && m[2] > -3.0, "{m:?}");
    let narrow = db1(T::Bandreject, 1000.0, 0.0, 0.1, 2400.0);
    let wide = db1(T::Bandreject, 1000.0, 0.0, 0.9, 2400.0);
    assert!(wide < narrow - 10.0, "{narrow} {wide}");
}

#[test]
fn dist_combs_put_a_comb_in_the_feedback() {
    let grid = log_grid(60.0, 8000.0, 6.0);
    for k in [T::DistComb1Lp, T::DistComb1Bp, T::DistComb2Lp, T::DistComb2Bp] {
        let a = db(k, 2000.0, 0.7, 0.4, &grid);
        let b = db(k, 2000.0, 0.7, 0.6, &grid);
        let moved = a.iter().zip(&b).map(|(x, y)| (x - y).abs()).fold(0.0, f32::max);
        assert!(moved > 3.0, "{k:?} COMBFRQ moves {moved}");
    }
    let lp = db1(T::DistComb1Lp, 2000.0, 0.3, 0.5, 60.0);
    let bp = db1(T::DistComb1Bp, 2000.0, 0.3, 0.5, 60.0);
    assert!(bp < lp - 20.0, "BP {bp} LP {lp}");
}

#[test]
fn scream_needs_drive_above_half() {
    for k in [T::ScreamLp, T::ScreamBp] {
        let level = |drive: f32| {
            let p = SynthFilterParams {
                drive,
                ..params(k, 800.0, 0.5, 0.5)
            };
            let y = run_sine(&p, SR, 110.0, 0.02, 24_000);
            (y[12_000..].iter().map(|v| v * v).sum::<f32>() / 12_000.0).sqrt()
        };
        let (quiet, scream) = (level(0.3), level(0.8));
        assert!(scream > quiet * 4.0, "{k:?}: drive 0.3 {quiet}, drive 0.8 {scream}");
    }
}

#[test]
fn wsp_and_exp_mm_morph_lpf_notch_hpf() {
    for k in [T::Wsp, T::ExpMm] {
        let f = [125.0, 1000.0, 8000.0];
        let lp = db(k, 1000.0, 0.2, 0.0, &f);
        let notch = db(k, 1000.0, 0.0, 0.5, &f);
        let hp = db(k, 1000.0, 0.2, 1.0, &f);
        assert!(
            lp[2] < lp[0] - 30.0 && hp[0] < hp[2] - 30.0 && notch[1] < notch[0] - 15.0,
            "{k:?} {lp:?} {notch:?} {hp:?}"
        );
    }
    let e = db(T::ExpMm, 250.0, 0.0, 0.0, &[2000.0, 4000.0]);
    assert!((e[0] - e[1] - 24.0).abs() < 2.0, "Exp MM LPF slope {e:?}");
    let b = db(T::ExpBpf, 1000.0, 0.0, 0.0, &[1000.0, 62.5, 16_000.0]);
    assert!(b[1] < b[0] - 30.0 && b[2] < b[0] - 30.0, "Exp BPF {b:?}");
}

#[test]
fn dj_mixer_is_low_pass_left_flat_centre_high_pass_right() {
    let centre = (20.0 * 1000f32.sqrt()) as f32;
    let flat = db(T::DjMixer, centre, 0.0, 0.0, &log_grid(30.0, 10_000.0, 2.0));
    assert!(flat.iter().all(|v| v.abs() < 1.0), "centre {flat:?}");
    assert!(db1(T::DjMixer, 100.0, 0.0, 0.0, 5000.0) < -12.0);
    assert!(db1(T::DjMixer, 4000.0, 0.0, 0.0, 100.0) < -12.0);
}

#[test]
fn diffusor_is_flat_and_stages_add_delay() {
    let flat = db(T::Diffusor, 1000.0, 0.5, 1.0, &log_grid(30.0, 16_000.0, 3.0));
    assert!(flat.iter().all(|v| v.abs() < 0.5), "{flat:?}");
    let centroid = |var: f32| {
        let mut f = StereoSynthFilter::new();
        let p = params(T::Diffusor, 1000.0, 0.5, var);
        let (mut a, mut b) = (0.0, 0.0);
        for i in 0..4800 {
            let y = f
                .process_sample(if i == 0 { 1e-3 } else { 0.0 }, 0.0, &p, 0.0, 0.0, 48.0, SR)
                .0;
            a += i as f32 * y * y;
            b += y * y;
        }
        a / b
    };
    assert!(
        centroid(1.0) > centroid(0.0) * 4.0,
        "{} {}",
        centroid(0.0),
        centroid(1.0)
    );
}

#[test]
fn smooth_slows_cutoff_changes() {
    for k in [T::MgLadder, T::EmsLadder, T::PzSvf, T::AcidLadder] {
        let early = |var: f32| {
            let mut f = StereoSynthFilter::new();
            let p = params(k, 200.0, 0.0, var);
            let mut e = 0.0;
            for i in 0..2400 {
                let x = (TAU * 3000.0 * i as f32 / SR).sin() * 0.1;
                let m = if i >= 1200 { 4.3 } else { 0.0 };
                let y = f.process_sample(x, x, &p, m, 0.0, 48.0, SR).0;
                if (1200..1680).contains(&i) {
                    e += y * y;
                }
            }
            e
        };
        assert!(
            early(1.0) < early(0.0) * 0.25,
            "{k:?}: {} vs {}",
            early(0.0),
            early(1.0)
        );
    }
}

#[test]
fn mg_dirty_pain_adds_distortion() {
    let h3 = |pain: f32| {
        let p = params(T::MgDirty, 3000.0, 0.2, pain);
        let y = run_sine(&p, SR, 200.0, 0.3, 24_000);
        tone_db(&y, 600.0, SR, 0.3) - tone_db(&y, 200.0, SR, 0.3)
    };
    assert!(h3(1.0) > h3(0.0) + 10.0, "{} {}", h3(0.0), h3(1.0));
}

#[test]
fn comb_2_frq2_moves_the_second_comb() {
    let grid = log_grid(100.0, 4000.0, 12.0);
    let a = db(T::Comb2, 300.0, 0.6, 0.3, &grid);
    let b = db(T::Comb2, 300.0, 0.6, 0.7, &grid);
    let moved = a.iter().zip(&b).map(|(x, y)| (x - y).abs()).fold(0.0, f32::max);
    assert!(moved > 6.0, "{moved}");
    let m = db(T::Comb2, 300.0, 0.6, 0.5, &[300.0, 450.0]);
    assert!(m[0] > m[1] + 10.0, "{m:?}");
}

#[test]
#[ignore]
fn print_fingerprints() {
    for k in 0..NUM_FILTER_TYPES as u8 {
        let (a, b) = fingerprint(k);
        println!("    ({a:.4}, {b:.4}),");
    }
}

#[test]
#[ignore]
fn audit_report() {
    use SynthFilterType as T;
    for k in (0..NUM_FILTER_TYPES as u8).map(T::from_u8) {
        let mut line = format!("{:>3} {:<14}", k as u8, format!("{k:?}"));
        for sr in [44_100.0, 48_000.0] {
            let lp_slope = {
                let m = mag_db(&params(k, 250.0, 0.0, 0.0), sr, &[2000.0, 4000.0]);
                m[0] - m[1]
            };
            let hp_slope = {
                let m = mag_db(&params(k, 4000.0, 0.0, 0.0), sr, &[250.0, 500.0]);
                m[1] - m[0]
            };
            let mut errs = String::new();
            for fc in [100.0, 1000.0, 5000.0, 12_000.0] {
                let pk = peak_hz(&params(k, fc, 0.9, 0.0), sr, fc / 4.0, (fc * 4.0).min(sr * 0.49));
                errs += &format!(" {:+6.0}", cents(pk, fc));
            }
            line += &format!(
                " | sr{} lp{:5.1} hp{:5.1} pk-cents{}",
                sr as u32, lp_slope, hp_slope, errs
            );
        }
        // stability under max res and fast cutoff modulation
        let mut f = StereoSynthFilter::new();
        let p = SynthFilterParams {
            drive: 1.0,
            ..params(k, 1000.0, 0.98, 1.0)
        };
        let mut peak = 0.0_f32;
        let mut bad = false;
        for i in 0..48_000 {
            let x = ((i as f32 * 55.0 / 48_000.0).fract() * 2.0 - 1.0) * 0.9;
            let m = (i as f32 * 0.01).sin() * 5.0;
            let (yl, yr) = f.process_sample(x, x, &p, m, 0.0, 48.0, 48_000.0);
            bad |= !yl.is_finite() || !yr.is_finite();
            peak = peak.max(yl.abs());
        }
        line += &format!(" | modpeak {peak:5.2}{}", if bad { " NaN" } else { "" });
        let g0 = sine_gain_db(
            &SynthFilterParams {
                drive: 0.0,
                ..params(k, 2000.0, 0.0, 0.0)
            },
            48_000.0,
            200.0,
            0.5,
        );
        let g1 = sine_gain_db(
            &SynthFilterParams {
                drive: 1.0,
                ..params(k, 2000.0, 0.0, 0.0)
            },
            48_000.0,
            200.0,
            0.5,
        );
        line += &format!(" | drive0 {g0:6.1} drive1 {g1:6.1}");
        println!("{line}");
    }
}

// The fast approximations behind the coefficients, against f64: relative error under 2e-6 for 2^x and tan(pi x)
// (0.0035 cent of cutoff), absolute error under 2e-6 for log2 (0.0024 cent).
#[test]
fn coefficient_approximations_are_accurate() {
    for i in 0..=40_000 {
        let x = -20.0 + i as f32 * 1e-3;
        let want = (x as f64).exp2();
        let e = (fast_exp2(x) as f64 / want - 1.0).abs();
        assert!(e < 2e-6, "exp2({x}): {e:e}");
    }
    for i in 0..=40_000 {
        let x = 1e-3 * (i as f32 * 5e-4).exp2();
        let e = (fast_log2(x) as f64 - (x as f64).log2()).abs();
        assert!(e < 2e-6, "log2({x}): {e:e}");
    }
    for i in 1..=45_000 {
        let x = i as f32 * 1e-5;
        let want = (std::f64::consts::PI * x as f64).tan();
        let e = (tan_pi(x) as f64 / want - 1.0).abs();
        assert!(e < 2e-6, "tan(pi {x}): {e:e}");
    }
}

use super::tests::{params, run_sine, tone_db};
use super::*;
use SynthFilterType as T;

const SR: f32 = 48_000.0;

fn saw(i: usize, hz: f32) -> f32 {
    ((hz * i as f32 / SR).fract() * 2.0 - 1.0) * 0.9
}

#[test]
fn drive_zero_input_stage_is_exactly_linear() {
    let mut a = Chan::new();
    let mut b = Chan::new();
    for i in 0..4000 {
        let x = saw(i, 97.0);
        let ya = a.drive_stage(x, 1.0, 0.0);
        let yb = b.drive_stage(2.0 * x, 1.0, 0.0);
        assert_eq!(yb, 2.0 * ya, "sample {i}");
    }
    let (mut a, mut b) = (Chan::new(), Chan::new());
    let pre = 1.0 + 0.5 * 4.5;
    let bent = (0..4000).any(|i| {
        let x = saw(i, 97.0);
        (b.drive_stage(2.0 * x, pre, 0.5) - 2.0 * a.drive_stage(x, pre, 0.5)).abs() > 0.1
    });
    assert!(bent, "DRIVE 0.5 saturates");
}

#[test]
fn drive_zero_is_linear_for_non_ladder_types() {
    for k in [T::DualLp, T::MorphLph, T::LowEq6, T::LowEq12, T::BandEq12, T::HighEq12] {
        let y = run_sine(&params(k, 2000.0, 0.3, 0.5), SR, 200.0, 0.5, 24_000);
        let h1 = tone_db(&y, 200.0, SR, 0.5);
        let h3 = tone_db(&y, 600.0, SR, 0.5);
        assert!(h3 - h1 < -90.0, "{k:?}: third harmonic {:.1} dB at DRIVE 0", h3 - h1);
    }
}

#[test]
fn drive_shaper_alias_below_minus_90_db() {
    // DB +/- at the centre passes the input untouched, so only the drive stage shapes it.
    let p = SynthFilterParams {
        drive: 0.3,
        ..params(T::HighEq12, 1000.0, 0.0, 0.5)
    };
    let y = run_sine(&p, SR, 7000.0, 0.5, 24_000);
    let h1 = tone_db(&y, 7000.0, SR, 0.5);
    let h3 = tone_db(&y, 21_000.0, SR, 0.5);
    // The fifth harmonic (35 kHz) folds to 13 kHz at the base rate.
    let alias = tone_db(&y, 13_000.0, SR, 0.5);
    assert!(h3 - h1 > -40.0, "DRIVE adds harmonics: third at {:.1} dB", h3 - h1);
    assert!(alias - h1 < -90.0, "folded fifth harmonic at {:.1} dB", alias - h1);
}

#[test]
fn drive_saturates_like_before_from_a_tenth_of_the_knob() {
    // From DRIVE_SAT_SPAN up the stage is the old tanh of the driven input (band-limited); below it fades to linear.
    let level = |drive: f32| {
        let p = SynthFilterParams {
            drive,
            ..params(T::HighEq12, 1000.0, 0.0, 0.5)
        };
        tone_db(&run_sine(&p, SR, 110.0, 0.8, 24_000), 110.0, SR, 0.8)
    };
    for drive in [DRIVE_SAT_SPAN, 0.3, 0.6, 1.0] {
        let pre = 1.0 + drive * 4.5;
        let comp = 1.0 / (1.0 + drive * 0.75);
        let old: Vec<f32> = (0..24_000)
            .map(|i| (TAU_F * 110.0 * i as f32 / SR).sin() * 0.8)
            .map(|x| (x * pre).tanh() * comp)
            .collect();
        let want = tone_db(&old, 110.0, SR, 0.8);
        let got = level(drive);
        assert!(
            (got - want).abs() < 0.05,
            "DRIVE {drive}: {got:.2} dB, tanh {want:.2} dB"
        );
    }
    assert!((level(0.0)).abs() < 0.01, "DRIVE 0 is unity");
}

#[test]
fn full_drive_on_a_high_tone_does_not_alias() {
    let p = SynthFilterParams {
        drive: 1.0,
        ..params(T::HighEq12, 1000.0, 0.0, 0.5)
    };
    let y = run_sine(&p, SR, 11_100.0, 0.5, 24_000);
    let h1 = tone_db(&y, 11_100.0, SR, 0.5);
    // From twice the rate the seventh and ninth harmonics (77.7 and 99.9 kHz) would fold to 18.3 and 3.9 kHz.
    for f in [18_300.0, 3900.0] {
        let alias = tone_db(&y, f, SR, 0.5);
        assert!(alias - h1 < -80.0, "alias at {f} Hz: {:.1} dB", alias - h1);
    }
}

#[test]
fn fast_tanh_is_accurate() {
    for i in 0..=200_000 {
        let x = -10.0 + i as f32 * 1e-4;
        let want = (x as f64).tanh();
        let e = (fast_tanh(x) as f64 - want).abs() / want.abs().max(1e-30);
        assert!(e < 2e-6, "tanh({x}): {e:e}");
    }
    assert_eq!(fast_tanh(1e-30), 1e-30);
    assert_eq!(fast_tanh(-200.0), -1.0);
}

#[test]
fn a_tiny_drive_is_linear_not_silent() {
    for drive in [1e-30_f32, 1e-38, 2e-39, 1e-44] {
        let p = SynthFilterParams {
            drive,
            ..params(T::HighEq12, 1000.0, 0.0, 0.5)
        };
        let g = tone_db(&run_sine(&p, SR, 110.0, 0.5, 24_000), 110.0, SR, 0.5);
        assert!(g.abs() < 0.01, "DRIVE {drive:e}: {g:.2} dB");
    }
}

const TAU_F: f32 = core::f32::consts::TAU;

fn sine(i: usize) -> f32 {
    (TAU_F * 220.0 * i as f32 / SR).sin() * 0.5
}

fn typed(kind: T) -> SynthFilterParams {
    SynthFilterParams {
        drive: 0.2,
        ..params(kind, 1200.0, 0.5, 0.5)
    }
}

/// Largest sample-to-sample move and the peak of `y`.
fn step_peak(y: &[f32]) -> (f32, f32) {
    let step = y.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
    (step, y.iter().fold(0.0_f32, |a, v| a.max(v.abs())))
}

const SETTLE: usize = 9600;
const WATCH: usize = 1440;

/// Steady output of `kind` on the test sine: the last quarter of a settled run.
fn steady(kind: T) -> (f32, f32) {
    let mut f = StereoSynthFilter::new();
    let p = typed(kind);
    let y: Vec<f32> = (0..SETTLE)
        .map(|i| f.process_sample(sine(i), sine(i), &p, 0.0, 0.0, 48.0, SR).0)
        .collect();
    step_peak(&y[SETTLE * 3 / 4..])
}

/// Switching `a` to `b` mid-note moves no faster than either type does on its own, give or take what the
/// crossfade itself adds.
fn switch_is_click_free(a: T, b: T, steady_b: (f32, f32)) -> Result<(), String> {
    let mut f = StereoSynthFilter::new();
    let (pa, pb) = (typed(a), typed(b));
    let mut y = Vec::with_capacity(SETTLE + WATCH);
    for i in 0..SETTLE + WATCH {
        let p = if i < SETTLE { &pa } else { &pb };
        y.push(f.process_sample(sine(i), sine(i), p, 0.0, 0.0, 48.0, SR).0);
    }
    let steady_a = step_peak(&y[SETTLE * 3 / 4..SETTLE]);
    let (jump, _) = step_peak(&y[SETTLE - 1..]);
    let limit = 1.25 * steady_a.0.max(steady_b.0) + 0.01 * (steady_a.1 + steady_b.1) + 1e-4;
    if jump.is_finite() && jump <= limit {
        Ok(())
    } else {
        Err(format!("{a:?} -> {b:?}: step {jump:.4}, limit {limit:.4}"))
    }
}

#[test]
fn stepping_filter_types_under_a_held_note_does_not_click() {
    let order: Vec<T> = FILTER_MENU_ORDER.iter().map(|&t| T::from_u8(t)).collect();
    let steadies: Vec<(f32, f32)> = order.iter().map(|&k| steady(k)).collect();
    let mut fails = Vec::new();
    for i in 0..order.len() {
        let j = (i + 1) % order.len();
        for (a, b, sb) in [(order[i], order[j], steadies[j]), (order[j], order[i], steadies[i])] {
            if let Err(e) = switch_is_click_free(a, b, sb) {
                fails.push(e);
            }
        }
    }
    for (a, b) in [
        (T::Ladder24, T::SvfHp24),
        (T::SvfLp24, T::Combs),
        (T::Reverb, T::Ladder12),
        (T::MgLow24, T::SvfBp12),
        (T::Wsp, T::DistComb1Lp),
    ] {
        if let Err(e) = switch_is_click_free(a, b, steady(b)) {
            fails.push(e);
        }
    }
    assert!(fails.is_empty(), "{}", fails.join("\n"));
}

#[test]
fn a_type_change_crossfades_over_ten_milliseconds() {
    let mut f = StereoSynthFilter::new();
    let lp = typed(T::SvfLp24);
    let hp = typed(T::SvfHp24);
    for i in 0..SETTLE {
        f.process_sample(sine(i), sine(i), &lp, 0.0, 0.0, 48.0, SR);
    }
    let mut g = f.clone();
    let fade = (TYPE_FADE_S * SR) as usize;
    // A second change during the crossfade waits for it to end.
    for i in SETTLE..SETTLE + fade / 2 {
        f.process_sample(sine(i), sine(i), &hp, 0.0, 0.0, 48.0, SR);
        g.process_sample(sine(i), sine(i), &hp, 0.0, 0.0, 48.0, SR);
    }
    for i in SETTLE + fade / 2..SETTLE + fade {
        let a = f.process_sample(sine(i), sine(i), &hp, 0.0, 0.0, 48.0, SR);
        let b = g.process_sample(sine(i), sine(i), &lp, 0.0, 0.0, 48.0, SR);
        assert_eq!(a, b, "sample {i}: still fading to High 24");
    }
    // After the crossfade the filter is the new type alone.
    let mut fresh = StereoSynthFilter::new();
    let mut d = 0.0_f32;
    for i in SETTLE + fade..SETTLE + 4 * SETTLE {
        let a = f.process_sample(sine(i), sine(i), &hp, 0.0, 0.0, 48.0, SR).0;
        let b = fresh.process_sample(sine(i), sine(i), &hp, 0.0, 0.0, 48.0, SR).0;
        if i > 3 * SETTLE {
            d = d.max((a - b).abs());
        }
    }
    assert!(d < 1e-4, "settles on High 24: {d}");
}

/// The state-variable Normal types and the legacy ids they replace in the menu.
const SVF_PAIRS: [(T, T); 14] = [
    (T::Low6, T::SvfLp6),
    (T::Low12, T::SvfLp12),
    (T::Low18, T::SvfLp18),
    (T::Low24, T::SvfLp24),
    (T::High6, T::SvfHp6),
    (T::High12, T::SvfHp12),
    (T::High18, T::SvfHp18),
    (T::High24, T::SvfHp24),
    (T::Band12, T::SvfBp12),
    (T::Band24, T::SvfBp24),
    (T::Peak12, T::SvfPeak),
    (T::Peak24, T::SvfPeak24),
    (T::Notch12, T::SvfNotch),
    (T::Notch24, T::SvfNotch24),
];

#[test]
fn svf_types_have_new_ids_and_the_old_ones_are_legacy() {
    for (new, old) in SVF_PAIRS {
        let (n, o) = (new.info(), old.info());
        assert_eq!(n.group, "Normal", "{new:?}");
        assert_eq!(o.group, "Legacy", "{old:?}");
        assert_eq!(format!("{} (legacy)", n.name), o.name);
        assert!((new as usize) >= LEGACY_TYPES && (old as usize) < LEGACY_TYPES);
    }
}

fn rms_db(y: &[f32]) -> f32 {
    let h = &y[y.len() / 2..];
    10.0 * (h.iter().map(|v| (v * v) as f64).sum::<f64>() / h.len() as f64)
        .max(1e-30)
        .log10() as f32
}

#[test]
fn svf_fat_tames_the_resonance_peak() {
    for (k, _) in SVF_PAIRS {
        if matches!(k, T::Low6 | T::High6 | T::Notch12 | T::Notch24) {
            continue;
        }
        let at = |fat: f32| rms_db(&run_sine(&params(k, 1000.0, 0.9, fat), SR, 1000.0, 0.5, 24_000));
        let (open, fat) = (at(0.0), at(1.0));
        assert!(open - fat >= 5.0, "{k:?}: resonance {open:.1} dB, with FAT {fat:.1} dB");
    }
}

#[test]
fn svf_fat_does_not_change_small_signal_response() {
    let grid = [60.0, 250.0, 700.0, 1000.0, 1400.0, 4000.0, 12_000.0];
    for (k, _) in SVF_PAIRS {
        let a = super::tests::mag_db(&params(k, 1000.0, 0.9, 0.0), SR, &grid);
        let b = super::tests::mag_db(&params(k, 1000.0, 0.9, 1.0), SR, &grid);
        for (i, (x, y)) in a.iter().zip(&b).enumerate() {
            if *x > -80.0 {
                assert!((x - y).abs() < 0.1, "{k:?} at {} Hz: {x:.2} vs {y:.2} dB", grid[i]);
            }
        }
    }
}

#[test]
fn legacy_svf_fat_still_drives_the_input() {
    // FAT 1 on a legacy id: 2.4 times the input, 1 / 1.25 after the filter.
    let want = 20.0 * (2.4_f32 / 1.25).log10();
    for (_, k) in SVF_PAIRS {
        let a = super::tests::mag_db(&params(k, 1000.0, 0.3, 0.0), SR, &[300.0])[0];
        let b = super::tests::mag_db(&params(k, 1000.0, 0.3, 1.0), SR, &[300.0])[0];
        assert!((b - a - want).abs() < 0.05, "{k:?}: FAT 1 adds {:.2} dB", b - a);
    }
}

/// Largest second difference of `y` over `range`.
fn bend(y: &[f32], range: core::ops::Range<usize>) -> f32 {
    range
        .map(|i| (y[i] - 2.0 * y[i - 1] + y[i - 2]).abs())
        .fold(0.0, f32::max)
}

fn two_tones(i: usize) -> f32 {
    0.5 * (TAU_F * 100.0 * i as f32 / SR).sin() + 0.2 * (TAU_F * 1234.0 * i as f32 / SR).sin()
}

#[test]
fn mix_gliding_through_zero_does_not_click() {
    // MIX glides 1 -> 0 over 50 ms, rests at 0, glides back: reaching and leaving 0 bends the output no more
    // than the glide does.
    const G: usize = 2400;
    let mix = |i: usize| match i {
        ..12_000 => 1.0,
        12_000..14_400 => (14_400 - i) as f32 / G as f32,
        14_400..16_800 => 0.0,
        16_800..19_200 => (i - 16_800) as f32 / G as f32,
        _ => 1.0,
    };
    let mut fails = Vec::new();
    for (kind, drive) in [
        (T::Ladder24, 0.0),
        (T::MgLadder, 0.3),
        (T::AcidLadder, 0.0),
        (T::LowEq12, 0.4),
        (T::Low24, 0.6),
    ] {
        let mut f = StereoSynthFilter::new();
        let y: Vec<f32> = (0..21_600)
            .map(|i| {
                let p = SynthFilterParams {
                    drive,
                    mix: mix(i),
                    ..params(kind, 2000.0, 0.3, 0.5)
                };
                f.process_sample(two_tones(i), two_tones(i), &p, 0.0, 0.0, 48.0, SR).0
            })
            .collect();
        let glide = bend(&y, 12_100..14_300).max(bend(&y, 16_900..19_100));
        let edge = bend(&y, 14_300..14_500).max(bend(&y, 16_700..16_900));
        if !(edge <= 1.5 * glide) {
            fails.push(format!("{kind:?}: bend {edge:.4} at MIX 0, {glide:.4} while it glides"));
        }
    }
    assert!(fails.is_empty(), "{}", fails.join("\n"));
}

#[test]
fn re_enabling_the_filter_starts_it_from_rest() {
    let mut fails = Vec::new();
    for (kind, res) in [
        (T::Ladder24, 0.98),
        (T::AcidLadder, 0.98),
        (T::Combs, 0.9),
        (T::Reverb, 0.9),
        (T::CmbL, 0.95),
    ] {
        let mut f = StereoSynthFilter::new();
        let mut p = params(kind, 800.0, res, 0.5);
        let mut rng = 12_345_u32;
        for _ in 0..24_000 {
            rng ^= rng << 13;
            rng ^= rng >> 17;
            rng ^= rng << 5;
            let x = rng as f32 / u32::MAX as f32 - 0.5;
            f.process_sample(x, x, &p, 0.0, 0.0, 48.0, SR);
        }
        p.enabled = false;
        for _ in 0..48_000 {
            f.process_sample(0.0, 0.0, &p, 0.0, 0.0, 48.0, SR);
        }
        p.enabled = true;
        let peak = (0..9600)
            .map(|_| f.process_sample(0.0, 0.0, &p, 0.0, 0.0, 48.0, SR).0.abs())
            .fold(0.0, f32::max);
        if !(peak < 1e-6) {
            fails.push(format!("{kind:?}: peak {peak:.4} on silence after re-enabling"));
        }
    }
    assert!(fails.is_empty(), "{}", fails.join("\n"));
}

#[test]
fn switching_the_filter_off_and_on_under_a_note_does_not_click() {
    let mut fails = Vec::new();
    for kind in [T::Low24, T::Ladder24, T::High12, T::LowEq12] {
        let mut f = StereoSynthFilter::new();
        let y: Vec<f32> = (0..36_000)
            .map(|i| {
                let p = SynthFilterParams {
                    enabled: !(12_000..24_000).contains(&i),
                    drive: 0.3,
                    ..params(kind, 300.0, 0.5, 0.5)
                };
                f.process_sample(two_tones(i), two_tones(i), &p, 0.0, 0.0, 48.0, SR).0
            })
            .collect();
        let steady = bend(&y, 6000..11_900).max(bend(&y, 18_000..23_900));
        let edge = bend(&y, 11_900..12_600).max(bend(&y, 23_900..24_600));
        if !(edge <= 1.5 * steady) {
            fails.push(format!("{kind:?}: bend {edge:.4} at the switch, {steady:.4} steady"));
        }
    }
    assert!(fails.is_empty(), "{}", fails.join("\n"));
}

#[test]
fn fat_svf_solves_its_loop_near_the_top_of_the_range() {
    // Against the loop solved to convergence on its own states: one Newton step was 50 dB off at 16 kHz.
    for (fc, fat, amp, hz) in [
        (16_000.0, 1.0, 2.0, 5000.0),
        (12_000.0, 1.0, 1.0, 3000.0),
        (16_000.0, 0.5, 2.0, 5000.0),
    ] {
        let g = tan_pi(fc / SR);
        let (k0, k) = (2.0, (2.0 - 1.92 * 0.98_f32).max(0.06));
        let (r, d) = (k0 - k, 1.0 + g * (g + k0));
        let mut a = SvfCore::default();
        let mut b = SvfCore::default();
        let (mut e2, mut s2) = (0.0_f64, 0.0_f64);
        for i in 0..48_000 {
            let x = amp * (TAU_F * hz * i as f32 / SR).sin();
            let ya = a.tick_fat(x, g, k0, k, fat).0;
            let rhs = g * (x - b.ic2eq) + b.ic1eq;
            let mut bp = rhs / (d - g * r);
            for _ in 0..50 {
                let (f, s) = fat_path(bp, fat);
                bp -= (d * bp - g * r * f - rhs) / (d - g * r * s);
            }
            let lp = g * bp + b.ic2eq;
            b.ic1eq = 2.0 * bp - b.ic1eq;
            b.ic2eq = 2.0 * lp - b.ic2eq;
            if i > 4800 {
                e2 += ((ya - lp) as f64).powi(2);
                s2 += (lp as f64).powi(2);
            }
        }
        let err = 10.0 * (e2 / s2).log10();
        assert!(err < -80.0, "{fc} Hz FAT {fat}: {err:.1} dB from the converged loop");
    }
}

#[test]
fn mg_dirty_pain_does_not_alias() {
    // At twice the rate the 13th harmonic of 7.1 kHz folded to 3.7 kHz at -40 dB, at four times the 27th folds to
    // 300 Hz.
    let mut fails = Vec::new();
    for (kind, var) in [(T::MgDirty, 0.5), (T::MgDirty, 0.25), (T::MgDirty, 1.0)] {
        let amp = if var > 0.5 { 0.35 } else { 1.0 };
        let y = run_sine(&params(kind, 8000.0, 0.3, var), SR, 7100.0, amp, 24_000);
        let h1 = tone_db(&y, 7100.0, SR, amp);
        for f in [3700.0, 300.0] {
            let alias = tone_db(&y, f, SR, amp) - h1;
            if !(alias < -80.0) {
                fails.push(format!("{kind:?} VAR {var}: {alias:.1} dB at {f} Hz"));
            }
        }
    }
    assert!(fails.is_empty(), "{}", fails.join("\n"));
}

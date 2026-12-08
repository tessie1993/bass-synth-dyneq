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

const TAU_F: f32 = core::f32::consts::TAU;

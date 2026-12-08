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

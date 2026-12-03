use super::tests::{mag_db, params, peak_hz};
use super::*;
use SynthFilterType as T;

fn all_types() -> impl Iterator<Item = T> {
    (0..NUM_FILTER_TYPES as u8).map(T::from_u8)
}

fn saw(i: usize, hz: f32, sr: f32) -> f32 {
    ((hz * i as f32 / sr).fract() * 2.0 - 1.0) * 0.8
}

#[test]
fn every_type_stays_finite_and_bounded_while_the_cutoff_sweeps_the_whole_range() {
    let n = 12_000;
    for kind in all_types() {
        for sr in [44_100.0, 48_000.0] {
            for res in [0.0, 0.5, 0.98] {
                for var in [0.0, 1.0] {
                    let p = SynthFilterParams { drive: 1.0, ..params(kind, 20.0, res, var) };
                    let ex = FilterExtra { pan: 0.35, clean: false };
                    let mut f = StereoSynthFilter::new();
                    let mut peak = 0.0_f32;
                    for i in 0..n {
                        let t = i as f32 / n as f32;
                        let oct = (1.0 - (2.0 * t - 1.0).abs()) * 9.97;
                        let x = saw(i, 110.0, sr);
                        let (l, r) = f.process(x, x, &p, &ex, oct, 0.0, 48.0, sr);
                        assert!(l.is_finite() && r.is_finite(), "{kind:?} sr {sr} res {res} var {var}: non-finite at {i}");
                        peak = peak.max(l.abs()).max(r.abs());
                    }
                    assert!(peak <= 4.0, "{kind:?} sr {sr} res {res} var {var}: peak {peak}");
                }
            }
        }
    }
}

#[test]
fn every_type_is_silent_on_silence_and_its_tail_dies_away() {
    let sr = 48_000.0;
    for kind in all_types() {
        for var in [0.0, 0.5, 1.0] {
            let p = SynthFilterParams { drive: 0.3, ..params(kind, 800.0, 0.98, var) };
            let mut f = StereoSynthFilter::new();
            for _ in 0..4800 {
                let (l, r) = f.process_sample(0.0, 0.0, &p, 0.0, 0.0, 48.0, sr);
                assert!(l.abs() < 1e-9 && r.abs() < 1e-9, "{kind:?} var {var}: {l} from silence");
            }
            let p = SynthFilterParams { resonance: 0.5, ..p };
            let mut f = StereoSynthFilter::new();
            for i in 0..4800 {
                let x = saw(i, 110.0, sr);
                f.process_sample(x, x, &p, 0.0, 0.0, 48.0, sr);
            }
            let mut tail = 0.0_f32;
            for i in 0..(sr as usize * 3) {
                let (l, _) = f.process_sample(0.0, 0.0, &p, 0.0, 0.0, 48.0, sr);
                if i >= sr as usize * 2 {
                    tail = tail.max(l.abs());
                }
            }
            assert!(tail < 1e-3, "{kind:?} var {var}: still {tail} after 2 s of silence");
        }
    }
}

#[test]
fn pan_offsets_the_left_and_right_cutoff() {
    let sr = 48_000.0;
    for kind in all_types() {
        let run = |pan: f32| {
            let p = params(kind, 700.0, 0.5, 0.8);
            let ex = FilterExtra { pan, clean: false };
            let mut f = StereoSynthFilter::new();
            let (mut d, mut e) = (0.0_f64, 0.0_f64);
            for i in 0..9600 {
                let x = saw(i, 97.0, sr) * 0.5;
                let (l, r) = f.process(x, x, &p, &ex, 0.0, 0.0, 48.0, sr);
                if i >= 4800 {
                    d += ((l - r) * (l - r)) as f64;
                    e += (l * l + r * r) as f64 * 0.5;
                }
            }
            (d / e.max(1e-20)).sqrt()
        };
        assert!(run(0.5) < 1e-6, "{kind:?}: centred PAN must leave L and R identical");
        assert!(run(0.1) > 0.02, "{kind:?}: PAN does not change L against R ({})", run(0.1));
    }
    // Left of centre raises the left cutoff: a low-pass lets more top end through on the left.
    for (pan, left_brighter) in [(0.0, true), (1.0, false)] {
        let p = params(T::SvfLp24, 700.0, 0.0, 0.0);
        let ex = FilterExtra { pan, clean: false };
        let mut f = StereoSynthFilter::new();
        let (mut el, mut er) = (0.0, 0.0);
        for i in 0..9600 {
            let x = (std::f32::consts::TAU * 2000.0 * i as f32 / sr).sin() * 0.1;
            let (l, r) = f.process(x, x, &p, &ex, 0.0, 0.0, 48.0, sr);
            el += l * l;
            er += r * r;
        }
        assert_eq!(el > er * 4.0, left_brighter, "pan {pan}: L {el} R {er}");
        assert_eq!(er > el * 4.0, !left_brighter, "pan {pan}: L {el} R {er}");
    }
}

#[test]
fn pan_left_and_right_cutoffs_sit_two_octaves_either_side_at_full_pan() {
    let sr = 48_000.0;
    let ex = FilterExtra { pan: 0.0, clean: false };
    let p = params(T::SvfBp12, 1000.0, 0.9, 0.0);
    let grid: Vec<f32> = (0..=6 * 48).map(|i| 125.0 * (i as f32 / 48.0).exp2()).collect();
    let mut f = StereoSynthFilter::new();
    let n = 32_768;
    let (mut hl, mut hr) = (Vec::with_capacity(n), Vec::with_capacity(n));
    for i in 0..n {
        let x = if i == 0 { 1e-3 } else { 0.0 };
        let (l, r) = f.process(x, x, &p, &ex, 0.0, 0.0, 48.0, sr);
        hl.push(l);
        hr.push(r);
    }
    let pk = |h: &[f32]| {
        let mut best = (0.0, f32::MIN);
        for &fr in &grid {
            let w = std::f64::consts::TAU * fr as f64 / sr as f64;
            let (mut re, mut im) = (0.0_f64, 0.0_f64);
            for (i, &v) in h.iter().enumerate() {
                re += v as f64 * (w * i as f64).cos();
                im -= v as f64 * (w * i as f64).sin();
            }
            let m = (re * re + im * im) as f32;
            if m > best.1 {
                best = (fr, m);
            }
        }
        best.0
    };
    let (l, r) = (pk(&hl), pk(&hr));
    assert!((l / 4000.0 - 1.0).abs() < 0.08 && (r / 250.0 - 1.0).abs() < 0.08, "L {l} Hz, R {r} Hz");
}

/// Largest second difference of the output: a click shows up as a spike.
fn roughness(kind: T, step: usize, sr: f32) -> f32 {
    let p = params(kind, 900.0, 0.5, 0.5);
    let mut f = StereoSynthFilter::new();
    let lfo = |i: usize| 1.5 * (std::f32::consts::TAU * 3.0 * i as f32 / sr).sin();
    let (mut y1, mut y2, mut worst) = (0.0_f32, 0.0_f32, 0.0_f32);
    for i in 0..(sr as usize) {
        let m = lfo(i / step * step);
        let x = (std::f32::consts::TAU * 180.0 * i as f32 / sr).sin() * 0.3;
        let y = f.process_sample(x, x, &p, m, 0.0, 48.0, sr).0;
        if i > 4800 {
            worst = worst.max((y - 2.0 * y1 + y2).abs());
        }
        y2 = y1;
        y1 = y;
    }
    worst
}

#[test]
fn block_rate_cutoff_modulation_does_not_click() {
    let sr = 48_000.0;
    for kind in all_types() {
        let smooth = roughness(kind, 1, sr);
        let stepped = roughness(kind, 128, sr);
        assert!(stepped <= smooth * 1.5 + 0.01, "{kind:?}: second difference {stepped} with 128-sample steps vs {smooth}");
    }
}

fn slope(kind: T, fc: f32, f1: f32, f2: f32) -> f32 {
    let m = mag_db(&params(kind, fc, 0.0, 0.0), 48_000.0, &[f1, f2]);
    m[0] - m[1]
}

#[test]
fn normal_types_have_their_slopes_peaks_and_notches() {
    for (k, db_oct) in [
        (T::MgLow6, 6.0),
        (T::MgLow12, 12.0),
        (T::MgLow18, 18.0),
        (T::MgLow24, 24.0),
        (T::SvfLp6, 6.0),
        (T::SvfLp12, 12.0),
        (T::SvfLp18, 18.0),
        (T::SvfLp24, 24.0),
    ] {
        let s = slope(k, 100.0, 1600.0, 3200.0);
        assert!((s - db_oct).abs() < 1.5, "{k:?}: {s:.1} dB/oct");
    }
    for (k, db_oct) in [(T::SvfHp6, 6.0), (T::SvfHp12, 12.0), (T::SvfHp18, 18.0), (T::SvfHp24, 24.0)] {
        let s = -slope(k, 6400.0, 200.0, 400.0);
        assert!((s - db_oct).abs() < 1.5, "{k:?}: {s:.1} dB/oct");
    }
    for k in [T::SvfBp12, T::SvfBp24, T::SvfPeak, T::SvfPeak24, T::Resonator] {
        let pk = peak_hz(&params(k, 1000.0, 0.6, 0.0), 48_000.0, 125.0, 8000.0);
        assert!((pk / 1000.0).log2().abs() < 0.1, "{k:?}: peak at {pk:.0} Hz");
    }
    for k in [T::SvfBp12, T::SvfBp24] {
        let m = mag_db(&params(k, 1000.0, 0.6, 0.0), 48_000.0, &[1000.0, 125.0, 8000.0]);
        assert!(m[1] < m[0] - 15.0 && m[2] < m[0] - 15.0, "{k:?} {m:?}");
    }
    for k in [T::SvfNotch, T::SvfNotch24] {
        let m = mag_db(&params(k, 1000.0, 0.3, 0.0), 48_000.0, &[1000.0, 60.0, 16_000.0]);
        assert!(m[0] < -30.0 && m[1].abs() < 1.0 && m[2].abs() < 1.0, "{k:?} {m:?}");
    }
    for k in [T::SvfPeak, T::SvfPeak24] {
        let m = mag_db(&params(k, 1000.0, 0.5, 0.0), 48_000.0, &[1000.0, 60.0]);
        assert!(m[0] > 6.0 && m[1].abs() < 1.0, "{k:?} {m:?}");
    }
}

#[test]
fn legacy_combs_space_their_teeth_by_the_cutoff_and_phaser_notches() {
    let plus = mag_db(&params(T::CombPlus, 500.0, 0.5, 0.0), 48_000.0, &[500.0, 750.0, 1000.0]);
    assert!(plus[0] > plus[1] + 6.0 && plus[2] > plus[1] + 6.0, "Cmb + {plus:?}");
    let minus = mag_db(&params(T::CombMinus, 500.0, 0.5, 0.0), 48_000.0, &[250.0, 500.0, 750.0]);
    assert!(minus[0] > minus[1] + 6.0 && minus[2] > minus[1] + 6.0, "Cmb - {minus:?}");
    let grid: Vec<f32> = (0..=7 * 24).map(|i| 60.0 * (i as f32 / 24.0).exp2()).collect();
    let ph = mag_db(&params(T::Phaser, 800.0, 0.0, 0.0), 48_000.0, &grid);
    let lo = ph.iter().cloned().fold(f32::MAX, f32::min);
    assert!(lo < -20.0, "Phaser deepest notch {lo:.1} dB");
}

#[test]
fn lbh_morphs_low_band_high() {
    let f = [125.0, 1000.0, 8000.0];
    let l = mag_db(&params(T::Morph12, 1000.0, 0.3, 0.0), 48_000.0, &f);
    let h = mag_db(&params(T::Morph12, 1000.0, 0.3, 1.0), 48_000.0, &f);
    let b = mag_db(&params(T::Morph12, 1000.0, 0.3, 0.5), 48_000.0, &f);
    assert!(l[0] > l[2] + 30.0 && h[2] > h[0] + 30.0 && b[1] > b[0] + 10.0 && b[1] > b[2] + 10.0, "{l:?} {b:?} {h:?}");
}

#[test]
fn eq_6_ignores_resonance() {
    for k in [T::LowEq6, T::HighEq6] {
        let f = [60.0, 1000.0, 12_000.0];
        let a = mag_db(&params(k, 1000.0, 0.0, 0.8), 48_000.0, &f);
        let b = mag_db(&params(k, 1000.0, 0.9, 0.8), 48_000.0, &f);
        assert!(a.iter().zip(&b).all(|(x, y)| (x - y).abs() < 0.01), "{k:?} {a:?} {b:?}");
    }
}

#[test]
fn clean_mode_lowers_saturation_but_keeps_the_level() {
    let sr = 48_000.0;
    let p = SynthFilterParams { drive: 1.0, ..params(T::SvfLp12, 8000.0, 0.0, 0.0) };
    let thd = |clean: bool| {
        let ex = FilterExtra { pan: 0.5, clean };
        let mut f = StereoSynthFilter::new();
        let y: Vec<f32> = (0..24_000)
            .map(|i| f.process((std::f32::consts::TAU * 200.0 * i as f32 / sr).sin() * 0.5, 0.0, &p, &ex, 0.0, 0.0, 48.0, sr).0)
            .collect();
        let h1 = super::tests::tone_db(&y, 200.0, sr, 0.5);
        let h3 = super::tests::tone_db(&y, 600.0, sr, 0.5);
        (h1, h3 - h1)
    };
    let (g0, d0) = thd(false);
    let (g1, d1) = thd(true);
    assert!(d1 < d0 - 20.0, "harmonics {d0:.1} dB vs clean {d1:.1} dB");
    assert!(g1 > -6.0 && g1 < 18.0, "clean level {g1:.1} dB (driven {g0:.1} dB)");
}

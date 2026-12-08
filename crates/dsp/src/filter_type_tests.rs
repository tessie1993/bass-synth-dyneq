use super::tests::{mag_db, params, peak_hz};
use super::*;
use std::f32::consts::TAU;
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
                    let p = SynthFilterParams {
                        drive: 1.0,
                        ..params(kind, 20.0, res, var)
                    };
                    let ex = FilterExtra {
                        pan: 0.35,
                        clean: false,
                    };
                    let mut f = StereoSynthFilter::new();
                    let mut peak = 0.0_f32;
                    for i in 0..n {
                        let t = i as f32 / n as f32;
                        let oct = (1.0 - (2.0 * t - 1.0).abs()) * 9.97;
                        let x = saw(i, 110.0, sr);
                        let (l, r) = f.process(x, x, &p, &ex, oct, 0.0, 48.0, sr);
                        assert!(
                            l.is_finite() && r.is_finite(),
                            "{kind:?} sr {sr} res {res} var {var}: non-finite at {i}"
                        );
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
            let p = SynthFilterParams {
                drive: 0.3,
                ..params(kind, 800.0, 0.98, var)
            };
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
        assert!(
            run(0.1) > 0.02,
            "{kind:?}: PAN does not change L against R ({})",
            run(0.1)
        );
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
    assert!(
        (l / 4000.0 - 1.0).abs() < 0.08 && (r / 250.0 - 1.0).abs() < 0.08,
        "L {l} Hz, R {r} Hz"
    );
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
        assert!(
            stepped <= smooth * 1.5 + 0.01,
            "{kind:?}: second difference {stepped} with 128-sample steps vs {smooth}"
        );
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
        (T::Ladder6, 6.0),
        (T::Ladder12, 12.0),
        (T::Ladder18, 18.0),
        (T::Ladder24, 24.0),
        (T::SvfLp6, 6.0),
        (T::SvfLp12, 12.0),
        (T::SvfLp18, 18.0),
        (T::SvfLp24, 24.0),
    ] {
        let s = slope(k, 100.0, 1600.0, 3200.0);
        assert!((s - db_oct).abs() < 1.5, "{k:?}: {s:.1} dB/oct");
    }
    for (k, db_oct) in [
        (T::SvfHp6, 6.0),
        (T::SvfHp12, 12.0),
        (T::SvfHp18, 18.0),
        (T::SvfHp24, 24.0),
    ] {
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
    assert!(
        minus[0] > minus[1] + 6.0 && minus[2] > minus[1] + 6.0,
        "Cmb - {minus:?}"
    );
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
    assert!(
        l[0] > l[2] + 30.0 && h[2] > h[0] + 30.0 && b[1] > b[0] + 10.0 && b[1] > b[2] + 10.0,
        "{l:?} {b:?} {h:?}"
    );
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
    let p = SynthFilterParams {
        drive: 1.0,
        ..params(T::SvfLp12, 8000.0, 0.0, 0.0)
    };
    let thd = |clean: bool| {
        let ex = FilterExtra { pan: 0.5, clean };
        let mut f = StereoSynthFilter::new();
        let y: Vec<f32> = (0..24_000)
            .map(|i| {
                f.process(
                    (std::f32::consts::TAU * 200.0 * i as f32 / sr).sin() * 0.5,
                    0.0,
                    &p,
                    &ex,
                    0.0,
                    0.0,
                    48.0,
                    sr,
                )
                .0
            })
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

const SR: f32 = 48_000.0;

fn log_grid(lo: f32, hi: f32, per_oct: f32) -> Vec<f32> {
    let n = ((hi / lo).log2() * per_oct) as usize;
    (0..=n).map(|i| lo * (i as f32 / per_oct).exp2()).collect()
}

/// Expected magnitude-response shape of each type, measured with `response_db` (the display curve's code path).
#[derive(Clone, Copy, Debug)]
enum Shape {
    /// Asymptotic slopes (dB/oct) far below and far above the cutoff: rising below, falling above.
    Slopes(f32, f32),
    /// `Slopes` with a notch at the cutoff.
    SlopesNotch(f32, f32),
    Notch,
    Peak,
    /// Teeth at the cutoff and its harmonics (positive feedback), or between them (negative).
    Comb(bool),
    /// Notches when mixed with the dry signal at this MIX.
    Notches(f32),
    Formant,
    /// Pass filter at DB 0, flat at the centre, boost at the top.
    Eq,
    /// Low-pass at VAR 0, high-pass at VAR 1.
    LowToHigh,
    BandToNotch,
    Flat,
    Ripple,
    LowWithZero,
    Bandreject,
    DjMixer,
    /// Sample and hold: zero-order hold low-pass (true), or the input less it (false).
    Hold(bool),
    /// Ring modulation: checked with sines (sidebands, input removed).
    Ring,
    /// Peaks at the cutoff and its second and third harmonics over a dry floor.
    Harmonics,
}

fn shape(k: T) -> Shape {
    use Shape::*;
    match k {
        T::MgLow6 | T::Ladder6 | T::SvfLp6 | T::Low6 => Slopes(0.0, 6.0),
        T::Ladder12 => Slopes(0.0, 12.0),
        T::Ladder18 => Slopes(0.0, 18.0),
        T::Ladder24 => Slopes(0.0, 24.0),
        T::MgLow12 | T::SvfLp12 | T::Low12 | T::FrenchLp | T::AddBass | T::DistComb1Lp | T::DistComb2Lp => {
            Slopes(0.0, 12.0)
        }
        T::MgLow18 | T::SvfLp18 | T::Low18 | T::Acid18 | T::EmsLadder | T::AcidLadder => Slopes(0.0, 18.0),
        T::MgLow24 | T::SvfLp24 | T::Low24 | T::GermanLp | T::MgLadder | T::MgDirty | T::Scream | T::ScreamLp => {
            Slopes(0.0, 24.0)
        }
        T::SvfHp6 | T::High6 => Slopes(6.0, 0.0),
        T::SvfHp12 | T::High12 => Slopes(12.0, 0.0),
        T::SvfHp18 | T::High18 => Slopes(18.0, 0.0),
        T::SvfHp24 | T::High24 => Slopes(24.0, 0.0),
        T::SvfBp12 | T::Band12 | T::DistComb1Bp | T::DistComb2Bp | T::ScreamBp => Slopes(6.0, 6.0),
        T::Resonator => Harmonics,
        T::SvfBp24 | T::Band24 | T::ExpBpf => Slopes(12.0, 12.0),
        T::DualLh => Slopes(12.0, 12.0),
        T::DualLb => Slopes(6.0, 18.0),
        T::DualLp => Slopes(0.0, 12.0),
        T::DualLn => SlopesNotch(0.0, 12.0),
        T::DualHb => Slopes(18.0, 6.0),
        T::DualHp => Slopes(12.0, 0.0),
        T::DualHn => SlopesNotch(12.0, 0.0),
        T::DualBp => Slopes(6.0, 6.0),
        T::DualBn => SlopesNotch(6.0, 6.0),
        T::DualPp => Slopes(0.0, 0.0),
        T::DualPn | T::DualNn => SlopesNotch(0.0, 0.0),
        T::SvfNotch | T::SvfNotch24 | T::Notch12 | T::Notch24 => Notch,
        T::SvfPeak | T::SvfPeak24 | T::Peak12 | T::Peak24 => Peak,
        T::CombPlus | T::CmbL | T::CmbH | T::CmbHl | T::Comb2 => Comb(true),
        T::CombMinus => Comb(false),
        T::Phaser => Notches(1.0),
        T::FlgL | T::FlgH | T::FlgHl | T::PhsL | T::PhsH | T::PhsHl => Notches(0.5),
        T::Formant | T::FormantI | T::Formant2 | T::Formant3 => Formant,
        T::LowEq6 | T::LowEq12 | T::BandEq12 | T::HighEq6 | T::HighEq12 => Eq,
        T::Morph12 | T::MorphLph | T::MorphLnh | T::Wsp | T::ExpMm => LowToHigh,
        T::MorphBpn => BandToNotch,
        T::Allpasses | T::Diffusor => Flat,
        T::Combs | T::Reverb => Ripple,
        T::PzSvf => LowWithZero,
        T::Bandreject => Bandreject,
        T::DjMixer => DjMixer,
        T::SampHold => Hold(true),
        T::SampHoldMinus => Hold(false),
        T::RingMod | T::RingModI | T::RingModX2 => Ring,
    }
}

fn resp(kind: T, fc: f32, res: f32, var: f32, mix: f32, f: &[f32]) -> Vec<f32> {
    let p = SynthFilterParams {
        mix,
        ..params(kind, fc, res, var)
    };
    let (mut l, mut r) = (vec![0.0; f.len()], vec![0.0; f.len()]);
    response_db(&p, &FilterExtra::default(), SR, f, &mut l, &mut r);
    assert_eq!(l, r, "{kind:?}: centred PAN gives two different curves");
    l
}

fn check_shape(k: T) -> Result<(), String> {
    use Shape::*;
    let r1 = |fc: f32, res: f32, var: f32, f: &[f32]| resp(k, fc, res, var, 1.0, f);
    let near = |a: f32, b: f32, tol: f32, what: &str| {
        if (a - b).abs() <= tol {
            Ok(())
        } else {
            Err(format!("{what}: {a:.1} vs {b:.1}"))
        }
    };
    let ok = |c: bool, what: String| if c { Ok(()) } else { Err(what) };
    let var = match k {
        T::CmbL | T::FlgL | T::PhsL | T::FlgHl | T::PhsHl | T::Diffusor => 1.0,
        T::CmbH | T::FlgH | T::PhsH => 0.0,
        T::Allpasses | T::Combs | T::Reverb | T::AddBass | T::MgDirty | T::ExpMm | T::Wsp | T::Morph12 => 0.0,
        _ if (k as usize) < LEGACY_TYPES => 0.0,
        _ => 0.5,
    };
    match shape(k) {
        Slopes(lo, hi) | SlopesNotch(lo, hi) => {
            let below = r1(2000.0, 0.0, var, &[62.5, 125.0]);
            let above = r1(250.0, 0.0, var, &[2000.0, 4000.0]);
            near(below[1] - below[0], lo, 2.0, "slope below")?;
            near(above[0] - above[1], hi, 2.0, "slope above")?;
            if let SlopesNotch(..) = shape(k) {
                let m = r1(1000.0, 0.0, var, &log_grid(800.0, 1250.0, 96.0));
                let around = r1(1000.0, 0.0, var, &[500.0, 2000.0]);
                let lo = m.iter().cloned().fold(f32::MAX, f32::min);
                ok(
                    lo < around[0].max(around[1]) - 15.0,
                    format!("notch {lo:.1} vs {around:?}"),
                )?;
            }
            Ok(())
        }
        Notch => {
            let m = r1(1000.0, 0.3, var, &log_grid(800.0, 1250.0, 96.0));
            let lo = m.iter().cloned().fold(f32::MAX, f32::min);
            let e = r1(1000.0, 0.3, var, &[60.0, 16_000.0]);
            ok(
                lo < -25.0 && e[0].abs() < 1.5 && e[1].abs() < 1.5,
                format!("notch {lo:.1}, edges {e:?}"),
            )
        }
        Peak => {
            let m = r1(1000.0, 0.5, var, &[1000.0, 60.0, 16_000.0]);
            ok(m[0] > 6.0 && m[1].abs() < 1.5 && m[2].abs() < 1.5, format!("{m:?}"))
        }
        Comb(pos) => {
            let f = if pos {
                [500.0, 750.0, 1000.0]
            } else {
                [250.0, 500.0, 750.0]
            };
            let m = r1(500.0, 0.8, var, &f);
            ok(m[0] > m[1] + 6.0 && m[2] > m[1] + 6.0, format!("{m:?}"))
        }
        Notches(mix) => {
            let m = resp(k, 500.0, 0.0, var, mix, &log_grid(60.0, 8000.0, 24.0));
            let lo = m.iter().cloned().fold(f32::MAX, f32::min);
            ok(lo < -18.0, format!("deepest notch {lo:.1}"))
        }
        Formant => {
            let m = r1(800.0, 0.6, var, &log_grid(150.0, 5000.0, 24.0));
            let peaks = (1..m.len() - 1)
                .filter(|&i| m[i] > m[i - 1] && m[i] >= m[i + 1])
                .count();
            let span = m.iter().cloned().fold(f32::MIN, f32::max) - m.iter().cloned().fold(f32::MAX, f32::min);
            ok(peaks >= 2 && span > 12.0, format!("{peaks} peaks, span {span:.1}"))
        }
        Eq => {
            let band = match k {
                T::LowEq6 | T::LowEq12 => 40.0,
                T::BandEq12 => 1000.0,
                _ => 16_000.0,
            };
            let cut = r1(1000.0, 0.0, 0.0, &[band])[0];
            let flat = r1(1000.0, 0.0, 0.5, &log_grid(30.0, 16_000.0, 2.0));
            let boost = r1(1000.0, 0.0, 1.0, &[band])[0];
            ok(
                cut < -15.0 && flat.iter().all(|v| v.abs() < 0.5) && boost > 15.0,
                format!("cut {cut:.1} boost {boost:.1} flat {flat:?}"),
            )
        }
        LowToHigh => {
            let f = [125.0, 8000.0];
            let lo = r1(1000.0, 0.2, 0.0, &f);
            let hi = r1(1000.0, 0.2, 1.0, &f);
            ok(
                lo[0] > lo[1] + 30.0 && hi[1] > hi[0] + 30.0,
                format!("VAR 0 {lo:?}, VAR 1 {hi:?}"),
            )
        }
        BandToNotch => {
            let f = [125.0, 1000.0, 8000.0];
            let b = r1(1000.0, 0.3, 0.0, &f);
            let n = r1(1000.0, 0.3, 1.0, &f);
            ok(
                b[1] > b[0] + 15.0 && b[1] > b[2] + 15.0 && n[1] < n[0] - 20.0,
                format!("{b:?} {n:?}"),
            )
        }
        Flat => {
            let m = r1(1000.0, 0.5, var, &log_grid(30.0, 16_000.0, 3.0));
            ok(m.iter().all(|v| v.abs() < 1.0), format!("{m:?}"))
        }
        Ripple => {
            let m = r1(400.0, 0.85, var, &log_grid(50.0, 5000.0, 24.0));
            let span = m.iter().cloned().fold(f32::MIN, f32::max) - m.iter().cloned().fold(f32::MAX, f32::min);
            ok(span > 10.0, format!("span {span:.1}"))
        }
        LowWithZero => {
            let m = r1(1000.0, 0.0, 0.0, &log_grid(1600.0, 2500.0, 96.0));
            let zero = m.iter().cloned().fold(f32::MAX, f32::min);
            let e = r1(1000.0, 0.0, 0.0, &[100.0, 16_000.0]);
            ok(
                zero < -30.0 && e[0].abs() < 1.0 && (e[1] + 12.0).abs() < 3.0,
                format!("zero {zero:.1}, {e:?}"),
            )
        }
        Bandreject => {
            let m = r1(1000.0, 0.0, 0.5, &[1000.0, 60.0, 16_000.0]);
            ok(m[0] < -30.0 && m[1] > -3.0 && m[2] > -3.0, format!("{m:?}"))
        }
        DjMixer => {
            let flat = r1(20.0 * 1000f32.sqrt(), 0.0, 0.0, &log_grid(30.0, 10_000.0, 2.0));
            let lp = r1(100.0, 0.0, 0.0, &[30.0, 5000.0]);
            let hp = r1(4000.0, 0.0, 0.0, &[100.0, 16_000.0]);
            ok(
                flat.iter().all(|v| v.abs() < 1.0) && lp[1] < lp[0] - 12.0 && hp[0] < hp[1] - 12.0,
                format!("{lp:?} {hp:?}"),
            )
        }
        Hold(low) => {
            let m = r1(1000.0, 0.0, 0.0, &[100.0, 1950.0]);
            let d = if low { m[0] - m[1] } else { m[1] - m[0] };
            ok(d > 10.0, format!("{m:?}"))
        }
        Harmonics => {
            let m = r1(500.0, 0.8, var, &[500.0, 750.0, 1000.0, 1500.0, 125.0]);
            ok(
                m[0] > m[1] + 6.0 && m[2] > m[1] + 3.0 && m[3] > m[4] + 3.0 && m[0] > m[4] + 6.0,
                format!("{m:?}"),
            )
        }
        Ring => {
            let y = super::tests::run_sine(&params(k, 1000.0, 0.0, 0.5), SR, 300.0, 0.1, 48_000);
            let db = |f: f32| super::tests::tone_db(&y, f, SR, 0.1);
            if k == T::RingModX2 {
                // SPREAD 0.5: carriers at 707 and 1414 Hz; the products sit at their sum and difference +/- 300.
                ok(
                    db(1414.2 - 707.1 + 300.0) > -15.0 && db(300.0) < -40.0,
                    format!("x2 {:.1} {:.1}", db(1007.1), db(300.0)),
                )
            } else {
                let side = [db(700.0), db(1300.0)];
                ok(side[0] > -12.0 && side[1] > -12.0, format!("sidebands {side:?}"))?;
                ok(k != T::RingModI || db(300.0) < -40.0, "input leaks".into())
            }
        }
    }
}

#[test]
fn every_type_has_its_magnitude_response_shape() {
    let mut fails = Vec::new();
    for k in all_types() {
        if let Err(e) = check_shape(k) {
            fails.push(format!("{k:?} ({:?}): {e}", shape(k)));
        }
    }
    assert!(fails.is_empty(), "{}", fails.join("\n"));
}

#[test]
fn display_curve_matches_the_long_impulse_response() {
    let idx: Vec<usize> = (0..CURVE_BINS).step_by(9).collect();
    let f: Vec<f32> = idx.iter().map(|&i| curve_freq(i)).collect();
    for k in all_types() {
        if matches!(shape(k), Shape::Ring | Shape::Hold(_)) {
            continue;
        }
        let p = params(k, 700.0, 0.6, 0.4);
        let want = mag_db(&p, SR, &f);
        let mut curve = vec![0.0; 2 * CURVE_BINS];
        write_curve_db(&p, &FilterExtra::default(), SR, &mut curve);
        for (j, &i) in idx.iter().enumerate() {
            if want[j] > -60.0 {
                assert!(
                    (curve[i] - want[j]).abs() < 0.5,
                    "{k:?} at {:.0} Hz: curve {:.2} dB, impulse {:.2} dB",
                    f[j],
                    curve[i],
                    want[j]
                );
            }
        }
    }
    let p = params(T::SvfLp24, 700.0, 0.0, 0.0);
    let mut c = vec![0.0; 2 * CURVE_BINS];
    write_curve_db(&p, &FilterExtra { pan: 0.0, clean: false }, SR, &mut c);
    let (l, r) = (c[80], c[CURVE_BINS + 80]);
    assert!(
        l > r + 20.0,
        "PAN left raises the left cutoff: {l} vs {r} at {} Hz",
        curve_freq(80)
    );
}

/// High-frequency energy (fourth difference) relative to the signal, with the cutoff offset by `m(i)` octaves.
fn hf_ratio(kind: T, m: impl Fn(usize) -> f32) -> f32 {
    let p = SynthFilterParams {
        drive: 0.4,
        ..params(kind, 900.0, 0.6, 0.5)
    };
    let ex = FilterExtra { pan: 0.4, clean: false };
    let mut f = StereoSynthFilter::new();
    let (mut h, mut e) = (0.0_f64, 0.0_f64);
    let mut y = [0.0_f32; 5];
    for i in 0..48_000 {
        let x = (TAU * 180.0 * i as f32 / SR).sin() * 0.3;
        let o = f.process(x, x, &p, &ex, m(i), 0.0, 48.0, SR).0;
        y = [o, y[0], y[1], y[2], y[3]];
        if i >= 4800 {
            let d4 = y[0] - 4.0 * y[1] + 6.0 * y[2] - 4.0 * y[3] + y[4];
            h += (d4 * d4) as f64;
            e += (o * o) as f64;
        }
    }
    (h / e.max(1e-20)) as f32
}

#[test]
fn a_held_drive_keeps_the_resampled_stage_fully_in() {
    let mut c = Chan::new();
    for (i, drive) in [0.4_f32; 2000]
        .into_iter()
        .chain([0.0; 600])
        .chain([0.4; 600])
        .enumerate()
    {
        let was = c.drv_w;
        c.drive_stage((TAU * 180.0 * i as f32 / SR).sin() * 0.3, 2.8, drive);
        let w = c.drv_w;
        assert!((0.0..=1.0).contains(&w), "sample {i}: weight {w}");
        if was == 1.0 && drive > 0.0 || was == 0.0 && drive == 0.0 {
            assert_eq!(w, was, "sample {i}: the weight leaves its target while DRIVE holds");
        }
    }
}

#[test]
fn per_sample_cutoff_modulation_adds_no_zipper_noise() {
    let lfo = |i: usize| 1.5 * (TAU * 3.0 * i as f32 / SR).sin();
    let mut fails = Vec::new();
    for k in all_types() {
        let moving = hf_ratio(k, lfo);
        let still = [-1.5_f32, -0.75, 0.0, 0.75, 1.5]
            .map(|o| hf_ratio(k, move |_| o))
            .into_iter()
            .fold(0.0_f32, f32::max);
        let stepped = hf_ratio(k, |i| lfo(i / 64 * 64));
        if !(moving.is_finite() && moving <= still * 3.0 + 1e-7 && moving <= stepped * 1.05 + 1e-9) {
            fails.push(format!(
                "{k:?}: HF {moving:.3e} sweeping, {still:.3e} at rest, {stepped:.3e} in 64-sample steps"
            ));
        }
    }
    assert!(fails.is_empty(), "{}", fails.join("\n"));
}

fn render_engine(kind: u8, block: usize) -> Vec<f32> {
    let mut e = crate::BassSynthEngine::new(SR);
    e.init_patch();
    let set = [
        (180, 1.0),
        (181, kind as f32),
        (182, 600.0),
        (183, 0.7),
        (184, 0.5),
        (185, 0.5),
        (188, 0.3),
        (800, 4.0),
        (801, 182.0),
        (802, 0.6),
        (808, 4.0),
        (809, 188.0),
        (810, 0.4),
        (816, 4.0),
        (817, 183.0),
        (818, 0.3),
    ];
    for (id, v) in set {
        e.set_param(id, v);
    }
    e.note_on(36, 0.9);
    let n = 24_000;
    let (mut l, mut r) = (vec![0.0; block], vec![0.0; block]);
    let mut out = Vec::with_capacity(2 * n);
    let mut done = 0;
    while done < n {
        if done == 12_032 {
            e.note_on(43, 0.7);
        }
        e.process_block(&mut l, &mut r);
        for i in 0..block {
            out.push(l[i]);
            out.push(r[i]);
        }
        done += block;
    }
    out
}

#[test]
fn every_type_renders_the_same_with_32_and_128_frame_blocks() {
    for k in 0..NUM_FILTER_TYPES as u8 {
        let a = render_engine(k, 32);
        let b = render_engine(k, 128);
        let e: f32 = a.iter().map(|v| v * v).sum();
        assert!(e > 1e-3, "type {k}: silent");
        let d = a.iter().zip(&b).map(|(x, y)| (x - y).abs()).fold(0.0, f32::max);
        assert!(d == 0.0, "type {k}: 32 vs 128 frame blocks differ by {d}");
    }
}

#[test]
fn menu_order_lists_every_type_once_with_groups_contiguous() {
    let mut seen = [false; NUM_FILTER_TYPES];
    let mut groups: Vec<&str> = Vec::new();
    for &t in FILTER_MENU_ORDER.iter() {
        assert!(!seen[t as usize], "{t} twice");
        seen[t as usize] = true;
        let g = FILTER_TYPE_INFO[t as usize].group;
        if groups.last() != Some(&g) {
            assert!(!groups.contains(&g), "group {g} split");
            groups.push(g);
        }
    }
    assert_eq!(groups, ["Normal", "Multi", "Flanges", "Misc", "New", "Legacy"]);
}

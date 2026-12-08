use super::tests::{cents, params};
use super::*;
use crate::measure::{db, rms};
use std::f64::consts::TAU as TAU64;
use SynthFilterType as T;

/// Response to a 1e-3 impulse, per unit input.
fn impulse(p: &SynthFilterParams, sr: f32, n: usize) -> Vec<f32> {
    let mut f = StereoSynthFilter::new();
    (0..n)
        .map(|i| {
            let x = if i == 0 { 1e-3 } else { 0.0 };
            f.process_sample(x, x, p, 0.0, 0.0, 48.0, sr).0 * 1e3
        })
        .collect()
}

/// |H(f)|^2 of a finite impulse response (Goertzel).
fn power(h: &[f32], f: f64, sr: f32) -> f64 {
    let c = 2.0 * (TAU64 * f / sr as f64).cos();
    let (mut s1, mut s2) = (0.0_f64, 0.0_f64);
    for &v in h {
        let s0 = v as f64 + c * s1 - s2;
        s2 = s1;
        s1 = s0;
    }
    s1 * s1 + s2 * s2 - c * s1 * s2
}

/// Frequency of the largest magnitude within a quarter octave of `fc`: a 1/96-octave grid, then a golden-section
/// search between the neighbours of the best grid point.
fn fine_peak(h: &[f32], fc: f32, sr: f32) -> f64 {
    let at = |lf: f64| power(h, lf.exp(), sr);
    let step = std::f64::consts::LN_2 / 96.0;
    let l0 = (fc as f64).ln();
    let best = (-24..=24)
        .map(|i| l0 + i as f64 * step)
        .fold((l0, f64::MIN), |b, lf| {
            let p = at(lf);
            if p > b.1 {
                (lf, p)
            } else {
                b
            }
        })
        .0;
    let r = (5.0_f64.sqrt() - 1.0) / 2.0;
    let (mut a, mut b) = (best - step, best + step);
    let (mut c, mut d) = (b - r * (b - a), a + r * (b - a));
    let (mut pc, mut pd) = (at(c), at(d));
    for _ in 0..40 {
        if pc > pd {
            b = d;
            d = c;
            pd = pc;
            c = b - r * (b - a);
            pc = at(c);
        } else {
            a = c;
            c = d;
            pc = pd;
            d = a + r * (b - a);
            pd = at(d);
        }
    }
    (0.5 * (a + b)).exp()
}

// With the magnitude peak of each tap solved for (ladder_tune), the peak sits on the cutoff up to f32 rounding
// (well under 0.01 cent). Half a cent is a hundredth of a semitone and a tenth of the pitch just-noticeable
// difference, from 55 Hz to 16 kHz at 44.1 and 48 kHz.
#[test]
fn ladder_resonance_peaks_on_the_cutoff_within_half_a_cent() {
    let cutoffs = [
        55.0_f32, 110.0, 220.0, 440.0, 880.0, 1760.0, 3520.0, 7040.0, 12_000.0, 16_000.0,
    ];
    let mut fails = Vec::new();
    for kind in [
        T::Ladder6,
        T::Ladder12,
        T::Ladder18,
        T::Ladder24,
        T::MgLadder,
        T::EmsLadder,
        T::GermanLp,
        T::AcidLadder,
    ] {
        for res in [0.8, 0.9] {
            for sr in [44_100.0_f32, 48_000.0] {
                for fc in cutoffs {
                    // 80 cycles of the cutoff: the ring is down by more than 120 dB by then
                    let n = (80.0 * sr / fc) as usize + 1024;
                    let h = impulse(&params(kind, fc, res, 0.0), sr, n);
                    let c = cents(fine_peak(&h, fc, sr) as f32, fc);
                    if c.abs() > 0.5 {
                        fails.push(format!("{kind:?} res {res} sr {sr} cutoff {fc}: {c:+.2} cents"));
                    }
                }
            }
        }
    }
    assert!(fails.is_empty(), "{}", fails.join("\n"));
}

/// Frequency from the upward zero crossings (linearly interpolated) of `y`.
fn crossing_hz(y: &[f32], sr: f32) -> f64 {
    let mut first = None;
    let (mut last, mut count) = (0.0_f64, 0usize);
    for (i, w) in y.windows(2).enumerate() {
        let (a, b) = (w[0] as f64, w[1] as f64);
        if a < 0.0 && b >= 0.0 {
            let t = i as f64 + a / (a - b);
            if first.is_none() {
                first = Some(t);
            }
            last = t;
            count += 1;
        }
    }
    (count.max(2) - 1) as f64 * sr as f64 / (last - first.unwrap_or(0.0)).max(1.0)
}

/// Rings `p` with one 0.1 impulse and renders 1.5 s; returns the last two quarter seconds.
fn ring(p: &SynthFilterParams, ex: &FilterExtra, note: f32, sr: f32) -> (Vec<f32>, Vec<f32>) {
    let mut f = StereoSynthFilter::new();
    let n = (1.5 * sr) as usize;
    let y: Vec<f32> = (0..n)
        .map(|i| {
            let x = if i == 0 { 0.1 } else { 0.0 };
            f.process(x, x, p, ex, 0.0, 0.0, note, sr).0
        })
        .collect();
    let (a, b) = (sr as usize, (1.25 * sr) as usize);
    (y[a..b].to_vec(), y[b..].to_vec())
}

// At full resonance the ladders sustain a sine at the cutoff on their own. The level is set by the saturators, so it
// is the same at every cutoff and holds steady; the pitch is within half a cent of the cutoff (four cents on the
// three-pole Acid Ladder, whose saturators between the stages pull it slightly at the top).
#[test]
fn ladders_self_oscillate_at_the_cutoff_with_a_steady_bounded_level() {
    let mut fails = Vec::new();
    for kind in [
        T::Ladder6,
        T::Ladder24,
        T::MgLadder,
        T::EmsLadder,
        T::MgDirty,
        T::GermanLp,
        T::ExpMm,
        T::AcidLadder,
    ] {
        let tol = if kind == T::AcidLadder { 4.0 } else { 0.5 };
        let mut levels = Vec::new();
        for sr in [44_100.0_f32, 48_000.0] {
            for fc in [110.0, 440.0, 1760.0, 7040.0] {
                let (a, b) = ring(&params(kind, fc, 0.98, 0.0), &FilterExtra::default(), 48.0, sr);
                if !b.iter().all(|v| v.is_finite()) {
                    fails.push(format!("{kind:?} sr {sr} cutoff {fc}: not finite"));
                    continue;
                }
                let c = cents(crossing_hz(&b, sr) as f32, fc);
                let (la, lb) = (db(rms(&a)), db(rms(&b)));
                if c.abs() > tol {
                    fails.push(format!("{kind:?} sr {sr} cutoff {fc}: oscillates {c:+.2} cents off"));
                }
                if (la - lb).abs() > 0.1 || !(-30.0..=0.0).contains(&lb) {
                    fails.push(format!("{kind:?} sr {sr} cutoff {fc}: level {la:.2} then {lb:.2} dBFS"));
                }
                levels.push(lb);
            }
        }
        let spread = levels.iter().cloned().fold(f32::MIN, f32::max) - levels.iter().cloned().fold(f32::MAX, f32::min);
        if spread > 0.5 {
            fails.push(format!("{kind:?}: level moves {spread:.2} dB with the cutoff"));
        }
    }
    assert!(fails.is_empty(), "{}", fails.join("\n"));
}

#[test]
fn self_oscillation_follows_the_keyboard() {
    let p = SynthFilterParams {
        keytrack: 1.0,
        ..params(T::Ladder24, 220.0, 0.98, 0.0)
    };
    for note in [36.0_f32, 48.0, 60.0, 72.0] {
        let want = 220.0 * ((note - 48.0) / 12.0).exp2();
        let (_, b) = ring(&p, &FilterExtra::default(), note, 48_000.0);
        let c = cents(crossing_hz(&b, 48_000.0) as f32, want);
        assert!(c.abs() < 0.5, "note {note}: {c:+.2} cents from {want} Hz");
    }
}

// CLEAN keeps the filter linear, so its loop stays just under the oscillation threshold and the ring dies away (an
// oscillation would hold its level from one window to the next).
#[test]
fn clean_mode_ladders_ring_but_do_not_oscillate() {
    let ex = FilterExtra { pan: 0.5, clean: true };
    for kind in [T::Ladder24, T::MgLadder, T::GermanLp, T::AcidLadder] {
        let (a, b) = ring(&params(kind, 440.0, 0.98, 0.0), &ex, 48.0, 48_000.0);
        let (la, lb) = (rms(&a), rms(&b));
        assert!(lb < la * 0.5 && lb < 1e-3, "{kind:?}: {la} then {lb}");
    }
}

// FAT on the MG Low types saturates the resonance path: the resonant peak is tamed, the pass band kept.
#[test]
fn fat_tames_the_mg_low_resonance() {
    let sr: f32 = 48_000.0;
    let level = |fat: f32, hz: f32| {
        let p = params(T::Ladder24, 880.0, 0.9, fat);
        let mut f = StereoSynthFilter::new();
        let y: Vec<f32> = (0..24_000)
            .map(|i| {
                let x = ((110.0 * i as f32 / sr).fract() * 2.0 - 1.0) * 0.8;
                f.process_sample(x, x, &p, 0.0, 0.0, 48.0, sr).0
            })
            .collect();
        db(crate::measure::tone_amp(&y[12_000..], hz, sr))
    };
    let (peak0, peak1) = (level(0.0, 880.0), level(1.0, 880.0));
    let (pass0, pass1) = (level(0.0, 110.0), level(1.0, 110.0));
    assert!(peak1 < peak0 - 3.0, "resonance {peak0:.1} dB, with FAT {peak1:.1} dB");
    assert!(
        (pass1 - pass0).abs() < 1.5,
        "pass band {pass0:.1} dB, with FAT {pass1:.1} dB"
    );
}

/// Expected small-signal response of a ladder type: poles, pass-band gain (input times output gain) and tap weights
/// (loop input, stages 1..4).
fn prototype(kind: T, res: f32, var: f32) -> (usize, f64, [f64; 5]) {
    let (_, _, k, _) = ladder_loop(kind, res, false);
    let k = k as f64;
    let var = var as f64;
    let m3 = |a: f64, b: f64, c: f64| morph3(var as f32, a as f32, b as f32, c as f32) as f64;
    match kind {
        T::Ladder6 => (4, 1.0 + 0.5 * k, [0.0, 1.0, 0.0, 0.0, 0.0]),
        T::Ladder12 => (4, 1.0 + 0.5 * k, [0.0, 0.0, 1.0, 0.0, 0.0]),
        T::Ladder18 => (4, 1.0 + 0.5 * k, [0.0, 0.0, 0.0, 1.0, 0.0]),
        T::Ladder24 | T::MgLadder => (4, 1.0 + 0.5 * k, [0.0, 0.0, 0.0, 0.0, 1.0]),
        T::EmsLadder => (4, 1.0 + 0.4 * k, [0.0, 0.0, 0.0, 1.0, 0.0]),
        T::GermanLp => (4, 1.0 + k, [0.0, 0.0, 0.0, 0.0, 1.0]),
        T::AcidLadder => (3, 1.0 + 2.6 * res as f64, [0.0, 0.0, 0.0, 1.0, 0.0]),
        T::ExpBpf => (4, 1.0 + 0.5 * k, [0.0, 0.0, 4.0, -8.0, 4.0]),
        _ => (
            4,
            1.0 + 0.5 * k,
            [
                m3(0.0, 1.0, 1.0),
                m3(0.0, -2.0, -4.0),
                m3(0.0, 2.0, 6.0),
                m3(0.0, 0.0, -4.0),
                m3(1.0, 0.0, 1.0),
            ],
        ),
    }
}

/// |H| in dB of the analog prototype G sum(w_i (1 + s)^(n - i)) / ((1 + s)^n + k), with s = j W / Ws where W and Ws are
/// the frequency and the stage frequency pre-warped for the doubled rate (the bilinear map of the TPT stages).
fn prototype_db(kind: T, res: f32, var: f32, fc: f32, f: f32, sr: f32) -> f64 {
    let (poles, k_osc, k, zeros) = ladder_loop(kind, res, false);
    let (n, gain, w) = prototype(kind, res, var);
    let fs2 = 2.0 * sr as f64;
    let ws = (std::f64::consts::PI * fc as f64 / fs2).tan() * ladder_tune(k, k_osc, poles, zeros) as f64;
    let x = (std::f64::consts::PI * f as f64 / fs2).tan() / ws;
    // complex (1 + j x)^e
    let pw = |e: usize| {
        let (mut re, mut im) = (1.0_f64, 0.0_f64);
        for _ in 0..e {
            (re, im) = (re - im * x, im + re * x);
        }
        (re, im)
    };
    let (mut nr, mut ni) = (0.0, 0.0);
    for (i, &wi) in w.iter().enumerate().take(n + 1) {
        let (r, j) = pw(n - i);
        nr += wi * r;
        ni += wi * j;
    }
    let (dr, di) = pw(n);
    let dr = dr + k as f64;
    10.0 * (gain * gain * (nr * nr + ni * ni) / (dr * dr + di * di)).log10()
}

// Below the saturators' range every ladder is its analog prototype, bilinear-mapped at the doubled rate: within
// 0.05 dB wherever the response is above -60 dB, up to 0.4 of the sample rate (the half-band filters are flat to 1e-7
// dB there).
#[test]
fn ladder_small_signal_response_matches_the_analog_prototype() {
    let sr: f32 = 48_000.0;
    let freqs: Vec<f32> = (0..=60)
        .map(|i| 30.0 * (i as f32 / 60.0 * (0.4 * sr / 30.0).log2()).exp2())
        .collect();
    let mut fails = Vec::new();
    for (kind, var) in [
        (T::Ladder6, 0.0),
        (T::Ladder12, 0.0),
        (T::Ladder18, 0.0),
        (T::Ladder24, 0.0),
        (T::MgLadder, 0.0),
        (T::EmsLadder, 0.0),
        (T::GermanLp, 0.0),
        (T::AcidLadder, 0.0),
        (T::ExpMm, 0.0),
        (T::ExpMm, 0.5),
        (T::ExpMm, 1.0),
        (T::ExpBpf, 0.0),
    ] {
        for res in [0.0, 0.5, 0.9] {
            for fc in [200.0, 2000.0, 8000.0] {
                let h = impulse(&params(kind, fc, res, var), sr, 32_768);
                for &f in &freqs {
                    let want = prototype_db(kind, res, var, fc, f, sr);
                    let got = 10.0 * power(&h, f as f64, sr).max(1e-30).log10();
                    if want > -60.0 && (got - want).abs() > 0.05 {
                        fails.push(format!("{kind:?} var {var} res {res} cutoff {fc} at {f:.0} Hz: {got:.3} dB, prototype {want:.3} dB"));
                    }
                }
            }
        }
    }
    assert!(fails.is_empty(), "{}", fails.join("\n"));
}

const ALIAS_N: usize = 32_768;
/// 2799 / 32768 of 48 kHz, about 4.1 kHz: odd, so no alias lands on a harmonic's bin.
const ALIAS_BIN: usize = 2799;

/// Energy outside the harmonics (DC included) over the fundamental's, in dB, for a signal periodic in ALIAS_N samples
/// whose fundamental is on bin ALIAS_BIN. Every harmonic and every alias falls on a bin, so nothing leaks.
fn alias_dbc(y: &[f32]) -> f32 {
    let n = ALIAS_N as f64;
    let sr = n as f32;
    let total: f64 = y.iter().map(|&v| v as f64 * v as f64).sum();
    let mean = y.iter().map(|&v| v as f64).sum::<f64>() / n;
    let bin = |b: usize| 2.0 * power(y, b as f64, sr) / n;
    let fund = bin(ALIAS_BIN);
    let harmonics: f64 = (1..)
        .map(|h| h * ALIAS_BIN)
        .take_while(|&b| b < ALIAS_N / 2)
        .map(bin)
        .sum();
    let rest = (total - n * mean * mean - harmonics).max(1e-30);
    (10.0 * (rest / fund).log10()) as f32
}

/// A 0.9 sine on bin ALIAS_BIN, exactly periodic in ALIAS_N samples.
fn alias_tone(i: usize) -> f32 {
    (0.9 * (TAU64 * ((i * ALIAS_BIN) % ALIAS_N) as f64 / ALIAS_N as f64).sin()) as f32
}

/// ALIAS_N samples of `alias_tone` at 48 kHz through `p`, after a settling run of a quarter period.
fn driven_tone(p: &SynthFilterParams) -> Vec<f32> {
    let mut f = StereoSynthFilter::new();
    let mut run = |i: usize| {
        f.process_sample(alias_tone(i), alias_tone(i), p, 0.0, 0.0, 48.0, 48_000.0)
            .0
    };
    for i in 0..ALIAS_N / 4 {
        run(i);
    }
    (ALIAS_N / 4..ALIAS_N / 4 + ALIAS_N).map(run).collect()
}

// Full drive on a 4.1 kHz tone with the cutoff open at 16 kHz. A saturator at the base rate folds the tone's upper
// harmonics back to about -23 dBc; the ladders saturate at twice the rate (their input stage at four times) behind
// half-band filters. The MG Low types drive their loop below its clipping point and stay near the numerical floor;
// the types with a hard input stage are limited by its harmonics above twice the rate.
#[test]
fn driven_ladders_keep_aliasing_down() {
    let naive: Vec<f32> = (0..ALIAS_N).map(|i| sat(5.5 * alias_tone(i))).collect();
    let base_rate = alias_dbc(&naive);
    assert!(
        base_rate > -30.0,
        "the measurement sees base-rate aliasing: {base_rate:.1} dBc"
    );
    let mut fails = Vec::new();
    for (kind, limit) in [
        (T::Ladder6, -90.0),
        (T::Ladder12, -90.0),
        (T::Ladder18, -90.0),
        (T::Ladder24, -90.0),
        (T::MgLadder, -66.0),
        (T::EmsLadder, -66.0),
        (T::GermanLp, -66.0),
        (T::AcidLadder, -54.0),
        (T::MgDirty, -54.0),
        (T::ExpMm, -54.0),
    ] {
        let p = SynthFilterParams {
            drive: 1.0,
            ..params(kind, 16_000.0, 0.0, 0.0)
        };
        let a = alias_dbc(&driven_tone(&p));
        if a.is_nan() || a > limit {
            fails.push(format!(
                "{kind:?}: aliases at {a:.1} dBc (limit {limit} dBc, base rate {base_rate:.1})"
            ));
        }
    }
    assert!(fails.is_empty(), "{}", fails.join("\n"));
}

// Every combination of extremes, with a loud input and the cutoff swept six octaves either way at audio rate: the
// output stays finite and inside the output stage's range, at any sample rate.
#[test]
fn ladders_survive_extremes_at_any_sample_rate() {
    let ladders = (0..NUM_FILTER_TYPES as u8).map(T::from_u8).filter(|k| k.is_ladder());
    for kind in ladders {
        for sr in [22_050.0, 44_100.0, 96_000.0, 192_000.0] {
            for (res, drive, var, clean, cut) in [
                (0.0, 0.0, 0.0, false, 20.0),
                (0.98, 1.0, 1.0, false, 20_000.0),
                (0.98, 0.0, 0.0, false, 20.0),
                (0.98, 1.0, 0.0, true, 1000.0),
                (0.5, 1.0, 1.0, true, 20_000.0),
                (0.98, 1.0, 1.0, false, 1000.0),
            ] {
                let p = SynthFilterParams {
                    drive,
                    ..params(kind, cut, res, var)
                };
                let ex = FilterExtra { pan: 0.0, clean };
                let mut f = StereoSynthFilter::new();
                let mut peak = 0.0_f32;
                for i in 0..6000 {
                    let x = ((97.0 * i as f32 / sr).fract() * 2.0 - 1.0) * 8.0;
                    let m = 6.0 * (TAU * 2000.0 * i as f32 / sr).sin();
                    let (l, r) = f.process(x, -x, &p, &ex, m, 0.5, 48.0, sr);
                    assert!(
                        l.is_finite() && r.is_finite(),
                        "{kind:?} sr {sr} res {res} drive {drive} var {var} clean {clean}: not finite at {i}"
                    );
                    peak = peak.max(l.abs()).max(r.abs());
                }
                assert!(peak <= 4.0, "{kind:?} sr {sr} res {res}: peak {peak}");
            }
        }
    }
}

// The state-variable types are the trapezoidal (TPT) SVF. With a fixed cutoff the low-pass and high-pass resonate
// to 1 / (k * sqrt(1 - k^2 / 4)), just above the band-pass bound 1 / k.
#[test]
fn tpt_svf_static_resonance_peaks_match_the_analog_prototype() {
    let sr: f32 = 48_000.0;
    for k in [0.02_f32, 0.06, 0.5] {
        let kd = k as f64;
        let want = 1.0 / (kd * (1.0 - kd * kd / 4.0).sqrt());
        let r = (1.0 - kd * kd / 2.0).sqrt();
        for fc in [100.0_f32, 1000.0, 8000.0] {
            let g = tan_g(fc, sr);
            for (high, ratio) in [(false, r), (true, 1.0 / r)] {
                let f = sr as f64 / std::f64::consts::PI * (g as f64 * ratio).atan();
                let mut s = SvfCore::default();
                let mut peak = 0.0_f64;
                for i in 0..192_000 {
                    let x = (TAU64 * f * i as f64 / sr as f64).sin() as f32;
                    let (lp, _, hp) = s.tick(x, g, k);
                    if i >= 144_000 {
                        peak = peak.max(if high { hp } else { lp }.abs() as f64);
                    }
                }
                let err = (peak / want - 1.0).abs();
                assert!(err < 1e-3, "k {k} fc {fc} high {high}: peak {peak} want {want}");
            }
        }
    }
}

// Swept five octaves at up to 11 kHz with the least damping any type uses, every output stays finite, the band-pass
// never rings above its resonance bound 1 / k, and all three fall silent once the input stops.
#[test]
fn tpt_svf_stays_stable_under_audio_rate_cutoff_modulation() {
    let sr: f32 = 48_000.0;
    for k in [0.02_f32, 0.06, 0.5] {
        for rate in [50.0_f32, 1000.0, 3000.0, 11_000.0] {
            for depth in [2.0_f32, 5.0] {
                let mut s = SvfCore::default();
                let (mut peak, mut tail) = (0.0_f32, 0.0_f32);
                for i in 0..96_000 {
                    let t = i as f32 / sr;
                    let fc = (1000.0 * (depth * (TAU * rate * t).sin()).exp2()).clamp(10.0, 0.45 * sr);
                    let x = if i < 48_000 { (TAU * 997.0 * t).sin() } else { 0.0 };
                    let (lp, bp, hp) = s.tick(x, tan_g(fc, sr), k);
                    assert!(lp.is_finite() && bp.is_finite() && hp.is_finite());
                    if i < 48_000 {
                        peak = peak.max(bp.abs());
                    } else if i >= 91_200 {
                        tail = tail.max(lp.abs().max(bp.abs()).max(hp.abs()));
                    }
                }
                assert!(
                    peak <= 1.0 / k,
                    "k {k} rate {rate} depth {depth}: band-pass peak {peak}"
                );
                assert!(tail < 1e-6, "k {k} rate {rate} depth {depth}: still {tail} after 1 s");
            }
        }
    }
}

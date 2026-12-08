//! Period (pitch) analysis for wavetable import: the cumulative mean normalised difference of a
//! window against itself (difference function from an FFT correlation), first dip under a threshold,
//! refined between samples. Periods from 32 to 4096 samples.

use alloc::vec;
use alloc::vec::Vec;
use bass_synth_dsp::math::fft_in_place;

pub const MIN_PERIOD: usize = 32;
pub const MAX_PERIOD: usize = 4096;
const THRESHOLD: f64 = 0.15;
const ACCEPT: f64 = 0.4;
const SILENCE: f64 = 1e-8;
/// Windows the whole-file average looks at.
const AVERAGE_WINDOWS: usize = 24;

/// Period in samples of `x[at..]`, looking at lags up to `max_lag`; None for silence or no pitch.
pub fn period_at(x: &[f32], at: usize, max_lag: usize) -> Option<f64> {
    let max_lag = max_lag.min(MAX_PERIOD).min(x.len().saturating_sub(at) / 2);
    if max_lag <= MIN_PERIOD + 2 {
        return None;
    }
    let w = max_lag;
    let win = &x[at..at + 2 * w];
    let e0: f64 = win[..w].iter().map(|v| (*v as f64) * (*v as f64)).sum();
    if e0 / (w as f64) < SILENCE {
        return None;
    }
    let n = (4 * w).next_power_of_two();
    let (mut ar, mut ai) = (vec![0.0f32; n], vec![0.0f32; n]);
    let (mut br, mut bi) = (vec![0.0f32; n], vec![0.0f32; n]);
    ar[..w].copy_from_slice(&win[..w]);
    br[..2 * w].copy_from_slice(win);
    fft_in_place(&mut ar, &mut ai, false);
    fft_in_place(&mut br, &mut bi, false);
    // conj(A) * B -> correlation c(t) = sum_j a_j b_(j+t)
    for k in 0..n {
        let (re, im) = (ar[k] * br[k] + ai[k] * bi[k], ar[k] * bi[k] - ai[k] * br[k]);
        br[k] = re;
        bi[k] = im;
    }
    fft_in_place(&mut br, &mut bi, true);
    let mut energy = vec![0.0f64; 2 * w + 1];
    for (i, v) in win.iter().enumerate() {
        energy[i + 1] = energy[i] + (*v as f64) * (*v as f64);
    }
    let mut d = vec![1.0f64; max_lag + 1];
    let mut running = 0.0;
    for t in 1..=max_lag {
        let et = energy[t + w] - energy[t];
        let diff = (e0 + et - 2.0 * br[t] as f64).max(0.0);
        running += diff;
        d[t] = if running > 0.0 { diff * t as f64 / running } else { 1.0 };
    }
    let mut pick = None;
    let mut t = MIN_PERIOD;
    while t < max_lag {
        if d[t] < THRESHOLD {
            while t + 1 < max_lag && d[t + 1] < d[t] {
                t += 1;
            }
            pick = Some(t);
            break;
        }
        t += 1;
    }
    let t = match pick {
        Some(t) => t,
        None => {
            let (t, v) = (MIN_PERIOD..max_lag)
                .map(|t| (t, d[t]))
                .fold((0, f64::MAX), |a, b| if b.1 < a.1 { b } else { a });
            if v > ACCEPT {
                return None;
            }
            t
        }
    };
    let (a, b, c) = (d[t - 1], d[t], d[t + 1]);
    let den = a - 2.0 * b + c;
    let shift = if den.abs() > 1e-12 {
        (0.5 * (a - c) / den).clamp(-0.5, 0.5)
    } else {
        0.0
    };
    Some(t as f64 + shift)
}

/// Median period of evenly spaced windows across the whole signal.
pub fn average_period(x: &[f32]) -> Option<f64> {
    let span = (2 * MAX_PERIOD).min(x.len());
    let free = x.len() - span;
    let count = if free == 0 { 1 } else { AVERAGE_WINDOWS };
    let mut found: Vec<f64> = (0..count)
        .filter_map(|i| {
            let at = if count == 1 { 0 } else { free * i / (count - 1) };
            period_at(x, at, MAX_PERIOD)
        })
        .collect();
    if found.is_empty() {
        return None;
    }
    found.sort_by(|a, b| a.total_cmp(b));
    Some(found[found.len() / 2])
}

/// Period at every `hop` samples (index k covers `x[k * hop..]`, lags up to `max_lag`); gaps
/// without a pitch take the last found value. None when no window has a pitch.
pub fn period_map(x: &[f32], hop: usize, max_lag: usize) -> Option<Vec<f64>> {
    let hop = hop.max(1);
    let max_lag = max_lag.clamp(MIN_PERIOD + 3, MAX_PERIOD);
    let n = x.len().div_ceil(hop).max(1);
    let raw: Vec<Option<f64>> = (0..n)
        .map(|k| {
            let at = (k * hop).min(x.len().saturating_sub(2 * max_lag));
            period_at(x, at, max_lag)
        })
        .collect();
    let first = raw.iter().find_map(|p| *p)?;
    let mut last = first;
    Some(
        raw.into_iter()
            .map(|p| {
                if let Some(v) = p {
                    last = v;
                }
                last
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saw(n: usize, period: f64) -> Vec<f32> {
        (0..n)
            .map(|i| {
                let p = (i as f64 / period).fract();
                (0.8 * (1.0 - 2.0 * p)) as f32
            })
            .collect()
    }

    fn rich(n: usize, period: f64) -> Vec<f32> {
        (0..n)
            .map(|i| {
                let ph = core::f64::consts::TAU * i as f64 / period;
                (0.5 * ph.sin() + 0.3 * (2.0 * ph).sin() + 0.2 * (3.0 * ph + 0.4).sin()) as f32
            })
            .collect()
    }

    #[test]
    fn finds_fixed_periods() {
        for &p in &[100.0, 441.0, 1348.5, 2048.0, 3000.0] {
            let got = average_period(&rich(30_000, p)).unwrap();
            assert!((got - p).abs() < 0.02 * p, "{} -> {}", p, got);
            let got = average_period(&saw(30_000, p)).unwrap();
            assert!((got - p).abs() < 0.02 * p, "saw {} -> {}", p, got);
        }
    }

    #[test]
    fn silence_and_noise_have_no_pitch() {
        assert_eq!(average_period(&vec![0.0; 20_000]), None);
        assert_eq!(period_at(&[0.5; 10], 0, 4096), None);
        let mut s = 12345u32;
        let noise: Vec<f32> = (0..20_000)
            .map(|_| {
                s = s.wrapping_mul(1_103_515_245).wrapping_add(12345);
                (s >> 16) as f32 / 32768.0 - 1.0
            })
            .collect();
        assert_eq!(period_at(&noise, 0, 4096), None);
    }

    #[test]
    fn map_follows_a_glide() {
        let mut x = rich(20_000, 200.0);
        x.extend(rich(20_000, 300.0));
        let map = period_map(&x, 4096, 600).unwrap();
        assert!((map[0] - 200.0).abs() < 4.0);
        assert!((map[map.len() - 1] - 300.0).abs() < 6.0);
    }
}

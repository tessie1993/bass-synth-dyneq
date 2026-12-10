//! Spectral oscillator analysis (done once when a sample loads) and grain window tables.

use crate::math::{fft_in_place, hann_window};
use std::f32::consts::{PI, TAU};
use std::sync::OnceLock;

/// Harmonics kept per analysis frame.
pub const SPEC_H: usize = 48;
pub const SPEC_MAX_FRAMES: usize = 256;
const SPEC_FFT: usize = 2048;

/// Harmonic magnitudes of `buf`, whose fundamental repeats `cycles` times over the buffer.
/// Returns `frames * SPEC_H` amplitudes (frame-major) and the frame count.
pub fn analyze(buf: &[f32], cycles: f32) -> (Vec<f32>, usize) {
    let len = buf.len();
    if len < 16 || !(cycles > 0.0) {
        return (vec![0.0; SPEC_H], 1);
    }
    let mut n = SPEC_FFT;
    while n > 64 && n > len {
        n >>= 1;
    }
    let f0 = cycles / len as f32;
    let frames = (len / 256).clamp(1, SPEC_MAX_FRAMES);
    let win = hann_window(n);
    let wsum: f32 = win.iter().sum();
    let mut re = vec![0.0_f32; n];
    let mut im = vec![0.0_f32; n];
    let mut out = vec![0.0_f32; frames * SPEC_H];
    let half_win = (0.4 * f0 * n as f32).max(1.0);
    for f in 0..frames {
        let center = if frames == 1 {
            len / 2
        } else {
            f * (len - 1) / (frames - 1)
        };
        for i in 0..n {
            let idx = center as isize + i as isize - (n / 2) as isize;
            re[i] = if idx >= 0 && (idx as usize) < len {
                buf[idx as usize] * win[i]
            } else {
                0.0
            };
            im[i] = 0.0;
        }
        fft_in_place(&mut re, &mut im, false);
        for h in 1..=SPEC_H {
            let bin = h as f32 * f0 * n as f32;
            if bin >= n as f32 * 0.5 - 1.0 {
                break;
            }
            let lo = (bin - half_win).floor().max(1.0) as usize;
            let hi = ((bin + half_win).ceil() as usize).min(n / 2 - 1);
            let mut best = 0.0_f32;
            for k in lo..=hi {
                best = best.max((re[k] * re[k] + im[k] * im[k]).sqrt());
            }
            out[f * SPEC_H + h - 1] = best * 2.0 / wsum;
        }
    }
    (out, frames)
}

/// Single-cycle table length used for resynthesis: read with linear interpolation, its images of
/// the top harmonic sit 40 dB under it.
pub const SPEC_TAB: usize = 512;

/// One cycle of `sum(amps[h] * sin((h + 1) * t))`, with a wrap-around guard sample. Each harmonic is
/// raised by what a linear read of the table takes from it.
pub fn build_table(amps: &[f32; SPEC_H], out: &mut [f32; SPEC_TAB + 1]) {
    static LIFT: OnceLock<[f32; SPEC_H]> = OnceLock::new();
    let lift = LIFT.get_or_init(|| {
        core::array::from_fn(|h| {
            let x = std::f64::consts::PI * (h + 1) as f64 / SPEC_TAB as f64;
            let s = x.sin() / x;
            (1.0 / (s * s)) as f32
        })
    });
    let mut re = [0.0_f32; SPEC_TAB];
    let mut im = [0.0_f32; SPEC_TAB];
    let half = SPEC_TAB as f32 * 0.5;
    for (h, (a, l)) in amps.iter().zip(lift).enumerate() {
        im[h + 1] = -a * l * half;
        im[SPEC_TAB - h - 1] = a * l * half;
    }
    fft_in_place(&mut re, &mut im, true);
    out[..SPEC_TAB].copy_from_slice(&re);
    out[SPEC_TAB] = re[0];
}

pub const NUM_SPEC_FILTERS: u8 = 5;

/// Spectral filter response at `f` Hz for cutoff `fc`: 0 LP, 1 HP, 2 BP, 3 Notch, 4 Comb.
#[inline(always)]
pub fn filter_mask(kind: u8, f: f32, fc: f32) -> f32 {
    let r = f / fc.max(1.0);
    match kind {
        1 => 1.0 / (1.0 + (1.0 / r.max(1e-6)).powi(8)).sqrt(),
        2 => {
            let d = r.max(1e-6).log2();
            (-2.0 * d * d).exp()
        }
        3 => {
            let d = r.max(1e-6).log2();
            1.0 - (-2.0 * d * d).exp()
        }
        4 => 0.5 + 0.5 * (TAU * r).cos(),
        _ => 1.0 / (1.0 + r.powi(8)).sqrt(),
    }
}

pub const NUM_GRAIN_WINDOWS: usize = 10;
pub const WINDOW_LEN: usize = 256;

/// Hann, Welch, Gaussian, Blackman-Harris, Sinc, Tukey, Triangle, Trapezoid, Exp Dec, Exp Dec Rev.
pub fn grain_window(shape: usize, u: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    let x = 2.0 * u - 1.0;
    match shape {
        1 => 1.0 - x * x,
        2 => {
            // lowered and rescaled so the grain starts and ends at zero instead of a 4 % step
            let edge = (-0.5_f32 / (0.4 * 0.4)).exp();
            (((-0.5 * (x / 0.4).powi(2)).exp() - edge) / (1.0 - edge)).max(0.0)
        }
        3 => {
            let a = TAU * u;
            0.35875 - 0.48829 * a.cos() + 0.14128 * (2.0 * a).cos() - 0.01168 * (3.0 * a).cos()
        }
        4 => {
            let t = 3.0 * PI * x;
            let s = if t.abs() < 1e-4 { 1.0 } else { t.sin() / t };
            s * 0.5 * (1.0 + (PI * x).cos())
        }
        5 => {
            let a = 0.5;
            if u < a * 0.5 {
                0.5 * (1.0 - (TAU * u / a).cos())
            } else if u > 1.0 - a * 0.5 {
                0.5 * (1.0 - (TAU * (1.0 - u) / a).cos())
            } else {
                1.0
            }
        }
        6 => 1.0 - x.abs(),
        7 => ((1.0 - x.abs()) * 4.0).min(1.0),
        8 => (u * 100.0).min(1.0) * (-5.0 * u).exp(),
        9 => ((1.0 - u) * 100.0).min(1.0) * (-5.0 * (1.0 - u)).exp(),
        _ => 0.5 * (1.0 - (TAU * u).cos()),
    }
}

pub fn build_window_tables() -> Vec<f32> {
    let mut t = vec![0.0; NUM_GRAIN_WINDOWS * (WINDOW_LEN + 1)];
    for s in 0..NUM_GRAIN_WINDOWS {
        for i in 0..=WINDOW_LEN {
            t[s * (WINDOW_LEN + 1) + i] = grain_window(s, i as f32 / WINDOW_LEN as f32);
        }
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn analysis_recovers_harmonic_amplitudes() {
        let len = 8192;
        let cycles = 32.0;
        let buf: Vec<f32> = (0..len)
            .map(|i| {
                let t = i as f32 / len as f32;
                0.8 * (TAU * cycles * t).sin() + 0.3 * (TAU * 3.0 * cycles * t).sin()
            })
            .collect();
        let (amps, frames) = analyze(&buf, cycles);
        assert_eq!(frames, 32);
        let mid = &amps[16 * SPEC_H..17 * SPEC_H];
        assert!((mid[0] - 0.8).abs() < 0.05, "h1 {}", mid[0]);
        assert!(mid[1] < 0.02, "h2 {}", mid[1]);
        assert!((mid[2] - 0.3).abs() < 0.03, "h3 {}", mid[2]);
    }

    #[test]
    fn table_holds_the_requested_harmonics() {
        let mut amps = [0.0; SPEC_H];
        amps[0] = 0.5;
        amps[2] = 0.25;
        let mut t = [0.0; SPEC_TAB + 1];
        build_table(&amps, &mut t);
        for (i, v) in t.iter().enumerate().take(SPEC_TAB) {
            let x = TAU * i as f32 / SPEC_TAB as f32;
            assert!((v - (0.5 * x.sin() + 0.25 * (3.0 * x).sin())).abs() < 1e-4, "{i}");
        }
        assert_eq!(t[SPEC_TAB], t[0]);
    }

    #[test]
    fn filter_masks_pass_and_stop() {
        assert!(filter_mask(0, 100.0, 1000.0) > 0.99 && filter_mask(0, 4000.0, 1000.0) < 0.01);
        assert!(filter_mask(1, 100.0, 1000.0) < 0.01 && filter_mask(1, 4000.0, 1000.0) > 0.99);
        assert!(filter_mask(2, 1000.0, 1000.0) > 0.99 && filter_mask(2, 8000.0, 1000.0) < 0.01);
        assert!(filter_mask(3, 1000.0, 1000.0) < 0.01);
    }

    #[test]
    fn grain_windows_are_bounded_and_distinct() {
        for s in 0..NUM_GRAIN_WINDOWS {
            for i in 0..=100 {
                let w = grain_window(s, i as f32 / 100.0);
                assert!((-0.25..=1.001).contains(&w), "shape {s} {w}");
            }
        }
        assert!(grain_window(8, 0.1) > grain_window(9, 0.1));
        assert!(grain_window(7, 0.5) == 1.0 && grain_window(6, 0.25) < 0.6);
    }

    #[test]
    fn every_window_starts_and_ends_at_zero_except_exp_shapes() {
        for s in 0..NUM_GRAIN_WINDOWS {
            let (a, b) = (grain_window(s, 0.0), grain_window(s, 1.0));
            match s {
                8 => assert!(a.abs() < 1e-4, "shape {s} starts at {a}"),
                9 => assert!(b.abs() < 1e-4, "shape {s} ends at {b}"),
                _ => assert!(a.abs() < 1e-4 && b.abs() < 1e-4, "shape {s}: {a} .. {b}"),
            }
        }
        assert!((grain_window(2, 0.5) - 1.0).abs() < 1e-6);
    }
}

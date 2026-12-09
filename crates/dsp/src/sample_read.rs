//! Band-limited reads of recorded audio at any speed, for Sample, Granular and Multisample playback.
//!
//! A Kaiser-windowed sinc of 5 zero crossings each side (about 12 taps at unity), tabulated at 256
//! points per crossing and read with linear interpolation between points. Reading faster than the
//! recording (`stretch` > 1) widens the kernel by `stretch` so its cutoff follows the output Nyquist.
//! At or below the recorded speed nothing can alias, so a longer kernel (10 crossings, about 21 taps)
//! with its cutoff at 0.95 of Nyquist keeps the top octave: -0.2 dB at 0.40 of the output rate.
//! Library samples keep octave-decimated copies (`build_mips`), so the stretch there stays below 2 and a
//! read costs at most about 24 taps; multisample zones stretch up to `MAX_STRETCH`.
//! Measured: aliases landing below 0.4 of the output rate stay under -66 dB.

use std::sync::OnceLock;

const ZC: usize = 5;
const RES: usize = 256;
const BETA: f64 = 6.5;
/// Cutoff as a fraction of the output Nyquist.
const PASS: f64 = 0.85;
/// The kernel for reads at or below the recorded speed.
const ZC_LONG: usize = 10;
const BETA_LONG: f64 = 6.5;
const PASS_LONG: f64 = 0.95;
/// Stretches up to this read with the long kernel (float noise around the recorded speed included).
const LONG_UP_TO: f32 = 1.001;
/// Widest kernel: reads faster than this many source frames per output sample alias above it.
pub const MAX_STRETCH: f32 = 4.0;
/// Decimated copies kept per library sample (reads up to 2^MAX_MIPS x the recorded speed stay clean).
pub const MAX_MIPS: usize = 8;

fn bessel_i0(x: f64) -> f64 {
    let (mut sum, mut term, q) = (1.0, 1.0, x * x / 4.0);
    for k in 1..40 {
        term *= q / (k * k) as f64;
        sum += term;
        if term < 1e-12 * sum {
            break;
        }
    }
    sum
}

/// Kaiser-windowed sinc: `zc` zero crossings each side, shape `beta`.
fn kernel(zc: usize, beta: f64) -> Vec<f32> {
    let norm = bessel_i0(beta);
    (0..=zc * RES + 1)
        .map(|k| {
            let x = k as f64 / RES as f64;
            if x >= zc as f64 {
                return 0.0;
            }
            let px = std::f64::consts::PI * x;
            let sinc = if k == 0 { 1.0 } else { px.sin() / px };
            let r = x / zc as f64;
            (sinc * bessel_i0(beta * (1.0 - r * r).sqrt()) / norm) as f32
        })
        .collect()
}

fn table() -> &'static [f32] {
    static TABLE: OnceLock<Vec<f32>> = OnceLock::new();
    TABLE.get_or_init(|| kernel(ZC, BETA))
}

fn table_long() -> &'static [f32] {
    static TABLE: OnceLock<Vec<f32>> = OnceLock::new();
    TABLE.get_or_init(|| kernel(ZC_LONG, BETA_LONG))
}

/// Builds the kernel table now, so the first read on the audio thread does not allocate.
pub fn warm() {
    table();
    table_long();
}

/// Calls `f(frame, weight)` for each kernel tap around `pos`; returns the weight sum.
#[inline(always)]
pub fn taps(pos: f64, stretch: f32, mut f: impl FnMut(i64, f32)) -> f32 {
    let stretch = stretch.clamp(1.0, MAX_STRETCH);
    let (t, zc, pass) = if stretch <= LONG_UP_TO {
        (table_long(), ZC_LONG, PASS_LONG)
    } else {
        (table(), ZC, PASS)
    };
    let scale = pass / stretch as f64;
    let reach = zc as f64 / scale;
    let lo = (pos - reach).ceil() as i64;
    let hi = (pos + reach).floor() as i64;
    let step = scale * RES as f64;
    let mut x = (pos - lo as f64) * step;
    let mut sum = 0.0_f32;
    for i in lo..=hi {
        let ax = x.abs();
        let k = ax as usize;
        if k < zc * RES {
            let w = t[k] + (t[k + 1] - t[k]) * (ax - k as f64) as f32;
            f(i, w);
            sum += w;
        }
        x -= step;
    }
    if sum.abs() < 1e-6 {
        1.0
    } else {
        sum
    }
}

/// One band-limited read: `at(frame)` supplies the frames (edge and loop handling are the caller's).
#[inline(always)]
pub fn read(pos: f64, stretch: f32, at: impl Fn(i64) -> f32) -> f32 {
    let mut acc = 0.0_f32;
    let sum = taps(pos, stretch, |i, w| acc += at(i) * w);
    acc / sum
}

/// Octave-decimated copies of `src`: level 1 holds half the frames, level 2 a quarter, and so on.
pub fn build_mips(src: &[f32]) -> Vec<Vec<f32>> {
    let mut out: Vec<Vec<f32>> = Vec::new();
    while out.len() < MAX_MIPS {
        let prev = out.last().map_or(src, |v| v.as_slice());
        if prev.len() < 64 {
            break;
        }
        out.push(crate::resample::resample_to_len(prev, prev.len().div_ceil(2)));
    }
    out
}

/// Mip level and remaining stretch for reading `ratio` source frames per output sample.
#[inline(always)]
pub fn level_for(ratio: f32, levels: usize) -> (usize, f32) {
    let r = ratio.abs();
    if r < 2.0 || levels == 0 || !r.is_finite() {
        return (0, r.max(1.0));
    }
    let l = (r.log2().floor() as usize).min(levels);
    (l, r / (1u32 << l) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(x: &[f32], f: f64) -> f64 {
        let n = x.len() as f64;
        let (mut re, mut im, mut ws) = (0.0, 0.0, 0.0);
        for (i, v) in x.iter().enumerate() {
            let w = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n).cos();
            let a = std::f64::consts::TAU * f * i as f64;
            re += *v as f64 * w * a.cos();
            im += *v as f64 * w * a.sin();
            ws += w;
        }
        (re * re + im * im).sqrt() * 2.0 / ws
    }

    fn db(x: f64) -> f64 {
        20.0 * x.max(1e-12).log10()
    }

    #[test]
    fn constant_and_ramp_read_back_exactly() {
        let flat = vec![0.3_f32; 64];
        let ramp: Vec<f32> = (0..64).map(|i| i as f32).collect();
        for pos in [20.0, 20.25, 31.5, 40.9] {
            assert!((read(pos, 1.0, |i| flat[i as usize]) - 0.3).abs() < 1e-6);
            assert!((read(pos, 1.0, |i| ramp[i as usize]) - pos as f32).abs() < 2e-3);
            assert!((read(pos, 3.0, |i| ramp[i.clamp(0, 63) as usize]) - pos as f32).abs() < 5e-3);
        }
    }

    #[test]
    fn stretched_reads_reject_what_would_alias() {
        // A tone at 0.3 cycles per frame read 4 frames per output sample would fold to 0.2
        let n = 60_000;
        let src: Vec<f32> = (0..n)
            .map(|i| {
                let t = i as f64;
                ((std::f64::consts::TAU * 0.02 * t).sin() + (std::f64::consts::TAU * 0.3 * t).sin()) as f32
            })
            .collect();
        let out: Vec<f32> = (0..8192)
            .map(|k| read(1000.37 + 4.0 * k as f64, 4.0, |i| src[i as usize]))
            .collect();
        let kept = db(tone(&out, 0.08));
        let alias = db(tone(&out, 0.2));
        assert!(kept > -1.0, "{kept}");
        assert!(alias - kept < -70.0, "alias {alias} dB");
    }

    #[test]
    fn recorded_speed_keeps_the_top_octave() {
        for (f, floor) in [(0.3, -0.1), (0.35, -0.1), (0.4, -0.5)] {
            let src: Vec<f32> = (0..40_000)
                .map(|i| (std::f64::consts::TAU * f * i as f64).sin() as f32)
                .collect();
            let out: Vec<f32> = (0..16_384)
                .map(|k| read(100.37 + k as f64, 1.0, |i| src[i as usize]))
                .collect();
            let level = db(tone(&out, f));
            assert!(level > floor, "{f} cycles per frame at {level} dB");
        }
    }

    #[test]
    fn levels_keep_the_stretch_below_two() {
        assert_eq!(level_for(0.5, 8), (0, 1.0));
        assert_eq!(level_for(1.5, 8), (0, 1.5));
        assert_eq!(level_for(2.0, 8), (1, 1.0));
        assert_eq!(level_for(7.0, 8), (2, 1.75));
        assert_eq!(level_for(7.0, 1), (1, 3.5));
        let m = build_mips(&vec![1.0; 1000]);
        assert_eq!(m[0].len(), 500);
        assert!(m.iter().all(|l| l.iter().all(|v| (v - 1.0).abs() < 1e-4)));
    }
}

//! Band-limited (windowed-sinc) resampling for imported audio: user samples, analyser input and
//! wavetable slicing. Edges hold the first / last sample.

use std::sync::OnceLock;

/// Longest recording taken in: ten minutes at 48 kHz.
pub const MAX_SAMPLE_FRAMES: usize = 48_000 * 60 * 10;

/// Rate taken for a recording that does not give a usable one of its own.
pub const DEFAULT_RECORDING_RATE: f32 = 44_100.0;

/// The rate a recording said it has, or `DEFAULT_RECORDING_RATE`, inside 1 kHz..768 kHz.
pub fn recording_rate(rate: f32) -> f32 {
    if rate.is_finite() && rate > 0.0 {
        rate.clamp(1000.0, 768_000.0)
    } else {
        DEFAULT_RECORDING_RATE
    }
}

/// C2 periods in a `len`-sample user sample at `rate`: MIDI 36 plays it at its own speed.
pub fn sample_cycles(len: usize, rate: f32) -> f32 {
    65.40639 * len as f32 / recording_rate(rate)
}

/// Zero crossings of the sinc on each side.
const ZC: usize = 8;
/// Table points per zero crossing.
const RES: usize = 512;
const KAISER_BETA: f64 = 7.0;
/// Passband edge as a fraction of the output Nyquist.
const PASS: f64 = 0.92;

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

fn kernel() -> &'static [f32] {
    static TABLE: OnceLock<Vec<f32>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let n = ZC * RES;
        let norm = bessel_i0(KAISER_BETA);
        (0..=n + 1)
            .map(|k| {
                let x = k as f64 / RES as f64;
                if x >= ZC as f64 {
                    return 0.0;
                }
                let sinc = if k == 0 {
                    1.0
                } else {
                    (std::f64::consts::PI * x).sin() / (std::f64::consts::PI * x)
                };
                let r = x / ZC as f64;
                (sinc * bessel_i0(KAISER_BETA * (1.0 - r * r).sqrt()) / norm) as f32
            })
            .collect()
    })
}

/// Reads `src` at fractional position `pos`, low-passed at `cutoff` cycles per input sample (0..0.5].
pub fn read(src: &[f32], pos: f64, cutoff: f64) -> f32 {
    let n = src.len();
    if n == 0 {
        return 0.0;
    }
    let tbl = kernel();
    let scale = (2.0 * cutoff).clamp(1e-4, 1.0);
    let reach = ZC as f64 / scale;
    let lo = (pos - reach).ceil() as i64;
    let hi = (pos + reach).floor() as i64;
    let (mut acc, mut wsum) = (0.0_f64, 0.0_f64);
    for i in lo..=hi {
        let x = (pos - i as f64).abs() * scale * RES as f64;
        let k = x as usize;
        if k >= ZC * RES {
            continue;
        }
        let f = (x - k as f64) as f32;
        let w = (tbl[k] + (tbl[k + 1] - tbl[k]) * f) as f64;
        let s = src[i.clamp(0, n as i64 - 1) as usize] as f64;
        acc += s * w;
        wsum += w;
    }
    if wsum.abs() > 1e-9 {
        (acc / wsum) as f32
    } else {
        src[(pos.round().max(0.0) as usize).min(n - 1)]
    }
}

/// Cutoff (cycles per input sample) for reading at `ratio` output samples per input sample.
pub fn cutoff_for(ratio: f64) -> f64 {
    0.5 * PASS * ratio.min(1.0)
}

/// Resamples `src` to `out_len` samples spanning the same time (output i reads input i * len / out_len).
pub fn resample_to_len(src: &[f32], out_len: usize) -> Vec<f32> {
    if out_len == src.len() || src.is_empty() {
        return src.to_vec();
    }
    let step = src.len() as f64 / out_len.max(1) as f64;
    let fc = cutoff_for(1.0 / step);
    (0..out_len).map(|i| read(src, i as f64 * step, fc)).collect()
}

/// A user sample from mono PCM at `src_rate`: at most `max_len` samples covering the whole
/// recording, normalised to 0.95 peak, and the fundamental cycles it holds at `root_hz`.
pub fn shape_user_sample(src: &[f32], src_rate: f32, max_len: usize, root_hz: f32) -> (Vec<f32>, f32) {
    let n = src.len().min(max_len);
    let mut out = resample_to_len(src, n);
    let peak = out.iter().fold(1e-6_f32, |m, v| m.max(v.abs()));
    for v in &mut out {
        *v *= 0.95 / peak;
    }
    let seconds = src.len() as f32 / src_rate.max(1.0);
    (out, (root_hz * seconds).max(0.01))
}

/// Analyser input at `dst_rate` from mono PCM at `src_rate`: the whole recording when it fits in
/// `max_len` samples, else `parts` excerpts spread across it, cross-faded end to end.
pub fn analysis_pcm(src: &[f32], src_rate: f32, dst_rate: f32, max_len: usize) -> Vec<f32> {
    if src.is_empty() || max_len == 0 {
        return Vec::new();
    }
    let step = src_rate.max(1.0) as f64 / dst_rate.max(1.0) as f64;
    let fc = cutoff_for(1.0 / step);
    let total = (src.len() as f64 / step).floor() as usize;
    if total <= max_len {
        return (0..total).map(|i| read(src, i as f64 * step, fc)).collect();
    }
    const PARTS: usize = 16;
    const FADE: usize = 256;
    let seg = (max_len - FADE) / PARTS + FADE;
    let mut out = vec![0.0_f32; (seg - FADE) * PARTS + FADE];
    for k in 0..PARTS {
        let start = (k * (total - seg)) / (PARTS - 1);
        let at = k * (seg - FADE);
        for j in 0..seg {
            let mut g = 1.0;
            if k > 0 && j < FADE {
                g = (std::f32::consts::FRAC_PI_2 * (j as f32 + 0.5) / FADE as f32)
                    .sin()
                    .powi(2);
            } else if k + 1 < PARTS && j >= seg - FADE {
                g = (std::f32::consts::FRAC_PI_2 * ((seg - j) as f32 - 0.5) / FADE as f32)
                    .sin()
                    .powi(2);
            }
            out[at + j] += g * read(src, (start + j) as f64 * step, fc);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recording_without_a_rate_is_taken_at_44100() {
        assert_eq!(recording_rate(48_000.0), 48_000.0);
        assert_eq!(recording_rate(f32::NAN), DEFAULT_RECORDING_RATE);
        assert_eq!(recording_rate(0.0), DEFAULT_RECORDING_RATE);
        assert_eq!(recording_rate(-5.0), DEFAULT_RECORDING_RATE);
        assert_eq!(recording_rate(10.0), 1000.0);
        assert_eq!(recording_rate(1e7), 768_000.0);
    }

    #[test]
    fn a_sample_counts_its_c2_periods() {
        assert!((sample_cycles(48_000, 48_000.0) - 65.40639).abs() < 1e-4);
        assert!((sample_cycles(24_000, 48_000.0) - 32.703195).abs() < 1e-4);
        assert!((sample_cycles(44_100, 0.0) - 65.40639).abs() < 1e-4);
    }

    fn tone(hz: f64, rate: f64, n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| (std::f64::consts::TAU * hz * i as f64 / rate).sin() as f32)
            .collect()
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
    }

    #[test]
    fn downsampling_passes_low_tones_and_removes_what_would_alias() {
        let rate = 48_000.0;
        let low = resample_to_len(&tone(1000.0, rate, 48_000), 12_000);
        assert!((rms(&low[200..11_800]) - std::f32::consts::FRAC_1_SQRT_2).abs() < 0.01);
        // 9 kHz is above the new 6 kHz Nyquist: plain decimation folds it to 3 kHz at full level.
        let src = tone(9000.0, rate, 48_000);
        let naive: Vec<f32> = (0..12_000).map(|i| src[i * 4]).collect();
        assert!(rms(&naive) > 0.5);
        let hi = resample_to_len(&src, 12_000);
        assert!(rms(&hi[200..11_800]) < 0.01, "aliased energy {}", rms(&hi[200..11_800]));
    }

    #[test]
    fn same_length_is_a_copy_and_dc_survives_at_the_edges() {
        let src: Vec<f32> = (0..1000).map(|i| (i as f32 * 0.37).sin()).collect();
        assert_eq!(resample_to_len(&src, 1000), src);
        let dc = resample_to_len(&vec![0.5; 1000], 333);
        assert!(dc.iter().all(|v| (v - 0.5).abs() < 1e-4));
        let up = resample_to_len(&tone(100.0, 8000.0, 800), 1600);
        let want = tone(50.0, 8000.0, 1600);
        let err = up[40..1560]
            .iter()
            .zip(&want[40..1560])
            .map(|(a, b)| (a - b).abs())
            .fold(0.0_f32, f32::max);
        assert!(err < 5e-3, "upsampling error {err}");
    }

    #[test]
    fn user_sample_covers_the_whole_file_normalised() {
        let src: Vec<f32> = tone(55.0, 44_100.0, 441_000).iter().map(|v| v * 0.3).collect();
        let (pcm, cycles) = shape_user_sample(&src, 44_100.0, 100_000, 55.0);
        assert_eq!(pcm.len(), 100_000);
        let peak = pcm.iter().fold(0.0_f32, |m, v| m.max(v.abs()));
        assert!((peak - 0.95).abs() < 1e-3);
        assert!((cycles - 550.0).abs() < 1e-2);
        let (short, _) = shape_user_sample(&src[..1000], 44_100.0, 100_000, 55.0);
        assert_eq!(short.len(), 1000);
        assert!((short[500] - src[500] * 0.95 / src[..1000].iter().fold(1e-6_f32, |m, v| m.max(v.abs()))).abs() < 1e-6);
    }

    #[test]
    fn analysis_input_keeps_pitch_at_the_engine_rate() {
        let src = tone(1000.0, 44_100.0, 44_100 * 30);
        let out = analysis_pcm(&src, 44_100.0, 48_000.0, 65_536);
        assert!(out.len() <= 65_536 && out.len() > 60_000);
        // Zero crossings per second at 48 kHz: a 1 kHz tone stays 1 kHz.
        let seg = &out[1000..4000];
        let zc = seg.windows(2).filter(|w| (w[0] < 0.0) != (w[1] < 0.0)).count();
        assert!((zc as f32 / (3000.0 / 48_000.0) / 2.0 - 1000.0).abs() < 40.0, "zc {zc}");
        let short = analysis_pcm(&src[..44_100], 44_100.0, 48_000.0, 65_536);
        assert_eq!(short.len(), 48_000);
    }
}

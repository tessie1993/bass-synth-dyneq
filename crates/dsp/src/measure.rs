//! Signal measurements shared by the audio-quality tests.

use core::f64::consts::TAU;

pub fn db(x: f32) -> f32 {
    20.0 * x.max(1e-12).log10()
}

pub fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0_f32, |m, v| m.max(v.abs()))
}

pub fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|&v| v as f64 * v as f64).sum::<f64>() / x.len().max(1) as f64).sqrt() as f32
}

/// Mean of the signal: its DC offset.
pub fn dc(x: &[f32]) -> f32 {
    (x.iter().map(|&v| v as f64).sum::<f64>() / x.len().max(1) as f64) as f32
}

/// Largest jump between neighbouring samples: what a click is made of.
pub fn max_step(x: &[f32]) -> f32 {
    x.windows(2).fold(0.0_f32, |m, w| m.max((w[1] - w[0]).abs()))
}

/// Largest second difference: a kink in the slope, which a stepped filter coefficient leaves.
pub fn max_kink(x: &[f32]) -> f32 {
    x.windows(3)
        .fold(0.0_f32, |m, w| m.max((w[2] - 2.0 * w[1] + w[0]).abs()))
}

/// Amplitude of the `hz` component, Hann-windowed (Goertzel).
pub fn tone_amp(x: &[f32], hz: f32, sr: f32) -> f32 {
    let n = x.len().max(1) as f64;
    let w = TAU * hz as f64 / sr as f64;
    let c = 2.0 * w.cos();
    let (mut s1, mut s2) = (0.0_f64, 0.0_f64);
    for (i, &v) in x.iter().enumerate() {
        let hann = 0.5 - 0.5 * (TAU * i as f64 / n).cos();
        let s0 = v as f64 * hann + c * s1 - s2;
        s2 = s1;
        s1 = s0;
    }
    let power = s1 * s1 + s2 * s2 - c * s1 * s2;
    // A Hann window passes half the amplitude; a real tone splits it between +hz and -hz
    (power.max(0.0).sqrt() * 4.0 / n) as f32
}

/// Gain of `b` over `a`, sample by sample, where `a` is loud enough to divide by (NaN elsewhere).
pub fn gain_track(a: &[f32], b: &[f32]) -> Vec<f32> {
    let floor = 0.25 * peak(a);
    a.iter()
        .zip(b)
        .map(|(&x, &y)| if x.abs() > floor { y / x } else { f32::NAN })
        .collect()
}

/// Largest jump between neighbouring samples of a gain track, skipping its gaps.
pub fn max_gain_step(g: &[f32]) -> f32 {
    g.windows(2)
        .filter(|w| w[0].is_finite() && w[1].is_finite())
        .fold(0.0_f32, |m, w| m.max((w[1] - w[0]).abs()))
}

#[test]
fn measurements_read_known_signals() {
    let sr = 48_000.0;
    let x: Vec<f32> = (0..4800)
        .map(|i| 0.25 + 0.5 * (core::f32::consts::TAU * 1000.0 * i as f32 / sr).sin())
        .collect();
    assert!((dc(&x) - 0.25).abs() < 1e-3, "dc {}", dc(&x));
    assert!((peak(&x) - 0.75).abs() < 1e-3);
    let ac: Vec<f32> = x.iter().map(|v| v - 0.25).collect();
    assert!((rms(&ac) - 0.5 / 2.0_f32.sqrt()).abs() < 1e-3);
    assert!(
        (tone_amp(&ac, 1000.0, sr) - 0.5).abs() < 5e-3,
        "{}",
        tone_amp(&ac, 1000.0, sr)
    );
    assert!(tone_amp(&ac, 3000.0, sr) < 1e-3);
    assert!((db(0.5) + 6.0206).abs() < 1e-3);
    // A 1 kHz sine at 48 kHz moves at most A * w per sample and bends at most A * w^2
    let w = core::f32::consts::TAU * 1000.0 / sr;
    assert!((max_step(&ac) - 0.5 * w).abs() < 0.5 * w * 0.01);
    assert!((max_kink(&ac) - 0.5 * w * w).abs() < 0.5 * w * w * 0.02);
    let half: Vec<f32> = ac.iter().map(|v| 0.5 * v).collect();
    let g = gain_track(&ac, &half);
    assert!(g.iter().any(|v| v.is_nan()) && g.iter().any(|v| (v - 0.5).abs() < 1e-6));
    assert!(max_gain_step(&g) < 1e-6);
}

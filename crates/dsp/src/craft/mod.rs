// Ported from SoundCraft (MIT OR Apache-2.0), craft-libs crates/audio-dsp/src/lib.rs
//! Offline and realtime DSP building blocks from craft-libs audio-dsp: RBJ biquads with
//! magnitude response, classical IIR design (Butterworth, Bessel, Chebyshev I, elliptic),
//! band-limited test oscillators and noise, recording alignment (GCC-PHAT), auto-ducking analysis.
#![allow(dead_code)]

pub mod biquad;
pub mod design;
pub mod ducking;
pub(crate) mod fft;
pub mod generator;
pub(crate) mod smooth;
pub mod sync;

pub const MIN_SAMPLE_RATE: f32 = 1_000.0;
pub const MAX_SAMPLE_RATE: f32 = 1_536_000.0;
pub const FALLBACK_SAMPLE_RATE: f32 = 48_000.0;
pub const MAX_CHANNELS: usize = 64;

pub fn sane_sample_rate(rate: f32) -> f32 {
    if rate.is_finite() && rate >= MIN_SAMPLE_RATE {
        rate.min(MAX_SAMPLE_RATE)
    } else {
        FALLBACK_SAMPLE_RATE
    }
}

pub(crate) fn db_to_gain(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

#[inline(always)]
pub(crate) fn flush(x: f64) -> f64 {
    if (1e-30..=f64::MAX).contains(&x.abs()) {
        x
    } else {
        0.0
    }
}

#[inline(always)]
pub(crate) fn flush32(x: f32) -> f32 {
    if (1e-25..=f32::MAX).contains(&x.abs()) {
        x
    } else {
        0.0
    }
}

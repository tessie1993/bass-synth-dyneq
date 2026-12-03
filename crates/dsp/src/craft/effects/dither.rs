// Ported from SoundCraft (MIT OR Apache-2.0), craft-libs crates/audio-dsp/src/effects/dither.rs
//! Dither: requantization to 16, 20 or 24 bits with triangular (TPDF) dither and optional
//! first-order noise shaping, for the last step before a fixed-point file or encoder.

use crate::craft::generator::Noise;
use crate::craft::{AudioEffect, MAX_CHANNELS, ParamSpec, ParamValues, block_len, param_plumbing};

/// TPDF dither and requantization. Each output sample is a multiple of the target word length's
/// step (2^(1 - bits)) within -1 ..= 1 - step. With noise shaping, each channel's quantization
/// error is fed back into its next sample, which moves the noise toward high frequencies.
/// Digital silence stays silent, and a non-finite sample becomes 0.
pub struct Dither {
    pv: ParamValues,
    noise: Noise,
    lsb: f32,
    shape: bool,
    err: Vec<f32>,
}

impl Dither {
    pub const PARAMS: &'static [ParamSpec] =
        &[ParamSpec::choice("bits", "Bit Depth", &["16", "20", "24"], 0), ParamSpec::toggle("noise_shaping", "Noise Shaping", false)];

    pub fn new(_sample_rate: f32, channels: usize) -> Self {
        let mut s = Dither {
            pv: ParamValues::new(Self::PARAMS),
            noise: Noise::new(0xD17E),
            lsb: 0.0,
            shape: false,
            err: vec![0.0; channels.clamp(1, MAX_CHANNELS)],
        };
        s.apply_params(true);
        s
    }

    fn apply_params(&mut self, _snap: bool) {
        let bits = [16.0f32, 20.0, 24.0].get(self.pv.idx("bits")).copied().unwrap_or(16.0);
        self.lsb = 2f32.powf(1.0 - bits);
        self.shape = self.pv.on("noise_shaping");
    }
}

impl AudioEffect for Dither {
    param_plumbing!("dither");
    fn reset(&mut self) {
        self.err.iter_mut().for_each(|e| *e = 0.0);
        self.noise = Noise::new(0xD17E);
    }
    fn process(&mut self, channels: &mut [&mut [f32]]) {
        let n = block_len(channels);
        let lsb = self.lsb;
        // Frame by frame, so the noise sequence does not depend on how the stream is cut.
        for i in 0..n {
            for (ch, e) in channels.iter_mut().zip(self.err.iter_mut()) {
                let x = &mut ch[i];
                if *x == 0.0 || !x.is_finite() {
                    *x = 0.0;
                    *e = 0.0;
                    continue;
                }
                // Full scale bounds the input, so the error fed back stays within a few steps.
                let x0 = x.clamp(-1.0, 1.0);
                let v = if self.shape { x0 - *e } else { x0 };
                let d = (self.noise.bipolar() + self.noise.bipolar()) * 0.5 * lsb;
                let q = ((v + d) / lsb).round() * lsb;
                *e = q - v;
                *x = q.clamp(-1.0, 1.0 - lsb);
            }
        }
    }
}


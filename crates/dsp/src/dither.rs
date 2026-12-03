// Ported from SoundCraft (MIT OR Apache-2.0), crates/dsp/src/plugins/utility.rs
//! TPDF dither and requantisation with optional first-order error-feedback noise shaping.

pub const MAX_DITHER_CH: usize = 8;

#[derive(Clone, Copy, Debug)]
pub struct Dither {
    rng: u32,
    err: [f32; MAX_DITHER_CH],
}

impl Default for Dither {
    fn default() -> Self {
        Self::new(0xD17E)
    }
}

impl Dither {
    pub fn new(seed: u32) -> Self {
        Self { rng: if seed == 0 { 0x9E37_79B9 } else { seed }, err: [0.0; MAX_DITHER_CH] }
    }

    pub fn reset(&mut self) {
        self.err = [0.0; MAX_DITHER_CH];
    }

    #[inline]
    fn bipolar(&mut self) -> f32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        (x >> 8) as f32 * (2.0 / 16_777_216.0) - 1.0
    }

    /// Quantises one sample of channel `ch` to `bits` (8..=24); the result is a multiple of
    /// 2^(1 - bits) in -1 ..= 1 - lsb. Digital silence stays silence.
    #[inline]
    pub fn tick(&mut self, ch: usize, x: f32, bits: u32, shape: bool) -> f32 {
        let ch = ch.min(MAX_DITHER_CH - 1);
        if x == 0.0 || !x.is_finite() {
            self.err[ch] = 0.0;
            return 0.0;
        }
        let lsb = lsb(bits);
        let v = if shape { x - self.err[ch] } else { x };
        let d = (self.bipolar() + self.bipolar()) * 0.5 * lsb;
        let q = ((v + d) / lsb).round() * lsb;
        self.err[ch] = q - v;
        q.clamp(-1.0, 1.0 - lsb)
    }

    /// Dithers interleaved audio with `channels` channels in place.
    pub fn process_interleaved(&mut self, buf: &mut [f32], channels: usize, bits: u32, shape: bool) {
        let channels = channels.clamp(1, MAX_DITHER_CH);
        for (i, x) in buf.iter_mut().enumerate() {
            *x = self.tick(i % channels, *x, bits, shape);
        }
    }
}

#[inline]
pub fn lsb(bits: u32) -> f32 {
    2f32.powi(1 - bits.clamp(8, 24) as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(n: usize, amp: f32) -> Vec<f32> {
        (0..n).map(|i| amp * (i as f32 * 0.0731).sin()).collect()
    }

    #[test]
    fn output_sits_on_the_grid() {
        for bits in [16u32, 24] {
            let mut d = Dither::default();
            let scale = 2f32.powi(bits as i32 - 1);
            let mut x = tone(4096, 0.5);
            d.process_interleaved(&mut x, 2, bits, true);
            for v in x {
                let k = v * scale;
                assert_eq!(k, k.round(), "{bits} bits: {v}");
                assert!((-scale..scale).contains(&k));
            }
        }
    }

    #[test]
    fn silence_stays_silent_and_error_is_small() {
        let mut d = Dither::default();
        let mut z = vec![0.0f32; 512];
        d.process_interleaved(&mut z, 2, 16, true);
        assert!(z.iter().all(|&v| v == 0.0));
        let src = tone(48_000, 0.25);
        let mut x = src.clone();
        Dither::default().process_interleaved(&mut x, 1, 16, false);
        let e: f64 = x.iter().zip(&src).map(|(a, b)| ((a - b) as f64).powi(2)).sum::<f64>() / src.len() as f64;
        let l = lsb(16) as f64;
        // TPDF plus rounding: error power is lsb^2 / 4 (rounding lsb^2/12 + dither lsb^2/6).
        assert!((e / (l * l) - 0.25).abs() < 0.05, "{}", e / (l * l));
        assert!(x.iter().zip(&src).all(|(a, b)| (a - b).abs() <= 1.5 * lsb(16)));
    }

    #[test]
    fn noise_shaping_moves_error_to_high_frequencies() {
        let src = tone(1 << 15, 0.25);
        let lowpassed_err = |shape: bool| {
            let mut x = src.clone();
            Dither::new(7).process_interleaved(&mut x, 1, 16, shape);
            let (mut lp, mut p) = (0.0f64, 0.0f64);
            for (a, b) in x.iter().zip(&src) {
                lp += 0.01 * ((a - b) as f64 - lp);
                p += lp * lp;
            }
            p
        };
        assert!(lowpassed_err(true) < 0.5 * lowpassed_err(false));
    }

    #[test]
    fn clips_at_full_scale() {
        let mut d = Dither::default();
        let mut x = vec![1.5f32, -1.5, 1.0, -1.0];
        d.process_interleaved(&mut x, 2, 16, false);
        assert!(x.iter().all(|&v| (-1.0..=1.0 - lsb(16)).contains(&v)));
    }
}

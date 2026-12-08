//! Four-times oversampling around a memoryless shaper: two cascaded linear-phase half-band stages
//! up, the shaper at four times the rate, the same two stages down. Fixed arrays, no allocation.

/// Delay in samples of `Oversampler4::process`, whatever the shaper does.
pub const LATENCY: usize = 28;

/// First half of the symmetric non-zero taps of the 47-tap half-band between 1x and 2x.
const TAPS_A: [f32; 12] = [
    -2.531_004_1e-5,
    0.000_236_291_07,
    -0.000_889_996_43,
    0.002_436_502_1,
    -0.005_553_314_7,
    0.011_193_318,
    -0.020_684_17,
    0.036_025_006,
    -0.060_848_57,
    0.103_956_58,
    -0.197_371_07,
    0.631_524_7,
];
/// First half of the symmetric non-zero taps of the 19-tap half-band between 2x and 4x.
const TAPS_B: [f32; 5] = [
    0.000_419_687_15,
    -0.008_637_494,
    0.043_124_12,
    -0.146_682_17,
    0.611_775_86,
];

#[derive(Clone, Copy)]
struct Half<const T: usize> {
    up: [f32; T],
    even: [f32; T],
    odd: [f32; T],
}

impl<const T: usize> Half<T> {
    const NEW: Self = Self {
        up: [0.0; T],
        even: [0.0; T],
        odd: [0.0; T],
    };

    #[inline(always)]
    fn push(h: &mut [f32; T], x: f32) {
        h.copy_within(0..T - 1, 1);
        h[0] = x;
    }

    #[inline(always)]
    fn fir(taps: &[f32], h: &[f32; T]) -> f32 {
        let mut s = 0.0;
        for j in 0..T / 2 {
            s += taps[j] * (h[j] + h[T - 1 - j]);
        }
        s
    }

    /// One input sample to two samples at twice the rate.
    #[inline(always)]
    fn up(&mut self, taps: &[f32], x: f32) -> (f32, f32) {
        Self::push(&mut self.up, x);
        (Self::fir(taps, &self.up), self.up[T / 2 - 1])
    }

    /// Two samples at twice the rate, `a` before `b`, to one output sample.
    #[inline(always)]
    fn down(&mut self, taps: &[f32], a: f32, b: f32) -> f32 {
        Self::push(&mut self.even, a);
        let y = 0.5 * (self.odd[T / 2 - 1] + Self::fir(taps, &self.even));
        Self::push(&mut self.odd, b);
        y
    }
}

#[derive(Clone, Copy)]
pub struct Oversampler4 {
    a: Half<24>,
    b: Half<10>,
    hold: f32,
}

impl Oversampler4 {
    pub const NEW: Self = Self {
        a: Half::NEW,
        b: Half::NEW,
        hold: 0.0,
    };

    /// `x` through `shaper` at four times the sample rate, band-limited on the way up and down.
    #[inline(always)]
    pub fn process(&mut self, x: f32, mut shaper: impl FnMut(f32) -> f32) -> f32 {
        let (e, o) = self.a.up(&TAPS_A, x);
        let (p, q) = self.b.up(&TAPS_B, e);
        let de = self.b.down(&TAPS_B, shaper(p), shaper(q));
        let (p, q) = self.b.up(&TAPS_B, o);
        let d_o = self.b.down(&TAPS_B, shaper(p), shaper(q));
        // One sample of delay at 2x brings the whole chain to a whole number of samples at 1x.
        let y = self.a.down(&TAPS_A, self.hold, de);
        self.hold = d_o;
        y
    }
}

/// Four samples at four times the rate down to one, through the oversampler's two half-band stages.
#[derive(Clone, Copy)]
pub struct Decimator4 {
    a: Half<24>,
    b: Half<10>,
    hold: f32,
}

impl Decimator4 {
    pub const NEW: Self = Self {
        a: Half::NEW,
        b: Half::NEW,
        hold: 0.0,
    };

    /// `x` in time order, one output sample.
    #[inline(always)]
    pub fn process(&mut self, x: [f32; 4]) -> f32 {
        let e = self.b.down(&TAPS_B, x[0], x[1]);
        let o = self.b.down(&TAPS_B, x[2], x[3]);
        let y = self.a.down(&TAPS_A, self.hold, e);
        self.hold = o;
        y
    }
}

/// A fixed delay of `LATENCY` samples for the paths that run beside the oversampler.
#[derive(Clone, Copy)]
pub struct Lag {
    buf: [f32; LATENCY],
    i: usize,
}

impl Lag {
    pub const NEW: Self = Self {
        buf: [0.0; LATENCY],
        i: 0,
    };

    #[inline(always)]
    pub fn tick(&mut self, x: f32) -> f32 {
        let y = self.buf[self.i];
        self.buf[self.i] = x;
        self.i = (self.i + 1) % LATENCY;
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    const SR: f64 = 48_000.0;

    /// Error in dB of a sine passed through with a linear shaper against the same sine `LATENCY` later.
    fn passband_error_db(hz: f64) -> f64 {
        let mut os = Oversampler4::NEW;
        let w = TAU * hz / SR;
        let (mut err, mut sig) = (0.0f64, 0.0f64);
        for i in 0..8192 {
            let y = os.process((w * i as f64).sin() as f32, |v| v) as f64;
            if i > 200 {
                let want = (w * (i as f64 - LATENCY as f64)).sin();
                err += (y - want).powi(2);
                sig += want * want;
            }
        }
        10.0 * (err / sig).max(1e-20).log10()
    }

    #[test]
    fn linear_shaper_is_a_pure_delay_across_the_band() {
        assert!(passband_error_db(100.0) < -90.0, "{}", passband_error_db(100.0));
        assert!(passband_error_db(1000.0) < -90.0, "{}", passband_error_db(1000.0));
        assert!(passband_error_db(10_000.0) < -55.0, "{}", passband_error_db(10_000.0));
        assert!(passband_error_db(16_000.0) < -55.0, "{}", passband_error_db(16_000.0));
    }

    #[test]
    fn impulse_response_is_symmetric_about_the_latency() {
        let mut os = Oversampler4::NEW;
        let ir: Vec<f32> = (0..2 * LATENCY + 1)
            .map(|i| os.process(if i == 0 { 1.0 } else { 0.0 }, |v| v))
            .collect();
        let peak = (0..ir.len())
            .max_by(|&a, &b| ir[a].abs().total_cmp(&ir[b].abs()))
            .unwrap();
        assert_eq!(peak, LATENCY);
        assert!(ir[LATENCY] > 0.9 && ir[LATENCY] < 1.0, "{}", ir[LATENCY]);
        for j in 1..=LATENCY {
            assert!((ir[LATENCY - j] - ir[LATENCY + j]).abs() < 1e-6, "tap {j}");
        }
        let sum: f32 = ir.iter().sum();
        assert!((sum - 1.0).abs() < 1e-4, "{sum}");
    }

    fn decimated_rms(hz: f64) -> f64 {
        let mut d = Decimator4::NEW;
        let w = TAU * hz / (4.0 * SR);
        let out: Vec<f64> = (0..8192)
            .map(|i| {
                let x = core::array::from_fn(|j| (w * (4 * i + j) as f64).sin() as f32);
                d.process(x) as f64
            })
            .collect();
        (out[256..].iter().map(|v| v * v).sum::<f64>() / (out.len() - 256) as f64).sqrt()
    }

    #[test]
    fn decimator_keeps_the_band_and_removes_what_would_fold_into_it() {
        let half = std::f64::consts::FRAC_1_SQRT_2;
        for hz in [100.0, 5000.0, 16_000.0] {
            let r = decimated_rms(hz);
            assert!((r / half - 1.0).abs() < 0.01, "{hz} Hz passes at {r}");
        }
        for hz in [30_000.0, 45_000.0, 80_000.0, 95_000.0] {
            let db = 20.0 * (decimated_rms(hz) / half).log10();
            assert!(db < -60.0, "{hz} Hz is only {db:.1} dB down");
        }
    }

    #[test]
    fn lag_matches_the_oversampler_latency() {
        let mut lag = Lag::NEW;
        let out: Vec<f32> = (0..100).map(|i| lag.tick(i as f32)).collect();
        assert_eq!(out[LATENCY], 0.0);
        assert_eq!(out[LATENCY + 5], 5.0);
        assert!(out[..LATENCY].iter().all(|&v| v == 0.0));
    }
}

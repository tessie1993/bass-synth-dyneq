//! Oversampling for the nonlinear stages (SATURATION 2x, ANALOG 4x): linear-phase halfband FIRs, Kaiser
//! windowed, that interpolate before the stages and decimate after them, one stage per doubling.

/// Taps of the halfband filter; passband to 0.208 fs, stopband from 0.292 fs of the 2x rate, about 90 dB.
pub const HB_TAPS: usize = 71;
/// Delay the up and down filters of one 2x stage add, in samples of the rate below it.
pub const OS_STAGE_LATENCY: usize = (HB_TAPS - 1) / 2;
const KAISER_BETA: f64 = 8.96;

fn bessel_i0(x: f64) -> f64 {
    let (mut sum, mut term) = (1.0, 1.0);
    for k in 1..40 {
        term *= (x / (2.0 * k as f64)).powi(2);
        sum += term;
    }
    sum
}

/// Halfband taps: windowed sinc at a quarter of the 2x rate, unity DC gain.
pub fn halfband_taps() -> [f32; HB_TAPS] {
    let mut h = [0.0_f32; HB_TAPS];
    let c = (HB_TAPS - 1) as f64 / 2.0;
    let i0b = bessel_i0(KAISER_BETA);
    let mut sum = 0.0;
    let mut tmp = [0.0_f64; HB_TAPS];
    for (k, t) in tmp.iter_mut().enumerate() {
        let n = k as f64 - c;
        let sinc = if n == 0.0 {
            0.5
        } else {
            (std::f64::consts::PI * n * 0.5).sin() / (std::f64::consts::PI * n)
        };
        let r = n / c;
        let w = bessel_i0(KAISER_BETA * (1.0 - r * r).max(0.0).sqrt()) / i0b;
        *t = sinc * w;
        sum += *t;
    }
    for (o, t) in h.iter_mut().zip(&tmp) {
        *o = (*t / sum) as f32;
    }
    h
}

const UP_LEN: usize = HB_TAPS.div_ceil(2);

/// One channel of the 2x interpolator and decimator.
#[derive(Clone)]
pub struct Oversampler2x {
    taps: [f32; HB_TAPS],
    /// Base-rate input history, newest first, twice over so a window is contiguous.
    up: [f32; 2 * UP_LEN],
    up_pos: usize,
    /// 2x-rate history for the decimator, twice over.
    down: [f32; 2 * HB_TAPS],
    down_pos: usize,
}

impl Default for Oversampler2x {
    fn default() -> Self {
        Self::new()
    }
}

impl Oversampler2x {
    pub fn new() -> Self {
        Self {
            taps: halfband_taps(),
            up: [0.0; 2 * UP_LEN],
            up_pos: 0,
            down: [0.0; 2 * HB_TAPS],
            down_pos: 0,
        }
    }

    pub fn reset(&mut self) {
        self.up = [0.0; 2 * UP_LEN];
        self.down = [0.0; 2 * HB_TAPS];
    }

    /// The two 2x-rate samples for base-rate input `x`.
    #[inline(always)]
    pub fn up(&mut self, x: f32) -> [f32; 2] {
        self.up_pos = if self.up_pos == 0 { UP_LEN - 1 } else { self.up_pos - 1 };
        self.up[self.up_pos] = x;
        self.up[self.up_pos + UP_LEN] = x;
        let hist = &self.up[self.up_pos..self.up_pos + UP_LEN];
        let (mut even, mut odd) = (0.0_f32, 0.0_f32);
        for (j, &v) in hist.iter().enumerate() {
            even += self.taps[2 * j] * v;
            if 2 * j + 1 < HB_TAPS {
                odd += self.taps[2 * j + 1] * v;
            }
        }
        [2.0 * even, 2.0 * odd]
    }

    /// The base-rate sample for the two 2x-rate samples `y`.
    #[inline(always)]
    pub fn down(&mut self, y: [f32; 2]) -> f32 {
        for v in y {
            self.down_pos = if self.down_pos == 0 {
                HB_TAPS - 1
            } else {
                self.down_pos - 1
            };
            self.down[self.down_pos] = v;
            self.down[self.down_pos + HB_TAPS] = v;
        }
        let hist = &self.down[self.down_pos..self.down_pos + HB_TAPS];
        hist.iter().zip(&self.taps).map(|(a, b)| a * b).sum()
    }
}

/// Most samples the processing rate runs per base-rate sample.
pub const MAX_OVERSAMPLING: usize = 4;

/// One channel of 1x, 2x or 4x oversampling: one or two halfband stages.
#[derive(Clone, Default)]
pub struct Oversampler {
    factor: usize,
    first: Oversampler2x,
    second: Oversampler2x,
}

impl Oversampler {
    pub fn new() -> Self {
        Self {
            factor: 1,
            first: Oversampler2x::new(),
            second: Oversampler2x::new(),
        }
    }

    pub fn factor(&self) -> usize {
        self.factor
    }

    /// Sets the factor (1, 2 or 4); a change clears the filters.
    pub fn set_factor(&mut self, factor: usize) {
        let f = if factor >= 4 { 4 } else { factor.max(1) };
        if f != self.factor {
            self.factor = f;
            self.reset();
        }
    }

    pub fn reset(&mut self) {
        self.first.reset();
        self.second.reset();
    }

    /// The `factor` processing-rate samples for base-rate input `x`, in the first slots.
    #[inline(always)]
    pub fn up(&mut self, x: f32) -> [f32; MAX_OVERSAMPLING] {
        match self.factor {
            1 => [x, 0.0, 0.0, 0.0],
            2 => {
                let [a, b] = self.first.up(x);
                [a, b, 0.0, 0.0]
            }
            _ => {
                let [a, b] = self.first.up(x);
                let [a0, a1] = self.second.up(a);
                let [b0, b1] = self.second.up(b);
                [a0, a1, b0, b1]
            }
        }
    }

    /// The base-rate sample for the `factor` processing-rate samples in `y`.
    #[inline(always)]
    pub fn down(&mut self, y: [f32; MAX_OVERSAMPLING]) -> f32 {
        match self.factor {
            1 => y[0],
            2 => self.first.down([y[0], y[1]]),
            _ => {
                let a = self.second.down([y[0], y[1]]);
                let b = self.second.down([y[2], y[3]]);
                self.first.down([a, b])
            }
        }
    }
}

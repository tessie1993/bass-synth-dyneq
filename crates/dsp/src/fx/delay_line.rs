//! Circular delay line read at an integer sample plus a fraction with third-order interpolation.

/// Shortest delay `read` can return: the interpolator needs one newer sample than the read point.
pub const MIN_DELAY: f64 = 2.0;

pub struct DelayLine {
    buf: Vec<f32>,
    w: usize,
}

impl DelayLine {
    /// A line that can be read up to `max_delay` samples back. Allocates.
    pub fn new(max_delay: usize) -> Self {
        Self {
            buf: vec![0.0; max_delay.max(4) + 4],
            w: 0,
        }
    }

    /// A line long enough for `seconds` at sample rate `sr`. Allocates.
    pub fn for_seconds(seconds: f32, sr: f32) -> Self {
        Self::new((seconds * sr).ceil() as usize)
    }

    pub fn clear(&mut self) {
        self.buf.fill(0.0);
    }

    pub fn max_delay(&self) -> f64 {
        (self.buf.len() - 4) as f64
    }

    /// Stores `x` at the write position without moving it.
    #[inline(always)]
    pub fn set(&mut self, x: f32) {
        self.buf[self.w] = x;
    }

    #[inline(always)]
    pub fn advance(&mut self) {
        self.w += 1;
        if self.w == self.buf.len() {
            self.w = 0;
        }
    }

    /// The sample `back` positions before the write position (`back` at most the buffer length).
    #[inline(always)]
    pub fn at(&self, back: usize) -> f32 {
        let len = self.buf.len();
        let i = self.w + len - back;
        self.buf[if i >= len { i - len } else { i }]
    }

    /// The signal `delay` samples before the write position, clamped to `MIN_DELAY..=max_delay`.
    /// The position is split into a whole sample and a fraction before any subtraction, so the
    /// fraction keeps its precision however long the line is.
    #[inline(always)]
    pub fn read(&self, delay: f64) -> f32 {
        let d = delay.clamp(MIN_DELAY, self.max_delay());
        let n = d as usize;
        let t = 1.0 - (d - n as f64) as f32;
        let (xm, x0, x1, x2) = (self.at(n + 2), self.at(n + 1), self.at(n), self.at(n - 1));
        let c1 = 0.5 * (x1 - xm);
        let c2 = xm - 2.5 * x0 + 2.0 * x1 - 0.5 * x2;
        let c3 = 0.5 * (x2 - xm) + 1.5 * (x0 - x1);
        ((c3 * t + c2) * t + c1) * t + x0
    }
}

/// Two read heads on one line: a new delay time opens the second head there and the two crossfade
/// with equal power, so a time change never pitches the echoes. A time that changes during a fade
/// is taken when the fade lands.
#[derive(Clone, Copy, Debug)]
pub struct TwoHeads {
    cur: f64,
    next: f64,
    x: f32,
    live: bool,
}

impl TwoHeads {
    pub const NEW: Self = Self {
        cur: 0.0,
        next: 0.0,
        x: 1.0,
        live: false,
    };

    /// `dl` read for one sample with the delay heading for `target`; `inc` is 1 / fade length in samples.
    #[inline(always)]
    pub fn read(&mut self, dl: &DelayLine, target: f64, inc: f32) -> f32 {
        self.read_with(target, inc, |d| dl.read(d))
    }

    /// As `read`, through `at(delay)`.
    #[inline(always)]
    pub fn read_with(&mut self, target: f64, inc: f32, at: impl Fn(f64) -> f32) -> f32 {
        if !self.live {
            self.live = true;
            self.cur = target;
        }
        if self.x >= 1.0 {
            if (target - self.cur).abs() < 1e-3 {
                return at(self.cur);
            }
            self.next = target;
            self.x = 0.0;
        }
        self.x = (self.x + inc).min(1.0);
        let (s, c) = (self.x * core::f32::consts::FRAC_PI_2).sin_cos();
        let y = at(self.cur) * c + at(self.next) * s;
        if self.x >= 1.0 {
            self.cur = self.next;
        }
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    fn db(x: f64) -> f64 {
        20.0 * x.max(1e-12).log10()
    }

    /// Error of a sine read back through a delay `delay(n)` against the exact delayed sine, in dB
    /// relative to the sine, measured after the line has filled.
    fn error_db(max_delay: usize, hz: f64, sr: f64, delay: impl Fn(usize) -> f64) -> f64 {
        let mut dl = DelayLine::new(max_delay);
        let w = TAU * hz / sr;
        let (mut err, mut sig) = (0.0f64, 0.0f64);
        let n = max_delay + 48_000;
        for i in 0..n {
            let d = delay(i);
            let y = dl.read(d) as f64;
            if i > max_delay + 16 {
                let want = (w * (i as f64 - d)).sin();
                err += (y - want).powi(2);
                sig += want * want;
            }
            dl.set((w * i as f64).sin() as f32);
            dl.advance();
        }
        db((err / sig).sqrt())
    }

    fn gain_db(hz: f64, sr: f64, delay: f64) -> f64 {
        let mut dl = DelayLine::new(64);
        let w = TAU * hz / sr;
        let (mut out, mut inp) = (0.0f64, 0.0f64);
        for i in 0..44_100 {
            let x = (w * i as f64).sin();
            let y = dl.read(delay) as f64;
            if i > 100 {
                out += y * y;
                inp += x * x;
            }
            dl.set(x as f32);
            dl.advance();
        }
        db((out / inp).sqrt())
    }

    #[test]
    fn whole_sample_delays_are_exact() {
        let mut dl = DelayLine::new(100);
        for i in 0..500 {
            dl.set(i as f32);
            dl.advance();
        }
        assert_eq!(dl.at(1), 499.0);
        assert_eq!(dl.read(2.0), 498.0);
        assert_eq!(dl.read(37.0), 463.0);
        assert_eq!(dl.read(100.0), 400.0);
        assert_eq!(dl.read(5000.0), 400.0);
        assert_eq!(dl.read(0.0), 498.0);
    }

    #[test]
    fn half_sample_delay_stays_flat_into_the_top_octaves() {
        let sr = 44_100.0;
        for hz in [100.0, 1000.0, 5000.0] {
            let g = gain_db(hz, sr, 20.5);
            assert!(g.abs() < 0.1, "{hz} Hz: {g:.3} dB");
        }
        let g = gain_db(sr / 4.0, sr, 20.5);
        assert!(g > -1.3 && g <= 0.01, "fs/4: {g:.3} dB");
        // A two-point linear read loses 0.57 dB at 5 kHz and 3 dB at fs/4.
    }

    #[test]
    fn modulated_delay_noise_floor() {
        let sr = 48_000.0;
        let sweep = |i: usize| 480.0 + 144.0 * (TAU * 1.0 * i as f64 / sr).sin();
        let e = error_db(1024, 1000.0, sr, sweep);
        assert!(e < -75.0, "1 kHz: {e:.1} dB");
        let e = error_db(1024, 200.0, sr, sweep);
        assert!(e < -100.0, "200 Hz: {e:.1} dB");
        let e = error_db(1024, 5000.0, sr, sweep);
        assert!(e < -36.0, "5 kHz: {e:.1} dB");
    }

    #[test]
    fn fraction_keeps_its_precision_on_a_long_line() {
        let e = error_db(262_144, 1000.0, 48_000.0, |_| 200_000.37);
        assert!(e < -75.0, "{e:.1} dB");
    }
}

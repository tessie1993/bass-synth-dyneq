//! Delay compensation: parallel paths beside a module with latency (the oversampled distortion, the
//! limiter look-ahead) are delayed by the same number of samples, so they sum without comb filtering.

/// Time a change of the compensating delay crossfades over.
pub const XFADE_S: f32 = 0.005;

/// Stereo delay of a whole number of samples, fixed capacity, set per sample. A changed delay
/// crossfades from the old read point; a change during a crossfade waits for it to end. A delay of
/// zero returns the input unchanged.
pub struct LatComp {
    buf: Vec<[f32; 2]>,
    pos: usize,
    d: usize,
    from: usize,
    x: f32,
    fresh: bool,
}

impl LatComp {
    /// Holds delays up to `cap` samples. Allocates: build it off the audio thread.
    pub fn new(cap: usize) -> Self {
        Self {
            buf: vec![[0.0; 2]; cap + 1],
            pos: 0,
            d: 0,
            from: 0,
            x: 1.0,
            fresh: true,
        }
    }

    pub fn cap(&self) -> usize {
        self.buf.len() - 1
    }

    pub fn clear(&mut self) {
        self.buf.fill([0.0; 2]);
        self.pos = 0;
        self.d = 0;
        self.from = 0;
        self.x = 1.0;
        self.fresh = true;
    }

    /// Delay the last `tick` reads or crossfades to.
    pub fn delay(&self) -> usize {
        self.d
    }

    /// (`l`, `r`) delayed by `d` samples (at most `cap`); `step` is the crossfade increment per sample.
    #[inline(always)]
    pub fn tick(&mut self, l: f32, r: f32, d: usize, step: f32) -> (f32, f32) {
        let n = self.buf.len();
        let d = d.min(n - 1);
        self.buf[self.pos] = [l, r];
        if d != self.d {
            if self.fresh {
                self.x = 1.0;
                self.d = d;
            } else if self.x >= 1.0 {
                self.from = self.d;
                self.x = 0.0;
                self.d = d;
            }
        }
        self.fresh = false;
        let d = self.d;
        let at = |k: usize| self.buf[(self.pos + n - k) % n];
        let out = if self.x >= 1.0 {
            if d == 0 {
                (l, r)
            } else {
                let v = at(d);
                (v[0], v[1])
            }
        } else {
            self.x = (self.x + step).min(1.0);
            let (a, b) = (at(self.from), at(d));
            (a[0] + (b[0] - a[0]) * self.x, a[1] + (b[1] - a[1]) * self.x)
        };
        self.pos = (self.pos + 1) % n;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_delay_is_the_input_and_a_delay_shifts_it() {
        let mut c = LatComp::new(16);
        for i in 0..8 {
            let x = i as f32 + 0.5;
            assert_eq!(c.tick(x, -x, 0, 0.1), (x, -x));
        }
        let mut c = LatComp::new(16);
        let out: Vec<f32> = (0..12).map(|i| c.tick(i as f32, 0.0, 5, 0.1).0).collect();
        assert_eq!(&out[5..], &[0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
        assert_eq!(&out[..5], &[0.0; 5]);
    }

    #[test]
    fn a_changed_delay_crossfades_and_the_delay_is_capped() {
        let mut c = LatComp::new(8);
        for _ in 0..20 {
            c.tick(1.0, 1.0, 0, 0.25);
        }
        let ramp: Vec<f32> = (0..6)
            .map(|i| c.tick(if i < 3 { 1.0 } else { 0.0 }, 0.0, 4, 0.25).0)
            .collect();
        assert!(ramp.iter().all(|v| (0.0..=1.0).contains(v)));
        assert_eq!(c.delay(), 4);
        c.tick(0.0, 0.0, 99, 1.0);
        assert_eq!(c.delay(), c.cap());
    }

    #[test]
    fn a_change_during_a_crossfade_waits_for_it_to_end() {
        let mut c = LatComp::new(16);
        let mut out = Vec::new();
        for i in 0..40 {
            let d = match i {
                0..=9 => 0,
                10..=14 => 4,
                _ => 8,
            };
            out.push(c.tick(i as f32, 0.0, d, 0.1).0);
        }
        for i in 1..out.len() {
            let slope = out[i] - out[i - 1];
            assert!((slope - 1.0).abs() < 0.41, "slope {slope} at {i}: {out:?}");
        }
        assert_eq!(c.delay(), 8);
        assert_eq!(out[39], 31.0);
    }
}

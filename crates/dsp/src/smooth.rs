//! Click-free control values: a fixed-time ramp from the current value to a new target.

/// Shape of the ramp between two values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ramp {
    /// Equal steps: gains, pans, mixes.
    Linear,
    /// Equal ratios: frequencies. Falls back to equal steps when either end is not positive.
    Exp,
}

/// One smoothed value. At rest it holds the target bit for bit, so a settled control sounds exactly
/// as the raw parameter does.
#[derive(Clone, Copy, Debug)]
pub struct Smoother {
    cur: f32,
    target: f32,
    step: f32,
    left: u32,
    ramp: Ramp,
    ratio: bool,
}

impl Smoother {
    pub const fn new(ramp: Ramp, value: f32) -> Self {
        Self {
            cur: value,
            target: value,
            step: 0.0,
            left: 0,
            ramp,
            ratio: false,
        }
    }

    /// Jump to `value`: preset load, engine reset, a note from silence.
    #[inline]
    pub fn reset(&mut self, value: f32) {
        self.cur = value;
        self.target = value;
        self.left = 0;
    }

    /// Head for `value`, arriving `samples` calls of `tick` from now. An unchanged target keeps
    /// the ramp in progress.
    #[inline]
    pub fn set_target(&mut self, value: f32, samples: u32) {
        if value == self.target {
            return;
        }
        if samples == 0 || !value.is_finite() || !self.cur.is_finite() {
            self.reset(value);
            return;
        }
        self.target = value;
        self.left = samples;
        self.ratio = self.ramp == Ramp::Exp && self.cur > 0.0 && value > 0.0;
        self.step = if self.ratio {
            (value / self.cur).powf(1.0 / samples as f32)
        } else {
            (value - self.cur) / samples as f32
        };
    }

    #[inline(always)]
    pub fn is_smoothing(&self) -> bool {
        self.left > 0
    }

    /// Advance one sample and return the value; the last step lands on the target exactly.
    #[inline(always)]
    pub fn tick(&mut self) -> f32 {
        if self.left == 0 {
            return self.target;
        }
        self.left -= 1;
        self.cur = if self.left == 0 {
            self.target
        } else if self.ratio {
            self.cur * self.step
        } else {
            self.cur + self.step
        };
        self.cur
    }

    #[inline(always)]
    pub fn value(&self) -> f32 {
        self.cur
    }

    #[inline(always)]
    pub fn target(&self) -> f32 {
        self.target
    }
}

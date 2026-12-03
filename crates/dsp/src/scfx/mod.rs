// Ported from SoundCraft (MIT OR Apache-2.0), crates/dsp/src/util.rs and crates/dsp/src/biquad.rs
//! Effects and instruments ported per sample: building blocks shared by them.

pub mod drum_synth;
pub mod fdn_reverb;
pub mod hilbert;
pub mod subharmonic;

pub(crate) fn sane_sr(sr: f32) -> f32 {
    if sr.is_finite() && sr >= 1000.0 {
        sr.min(1_536_000.0)
    } else {
        48_000.0
    }
}

#[inline]
pub(crate) fn ms_to_samples(ms: f32, sr: f32) -> f32 {
    let s = ms * 0.001 * sr;
    if s.is_finite() {
        s.max(0.0)
    } else {
        0.0
    }
}

#[inline]
pub(crate) fn time_coef(ms: f32, sr: f32) -> f32 {
    let n = ms_to_samples(ms, sr);
    if n < 1.0e-3 {
        0.0
    } else {
        (-1.0 / n).exp()
    }
}

#[inline]
pub(crate) fn flush(x: f32) -> f32 {
    let a = x.abs();
    if (a > 1.0e-25) & (a < f32::INFINITY) {
        x
    } else {
        0.0
    }
}

#[inline]
pub(crate) fn db_to_gain(db: f32) -> f32 {
    if db.is_nan() || db <= -144.0 {
        0.0
    } else {
        10f32.powf(db.min(200.0) / 20.0)
    }
}

#[inline]
pub(crate) fn fin(x: f32) -> f32 {
    if x.is_finite() {
        x
    } else {
        0.0
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Smoother {
    cur: f32,
    target: f32,
    coef: f32,
}

impl Smoother {
    pub(crate) fn new(v: f32) -> Self {
        Self { cur: v, target: v, coef: 0.0 }
    }

    pub(crate) fn set_time(&mut self, ms: f32, sr: f32) {
        self.coef = time_coef(ms, sr);
    }

    pub(crate) fn set(&mut self, v: f32) {
        if v.is_finite() {
            self.target = v;
        }
    }

    pub(crate) fn snap(&mut self) {
        self.cur = self.target;
    }

    pub(crate) fn value(&self) -> f32 {
        self.cur
    }

    pub(crate) fn settling(&self) -> bool {
        self.cur != self.target
    }

    #[inline]
    pub(crate) fn next(&mut self) -> f32 {
        if self.cur != self.target {
            self.cur = self.target + (self.cur - self.target) * self.coef;
            if (self.cur - self.target).abs() <= 1.0e-6 * (1.0 + self.target.abs()) {
                self.cur = self.target;
            }
        }
        self.cur
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct DelayLine {
    buf: Vec<f32>,
    mask: usize,
    pos: usize,
}

impl DelayLine {
    pub(crate) fn allocate(&mut self, max_delay: usize) {
        let len = max_delay.saturating_add(4).clamp(4, 1 << 26).next_power_of_two();
        self.buf = vec![0.0; len];
        self.mask = len - 1;
        self.pos = 0;
    }

    pub(crate) fn clear(&mut self) {
        self.buf.iter_mut().for_each(|x| *x = 0.0);
    }

    pub(crate) fn max_delay(&self) -> f32 {
        self.buf.len().saturating_sub(3) as f32
    }

    #[inline]
    pub(crate) fn push(&mut self, x: f32) {
        if let Some(s) = self.buf.get_mut(self.pos) {
            *s = x;
        }
        self.pos = (self.pos + 1) & self.mask;
    }

    #[inline]
    pub(crate) fn tap(&self, d: usize) -> f32 {
        let idx = self.pos.wrapping_sub(d) & self.mask;
        self.buf.get(idx).copied().unwrap_or(0.0)
    }

    #[inline]
    pub(crate) fn read(&self, d: f32) -> f32 {
        let d = if d.is_finite() { d.clamp(1.0, self.max_delay().max(1.0)) } else { 1.0 };
        let i = d as usize;
        let f = d - i as f32;
        let a = self.tap(i);
        let b = self.tap(i + 1);
        a + (b - a) * f
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    LowPass,
    HighPass,
    BandPass,
    Peak,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Default for Biquad {
    fn default() -> Self {
        Self { b0: 1.0, b1: 0.0, b2: 0.0, a1: 0.0, a2: 0.0, z1: 0.0, z2: 0.0 }
    }
}

impl Biquad {
    pub(crate) fn set(&mut self, kind: Kind, freq: f32, q: f32, gain_db: f32, sample_rate: f32) {
        let sr = f64::from(sane_sr(sample_rate));
        let f = if freq.is_finite() { f64::from(freq).clamp(1.0, sr * 0.49) } else { 1000.0 };
        let q = if q.is_finite() { f64::from(q).clamp(0.025, 100.0) } else { std::f64::consts::FRAC_1_SQRT_2 };
        let g = if gain_db.is_finite() { f64::from(gain_db).clamp(-48.0, 48.0) } else { 0.0 };
        let w0 = std::f64::consts::TAU * f / sr;
        let (sw, cw) = w0.sin_cos();
        let alpha = sw / (2.0 * q);
        let a = 10f64.powf(g / 40.0);
        let (b0, b1, b2, a0, a1, a2) = match kind {
            Kind::LowPass => ((1.0 - cw) / 2.0, 1.0 - cw, (1.0 - cw) / 2.0, 1.0 + alpha, -2.0 * cw, 1.0 - alpha),
            Kind::HighPass => ((1.0 + cw) / 2.0, -(1.0 + cw), (1.0 + cw) / 2.0, 1.0 + alpha, -2.0 * cw, 1.0 - alpha),
            Kind::BandPass => (alpha, 0.0, -alpha, 1.0 + alpha, -2.0 * cw, 1.0 - alpha),
            Kind::Peak => (1.0 + alpha * a, -2.0 * cw, 1.0 - alpha * a, 1.0 + alpha / a, -2.0 * cw, 1.0 - alpha / a),
        };
        self.b0 = (b0 / a0) as f32;
        self.b1 = (b1 / a0) as f32;
        self.b2 = (b2 / a0) as f32;
        self.a1 = (a1 / a0) as f32;
        self.a2 = (a2 / a0) as f32;
    }

    pub(crate) fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }

    #[inline]
    pub(crate) fn tick(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = flush(self.b1 * x - self.a1 * y + self.z2);
        self.z2 = flush(self.b2 * x - self.a2 * y);
        y
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct DcBlocker {
    r: f32,
    x1: f32,
    y1: f32,
}

impl DcBlocker {
    pub(crate) fn new(hz: f32, sr: f32) -> Self {
        Self { r: (-std::f32::consts::TAU * hz / sane_sr(sr)).exp(), x1: 0.0, y1: 0.0 }
    }

    pub(crate) fn reset(&mut self) {
        self.x1 = 0.0;
        self.y1 = 0.0;
    }

    #[inline]
    pub(crate) fn tick(&mut self, x: f32) -> f32 {
        let y = flush(x - self.x1 + self.r * self.y1);
        self.x1 = x;
        self.y1 = y;
        y
    }
}

/// Rack params of the ported modules (ids `FX9_BASE` + index): subharmonic at `X9_SUB`,
/// FDN reverb at `X9_FDN`, shifter quality at `X9_SHIFT_HQ` (0 classic, 1 high quality).
pub const FX9_BASE: u32 = 4600;
pub const FX9_LEN: usize = 40;
pub const X9_SUB: usize = 0;
pub const X9_FDN: usize = 20;
pub const X9_SHIFT_HQ: usize = 36;

pub const FX9: [(f32, f32, f32); FX9_LEN] = fx9_table();

const fn fx9_table() -> [(f32, f32, f32); FX9_LEN] {
    let mut t = [(0.0, 1.0, 0.0); FX9_LEN];
    let mut i = 0;
    while i < subharmonic::SUB_PARAMS {
        t[X9_SUB + i] = subharmonic::SUB_TABLE[i];
        i += 1;
    }
    let mut i = 0;
    while i < fdn_reverb::FDN_PARAMS {
        t[X9_FDN + i] = fdn_reverb::FDN_TABLE[i];
        i += 1;
    }
    t
}

pub fn fx9_defaults() -> [f32; FX9_LEN] {
    FX9.map(|t| t.2)
}

/// Selectors and toggles among the FX9 params.
pub fn fx9_is_switch(i: usize) -> bool {
    matches!(i, 1 | 5 | 6 | 7 | 9 | 15) || i == X9_FDN + fdn_reverb::FDN_MODEL || i == X9_SHIFT_HQ
}

/// The subharmonic's params out of the FX9 block.
pub fn fx9_sub(x9: &[f32; FX9_LEN]) -> [f32; subharmonic::SUB_PARAMS] {
    std::array::from_fn(|i| x9[X9_SUB + i])
}

/// The FDN reverb's params out of the FX9 block.
pub fn fx9_fdn(x9: &[f32; FX9_LEN]) -> [f32; fdn_reverb::FDN_PARAMS] {
    std::array::from_fn(|i| x9[X9_FDN + i])
}

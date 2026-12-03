// Ported from SoundCraft (MIT OR Apache-2.0), crates/dsp/src/util.rs, biquad.rs, osc.rs
use std::f32::consts::TAU;

pub const MIN_DB: f32 = -144.0;

#[inline]
pub fn db_to_gain(db: f32) -> f32 {
    if db.is_nan() || db <= MIN_DB {
        0.0
    } else {
        10f32.powf(db.min(200.0) / 20.0)
    }
}

#[inline]
pub fn gain_to_db(g: f32) -> f32 {
    let a = g.abs();
    if a.is_nan() {
        return MIN_DB;
    }
    if a.is_infinite() {
        return f32::MAX;
    }
    (20.0 * a.log10()).max(MIN_DB)
}

#[inline]
pub fn ms_to_samples(ms: f32, sr: f32) -> f32 {
    let s = ms * 0.001 * sr;
    if s.is_finite() {
        s.max(0.0)
    } else {
        0.0
    }
}

#[inline]
pub fn time_coef(ms: f32, sr: f32) -> f32 {
    let n = ms_to_samples(ms, sr);
    if n < 1.0e-3 {
        0.0
    } else {
        (-1.0 / n).exp()
    }
}

#[inline]
pub fn flush(x: f32) -> f32 {
    let a = x.abs();
    if (a > 1.0e-25) & (a < f32::INFINITY) {
        x
    } else {
        0.0
    }
}

#[inline]
pub fn fin(x: f32) -> f32 {
    if x.is_finite() {
        x
    } else {
        0.0
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Smoother {
    cur: f32,
    target: f32,
    coef: f32,
}

impl Smoother {
    pub const fn new(v: f32) -> Self {
        Self { cur: v, target: v, coef: 0.0 }
    }

    pub fn set_time(&mut self, ms: f32, sr: f32) {
        self.coef = time_coef(ms, sr);
    }

    #[inline]
    pub fn set(&mut self, v: f32) {
        if v.is_finite() {
            self.target = v;
        }
    }

    pub fn snap(&mut self) {
        self.cur = self.target;
    }

    pub fn value(&self) -> f32 {
        self.cur
    }

    pub fn settling(&self) -> bool {
        self.cur != self.target
    }

    #[inline]
    pub fn next(&mut self) -> f32 {
        if self.cur != self.target {
            self.cur = self.target + (self.cur - self.target) * self.coef;
            if (self.cur - self.target).abs() <= 1.0e-6 * (1.0 + self.target.abs()) {
                self.cur = self.target;
            }
        }
        self.cur
    }

    pub fn advance(&mut self, n: usize) -> f32 {
        if self.cur != self.target {
            let k = self.coef.powi(n.min(i32::MAX as usize) as i32);
            self.cur = self.target + (self.cur - self.target) * k;
            if (self.cur - self.target).abs() <= 1.0e-6 * (1.0 + self.target.abs()) {
                self.cur = self.target;
            }
        }
        self.cur
    }
}

#[derive(Debug, Clone, Default)]
pub struct DelayLine {
    buf: Vec<f32>,
    mask: usize,
    pos: usize,
}

impl DelayLine {
    pub fn with_max(max_delay: usize) -> Self {
        let len = max_delay.saturating_add(4).clamp(4, 1 << 26).next_power_of_two();
        Self { buf: vec![0.0; len], mask: len - 1, pos: 0 }
    }

    pub fn clear(&mut self) {
        self.buf.fill(0.0);
    }

    pub fn max_delay(&self) -> f32 {
        self.buf.len().saturating_sub(3) as f32
    }

    #[inline]
    pub fn push(&mut self, x: f32) {
        if let Some(s) = self.buf.get_mut(self.pos) {
            *s = x;
        }
        self.pos = (self.pos + 1) & self.mask;
    }

    #[inline]
    pub fn tap(&self, d: usize) -> f32 {
        let idx = self.pos.wrapping_sub(d) & self.mask;
        self.buf.get(idx).copied().unwrap_or(0.0)
    }

    #[inline]
    pub fn read(&self, d: f32) -> f32 {
        let d = if d.is_finite() { d.clamp(1.0, self.max_delay().max(1.0)) } else { 1.0 };
        let i = d as usize;
        let f = d - i as f32;
        let a = self.tap(i);
        let b = self.tap(i + 1);
        a + (b - a) * f
    }

    #[inline]
    pub fn read_cubic(&self, d: f32) -> f32 {
        let d = if d.is_finite() { d.clamp(2.0, (self.max_delay() - 1.0).max(2.0)) } else { 2.0 };
        let i = d as usize;
        let f = d - i as f32;
        let xm1 = self.tap(i - 1);
        let x0 = self.tap(i);
        let x1 = self.tap(i + 1);
        let x2 = self.tap(i + 2);
        let c1 = 0.5 * (x1 - xm1);
        let c2 = xm1 - 2.5 * x0 + 2.0 * x1 - 0.5 * x2;
        let c3 = 0.5 * (x2 - xm1) + 1.5 * (x0 - x1);
        ((c3 * f + c2) * f + c1) * f + x0
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Rng(u32);

impl Rng {
    pub const fn new(seed: u32) -> Self {
        Self(if seed == 0 { 0x9E37_79B9 } else { seed })
    }

    #[inline]
    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }

    #[inline]
    pub fn bipolar(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 * (2.0 / 16_777_216.0) - 1.0
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PinkNoise {
    b: [f32; 7],
}

impl PinkNoise {
    pub const fn new() -> Self {
        Self { b: [0.0; 7] }
    }

    #[inline]
    pub fn next(&mut self, white: f32) -> f32 {
        let b = &mut self.b;
        b[0] = 0.99886 * b[0] + white * 0.0555179;
        b[1] = 0.99332 * b[1] + white * 0.0750759;
        b[2] = 0.96900 * b[2] + white * 0.153_852;
        b[3] = 0.86650 * b[3] + white * 0.3104856;
        b[4] = 0.55000 * b[4] + white * 0.5329522;
        b[5] = -0.7616 * b[5] - white * 0.016_898;
        let out = b[0] + b[1] + b[2] + b[3] + b[4] + b[5] + b[6] + white * 0.5362;
        b[6] = white * 0.115926;
        out * 0.11
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Lfo {
    phase: f32,
}

impl Lfo {
    pub const fn new() -> Self {
        Self { phase: 0.0 }
    }

    pub fn reset(&mut self) {
        self.phase = 0.0;
    }

    #[inline]
    pub fn tick(&mut self, inc: f32) -> f32 {
        let inc = if inc.is_finite() { inc.clamp(0.0, 0.5) } else { 0.0 };
        self.phase += inc;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        self.phase
    }

    #[inline]
    pub fn sin_at(phase: f32) -> f32 {
        (phase * TAU).sin()
    }
}

#[derive(Debug, Clone, Copy)]
pub struct DcBlocker {
    r: f32,
    x1: f32,
    y1: f32,
}

impl DcBlocker {
    pub fn new(cutoff_hz: f32, sr: f32) -> Self {
        let mut d = Self { r: 0.995, x1: 0.0, y1: 0.0 };
        d.set_cutoff(cutoff_hz, sr);
        d
    }

    pub fn set_cutoff(&mut self, cutoff_hz: f32, sr: f32) {
        let fc = if cutoff_hz.is_finite() { cutoff_hz.clamp(0.1, 1000.0) } else { 5.0 };
        self.r = (-TAU * fc / sr.max(1000.0)).exp();
    }

    pub fn reset(&mut self) {
        self.x1 = 0.0;
        self.y1 = 0.0;
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let y = x - self.x1 + self.r * self.y1;
        self.x1 = x;
        self.y1 = flush(y);
        self.y1
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterType {
    LowPass,
    HighPass,
    BandPass,
    Notch,
    Peak,
    LowShelf,
    HighShelf,
    LowPass1,
    HighPass1,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Coeffs {
    pub b0: f32,
    pub b1: f32,
    pub b2: f32,
    pub a1: f32,
    pub a2: f32,
}

impl Default for Coeffs {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Coeffs {
    pub const IDENTITY: Coeffs = Coeffs { b0: 1.0, b1: 0.0, b2: 0.0, a1: 0.0, a2: 0.0 };

    pub fn design(kind: FilterType, freq: f32, q: f32, gain_db: f32, sample_rate: f32) -> Coeffs {
        use std::f64::consts::PI;
        let sr = f64::from(sample_rate.max(1000.0));
        let f = if freq.is_finite() { f64::from(freq).clamp(1.0, sr * 0.49) } else { 1000.0 };
        let q = if q.is_finite() { f64::from(q).clamp(0.025, 100.0) } else { std::f64::consts::FRAC_1_SQRT_2 };
        let g = if gain_db.is_finite() { f64::from(gain_db).clamp(-48.0, 48.0) } else { 0.0 };
        let w0 = 2.0 * PI * f / sr;
        let (sw, cw) = w0.sin_cos();
        let alpha = sw / (2.0 * q);
        let a = 10f64.powf(g / 40.0);
        let (b0, b1, b2, a0, a1, a2) = match kind {
            FilterType::LowPass => ((1.0 - cw) / 2.0, 1.0 - cw, (1.0 - cw) / 2.0, 1.0 + alpha, -2.0 * cw, 1.0 - alpha),
            FilterType::HighPass => ((1.0 + cw) / 2.0, -(1.0 + cw), (1.0 + cw) / 2.0, 1.0 + alpha, -2.0 * cw, 1.0 - alpha),
            FilterType::BandPass => (alpha, 0.0, -alpha, 1.0 + alpha, -2.0 * cw, 1.0 - alpha),
            FilterType::Notch => (1.0, -2.0 * cw, 1.0, 1.0 + alpha, -2.0 * cw, 1.0 - alpha),
            FilterType::Peak => (1.0 + alpha * a, -2.0 * cw, 1.0 - alpha * a, 1.0 + alpha / a, -2.0 * cw, 1.0 - alpha / a),
            FilterType::LowShelf => {
                let s = 2.0 * a.sqrt() * alpha;
                (
                    a * ((a + 1.0) - (a - 1.0) * cw + s),
                    2.0 * a * ((a - 1.0) - (a + 1.0) * cw),
                    a * ((a + 1.0) - (a - 1.0) * cw - s),
                    (a + 1.0) + (a - 1.0) * cw + s,
                    -2.0 * ((a - 1.0) + (a + 1.0) * cw),
                    (a + 1.0) + (a - 1.0) * cw - s,
                )
            }
            FilterType::HighShelf => {
                let s = 2.0 * a.sqrt() * alpha;
                (
                    a * ((a + 1.0) + (a - 1.0) * cw + s),
                    -2.0 * a * ((a - 1.0) + (a + 1.0) * cw),
                    a * ((a + 1.0) + (a - 1.0) * cw - s),
                    (a + 1.0) - (a - 1.0) * cw + s,
                    2.0 * ((a - 1.0) - (a + 1.0) * cw),
                    (a + 1.0) - (a - 1.0) * cw - s,
                )
            }
            FilterType::LowPass1 | FilterType::HighPass1 => {
                let k = (w0 / 2.0).tan();
                let norm = 1.0 / (1.0 + k);
                let a1 = (k - 1.0) * norm;
                return if kind == FilterType::LowPass1 {
                    Coeffs { b0: (k * norm) as f32, b1: (k * norm) as f32, b2: 0.0, a1: a1 as f32, a2: 0.0 }
                } else {
                    Coeffs { b0: norm as f32, b1: -norm as f32, b2: 0.0, a1: a1 as f32, a2: 0.0 }
                };
            }
        };
        let c = Coeffs { b0: (b0 / a0) as f32, b1: (b1 / a0) as f32, b2: (b2 / a0) as f32, a1: (a1 / a0) as f32, a2: (a2 / a0) as f32 };
        if [c.b0, c.b1, c.b2, c.a1, c.a2].iter().all(|v| v.is_finite()) {
            c
        } else {
            Coeffs::IDENTITY
        }
    }

    pub fn magnitude_db(&self, freq: f32, sample_rate: f32) -> f32 {
        use std::f64::consts::PI;
        let sr = f64::from(sample_rate.max(1000.0));
        let f = if freq.is_finite() { f64::from(freq).clamp(0.0, sr * 0.5) } else { 0.0 };
        let w = 2.0 * PI * f / sr;
        let (s1, c1) = w.sin_cos();
        let (s2, c2) = (2.0 * w).sin_cos();
        let (b0, b1, b2, a1, a2) = (f64::from(self.b0), f64::from(self.b1), f64::from(self.b2), f64::from(self.a1), f64::from(self.a2));
        let nr = b0 + b1 * c1 + b2 * c2;
        let ni = -(b1 * s1 + b2 * s2);
        let dr = 1.0 + a1 * c1 + a2 * c2;
        let di = -(a1 * s1 + a2 * s2);
        let num = nr * nr + ni * ni;
        let den = (dr * dr + di * di).max(1e-30);
        let db = 10.0 * (num / den).max(1e-30).log10();
        db.max(-300.0) as f32
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Biquad {
    pub coeffs: Coeffs,
    z1: f32,
    z2: f32,
}

impl Biquad {
    pub fn set(&mut self, kind: FilterType, freq: f32, q: f32, gain_db: f32, sample_rate: f32) {
        self.coeffs = Coeffs::design(kind, freq, q, gain_db, sample_rate);
    }

    pub fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }

    #[inline]
    pub fn process_sample(&mut self, x: f32) -> f32 {
        let c = &self.coeffs;
        let y = c.b0 * x + self.z1;
        self.z1 = flush(c.b1 * x - c.a1 * y + self.z2);
        self.z2 = flush(c.b2 * x - c.a2 * y);
        if y.is_finite() {
            y
        } else {
            self.reset();
            0.0
        }
    }
}

pub const BUTTERWORTH4_QS: [f32; 2] = [0.541_196_1, 1.306_563];

#[inline]
fn poly_blep(t: f32, dt: f32) -> f32 {
    if dt <= 0.0 {
        0.0
    } else if t < dt {
        let t = t / dt;
        2.0 * t - t * t - 1.0
    } else if t > 1.0 - dt {
        let t = (t - 1.0) / dt;
        t * t + 2.0 * t + 1.0
    } else {
        0.0
    }
}

/// Waveforms by index: sine, square, saw, triangle, white noise, pink noise.
#[derive(Debug, Clone, Copy)]
pub struct Osc {
    pub phase: f32,
    rng: Rng,
    pink: PinkNoise,
}

impl Osc {
    pub const fn new(seed: u32) -> Self {
        Self { phase: 0.0, rng: Rng::new(seed), pink: PinkNoise::new() }
    }

    pub fn reset(&mut self) {
        self.phase = 0.0;
        self.pink = PinkNoise::new();
    }

    #[inline]
    pub fn next(&mut self, wave: usize, inc: f32) -> f32 {
        let dt = if inc.is_finite() { inc.clamp(0.0, 0.49) } else { 0.0 };
        let t = self.phase;
        let out = match wave {
            1 => {
                let naive = if t < 0.5 { 1.0 } else { -1.0 };
                let t2 = if t + 0.5 >= 1.0 { t - 0.5 } else { t + 0.5 };
                naive + poly_blep(t, dt) - poly_blep(t2, dt)
            }
            2 => 2.0 * t - 1.0 - poly_blep(t, dt),
            3 => {
                let u = t + 0.25;
                let u = if u >= 1.0 { u - 1.0 } else { u };
                1.0 - 4.0 * (u - 0.5).abs()
            }
            4 => self.rng.bipolar(),
            5 => {
                let w = self.rng.bipolar();
                self.pink.next(w).clamp(-1.0, 1.0)
            }
            _ => (t * TAU).sin(),
        };
        self.phase += dt;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        out
    }
}

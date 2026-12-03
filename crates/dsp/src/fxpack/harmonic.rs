// Ported from SoundCraft (MIT OR Apache-2.0), crates/dsp/src/plugins/harmonic.rs
use super::dsp::{db_to_gain, fin, flush, DcBlocker, Rng, Smoother};
use super::modulation::choice;
use super::{Ctx, P, CHO, LIN, LOG};

/// drive dB, asymmetry %, tone Hz, mix %, output dB.
pub static SAT_PARAMS: [P; 5] = [
    P::new(0.0, 36.0, 6.0, LIN),
    P::new(0.0, 100.0, 0.0, LIN),
    P::new(1000.0, 20000.0, 20000.0, LOG),
    P::new(0.0, 100.0, 100.0, LIN),
    P::new(-24.0, 12.0, 0.0, LIN),
];

/// Smooth tanh waveshaper normalized so a full-scale input still peaks near full scale;
/// asymmetry adds even harmonics with the DC removed.
pub struct Saturator {
    sr: f32,
    dc: [DcBlocker; 2],
    lp: [f32; 2],
    drive: Smoother,
    bias: Smoother,
    mix: Smoother,
    out: Smoother,
    tone_key: f32,
    tone: f32,
}

impl Saturator {
    pub fn new(sr: f32) -> Self {
        let mut s = Self {
            sr: 0.0,
            dc: [DcBlocker::new(10.0, sr); 2],
            lp: [0.0; 2],
            drive: Smoother::new(1.0),
            bias: Smoother::new(0.0),
            mix: Smoother::new(1.0),
            out: Smoother::new(1.0),
            tone_key: f32::NAN,
            tone: 0.0,
        };
        s.prep(sr);
        s
    }

    fn prep(&mut self, sr: f32) {
        self.sr = sr;
        self.dc = [DcBlocker::new(10.0, sr); 2];
        for s in [&mut self.drive, &mut self.bias, &mut self.mix, &mut self.out] {
            s.set_time(20.0, sr);
        }
        self.tone_key = f32::NAN;
    }

    fn update(&mut self, v: &[f32], sr: f32) {
        if sr != self.sr {
            self.prep(sr);
        }
        self.drive.set(db_to_gain(v[0]));
        self.bias.set(v[1] / 100.0 * 0.5);
        self.mix.set(v[3] / 100.0);
        self.out.set(db_to_gain(v[4]));
        if v[2] != self.tone_key {
            self.tone_key = v[2];
            self.tone = if v[2] >= 19_999.0 { 0.0 } else { (-std::f32::consts::TAU * v[2] / self.sr).exp() };
        }
    }

    pub fn restart(&mut self, v: &[f32], c: &Ctx) {
        self.update(v, c.sr);
        self.dc.iter_mut().for_each(DcBlocker::reset);
        self.lp = [0.0; 2];
        for s in [&mut self.drive, &mut self.bias, &mut self.mix, &mut self.out] {
            s.snap();
        }
    }

    #[inline]
    pub fn tick(&mut self, l: f32, r: f32, v: &[f32], c: &Ctx) -> (f32, f32) {
        self.update(v, c.sr);
        let a = self.tone;
        let g = self.drive.next();
        let b = self.bias.next();
        let m = self.mix.next();
        let o = self.out.next();
        let tb = b.tanh();
        let norm = 1.0 / ((g + b).tanh() - tb).max(1e-3);
        let mut out = [l, r];
        for (ch, x) in out.iter_mut().enumerate() {
            let dry = fin(*x);
            let mut y = ((g * dry + b).tanh() - tb) * norm;
            if b > 0.0 {
                y = self.dc[ch].process(y);
            }
            if a > 0.0 {
                let lp = &mut self.lp[ch];
                *lp = flush(y + (*lp - y) * a);
                y = *lp;
            }
            *x = (dry * (1.0 - m) + y * m) * o;
        }
        (out[0], out[1])
    }
}

/// bits, sample rate Hz, noise %, mix %.
pub static LOFI_PARAMS: [P; 4] = [
    P::new(1.0, 24.0, 8.0, LIN),
    P::new(500.0, 48000.0, 11025.0, LOG),
    P::new(0.0, 100.0, 0.0, LIN),
    P::new(0.0, 100.0, 100.0, LIN),
];

/// Bit crusher and sample-and-hold decimator with optional hiss.
pub struct LoFi {
    sr: f32,
    held: [f32; 2],
    phase: f32,
    rng: Rng,
    mix: Smoother,
    noise: Smoother,
}

impl LoFi {
    pub fn new(sr: f32) -> Self {
        let mut l = Self { sr: 0.0, held: [0.0; 2], phase: 1.0, rng: Rng::new(77), mix: Smoother::new(1.0), noise: Smoother::new(0.0) };
        l.prep(sr);
        l
    }

    fn prep(&mut self, sr: f32) {
        self.sr = sr;
        self.mix.set_time(20.0, sr);
        self.noise.set_time(20.0, sr);
    }

    fn update(&mut self, v: &[f32], sr: f32) {
        if sr != self.sr {
            self.prep(sr);
        }
        self.mix.set(v[3] / 100.0);
        let n = v[2] / 100.0;
        self.noise.set(n * n * 0.1);
    }

    pub fn restart(&mut self, v: &[f32], c: &Ctx) {
        self.update(v, c.sr);
        self.held = [0.0; 2];
        self.phase = 1.0;
        self.mix.snap();
        self.noise.snap();
    }

    #[inline]
    pub fn tick(&mut self, l: f32, r: f32, v: &[f32], c: &Ctx) -> (f32, f32) {
        self.update(v, c.sr);
        let step = 2f32.powf(1.0 - v[0]);
        let inc = (v[1] / self.sr).min(1.0);
        let m = self.mix.next();
        let nz = self.noise.next();
        self.phase += inc;
        let grab = self.phase >= 1.0;
        if grab {
            self.phase -= 1.0;
        }
        let mut out = [l, r];
        for (ch, x) in out.iter_mut().enumerate() {
            let dry = fin(*x);
            let h = &mut self.held[ch];
            if grab {
                let noisy = dry + if nz > 0.0 { self.rng.bipolar() * nz } else { 0.0 };
                *h = (noisy / step).round() * step;
            }
            *x = dry * (1.0 - m) + *h * m;
        }
        (out[0], out[1])
    }
}

/// mode (half wave, full wave), mix %, output dB.
pub static RECT_PARAMS: [P; 3] = [P::new(0.0, 1.0, 1.0, CHO), P::new(0.0, 100.0, 100.0, LIN), P::new(-24.0, 12.0, 0.0, LIN)];

/// Half or full wave rectifier (octave-up harmonics) with DC removal.
pub struct Rectifier {
    sr: f32,
    dc: [DcBlocker; 2],
    mix: Smoother,
    out: Smoother,
}

impl Rectifier {
    pub fn new(sr: f32) -> Self {
        let mut r = Self { sr: 0.0, dc: [DcBlocker::new(10.0, sr); 2], mix: Smoother::new(1.0), out: Smoother::new(1.0) };
        r.prep(sr);
        r
    }

    fn prep(&mut self, sr: f32) {
        self.sr = sr;
        self.dc = [DcBlocker::new(10.0, sr); 2];
        self.mix.set_time(20.0, sr);
        self.out.set_time(20.0, sr);
    }

    fn update(&mut self, v: &[f32], sr: f32) {
        if sr != self.sr {
            self.prep(sr);
        }
        self.mix.set(v[1] / 100.0);
        self.out.set(db_to_gain(v[2]));
    }

    pub fn restart(&mut self, v: &[f32], c: &Ctx) {
        self.update(v, c.sr);
        self.dc.iter_mut().for_each(DcBlocker::reset);
        self.mix.snap();
        self.out.snap();
    }

    #[inline]
    pub fn tick(&mut self, l: f32, r: f32, v: &[f32], c: &Ctx) -> (f32, f32) {
        self.update(v, c.sr);
        let full = choice(v[0]) == 1;
        let m = self.mix.next();
        let o = self.out.next();
        let mut out = [l, r];
        for (ch, x) in out.iter_mut().enumerate() {
            let dry = fin(*x);
            let rr = if full { dry.abs() } else { dry.max(0.0) };
            let wet = self.dc[ch].process(rr);
            *x = (dry * (1.0 - m) + wet * m) * o;
        }
        (out[0], out[1])
    }
}

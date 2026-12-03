// Ported from SoundCraft (MIT OR Apache-2.0), crates/dsp/src/plugins/modulation.rs
use super::dsp::{fin, flush, ms_to_samples, time_coef, DelayLine, Lfo, Rng, Smoother};
use super::{Ctx, P, CHO, LIN, LOG};

#[inline]
fn channel_phase(phase: f32, c: usize, spread: f32) -> f32 {
    let p = phase + if c % 2 == 1 { spread } else { 0.0 };
    if p >= 1.0 {
        p - 1.0
    } else {
        p
    }
}

fn tail_for(longest_ms: f32, fb_pct: f32, sr: f32) -> usize {
    let fb = (fb_pct.abs() / 100.0).clamp(0.0, 0.99);
    let repeats = if fb < 1e-3 { 1.0 } else { (-60.0 / (20.0 * fb.log10())).min(500.0) + 1.0 };
    ms_to_samples(longest_ms * repeats, sr) as usize
}

const MAX_DELAY_MS: f32 = 2000.0;
const MOD_DELAY_DEPTH_MS: f32 = 5.0;

pub static DELAY_PARAMS: [P; 6] = [
    P::new(1.0, MAX_DELAY_MS, 250.0, LOG),
    P::new(-99.0, 99.0, 30.0, LIN),
    P::new(0.0, 100.0, 30.0, LIN),
    P::new(0.01, 10.0, 0.5, LOG),
    P::new(0.0, 100.0, 0.0, LIN),
    P::new(500.0, 20000.0, 12000.0, LOG),
];

/// Feedback delay with modulation and a low-pass in the feedback path.
pub struct ModDelay {
    sr: f32,
    lines: [DelayLine; 2],
    lp: [f32; 2],
    lfo: Lfo,
    time: Smoother,
    fb: Smoother,
    mix: Smoother,
    depth: Smoother,
    lp_key: f32,
    lp_coef: f32,
}

impl ModDelay {
    pub fn new(sr: f32) -> Self {
        let max = ms_to_samples(MAX_DELAY_MS + 2.0 * MOD_DELAY_DEPTH_MS, sr) as usize + 8;
        let mut d = Self {
            sr: 0.0,
            lines: [DelayLine::with_max(max), DelayLine::with_max(max)],
            lp: [0.0; 2],
            lfo: Lfo::new(),
            time: Smoother::new(250.0),
            fb: Smoother::new(0.0),
            mix: Smoother::new(0.0),
            depth: Smoother::new(0.0),
            lp_key: f32::NAN,
            lp_coef: 0.0,
        };
        d.prep(sr);
        d
    }

    fn prep(&mut self, sr: f32) {
        self.sr = sr;
        self.time.set_time(120.0, sr);
        for s in [&mut self.fb, &mut self.mix, &mut self.depth] {
            s.set_time(20.0, sr);
        }
        self.lp_key = f32::NAN;
    }

    fn update(&mut self, v: &[f32], sr: f32) {
        if sr != self.sr {
            self.prep(sr);
        }
        self.time.set(v[0]);
        self.fb.set(v[1] / 100.0);
        self.mix.set(v[2] / 100.0);
        self.depth.set(v[4] / 100.0 * MOD_DELAY_DEPTH_MS);
        if v[5] != self.lp_key {
            self.lp_key = v[5];
            self.lp_coef = (-std::f32::consts::TAU * v[5] / self.sr).exp();
        }
    }

    pub fn restart(&mut self, v: &[f32], c: &Ctx) {
        self.update(v, c.sr);
        self.lines.iter_mut().for_each(DelayLine::clear);
        self.lp = [0.0; 2];
        self.lfo.reset();
        for s in [&mut self.time, &mut self.fb, &mut self.mix, &mut self.depth] {
            s.snap();
        }
    }

    #[inline]
    pub fn tick(&mut self, l: f32, r: f32, v: &[f32], c: &Ctx) -> (f32, f32) {
        self.update(v, c.sr);
        let phase = self.lfo.tick(v[3] / self.sr);
        let t = self.time.next();
        let fb = self.fb.next();
        let m = self.mix.next();
        let depth = self.depth.next();
        let a = self.lp_coef;
        let mut out = [l, r];
        for (ch, x) in out.iter_mut().enumerate() {
            let dry = fin(*x);
            let modv = depth * 0.5 * (1.0 + Lfo::sin_at(channel_phase(phase, ch, 0.25)));
            let d = ms_to_samples(t + modv, self.sr);
            let line = &mut self.lines[ch];
            let y = line.read_cubic(d);
            let lp = &mut self.lp[ch];
            *lp = flush(y + (*lp - y) * a);
            line.push(flush(dry + fb * *lp));
            *x = dry * (1.0 - m) + *lp * m;
        }
        (out[0], out[1])
    }

    pub fn tail_samples(v: &[f32], sr: f32) -> usize {
        tail_for(v[0], v[1], sr)
    }
}

pub static CHORUS_PARAMS: [P; 6] = [
    P::new(0.05, 5.0, 0.8, LOG),
    P::new(0.0, 100.0, 50.0, LIN),
    P::new(5.0, 30.0, 12.0, LIN),
    P::new(0.0, 90.0, 0.0, LIN),
    P::new(0.0, 100.0, 50.0, LIN),
    P::new(0.0, 100.0, 100.0, LIN),
];

pub static FLANGER_PARAMS: [P; 5] = [
    P::new(0.02, 5.0, 0.25, LOG),
    P::new(0.0, 100.0, 70.0, LIN),
    P::new(0.1, 10.0, 2.0, LIN),
    P::new(-95.0, 95.0, 50.0, LIN),
    P::new(0.0, 100.0, 50.0, LIN),
];

/// Modulated short delay used by both Chorus and Flanger.
pub struct ModFx {
    chorus: bool,
    sr: f32,
    lines: [DelayLine; 2],
    fbs: [f32; 2],
    lfo: Lfo,
    delay: Smoother,
    depth: Smoother,
    fb: Smoother,
    mix: Smoother,
}

impl ModFx {
    pub fn new(sr: f32, chorus: bool) -> Self {
        let max = ms_to_samples(45.0, sr) as usize + 8;
        let mut m = Self {
            chorus,
            sr: 0.0,
            lines: [DelayLine::with_max(max), DelayLine::with_max(max)],
            fbs: [0.0; 2],
            lfo: Lfo::new(),
            delay: Smoother::new(0.0),
            depth: Smoother::new(0.0),
            fb: Smoother::new(0.0),
            mix: Smoother::new(0.0),
        };
        m.prep(sr);
        m
    }

    fn prep(&mut self, sr: f32) {
        self.sr = sr;
        for s in [&mut self.delay, &mut self.depth, &mut self.fb, &mut self.mix] {
            s.set_time(30.0, sr);
        }
    }

    fn update(&mut self, v: &[f32], sr: f32) {
        if sr != self.sr {
            self.prep(sr);
        }
        self.delay.set(v[2]);
        self.depth.set(v[1] / 100.0);
        self.fb.set(v[3] / 100.0);
        self.mix.set(v[4] / 100.0);
    }

    pub fn restart(&mut self, v: &[f32], c: &Ctx) {
        self.update(v, c.sr);
        self.lines.iter_mut().for_each(DelayLine::clear);
        self.fbs = [0.0; 2];
        self.lfo.reset();
        for s in [&mut self.delay, &mut self.depth, &mut self.fb, &mut self.mix] {
            s.snap();
        }
    }

    #[inline]
    pub fn tick(&mut self, l: f32, r: f32, v: &[f32], c: &Ctx) -> (f32, f32) {
        self.update(v, c.sr);
        let spread = if self.chorus { 0.25 * v[5] / 100.0 } else { 0.25 };
        let phase = self.lfo.tick(v[0] / self.sr);
        let base = self.delay.next();
        let depth = self.depth.next();
        let fb = self.fb.next();
        let m = self.mix.next();
        let mut out = [l, r];
        for (ch, x) in out.iter_mut().enumerate() {
            let dry = fin(*x);
            let s = Lfo::sin_at(channel_phase(phase, ch, spread));
            let ms = if self.chorus { base + depth * 6.0 * 0.5 * (1.0 + s) } else { (base * (1.0 - depth * 0.5 * (1.0 - s))).max(0.05) };
            let line = &mut self.lines[ch];
            line.push(flush(dry + fb * self.fbs[ch]));
            let y = line.read_cubic(ms_to_samples(ms, self.sr).max(2.0));
            self.fbs[ch] = flush(y);
            *x = dry * (1.0 - m) + y * m;
        }
        (out[0], out[1])
    }

    pub fn tail_samples(chorus: bool, v: &[f32], sr: f32) -> usize {
        let longest = if chorus { v[2] + v[1] / 100.0 * 6.0 } else { v[2] };
        let fb = (v[3].abs() / 100.0).clamp(0.0, 0.99);
        let repeats = if fb < 1e-3 { 1.0 } else { (-60.0 / (20.0 * fb.log10())).min(500.0) + 1.0 };
        ms_to_samples((longest * repeats).max(200.0), sr) as usize
    }
}

const STAGE_COUNTS: [usize; 5] = [2, 4, 6, 8, 12];
const MAX_STAGES: usize = 12;

pub static PHASER_PARAMS: [P; 6] = [
    P::new(0.02, 5.0, 0.5, LOG),
    P::new(0.0, 100.0, 70.0, LIN),
    P::new(0.0, 4.0, 2.0, CHO),
    P::new(-95.0, 95.0, 40.0, LIN),
    P::new(100.0, 4000.0, 800.0, LOG),
    P::new(0.0, 100.0, 50.0, LIN),
];

/// Cascade of modulated first-order allpasses with feedback.
pub struct Phaser {
    sr: f32,
    z: [[f32; MAX_STAGES]; 2],
    fbs: [f32; 2],
    lfo: Lfo,
    depth: Smoother,
    fb: Smoother,
    center: Smoother,
    mix: Smoother,
}

impl Phaser {
    pub fn new(sr: f32) -> Self {
        let mut p = Self {
            sr: 0.0,
            z: [[0.0; MAX_STAGES]; 2],
            fbs: [0.0; 2],
            lfo: Lfo::new(),
            depth: Smoother::new(0.0),
            fb: Smoother::new(0.0),
            center: Smoother::new(800.0),
            mix: Smoother::new(0.0),
        };
        p.prep(sr);
        p
    }

    fn prep(&mut self, sr: f32) {
        self.sr = sr;
        for s in [&mut self.depth, &mut self.fb, &mut self.center, &mut self.mix] {
            s.set_time(30.0, sr);
        }
    }

    fn update(&mut self, v: &[f32], sr: f32) {
        if sr != self.sr {
            self.prep(sr);
        }
        self.depth.set(v[1] / 100.0);
        self.fb.set(v[3] / 100.0);
        self.center.set(v[4]);
        self.mix.set(v[5] / 100.0);
    }

    pub fn restart(&mut self, v: &[f32], c: &Ctx) {
        self.update(v, c.sr);
        self.z = [[0.0; MAX_STAGES]; 2];
        self.fbs = [0.0; 2];
        self.lfo.reset();
        for s in [&mut self.depth, &mut self.fb, &mut self.center, &mut self.mix] {
            s.snap();
        }
    }

    #[inline]
    pub fn tick(&mut self, l: f32, r: f32, v: &[f32], c: &Ctx) -> (f32, f32) {
        self.update(v, c.sr);
        let stages = STAGE_COUNTS[(v[2].max(0.0).round() as usize).min(4)];
        let nyq = self.sr * 0.45;
        let phase = self.lfo.tick(v[0] / self.sr);
        let depth = self.depth.next();
        let fb = self.fb.next();
        let center = self.center.next();
        let m = self.mix.next();
        let mut out = [l, r];
        for (ch, x) in out.iter_mut().enumerate() {
            let dry = fin(*x);
            let s = Lfo::sin_at(channel_phase(phase, ch, 0.25));
            let f = (center * 2f32.powf(2.0 * depth * s)).clamp(20.0, nyq);
            let t = (std::f32::consts::PI * f / self.sr).tan();
            let a = (t - 1.0) / (t + 1.0);
            let mut y = dry + fb * self.fbs[ch];
            for zi in self.z[ch].iter_mut().take(stages) {
                let o = a * y + *zi;
                *zi = flush(y - a * o);
                y = o;
            }
            self.fbs[ch] = flush(y);
            *x = dry * (1.0 - m) + y * m;
        }
        (out[0], out[1])
    }
}

const RING_MIN_HZ: f32 = 20.0;
const RING_MOD_OCTAVES: f32 = 2.0;
const RING_FM_SWING_MS: f32 = 1.0;
const RING_SEED: u32 = 0x5EED_1234;

/// effect (ring, frequency mod, resonator +, resonator -), frequency, resonance %, mod source
/// (LFO, envelope, sample and hold), mod rate, mod depth %, mix %.
pub static RING_PARAMS: [P; 7] = [
    P::new(0.0, 3.0, 0.0, CHO),
    P::new(RING_MIN_HZ, 5000.0, 440.0, LOG),
    P::new(0.0, 95.0, 50.0, LIN),
    P::new(0.0, 2.0, 0.0, CHO),
    P::new(0.05, 20.0, 1.0, LOG),
    P::new(0.0, 100.0, 0.0, LIN),
    P::new(0.0, 100.0, 100.0, LIN),
];

/// Ring modulation, frequency modulation and positive or negative comb resonators, with the
/// frequency moved by an LFO, an envelope follower or a sample-and-hold source.
pub struct RingMod {
    sr: f32,
    lines: [DelayLine; 2],
    lfo: Lfo,
    rng: Rng,
    carrier: f32,
    env: f32,
    env_attack: f32,
    env_release: f32,
    held: f32,
    hold_left: usize,
    last_effect: usize,
    freq: Smoother,
    res: Smoother,
    depth: Smoother,
    mix: Smoother,
}

impl RingMod {
    pub fn new(sr: f32) -> Self {
        let comb = sr / (RING_MIN_HZ * 2f32.powf(-RING_MOD_OCTAVES));
        let max = comb.max(ms_to_samples(2.0 * RING_FM_SWING_MS, sr)) as usize + 8;
        let mut r = Self {
            sr: 0.0,
            lines: [DelayLine::with_max(max), DelayLine::with_max(max)],
            lfo: Lfo::new(),
            rng: Rng::new(RING_SEED),
            carrier: 0.0,
            env: 0.0,
            env_attack: 0.0,
            env_release: 0.0,
            held: 0.0,
            hold_left: 0,
            last_effect: 0,
            freq: Smoother::new(440.0),
            res: Smoother::new(0.0),
            depth: Smoother::new(0.0),
            mix: Smoother::new(1.0),
        };
        r.prep(sr);
        r
    }

    fn prep(&mut self, sr: f32) {
        self.sr = sr;
        self.env_attack = time_coef(5.0, sr);
        self.env_release = time_coef(100.0, sr);
        for s in [&mut self.freq, &mut self.res, &mut self.depth, &mut self.mix] {
            s.set_time(20.0, sr);
        }
    }

    fn update(&mut self, v: &[f32], sr: f32) {
        if sr != self.sr {
            self.prep(sr);
        }
        self.freq.set(v[1]);
        self.res.set(v[2] / 100.0);
        self.depth.set(v[5] / 100.0);
        self.mix.set(v[6] / 100.0);
    }

    pub fn restart(&mut self, v: &[f32], c: &Ctx) {
        self.update(v, c.sr);
        self.lines.iter_mut().for_each(DelayLine::clear);
        self.lfo.reset();
        self.rng = Rng::new(RING_SEED);
        self.carrier = 0.0;
        self.env = 0.0;
        self.held = 0.0;
        self.hold_left = 0;
        self.last_effect = choice(v[0]);
        for s in [&mut self.freq, &mut self.res, &mut self.depth, &mut self.mix] {
            s.snap();
        }
    }

    #[inline]
    pub fn tick(&mut self, l: f32, r: f32, v: &[f32], c: &Ctx) -> (f32, f32) {
        self.update(v, c.sr);
        let effect = choice(v[0]);
        if effect != self.last_effect {
            self.lines.iter_mut().for_each(DelayLine::clear);
            self.last_effect = effect;
        }
        let source = choice(v[3]);
        let rate = v[4];
        let hold = ((self.sr / rate.max(0.05)) as usize).max(1);
        let nyq = self.sr * 0.45;
        let swing = ms_to_samples(RING_FM_SWING_MS, self.sr);
        let (l, r) = (fin(l), fin(r));
        let level = l.abs().max(r.abs());
        let k = if level > self.env { self.env_attack } else { self.env_release };
        self.env = flush(level + (self.env - level) * k);
        let lfo = Lfo::sin_at(self.lfo.tick(rate / self.sr));
        let m = match source {
            1 => self.env.min(1.0),
            2 => {
                if self.hold_left == 0 {
                    self.held = self.rng.bipolar();
                    self.hold_left = hold;
                }
                self.hold_left -= 1;
                self.held
            }
            _ => lfo,
        };
        let f = (self.freq.next() * 2f32.powf(RING_MOD_OCTAVES * self.depth.next() * m)).clamp(1.0, nyq);
        let fb = self.res.next();
        let mix = self.mix.next();
        self.carrier += f / self.sr;
        if self.carrier >= 1.0 {
            self.carrier -= 1.0;
        }
        let carrier = Lfo::sin_at(self.carrier);
        let mut out = [l, r];
        for (ch, x) in out.iter_mut().enumerate() {
            let dry = *x;
            let line = &mut self.lines[ch];
            let wet = match effect {
                1 => {
                    line.push(dry);
                    line.read_cubic(2.0 + swing * (1.0 + carrier))
                }
                2 | 3 => {
                    let sign = if effect == 2 { 1.0 } else { -1.0 };
                    let y = flush(dry + sign * fb * line.read_cubic(self.sr / f));
                    line.push(y);
                    y * (1.0 - fb)
                }
                _ => dry * carrier,
            };
            *x = dry * (1.0 - mix) + wet * mix;
        }
        (out[0], out[1])
    }

    pub fn tail_samples(v: &[f32], sr: f32) -> usize {
        match choice(v[0]) {
            1 => ms_to_samples(2.0 * RING_FM_SWING_MS, sr) as usize + 4,
            2 | 3 => {
                let longest = sr / (v[1] * 2f32.powf(-RING_MOD_OCTAVES * v[5] / 100.0)).max(1.0);
                let fb = (v[2] / 100.0).clamp(0.0, 0.99);
                let repeats = if fb < 1e-3 { 1.0 } else { (-60.0 / (20.0 * fb.log10())).min(500.0) + 1.0 };
                (longest * repeats) as usize
            }
            _ => 0,
        }
    }
}

#[inline]
pub fn choice(v: f32) -> usize {
    if v.is_finite() && v > 0.0 {
        v.round() as usize
    } else {
        0
    }
}

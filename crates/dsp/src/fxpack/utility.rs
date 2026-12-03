// Ported from SoundCraft (MIT OR Apache-2.0), crates/dsp/src/plugins/utility.rs, pitch.rs
use super::dsp::{db_to_gain, fin, ms_to_samples, DcBlocker, DelayLine, Osc, Smoother};
use super::modulation::choice;
use super::{P, CHO, LIN, LOG, TOG};

const OFF_DB: f32 = -96.0;

fn fader_gain(db: f32) -> f32 {
    if db <= OFF_DB {
        0.0
    } else {
        db_to_gain(db)
    }
}

const MAX_SHIFT_MS: f32 = 1000.0;
const MAX_SHIFT_SAMPLES: f32 = 10_000.0;
const XFADE: usize = 256;

/// delay ms, delay samples.
pub static SHIFT_PARAMS: [P; 2] = [P::new(0.0, MAX_SHIFT_MS, 0.0, LIN), P::new(0.0, MAX_SHIFT_SAMPLES, 0.0, LIN)];

/// Delays the signal by `delay ms + delay samples`; changes crossfade between taps.
pub struct TimeShift {
    sr: f32,
    lines: [DelayLine; 2],
    cur: usize,
    target: usize,
    fade: usize,
}

impl TimeShift {
    pub fn new(sr: f32) -> Self {
        let max = (ms_to_samples(MAX_SHIFT_MS, sr) + MAX_SHIFT_SAMPLES) as usize + 8;
        Self { sr, lines: [DelayLine::with_max(max), DelayLine::with_max(max)], cur: 0, target: 0, fade: 0 }
    }

    fn delay_samples(&self, v: &[f32]) -> usize {
        let max = (self.lines[0].max_delay() as usize).saturating_sub(2);
        ((ms_to_samples(v[0], self.sr) + v[1].max(0.0)).round() as usize).min(max)
    }

    pub fn restart(&mut self, v: &[f32], sr: f32) {
        self.sr = sr;
        self.lines.iter_mut().for_each(DelayLine::clear);
        self.target = self.delay_samples(v);
        self.cur = self.target;
        self.fade = 0;
    }

    #[inline]
    pub fn tick(&mut self, l: f32, r: f32, v: &[f32], sr: f32) -> (f32, f32) {
        self.sr = sr;
        let d = self.delay_samples(v);
        if d != self.target {
            if self.fade == 0 {
                self.fade = XFADE;
            }
            self.target = d;
        }
        let t = if self.fade > 0 { 1.0 - self.fade as f32 / XFADE as f32 } else { 1.0 };
        let mut out = [l, r];
        for (x, line) in out.iter_mut().zip(self.lines.iter_mut()) {
            line.push(fin(*x));
            let new = line.tap(self.target + 1);
            *x = if self.fade > 0 { line.tap(self.cur + 1) * (1.0 - t) + new * t } else { new };
        }
        if self.fade > 0 {
            self.fade -= 1;
            if self.fade == 0 {
                self.cur = self.target;
            }
        }
        (out[0], out[1])
    }

    pub fn tail_samples(&self) -> usize {
        self.target
    }
}

/// gain dB (-96 = off).
pub static GAIN_PARAMS: [P; 1] = [P::new(OFF_DB, 24.0, 0.0, LIN)];
/// trim dB (-96 = off), phase invert.
pub static TRIM_PARAMS: [P; 2] = [P::new(OFF_DB, 12.0, 0.0, LIN), P::new(0.0, 1.0, 0.0, TOG)];

/// Smoothed gain: Gain (20 ms) and Trim with a click-free polarity switch (10 ms).
pub struct GainFx {
    trim: bool,
    sr: f32,
    g: Smoother,
}

impl GainFx {
    pub fn new(sr: f32, trim: bool) -> Self {
        let mut g = Self { trim, sr: 0.0, g: Smoother::new(1.0) };
        g.prep(sr);
        g
    }

    fn prep(&mut self, sr: f32) {
        self.sr = sr;
        self.g.set_time(if self.trim { 10.0 } else { 20.0 }, sr);
    }

    fn update(&mut self, v: &[f32], sr: f32) {
        if sr != self.sr {
            self.prep(sr);
        }
        let sign = if self.trim && v[1] >= 0.5 { -1.0 } else { 1.0 };
        self.g.set(sign * fader_gain(v[0]));
    }

    pub fn restart(&mut self, v: &[f32], sr: f32) {
        self.update(v, sr);
        self.g.snap();
    }

    #[inline]
    pub fn tick(&mut self, l: f32, r: f32, v: &[f32], sr: f32) -> (f32, f32) {
        self.update(v, sr);
        let g = self.g.next();
        (l * g, r * g)
    }
}

/// cutoff Hz.
pub static DC_PARAMS: [P; 1] = [P::new(1.0, 40.0, 5.0, LOG)];

/// One-pole DC-blocking high-pass.
pub struct DcRemoval {
    key: (f32, f32),
    f: [DcBlocker; 2],
}

impl DcRemoval {
    pub fn new(sr: f32) -> Self {
        Self { key: (5.0, sr), f: [DcBlocker::new(5.0, sr); 2] }
    }

    fn update(&mut self, v: &[f32], sr: f32) {
        if (v[0], sr) != self.key {
            self.key = (v[0], sr);
            self.f.iter_mut().for_each(|f| f.set_cutoff(v[0], sr));
        }
    }

    pub fn restart(&mut self, v: &[f32], sr: f32) {
        self.update(v, sr);
        self.f.iter_mut().for_each(DcBlocker::reset);
    }

    #[inline]
    pub fn tick(&mut self, l: f32, r: f32, v: &[f32], sr: f32) -> (f32, f32) {
        self.update(v, sr);
        (self.f[0].process(fin(l)), self.f[1].process(fin(r)))
    }
}

/// waveform (sine, square, saw, triangle, white noise, pink noise), frequency Hz, level dB.
pub static GEN_PARAMS: [P; 3] = [P::new(0.0, 5.0, 0.0, CHO), P::new(20.0, 20000.0, 1000.0, LOG), P::new(OFF_DB, 0.0, -20.0, LIN)];

/// Test-tone and noise generator; replaces its input.
pub struct SignalGenerator {
    sr: f32,
    osc: Osc,
    level: Smoother,
    freq: Smoother,
}

impl SignalGenerator {
    pub fn new(sr: f32) -> Self {
        let mut g = Self { sr: 0.0, osc: Osc::new(0xC0FFEE), level: Smoother::new(0.1), freq: Smoother::new(1000.0) };
        g.prep(sr);
        g
    }

    fn prep(&mut self, sr: f32) {
        self.sr = sr;
        self.level.set_time(20.0, sr);
        self.freq.set_time(20.0, sr);
    }

    fn update(&mut self, v: &[f32], sr: f32) {
        if sr != self.sr {
            self.prep(sr);
        }
        self.level.set(fader_gain(v[2]));
        self.freq.set(v[1]);
    }

    pub fn restart(&mut self, v: &[f32], sr: f32) {
        self.update(v, sr);
        self.osc.reset();
        self.level.snap();
        self.freq.snap();
    }

    #[inline]
    pub fn tick(&mut self, v: &[f32], sr: f32) -> (f32, f32) {
        self.update(v, sr);
        let g = self.level.next();
        let f = self.freq.next();
        let y = self.osc.next(choice(v[0]), f / self.sr) * g;
        (y, y)
    }
}

const WINDOW_MS: f32 = 50.0;

/// semitones, fine cents, mix %.
pub static PITCH_PARAMS: [P; 3] = [P::new(-24.0, 24.0, 0.0, LIN), P::new(-100.0, 100.0, 0.0, LIN), P::new(0.0, 100.0, 100.0, LIN)];

/// Two crossfaded read taps sweeping through a short delay; latency is half the window.
pub struct PitchShifter {
    sr: f32,
    lines: [DelayLine; 2],
    window: f32,
    phase: f32,
    shift: Smoother,
    mix: Smoother,
}

impl PitchShifter {
    pub fn new(sr: f32) -> Self {
        let window = ms_to_samples(WINDOW_MS, sr).max(16.0);
        let mut p = Self {
            sr: 0.0,
            lines: [DelayLine::with_max(window as usize + 8), DelayLine::with_max(window as usize + 8)],
            window,
            phase: 0.0,
            shift: Smoother::new(0.0),
            mix: Smoother::new(1.0),
        };
        p.prep(sr);
        p
    }

    fn prep(&mut self, sr: f32) {
        self.sr = sr;
        self.window = ms_to_samples(WINDOW_MS, sr).max(16.0).min(self.lines[0].max_delay() - 4.0);
        self.shift.set_time(30.0, sr);
        self.mix.set_time(20.0, sr);
    }

    fn update(&mut self, v: &[f32], sr: f32) {
        if sr != self.sr {
            self.prep(sr);
        }
        self.shift.set(v[0] + v[1] / 100.0);
        self.mix.set(v[2] / 100.0);
    }

    pub fn restart(&mut self, v: &[f32], sr: f32) {
        self.update(v, sr);
        self.lines.iter_mut().for_each(DelayLine::clear);
        self.phase = 0.0;
        self.shift.snap();
        self.mix.snap();
    }

    pub fn latency(&self) -> usize {
        (self.window * 0.5 + 1.0).round() as usize
    }

    #[inline]
    pub fn tick(&mut self, l: f32, r: f32, v: &[f32], sr: f32) -> (f32, f32) {
        self.update(v, sr);
        let w = self.window;
        let half = w * 0.5 + 2.0;
        let ratio = 2f32.powf(self.shift.next() / 12.0);
        let m = self.mix.next();
        self.phase += (1.0 - ratio) / w;
        self.phase -= self.phase.floor();
        if !self.phase.is_finite() {
            self.phase = 0.0;
        }
        let p2 = if self.phase >= 0.5 { self.phase - 0.5 } else { self.phase + 0.5 };
        let g1 = (std::f32::consts::PI * self.phase).sin().powi(2);
        let g2 = 1.0 - g1;
        let (d1, d2) = (self.phase * w + 2.0, p2 * w + 2.0);
        let mut out = [l, r];
        for (x, line) in out.iter_mut().zip(self.lines.iter_mut()) {
            line.push(fin(*x));
            let wet = g1 * line.read(d1) + g2 * line.read(d2);
            let dry = line.read(half);
            *x = dry * (1.0 - m) + wet * m;
        }
        (out[0], out[1])
    }
}

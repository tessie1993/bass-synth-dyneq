use super::clips::AudioClip;
use super::pool::SamplePool;
use super::stretch::Stretcher;

const SMOOTH_S: f32 = 0.01;

#[derive(Clone, Copy, Debug)]
pub struct Strip {
    pub gain: f32,
    pub pan: f32,
    pub mute: bool,
    pub solo: bool,
    /// Send A / B levels (linear) and whether each taps before the fader.
    pub send: [f32; 2],
    pub send_pre: [bool; 2],
    cur: [f32; 2],
    send_cur: [f32; 2],
    on: f32,
    /// Input trim (linear) and polarity, applied before the inserts.
    pub trim: f32,
    pub invert: bool,
    /// Solo safe: never muted by another channel's solo.
    pub safe: bool,
    /// VCA group 0..MAX_VCA, or -1.
    pub vca: i8,
    /// Pan law (`console::LAW_*`).
    pub law: u8,
    /// MIDI input monitoring (`console::MON_*`) and input channel filter (0 all, 1..16).
    pub monitor: u8,
    pub midi_ch: u8,
    /// Gain of the VCA group this sample (set by the session).
    pub vca_gain: f32,
    pre_cur: f32,
}

impl Default for Strip {
    fn default() -> Self {
        Self { gain: 1.0, pan: 0.0, mute: false, solo: false, send: [0.0; 2], send_pre: [false; 2], cur: [1.0, 1.0], send_cur: [0.0; 2],
            on: 1.0,
            trim: 1.0,
            invert: false,
            safe: false,
            vca: -1,
            law: 0,
            monitor: 0,
            midi_ch: 0,
            vca_gain: 1.0,
            pre_cur: 1.0,
        }
    }
}

impl Strip {
    /// Left/right target gains: unity at centre, the far side falls linearly to zero.
    pub fn target(&self, audible: bool) -> [f32; 2] {
        if !audible {
            return [0.0, 0.0];
        }
        let (l, r) = super::console::pan_gains(self.pan, self.law);
        let g = self.gain * self.vca_gain;
        [g * l, g * r]
    }

    pub fn is_unity(&self) -> bool {
        self.cur == [1.0, 1.0] && self.target(true) == [1.0, 1.0] && !self.mute && self.pre_cur == 1.0 && self.pre_target() == 1.0
    }

    #[inline]
    pub fn pre_target(&self) -> f32 {
        if self.invert { -self.trim } else { self.trim }
    }

    /// Smoothed trim and polarity; a polarity flip glides through zero.
    #[inline]
    pub fn pre_step(&mut self, coef: f32) -> f32 {
        self.pre_cur = glide(self.pre_cur, self.pre_target(), coef);
        self.pre_cur
    }

    /// Copies the user settings of `o` (levels, pan, switches, sends, trim, groups), not the smoothing state.
    pub fn assign_params(&mut self, o: &Strip, what: u32) {
        if what & 1 != 0 {
            self.gain = o.gain;
        }
        if what & 2 != 0 {
            self.pan = o.pan;
        }
        if what & 4 != 0 {
            self.mute = o.mute;
            self.solo = o.solo;
            self.safe = o.safe;
        }
        if what & 8 != 0 {
            self.send = o.send;
            self.send_pre = o.send_pre;
        }
        if what & 16 != 0 {
            self.trim = o.trim;
            self.invert = o.invert;
        }
        if what & 32 != 0 {
            self.vca = o.vca;
        }
    }

    #[inline]
    pub fn step(&mut self, audible: bool, coef: f32) -> [f32; 2] {
        let t = self.target(audible);
        for c in 0..2 {
            let d = t[c] - self.cur[c];
            self.cur[c] = if d.abs() < 1e-6 { t[c] } else { self.cur[c] + coef * d };
        }
        let on = if audible { 1.0 } else { 0.0 };
        self.on = glide(self.on, on, coef);
        for k in 0..2 {
            self.send_cur[k] = glide(self.send_cur[k], self.send[k], coef);
        }
        self.cur
    }

    /// Smoothed send levels; a pre-fader send follows mute and solo but not gain or pan.
    #[inline]
    pub fn send_gains(&self) -> [[f32; 2]; 2] {
        let mut g = [[0.0; 2]; 2];
        for k in 0..2 {
            g[k] = if self.send_pre[k] { [self.send_cur[k] * self.on; 2] } else { [self.send_cur[k] * self.cur[0], self.send_cur[k] * self.cur[1]] };
        }
        g
    }

    pub fn sends_on(&self) -> bool {
        self.send_cur[0] != 0.0 || self.send_cur[1] != 0.0 || self.send[0] != 0.0 || self.send[1] != 0.0
    }

    pub fn snap(&mut self, audible: bool) {
        self.cur = self.target(audible);
        self.on = if audible { 1.0 } else { 0.0 };
        self.send_cur = self.send;
        self.pre_cur = self.pre_target();
    }

    pub fn current(&self) -> [f32; 2] {
        self.cur
    }
}

#[inline]
fn glide(cur: f32, t: f32, coef: f32) -> f32 {
    let d = t - cur;
    if d.abs() < 1e-6 { t } else { cur + coef * d }
}

pub fn smooth_coef(sr: f32) -> f32 {
    1.0 - (-1.0 / (SMOOTH_S * sr)).exp()
}

#[derive(Clone, Copy, Debug)]
pub struct Metronome {
    pub on: bool,
    pub gain: f32,
    pub beats_per_bar: u32,
    /// Click pitches (Hz) and levels of the bar's first beat and the other beats.
    pub accent_hz: f32,
    pub normal_hz: f32,
    pub accent_lvl: f32,
    pub normal_lvl: f32,
    /// Click only while recording (count-in always clicks).
    pub rec_only: bool,
    phase: f32,
    inc: f32,
    env: f32,
    decay: f32,
}

impl Metronome {
    pub fn new(sr: f32) -> Self {
        Self { on: false, gain: 0.5, beats_per_bar: 4,
            accent_hz: 2000.0,
            normal_hz: 1200.0,
            accent_lvl: 1.0,
            normal_lvl: 0.6,
            rec_only: false,
            phase: 0.0, inc: 0.0, env: 0.0, decay: (-1.0 / (0.012 * sr)).exp() }
    }

    pub fn trigger(&mut self, accent: bool, sr: f32) {
        self.phase = 0.0;
        self.inc = if accent { self.accent_hz } else { self.normal_hz } / sr;
        self.env = if accent { self.accent_lvl } else { self.normal_lvl };
    }

    pub fn ringing(&self) -> bool {
        self.env > 0.0
    }

    #[inline]
    pub fn tick(&mut self) -> f32 {
        if self.env <= 0.0 {
            return 0.0;
        }
        let v = self.env * self.gain * (core::f32::consts::TAU * self.phase).cos();
        self.phase += self.inc;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        self.env *= self.decay;
        if self.env < 1e-4 {
            self.env = 0.0;
        }
        v
    }
}

/// Library audition: plays a pool sample once at its own rate, or warped to the project tempo.
pub struct Preview {
    pub sample: i32,
    pub gain: f32,
    pos: f64,
    on: bool,
    /// Warp settings of the audition (on/off, mode, markers for the previewed sample).
    pub warp: AudioClip,
    pub stretch: Option<Box<Stretcher>>,
    wbeat: f64,
    key: u64,
}

impl Default for Preview {
    fn default() -> Self {
        Self::new()
    }
}

impl Preview {
    pub fn new() -> Self {
        Self { sample: -1, gain: 1.0, pos: 0.0, on: false, warp: AudioClip::new(-1), stretch: None, wbeat: 0.0, key: 0 }
    }

    pub fn start(&mut self, sample: i32, gain: f32) {
        if self.warp.sample != sample {
            let mut w = AudioClip::new(sample);
            w.copy_settings(&self.warp);
            w.warp = self.warp.warp;
            w.transpose = self.warp.transpose;
            w.detune = self.warp.detune;
            self.warp = w;
        }
        self.sample = sample;
        self.gain = gain;
        self.pos = 0.0;
        self.wbeat = 0.0;
        self.key = self.key.wrapping_add(1);
        self.on = true;
    }

    pub fn stop(&mut self) {
        self.on = false;
    }

    pub fn active(&self) -> bool {
        self.on
    }

    pub fn position(&self) -> f64 {
        self.pos
    }

    #[inline]
    pub fn tick(&mut self, pool: &SamplePool, sr: f32, bpm: f64) -> (f32, f32) {
        if !self.on {
            return (0.0, 0.0);
        }
        let Some(s) = pool.get(self.sample) else {
            self.on = false;
            return (0.0, 0.0);
        };
        let w = &self.warp;
        if w.warp && w.sample == self.sample && w.warp_valid() {
            let cb = w.beat_start + self.wbeat;
            if cb >= w.beat_end {
                self.on = false;
                return (0.0, 0.0);
            }
            let bps = bpm.max(1.0) / 60.0 / sr as f64;
            let st = self.stretch.as_deref_mut().filter(|_| super::stretch::is_stretch_mode(w.mode));
            let out = super::warp::voice_read(w, s, st, self.key, cb, bps, bpm, w.ratio(), None, false);
            self.pos = w.beat_to_src(cb);
            self.wbeat += bps;
            let (l, r) = out.unwrap_or((0.0, 0.0));
            return (l * self.gain, r * self.gain);
        }
        if self.pos >= s.frames() as f64 {
            self.on = false;
            return (0.0, 0.0);
        }
        let (l, r) = s.read2(self.pos);
        self.pos += (s.rate / sr) as f64;
        (l * self.gain, r * self.gain)
    }
}

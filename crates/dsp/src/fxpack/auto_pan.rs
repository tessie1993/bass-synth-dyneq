// Ported from SoundCraft (MIT OR Apache-2.0), crates/dsp/src/plugins/auto_pan.rs
use std::f32::consts::{FRAC_PI_4, PI, SQRT_2, TAU};

use super::dsp::{db_to_gain, fin, gain_to_db, ms_to_samples, time_coef, Smoother};
use super::modulation::choice;
use super::{Transport, P, CHO, LIN, LOG, TOG};

const SOURCE_ENVELOPE: usize = 1;
const PATH_RIGHT_TO_LEFT: usize = 1;
const TRIGGER_FREE: usize = 0;
const TRIGGER_SINGLE: usize = 1;
const TRIGGER_BEAT_CLOCK: usize = 2;
const TRIGGER_ENVELOPE: usize = 3;
const TRIGGER_MANUAL: usize = 4;

/// output dB, width %, manual %, source (LFO, envelope), path (left to right, right to left),
/// rate BPM, waveform (sine, triangle, square, saw up, saw down, half sine, 4 step triangle),
/// trigger (free, single, beat clock, envelope, manual), manual trigger, link to tempo,
/// duration (1/16, 1/8, 1 beat, 2 beats, 1 bar, 2 bars, 4 bars), threshold dB, attack ms, release ms.
pub static AUTOPAN_PARAMS: [P; 14] = [
    P::new(-24.0, 12.0, 0.0, LIN),
    P::new(0.0, 100.0, 100.0, LIN),
    P::new(-100.0, 100.0, 0.0, LIN),
    P::new(0.0, 1.0, 0.0, CHO),
    P::new(0.0, 1.0, 0.0, CHO),
    P::new(1.0, 960.0, 120.0, LOG),
    P::new(0.0, 6.0, 0.0, CHO),
    P::new(0.0, 4.0, 0.0, CHO),
    P::new(0.0, 1.0, 0.0, TOG),
    P::new(0.0, 1.0, 0.0, TOG),
    P::new(0.0, 6.0, 4.0, CHO),
    P::new(-60.0, -1.0, -30.0, LIN),
    P::new(0.1, 100.0, 5.0, LOG),
    P::new(5.0, 2000.0, 150.0, LOG),
];

fn wave_at(waveform: usize, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let tri = if t < 0.5 { 4.0 * t - 1.0 } else { 3.0 - 4.0 * t };
    match waveform {
        1 => tri,
        2 => {
            if t < 0.5 {
                -1.0
            } else {
                1.0
            }
        }
        3 => 2.0 * t - 1.0,
        4 => 1.0 - 2.0 * t,
        5 => 2.0 * (PI * t).sin() - 1.0,
        6 => {
            let step = ((tri + 1.0) * 2.0).floor().clamp(0.0, 3.0);
            step * 2.0 / 3.0 - 1.0
        }
        _ => -(TAU * t).cos(),
    }
}

fn duration_quarters(duration: usize, bar: f64) -> f64 {
    match duration {
        0 => 0.25,
        1 => 0.5,
        2 => 1.0,
        3 => 2.0,
        5 => 2.0 * bar,
        6 => 4.0 * bar,
        _ => bar,
    }
}

fn duration_bars(duration: usize) -> Option<i64> {
    match duration {
        4 => Some(1),
        5 => Some(2),
        6 => Some(4),
        _ => None,
    }
}

/// Moves the balance of the two channels with a constant-power law: the pan position is
/// `manual * (1 - width) + modulator * width`, the modulator being the LFO or the envelope
/// follower in -1..=1. At the center both gains are 1.
pub struct AutoPan {
    sr: f32,
    transport: Transport,
    since_transport: u64,
    was_playing: bool,
    phase: f64,
    holding: bool,
    env: f32,
    armed: bool,
    below: u64,
    last_retrigger: bool,
    last_trigger: usize,
    output: Smoother,
    width: Smoother,
    manual: Smoother,
    position: Smoother,
    snap_position: bool,
    co_key: [f32; 3],
    co: [f32; 3],
    rel_samples: u64,
}

impl AutoPan {
    pub fn new(sr: f32) -> Self {
        let mut a = Self {
            sr: 0.0,
            transport: Transport::default(),
            since_transport: 0,
            was_playing: false,
            phase: 0.0,
            holding: false,
            env: 0.0,
            armed: true,
            below: 0,
            last_retrigger: false,
            last_trigger: TRIGGER_FREE,
            output: Smoother::new(1.0),
            width: Smoother::new(1.0),
            manual: Smoother::new(0.0),
            position: Smoother::new(0.0),
            snap_position: true,
            co_key: [f32::NAN; 3],
            co: [0.0; 3],
            rel_samples: 0,
        };
        a.prep(sr);
        a
    }

    fn prep(&mut self, sr: f32) {
        self.sr = sr;
        for s in [&mut self.output, &mut self.width, &mut self.manual] {
            s.set_time(20.0, sr);
        }
        self.position.set_time(2.0, sr);
        self.co_key = [f32::NAN; 3];
    }

    fn update(&mut self, v: &[f32], sr: f32) {
        if sr != self.sr {
            self.prep(sr);
        }
        self.output.set(db_to_gain(v[0]));
        self.width.set(v[1] / 100.0);
        self.manual.set(v[2] / 100.0);
        let trigger = choice(v[7]);
        if trigger != self.last_trigger {
            self.last_trigger = trigger;
            self.restart_lfo(trigger);
        }
        let retrigger = v[8] >= 0.5;
        if retrigger != self.last_retrigger {
            self.last_retrigger = retrigger;
            if trigger == TRIGGER_MANUAL {
                self.phase = 0.0;
                self.holding = false;
            }
        }
        let key = [v[11], v[12], v[13]];
        if key != self.co_key {
            self.co_key = key;
            self.co = [db_to_gain(v[11]), time_coef(v[12], self.sr), time_coef(v[13], self.sr)];
            self.rel_samples = ms_to_samples(v[13], self.sr) as u64;
        }
    }

    fn restart_lfo(&mut self, trigger: usize) {
        self.phase = 0.0;
        self.holding = matches!(trigger, TRIGGER_ENVELOPE | TRIGGER_MANUAL);
        self.armed = true;
        self.below = 0;
    }

    /// Back to the start of the path with the smoothers on their targets.
    pub fn restart(&mut self, v: &[f32], sr: f32) {
        self.update(v, sr);
        self.last_retrigger = v[8] >= 0.5;
        self.restart_lfo(choice(v[7]));
        self.env = 0.0;
        for s in [&mut self.output, &mut self.width, &mut self.manual] {
            s.snap();
        }
        self.snap_position = true;
    }

    pub fn set_transport(&mut self, t: &Transport, trigger: f32) {
        self.transport = *t;
        self.since_transport = 0;
        if t.playing && !self.was_playing && choice(trigger) == TRIGGER_SINGLE {
            self.restart_lfo(TRIGGER_SINGLE);
        }
        self.was_playing = t.playing;
    }

    fn bar_quarters(&self) -> f64 {
        let (num, den) = (self.transport.numerator, self.transport.denominator);
        if num == 0 || den == 0 {
            4.0
        } else {
            (f64::from(num) * 4.0 / f64::from(den)).clamp(0.25, 64.0)
        }
    }

    fn lfo_hz(&self, v: &[f32]) -> f64 {
        let tempo = if v[9] >= 0.5 && self.transport.tempo.is_finite() && self.transport.tempo > 0.0 { self.transport.tempo } else { f64::from(v[5]) };
        tempo / 60.0 / duration_quarters(choice(v[10]), self.bar_quarters())
    }

    fn beat_clock_phase(&self, duration: usize, hz: f64) -> Option<f64> {
        let t = &self.transport;
        if !(t.playing && t.tempo.is_finite() && t.tempo > 0.0 && t.quarters.is_finite()) {
            return None;
        }
        let bar = self.bar_quarters();
        let dur = duration_quarters(duration, bar);
        let elapsed = self.since_transport as f64;
        let quarters = t.quarters + elapsed * t.tempo / 60.0 / f64::from(self.sr);
        let into = match duration_bars(duration) {
            Some(bars) => {
                let in_bar = if t.bar_start.is_finite() { quarters - t.bar_start } else { quarters };
                ((t.bar.rem_euclid(bars) as f64 + in_bar / bar) / bars as f64).rem_euclid(1.0)
            }
            None => (quarters / dur).rem_euclid(1.0),
        };
        let ratio = hz * dur * 60.0 / t.tempo;
        Some((into * ratio).rem_euclid(1.0))
    }

    fn envelope_trigger(&mut self, threshold: f32) {
        if self.armed && self.env >= threshold {
            self.armed = false;
            self.phase = 0.0;
            self.holding = false;
            self.below = 0;
        } else if !self.armed {
            if self.env < threshold {
                self.below = self.below.saturating_add(1);
                self.armed = self.below >= self.rel_samples;
            } else {
                self.below = 0;
            }
        }
    }

    fn lfo_phase(&mut self, trigger: usize, duration: usize, hz: f64, inc: f64) -> f64 {
        match (trigger == TRIGGER_BEAT_CLOCK).then(|| self.beat_clock_phase(duration, hz)).flatten() {
            Some(phase) => phase,
            None if self.holding => self.phase,
            None => {
                let current = self.phase;
                self.phase += inc;
                if self.phase >= 1.0 {
                    if matches!(trigger, TRIGGER_FREE | TRIGGER_BEAT_CLOCK) {
                        self.phase -= 1.0;
                    } else {
                        self.phase = 1.0;
                        self.holding = true;
                    }
                }
                current
            }
        }
    }

    #[inline]
    pub fn tick(&mut self, l: f32, r: f32, v: &[f32], sr: f32) -> (f32, f32) {
        self.update(v, sr);
        let hz = self.lfo_hz(v);
        let inc = if hz.is_finite() { (hz / f64::from(self.sr)).clamp(0.0, 0.5) } else { 0.0 };
        let trigger = choice(v[7]);
        let threshold_db = v[11];
        let (left, right) = (fin(l), fin(r));
        let level = left.abs().max(right.abs());
        let k = if level > self.env { self.co[1] } else { self.co[2] };
        self.env = level + (self.env - level) * k;
        if self.env < 1.0e-12 {
            self.env = 0.0;
        }
        if trigger == TRIGGER_ENVELOPE {
            self.envelope_trigger(self.co[0]);
        }
        let lfo_phase = self.lfo_phase(trigger, choice(v[10]), hz, inc);
        let modulator = if choice(v[3]) == SOURCE_ENVELOPE {
            let above = (gain_to_db(self.env) - threshold_db) / -threshold_db;
            2.0 * above.clamp(0.0, 1.0) - 1.0
        } else {
            wave_at(choice(v[6]), lfo_phase as f32)
        };
        let sign = if choice(v[4]) == PATH_RIGHT_TO_LEFT { -1.0 } else { 1.0 };
        let width = self.width.next();
        let manual = self.manual.next();
        self.position.set(manual * (1.0 - width) + sign * modulator * width);
        if self.snap_position {
            self.snap_position = false;
            self.position.snap();
        }
        let position = self.position.next();
        let out = self.output.next();
        self.since_transport = self.since_transport.saturating_add(1);
        let theta = (position.clamp(-1.0, 1.0) + 1.0) * FRAC_PI_4;
        let (gl, gr) = (theta.cos().max(0.0), theta.sin().max(0.0));
        (left * gl * SQRT_2 * out, right * gr * SQRT_2 * out)
    }
}

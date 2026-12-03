// Ported from SoundCraft (MIT OR Apache-2.0), craft-libs crates/audio-dsp/src/effects/character.rs
//! Character effects for a live voice. None of them adds latency.
//!
//! The ring modulator (`ring_mod`) has four effects:
//!
//! - Ring multiplies the input by a sine carrier at the frequency, which moves each partial of a
//!   voice to the sum and the difference of its frequency and the carrier's.
//! - Frequency Mod reads the input through a delay that the carrier swings between 2 samples and
//!   2 samples plus 2 ms.
//! - Resonator + and Resonator - feed the output back after one period of the frequency, with a
//!   positive or a negative sign, so the input rings at the frequency and its multiples (Resonator
//!   +) or at its odd half multiples (Resonator -). The output is scaled by `1 - resonance`, so the
//!   peak gain at resonance is unity.
//!
//! An LFO, an envelope follower (5 ms attack, 100 ms release) or a sample-and-hold source moves the
//! frequency by up to two octaves either way at 100 % depth. The envelope follower moves it up
//! only.
//!
//! The bitcrusher (`bitcrusher`) takes one input sample every `rate_divide` samples, holds it until
//! the next one, and rounds it to a word length of 1 to 16 bits.
//!
//! The tremolo (`tremolo`) lowers the gain of every channel by up to `depth` once per cycle of a
//! sine, triangle or square LFO at `rate`.
//!
//! The vibrato (`vibrato`) reads the input through a delay that grows from 0 and shrinks back once
//! per cycle of a sine or triangle LFO at `rate`, so the pitch swings by up to `depth` cents. While
//! no glide to new settings is in progress, the delay is 0 at the start of each cycle.

use super::util::{DelayLine, Envelope, Lfo, Prng, coef, delay_line_len, echo_tail, uni_sine, uni_tri};
use crate::craft::{AudioEffect, ParamSpec, ParamValues, Smoothed, Unit, block_len, flush32, param_plumbing};
use std::f64::consts::TAU;

fn blend(dry: f64, wet: f64, mix: f64) -> f64 {
    (1.0 - mix) * dry + mix * wet
}

/// Smoothing time of the frequency, resonance, depth and mix, in ms.
const SM: f32 = 20.0;
const RING_EFFECTS: &[&str] = &["Ring", "Frequency Mod", "Resonator +", "Resonator -"];
const RING_SOURCES: &[&str] = &["LFO", "Envelope", "Sample & Hold"];
/// Lowest frequency the control reaches.
const MIN_HZ: f32 = 20.0;
/// Octaves the frequency moves at full modulation depth.
const MOD_OCTAVES: f32 = 2.0;
/// Peak delay swing of Frequency Mod, in ms.
const FM_SWING_MS: f32 = 1.0;
/// Shortest delay of Frequency Mod, in samples (room for the interpolated read).
const FM_BASE: f32 = 2.0;
/// Sample-and-hold seed (the same sequence after every reset).
const SEED: u64 = 0x5EED_1234;
/// Highest frequency the modulation reaches, as a fraction of the sample rate.
const MAX_FRACTION: f32 = 0.45;
const TREMOLO_SHAPES: &[&str] = &["Sine", "Triangle", "Square"];
/// Length of each edge of the tremolo's square, in ms.
const EDGE_MS: f64 = 2.0;
const VIBRATO_SHAPES: &[&str] = &["Sine", "Triangle"];
/// Lowest rate of the vibrato, in Hz.
const VIBRATO_MIN_RATE: f32 = 1.0;
/// Greatest depth of the vibrato, in cents.
const VIBRATO_MAX_CENTS: f32 = 100.0;
/// Most the vibrato's glide moves the delay per sample on top of the curve.
const VIBRATO_GLIDE_SLOPE: f32 = 1.0 / 32.0;

/// Ring modulation, frequency modulation and positive or negative comb resonators, with the
/// frequency moved by an LFO, an envelope follower or a sample-and-hold source.
pub struct RingMod {
    pv: ParamValues,
    sr: f32,
    lines: Vec<DelayLine>,
    carrier: Lfo,
    lfo: Lfo,
    rng: Prng,
    env: Envelope,
    env_attack: f32,
    env_release: f32,
    held: f32,
    hold_left: usize,
    /// Effect the lines hold state for.
    effect: usize,
    freq: Smoothed,
    res: Smoothed,
    depth: Smoothed,
    mix: Smoothed,
}

impl RingMod {
    pub const PARAMS: &'static [ParamSpec] = &[
        ParamSpec::choice("effect", "Effect", RING_EFFECTS, 0),
        ParamSpec::log("frequency", "Frequency", MIN_HZ, 5000.0, 440.0, Unit::Hertz),
        ParamSpec::new("resonance", "Resonance", 0.0, 95.0, 50.0, Unit::Percent),
        ParamSpec::choice("mod_source", "Mod Source", RING_SOURCES, 0),
        ParamSpec::log("mod_rate", "Mod Rate", 0.05, 20.0, 1.0, Unit::Hertz),
        ParamSpec::new("mod_depth", "Mod Depth", 0.0, 100.0, 0.0, Unit::Percent),
        ParamSpec::new("mix", "Mix", 0.0, 100.0, 100.0, Unit::Percent),
    ];

    pub fn new(sample_rate: f32, channels: usize) -> Self {
        let sample_rate = crate::craft::sane_sample_rate(sample_rate);
        let ch = crate::craft::sane_channels(channels);
        // One period of the lowest frequency the modulation reaches, or the widest Frequency Mod
        // delay, whichever is longer.
        let longest_ms = (1000.0 / (MIN_HZ * (-MOD_OCTAVES).exp2())).max(2.0 * FM_SWING_MS) + 1.0;
        let len = delay_line_len(longest_ms, sample_rate, ch);
        let sm = |v| Smoothed::with_ms(v, sample_rate, SM);
        let mut s = RingMod {
            pv: ParamValues::new(Self::PARAMS),
            sr: sample_rate,
            lines: vec![DelayLine::new(len); ch],
            carrier: Lfo::default(),
            lfo: Lfo::default(),
            rng: Prng::new(SEED),
            env: Envelope::default(),
            env_attack: coef(5.0, sample_rate),
            env_release: coef(100.0, sample_rate),
            held: 0.0,
            hold_left: 0,
            effect: 0,
            freq: sm(440.0),
            res: sm(0.0),
            depth: sm(0.0),
            mix: sm(1.0),
        };
        s.apply_params(true);
        s.effect = s.pv.idx("effect");
        s
    }

    fn apply_params(&mut self, snap: bool) {
        self.freq.set(self.pv.v("frequency"));
        self.res.set(self.pv.v("resonance") / 100.0);
        self.depth.set(self.pv.v("mod_depth") / 100.0);
        self.mix.set(self.pv.v("mix") / 100.0);
        if snap {
            for s in [&mut self.freq, &mut self.res, &mut self.depth, &mut self.mix] {
                s.snap();
            }
        }
    }

    /// One period of the lowest frequency the modulation reaches, in ms, from the settings and from
    /// the values still ramping toward them. The envelope follower moves the frequency up only, so
    /// with it the lowest is the frequency. The frequency is held within the same range as in
    /// [`AudioEffect::process`].
    fn longest_period_ms(&self) -> f32 {
        let down = if self.pv.idx("mod_source") == 1 { 0.0 } else { self.depth.value().max(self.depth.target()) };
        let lowest = self.freq.value().min(self.freq.target()) * (-MOD_OCTAVES * down).exp2();
        1000.0 / lowest.clamp(1.0, self.sr * MAX_FRACTION)
    }
}

impl AudioEffect for RingMod {
    param_plumbing!("ring_mod");
    /// Ring has no tail. Frequency Mod holds up to its widest delay. The resonators ring until
    /// the feedback has fallen by 60 dB at the longest period the modulation reaches, at the higher
    /// of the resonance setting and the value still ramping toward it.
    fn tail_samples(&self) -> usize {
        match self.pv.idx("effect") {
            1 => (FM_BASE + 2.0 * FM_SWING_MS * 0.001 * self.sr).ceil() as usize + 1,
            2 | 3 => echo_tail(self.longest_period_ms(), self.res.value().max(self.res.target()), self.sr),
            _ => 0,
        }
    }
    fn reset(&mut self) {
        self.lines.iter_mut().for_each(DelayLine::reset);
        self.carrier.reset();
        self.lfo.reset();
        self.rng = Prng::new(SEED);
        self.env.env = 0.0;
        self.held = 0.0;
        self.hold_left = 0;
        self.effect = self.pv.idx("effect");
        for s in [&mut self.freq, &mut self.res, &mut self.depth, &mut self.mix] {
            s.snap();
        }
    }
    fn process(&mut self, channels: &mut [&mut [f32]]) {
        let n = block_len(channels);
        if n == 0 {
            return;
        }
        let nch = channels.len().min(self.lines.len());
        let effect = self.pv.idx("effect");
        if effect != self.effect {
            // The lines hold the previous effect's state.
            self.lines.iter_mut().for_each(DelayLine::reset);
            self.effect = effect;
        }
        let source = self.pv.idx("mod_source");
        let rate = self.pv.v("mod_rate");
        let hold = ((self.sr / rate.max(0.05)) as usize).max(1);
        // A faster rate cuts the value being held short, instead of holding it for the old length.
        self.hold_left = self.hold_left.min(hold);
        let highest = self.sr * MAX_FRACTION;
        let swing = FM_SWING_MS * 0.001 * self.sr;
        let sign = if effect == 3 { -1.0 } else { 1.0 };
        for i in 0..n {
            let level = channels[..nch].iter().map(|c| c[i]).filter(|x| x.is_finite()).fold(0.0f32, |m, x| m.max(x.abs()));
            let env = self.env.tick(self.env_attack, self.env_release, level);
            let m = match source {
                1 => env.min(1.0),
                2 => {
                    if self.hold_left == 0 {
                        self.held = self.rng.uniform();
                        self.hold_left = hold;
                    }
                    self.hold_left -= 1;
                    self.held
                }
                _ => (TAU * self.lfo.phase(0.0)).sin() as f32,
            };
            self.lfo.advance(rate, self.sr);
            let f = (self.freq.tick() * (MOD_OCTAVES * self.depth.tick() * m).exp2()).clamp(1.0, highest);
            let fb = self.res.tick();
            let mix = self.mix.tick();
            let carrier = (TAU * self.carrier.phase(0.0)).sin() as f32;
            self.carrier.advance(f, self.sr);
            // The read happens before this sample's push, so one period back is `period - 1`.
            let back = self.sr / f - 1.0;
            for (ch, line) in self.lines.iter_mut().enumerate() {
                // A non-finite sample is taken as silence. A channel the block leaves out is fed
                // silence, so it holds none of its earlier audio when it comes back.
                let dry = match channels.get(ch).filter(|_| ch < nch) {
                    Some(c) if c[i].is_finite() => c[i],
                    _ => 0.0,
                };
                let wet = match effect {
                    1 => {
                        line.push(dry);
                        // The read interpolates in f64, as Vibrato's does, so neighboring samples
                        // near the f32 limit with opposite signs do not overflow.
                        let d = (FM_BASE + swing * (1.0 + carrier)).clamp(0.0, line.max_delay());
                        let (di, frac) = (d.floor() as usize, f64::from(d - d.floor()));
                        let (a, b) = (f64::from(line.tap(di)), f64::from(line.tap(di + 1)));
                        (a + (b - a) * frac) as f32
                    }
                    2 | 3 => {
                        let y = flush32(dry + sign * fb * line.read(back));
                        line.push(y);
                        y * (1.0 - fb)
                    }
                    _ => dry * carrier,
                };
                if ch < nch {
                    let (dry, wet) = (dry as f64, wet as f64);
                    channels[ch][i] = blend(dry, wet, f64::from(mix)) as f32;
                }
            }
        }
    }
}

/// Bit-depth and sample-rate reduction. The input is sampled once every `rate_divide` samples and
/// held in between; a fractional value alternates between the two nearest whole hold lengths, so
/// the holds average it. Each held sample is rounded to the nearest multiple of the step
/// `2^(1 - bits)`, so silence stays silence and the range -1 ..= 1 takes `2^bits + 1` levels;
/// fractional bits give steps between the whole-bit ones. Bits and Rate Divide take effect from
/// the next sample: a new Bits rounds the sample being held again, and a shorter hold cuts the
/// one in progress short. Mix moves to a new value over 20 ms.
pub struct Bitcrusher {
    pv: ParamValues,
    /// The input sample each channel holds, before rounding.
    held: Vec<f32>,
    /// Samples since the last capture, counted so that a capture happens when it reaches the hold
    /// length. Infinite after a reset, so the next sample is captured.
    since: f64,
    mix: Smoothed,
}

impl Bitcrusher {
    pub const PARAMS: &'static [ParamSpec] = &[
        ParamSpec::new("bits", "Bits", 1.0, 16.0, 8.0, Unit::None),
        ParamSpec::new("rate_divide", "Rate Divide", 1.0, 50.0, 4.0, Unit::None),
        ParamSpec::new("mix", "Mix", 0.0, 100.0, 100.0, Unit::Percent),
    ];

    pub fn new(sample_rate: f32, channels: usize) -> Self {
        let sample_rate = crate::craft::sane_sample_rate(sample_rate);
        let ch = crate::craft::sane_channels(channels);
        let mut s = Bitcrusher {
            pv: ParamValues::new(Self::PARAMS),
            held: vec![0.0; ch],
            since: f64::INFINITY,
            mix: Smoothed::with_ms(1.0, sample_rate, SM),
        };
        s.apply_params(true);
        s
    }

    fn apply_params(&mut self, snap: bool) {
        self.mix.set(self.pv.v("mix") / 100.0);
        if snap {
            self.mix.snap();
        }
    }
}

impl AudioEffect for Bitcrusher {
    param_plumbing!("bitcrusher");
    /// A held sample lasts at most the hold length rounded up, so it sounds for up to that many
    /// samples less one after the input ends.
    fn tail_samples(&self) -> usize {
        (self.pv.v("rate_divide").ceil() as usize).saturating_sub(1)
    }
    fn reset(&mut self) {
        self.held.fill(0.0);
        self.since = f64::INFINITY;
        self.mix.snap();
    }
    fn process(&mut self, channels: &mut [&mut [f32]]) {
        let n = block_len(channels);
        let nch = channels.len().min(self.held.len());
        let hold = f64::from(self.pv.v("rate_divide"));
        // The rounding and the mix run in f64, so a finite input near the f32 limit stays finite.
        let step = (1.0 - f64::from(self.pv.v("bits"))).exp2();
        let limit = f64::from(f32::MAX);
        for i in 0..n {
            let capture = self.since >= hold;
            if capture {
                // On schedule, less than one sample is left over. More is left after a reset or
                // after the hold got shorter; the new holds then count from this capture.
                let left = self.since - hold;
                self.since = if left < 1.0 { left } else { 0.0 };
            }
            self.since += 1.0;
            let mix = f64::from(self.mix.tick());
            for (ch, held) in self.held.iter_mut().enumerate() {
                // A non-finite sample is taken as silence. A channel the block leaves out holds
                // silence from its first left-out sample on, so it holds none of its earlier audio
                // when it comes back.
                let dry = match channels.get(ch).filter(|_| ch < nch) {
                    Some(c) if c[i].is_finite() => f64::from(c[i]),
                    _ => 0.0,
                };
                if capture || ch >= nch {
                    *held = dry as f32;
                }
                if ch < nch {
                    // The held input is rounded at the current step, so a change of Bits also
                    // applies to the hold in progress.
                    let crushed = ((f64::from(*held) / step).round() * step).clamp(-limit, limit);
                    channels[ch][i] = blend(dry, crushed, mix) as f32;
                }
            }
        }
    }
}

/// Amplitude modulation. The gain is `1 - depth * m`, where the LFO value `m` runs from 0 at the
/// start of each cycle to 1 at its middle and back, as a sine, a triangle or a square. The square
/// holds 0 and 1 for half a cycle each and moves between them along a raised-cosine edge 2 ms long,
/// centered on the quarter and three-quarter points, so it does not click. Rate takes effect from
/// the next sample with the phase kept. A change of Shape, or of Rate while the shape is the
/// square, glides from the last LFO value to the new curve over 20 ms, with the value kept within
/// 0 ..= 1. Depth moves to a new value over 20 ms.
pub struct Tremolo {
    pv: ParamValues,
    sr: f32,
    channels: usize,
    lfo: Lfo,
    /// Shape the LFO value follows.
    shape: usize,
    /// Length of the square's edges, in cycles, for the rate of the last block.
    edge: f64,
    /// LFO value of the last sample.
    last: f32,
    /// Difference between the last LFO value and the new curve at a change of Shape, or of the
    /// square's edges. It fades to zero over `glide_len` samples.
    glide: f32,
    glide_left: usize,
    glide_len: usize,
    depth: Smoothed,
}

impl Tremolo {
    pub const PARAMS: &'static [ParamSpec] = &[
        ParamSpec::log("rate", "Rate", 0.1, 20.0, 5.0, Unit::Hertz),
        ParamSpec::new("depth", "Depth", 0.0, 100.0, 50.0, Unit::Percent),
        ParamSpec::choice("shape", "Shape", TREMOLO_SHAPES, 0),
    ];

    pub fn new(sample_rate: f32, channels: usize) -> Self {
        let sample_rate = crate::craft::sane_sample_rate(sample_rate);
        let mut s = Tremolo {
            pv: ParamValues::new(Self::PARAMS),
            sr: sample_rate,
            channels: crate::craft::sane_channels(channels),
            lfo: Lfo::default(),
            shape: 0,
            edge: 0.0,
            last: 0.0,
            glide: 0.0,
            glide_left: 0,
            glide_len: ((SM * 0.001 * sample_rate) as usize).max(1),
            depth: Smoothed::with_ms(0.5, sample_rate, SM),
        };
        s.apply_params(true);
        s.shape = s.pv.idx("shape");
        s.edge = s.edge_len();
        s
    }

    /// Length of the square's edges at the current rate, in cycles.
    fn edge_len(&self) -> f64 {
        (EDGE_MS * 0.001 * f64::from(self.pv.v("rate"))).clamp(1e-9, 0.25)
    }

    fn apply_params(&mut self, snap: bool) {
        self.depth.set(self.pv.v("depth") / 100.0);
        if snap {
            self.depth.snap();
        }
    }

    /// LFO value of `shape` at phase `p` (cycles), with square edges `edge` cycles long.
    fn shape_value(shape: usize, p: f64, edge: f64) -> f32 {
        match shape {
            1 => uni_tri(p),
            2 => {
                // The triangle crosses 1/2 at the edges' centers with a slope of 2 per cycle, so an
                // edge `edge` cycles long spans `2 * edge` of it.
                let tri = if p < 0.5 { 2.0 * p } else { 2.0 - 2.0 * p };
                let u = ((tri - 0.5) / (2.0 * edge) + 0.5).clamp(0.0, 1.0);
                (0.5 - 0.5 * (std::f64::consts::PI * u).cos()) as f32
            }
            _ => uni_sine(p),
        }
    }
}

impl AudioEffect for Tremolo {
    param_plumbing!("tremolo");
    fn reset(&mut self) {
        self.lfo.reset();
        self.shape = self.pv.idx("shape");
        self.edge = self.edge_len();
        self.last = 0.0;
        self.glide = 0.0;
        self.glide_left = 0;
        self.depth.snap();
    }
    fn process(&mut self, channels: &mut [&mut [f32]]) {
        let n = block_len(channels);
        if n == 0 {
            // No sample used the current settings, so a glide in progress goes on unchanged.
            return;
        }
        let nch = channels.len().min(self.channels);
        let rate = self.pv.v("rate");
        let edge = self.edge_len();
        let shape = self.pv.idx("shape");
        if shape != self.shape || (shape == 2 && edge != self.edge) {
            self.glide = self.last - Self::shape_value(shape, self.lfo.phase(0.0), edge);
            self.glide_left = self.glide_len;
            self.shape = shape;
        }
        self.edge = edge;
        for i in 0..n {
            let mut m = Self::shape_value(shape, self.lfo.phase(0.0), edge);
            if self.glide_left > 0 {
                m = (m + self.glide * self.glide_left as f32 / self.glide_len as f32).clamp(0.0, 1.0);
                self.glide_left -= 1;
            }
            self.last = m;
            self.lfo.advance(rate, self.sr);
            let gain = 1.0 - self.depth.tick() * m;
            for c in channels[..nch].iter_mut() {
                // A non-finite sample is taken as silence.
                c[i] = if c[i].is_finite() { c[i] * gain } else { 0.0 };
            }
        }
    }
}

/// Pitch modulation. The input is read through a delay of `swing * m` samples, where the LFO value
/// `m` runs from 0 at the start of each cycle to 1 at its middle and back, as a sine or a triangle.
/// The swing is set so that the pitch falls by `depth` cents while the delay grows, and rises by a
/// little less while it shrinks: the read moves at `1 -/+ d` samples per sample, with
/// `d = 1 - 2^(-depth / 1200)`. A sine reaches `d` at its steepest point, and a triangle holds it
/// for each half of the cycle. While no glide is in progress, the delay is 0 at the start of each
/// cycle. Rate takes effect from the next sample with the phase kept. A change of Rate, Depth or
/// Shape glides the delay from its last value to the new curve, moving it by at most 1/32 sample
/// per sample on top of the curve, so the output neither clicks nor jumps in pitch. A glide can run
/// past the start of a cycle, and the delay there stays above 0 until the glide ends.
pub struct Vibrato {
    pv: ParamValues,
    sr: f32,
    lines: Vec<DelayLine>,
    lfo: Lfo,
    /// Shape the delay follows.
    shape: usize,
    /// Peak delay of the curve, in samples, for the settings of the last block.
    swing: f32,
    /// Delay of the last sample, in samples.
    last: f32,
    /// Difference between the last delay and the new curve at a change of the settings. It fades
    /// to zero over `glide_len` samples.
    glide: f32,
    glide_left: usize,
    glide_len: usize,
}

impl Vibrato {
    pub const PARAMS: &'static [ParamSpec] = &[
        ParamSpec::log("rate", "Rate", VIBRATO_MIN_RATE, 14.0, 6.0, Unit::Hertz),
        ParamSpec::new("depth", "Depth (cents)", 0.0, VIBRATO_MAX_CENTS, 40.0, Unit::None),
        ParamSpec::choice("shape", "Shape", VIBRATO_SHAPES, 0),
    ];

    pub fn new(sample_rate: f32, channels: usize) -> Self {
        let sample_rate = crate::craft::sane_sample_rate(sample_rate);
        let ch = crate::craft::sane_channels(channels);
        // The widest swing is the triangle's at the lowest rate and the greatest depth. A glide
        // can add up to one more swing on top of the curve.
        let widest_ms = (1000.0 * Self::slope(VIBRATO_MAX_CENTS) / (2.0 * f64::from(VIBRATO_MIN_RATE))) as f32;
        let len = delay_line_len(2.0 * widest_ms + 1.0, sample_rate, ch);
        let mut s = Vibrato {
            pv: ParamValues::new(Self::PARAMS),
            sr: sample_rate,
            lines: vec![DelayLine::new(len); ch],
            lfo: Lfo::default(),
            shape: 0,
            swing: 0.0,
            last: 0.0,
            glide: 0.0,
            glide_left: 0,
            glide_len: 1,
        };
        s.shape = s.pv.idx("shape");
        s.swing = s.swing_len();
        s
    }

    fn apply_params(&mut self, _snap: bool) {}

    /// Samples the read moves per sample, away from 1, at a depth of `cents`.
    fn slope(cents: f32) -> f64 {
        1.0 - (-f64::from(cents) / 1200.0).exp2()
    }

    /// Peak delay of the curve for the current settings, in samples.
    fn swing_len(&self) -> f32 {
        let (d, rate, sr) = (Self::slope(self.pv.v("depth")), f64::from(self.pv.v("rate")), f64::from(self.sr));
        // The sine's delay `swing * (1 - cos(2 pi p)) / 2` moves by at most `swing * pi * rate / sr`
        // per sample, and the triangle's moves by `swing * 2 * rate / sr`.
        let swing = if self.pv.idx("shape") == 1 { d * sr / (2.0 * rate) } else { d * sr / (std::f64::consts::PI * rate) };
        (swing as f32).min(self.max_delay())
    }

    fn max_delay(&self) -> f32 {
        self.lines.first().map_or(0.0, DelayLine::max_delay)
    }

    /// LFO value of `shape` at phase `p` (cycles).
    fn shape_value(shape: usize, p: f64) -> f32 {
        if shape == 1 { uni_tri(p) } else { uni_sine(p) }
    }
}

impl AudioEffect for Vibrato {
    param_plumbing!("vibrato");
    /// The input sounds until the delay has passed it. The delay reaches at most the new curve's
    /// swing plus the last delay, so the tail covers both.
    fn tail_samples(&self) -> usize {
        (self.swing_len() + self.last).min(self.max_delay()).ceil() as usize + 1
    }
    fn reset(&mut self) {
        self.lines.iter_mut().for_each(DelayLine::reset);
        self.lfo.reset();
        self.shape = self.pv.idx("shape");
        self.swing = self.swing_len();
        self.last = 0.0;
        self.glide = 0.0;
        self.glide_left = 0;
    }
    fn process(&mut self, channels: &mut [&mut [f32]]) {
        let n = block_len(channels);
        if n == 0 {
            // No sample uses the new settings, so no glide starts.
            return;
        }
        let nch = channels.len().min(self.lines.len());
        let rate = self.pv.v("rate");
        let shape = self.pv.idx("shape");
        let swing = self.swing_len();
        if shape != self.shape || swing != self.swing {
            self.glide = self.last - swing * Self::shape_value(shape, self.lfo.phase(0.0));
            self.glide_len = ((self.glide.abs() / VIBRATO_GLIDE_SLOPE).ceil() as usize).max(1);
            self.glide_left = if self.glide == 0.0 { 0 } else { self.glide_len };
            self.shape = shape;
            self.swing = swing;
        }
        let max = self.max_delay();
        for i in 0..n {
            let mut d = swing * Self::shape_value(shape, self.lfo.phase(0.0));
            if self.glide_left > 0 {
                d = (d + self.glide * self.glide_left as f32 / self.glide_len as f32).clamp(0.0, max);
                self.glide_left -= 1;
            }
            self.last = d;
            self.lfo.advance(rate, self.sr);
            // The read interpolates in f64, so neighboring samples near the f32 limit with opposite
            // signs do not overflow.
            let d = if d.is_nan() { 0.0 } else { d.clamp(0.0, max) };
            let (di, frac) = (d.floor() as usize, f64::from(d - d.floor()));
            for (ch, line) in self.lines.iter_mut().enumerate() {
                // A non-finite sample is taken as silence. A channel the block leaves out is fed
                // silence, so it holds none of its earlier audio when it comes back.
                let dry = match channels.get(ch).filter(|_| ch < nch) {
                    Some(c) if c[i].is_finite() => c[i],
                    _ => 0.0,
                };
                line.push(dry);
                if ch < nch {
                    let (a, b) = (f64::from(line.tap(di)), f64::from(line.tap(di + 1)));
                    channels[ch][i] = (a + (b - a) * frac) as f32;
                }
            }
        }
    }
}


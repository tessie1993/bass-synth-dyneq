// Ported from SoundCraft (MIT OR Apache-2.0), craft-libs crates/audio-dsp/src/effects/generator.rs
//! Signal generator: replaces its input with a test tone or noise (line-up tones, sync checks).

use crate::craft::generator::{Oscillator, Waveform};
use crate::craft::{AudioEffect, ParamSpec, ParamValues, Smoothed, Unit, block_len, db_to_gain, param_plumbing};

/// Level at and below which the generator is silent.
const OFF_DB: f32 = -96.0;

/// Test-tone and noise generator. Every channel gets the same signal; the level and frequency
/// glide over 20 ms when changed.
pub struct SignalGenerator {
    pv: ParamValues,
    sr: f32,
    osc: Oscillator,
    wave: Waveform,
    level: Smoothed,
    freq: Smoothed,
}

impl SignalGenerator {
    pub const PARAMS: &'static [ParamSpec] = &[
        ParamSpec::choice("waveform", "Waveform", &["Sine", "Square", "Saw", "Triangle", "White Noise", "Pink Noise"], 0),
        ParamSpec::log("freq", "Frequency", 20.0, 20_000.0, 1_000.0, Unit::Hertz),
        ParamSpec::new("level", "Level", OFF_DB, 0.0, -20.0, Unit::Decibels),
    ];

    pub fn new(sample_rate: f32, _channels: usize) -> Self {
        let sample_rate = crate::craft::sane_sample_rate(sample_rate);
        let mut s = SignalGenerator {
            pv: ParamValues::new(Self::PARAMS),
            sr: sample_rate,
            osc: Oscillator::new(0x00C0_FFEE),
            wave: Waveform::Sine,
            level: Smoothed::with_ms(0.0, sample_rate, 20.0),
            freq: Smoothed::with_ms(1_000.0, sample_rate, 20.0),
        };
        s.apply_params(true);
        s
    }

    fn apply_params(&mut self, snap: bool) {
        self.wave = Waveform::from_index(self.pv.idx("waveform"));
        let db = self.pv.v("level");
        self.level.set(if db <= OFF_DB { 0.0 } else { db_to_gain(db) });
        self.freq.set(self.pv.v("freq"));
        if snap {
            self.level.snap();
            self.freq.snap();
        }
    }
}

impl AudioEffect for SignalGenerator {
    param_plumbing!("signal_generator");
    fn reset(&mut self) {
        self.osc.reset();
        self.level.snap();
        self.freq.snap();
    }
    fn process(&mut self, channels: &mut [&mut [f32]]) {
        let n = block_len(channels);
        for i in 0..n {
            let g = self.level.tick();
            let f = self.freq.tick();
            let y = self.osc.next(self.wave, f / self.sr) * g;
            for ch in channels.iter_mut() {
                ch[i] = y;
            }
        }
    }
}


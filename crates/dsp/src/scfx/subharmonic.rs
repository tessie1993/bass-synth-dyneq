// Ported from SoundCraft (MIT OR Apache-2.0), crates/dsp/src/plugins/harmonic.rs
//! Subharmonic synthesizer: two bands, each band-passed and multiplied by a divide-by-two
//! flip-flop on its rising zero crossings (an octave down at a level that follows the band), plus
//! the direct bass; summed with gains, driven into a character curve, then HP and LP shaped.

use super::{db_to_gain, fin, sane_sr, time_coef, Biquad, DcBlocker, Kind, Smoother};

pub const SUB_INPUT: usize = 0;
pub const SUB_RANGE: usize = 1;
pub const SUB_LOWER: usize = 2;
pub const SUB_UPPER: usize = 3;
pub const SUB_DIRECT: usize = 4;
pub const SUB_LOWER_SOLO: usize = 5;
pub const SUB_UPPER_SOLO: usize = 6;
pub const SUB_DIRECT_SOLO: usize = 7;
pub const SUB_DRIVE: usize = 8;
pub const SUB_CHARACTER: usize = 9;
pub const SUB_HP_HZ: usize = 10;
pub const SUB_HP_Q: usize = 11;
pub const SUB_LP_HZ: usize = 12;
pub const SUB_LP_Q: usize = 13;
pub const SUB_MIX: usize = 14;
pub const SUB_WET_SOLO: usize = 15;
pub const SUB_OUTPUT: usize = 16;
pub const SUB_PARAMS: usize = 17;

/// Band gains at or below this are off.
pub const SUB_OFF_DB: f32 = -120.0;

/// (min, max, default) per parameter. Range: 0 120-180 Hz, 1 80-120, 2 60-90, 3 40-60.
/// Character: 0 clean, 1 clean soft, 2 resonant, 3 resonant more, 4 asymmetric, 5 hard clip.
pub const SUB_TABLE: [(f32, f32, f32); SUB_PARAMS] = [
    (-18.0, 18.0, 0.0),
    (0.0, 3.0, 2.0),
    (SUB_OFF_DB, 24.0, 0.0),
    (SUB_OFF_DB, 24.0, -6.0),
    (SUB_OFF_DB, 24.0, SUB_OFF_DB),
    (0.0, 1.0, 0.0),
    (0.0, 1.0, 0.0),
    (0.0, 1.0, 0.0),
    (-18.0, 18.0, 0.0),
    (0.0, 5.0, 0.0),
    (5.0, 1000.0, 20.0),
    (0.1, 5.0, 0.707),
    (5.0, 1000.0, 200.0),
    (0.1, 5.0, 0.707),
    (0.0, 1.0, 0.5),
    (0.0, 1.0, 0.0),
    (-18.0, 18.0, 0.0),
];

pub const SUB_RANGE_HZ: [(f32, f32); 4] = [(120.0, 180.0), (80.0, 120.0), (60.0, 90.0), (40.0, 60.0)];
const SUB_BAND_Q: f32 = 2.0;
const SUB_SMOOTH: f32 = 0.75;
const SUB_HYSTERESIS: f32 = 0.1;
const SUB_ENV_RELEASE_MS: f32 = 50.0;
const SUB_ASYM: f32 = 0.25;

pub fn sub_defaults() -> [f32; SUB_PARAMS] {
    SUB_TABLE.map(|t| t.2)
}

#[derive(Debug, Clone, Copy)]
struct SubBand {
    band: Biquad,
    smooth: Biquad,
    flip: f32,
    armed: bool,
    env: f32,
}

impl SubBand {
    fn new() -> Self {
        Self { band: Biquad::default(), smooth: Biquad::default(), flip: 1.0, armed: false, env: 0.0 }
    }

    fn reset(&mut self) {
        self.band.reset();
        self.smooth.reset();
        self.flip = 1.0;
        self.armed = false;
        self.env = 0.0;
    }

    #[inline]
    fn tick(&mut self, x: f32, rel: f32) -> f32 {
        let b = self.band.tick(x);
        let a = b.abs();
        self.env = super::flush(if a > self.env { a } else { self.env * rel });
        let th = self.env * SUB_HYSTERESIS;
        if b < -th {
            self.armed = true;
        } else if self.armed && b > th {
            self.armed = false;
            self.flip = -self.flip;
        }
        self.smooth.tick(b * self.flip)
    }
}

#[derive(Debug, Clone, Copy)]
struct SubChannel {
    bands: [SubBand; 2],
    direct: Biquad,
    hp: Biquad,
    lp: Biquad,
    dc: DcBlocker,
}

impl SubChannel {
    fn new(sr: f32) -> Self {
        Self { bands: [SubBand::new(); 2], direct: Biquad::default(), hp: Biquad::default(), lp: Biquad::default(), dc: DcBlocker::new(5.0, sr) }
    }

    fn reset(&mut self) {
        self.bands.iter_mut().for_each(SubBand::reset);
        self.direct.reset();
        self.hp.reset();
        self.lp.reset();
        self.dc.reset();
    }
}

fn sub_saturate(character: usize, x: f32) -> f32 {
    match character {
        1 => x / (1.0 + x * x).sqrt(),
        4 => ((x + SUB_ASYM).tanh() - SUB_ASYM.tanh()) / (1.0 + SUB_ASYM.tanh()),
        5 => x.clamp(-1.0, 1.0),
        _ => x.tanh(),
    }
}

/// Stereo subharmonic synthesizer, one sample at a time. Below 0.5 mix the dry signal stays at
/// full level and the wet falls; above it the wet stays full and the dry falls.
pub struct SubHarmonic {
    p: [f32; SUB_PARAMS],
    sr: f32,
    ch: [SubChannel; 2],
    input: Smoother,
    bands: [Smoother; 3],
    drive: Smoother,
    dry: Smoother,
    wet: Smoother,
    out: Smoother,
    env_rel: f32,
}

impl SubHarmonic {
    pub fn new(sample_rate: f32) -> Self {
        let sr = sane_sr(sample_rate);
        let mut s = Self {
            p: sub_defaults(),
            sr,
            ch: [SubChannel::new(sr); 2],
            input: Smoother::new(1.0),
            bands: [Smoother::new(0.0); 3],
            drive: Smoother::new(1.0),
            dry: Smoother::new(1.0),
            wet: Smoother::new(1.0),
            out: Smoother::new(1.0),
            env_rel: 0.0,
        };
        for m in s.smoothers() {
            m.set_time(20.0, sr);
        }
        s.update();
        s.reset();
        s
    }

    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        let p = self.p;
        *self = Self::new(sample_rate);
        self.sync(&p);
        self.reset();
    }

    pub fn param(&self, i: usize) -> f32 {
        self.p.get(i).copied().unwrap_or(0.0)
    }

    /// Sets parameter `i` (clamped; NaN keeps the old value).
    pub fn set_param(&mut self, i: usize, v: f32) {
        let Some(&(min, max, _)) = SUB_TABLE.get(i) else { return };
        if v.is_nan() {
            return;
        }
        let v = v.clamp(min, max);
        if self.p[i] != v {
            self.p[i] = v;
            self.update();
        }
    }

    /// Takes every parameter at once, redesigning only when something changed.
    pub fn sync(&mut self, p: &[f32; SUB_PARAMS]) {
        let mut changed = false;
        for (i, (&v, &(min, max, _))) in p.iter().zip(SUB_TABLE.iter()).enumerate() {
            if v.is_nan() {
                continue;
            }
            let v = v.clamp(min, max);
            if self.p[i] != v {
                self.p[i] = v;
                changed = true;
            }
        }
        if changed {
            self.update();
        }
    }

    fn choice(&self, i: usize) -> usize {
        self.p[i].round().max(0.0) as usize
    }

    fn on(&self, i: usize) -> bool {
        self.p[i] >= 0.5
    }

    fn range_hz(&self) -> (f32, f32) {
        SUB_RANGE_HZ.get(self.choice(SUB_RANGE)).copied().unwrap_or((60.0, 90.0))
    }

    fn smooth_q(&self) -> f32 {
        match self.choice(SUB_CHARACTER) {
            2 => 2.0,
            3 => 4.0,
            _ => std::f32::consts::FRAC_1_SQRT_2,
        }
    }

    fn update(&mut self) {
        let gain = |db: f32| if db <= SUB_OFF_DB { 0.0 } else { db_to_gain(db) };
        let solo = [self.on(SUB_LOWER_SOLO), self.on(SUB_UPPER_SOLO), self.on(SUB_DIRECT_SOLO)];
        let any_solo = solo.contains(&true);
        let gains = [self.p[SUB_LOWER], self.p[SUB_UPPER], self.p[SUB_DIRECT]];
        for (k, s) in self.bands.iter_mut().enumerate() {
            s.set(if !any_solo || solo[k] { gain(gains[k]) } else { 0.0 });
        }
        self.input.set(db_to_gain(self.p[SUB_INPUT]));
        self.drive.set(db_to_gain(self.p[SUB_DRIVE]));
        self.out.set(db_to_gain(self.p[SUB_OUTPUT]));
        let m = self.p[SUB_MIX];
        self.wet.set((2.0 * m).min(1.0));
        self.dry.set(if any_solo || self.on(SUB_WET_SOLO) { 0.0 } else { (2.0 * (1.0 - m)).min(1.0) });
        self.env_rel = time_coef(SUB_ENV_RELEASE_MS, self.sr);
        let (lo, hi) = self.range_hz();
        let sq = self.smooth_q();
        let sr = self.sr;
        let (hp_f, hp_q, lp_f, lp_q) = (self.p[SUB_HP_HZ], self.p[SUB_HP_Q], self.p[SUB_LP_HZ], self.p[SUB_LP_Q]);
        for c in &mut self.ch {
            for (b, f) in c.bands.iter_mut().zip([lo, hi]) {
                b.band.set(Kind::BandPass, f, SUB_BAND_Q, 0.0, sr);
                b.smooth.set(Kind::LowPass, f * SUB_SMOOTH, sq, 0.0, sr);
            }
            c.direct.set(Kind::LowPass, hi, std::f32::consts::FRAC_1_SQRT_2, 0.0, sr);
            c.hp.set(Kind::HighPass, hp_f, hp_q, 0.0, sr);
            c.lp.set(Kind::LowPass, lp_f, lp_q, 0.0, sr);
        }
    }

    fn smoothers(&mut self) -> impl Iterator<Item = &mut Smoother> {
        [&mut self.input, &mut self.drive, &mut self.dry, &mut self.wet, &mut self.out].into_iter().chain(self.bands.iter_mut())
    }

    pub fn reset(&mut self) {
        self.ch.iter_mut().for_each(SubChannel::reset);
        for s in self.smoothers() {
            s.snap();
        }
    }

    /// Samples for the slowest, most resonant filter to ring down by 60 dB.
    pub fn tail_samples(&self) -> usize {
        let (lo, _) = self.range_hz();
        let f = self.p[SUB_HP_HZ].min(self.p[SUB_LP_HZ]).min(lo * SUB_SMOOTH).max(1.0);
        let q = self.p[SUB_HP_Q].max(self.p[SUB_LP_Q]).max(self.smooth_q()).max(SUB_BAND_Q);
        (6.9 * q / (std::f32::consts::PI * f) * self.sr) as usize
    }

    #[inline]
    pub fn tick(&mut self, l: f32, r: f32) -> (f32, f32) {
        let character = self.choice(SUB_CHARACTER);
        let rel = self.env_rel;
        let gin = self.input.next();
        let g = [self.bands[0].next(), self.bands[1].next(), self.bands[2].next()];
        let drive = self.drive.next();
        let dg = self.dry.next();
        let wg = self.wet.next();
        let o = self.out.next();
        let mut out = [0.0f32; 2];
        for (c, x) in [l, r].into_iter().enumerate() {
            let st = &mut self.ch[c];
            let dry = fin(x) * gin;
            let mut sum = st.direct.tick(dry) * g[2];
            for (band, gain) in st.bands.iter_mut().zip([g[0], g[1]]) {
                sum += band.tick(dry, rel) * gain;
            }
            let mut y = sub_saturate(character, sum * drive);
            if character == 4 {
                y = st.dc.tick(y);
            }
            let wet = st.lp.tick(st.hp.tick(y));
            out[c] = (dry * dg + wet * wg) * o;
        }
        (out[0], out[1])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    const SR: f32 = 48_000.0;

    fn tone_level(x: &[f32], f: f32) -> f32 {
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for (i, v) in x.iter().enumerate() {
            let p = (TAU * f * i as f32 / SR) as f64;
            re += *v as f64 * p.cos();
            im += *v as f64 * p.sin();
        }
        (2.0 * (re * re + im * im).sqrt() / x.len() as f64) as f32
    }

    fn run(s: &mut SubHarmonic, f: f32, secs: f32) -> Vec<f32> {
        (0..(secs * SR) as usize).map(|i| s.tick(0.5 * (TAU * f * i as f32 / SR).sin(), 0.0).0).collect()
    }

    #[test]
    fn makes_the_octave_below() {
        let mut s = SubHarmonic::new(SR);
        s.set_param(SUB_WET_SOLO, 1.0);
        s.set_param(SUB_MIX, 1.0);
        s.set_param(SUB_RANGE, 0.0);
        s.reset();
        let y = run(&mut s, 160.0, 1.0);
        let tail = &y[24_000..];
        assert!(tone_level(tail, 80.0) > 0.02, "{}", tone_level(tail, 80.0));
        assert!(tone_level(tail, 80.0) > 4.0 * tone_level(tail, 160.0));
    }

    #[test]
    fn dry_passes_at_zero_mix_and_band_gains_off_are_silent() {
        let mut s = SubHarmonic::new(SR);
        s.set_param(SUB_MIX, 0.0);
        s.reset();
        let y = run(&mut s, 160.0, 0.3);
        assert!((tone_level(&y[4800..], 160.0) - 0.5).abs() < 0.01);
        let mut s = SubHarmonic::new(SR);
        for i in [SUB_LOWER, SUB_UPPER, SUB_DIRECT] {
            s.set_param(i, SUB_OFF_DB);
        }
        s.set_param(SUB_WET_SOLO, 1.0);
        s.reset();
        let y = run(&mut s, 160.0, 0.3);
        assert!(y.iter().all(|v| v.abs() < 1e-6));
    }

    #[test]
    fn every_character_and_range_stays_finite() {
        for c in 0..6 {
            for r in 0..4 {
                let mut s = SubHarmonic::new(44_100.0);
                s.set_param(SUB_CHARACTER, c as f32);
                s.set_param(SUB_RANGE, r as f32);
                s.set_param(SUB_DRIVE, 18.0);
                let mut peak = 0.0f32;
                for i in 0..20_000 {
                    let x = if i % 3000 < 10 { 4.0 } else { (i as f32 * 0.02).sin() };
                    let (a, b) = s.tick(x, f32::NAN);
                    assert!(a.is_finite() && b.is_finite());
                    peak = peak.max(a.abs());
                }
                assert!(peak < 50.0, "{c} {r} {peak}");
            }
        }
    }

    #[test]
    fn sync_matches_set_param_and_tail_is_bounded() {
        let mut a = SubHarmonic::new(SR);
        let mut b = SubHarmonic::new(SR);
        let mut p = sub_defaults();
        p[SUB_RANGE] = 3.0;
        p[SUB_CHARACTER] = 3.0;
        a.sync(&p);
        b.set_param(SUB_RANGE, 3.0);
        b.set_param(SUB_CHARACTER, 3.0);
        for i in 0..2000 {
            let x = (i as f32 * 0.01).sin();
            assert_eq!(a.tick(x, x), b.tick(x, x));
        }
        assert!(a.tail_samples() > 0 && a.tail_samples() < 10 * 48_000);
    }
}

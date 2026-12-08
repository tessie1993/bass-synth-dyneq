//! Log-domain compressor, look-ahead limiter and a three-band dynamics stage on a crossover
//! whose bands add back up to a flat response.

use super::oversample::Oversampler4;
use crate::math::{flush_denormal, ms_to_coeff};
use std::f32::consts::{PI, SQRT_2};

/// Look-ahead of the limiter: the time its gain takes to come fully down ahead of a peak.
pub const LOOKAHEAD_S: f32 = 0.005;
/// Knee width of the downward half of a band.
pub const BAND_KNEE_DB: f32 = 6.0;
/// Most a band is ever turned up.
pub const BAND_UP_MAX_DB: f32 = 18.0;
/// The upward gain fades out between this far below the threshold and `BAND_UP_FADE_DB` above that,
/// so silence and the noise floor are left alone.
pub const BAND_UP_FLOOR_DB: f32 = 60.0;
pub const BAND_UP_FADE_DB: f32 = 20.0;

#[inline(always)]
pub fn to_db(x: f32) -> f32 {
    20.0 * x.max(1e-7).log10()
}

#[inline(always)]
pub fn from_db(db: f32) -> f32 {
    10.0_f32.powf(db / 20.0)
}

/// Gain reduction in dB (>= 0) at `over` dB above the threshold for `slope` = 1 - 1/ratio,
/// with a quadratic knee `knee` dB wide centred on the threshold.
#[inline(always)]
pub fn knee_gr_db(over: f32, knee: f32, slope: f32) -> f32 {
    if 2.0 * over <= -knee {
        0.0
    } else if knee > 0.0 && 2.0 * over < knee {
        let t = over + 0.5 * knee;
        slope * t * t / (2.0 * knee)
    } else {
        slope * over
    }
}

#[derive(Clone, Copy)]
struct TimeCo {
    ms: f32,
    c: f32,
}

impl TimeCo {
    const NEW: Self = Self { ms: f32::NAN, c: 0.0 };

    #[inline(always)]
    fn get(&mut self, ms: f32, sr: f32) -> f32 {
        if self.ms != ms {
            self.ms = ms;
            self.c = ms_to_coeff(ms, sr);
        }
        self.c
    }
}

#[derive(Clone, Copy, Debug)]
pub struct CompIn {
    pub thr: f32,
    pub ratio: f32,
    pub knee: f32,
    pub att_ms: f32,
    pub rel_ms: f32,
}

/// Gain computer in dB followed by a smooth decoupled peak detector on the gain reduction.
#[derive(Clone, Copy)]
pub struct Compressor {
    hold: f32,
    gr: f32,
    co: [TimeCo; 2],
}

impl Compressor {
    pub const NEW: Self = Self {
        hold: 0.0,
        gr: 0.0,
        co: [TimeCo::NEW; 2],
    };

    pub fn clear(&mut self) {
        self.hold = 0.0;
        self.gr = 0.0;
    }

    /// Smoothed gain reduction in dB (>= 0) for the detector peak `det` (linear).
    #[inline(always)]
    pub fn tick(&mut self, det: f32, c: &CompIn, sr: f32) -> f32 {
        let att = self.co[0].get(c.att_ms, sr);
        let rel = self.co[1].get(c.rel_ms, sr);
        let want = knee_gr_db(to_db(det) - c.thr, c.knee, 1.0 - 1.0 / c.ratio.max(1.0));
        self.hold = want.max(flush_denormal(want + rel * (self.hold - want)));
        self.gr = flush_denormal(self.hold + att * (self.gr - self.hold));
        self.gr
    }
}

/// How far the four-times detector lags its input, in samples: the delay of the up path of
/// `Oversampler4`, rounded up so the two detector steps read per sample cover the sample.
pub const TRUE_PEAK_LAG: usize = 14;

/// Look-ahead of the limiter in samples at `sr`.
pub fn lookahead_samples(sr: f32) -> usize {
    ((LOOKAHEAD_S * sr).round() as usize).max(1)
}

/// Latency of the limiter at `sr` (`Limiter::latency`).
pub fn limiter_latency(sr: f32) -> usize {
    lookahead_samples(sr) + TRUE_PEAK_LAG
}

/// Stereo-linked true-peak limiter. The detector reads the input at four times the rate, so peaks
/// between samples count; the gain a peak needs is held over the look-ahead window and averaged over
/// the same time, so the gain is already down when the delayed peak arrives.
pub struct Limiter {
    look: usize,
    dl: Vec<[f32; 2]>,
    dl_pos: usize,
    avg: Vec<f32>,
    pos: usize,
    sum: f64,
    q_n: Vec<u64>,
    q_v: Vec<f32>,
    head: usize,
    len: usize,
    n: u64,
    os: [Oversampler4; 2],
    last_peak: f32,
    env: f32,
    rel: TimeCo,
    gain: f32,
}

impl Limiter {
    pub fn new(sr: f32) -> Self {
        let look = lookahead_samples(sr);
        Self {
            look,
            dl: vec![[0.0; 2]; look + TRUE_PEAK_LAG],
            dl_pos: 0,
            avg: vec![1.0; look],
            pos: 0,
            sum: look as f64,
            q_n: vec![0; look + 1],
            q_v: vec![1.0; look + 1],
            head: 0,
            len: 0,
            n: 0,
            os: [Oversampler4::NEW; 2],
            last_peak: 0.0,
            env: 1.0,
            rel: TimeCo::NEW,
            gain: 1.0,
        }
    }

    pub fn clear(&mut self) {
        self.dl.fill([0.0; 2]);
        self.dl_pos = 0;
        self.avg.fill(1.0);
        self.pos = 0;
        self.sum = self.look as f64;
        self.head = 0;
        self.len = 0;
        self.n = 0;
        self.os = [Oversampler4::NEW; 2];
        self.last_peak = 0.0;
        self.env = 1.0;
        self.gain = 1.0;
    }

    /// Samples the output lags the input.
    pub fn latency(&self) -> usize {
        self.look + TRUE_PEAK_LAG
    }

    /// Samples the gain takes to move fully down ahead of a peak.
    pub fn lookahead(&self) -> usize {
        self.look
    }

    /// Gain applied to the last output sample.
    pub fn gain(&self) -> f32 {
        self.gain
    }

    /// (input delayed by `latency`, the same driven by `drive` and held at or below `ceil`).
    #[inline(always)]
    pub fn process(&mut self, l: f32, r: f32, drive: f32, ceil: f32, rel_ms: f32, sr: f32) -> ([f32; 2], [f32; 2]) {
        let mut tp = 0.0_f32;
        for (os, x) in self.os.iter_mut().zip([l, r]) {
            os.process(x, |u| {
                tp = tp.max(u.abs());
                0.0
            });
        }
        let peak = tp.max(self.last_peak) * drive;
        self.last_peak = tp;
        let want = if peak > ceil { ceil / peak } else { 1.0 };
        let rc = self.rel.get(rel_ms, sr);
        self.env = want.min(1.0 - rc * (1.0 - self.env));

        let cap = self.q_v.len();
        let span = cap as u64;
        if self.len > 0 && self.q_n[self.head] + span <= self.n {
            self.head = (self.head + 1) % cap;
            self.len -= 1;
        }
        while self.len > 0 && self.q_v[(self.head + self.len - 1) % cap] >= self.env {
            self.len -= 1;
        }
        let tail = (self.head + self.len) % cap;
        self.q_n[tail] = self.n;
        self.q_v[tail] = self.env;
        self.len += 1;
        self.n += 1;
        let held = self.q_v[self.head];

        self.sum += (held - self.avg[self.pos]) as f64;
        self.avg[self.pos] = held;
        self.pos = (self.pos + 1) % self.look;
        let g = ((self.sum / self.look as f64) as f32).clamp(0.0, 1.0);
        let d = self.dl[self.dl_pos];
        self.dl[self.dl_pos] = [l, r];
        self.dl_pos = (self.dl_pos + 1) % self.dl.len();
        self.gain = g;
        (
            d,
            [
                (d[0] * drive * g).clamp(-ceil, ceil),
                (d[1] * drive * g).clamp(-ceil, ceil),
            ],
        )
    }
}

#[derive(Clone, Copy)]
struct Svf {
    ic1: f32,
    ic2: f32,
}

impl Svf {
    const NEW: Self = Self { ic1: 0.0, ic2: 0.0 };

    /// (low, band, high) of a second-order Butterworth section.
    #[inline(always)]
    fn tick(&mut self, x: f32, g: f32) -> (f32, f32, f32) {
        let a1 = 1.0 / (1.0 + g * (g + SQRT_2));
        let a2 = g * a1;
        let a3 = g * a2;
        let v3 = x - self.ic2;
        let v1 = a1 * self.ic1 + a2 * v3;
        let v2 = self.ic2 + a2 * self.ic1 + a3 * v3;
        self.ic1 = flush_denormal(2.0 * v1 - self.ic1);
        self.ic2 = flush_denormal(2.0 * v2 - self.ic2);
        (v2, v1, x - SQRT_2 * v1 - v2)
    }
}

/// Stereo three-way fourth-order Linkwitz-Riley split. The low band also runs through the allpass
/// the upper split imposes on the other two, so the three bands add up to an allpassed input.
#[derive(Clone, Copy)]
pub struct Crossover3 {
    hz: [f32; 2],
    g: [f32; 2],
    s: [[Svf; 7]; 2],
}

impl Crossover3 {
    pub const NEW: Self = Self {
        hz: [f32::NAN; 2],
        g: [0.0; 2],
        s: [[Svf::NEW; 7]; 2],
    };

    pub fn clear(&mut self) {
        self.s = [[Svf::NEW; 7]; 2];
    }

    #[inline(always)]
    pub fn set(&mut self, lo_hz: f32, hi_hz: f32, sr: f32) {
        if self.hz != [lo_hz, hi_hz] {
            self.hz = [lo_hz, hi_hz];
            self.g = [lo_hz, hi_hz].map(|f| (PI * (f / sr).clamp(1e-4, 0.45)).tan());
        }
    }

    /// Low, mid and high band of `x` on channel `ch`.
    #[inline(always)]
    pub fn split(&mut self, ch: usize, x: f32) -> [f32; 3] {
        let [g0, g1] = self.g;
        let s = &mut self.s[ch];
        let (lp, _, hp) = s[0].tick(x, g0);
        let low = s[1].tick(lp, g0).0;
        let rest = s[2].tick(hp, g0).2;
        let (lp, _, hp) = s[3].tick(rest, g1);
        let mid = s[4].tick(lp, g1).0;
        let high = s[5].tick(hp, g1).2;
        let band = s[6].tick(low, g1).1;
        [low - 2.0 * SQRT_2 * band, mid, high]
    }
}

/// Threshold dB, downward and upward ratio, attack and release as one-pole coefficients.
#[derive(Clone, Copy, Debug)]
pub struct BandIn {
    pub thr: f32,
    pub down: f32,
    pub up: f32,
    pub att: f32,
    pub rel: f32,
}

/// Static gain in dB of one band at `level_db`: turned down above the threshold, up below it.
#[inline(always)]
pub fn band_gain_db(level_db: f32, c: &BandIn) -> f32 {
    let over = level_db - c.thr;
    let fade = ((over + BAND_UP_FLOOR_DB) / BAND_UP_FADE_DB).clamp(0.0, 1.0);
    let up = ((-over).max(0.0) * (1.0 - 1.0 / c.up.max(1.0))).min(BAND_UP_MAX_DB) * fade;
    up - knee_gr_db(over, BAND_KNEE_DB, 1.0 - 1.0 / c.down.max(1.0))
}

/// Peak follower of one band and its gain.
#[derive(Clone, Copy)]
pub struct BandDyn {
    hold: f32,
    env: f32,
}

impl BandDyn {
    pub const NEW: Self = Self { hold: 0.0, env: 0.0 };

    /// Gain in dB for the band peak `mag` (linear).
    #[inline(always)]
    pub fn tick(&mut self, mag: f32, c: &BandIn) -> f32 {
        self.hold = mag.max(flush_denormal(c.rel * self.hold));
        self.env = flush_denormal(self.hold + c.att * (self.env - self.hold));
        band_gain_db(to_db(self.env), c)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    const SR: f32 = 48_000.0;

    fn comp_in(knee: f32) -> CompIn {
        CompIn {
            thr: -20.0,
            ratio: 4.0,
            knee,
            att_ms: 10.0,
            rel_ms: 100.0,
        }
    }

    fn settled_gr(level_db: f32, c: &CompIn) -> f32 {
        let mut k = Compressor::NEW;
        let mut gr = 0.0;
        for _ in 0..48_000 {
            gr = k.tick(from_db(level_db), c, SR);
        }
        gr
    }

    #[test]
    fn static_curve_follows_threshold_ratio_and_knee() {
        let hard = comp_in(0.0);
        assert!(settled_gr(-40.0, &hard).abs() < 1e-3);
        assert!(settled_gr(-20.0, &hard).abs() < 1e-3);
        assert!((settled_gr(-8.0, &hard) - 9.0).abs() < 0.01);
        assert!((settled_gr(0.0, &hard) - 15.0).abs() < 0.01);

        let soft = comp_in(12.0);
        assert!(settled_gr(-26.5, &soft).abs() < 1e-3);
        assert!((settled_gr(-20.0, &soft) - 1.125).abs() < 0.01);
        assert!((settled_gr(-14.0, &soft) - 4.5).abs() < 0.01);
        assert!((settled_gr(0.0, &soft) - 15.0).abs() < 0.01);

        let mut last_out = f32::MIN;
        let mut last_gr = 0.0;
        for i in 0..=240 {
            let x = -60.0 + i as f32 * 0.25;
            let gr = knee_gr_db(x - soft.thr, soft.knee, 0.75);
            assert!(gr >= last_gr - 1e-5 && gr - last_gr < 0.25 * 0.75 + 1e-4, "{x}: {gr}");
            assert!(x - gr > last_out, "{x}: output level keeps rising");
            last_out = x - gr;
            last_gr = gr;
        }
    }

    #[test]
    fn threshold_reaches_down_to_minus_120_db() {
        let c = CompIn {
            thr: -120.0,
            ratio: 2.0,
            knee: 0.0,
            att_ms: 1.0,
            rel_ms: 20.0,
        };
        assert!((settled_gr(-100.0, &c) - 10.0).abs() < 0.01);
        assert!((settled_gr(-20.0, &c) - 50.0).abs() < 0.01);
    }

    #[test]
    fn attack_and_release_take_the_set_times() {
        let c = CompIn {
            thr: -40.0,
            ratio: 20.0,
            knee: 0.0,
            att_ms: 10.0,
            rel_ms: 100.0,
        };
        let full = 40.0 * (1.0 - 1.0 / 20.0);
        let mut k = Compressor::NEW;
        let mut rise = None;
        for i in 0..24_000 {
            let gr = k.tick(1.0, &c, SR);
            if rise.is_none() && gr >= full * 0.632 {
                rise = Some(i);
            }
        }
        let rise_ms = rise.unwrap() as f32 * 1000.0 / SR;
        assert!((rise_ms - 10.0).abs() < 1.0, "attack {rise_ms} ms");
        let mut fall = None;
        for i in 0..48_000 {
            let gr = k.tick(0.0, &c, SR);
            if fall.is_none() && gr <= full * 0.368 {
                fall = Some(i);
            }
        }
        let fall_ms = fall.unwrap() as f32 * 1000.0 / SR;
        assert!(fall_ms > 95.0 && fall_ms < 125.0, "release {fall_ms} ms");
    }

    #[test]
    fn gain_reduction_holds_between_the_peaks_of_a_low_note() {
        let c = comp_in(6.0);
        let mut k = Compressor::NEW;
        let (mut lo, mut hi) = (f32::MAX, 0.0_f32);
        for i in 0..48_000 {
            let gr = k.tick((TAU * 60.0 * i as f32 / SR).sin().abs(), &c, SR);
            if i > 24_000 {
                lo = lo.min(gr);
                hi = hi.max(gr);
            }
        }
        assert!(hi > 12.0 && hi - lo < 1.5, "{lo}..{hi}");
    }

    /// Largest magnitude of `x` read at four times the rate.
    struct TruePeak([Oversampler4; 2]);

    impl TruePeak {
        fn read(&mut self, o: [f32; 2]) -> f32 {
            let mut m = 0.0_f32;
            for (os, x) in self.0.iter_mut().zip(o) {
                os.process(x, |u| {
                    m = m.max(u.abs());
                    0.0
                });
            }
            m
        }
    }

    #[test]
    fn limiter_never_exceeds_the_ceiling() {
        for ceil in [1.0_f32, 0.5, 0.1] {
            let mut lim = Limiter::new(SR);
            let mut meter = TruePeak([Oversampler4::NEW; 2]);
            let mut seed = 12345_u32;
            let (mut peak, mut true_peak) = (0.0_f32, 0.0_f32);
            let mut step = 0.0_f32;
            let mut last = 1.0_f32;
            for i in 0..96_000 {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let noise = (seed >> 8) as f32 / 8_388_608.0 - 1.0;
                let burst = if (i / 3000) % 2 == 0 { 4.0 } else { 0.2 };
                let click = if i % 7001 == 0 { 30.0 } else { 0.0 };
                let l = noise * burst + click;
                let r = (TAU * 97.0 * i as f32 / SR).sin() * burst;
                let (_, o) = lim.process(l, r, 2.0, ceil, 50.0, SR);
                peak = peak.max(o[0].abs()).max(o[1].abs());
                true_peak = true_peak.max(meter.read(o));
                step = step.max((lim.gain() - last).abs());
                last = lim.gain();
            }
            assert!(peak <= ceil, "{peak} over {ceil}");
            assert!(true_peak <= ceil * 1.01, "true peak {true_peak} over {ceil}");
            assert!(step <= 1.0 / lim.lookahead() as f32 + 1e-6, "gain step {step}");
        }
    }

    #[test]
    fn limiter_catches_peaks_between_samples() {
        let mut lim = Limiter::new(SR);
        let x = |i: usize| 0.6 * (std::f32::consts::FRAC_PI_2 * i as f32 + std::f32::consts::FRAC_PI_4).sin();
        let (mut peak, mut gain) = (0.0_f32, 0.0_f32);
        for i in 0..24_000 {
            let (_, o) = lim.process(x(i), x(i), 1.0, 0.5, 50.0, SR);
            if i > 12_000 {
                peak = peak.max(o[0].abs());
                gain = lim.gain();
            }
        }
        assert!((x(0).abs() - 0.4243).abs() < 1e-3);
        assert!(gain > 0.8 && gain < 0.85, "gain {gain}");
        assert!(peak < 0.36, "sample peak {peak}");
    }

    #[test]
    fn limiter_delays_quiet_input_untouched_and_holds_a_loud_sine_at_the_ceiling() {
        let mut lim = Limiter::new(SR);
        let lag = lim.latency();
        assert_eq!(lim.lookahead(), 240);
        assert_eq!(lag, 240 + TRUE_PEAK_LAG);
        let x = |i: usize| (TAU * 1000.0 * i as f32 / SR).sin() * 0.3;
        for i in 0..4800 {
            let (d, o) = lim.process(x(i), -x(i), 1.0, 0.5, 50.0, SR);
            let want = if i >= lag { x(i - lag) } else { 0.0 };
            assert_eq!(d, [want, -want]);
            assert_eq!(o, [want, -want]);
        }
        let mut lim = Limiter::new(SR);
        let (mut peak, mut gmin, mut gmax) = (0.0_f32, 1.0_f32, 0.0_f32);
        for i in 0..48_000 {
            let (_, o) = lim.process(x(i) * 10.0, x(i) * 10.0, 1.0, 0.5, 50.0, SR);
            if i > 24_000 {
                peak = peak.max(o[0].abs());
                gmin = gmin.min(lim.gain());
                gmax = gmax.max(lim.gain());
            }
        }
        assert!(peak <= 0.5 && peak > 0.48, "{peak}");
        assert!(gmax - gmin < 1e-3, "gain ripples {gmin}..{gmax}");
    }

    #[test]
    fn crossover_bands_sum_flat() {
        for (lo, hi) in [(160.0, 2400.0), (40.0, 1000.0), (1000.0, 12_000.0), (300.0, 1200.0)] {
            for hz in [
                30.0, 80.0, 160.0, 300.0, 700.0, 1000.0, 1200.0, 2400.0, 5000.0, 12_000.0, 18_000.0,
            ] {
                let mut xo = Crossover3::NEW;
                xo.set(lo, hi, SR);
                let (mut ein, mut eout) = (0.0_f64, 0.0_f64);
                for i in 0..48_000 {
                    let x = (TAU * hz * i as f32 / SR).sin();
                    let b = xo.split(0, x);
                    if i >= 24_000 {
                        ein += (x * x) as f64;
                        eout += ((b[0] + b[1] + b[2]) as f64).powi(2);
                    }
                }
                let db = 10.0 * (eout / ein).log10();
                assert!(db.abs() < 0.02, "{lo}/{hi} at {hz} Hz: {db} dB");
            }
        }
    }

    #[test]
    fn crossover_slopes_are_24_db_per_octave() {
        let level = |hz: f32, band: usize| {
            let mut xo = Crossover3::NEW;
            xo.set(200.0, 3200.0, SR);
            let mut e = 0.0_f64;
            for i in 0..48_000 {
                let b = xo.split(1, (TAU * hz * i as f32 / SR).sin());
                if i >= 24_000 {
                    e += (b[band] as f64).powi(2);
                }
            }
            10.0 * (e / 12_000.0).log10()
        };
        assert!((level(200.0, 0) - -6.0).abs() < 0.3 && (level(200.0, 1) - -6.0).abs() < 0.3);
        assert!((level(3200.0, 1) - -6.0).abs() < 0.3 && (level(3200.0, 2) - -6.0).abs() < 0.3);
        assert!((level(800.0, 0) - -48.0).abs() < 1.5, "{}", level(800.0, 0));
        assert!((level(800.0, 2) - -48.0).abs() < 1.5, "{}", level(800.0, 2));
        assert!(level(800.0, 1).abs() < 0.2);
    }

    #[test]
    fn band_curve_turns_loud_down_and_quiet_up() {
        let c = BandIn {
            thr: -20.0,
            down: 4.0,
            up: 2.0,
            att: 0.0,
            rel: 0.0,
        };
        assert!((band_gain_db(0.0, &c) - -15.0).abs() < 1e-3);
        assert!((band_gain_db(-30.0, &c) - 5.0).abs() < 1e-3);
        assert!((band_gain_db(-60.0, &c) - BAND_UP_MAX_DB).abs() < 1e-3);
        assert_eq!(band_gain_db(-80.0, &c), 0.0);
        assert_eq!(band_gain_db(-140.0, &c), 0.0);
        let flat = BandIn {
            down: 1.0,
            up: 1.0,
            ..c
        };
        for db in [-100.0, -40.0, -20.0, 0.0] {
            assert_eq!(band_gain_db(db, &flat), 0.0);
        }
        let mut last = f32::MIN;
        for i in 0..=560 {
            let x = -140.0 + i as f32 * 0.25;
            let out = x + band_gain_db(x, &c);
            assert!(out > last - 1e-4, "{x}: output level falls");
            last = out;
        }
    }

    #[test]
    fn band_follower_settles_on_the_static_curve() {
        let c = BandIn {
            thr: -20.0,
            down: 4.0,
            up: 2.0,
            att: ms_to_coeff(5.0, SR),
            rel: ms_to_coeff(80.0, SR),
        };
        let mut b = BandDyn::NEW;
        assert_eq!(b.tick(0.0, &c), 0.0);
        let mut g = 0.0;
        for _ in 0..48_000 {
            g = b.tick(1.0, &c);
        }
        assert!((g - -15.0).abs() < 0.01, "{g}");
        for _ in 0..96_000 {
            g = b.tick(from_db(-30.0), &c);
        }
        assert!((g - 5.0).abs() < 0.01, "{g}");
    }
}

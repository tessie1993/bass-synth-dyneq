use crate::limiter::TruePeak;
use bass_synth_dsp::dynamic_eq::filters::{BiquadCoeffs, BiquadState};

pub const TELE_PEAK_L: usize = 0;
pub const TELE_PEAK_R: usize = 1;
pub const TELE_TRUE_PEAK_L: usize = 2;
pub const TELE_TRUE_PEAK_R: usize = 3;
pub const TELE_HOLD_L: usize = 4;
pub const TELE_HOLD_R: usize = 5;
pub const TELE_RMS_L: usize = 6;
pub const TELE_RMS_R: usize = 7;
pub const TELE_SHORT_TERM: usize = 8;
pub const TELE_COMP_GR: usize = 9;
pub const TELE_LIMITER_GR: usize = 10;
pub const TELE_LEN: usize = 11;

/// Slot order of `write_tele`. Levels are dBFS (true peaks dBTP, loudness LUFS) floored at
/// TELE_FLOOR_DB; peaks are the maxima since the previous write; gain reductions are positive dB,
/// the largest since the previous write.
pub const TELE_SLOTS: [&str; TELE_LEN] = [
    "sample peak L",
    "sample peak R",
    "true peak L",
    "true peak R",
    "true peak hold L",
    "true peak hold R",
    "RMS L (300 ms)",
    "RMS R (300 ms)",
    "short-term loudness (3 s)",
    "compressor gain reduction",
    "limiter gain reduction",
];

pub const TELE_FLOOR_DB: f32 = -120.0;
pub const HOLD_SECONDS: f64 = 2.0;
pub const RMS_SECONDS: f64 = 0.3;
/// Short-term loudness: 30 segments of 100 ms, ungated (the spec keeps no integrated loudness).
pub const ST_SEGMENTS: usize = 30;
pub const ST_SEGMENT_SECONDS: f64 = 0.1;

/// The two K-weighting stages of BS.1770 (high shelf, then the RLB high-pass), designed for `rate`.
pub fn k_weighting(rate: f32) -> (BiquadCoeffs, BiquadCoeffs) {
    let fs = rate.max(1_000.0) as f64;
    let (g, f0, q) = (3.999_843_853_973_347, 1_681.974_450_955_533, 0.707_175_236_955_419_6);
    let k = (std::f64::consts::PI * f0 / fs).tan();
    let vh = 10f64.powf(g / 20.0);
    let vb = vh.powf(0.499_666_774_154_541_6);
    let a0 = 1.0 + k / q + k * k;
    let shelf = BiquadCoeffs {
        b0: ((vh + vb * k / q + k * k) / a0) as f32,
        b1: (2.0 * (k * k - vh) / a0) as f32,
        b2: ((vh - vb * k / q + k * k) / a0) as f32,
        a1: (2.0 * (k * k - 1.0) / a0) as f32,
        a2: ((1.0 - k / q + k * k) / a0) as f32,
    };
    let (f0, q) = (38.135_470_876_024_44, 0.500_327_037_323_877_3);
    let k = (std::f64::consts::PI * f0 / fs).tan();
    let a0 = 1.0 + k / q + k * k;
    let high_pass = BiquadCoeffs {
        b0: 1.0,
        b1: -2.0,
        b2: 1.0,
        a1: (2.0 * (k * k - 1.0) / a0) as f32,
        a2: ((1.0 - k / q + k * k) / a0) as f32,
    };
    (shelf, high_pass)
}

fn to_db(v: f32) -> f32 {
    if v > 1e-6 {
        (20.0 * v.log10()).max(TELE_FLOOR_DB)
    } else {
        TELE_FLOOR_DB
    }
}

fn power_db(p: f64) -> f32 {
    if p > 1e-12 {
        ((10.0 * p.log10()) as f32).max(TELE_FLOOR_DB)
    } else {
        TELE_FLOOR_DB
    }
}

/// Output meters of the master: sample and true peak with hold, RMS and short-term loudness.
#[derive(Clone, Debug)]
pub struct Meter {
    tp: [TruePeak; 2],
    kw: (BiquadCoeffs, BiquadCoeffs),
    kst: [[BiquadState; 2]; 2],
    peak: [f32; 2],
    true_peak: [f32; 2],
    hold: [f32; 2],
    hold_left: [u32; 2],
    hold_frames: u32,
    ms: [f32; 2],
    rms_k: f32,
    seg_len: usize,
    seg_pos: usize,
    seg_energy: f64,
    ring: [f64; ST_SEGMENTS],
    ring_pos: usize,
    short_term: f32,
    comp_gr: f32,
    limiter_gr: f32,
}

impl Meter {
    pub fn new(rate: f32) -> Self {
        let fs = rate.max(1_000.0) as f64;
        Meter {
            tp: [TruePeak::new(), TruePeak::new()],
            kw: k_weighting(rate),
            kst: [[BiquadState::default(); 2]; 2],
            peak: [0.0; 2],
            true_peak: [0.0; 2],
            hold: [0.0; 2],
            hold_left: [0; 2],
            hold_frames: (HOLD_SECONDS * fs).round() as u32,
            ms: [0.0; 2],
            rms_k: (1.0 - (-1.0 / (RMS_SECONDS * fs)).exp()) as f32,
            seg_len: ((ST_SEGMENT_SECONDS * fs).round() as usize).max(1),
            seg_pos: 0,
            seg_energy: 0.0,
            ring: [0.0; ST_SEGMENTS],
            ring_pos: 0,
            short_term: TELE_FLOOR_DB,
            comp_gr: 0.0,
            limiter_gr: 0.0,
        }
    }

    pub fn reset(&mut self) {
        for t in self.tp.iter_mut() {
            t.reset();
        }
        for ch in self.kst.iter_mut() {
            for s in ch.iter_mut() {
                s.reset();
            }
        }
        self.peak = [0.0; 2];
        self.true_peak = [0.0; 2];
        self.hold = [0.0; 2];
        self.hold_left = [0; 2];
        self.ms = [0.0; 2];
        self.seg_pos = 0;
        self.seg_energy = 0.0;
        self.ring = [0.0; ST_SEGMENTS];
        self.ring_pos = 0;
        self.short_term = TELE_FLOOR_DB;
        self.comp_gr = 0.0;
        self.limiter_gr = 0.0;
    }

    pub fn tick(&mut self, l: f32, r: f32) {
        let (shelf, high_pass) = self.kw;
        for (c, x) in [l, r].into_iter().enumerate() {
            let a = x.abs();
            if a > self.peak[c] {
                self.peak[c] = a;
            }
            let t = self.tp[c].push(x);
            if t > self.true_peak[c] {
                self.true_peak[c] = t;
            }
            if t >= self.hold[c] {
                self.hold[c] = t;
                self.hold_left[c] = self.hold_frames;
            } else if self.hold_left[c] == 0 {
                self.hold[c] = t;
            } else {
                self.hold_left[c] -= 1;
            }
            let m = self.ms[c] + (x * x - self.ms[c]) * self.rms_k;
            self.ms[c] = if m.is_finite() && m > 1e-30 { m } else { 0.0 };
            let k1 = self.kst[c][0].process(x, &shelf);
            let k2 = self.kst[c][1].process(k1, &high_pass) as f64;
            self.seg_energy += k2 * k2;
        }
        self.seg_pos += 1;
        if self.seg_pos >= self.seg_len {
            self.ring[self.ring_pos] = self.seg_energy;
            self.ring_pos = (self.ring_pos + 1) % ST_SEGMENTS;
            self.seg_pos = 0;
            self.seg_energy = 0.0;
            let total: f64 = self.ring.iter().sum();
            let mean = total / (ST_SEGMENTS * self.seg_len) as f64;
            self.short_term = if mean > 1e-12 {
                ((-0.691 + 10.0 * mean.log10()) as f32).max(TELE_FLOOR_DB)
            } else {
                TELE_FLOOR_DB
            };
        }
    }

    pub fn process(&mut self, l: &[f32], r: &[f32]) {
        for (a, b) in l.iter().zip(r.iter()) {
            self.tick(*a, *b);
        }
    }

    /// LUFS over the last 3 s, updated every 100 ms. Summed over both channels with weight 1, so a
    /// sine of peak level X dBFS in both channels reads X LUFS (the BS.1770 reference).
    pub fn short_term_lufs(&self) -> f32 {
        self.short_term
    }

    /// Notes gain reductions (positive dB) to report; the largest since the last write is kept.
    pub fn set_gain_reduction(&mut self, comp_db: f32, limiter_db: f32) {
        self.comp_gr = self.comp_gr.max(comp_db);
        self.limiter_gr = self.limiter_gr.max(limiter_db);
    }

    /// Fills `out` in TELE_SLOTS order (as many slots as fit) and starts new peak intervals.
    pub fn write_tele(&mut self, out: &mut [f32]) {
        let vals: [f32; TELE_LEN] = [
            to_db(self.peak[0]),
            to_db(self.peak[1]),
            to_db(self.true_peak[0]),
            to_db(self.true_peak[1]),
            to_db(self.hold[0]),
            to_db(self.hold[1]),
            power_db(self.ms[0] as f64),
            power_db(self.ms[1] as f64),
            self.short_term,
            self.comp_gr,
            self.limiter_gr,
        ];
        for (o, v) in out.iter_mut().zip(vals.iter()) {
            *o = *v;
        }
        self.peak = [0.0; 2];
        self.true_peak = [0.0; 2];
        self.comp_gr = 0.0;
        self.limiter_gr = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(hz: f64, rate: f64, amp: f64, n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| (amp * (std::f64::consts::TAU * hz * i as f64 / rate).sin()) as f32)
            .collect()
    }

    #[test]
    fn a_997_hz_sine_at_minus_23_dbfs_reads_minus_23_lufs() {
        for rate in [48_000.0_f32, 44_100.0] {
            let s = sine(997.0, rate as f64, 10f64.powf(-23.0 / 20.0), (rate * 4.0) as usize);
            let mut m = Meter::new(rate);
            m.process(&s, &s);
            let lufs = m.short_term_lufs();
            assert!((lufs + 23.0).abs() <= 0.1, "{rate} Hz: {lufs} LUFS");
        }
    }

    #[test]
    fn loudness_follows_level_and_silence_reads_the_floor() {
        let mut m = Meter::new(48_000.0);
        assert_eq!(m.short_term_lufs(), TELE_FLOOR_DB);
        let s = sine(997.0, 48_000.0, 10f64.powf(-13.0 / 20.0), 192_000);
        m.process(&s, &s);
        assert!((m.short_term_lufs() + 13.0).abs() <= 0.1);
        let quiet = vec![0.0_f32; 48_000 * 4];
        m.process(&quiet, &quiet);
        assert_eq!(m.short_term_lufs(), TELE_FLOOR_DB);
    }

    #[test]
    fn k_weighting_matches_the_published_48_khz_coefficients() {
        let (s, h) = k_weighting(48_000.0);
        let want_s = [1.535_124_9, -2.691_696_2, 1.198_392_8, -1.690_659_3, 0.732_480_8];
        let got_s = [s.b0, s.b1, s.b2, s.a1, s.a2];
        for (g, w) in got_s.iter().zip(want_s.iter()) {
            assert!((g - w).abs() < 1e-5, "shelf {g} vs {w}");
        }
        assert!((h.a1 + 1.990_047_5).abs() < 1e-5);
        assert!((h.a2 - 0.990_072_25).abs() < 1e-5);
    }

    #[test]
    fn true_peak_sees_between_samples_and_sample_peak_does_not() {
        // Faded in: a hard start from silence really overshoots by 0.09 dB between samples.
        let s: Vec<f32> = (0..96_000_usize)
            .map(|i| {
                let fade = 0.5 - 0.5 * (std::f64::consts::PI * i.min(480) as f64 / 480.0).cos();
                (fade * (std::f64::consts::FRAC_PI_2 * i as f64 + std::f64::consts::FRAC_PI_4).sin()) as f32
            })
            .collect();
        let mut m = Meter::new(48_000.0);
        m.process(&s, &s);
        let mut t = [0.0_f32; TELE_LEN];
        m.write_tele(&mut t);
        assert!((t[TELE_PEAK_L] + 3.01).abs() < 0.01);
        assert!(t[TELE_TRUE_PEAK_L].abs() < 0.05);
        assert!(t[TELE_HOLD_R].abs() < 0.05);
        assert!((t[TELE_RMS_L] + 3.01).abs() < 0.05);
    }

    #[test]
    fn tele_starts_new_peak_intervals_and_holds_the_true_peak() {
        let mut m = Meter::new(48_000.0);
        let loud = sine(1_000.0, 48_000.0, 0.5, 4_800);
        m.process(&loud, &loud);
        m.set_gain_reduction(3.0, 1.5);
        m.set_gain_reduction(2.0, 2.5);
        let mut t = [0.0_f32; TELE_LEN + 2];
        m.write_tele(&mut t);
        assert!((t[TELE_PEAK_L] + 6.02).abs() < 0.05);
        assert_eq!(t[TELE_COMP_GR], 3.0);
        assert_eq!(t[TELE_LIMITER_GR], 2.5);
        assert_eq!(t[TELE_LEN], 0.0);
        let quiet = vec![0.0_f32; 4_800];
        m.process(&quiet, &quiet);
        m.write_tele(&mut t);
        assert_eq!(t[TELE_PEAK_L], TELE_FLOOR_DB);
        assert_eq!(t[TELE_COMP_GR], 0.0);
        m.process(&quiet, &quiet);
        m.write_tele(&mut t);
        assert_eq!(t[TELE_TRUE_PEAK_R], TELE_FLOOR_DB);
        assert!((t[TELE_HOLD_L] + 6.02).abs() < 0.05, "hold {}", t[TELE_HOLD_L]);
        let mut short = [0.0_f32; 3];
        m.write_tele(&mut short);
        assert_eq!(short[TELE_PEAK_L], TELE_FLOOR_DB);
    }
}

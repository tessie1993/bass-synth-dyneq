// Ported from SoundCraft (MIT OR Apache-2.0), craft-libs crates/audio-dsp/src/loudness.rs and src/oversample.rs
//! BS.1770-4 / EBU R128 stereo loudness meter fed one frame at a time: momentary (400 ms),
//! short-term (3 s), gated integrated loudness, loudness range (EBU Tech 3342), sample and true peak.
//! Buffers are allocated in `new`; `push` never allocates. Integrated loudness and range are
//! computed from fixed histograms when read.

use std::f64::consts::PI;

const HIST_MIN: f64 = -70.0;
const HIST_MAX: f64 = 20.0;
const HIST_STEP: f64 = 0.01;
const HIST_BINS: usize = ((HIST_MAX - HIST_MIN) / HIST_STEP) as usize;
const ST_SUBBLOCKS: usize = 30;
const M_SUBBLOCKS: usize = 4;
pub const TAPS_PER_PHASE: usize = 16;

#[inline]
pub fn energy_to_lufs(e: f64) -> f64 {
    if e <= 0.0 {
        f64::NEG_INFINITY
    } else {
        -0.691 + 10.0 * e.log10()
    }
}

fn sane_rate(sr: f64) -> f64 {
    if sr.is_finite() && sr >= 1000.0 {
        sr.min(1_536_000.0)
    } else {
        48_000.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coeffs {
    pub b0: f64,
    pub b1: f64,
    pub b2: f64,
    pub a1: f64,
    pub a2: f64,
}

impl Coeffs {
    pub fn magnitude(&self, freq: f64, sr: f64) -> f64 {
        let w = 2.0 * PI * freq / sr;
        let (c1, s1, c2, s2) = (w.cos(), -w.sin(), (2.0 * w).cos(), -(2.0 * w).sin());
        let (nr, ni) = (self.b0 + self.b1 * c1 + self.b2 * c2, self.b1 * s1 + self.b2 * s2);
        let (dr, di) = (1.0 + self.a1 * c1 + self.a2 * c2, self.a1 * s1 + self.a2 * s2);
        ((nr * nr + ni * ni) / (dr * dr + di * di)).sqrt()
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Biquad {
    s1: f64,
    s2: f64,
}

impl Biquad {
    #[inline(always)]
    fn tick(&mut self, c: &Coeffs, x: f64) -> f64 {
        let y = c.b0 * x + self.s1;
        self.s1 = flush(c.b1 * x - c.a1 * y + self.s2);
        self.s2 = flush(c.b2 * x - c.a2 * y);
        y
    }
}

#[inline(always)]
fn flush(v: f64) -> f64 {
    if v.is_finite() && v.abs() >= 1e-30 {
        v
    } else {
        0.0
    }
}

fn usable(f0: f64, sr: f64) -> (f64, f64) {
    let sr = sane_rate(sr);
    (f0.min(sr * 0.45), sr)
}

/// Stage 1 of K-weighting: the high-shelf pre-filter.
pub fn k_prefilter(sample_rate: f64) -> Coeffs {
    let (f0, sr) = usable(1_681.974_450_955_533, sample_rate);
    let gain_db = 3.999_843_853_973_347;
    let q = 0.707_175_236_955_419_6;
    let k = (PI * f0 / sr).tan();
    let vh = 10f64.powf(gain_db / 20.0);
    let vb = vh.powf(0.499_666_774_154_541_6);
    let a0 = 1.0 + k / q + k * k;
    Coeffs {
        b0: (vh + vb * k / q + k * k) / a0,
        b1: 2.0 * (k * k - vh) / a0,
        b2: (vh - vb * k / q + k * k) / a0,
        a1: 2.0 * (k * k - 1.0) / a0,
        a2: (1.0 - k / q + k * k) / a0,
    }
}

/// Stage 2 of K-weighting: the RLB high-pass.
pub fn k_rlb(sample_rate: f64) -> Coeffs {
    let (f0, sr) = usable(38.135_470_876_024_44, sample_rate);
    let q = 0.500_327_037_323_877_3;
    let k = (PI * f0 / sr).tan();
    let a0 = 1.0 + k / q + k * k;
    Coeffs { b0: 1.0, b1: -2.0, b2: 1.0, a1: 2.0 * (k * k - 1.0) / a0, a2: (1.0 - k / q + k * k) / a0 }
}

/// |H|² of K-weighting at `freq`.
pub fn k_weighting_power(freq: f64, sample_rate: f64) -> f64 {
    let a = k_prefilter(sample_rate).magnitude(freq, sample_rate);
    let b = k_rlb(sample_rate).magnitude(freq, sample_rate);
    (a * b).powi(2)
}

/// Oversampling factor reaching at least 176.4 kHz (4x at 44.1 / 48 kHz).
pub fn true_peak_factor(sample_rate: f64) -> usize {
    ((176_400.0 / sane_rate(sample_rate)).ceil() as usize).clamp(1, 177)
}

fn bessel_i0(x: f64) -> f64 {
    let mut sum = 1.0;
    let mut term = 1.0;
    let q = x * x / 4.0;
    for k in 1..50 {
        term *= q / (k * k) as f64;
        sum += term;
        if term < sum * 1e-17 {
            break;
        }
    }
    sum
}

/// Kaiser-windowed sinc split into `factor` phases of `TAPS_PER_PHASE` taps, each with unity DC gain.
fn polyphase(factor: usize) -> Vec<f32> {
    let factor = factor.max(1);
    let len = factor * TAPS_PER_PHASE;
    let center = (len - 1) as f64 / 2.0;
    let beta = 8.0;
    let i0b = bessel_i0(beta);
    let proto: Vec<f64> = (0..len)
        .map(|m| {
            let t = (m as f64 - center) / factor as f64;
            let sinc = if t.abs() < 1e-12 { 1.0 } else { (PI * t).sin() / (PI * t) };
            let r = (m as f64 - center) / (center + 1.0);
            sinc * bessel_i0(beta * (1.0 - r * r).max(0.0).sqrt()) / i0b
        })
        .collect();
    let mut coeffs = vec![0.0f32; len];
    for p in 0..factor {
        let sum: f64 = (0..TAPS_PER_PHASE).map(|j| proto[p + factor * j]).sum();
        for j in 0..TAPS_PER_PHASE {
            coeffs[p * TAPS_PER_PHASE + j] = (proto[p + factor * j] / sum) as f32;
        }
    }
    coeffs
}

#[derive(Clone, Copy, Debug)]
struct Interp {
    hist: [f32; 2 * TAPS_PER_PHASE],
    pos: usize,
}

impl Default for Interp {
    fn default() -> Self {
        Self { hist: [0.0; 2 * TAPS_PER_PHASE], pos: 0 }
    }
}

impl Interp {
    #[inline]
    fn push_peak(&mut self, bank: &[f32], x: f32) -> f32 {
        if bank.len() <= TAPS_PER_PHASE {
            return x.abs();
        }
        self.pos = if self.pos == 0 { TAPS_PER_PHASE - 1 } else { self.pos - 1 };
        self.hist[self.pos] = x;
        self.hist[self.pos + TAPS_PER_PHASE] = x;
        let win = &self.hist[self.pos..self.pos + TAPS_PER_PHASE];
        let mut peak = 0.0f32;
        for c in bank.chunks_exact(TAPS_PER_PHASE) {
            let mut acc = [0.0f32; 8];
            for j in 0..8 {
                acc[j] = c[j] * win[j] + c[j + 8] * win[j + 8];
            }
            let y = (acc[0] + acc[4]) + (acc[1] + acc[5]) + (acc[2] + acc[6]) + (acc[3] + acc[7]);
            peak = peak.max(y.abs());
        }
        peak
    }
}

#[derive(Clone, Debug)]
struct Histogram {
    count: Vec<u32>,
    energy: Vec<f64>,
}

impl Histogram {
    fn new() -> Self {
        Self { count: vec![0; HIST_BINS], energy: vec![0.0; HIST_BINS] }
    }
    fn clear(&mut self) {
        self.count.fill(0);
        self.energy.fill(0.0);
    }
    fn bin_of(l: f64) -> usize {
        (((l - HIST_MIN) / HIST_STEP).floor().max(0.0) as usize).min(HIST_BINS - 1)
    }
    fn bin_center(i: usize) -> f64 {
        HIST_MIN + (i as f64 + 0.5) * HIST_STEP
    }
    fn add(&mut self, energy: f64) {
        let l = energy_to_lufs(energy);
        if l >= HIST_MIN {
            let b = Self::bin_of(l);
            self.count[b] = self.count[b].saturating_add(1);
            self.energy[b] += energy;
        }
    }
    fn mean_energy_from(&self, from: usize) -> Option<f64> {
        let (mut e, mut n) = (0.0, 0u64);
        for i in from..HIST_BINS {
            e += self.energy[i];
            n += self.count[i] as u64;
        }
        (n > 0).then(|| e / n as f64)
    }
    fn relative_gate_bin(&self, rel: f64) -> Option<usize> {
        let e = self.mean_energy_from(0)?;
        let thr = energy_to_lufs(e) + rel;
        Some(if thr < HIST_MIN { 0 } else { Self::bin_of(thr) })
    }
}

/// Stereo loudness meter.
#[derive(Clone, Debug)]
pub struct LoudMeter {
    sample_rate: f64,
    pre: Coeffs,
    rlb: Coeffs,
    filt: [(Biquad, Biquad); 2],
    acc: f64,
    sub_len: usize,
    sub_pos: usize,
    ring: [f64; ST_SUBBLOCKS],
    ring_pos: usize,
    subblocks_seen: u64,
    momentary: f64,
    short_term: f64,
    max_momentary: f64,
    max_short_term: f64,
    integrated_hist: Histogram,
    lra_hist: Histogram,
    sample_peak: f32,
    true_peak: f32,
    bank: Vec<f32>,
    interp: [Interp; 2],
}

impl LoudMeter {
    pub fn new(sample_rate: f64) -> Self {
        let sample_rate = sane_rate(sample_rate);
        Self {
            sample_rate,
            pre: k_prefilter(sample_rate),
            rlb: k_rlb(sample_rate),
            filt: [(Biquad::default(), Biquad::default()); 2],
            acc: 0.0,
            sub_len: ((sample_rate * 0.1).round() as usize).max(1),
            sub_pos: 0,
            ring: [0.0; ST_SUBBLOCKS],
            ring_pos: 0,
            subblocks_seen: 0,
            momentary: f64::NEG_INFINITY,
            short_term: f64::NEG_INFINITY,
            max_momentary: f64::NEG_INFINITY,
            max_short_term: f64::NEG_INFINITY,
            integrated_hist: Histogram::new(),
            lra_hist: Histogram::new(),
            sample_peak: 0.0,
            true_peak: 0.0,
            bank: polyphase(true_peak_factor(sample_rate)),
            interp: [Interp::default(); 2],
        }
    }

    pub fn sample_rate(&self) -> f64 {
        self.sample_rate
    }

    /// Clears every reading and the filters.
    pub fn reset(&mut self) {
        self.filt = [(Biquad::default(), Biquad::default()); 2];
        self.reset_program();
    }

    /// Clears every reading (integrated, range, maxima, peaks) but keeps the K-weighting state.
    pub fn reset_program(&mut self) {
        self.interp = [Interp::default(); 2];
        self.integrated_hist.clear();
        self.lra_hist.clear();
        self.acc = 0.0;
        self.sample_peak = 0.0;
        self.true_peak = 0.0;
        self.sub_pos = 0;
        self.ring = [0.0; ST_SUBBLOCKS];
        self.ring_pos = 0;
        self.subblocks_seen = 0;
        self.momentary = f64::NEG_INFINITY;
        self.short_term = f64::NEG_INFINITY;
        self.max_momentary = f64::NEG_INFINITY;
        self.max_short_term = f64::NEG_INFINITY;
    }

    #[inline(always)]
    fn feed(&mut self, ch: usize, x: f32) {
        let x = if x.is_finite() { x } else { 0.0 };
        let (pre, rlb) = &mut self.filt[ch];
        let y = rlb.tick(&self.rlb, pre.tick(&self.pre, x as f64));
        self.acc += y * y;
        let a = x.abs();
        if a > self.sample_peak {
            self.sample_peak = a;
        }
        let tp = self.interp[ch].push_peak(&self.bank, x).max(a);
        if tp > self.true_peak {
            self.true_peak = tp;
        }
    }

    /// One stereo frame.
    #[inline]
    pub fn push(&mut self, l: f32, r: f32) {
        self.feed(0, l);
        self.feed(1, r);
        self.sub_pos += 1;
        if self.sub_pos >= self.sub_len {
            self.finish_subblock();
        }
    }

    /// One mono frame (BS.1770 sums mono without the dual-mono +3 dB).
    #[inline]
    pub fn push_mono(&mut self, x: f32) {
        self.feed(0, x);
        self.sub_pos += 1;
        if self.sub_pos >= self.sub_len {
            self.finish_subblock();
        }
    }

    fn window(&self, k: usize) -> f64 {
        let mut s = 0.0;
        for i in 0..k {
            s += self.ring[(self.ring_pos + ST_SUBBLOCKS - 1 - i) % ST_SUBBLOCKS];
        }
        s / (k * self.sub_len) as f64
    }

    fn finish_subblock(&mut self) {
        self.ring[self.ring_pos] = self.acc;
        self.acc = 0.0;
        self.ring_pos = (self.ring_pos + 1) % ST_SUBBLOCKS;
        self.sub_pos = 0;
        self.subblocks_seen += 1;
        if self.subblocks_seen >= M_SUBBLOCKS as u64 {
            let em = self.window(M_SUBBLOCKS);
            self.momentary = energy_to_lufs(em);
            self.integrated_hist.add(em);
            self.max_momentary = self.max_momentary.max(self.momentary);
        }
        if self.subblocks_seen >= ST_SUBBLOCKS as u64 {
            let es = self.window(ST_SUBBLOCKS);
            self.short_term = energy_to_lufs(es);
            self.lra_hist.add(es);
            self.max_short_term = self.max_short_term.max(self.short_term);
        }
    }

    /// Last 400 ms, LUFS; -inf until 400 ms have been measured.
    pub fn momentary(&self) -> f64 {
        self.momentary
    }
    /// Last 3 s, LUFS; -inf until 3 s have been measured.
    pub fn short_term(&self) -> f64 {
        self.short_term
    }
    pub fn max_momentary(&self) -> f64 {
        self.max_momentary
    }
    pub fn max_short_term(&self) -> f64 {
        self.max_short_term
    }

    /// Gated integrated loudness (-70 LUFS absolute, -10 LU relative), LUFS.
    pub fn integrated(&self) -> f64 {
        let h = &self.integrated_hist;
        match h.relative_gate_bin(-10.0).and_then(|b| h.mean_energy_from(b)) {
            Some(e) => energy_to_lufs(e),
            None => f64::NEG_INFINITY,
        }
    }

    /// Loudness range (EBU Tech 3342), LU.
    pub fn loudness_range(&self) -> f64 {
        let h = &self.lra_hist;
        let Some(start) = h.relative_gate_bin(-20.0) else { return 0.0 };
        let n: u64 = h.count[start..].iter().map(|&c| c as u64).sum();
        if n == 0 {
            return 0.0;
        }
        let percentile = |p: f64| {
            let rank = ((p * (n - 1) as f64).round() as u64).min(n - 1);
            let mut c = 0u64;
            for i in start..HIST_BINS {
                c += h.count[i] as u64;
                if c > rank {
                    return Histogram::bin_center(i);
                }
            }
            Histogram::bin_center(HIST_BINS - 1)
        };
        (percentile(0.95) - percentile(0.10)).max(0.0)
    }

    pub fn sample_peak(&self) -> f32 {
        self.sample_peak
    }
    pub fn true_peak(&self) -> f32 {
        self.true_peak
    }
    pub fn true_peak_dbtp(&self) -> f64 {
        20.0 * (self.true_peak as f64).log10()
    }

    /// Reading `what`: 0 momentary, 1 short-term, 2 integrated (LUFS), 3 range (LU), 4 true peak
    /// (dBTP), 5 sample peak (dBFS), 6 max momentary, 7 max short-term. -inf reads as -200.
    pub fn read(&self, what: u32) -> f32 {
        let v = match what {
            0 => self.momentary,
            1 => self.short_term,
            2 => self.integrated(),
            3 => self.loudness_range(),
            4 => self.true_peak_dbtp(),
            5 => 20.0 * (self.sample_peak as f64).log10(),
            6 => self.max_momentary,
            7 => self.max_short_term,
            _ => 0.0,
        };
        if v.is_finite() {
            v as f32
        } else {
            -200.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dbfs(db: f64) -> f64 {
        10f64.powf(db / 20.0)
    }

    fn segments(freq: f64, sr: f64, segs: &[(f64, f64)]) -> Vec<f32> {
        let mut out = Vec::new();
        let mut i = 0usize;
        for &(secs, level) in segs {
            let n = (secs * sr).round() as usize;
            let a = dbfs(level);
            for _ in 0..n {
                out.push((a * (2.0 * PI * freq * i as f64 / sr).sin()) as f32);
                i += 1;
            }
        }
        out
    }

    fn stereo(x: &[f32], sr: f64) -> LoudMeter {
        let mut m = LoudMeter::new(sr);
        for &v in x {
            m.push(v, v);
        }
        m
    }

    #[test]
    fn k_weighting_matches_bs1770_table_at_48k() {
        let p = k_prefilter(48000.0);
        assert!((p.b0 - 1.535_124_859_586_97).abs() < 1e-8);
        assert!((p.b1 + 2.691_696_189_406_38).abs() < 1e-8);
        assert!((p.b2 - 1.198_392_810_852_85).abs() < 1e-8);
        assert!((p.a1 + 1.690_659_293_182_41).abs() < 1e-8);
        assert!((p.a2 - 0.732_480_774_215_85).abs() < 1e-8);
        let r = k_rlb(48000.0);
        assert!((r.a1 + 1.990_047_454_833_98).abs() < 1e-8);
        assert!((r.a2 - 0.990_072_250_366_21).abs() < 1e-8);
    }

    #[test]
    fn k_weighting_shape_is_sample_rate_independent() {
        for sr in [32000.0, 44100.0, 48000.0, 96000.0] {
            let db = |f| 10.0 * k_weighting_power(f, sr).log10();
            assert!((db(1000.0) - 0.691).abs() < 0.03, "sr {sr}: {}", db(1000.0));
            assert!((db(10000.0) - 4.0).abs() < 0.3, "sr {sr}");
            assert!(db(20.0) < -10.0, "sr {sr}");
        }
    }

    #[test]
    fn stereo_sine_reads_its_level() {
        for (sr, freq) in [(48000.0, 1000.0), (44100.0, 997.0)] {
            for level in [-20.0, -23.0, -33.0] {
                let m = stereo(&segments(freq, sr, &[(4.0, level)]), sr);
                assert!((m.integrated() - level).abs() < 0.1, "sr {sr} I {}", m.integrated());
                assert!((m.momentary() - level).abs() < 0.1, "M {}", m.momentary());
                assert!((m.short_term() - level).abs() < 0.1, "S {}", m.short_term());
                assert!(m.loudness_range() < 0.1);
            }
        }
    }

    #[test]
    fn gating_tech3341_cases_3_to_5() {
        let sr = 48000.0;
        let m = stereo(&segments(1000.0, sr, &[(3.0, -36.0), (18.0, -23.0), (3.0, -36.0)]), sr);
        assert!((m.integrated() + 23.0).abs() < 0.1, "{}", m.integrated());
        let m = stereo(&segments(1000.0, sr, &[(3.0, -72.0), (3.0, -36.0), (18.0, -23.0), (3.0, -36.0), (3.0, -72.0)]), sr);
        assert!((m.integrated() + 23.0).abs() < 0.1, "{}", m.integrated());
        let m = stereo(&segments(1000.0, sr, &[(5.0, -26.0), (5.025, -20.0), (5.0, -26.0)]), sr);
        assert!((m.integrated() + 23.0).abs() < 0.1, "{}", m.integrated());
    }

    #[test]
    fn silence_and_below_gate() {
        let sr = 48000.0;
        let mut m = LoudMeter::new(sr);
        for _ in 0..96_000 {
            m.push(0.0, 0.0);
        }
        assert_eq!(m.integrated(), f64::NEG_INFINITY);
        assert_eq!(m.loudness_range(), 0.0);
        assert_eq!(m.read(2), -200.0);
        let m = stereo(&segments(1000.0, sr, &[(3.0, -80.0)]), sr);
        assert_eq!(m.integrated(), f64::NEG_INFINITY);
    }

    #[test]
    fn loudness_range_tech3342() {
        let sr = 16000.0;
        let cases: [(&[(f64, f64)], f64); 3] = [
            (&[(20.0, -20.0), (20.0, -30.0)], 10.0),
            (&[(20.0, -20.0), (20.0, -15.0)], 5.0),
            (&[(20.0, -40.0), (20.0, -20.0)], 20.0),
        ];
        for (segs, expect) in cases {
            let m = stereo(&segments(1000.0, sr, segs), sr);
            assert!((m.loudness_range() - expect).abs() < 1.0, "LRA {} expected {expect}", m.loudness_range());
        }
    }

    #[test]
    fn true_peak_of_intersample_peaks() {
        for sr in [48000.0, 44100.0] {
            let x: Vec<f32> = (0..sr as usize).map(|i| (PI / 2.0 * i as f64 + PI / 4.0).sin() as f32).collect();
            let m = stereo(&x, sr);
            assert!((20.0 * (m.sample_peak() as f64).log10() + 3.01).abs() < 0.01);
            let tp = m.true_peak_dbtp();
            assert!((-0.4..=0.2).contains(&tp), "sr {sr} TP {tp}");
        }
        let x = segments(997.0, 48000.0, &[(1.0, -6.0)]);
        let m = stereo(&x, 48000.0);
        assert!((m.true_peak_dbtp() + 6.0).abs() < 0.2);
    }

    #[test]
    fn nan_samples_count_as_silence() {
        let sr = 48_000.0;
        let mut x = segments(1000.0, sr, &[(2.0, -23.0)]);
        x[1000] = f32::NAN;
        x[2000] = f32::INFINITY;
        let m = stereo(&x, sr);
        assert!((m.integrated() + 23.0).abs() < 0.1, "I {}", m.integrated());
        assert!(m.true_peak().is_finite() && m.momentary().is_finite());
    }

    #[test]
    fn program_reset_clears_readings_and_true_peak() {
        let sr = 48_000.0;
        let mut m = stereo(&segments(997.0, sr, &[(1.0, 0.0)]), sr);
        assert!(m.true_peak() > 0.9);
        m.reset_program();
        for _ in 0..4800 {
            m.push(0.0, 0.0);
        }
        assert_eq!(m.true_peak(), 0.0);
        assert_eq!(m.integrated(), f64::NEG_INFINITY);
        for v in segments(1000.0, sr, &[(2.0, -30.0)]) {
            m.push(v, v);
        }
        assert!((m.integrated() + 30.0).abs() < 0.1);
    }

    #[test]
    fn windows_read_nothing_until_full() {
        let sr = 48_000.0;
        let x = segments(1000.0, sr, &[(3.1, -23.0)]);
        let sub = 4_800;
        let mut m = LoudMeter::new(sr);
        for &v in &x[..3 * sub] {
            m.push(v, v);
        }
        assert_eq!(m.momentary(), f64::NEG_INFINITY);
        for &v in &x[3 * sub..4 * sub] {
            m.push(v, v);
        }
        assert!((m.momentary() + 23.0).abs() < 0.1, "M {}", m.momentary());
        for &v in &x[4 * sub..29 * sub] {
            m.push(v, v);
        }
        assert_eq!(m.short_term(), f64::NEG_INFINITY);
        for &v in &x[29 * sub..30 * sub] {
            m.push(v, v);
        }
        assert!((m.short_term() + 23.0).abs() < 0.1, "S {}", m.short_term());
    }

    #[test]
    fn mono_is_summed_without_dual_mono_boost() {
        let sr = 48000.0;
        let x = segments(440.0, sr, &[(3.0, -18.0)]);
        let mut m = LoudMeter::new(sr);
        for &v in &x {
            m.push_mono(v);
        }
        let rms = (x.iter().map(|&v| (v as f64).powi(2)).sum::<f64>() / x.len() as f64).sqrt();
        let expect = -0.691 + 20.0 * rms.log10() + 10.0 * k_weighting_power(440.0, sr).log10();
        assert!((m.integrated() - expect).abs() < 0.1, "{} vs {expect}", m.integrated());
    }
}

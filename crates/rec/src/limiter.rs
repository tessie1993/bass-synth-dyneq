use crate::db_to_gain;

pub const OVERSAMPLE: usize = 4;
pub const PHASE_TAPS: usize = 24;
pub const FIR_TAPS: usize = OVERSAMPLE * PHASE_TAPS;
/// Input samples between a sample entering the detector and the reading that covers it.
pub const TP_DELAY: usize = PHASE_TAPS / 2;
pub const LOOKAHEAD_SECONDS: f64 = 0.0015;
pub const CEILING_MIN_DB: f32 = -60.0;
pub const CEILING_MAX_DB: f32 = 0.0;

const KAISER_BETA: f64 = 4.0;
/// Samples on each side of a detected peak that must already carry its gain: the reconstruction
/// of an inter-sample peak leans on its neighbours, which a ramping gain would otherwise scale up.
const GUARD: usize = 4;
const UNITY_Q: u64 = 1 << 32;
/// The release heads this fraction past its target and is clamped there, so it lands exactly in
/// finite time with no step; a pure exponential never arrives and stalls a few ulps short in float.
const RELEASE_OVERSHOOT: f64 = 1e-3;

fn bessel_i0(x: f64) -> f64 {
    let (mut sum, mut term, q) = (1.0, 1.0, x * x / 4.0);
    for k in 1..50 {
        term *= q / (k * k) as f64;
        sum += term;
        if term < 1e-12 * sum {
            break;
        }
    }
    sum
}

/// Polyphase interpolator: row p estimates the signal p/4 of a sample after x[n - TP_DELAY], tap k
/// applying to x[n - k]. Each row sums to one so DC reads exactly.
fn phase_coeffs() -> [[f32; PHASE_TAPS]; OVERSAMPLE] {
    let mut out = [[0.0_f32; PHASE_TAPS]; OVERSAMPLE];
    let c = (FIR_TAPS / 2) as f64;
    let norm = bessel_i0(KAISER_BETA);
    for (p, row_out) in out.iter_mut().enumerate() {
        let mut row = [0.0_f64; PHASE_TAPS];
        let mut sum = 0.0;
        for (k, v) in row.iter_mut().enumerate() {
            let j = (k * OVERSAMPLE + p) as f64;
            let x = (j - c) / OVERSAMPLE as f64;
            let sinc = if x == 0.0 {
                1.0
            } else {
                (std::f64::consts::PI * x).sin() / (std::f64::consts::PI * x)
            };
            let r = (j - c) / c;
            *v = sinc * bessel_i0(KAISER_BETA * (1.0 - r * r).max(0.0).sqrt()) / norm;
            sum += *v;
        }
        for (o, v) in row_out.iter_mut().zip(row.iter()) {
            *o = (v / sum) as f32;
        }
    }
    out
}

/// 4x oversampled peak detector of one channel. Each pushed sample returns the largest magnitude
/// of the reconstructed signal between x[n - TP_DELAY] and x[n - TP_DELAY + 1], refined by a
/// parabola through the three oversampled points around each local maximum.
#[derive(Clone, Debug)]
pub struct TruePeak {
    coeffs: [[f32; PHASE_TAPS]; OVERSAMPLE],
    hist: [f32; 2 * PHASE_TAPS],
    pos: usize,
    prev: [f32; 2],
}

impl Default for TruePeak {
    fn default() -> Self {
        Self::new()
    }
}

impl TruePeak {
    pub fn new() -> Self {
        TruePeak {
            coeffs: phase_coeffs(),
            hist: [0.0; 2 * PHASE_TAPS],
            pos: 0,
            prev: [0.0; 2],
        }
    }

    pub fn reset(&mut self) {
        self.hist = [0.0; 2 * PHASE_TAPS];
        self.pos = 0;
        self.prev = [0.0; 2];
    }

    /// Stores a sample without measuring, so the history is current when measuring resumes.
    pub fn feed(&mut self, x: f32) {
        self.hist[self.pos] = x;
        self.hist[self.pos + PHASE_TAPS] = x;
        self.pos = (self.pos + 1) % PHASE_TAPS;
    }

    pub fn push(&mut self, x: f32) -> f32 {
        let newest = self.pos + PHASE_TAPS;
        self.feed(x);
        let mut best = 0.0_f32;
        for p in 0..OVERSAMPLE {
            let v = if p == 0 {
                self.hist[newest - TP_DELAY].abs()
            } else {
                let mut acc = 0.0_f32;
                for (k, c) in self.coeffs[p].iter().enumerate() {
                    acc += c * self.hist[newest - k];
                }
                acc.abs()
            };
            best = best.max(v);
            let (a, b) = (self.prev[0], self.prev[1]);
            let den = a - 2.0 * b + v;
            if b >= a && b >= v && den < 0.0 {
                best = best.max(b - (a - v) * (a - v) / (8.0 * den));
            }
            self.prev = [b, v];
        }
        best
    }
}

/// Look-ahead true-peak limiter, stereo-linked. The needed gain (ceiling / detected peak) goes
/// through a sliding minimum over `hold_len` and then a moving average over `avg_len`, so the
/// gain has fully arrived for every sample within GUARD of a peak when that peak leaves the
/// delay line; the release is exponential and lands exactly on its target. Below the ceiling the
/// output is the input delayed by `latency()` frames, bit for bit.
#[derive(Clone, Debug)]
pub struct Limiter {
    rate: f32,
    delay: usize,
    avg_len: usize,
    hold_len: usize,
    det: [TruePeak; 2],
    line: [Vec<f32>; 2],
    line_pos: usize,
    min_at: Vec<u64>,
    min_val: Vec<f32>,
    min_head: usize,
    min_len: usize,
    avg_ring: Vec<u64>,
    avg_pos: usize,
    avg_sum: u64,
    n: u64,
    env: f64,
    low_env: f64,
    on: bool,
    ceiling_db: f32,
    ceiling: f32,
    release_ms: f32,
    release_coef: f64,
}

impl Limiter {
    pub fn new(rate: f32) -> Self {
        let rate = rate.max(1_000.0);
        let delay = ((LOOKAHEAD_SECONDS * rate as f64).round() as usize).max(TP_DELAY + GUARD + 2);
        let avg_len = delay + 1 - TP_DELAY - GUARD;
        let hold_len = avg_len + 2 * GUARD + 1;
        let mut lim = Limiter {
            rate,
            delay,
            avg_len,
            hold_len,
            det: [TruePeak::new(), TruePeak::new()],
            line: [vec![0.0; delay], vec![0.0; delay]],
            line_pos: 0,
            min_at: vec![0; hold_len + 1],
            min_val: vec![1.0; hold_len + 1],
            min_head: 0,
            min_len: 0,
            avg_ring: vec![UNITY_Q; avg_len],
            avg_pos: 0,
            avg_sum: UNITY_Q * avg_len as u64,
            n: 0,
            env: 1.0,
            low_env: 1.0,
            on: true,
            ceiling_db: -1.0,
            ceiling: 1.0,
            release_ms: 120.0,
            release_coef: 0.0,
        };
        lim.set_ceiling_db(-1.0);
        lim.set_release_ms(120.0);
        lim
    }

    pub fn latency(&self) -> usize {
        self.delay
    }

    pub fn set_on(&mut self, on: bool) {
        self.on = on;
    }

    pub fn set_ceiling_db(&mut self, db: f32) {
        if !db.is_finite() {
            return;
        }
        self.ceiling_db = db.clamp(CEILING_MIN_DB, CEILING_MAX_DB);
        self.ceiling = db_to_gain(self.ceiling_db, -200.0);
    }

    pub fn set_release_ms(&mut self, ms: f32) {
        if !ms.is_finite() {
            return;
        }
        self.release_ms = ms.clamp(1.0, 5_000.0);
        self.release_coef = (-1.0 / (self.release_ms as f64 * 0.001 * self.rate as f64)).exp();
    }

    pub fn reset(&mut self) {
        for d in self.det.iter_mut() {
            d.reset();
        }
        for l in self.line.iter_mut() {
            l.iter_mut().for_each(|v| *v = 0.0);
        }
        self.line_pos = 0;
        self.min_head = 0;
        self.min_len = 0;
        self.avg_ring.iter_mut().for_each(|v| *v = UNITY_Q);
        self.avg_pos = 0;
        self.avg_sum = UNITY_Q * self.avg_len as u64;
        self.n = 0;
        self.env = 1.0;
        self.low_env = 1.0;
    }

    /// Current gain reduction in dB (0 or positive).
    pub fn gain_reduction_db(&self) -> f32 {
        gain_to_reduction_db(self.env as f32)
    }

    /// Largest gain reduction since the previous call, in dB.
    pub fn take_gr_db(&mut self) -> f32 {
        let db = gain_to_reduction_db(self.low_env as f32);
        self.low_env = self.env;
        db
    }

    fn hold_min(&mut self, g: f32) -> f32 {
        let cap = self.min_val.len();
        let n = self.n;
        while self.min_len > 0 && self.min_at[self.min_head] + self.hold_len as u64 <= n {
            self.min_head = (self.min_head + 1) % cap;
            self.min_len -= 1;
        }
        while self.min_len > 0 {
            let back = (self.min_head + self.min_len - 1) % cap;
            if self.min_val[back] >= g {
                self.min_len -= 1;
            } else {
                break;
            }
        }
        let slot = (self.min_head + self.min_len) % cap;
        self.min_at[slot] = n;
        self.min_val[slot] = g;
        self.min_len += 1;
        self.min_val[self.min_head]
    }

    pub fn tick(&mut self, l: f32, r: f32) -> (f32, f32) {
        let g = if self.on {
            let pk = self.det[0].push(l).max(self.det[1].push(r));
            if pk <= self.ceiling {
                1.0
            } else if pk.is_finite() {
                self.ceiling / pk
            } else {
                0.0
            }
        } else {
            self.det[0].feed(l);
            self.det[1].feed(r);
            1.0
        };
        let h = self.hold_min(g);
        self.n += 1;
        let q = ((h.clamp(0.0, 1.0) as f64) * UNITY_Q as f64).round() as u64;
        self.avg_sum = self.avg_sum - self.avg_ring[self.avg_pos] + q;
        self.avg_ring[self.avg_pos] = q;
        self.avg_pos = (self.avg_pos + 1) % self.avg_len;
        let avg = self.avg_sum as f64 / (self.avg_len as f64 * UNITY_Q as f64);
        if avg <= self.env {
            self.env = avg;
        } else {
            let target = avg * (1.0 + RELEASE_OVERSHOOT);
            self.env = (target + (self.env - target) * self.release_coef).min(avg);
        }
        self.low_env = self.low_env.min(self.env);
        let out_l = self.line[0][self.line_pos];
        let out_r = self.line[1][self.line_pos];
        self.line[0][self.line_pos] = l;
        self.line[1][self.line_pos] = r;
        self.line_pos = (self.line_pos + 1) % self.delay;
        let g = self.env as f32;
        (out_l * g, out_r * g)
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        for (a, b) in l.iter_mut().zip(r.iter_mut()) {
            let (x, y) = self.tick(*a, *b);
            *a = x;
            *b = y;
        }
    }
}

fn gain_to_reduction_db(g: f32) -> f32 {
    if g >= 1.0 {
        0.0
    } else {
        (-20.0 * g.max(1e-6).log10()).max(0.0)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) struct XorShift(pub u64);

    impl XorShift {
        /// Uniform in [-1, 1).
        pub(crate) fn next(&mut self) -> f64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
        }
    }

    fn kaiser(r: f64, beta: f64) -> f64 {
        bessel_i0(beta * (1.0 - r * r).max(0.0).sqrt()) / bessel_i0(beta)
    }

    fn sinc(x: f64) -> f64 {
        if x == 0.0 {
            1.0
        } else {
            (std::f64::consts::PI * x).sin() / (std::f64::consts::PI * x)
        }
    }

    /// Test-only reference: 16x windowed-sinc reconstruction (96 taps per phase); the largest
    /// magnitude over frames [from, to) and the 15 points after each of them.
    pub(crate) fn peak_16x(x: &[f32], from: usize, to: usize) -> f64 {
        const ZC: i64 = 48;
        let n = x.len() as i64;
        let mut best = 0.0_f64;
        for v in &x[from.min(x.len())..to.min(x.len())] {
            best = best.max((*v as f64).abs());
        }
        for p in 1..16 {
            let f = p as f64 / 16.0;
            let taps: Vec<f64> = (-ZC + 1..=ZC)
                .map(|k| {
                    let t = f - k as f64;
                    sinc(t) * kaiser(t / ZC as f64, 10.0)
                })
                .collect();
            for i in from..to.min(x.len()) {
                let mut acc = 0.0_f64;
                for (j, w) in taps.iter().enumerate() {
                    let at = i as i64 + j as i64 - ZC + 1;
                    if at >= 0 && at < n {
                        acc += w * x[at as usize] as f64;
                    }
                }
                best = best.max(acc.abs());
            }
        }
        best
    }

    fn db(v: f64) -> f64 {
        20.0 * v.log10()
    }

    fn limit(lim: &mut Limiter, l: &[f32], r: &[f32]) -> (Vec<f32>, Vec<f32>) {
        let mut a = l.to_vec();
        let mut b = r.to_vec();
        lim.process(&mut a, &mut b);
        (a, b)
    }

    /// White noise low-passed at 0.45 of the rate by a 255-tap Kaiser FIR, scaled to `peak`.
    fn band_limited_noise(seed: u64, n: usize, peak: f64) -> Vec<f32> {
        const TAPS: usize = 255;
        let fc = 0.45;
        let c = (TAPS - 1) as f64 / 2.0;
        let w: Vec<f64> = (0..TAPS)
            .map(|k| {
                let d = k as f64 - c;
                2.0 * fc * sinc(2.0 * fc * d) * kaiser(d / c, 9.0)
            })
            .collect();
        let mut rng = XorShift(seed);
        let raw: Vec<f64> = (0..n + TAPS).map(|_| rng.next()).collect();
        let y: Vec<f64> = (0..n)
            .map(|i| w.iter().zip(&raw[i..i + TAPS]).map(|(a, b)| a * b).sum())
            .collect();
        let top = y.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
        y.iter().map(|v| (v / top * peak) as f32).collect()
    }

    fn quarter_rate_sine(n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| (std::f64::consts::FRAC_PI_2 * i as f64 + std::f64::consts::FRAC_PI_4).sin() as f32)
            .collect()
    }

    fn assert_under_ceiling(name: &str, rate: f32, l: &[f32], r: &[f32]) {
        let mut lim = Limiter::new(rate);
        let (a, b) = limit(&mut lim, l, r);
        let from = lim.latency() + 200;
        for out in [&a, &b] {
            let tp = db(peak_16x(out, from, out.len() - 100));
            assert!(tp <= -1.0 + 0.1, "{name} at {rate}: output true peak {tp:.3} dBTP");
            assert!(tp > -3.0, "{name} at {rate}: over-limited to {tp:.3} dBTP");
        }
    }

    #[test]
    fn detector_reads_the_peak_between_samples() {
        let s = quarter_rate_sine(4_000);
        let mut tp = TruePeak::new();
        let mut top = 0.0_f32;
        for (i, x) in s.iter().enumerate() {
            let v = tp.push(*x);
            if i > 200 {
                top = top.max(v);
            }
        }
        let sample_top = s.iter().fold(0.0_f32, |m, v| m.max(v.abs()));
        assert!((db(sample_top as f64) + 3.01).abs() < 0.01);
        assert!(db(top as f64).abs() < 0.05, "true peak {:.3} dB", db(top as f64));
    }

    #[test]
    fn a_full_scale_square_stays_under_the_ceiling() {
        let sq: Vec<f32> = (0..12_000)
            .map(|i| if (i / 50) % 2 == 0 { 1.0 } else { -1.0 })
            .collect();
        assert!(db(peak_16x(&sq, 200, 11_800)) > 1.0);
        assert_under_ceiling("square", 48_000.0, &sq, &sq);
        assert_under_ceiling("square", 44_100.0, &sq, &sq);
    }

    #[test]
    fn a_quarter_rate_sine_at_45_degrees_stays_under_the_ceiling() {
        let s = quarter_rate_sine(12_000);
        assert!(db(peak_16x(&s, 200, 11_800)) > -0.01);
        assert_under_ceiling("fs/4 sine", 48_000.0, &s, &s);
    }

    #[test]
    fn noise_12_db_over_full_scale_stays_under_the_ceiling() {
        let l = band_limited_noise(0x2545_F491_4F6C_DD1D, 12_000, 4.0);
        let r = band_limited_noise(12_345, 12_000, 4.0);
        assert!(db(peak_16x(&l, 200, 11_800)) > 11.0);
        assert_under_ceiling("noise", 48_000.0, &l, &r);
    }

    #[test]
    fn silence_in_gives_silence_out() {
        let mut lim = Limiter::new(48_000.0);
        let (a, b) = limit(&mut lim, &[0.0; 5_000], &[0.0; 5_000]);
        assert!(a.iter().chain(b.iter()).all(|v| v.to_bits() == 0));
        assert_eq!(lim.gain_reduction_db(), 0.0);
    }

    #[test]
    fn below_the_ceiling_the_output_is_the_input_delayed_bit_exact() {
        let mut rng = XorShift(99);
        let l: Vec<f32> = (0..20_000).map(|_| (rng.next() * 0.5) as f32).collect();
        let r: Vec<f32> = (0..20_000).map(|i| (0.8 * (i as f64 * 0.03).sin()) as f32).collect();
        let mut lim = Limiter::new(48_000.0);
        let d = lim.latency();
        assert_eq!(d, 72);
        assert_eq!(Limiter::new(44_100.0).latency(), 66);
        let (a, b) = limit(&mut lim, &l, &r);
        assert!(a[..d].iter().chain(b[..d].iter()).all(|v| *v == 0.0));
        for i in d..l.len() {
            assert_eq!(a[i].to_bits(), l[i - d].to_bits(), "left frame {i}");
            assert_eq!(b[i].to_bits(), r[i - d].to_bits(), "right frame {i}");
        }
        assert_eq!(lim.take_gr_db(), 0.0);
    }

    #[test]
    fn gain_returns_to_exact_unity_after_an_over() {
        let mut lim = Limiter::new(48_000.0);
        lim.set_release_ms(20.0);
        let mut l: Vec<f32> = (0..48_000).map(|i| (0.3 * (i as f64 * 0.05).sin()) as f32).collect();
        for v in l.iter_mut().take(2_000) {
            *v *= 6.0;
        }
        let r = l.clone();
        let (a, _) = limit(&mut lim, &l, &r);
        assert!(lim.take_gr_db() > 3.0);
        assert_eq!(lim.gain_reduction_db(), 0.0);
        let d = lim.latency();
        for i in 40_000..48_000 {
            assert_eq!(a[i].to_bits(), l[i - d].to_bits(), "frame {i}");
        }
    }

    #[test]
    fn switching_off_releases_smoothly_to_unity_and_keeps_the_latency() {
        let mut lim = Limiter::new(48_000.0);
        let loud: Vec<f32> = (0..96_000).map(|i| (2.0 * (i as f64 * 0.01).sin()) as f32).collect();
        let _ = limit(&mut lim, &loud[..4_800], &loud[..4_800]);
        assert!(lim.gain_reduction_db() > 3.0);
        lim.set_on(false);
        let (a, _) = limit(&mut lim, &loud[4_800..], &loud[4_800..]);
        let d = lim.latency();
        assert_eq!(lim.gain_reduction_db(), 0.0);
        assert_eq!(a[90_000].to_bits(), loud[4_800 + 90_000 - d].to_bits());
        let steps = a.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0_f32, f32::max);
        assert!(steps < 0.05, "largest step {steps}");
    }
}

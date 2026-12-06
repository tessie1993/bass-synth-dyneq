//! Tempo, beat and transient analysis of a sample, run in bounded chunks on the control path.
//!
//! Onset strength: log band energies (40 log-spaced bands) of a Hann-windowed STFT, first
//! difference, half-wave rectified and summed. Tempo: autocorrelation of the onset strength weighted
//! by a log-Gaussian around 120 BPM (1.4 octaves wide), with the double-period peak added at half
//! weight to settle octave choices. Beats: dynamic programming over onset strength with a
//! log-interval transition cost, then each beat snapped to the attack in the waveform.

use super::pool::Sample;
use super::stretch::Fft;

const BANDS: usize = 40;
/// Onset frames per call (each a 1024-point transform at 48 kHz).
const CHUNK_FRAMES: usize = 512;
const CHUNK_ACF: usize = 2048;
const CHUNK_DP: usize = 4096;
/// Autocorrelation looks at the first minute at most.
const ACF_SECONDS: f64 = 60.0;
const BPM_MIN: f64 = 50.0;
const BPM_MAX: f64 = 220.0;
/// Weight of the transition cost in beat tracking.
const ALPHA: f32 = 680.0;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Analysis {
    /// Detected tempo (0 when none was found).
    pub bpm: f64,
    /// Beat positions in source frames, ascending.
    pub beats: Vec<f64>,
    /// Index into `beats` of the first bar start.
    pub downbeat: usize,
    /// Attack positions in source frames, ascending.
    pub transients: Vec<f64>,
    pub frames: usize,
    pub rate: f32,
}

pub struct Analyzer {
    pub sample: i32,
    pub beats_per_bar: u32,
    frames: usize,
    rate: f32,
    n: usize,
    hop: usize,
    total: usize,
    stage: u8,
    m: usize,
    fft: Fft,
    win: Vec<f32>,
    re: Vec<f32>,
    im: Vec<f32>,
    edges: Vec<usize>,
    prev: [f32; BANDS],
    have_prev: bool,
    odf: Vec<f32>,
    acf: Vec<f64>,
    acf_t: usize,
    acf_n: usize,
    lag_lo: usize,
    lag_hi: usize,
    tau: f64,
    cost: Vec<f32>,
    score: Vec<f32>,
    back: Vec<i32>,
    dp_t: usize,
    pub result: Option<Analysis>,
}

#[inline]
fn mono(s: &Sample, i: usize) -> f32 {
    if s.stereo {
        0.5 * (s.ch[0][i] + s.ch[1][i])
    } else {
        s.ch[0][i]
    }
}

impl Analyzer {
    pub fn new(sample: i32, s: &Sample, beats_per_bar: u32) -> Self {
        let rate = s.rate;
        let n = if rate > 64_000.0 { 2048 } else { 1024 };
        let hop = ((rate / 200.0) as usize).max(32);
        let frames = s.frames();
        let total = if frames >= n { (frames - n) / hop + 1 } else { 0 };
        let win = (0..n)
            .map(|i| (0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n as f64).cos()) as f32)
            .collect();
        let fps = rate as f64 / hop as f64;
        let lo_hz: f64 = 40.0;
        let hi_hz = (rate as f64 * 0.5).min(16_000.0);
        let mut edges = Vec::with_capacity(BANDS + 1);
        for b in 0..=BANDS {
            let f = lo_hz * (hi_hz / lo_hz).powf(b as f64 / BANDS as f64);
            let k = ((f * n as f64 / rate as f64).round() as usize).clamp(1, n / 2);
            let k = if let Some(&l) = edges.last() {
                k.max(l + 1).min(n / 2)
            } else {
                k
            };
            edges.push(k);
        }
        let lag_lo = (60.0 * fps / BPM_MAX).floor().max(2.0) as usize;
        let lag_hi = (60.0 * fps / BPM_MIN).ceil() as usize;
        Self {
            sample,
            beats_per_bar: beats_per_bar.clamp(1, 32),
            frames,
            rate,
            n,
            hop,
            total,
            stage: 0,
            m: 0,
            fft: Fft::new(),
            win,
            re: vec![0.0; n],
            im: vec![0.0; n],
            edges,
            prev: [0.0; BANDS],
            have_prev: false,
            odf: Vec::with_capacity(total),
            acf: vec![0.0; 2 * lag_hi + 2],
            acf_t: 0,
            acf_n: 0,
            lag_lo,
            lag_hi,
            tau: 0.0,
            cost: Vec::new(),
            score: Vec::new(),
            back: Vec::new(),
            dp_t: 0,
            result: None,
        }
    }

    pub fn done(&self) -> bool {
        self.result.is_some()
    }

    fn fps(&self) -> f64 {
        self.rate as f64 / self.hop as f64
    }

    pub fn progress(&self) -> f64 {
        if self.done() {
            return 1.0;
        }
        let t = self.total.max(1) as f64;
        match self.stage {
            0 => 0.6 * self.m as f64 / t,
            1 => 0.6 + 0.15 * self.acf_t as f64 / self.acf_n.max(1) as f64,
            _ => 0.75 + 0.24 * self.dp_t as f64 / t,
        }
    }

    /// Advances by one bounded chunk; returns the progress 0..1 (1 when the result is ready).
    pub fn step(&mut self, s: &Sample) -> f64 {
        if self.done() {
            return 1.0;
        }
        if s.frames() != self.frames {
            self.result = Some(Analysis {
                frames: s.frames(),
                rate: s.rate,
                ..Default::default()
            });
            return 1.0;
        }
        match self.stage {
            0 => self.onsets(s),
            1 => self.autocorr(),
            _ => self.track(s),
        }
        self.progress()
    }

    fn onsets(&mut self, s: &Sample) {
        let n = self.n;
        let end = (self.m + CHUNK_FRAMES).min(self.total);
        while self.m < end {
            // Two frames per transform: frame m in the real part, m + 1 in the imaginary part.
            let pair = self.m + 1 < self.total;
            let (a, b) = (self.m * self.hop, (self.m + 1) * self.hop);
            for i in 0..n {
                self.re[i] = mono(s, a + i) * self.win[i];
                self.im[i] = if pair { mono(s, b + i) * self.win[i] } else { 0.0 };
            }
            self.fft.run(&mut self.re, &mut self.im, n, false);
            let h = n / 2;
            let mut ea = [0.0_f32; BANDS];
            let mut eb = [0.0_f32; BANDS];
            for b in 0..BANDS {
                let (mut sa, mut sb) = (0.0_f32, 0.0_f32);
                for k in self.edges[b]..self.edges[b + 1].min(h) {
                    let nk = n - k;
                    let (zr, zi, cr, ci) = (self.re[k], self.im[k], self.re[nk], -self.im[nk]);
                    let (ar, ai) = (0.5 * (zr + cr), 0.5 * (zi + ci));
                    let (br, bi) = (0.5 * (zi - ci), -0.5 * (zr - cr));
                    sa += ar * ar + ai * ai;
                    sb += br * br + bi * bi;
                }
                ea[b] = 10.0 * (sa + 1e-10).log10();
                eb[b] = 10.0 * (sb + 1e-10).log10();
            }
            self.push_frame(&ea);
            self.m += 1;
            if pair {
                self.push_frame(&eb);
                self.m += 1;
            }
        }
        if self.m >= self.total {
            if self.total < 8 {
                self.result = Some(Analysis {
                    frames: self.frames,
                    rate: self.rate,
                    ..Default::default()
                });
                return;
            }
            self.normalise();
            self.stage = 1;
            self.acf_n = self.odf.len().min((ACF_SECONDS * self.fps()) as usize);
        }
    }

    fn push_frame(&mut self, e: &[f32; BANDS]) {
        let mut flux = 0.0;
        if self.have_prev {
            for b in 0..BANDS {
                flux += (e[b] - self.prev[b]).max(0.0);
            }
        }
        self.prev = *e;
        self.have_prev = true;
        self.odf.push(flux);
    }

    /// Removes the local mean (about one second) and scales to unit deviation.
    fn normalise(&mut self) {
        let n = self.odf.len();
        let w = (self.fps() * 0.5) as usize;
        let mut cs = vec![0.0_f64; n + 1];
        for i in 0..n {
            cs[i + 1] = cs[i] + self.odf[i] as f64;
        }
        let mut out = vec![0.0_f32; n];
        for i in 0..n {
            let (a, b) = (i.saturating_sub(w), (i + w + 1).min(n));
            let mean = (cs[b] - cs[a]) / (b - a) as f64;
            out[i] = (self.odf[i] as f64 - mean).max(0.0) as f32;
        }
        let var = out.iter().map(|&v| (v as f64) * (v as f64)).sum::<f64>() / n.max(1) as f64;
        let sd = var.sqrt();
        if sd > 1e-9 {
            for v in &mut out {
                *v = (*v as f64 / sd) as f32;
            }
        }
        self.odf = out;
    }

    fn autocorr(&mut self) {
        let n = self.acf_n;
        let lmax = (2 * self.lag_hi + 1).min(self.acf.len() - 1);
        let end = (self.acf_t + CHUNK_ACF).min(n);
        for t in self.acf_t..end {
            let o = self.odf[t] as f64;
            if o == 0.0 {
                continue;
            }
            for l in 1..=lmax.min(t) {
                self.acf[l] += o * self.odf[t - l] as f64;
            }
        }
        self.acf_t = end;
        if self.acf_t >= n {
            self.tau = self.pick_tempo();
            self.stage = 2;
            if !(self.tau > 0.0) {
                self.result = Some(Analysis {
                    frames: self.frames,
                    rate: self.rate,
                    ..Default::default()
                });
                return;
            }
            let tp = self.tau;
            let (lo, hi) = ((tp * 0.5).round().max(1.0) as usize, (tp * 2.0).round() as usize);
            self.cost = (0..=hi)
                .map(|d| {
                    if d < lo {
                        f32::NEG_INFINITY
                    } else {
                        -ALPHA * ((d as f64 / tp).ln().powi(2)) as f32
                    }
                })
                .collect();
            self.score = vec![0.0; self.odf.len()];
            self.back = vec![-1; self.odf.len()];
        }
    }

    fn tps(&self, l: usize) -> f64 {
        if l == 0 || l >= self.acf.len() {
            return 0.0;
        }
        let fps = self.fps();
        let tau0 = 0.5 * fps;
        let w = (-0.5 * ((l as f64 / tau0).log2() / 1.4).powi(2)).exp();
        let norm = (self.acf_n.saturating_sub(l)).max(1) as f64;
        w * self.acf[l] / norm
    }

    fn pick_tempo(&self) -> f64 {
        let score =
            |l: usize| self.tps(l) + 0.5 * self.tps(2 * l) + 0.25 * self.tps(2 * l - 1) + 0.25 * self.tps(2 * l + 1);
        let (mut best, mut bv) = (0usize, 0.0);
        for l in self.lag_lo..=self.lag_hi {
            let v = score(l);
            if v > bv {
                bv = v;
                best = l;
            }
        }
        if best == 0 {
            return 0.0;
        }
        let (a, b, c) = (score(best - 1), bv, score(best + 1));
        let d = a - 2.0 * b + c;
        let off = if d < 0.0 {
            (0.5 * (a - c) / d).clamp(-0.5, 0.5)
        } else {
            0.0
        };
        best as f64 + off
    }

    fn track(&mut self, s: &Sample) {
        let n = self.odf.len();
        let hi = self.cost.len() - 1;
        let end = (self.dp_t + CHUNK_DP).min(n);
        for t in self.dp_t..end {
            let mut best = f32::NEG_INFINITY;
            let mut arg = -1;
            let lo_d = (self.tau * 0.5).round() as usize;
            if t >= lo_d {
                for d in lo_d..=hi.min(t) {
                    let v = self.cost[d] + self.score[t - d];
                    if v > best {
                        best = v;
                        arg = (t - d) as i32;
                    }
                }
            }
            self.score[t] = self.odf[t] + if arg >= 0 { best } else { 0.0 };
            self.back[t] = arg;
        }
        self.dp_t = end;
        if self.dp_t >= n {
            self.finish(s);
        }
    }

    fn finish(&mut self, s: &Sample) {
        let n = self.odf.len();
        let tp = self.tau.round().max(1.0) as usize;
        let mut t = (n.saturating_sub(tp)..n)
            .max_by(|&a, &b| self.score[a].total_cmp(&self.score[b]))
            .unwrap_or(0) as i32;
        let mut frames_b = Vec::new();
        while t >= 0 {
            frames_b.push(t as usize);
            t = self.back[t as usize];
        }
        frames_b.reverse();
        let off = self.n as f64 * 0.5;
        let hop = self.hop as f64;
        let spb_guess = self.tau * hop;
        let mut beats: Vec<f64> = Vec::with_capacity(frames_b.len());
        for &f in &frames_b {
            let guess = f as f64 * hop + off;
            let x = snap_attack(s, guess, (self.n as f64 * 0.75).max(spb_guess * 0.2)).unwrap_or(guess);
            if beats.last().map_or(true, |&l| x > l + spb_guess * 0.25) {
                beats.push(x);
            }
        }
        // Tempo from a least-squares line through the beats.
        let bpm = if beats.len() >= 3 {
            let k = beats.len() as f64;
            let mx = (k - 1.0) * 0.5;
            let my = beats.iter().sum::<f64>() / k;
            let (mut sxy, mut sxx) = (0.0, 0.0);
            for (i, &y) in beats.iter().enumerate() {
                let dx = i as f64 - mx;
                sxy += dx * (y - my);
                sxx += dx * dx;
            }
            let spb = sxy / sxx;
            if spb > 0.0 {
                60.0 * self.rate as f64 / spb
            } else {
                0.0
            }
        } else {
            60.0 * self.fps() / self.tau
        };
        // Downbeat: the bar phase whose beats carry the most onset strength.
        let bpb = self.beats_per_bar as usize;
        let mut downbeat = 0;
        if bpb > 1 && frames_b.len() >= bpb {
            let mut best = f32::NEG_INFINITY;
            for ph in 0..bpb {
                let sum: f32 = frames_b.iter().skip(ph).step_by(bpb).map(|&f| self.odf[f]).sum::<f32>()
                    / frames_b.iter().skip(ph).step_by(bpb).count().max(1) as f32;
                if sum > best * 1.05 || best == f32::NEG_INFINITY {
                    best = sum;
                    downbeat = ph;
                }
            }
        }
        let transients = self.pick_transients(s);
        self.result = Some(Analysis {
            bpm: if bpm.is_finite() { bpm } else { 0.0 },
            beats,
            downbeat: downbeat.min(frames_b.len().saturating_sub(1)),
            transients,
            frames: self.frames,
            rate: self.rate,
        });
    }

    /// Peaks of the onset strength above an adaptive threshold, at least 50 ms apart, snapped to the attack.
    fn pick_transients(&self, s: &Sample) -> Vec<f64> {
        let n = self.odf.len();
        let w = (self.fps() * 0.1) as usize;
        let gap = (self.fps() * 0.05) as usize;
        let mut out: Vec<f64> = Vec::new();
        let mut last: Option<usize> = None;
        for t in 1..n {
            let v = self.odf[t];
            if v < 1.0 {
                continue;
            }
            let (a, b) = (t.saturating_sub(3), (t + 4).min(n));
            if (a..b).any(|i| self.odf[i] > v) {
                continue;
            }
            let (a, b) = (t.saturating_sub(w), (t + w + 1).min(n));
            let mean = self.odf[a..b].iter().sum::<f32>() / (b - a) as f32;
            if v < mean + 0.5 {
                continue;
            }
            if last.map_or(false, |l| t - l < gap) {
                continue;
            }
            last = Some(t);
            let guess = t as f64 * self.hop as f64 + self.n as f64 * 0.5;
            let x = snap_attack(s, guess, self.n as f64 * 0.75).unwrap_or(guess);
            if out.last().map_or(true, |&l| x > l + 1.0) && out.len() < super::clips::MAX_SLICES {
                out.push(x.max(0.0));
            }
        }
        out
    }
}

/// The attack nearest `guess` within `radius` frames: the 64-frame block with the largest energy
/// rise, then the first frame in it reaching a third of the following peak. None without a clear rise.
pub fn snap_attack(s: &Sample, guess: f64, radius: f64) -> Option<f64> {
    const B: usize = 64;
    let n = s.frames();
    if n < 4 * B {
        return None;
    }
    let lo = (guess - radius).max(0.0) as usize;
    let hi = ((guess + radius) as usize).min(n - 2 * B);
    if hi <= lo + B {
        return None;
    }
    let energy = |i: usize| -> f32 {
        let mut e = 0.0;
        for j in i..(i + B).min(n) {
            let v = mono(s, j);
            e += v * v;
        }
        e
    };
    let mut best = (0usize, 0.0_f32, 0.0_f32);
    let mut b = lo.max(2 * B);
    let mut prev2 = energy(b - 2 * B);
    let mut prev1 = energy(b - B);
    let mut cur = energy(b);
    while b + 2 * B <= hi + B {
        let next = energy(b + B);
        let rise = (cur + next) - (prev1 + prev2);
        if rise > best.1 {
            best = (b, rise, prev1 + prev2);
        }
        prev2 = prev1;
        prev1 = cur;
        cur = next;
        b += B;
    }
    if !(best.1 > 1e-6 && best.1 > 2.0 * best.2) {
        return None;
    }
    let (a, z) = (best.0.saturating_sub(B), (best.0 + 3 * B).min(n));
    let peak = (a..z).map(|i| mono(s, i).abs()).fold(0.0_f32, f32::max);
    let th = peak / 3.0;
    (a..z).find(|&i| mono(s, i).abs() >= th).map(|i| i as f64)
}

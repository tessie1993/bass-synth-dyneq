// Ported from SoundCraft (MIT OR Apache-2.0), crates/dsp/src/plugins/dynamics.rs
//! Rack dynamics: lookahead brickwall LIMITER, GATE with hold, DE-ESSER (dynamic high shelf),
//! and the compressor's soft knee, lookahead and sidechain high-pass. Per-sample, stereo-linked,
//! buffers allocated in `new`.

use crate::math::{flush_denormal, ms_to_coeff};
use std::f32::consts::{FRAC_1_SQRT_2, LN_10, TAU};

/// Params of the dynamics modules (ids `FX3_BASE` + index): (min, max, default).
pub const FX3_BASE: u32 = 3800;
pub const FX3_LEN: usize = 24;
pub const X3_LIM: usize = 0;
pub const X3_GATE: usize = 8;
pub const X3_DEESS: usize = 16;

pub const FX3: [(f32, f32, f32); FX3_LEN] = [
    // Limiter: on, threshold dB (drive = -threshold), ceiling dB, release ms, 4 unused
    (0.0, 1.0, 0.0), (-30.0, 0.0, 0.0), (-30.0, 0.0, -0.3), (1.0, 1000.0, 50.0),
    (0.0, 1.0, 0.0), (0.0, 1.0, 0.0), (0.0, 1.0, 0.0), (0.0, 1.0, 0.0),
    // Gate: on, threshold dB, ratio, range dB, attack ms, hold ms, release ms, unused
    (0.0, 1.0, 0.0), (-80.0, 0.0, -40.0), (1.0, 100.0, 100.0), (0.0, 80.0, 80.0),
    (0.01, 100.0, 0.5), (0.0, 2000.0, 50.0), (1.0, 4000.0, 100.0), (0.0, 1.0, 0.0),
    // De-esser: on, freq Hz, range dB, threshold dB, listen, 3 unused
    (0.0, 1.0, 0.0), (2000.0, 16000.0, 6000.0), (0.0, 40.0, 10.0), (-60.0, 0.0, -30.0),
    (0.0, 1.0, 0.0), (0.0, 1.0, 0.0), (0.0, 1.0, 0.0), (0.0, 1.0, 0.0),
];

/// FX3 index of an on/off or listen switch.
pub fn fx3_is_switch(i: usize) -> bool {
    matches!(i, 0 | 8 | 16 | 20)
}

/// FX3 index driven on a log scale by the matrix.
pub fn fx3_is_log(i: usize) -> bool {
    matches!(i, 3 | 10 | 12 | 14 | 17)
}

/// FX3 index that is a matrix destination.
pub fn fx3_modulatable(i: usize) -> bool {
    matches!(i, 1..=3 | 9..=14 | 17..=19)
}

pub fn defaults() -> [f32; FX3_LEN] {
    core::array::from_fn(|i| FX3[i].2)
}

#[inline(always)]
pub fn db_to_gain(db: f32) -> f32 {
    (db * (LN_10 / 20.0)).exp()
}

#[inline(always)]
pub fn gain_to_db(g: f32) -> f32 {
    20.0 * g.max(1e-10).log10()
}

/// Static soft-knee gain computer: gain reduction in dB (>= 0). A knee of 0 is a hard knee.
#[inline]
pub fn compress_gr(level_db: f32, threshold: f32, ratio: f32, knee: f32) -> f32 {
    let slope = 1.0 - 1.0 / ratio.max(1.0);
    let over = level_db - threshold;
    if knee > 1e-3 && 2.0 * over.abs() <= knee {
        let t = over + knee / 2.0;
        slope * t * t / (2.0 * knee)
    } else if over > 0.0 {
        slope * over
    } else {
        0.0
    }
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Bq {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
}

impl Bq {
    pub const IDENTITY: Bq = Bq { b0: 1.0, b1: 0.0, b2: 0.0, a1: 0.0, a2: 0.0 };

    fn norm(b0: f32, b1: f32, b2: f32, a0: f32, a1: f32, a2: f32) -> Self {
        let i = 1.0 / a0;
        Self { b0: b0 * i, b1: b1 * i, b2: b2 * i, a1: a1 * i, a2: a2 * i }
    }

    pub fn highpass(freq: f32, q: f32, sr: f32) -> Self {
        let w = TAU * (freq / sr).clamp(1e-5, 0.45);
        let (sn, cs) = w.sin_cos();
        let alpha = sn / (2.0 * q.max(0.1));
        Self::norm((1.0 + cs) * 0.5, -(1.0 + cs), (1.0 + cs) * 0.5, 1.0 + alpha, -2.0 * cs, 1.0 - alpha)
    }

    pub fn high_shelf(freq: f32, q: f32, gain_db: f32, sr: f32) -> Self {
        let a = 10.0_f32.powf(gain_db / 40.0);
        let w = TAU * (freq / sr).clamp(1e-5, 0.45);
        let (sn, cs) = w.sin_cos();
        let alpha = sn / (2.0 * q.max(0.1));
        let k = 2.0 * a.sqrt() * alpha;
        Self::norm(
            a * ((a + 1.0) + (a - 1.0) * cs + k),
            -2.0 * a * ((a - 1.0) + (a + 1.0) * cs),
            a * ((a + 1.0) + (a - 1.0) * cs - k),
            (a + 1.0) - (a - 1.0) * cs + k,
            2.0 * ((a - 1.0) - (a + 1.0) * cs),
            (a + 1.0) - (a - 1.0) * cs - k,
        )
    }
}

#[derive(Clone, Copy, Default, Debug)]
pub struct BqState {
    z1: f32,
    z2: f32,
}

impl BqState {
    #[inline(always)]
    pub fn tick(&mut self, c: &Bq, x: f32) -> f32 {
        let y = c.b0 * x + self.z1;
        self.z1 = flush_denormal(c.b1 * x - c.a1 * y + self.z2);
        self.z2 = flush_denormal(c.b2 * x - c.a2 * y);
        y
    }
}

#[inline(always)]
fn ballistic(state: f32, target: f32, att: f32, rel: f32) -> f32 {
    let c = if target > state { att } else { rel };
    target + (state - target) * c
}

/// Longest compressor lookahead.
pub const COMP_LOOKAHEAD_MAX_MS: f32 = 10.0;
const DELAY_CAP: usize = 4096;
const LIMIT_LOOKAHEAD_MS: f32 = 1.5;
const LIMIT_CAP: usize = 1024;

/// Compressor additions: sidechain high-pass on the detector and a lookahead delay on the audio.
pub struct CompExtra {
    hp: [BqState; 2],
    hp_c: Bq,
    hp_key: (f32, f32),
    dl: [Vec<f32>; 2],
    pos: usize,
}

impl Default for CompExtra {
    fn default() -> Self {
        Self::new()
    }
}

impl CompExtra {
    pub fn new() -> Self {
        Self { hp: [BqState::default(); 2], hp_c: Bq::IDENTITY, hp_key: (f32::NAN, f32::NAN), dl: [vec![0.0; DELAY_CAP], vec![0.0; DELAY_CAP]], pos: 0 }
    }

    pub fn reset(&mut self) {
        self.hp = [BqState::default(); 2];
        self.dl[0].fill(0.0);
        self.dl[1].fill(0.0);
    }

    /// Linked peak of the detector, high-passed at `hz` (<= 0 off).
    #[inline]
    pub fn detector(&mut self, l: f32, r: f32, hz: f32, sr: f32) -> f32 {
        if hz <= 0.0 {
            return l.abs().max(r.abs());
        }
        if self.hp_key != (hz, sr) {
            self.hp_key = (hz, sr);
            self.hp_c = Bq::highpass(hz, FRAC_1_SQRT_2, sr);
        }
        let c = self.hp_c;
        self.hp[0].tick(&c, l).abs().max(self.hp[1].tick(&c, r).abs())
    }

    /// The audio delayed by `ms` (0 = no delay).
    #[inline]
    pub fn delay(&mut self, l: f32, r: f32, ms: f32, sr: f32) -> (f32, f32) {
        let n = ((ms.clamp(0.0, COMP_LOOKAHEAD_MAX_MS) * 0.001 * sr).round() as usize).min(DELAY_CAP - 1);
        self.pos = (self.pos + 1) & (DELAY_CAP - 1);
        self.dl[0][self.pos] = l;
        self.dl[1][self.pos] = r;
        if n == 0 {
            return (l, r);
        }
        let i = (self.pos + DELAY_CAP - n) & (DELAY_CAP - 1);
        (self.dl[0][i], self.dl[1][i])
    }
}

/// Lookahead brickwall limiter. Gain is a min-hold of the required gain over the lookahead
/// window followed by an equal-length moving average, so it ramps down before each peak.
pub struct Limiter {
    la: usize,
    dl: [Vec<f32>; 2],
    dpos: usize,
    win: Vec<(u64, f32)>,
    win_head: usize,
    win_len: usize,
    clock: u64,
    smooth: Vec<f32>,
    idx: usize,
    sum: f64,
    held: f32,
    drive: f32,
    pub gr_db: f32,
}

impl Default for Limiter {
    fn default() -> Self {
        Self::new()
    }
}

#[inline(always)]
fn wrap(i: usize, n: usize) -> usize {
    if i < n {
        i
    } else {
        i % n
    }
}

impl Limiter {
    pub fn new() -> Self {
        let mut s = Self {
            la: 0,
            dl: [vec![0.0; LIMIT_CAP], vec![0.0; LIMIT_CAP]],
            dpos: 0,
            win: vec![(0, 1.0); LIMIT_CAP],
            win_head: 0,
            win_len: 0,
            clock: 0,
            smooth: vec![1.0; LIMIT_CAP],
            idx: 0,
            sum: 0.0,
            held: 1.0,
            drive: f32::NAN,
            gr_db: 0.0,
        };
        s.reset();
        s
    }

    pub fn lookahead_for(sr: f32) -> usize {
        ((LIMIT_LOOKAHEAD_MS * 0.001 * sr).round() as usize).clamp(1, LIMIT_CAP - 1)
    }

    /// Delay of the output in samples at `sr`.
    pub fn latency(sr: f32) -> usize {
        Self::lookahead_for(sr) - 1
    }

    pub fn reset(&mut self) {
        self.dl[0].fill(0.0);
        self.dl[1].fill(0.0);
        self.win_head = 0;
        self.win_len = 0;
        self.clock = 0;
        self.smooth.fill(1.0);
        self.sum = self.la as f64;
        self.held = 1.0;
        self.idx = 0;
        self.drive = f32::NAN;
        self.gr_db = 0.0;
    }

    /// Minimum of the requests of the last `la` calls (NaN requests are skipped).
    fn window_min(&mut self, req: f32, la: usize) -> f32 {
        let cap = la.min(self.win.len());
        let t = self.clock;
        self.clock = t.wrapping_add(1);
        if cap == 0 {
            return req.min(1.0);
        }
        while self.win_len > 0 && self.win[self.win_head].0.saturating_add(la as u64) <= t {
            self.win_head = wrap(self.win_head + 1, cap);
            self.win_len -= 1;
        }
        if !req.is_nan() {
            while self.win_len > 0 && self.win[wrap(self.win_head + self.win_len - 1, cap)].1 >= req {
                self.win_len -= 1;
            }
            if self.win_len == cap {
                self.win_head = wrap(self.win_head + 1, cap);
                self.win_len -= 1;
            }
            self.win[wrap(self.win_head + self.win_len, cap)] = (t, req);
            self.win_len += 1;
        }
        if self.win_len > 0 {
            self.win[self.win_head].1.min(1.0)
        } else {
            1.0
        }
    }

    /// One stereo frame; `p` is the FX3 param block.
    #[inline]
    pub fn tick(&mut self, l: f32, r: f32, p: &[f32; FX3_LEN], sr: f32) -> (f32, f32) {
        let la = Self::lookahead_for(sr);
        if la != self.la {
            self.la = la;
            self.reset();
        }
        let target = db_to_gain(-p[X3_LIM + 1]);
        let k = 1.0 - ms_to_coeff(20.0, sr);
        self.drive = if self.drive.is_nan() { target } else { self.drive + (target - self.drive) * k };
        let ceil = db_to_gain(p[X3_LIM + 2]);
        let rel = ms_to_coeff(p[X3_LIM + 3], sr);
        let xl = if l.is_finite() { l * self.drive } else { 0.0 };
        let xr = if r.is_finite() { r * self.drive } else { 0.0 };
        self.dpos = wrap(self.dpos + 1, LIMIT_CAP);
        self.dl[0][self.dpos] = xl;
        self.dl[1][self.dpos] = xr;
        let peak = xl.abs().max(xr.abs());
        let req = if peak > ceil { ceil / peak } else { 1.0 };
        let hold = self.window_min(req, la);
        self.held = if hold < self.held { hold } else { hold + (self.held - hold) * rel };
        self.sum += f64::from(self.held) - f64::from(self.smooth[self.idx]);
        self.smooth[self.idx] = self.held;
        self.idx = wrap(self.idx + 1, la);
        if self.idx == 0 {
            self.sum = self.smooth[..la].iter().map(|&v| f64::from(v)).sum();
        }
        let g = ((self.sum / la as f64) as f32).clamp(0.0, 1.0);
        self.gr_db = -gain_to_db(g);
        let i = (self.dpos + LIMIT_CAP - (la - 1)) % LIMIT_CAP;
        ((self.dl[0][i] * g).clamp(-ceil, ceil), (self.dl[1][i] * g).clamp(-ceil, ceil))
    }
}

/// Downward expander / gate with hold.
#[derive(Clone, Copy, Debug, Default)]
pub struct Gate {
    env: f32,
    gr: f32,
    hold_left: usize,
    pub gr_db: f32,
}

impl Gate {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Gain reduction (dB >= 0) for one frame from the linked peak level.
    #[inline]
    pub fn gain_reduction(&mut self, level: f32, p: &[f32; FX3_LEN], sr: f32) -> f32 {
        let level = if level.is_finite() { level } else { 0.0 };
        self.env = level.max(self.env * ms_to_coeff(5.0, sr));
        let ldb = gain_to_db(self.env);
        let (thr, ratio, range) = (p[X3_GATE + 1], p[X3_GATE + 2], p[X3_GATE + 3]);
        let hold = (p[X3_GATE + 5] * 0.001 * sr) as usize;
        let mut target = if ldb < thr { ((thr - ldb) * (ratio - 1.0)).min(range) } else { 0.0 };
        if target <= 0.0 {
            self.hold_left = hold;
        } else if target > self.gr && self.hold_left > 0 {
            self.hold_left -= 1;
            target = self.gr;
        }
        let c = if target < self.gr { ms_to_coeff(p[X3_GATE + 4], sr) } else { ms_to_coeff(p[X3_GATE + 6], sr) };
        self.gr = target + (self.gr - target) * c;
        if !self.gr.is_finite() {
            self.gr = 0.0;
        }
        self.gr_db = self.gr;
        self.gr
    }

    #[inline]
    pub fn tick(&mut self, l: f32, r: f32, p: &[f32; FX3_LEN], sr: f32) -> (f32, f32) {
        let g = db_to_gain(-self.gain_reduction(l.abs().max(r.abs()), p, sr));
        (l * g, r * g)
    }
}

/// Dynamic-EQ de-esser: a high-passed sidechain detects sibilance and a high shelf at 0.8 x
/// `freq` dips by up to `range` dB while it exceeds the threshold; flat at rest.
#[derive(Clone, Copy, Debug)]
pub struct DeEsser {
    hp: [BqState; 2],
    hp_c: Bq,
    hp_key: (f32, f32),
    shelf: [BqState; 2],
    shelf_c: Bq,
    shelf_gr: f32,
    env: f32,
    count: u32,
    pub gr_db: f32,
}

impl Default for DeEsser {
    fn default() -> Self {
        Self {
            hp: [BqState::default(); 2],
            hp_c: Bq::IDENTITY,
            hp_key: (f32::NAN, f32::NAN),
            shelf: [BqState::default(); 2],
            shelf_c: Bq::IDENTITY,
            shelf_gr: 0.0,
            env: 0.0,
            count: 0,
            gr_db: 0.0,
        }
    }
}

const DEESS_CHUNK: u32 = 16;

impl DeEsser {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    fn set_shelf(&mut self, gr: f32, freq: f32, sr: f32) {
        self.shelf_gr = gr;
        self.shelf_c = if gr < 0.01 { Bq::IDENTITY } else { Bq::high_shelf(freq * 0.8, 0.8, -gr, sr) };
    }

    #[inline]
    pub fn tick(&mut self, l: f32, r: f32, p: &[f32; FX3_LEN], sr: f32) -> (f32, f32) {
        let freq = p[X3_DEESS + 1];
        if self.hp_key != (freq, sr) {
            self.hp_key = (freq, sr);
            self.hp_c = Bq::highpass(freq, FRAC_1_SQRT_2, sr);
            let gr = self.shelf_gr;
            self.set_shelf(gr, freq, sr);
        }
        let c = self.hp_c;
        let (hl, hr) = (self.hp[0].tick(&c, l), self.hp[1].tick(&c, r));
        let level = hl.abs().max(hr.abs());
        self.env = ballistic(self.env, level, ms_to_coeff(0.5, sr), ms_to_coeff(60.0, sr));
        if !self.env.is_finite() {
            self.env = 0.0;
        }
        self.count += 1;
        if self.count >= DEESS_CHUNK {
            self.count = 0;
            let gr = (gain_to_db(self.env) - p[X3_DEESS + 3]).clamp(0.0, p[X3_DEESS + 2]);
            self.gr_db = gr;
            if (gr - self.shelf_gr).abs() > 0.05 || (gr == 0.0 && self.shelf_gr != 0.0) {
                self.set_shelf(gr, freq, sr);
            }
        }
        let s = self.shelf_c;
        let (ol, or) = (self.shelf[0].tick(&s, l), self.shelf[1].tick(&s, r));
        if p[X3_DEESS + 4] >= 0.5 {
            (hl, hr)
        } else {
            (ol, or)
        }
    }
}

/// State of the three rack dynamics modules plus the compressor additions.
pub struct RackDynamics {
    pub limiter: Limiter,
    pub gate: Gate,
    pub deess: DeEsser,
    pub comp: CompExtra,
}

impl Default for RackDynamics {
    fn default() -> Self {
        Self::new()
    }
}

impl RackDynamics {
    pub fn new() -> Self {
        Self { limiter: Limiter::new(), gate: Gate::default(), deess: DeEsser::default(), comp: CompExtra::new() }
    }

    pub fn reset(&mut self) {
        self.limiter.reset();
        self.gate.reset();
        self.deess.reset();
        self.comp.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    /// The window minimum against a scan of the last `la` requests.
    #[test]
    fn window_min_matches_a_scan_of_the_last_requests() {
        let mut x = 0x2545_f491_4f6c_dd1du64;
        let mut next = move || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        for la in [1usize, 2, 3, 7, 64, 480] {
            let mut m = Limiter::new();
            m.la = la;
            m.reset();
            let mut ring = vec![1.0f32; la];
            let mut at = 0;
            for i in 0..6_000 {
                if i == 3_000 {
                    m.reset();
                    ring.iter_mut().for_each(|v| *v = 1.0);
                    at = 0;
                }
                let r = next();
                let req = match r % 16 {
                    0 => f32::NAN,
                    1 => 1.0,
                    2 => 0.25,
                    _ => (r >> 40) as f32 / (1u64 << 24) as f32 * 1.5,
                };
                ring[at] = req;
                at = (at + 1) % la;
                let want = ring.iter().copied().fold(1.0f32, f32::min);
                assert_eq!(m.window_min(req, la).to_bits(), want.to_bits(), "la {la}, sample {i}");
            }
        }
    }

    fn params() -> [f32; FX3_LEN] {
        defaults()
    }

    #[test]
    fn limiter_never_exceeds_the_ceiling_and_passes_quiet_audio() {
        let mut p = params();
        p[X3_LIM + 1] = -12.0;
        p[X3_LIM + 2] = -1.0;
        let ceil = db_to_gain(-1.0);
        let mut lim = Limiter::new();
        let mut worst = 0.0f32;
        for i in 0..48_000 {
            let x = 0.9 * (i as f32 * 0.031).sin() * if i % 9000 < 40 { 3.0 } else { 1.0 };
            let (l, r) = lim.tick(x, -x, &p, SR);
            worst = worst.max(l.abs()).max(r.abs());
        }
        assert!(worst <= ceil + 1e-6, "{worst}");
        assert!(lim.gr_db > 0.0);
        let mut lim = Limiter::new();
        let p = params();
        let la = Limiter::latency(SR);
        let x: Vec<f32> = (0..4000).map(|i| 0.1 * (i as f32 * 0.05).sin()).collect();
        let y: Vec<f32> = x.iter().map(|&v| lim.tick(v, v, &p, SR).0).collect();
        for i in la + 10..4000 {
            assert!((y[i] - x[i - la]).abs() < 1e-6, "{i}");
        }
    }

    #[test]
    fn soft_knee_is_continuous_and_hard_at_zero() {
        assert_eq!(compress_gr(-10.0, -20.0, 4.0, 0.0), 7.5);
        assert_eq!(compress_gr(-25.0, -20.0, 4.0, 0.0), 0.0);
        let k = 6.0;
        for l in [-23.0f32, -20.0, -17.0] {
            let a = compress_gr(l - 1e-3, -20.0, 4.0, k);
            let b = compress_gr(l + 1e-3, -20.0, 4.0, k);
            assert!((a - b).abs() < 1e-2);
        }
        assert!(compress_gr(-20.0, -20.0, 4.0, k) > 0.0);
    }

    #[test]
    fn gate_closes_after_hold_and_opens_on_signal() {
        let mut p = params();
        p[X3_GATE + 1] = -30.0;
        p[X3_GATE + 5] = 10.0;
        p[X3_GATE + 6] = 5.0;
        let mut g = Gate::default();
        for _ in 0..4800 {
            g.tick(0.5, 0.5, &p, SR);
        }
        assert!(g.gr_db < 0.01);
        let mut held = 0;
        for i in 0..4800 {
            let (l, _) = g.tick(0.001, 0.001, &p, SR);
            if (l - 0.001).abs() < 1e-6 {
                held = i;
            }
        }
        let hold = (0.010 * SR) as usize + ((0.5f32 / 10f32.powf(-1.5)).ln() * 0.005 * SR) as usize;
        assert!(held + 10 >= hold && held < hold + 480, "held {held}");
        assert!(g.gr_db > 60.0, "{}", g.gr_db);
    }

    #[test]
    fn deesser_dips_sibilance_and_leaves_lows() {
        let p = params();
        let level = |f: f32, amp: f32| {
            let mut d = DeEsser::default();
            let (mut e, mut dry) = (0.0f32, 0.0f32);
            for i in 0..48_000 {
                let x = amp * (TAU * f * i as f32 / SR).sin();
                let (y, _) = d.tick(x, x, &p, SR);
                if i > 24_000 {
                    e = e.max(y.abs());
                    dry = dry.max(x.abs());
                }
            }
            e / dry
        };
        assert!((level(200.0, 0.5) - 1.0).abs() < 0.02);
        assert!(level(8000.0, 0.5) < 0.6);
        assert!((level(8000.0, 0.001) - 1.0).abs() < 0.05);
    }

    #[test]
    fn comp_delay_and_detector() {
        let mut c = CompExtra::new();
        assert_eq!(c.delay(0.3, 0.2, 0.0, SR), (0.3, 0.2));
        let mut c = CompExtra::new();
        let n = (5.0 * 0.001 * SR).round() as usize;
        let mut out = Vec::new();
        for i in 0..n + 5 {
            out.push(c.delay(i as f32, 0.0, 5.0, SR).0);
        }
        assert_eq!(out[n + 3], 3.0);
        assert_eq!(c.detector(0.5, -0.7, 0.0, SR), 0.7);
        let mut c = CompExtra::new();
        let mut m = 0.0f32;
        for i in 0..48_000 {
            let x = 0.5 * (TAU * 30.0 * i as f32 / SR).sin();
            let d = c.detector(x, x, 300.0, SR);
            if i > 24_000 {
                m = m.max(d);
            }
        }
        assert!(m < 0.05, "{m}");
    }
}

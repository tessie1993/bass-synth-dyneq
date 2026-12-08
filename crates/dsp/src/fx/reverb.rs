//! Plate and hall algorithms of the rack reverb. The room type stays in the rack itself.

use super::delay_line::DelayLine;
use crate::math::flush_denormal;
use std::f32::consts::TAU;

pub const DECAY_MIN_S: f32 = 0.2;
pub const DECAY_MAX_S: f32 = 20.0;
const PRE_MAX_S: f32 = 1.0;
const LN_1000: f32 = 6.907_755;

/// Plate: a figure-eight tank of two halves, each a modulated allpass, a delay, a damping low pass,
/// a second allpass and a second delay, fed back into the other half. Lengths in samples at `PLATE_SR`.
const PLATE_SR: f32 = 29_761.0;
const PLATE_IN: [f32; 4] = [142.0, 379.0, 107.0, 277.0];
const PLATE_MOD_AP: [f32; 2] = [672.0, 908.0];
const PLATE_D1: [f32; 2] = [4453.0, 4217.0];
const PLATE_AP2: [f32; 2] = [1800.0, 2656.0];
const PLATE_D2: [f32; 2] = [3720.0, 3163.0];
const PLATE_LOOP: f32 = 21_589.0;
const PLATE_EXCURSION: f32 = 12.0;
const PLATE_SCALE_MAX: f32 = 1.5;

/// Hall: eight delay lines through an orthogonal (Hadamard) matrix, each with its own absorption
/// filter, four of them slowly modulated. Lengths in milliseconds at size scale 1.
const HALL_MS: [f32; 8] = [31.7, 37.1, 41.3, 47.9, 53.3, 59.9, 67.1, 73.7];
const HALL_IN_MS: [f32; 4] = [4.77, 3.59, 5.13, 3.27];
const HALL_SCALE_MAX: f32 = 1.8;
const HALL_MOD_S: f32 = 0.000_25;

/// Controls of one reverb sample: pre-delay ms, size 0..1, decay time in seconds, damping 0..1.
#[derive(Clone, Copy)]
pub struct SpaceIn {
    pub pre_ms: f32,
    pub size: f32,
    pub decay_s: f32,
    pub damp: f32,
}

#[inline(always)]
fn allpass(dl: &mut DelayLine, x: f32, len: f64, g: f32) -> f32 {
    let d = dl.read(len);
    let v = flush_denormal(x - g * d);
    dl.set(v);
    dl.advance();
    d + g * v
}

/// One-pole coefficient at `sr` with the time constant `c48` has per sample at 48 kHz.
fn rate_coeff(c48: f64, sr: f32) -> f64 {
    1.0 - (1.0 - c48).powf(48_000.0 / sr.max(1.0) as f64)
}

/// Moves `cur` towards `target` slowly enough that a size change bends pitch instead of clicking.
#[inline(always)]
fn glide(cur: &mut f32, target: f32, c: f32) -> f32 {
    if *cur <= 0.0 || (target - *cur).abs() < 1e-4 {
        *cur = target;
    } else {
        *cur += c * (target - *cur);
    }
    *cur
}

/// Output trim that keeps the steady loudness roughly level as decay and size move.
fn level_trim(decay_s: f32, scale: f32) -> f32 {
    (2.0 / decay_s * scale).sqrt().sqrt().clamp(0.5, 1.6)
}

fn line(len: f32, sr: f32, extra: f32) -> DelayLine {
    DelayLine::new((len * sr + extra).ceil() as usize + 8)
}

struct Plate {
    in_ap: [DelayLine; 4],
    mod_ap: [DelayLine; 2],
    d1: [DelayLine; 2],
    ap2: [DelayLine; 2],
    d2: [DelayLine; 2],
    lp: [f32; 2],
    phase: f32,
    scale: f32,
    glide_c: f32,
    key: (f32, f32),
    g: f32,
    amp: f32,
}

impl Plate {
    fn new(sr: f32) -> Self {
        let k = sr / PLATE_SR;
        let big = |n: f32| line(n / PLATE_SR * PLATE_SCALE_MAX, sr, PLATE_EXCURSION * k);
        let small = |n: f32| line(n / PLATE_SR, sr, 0.0);
        Self {
            in_ap: [
                small(PLATE_IN[0]),
                small(PLATE_IN[1]),
                small(PLATE_IN[2]),
                small(PLATE_IN[3]),
            ],
            mod_ap: [big(PLATE_MOD_AP[0]), big(PLATE_MOD_AP[1])],
            d1: [big(PLATE_D1[0]), big(PLATE_D1[1])],
            ap2: [big(PLATE_AP2[0]), big(PLATE_AP2[1])],
            d2: [big(PLATE_D2[0]), big(PLATE_D2[1])],
            lp: [0.0; 2],
            phase: 0.0,
            scale: 0.0,
            glide_c: rate_coeff(0.0005, sr) as f32,
            key: (0.0, 0.0),
            g: 0.0,
            amp: 0.0,
        }
    }

    fn clear(&mut self) {
        for d in self.in_ap.iter_mut() {
            d.clear();
        }
        for h in 0..2 {
            self.mod_ap[h].clear();
            self.d1[h].clear();
            self.ap2[h].clear();
            self.d2[h].clear();
        }
        self.lp = [0.0; 2];
        self.scale = 0.0;
    }

    #[inline(always)]
    fn process(&mut self, l: f32, r: f32, c: &SpaceIn, sr: f32) -> (f32, f32) {
        let k = sr / PLATE_SR;
        let s = glide(&mut self.scale, 0.5 + c.size.clamp(0.0, 1.0), self.glide_c);
        if (s, c.decay_s) != self.key {
            self.key = (s, c.decay_s);
            self.g = (-LN_1000 * PLATE_LOOP / PLATE_SR * s / (4.0 * c.decay_s)).exp();
            self.amp = 0.6 * level_trim(c.decay_s, s);
        }
        let g = self.g;
        let damp = c.damp.clamp(0.0, 1.0) * 0.85;
        self.phase = (self.phase + 0.8 / sr).fract();
        let (sn, cs) = (TAU * self.phase).sin_cos();
        let lfo = [sn, cs];
        let exc = PLATE_EXCURSION * k;
        let kf = k as f64;
        let ks = (k * s) as f64;

        let t = allpass(&mut self.in_ap[0], l * 0.27, PLATE_IN[0] as f64 * kf, 0.75);
        let xl = allpass(&mut self.in_ap[1], t, PLATE_IN[1] as f64 * kf, 0.625);
        let t = allpass(&mut self.in_ap[2], r * 0.27, PLATE_IN[2] as f64 * kf, 0.75);
        let xr = allpass(&mut self.in_ap[3], t, PLATE_IN[3] as f64 * kf, 0.625);
        let x = [xl, xr];
        let cross = [
            self.d2[1].read(PLATE_D2[1] as f64 * ks),
            self.d2[0].read(PLATE_D2[0] as f64 * ks),
        ];
        for h in 0..2 {
            let t = x[h] + g * cross[h];
            let len = PLATE_MOD_AP[h] as f64 * ks + (exc * lfo[h]) as f64;
            let t = allpass(&mut self.mod_ap[h], t, len, -0.7);
            let d = self.d1[h].read(PLATE_D1[h] as f64 * ks);
            self.d1[h].set(t);
            self.d1[h].advance();
            self.lp[h] = flush_denormal(d + damp * (self.lp[h] - d));
            let t = allpass(&mut self.ap2[h], self.lp[h] * g, PLATE_AP2[h] as f64 * ks, 0.5);
            self.d2[h].set(t);
            self.d2[h].advance();
        }
        let tap = |dl: &DelayLine, n: f32| dl.at(((n as f64 * ks) as usize).max(1));
        let yl = tap(&self.d1[1], 266.0) + tap(&self.d1[1], 2974.0) - tap(&self.ap2[1], 1913.0)
            + tap(&self.d2[1], 1996.0)
            - tap(&self.d1[0], 1990.0)
            - tap(&self.ap2[0], 187.0)
            - tap(&self.d2[0], 1066.0);
        let yr = tap(&self.d1[0], 353.0) + tap(&self.d1[0], 3627.0) - tap(&self.ap2[0], 1228.0)
            + tap(&self.d2[0], 2673.0)
            - tap(&self.d1[1], 2111.0)
            - tap(&self.ap2[1], 335.0)
            - tap(&self.d2[1], 121.0);
        (yl * self.amp, yr * self.amp)
    }
}

struct Hall {
    in_ap: [DelayLine; 4],
    lines: [DelayLine; 8],
    lp: [f32; 8],
    phase: [f32; 2],
    scale: f32,
    glide_c: f32,
    key: (f32, f32, f32),
    g: [f32; 8],
    pole: [f32; 8],
    amp: f32,
}

impl Hall {
    fn new(sr: f32) -> Self {
        let ap = |i: usize| line(HALL_IN_MS[i] * 0.001, sr, 0.0);
        let dl = |i: usize| line(HALL_MS[i] * 0.001 * HALL_SCALE_MAX + HALL_MOD_S, sr, 0.0);
        Self {
            in_ap: [ap(0), ap(1), ap(2), ap(3)],
            lines: [dl(0), dl(1), dl(2), dl(3), dl(4), dl(5), dl(6), dl(7)],
            lp: [0.0; 8],
            phase: [0.0, 0.3],
            scale: 0.0,
            glide_c: rate_coeff(0.0005, sr) as f32,
            key: (0.0, 0.0, 0.0),
            g: [0.0; 8],
            pole: [0.0; 8],
            amp: 0.0,
        }
    }

    fn clear(&mut self) {
        for d in self.in_ap.iter_mut() {
            d.clear();
        }
        for d in self.lines.iter_mut() {
            d.clear();
        }
        self.lp = [0.0; 8];
        self.scale = 0.0;
    }

    #[inline(always)]
    fn process(&mut self, l: f32, r: f32, c: &SpaceIn, sr: f32) -> (f32, f32) {
        let s = glide(&mut self.scale, 0.4 + 1.4 * c.size.clamp(0.0, 1.0), self.glide_c);
        let damp = c.damp.clamp(0.0, 1.0);
        if (s, c.decay_s, damp) != self.key {
            self.key = (s, c.decay_s, damp);
            // Decay at the top of the band as a fraction of the set decay time.
            let hf = 0.03 + 0.8 * (1.0 - damp) * (1.0 - damp);
            for i in 0..8 {
                let pass = LN_1000 * HALL_MS[i] * 0.001 * s / c.decay_s;
                self.g[i] = (-pass).exp();
                let ratio = (pass - pass / hf).exp();
                self.pole[i] = ((1.0 - ratio) / (1.0 + ratio)).min(0.98);
            }
            self.amp = 0.35 * level_trim(c.decay_s, s);
        }
        self.phase[0] = (self.phase[0] + 0.37 / sr).fract();
        self.phase[1] = (self.phase[1] + 0.61 / sr).fract();
        let (s0, c0) = (TAU * self.phase[0]).sin_cos();
        let (s1, c1) = (TAU * self.phase[1]).sin_cos();
        let depth = HALL_MOD_S * sr;
        let wob = [s0, 0.0, 0.0, c0, 0.0, s1, c1, 0.0];
        let ms = 0.001 * sr;

        let t = allpass(&mut self.in_ap[0], l * 0.25, (HALL_IN_MS[0] * ms) as f64, 0.6);
        let xl = allpass(&mut self.in_ap[1], t, (HALL_IN_MS[1] * ms) as f64, 0.6);
        let t = allpass(&mut self.in_ap[2], r * 0.25, (HALL_IN_MS[2] * ms) as f64, 0.6);
        let xr = allpass(&mut self.in_ap[3], t, (HALL_IN_MS[3] * ms) as f64, 0.6);

        let mut v = [0.0f32; 8];
        for i in 0..8 {
            let len = (HALL_MS[i] * ms * s) as f64 + (depth * wob[i]) as f64;
            let d = self.lines[i].read(len);
            self.lp[i] = flush_denormal(d + self.pole[i] * (self.lp[i] - d));
            v[i] = self.lp[i] * self.g[i];
        }
        let yl = v[0] - v[2] + v[4] - v[6];
        let yr = v[1] - v[3] + v[5] - v[7];
        let mut h = 1;
        while h < 8 {
            let mut i = 0;
            while i < 8 {
                for j in i..i + h {
                    let (a, b) = (v[j], v[j + h]);
                    v[j] = a + b;
                    v[j + h] = a - b;
                }
                i += 2 * h;
            }
            h *= 2;
        }
        const NORM: f32 = 0.353_553_4;
        const SIGN: [f32; 8] = [1.0, 1.0, -1.0, -1.0, 1.0, 1.0, -1.0, -1.0];
        for i in 0..8 {
            let x = if i % 2 == 0 { xl } else { xr };
            self.lines[i].set(v[i] * NORM + x * SIGN[i]);
            self.lines[i].advance();
        }
        (yl * self.amp, yr * self.amp)
    }
}

/// The plate and hall reverbs behind one stereo pre-delay. Returns the wet signal only.
pub struct SpaceReverb {
    sr: f32,
    pre: [DelayLine; 2],
    pre_cur: f64,
    pre_c: f64,
    plate: Plate,
    hall: Hall,
    was_hall: Option<bool>,
}

impl SpaceReverb {
    /// Allocates every buffer for sample rate `sr`.
    pub fn new(sr: f32) -> Self {
        Self {
            sr,
            pre: [
                DelayLine::for_seconds(PRE_MAX_S, sr),
                DelayLine::for_seconds(PRE_MAX_S, sr),
            ],
            pre_cur: 0.0,
            pre_c: rate_coeff(0.001, sr),
            plate: Plate::new(sr),
            hall: Hall::new(sr),
            was_hall: None,
        }
    }

    pub fn clear(&mut self) {
        self.pre[0].clear();
        self.pre[1].clear();
        self.pre_cur = 0.0;
        self.plate.clear();
        self.hall.clear();
        self.was_hall = None;
    }

    #[inline(always)]
    pub fn process(&mut self, hall: bool, l: f32, r: f32, c: &SpaceIn) -> (f32, f32) {
        let mut c = *c;
        c.decay_s = c.decay_s.clamp(DECAY_MIN_S, DECAY_MAX_S);
        if self.was_hall.is_some_and(|w| w != hall) {
            if hall {
                self.hall.clear();
            } else {
                self.plate.clear();
            }
        }
        self.was_hall = Some(hall);
        self.pre[0].set(l);
        self.pre[1].set(r);
        let target = (c.pre_ms.max(0.0) * 0.001 * self.sr) as f64;
        self.pre_cur = if self.pre_cur < 1.0 {
            target
        } else {
            self.pre_cur + self.pre_c * (target - self.pre_cur)
        };
        let (pl, pr) = (self.pre[0].read(self.pre_cur), self.pre[1].read(self.pre_cur));
        self.pre[0].advance();
        self.pre[1].advance();
        if hall {
            self.hall.process(pl, pr, &c, self.sr)
        } else {
            self.plate.process(pl, pr, &c, self.sr)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    fn ctl(size: f32, decay_s: f32, damp: f32) -> SpaceIn {
        SpaceIn {
            pre_ms: 0.0,
            size,
            decay_s,
            damp,
        }
    }

    fn noise(seed: &mut u32) -> f32 {
        *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (*seed >> 8) as f32 / (1u32 << 23) as f32 - 1.0
    }

    fn impulse(hall: bool, c: &SpaceIn, n: usize) -> Vec<(f32, f32)> {
        let mut rv = SpaceReverb::new(SR);
        (0..n)
            .map(|i| {
                let x = if i == 0 { 1.0 } else { 0.0 };
                rv.process(hall, x, x, c)
            })
            .collect()
    }

    /// Decay time from the backward-integrated energy of the response below 1 kHz, read between
    /// -5 and -35 dB and extended to 60 dB.
    fn t60(ir: &[(f32, f32)]) -> f32 {
        let c = 1.0 - (-TAU * 1000.0 / SR).exp();
        let (mut zl, mut zr) = (0.0f32, 0.0f32);
        let e: Vec<f64> = ir
            .iter()
            .map(|&(l, r)| {
                zl += c * (l - zl);
                zr += c * (r - zr);
                (zl * zl + zr * zr) as f64
            })
            .collect();
        let total: f64 = e.iter().sum();
        let (mut acc, mut t5, mut t35) = (total, None, None);
        for (i, v) in e.iter().enumerate() {
            let db = 10.0 * (acc / total).max(1e-30).log10();
            if db <= -5.0 && t5.is_none() {
                t5 = Some(i);
            }
            if db <= -35.0 && t35.is_none() {
                t35 = Some(i);
            }
            acc -= v;
        }
        2.0 * (t35.unwrap() - t5.unwrap()) as f32 / SR
    }

    #[test]
    fn decay_time_follows_the_setting() {
        for (hall, lo, hi) in [(true, 0.75, 1.25), (false, 0.6, 1.4)] {
            let short = t60(&impulse(hall, &ctl(0.5, 1.0, 0.0), 2 * SR as usize));
            let long = t60(&impulse(hall, &ctl(0.5, 3.0, 0.0), 5 * SR as usize));
            assert!(
                short > lo && short < hi,
                "hall {hall}: 1 s setting measured {short:.2} s"
            );
            assert!(
                long > 3.0 * lo && long < 3.0 * hi,
                "hall {hall}: 3 s setting measured {long:.2} s"
            );
            assert!(long > 2.0 * short, "hall {hall}: {short:.2} s then {long:.2} s");
        }
    }

    #[test]
    fn damping_shortens_the_top_of_the_band() {
        let bright = |ir: &[(f32, f32)]| -> f64 {
            let mut prev = 0.0f32;
            ir[SR as usize / 2..]
                .iter()
                .map(|&(l, _)| {
                    let d = l - prev;
                    prev = l;
                    (d * d) as f64
                })
                .sum()
        };
        for hall in [true, false] {
            let open = impulse(hall, &ctl(0.5, 3.0, 0.0), SR as usize);
            let damped = impulse(hall, &ctl(0.5, 3.0, 0.9), SR as usize);
            assert!(bright(&damped) < 0.1 * bright(&open), "hall {hall}");
        }
    }

    #[test]
    fn size_scales_the_delay_lengths() {
        let first = |hall: bool, size: f32| {
            impulse(hall, &ctl(size, 2.0, 0.2), SR as usize / 2)
                .iter()
                .position(|&(l, r)| l.abs() > 1e-4 || r.abs() > 1e-4)
                .unwrap()
        };
        for hall in [true, false] {
            let (small, large) = (first(hall, 0.0), first(hall, 1.0));
            assert!(
                large as f32 > 2.0 * small as f32,
                "hall {hall}: {small} then {large} samples"
            );
        }
    }

    #[test]
    fn mono_input_comes_out_decorrelated_and_stereo_input_keeps_its_side() {
        for hall in [true, false] {
            let mut rv = SpaceReverb::new(SR);
            let c = ctl(0.5, 2.0, 0.3);
            let mut seed = 7u32;
            let (mut ll, mut rr, mut lr) = (0.0f64, 0.0f64, 0.0f64);
            for i in 0..2 * SR as usize {
                let x = noise(&mut seed) * 0.5;
                let (l, r) = rv.process(hall, x, x, &c);
                if i > SR as usize / 2 {
                    ll += (l * l) as f64;
                    rr += (r * r) as f64;
                    lr += (l * r) as f64;
                }
            }
            let corr = lr / (ll * rr).sqrt();
            assert!(corr.abs() < 0.35, "hall {hall}: correlation {corr:.2}");
            let balance = 10.0 * (ll / rr).log10();
            assert!(balance.abs() < 3.0, "hall {hall}: {balance:.1} dB between the sides");

            let left_only: Vec<(f32, f32)> = {
                let mut rv = SpaceReverb::new(SR);
                (0..SR as usize / 10)
                    .map(|i| rv.process(hall, if i == 0 { 1.0 } else { 0.0 }, 0.0, &c))
                    .collect()
            };
            let right_only: Vec<(f32, f32)> = {
                let mut rv = SpaceReverb::new(SR);
                (0..SR as usize / 10)
                    .map(|i| rv.process(hall, 0.0, if i == 0 { 1.0 } else { 0.0 }, &c))
                    .collect()
            };
            let differ = left_only
                .iter()
                .zip(&right_only)
                .any(|(a, b)| (a.0 - b.0).abs() > 1e-4 || (a.1 - b.1).abs() > 1e-4);
            assert!(differ, "hall {hall}: the two inputs give the same response");
        }
    }

    #[test]
    fn full_level_noise_stays_bounded_and_the_tail_ends_at_zero() {
        for hall in [true, false] {
            let mut rv = SpaceReverb::new(SR);
            let c = ctl(1.0, DECAY_MAX_S, 0.0);
            let mut seed = 99u32;
            let (mut peak, mut sum, mut sq) = (0.0f32, 0.0f64, 0.0f64);
            let n = 5 * SR as usize;
            for _ in 0..n {
                let (l, r) = rv.process(hall, noise(&mut seed), noise(&mut seed), &c);
                assert!(l.is_finite() && r.is_finite());
                peak = peak.max(l.abs()).max(r.abs());
                sum += l as f64;
                sq += (l * l) as f64;
            }
            assert!(peak < 30.0, "hall {hall}: peak {peak}");
            let (mean, rms) = (sum / n as f64, (sq / n as f64).sqrt());
            assert!(mean.abs() < 0.25 * rms, "hall {hall}: mean {mean} against rms {rms}");

            let mut rv = SpaceReverb::new(SR);
            let c = ctl(0.5, 0.5, 0.5);
            let mut last = 0.0f32;
            for i in 0..4 * SR as usize {
                let x = if i < SR as usize { noise(&mut seed) } else { 0.0 };
                let (l, r) = rv.process(hall, x, x, &c);
                if i > 7 * SR as usize / 2 {
                    last = last.max(l.abs()).max(r.abs());
                }
            }
            assert!(last < 1e-4, "hall {hall}: {last} left 2.5 s after the input stopped");
        }
    }

    #[test]
    fn size_and_pre_delay_glide_in_the_same_time_at_any_rate() {
        let progress = |sr: f32| {
            let mut v = SpaceReverb::new(sr);
            let mut c = ctl(0.0, 1.0, 0.2);
            c.pre_ms = 10.0;
            v.process(false, 0.0, 0.0, &c);
            c.pre_ms = 110.0;
            c.size = 1.0;
            for _ in 0..(sr * 0.05) as usize {
                v.process(false, 0.0, 0.0, &c);
            }
            let pre = (v.pre_cur / (0.001 * sr as f64) - 10.0) / 100.0;
            (pre as f32, v.plate.scale - 0.5)
        };
        let (a, b) = (progress(48_000.0), progress(96_000.0));
        assert!(a.0 > 0.5 && a.1 > 0.5, "{a:?}");
        assert!((a.0 - b.0).abs() < 2e-3 && (a.1 - b.1).abs() < 2e-3, "{a:?} {b:?}");
    }

    #[test]
    fn pre_delay_moves_the_onset() {
        let mut c = ctl(0.0, 1.0, 0.2);
        let onset = |c: &SpaceIn| {
            impulse(true, c, SR as usize / 2)
                .iter()
                .position(|&(l, r)| l.abs() > 1e-4 || r.abs() > 1e-4)
                .unwrap() as i64
        };
        let base = onset(&c);
        c.pre_ms = 100.0;
        let moved = onset(&c) - base;
        assert!((moved - 4800).abs() <= 3, "{moved}");
    }
}

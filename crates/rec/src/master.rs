use crate::db_to_gain;
use crate::limiter::Limiter;
use crate::meter::Meter;
use bass_synth_dsp::dynamic_eq::filters::{design_biquad, BiquadCoeffs, BiquadState, EqFilterType};

pub const P_EQ_ON: u32 = 0;
pub const P_HP_ON: u32 = 1;
pub const P_HP_FREQ: u32 = 2;
pub const P_LOW_FREQ: u32 = 3;
pub const P_LOW_GAIN: u32 = 4;
pub const P_MID1_FREQ: u32 = 5;
pub const P_MID1_GAIN: u32 = 6;
pub const P_MID1_Q: u32 = 7;
pub const P_MID2_FREQ: u32 = 8;
pub const P_MID2_GAIN: u32 = 9;
pub const P_MID2_Q: u32 = 10;
pub const P_HIGH_FREQ: u32 = 11;
pub const P_HIGH_GAIN: u32 = 12;
pub const P_COMP_ON: u32 = 13;
pub const P_COMP_THRESHOLD: u32 = 14;
pub const P_COMP_RATIO: u32 = 15;
pub const P_COMP_KNEE: u32 = 16;
pub const P_COMP_ATTACK: u32 = 17;
pub const P_COMP_RELEASE: u32 = 18;
pub const P_COMP_MAKEUP: u32 = 19;
pub const P_LEVEL: u32 = 20;
pub const P_LIMITER_ON: u32 = 21;
pub const P_LIMITER_CEILING: u32 = 22;
pub const P_LIMITER_RELEASE: u32 = 23;
pub const MASTER_PARAM_COUNT: usize = 24;

/// Master parameters: (id, name, min, max, default); the index is the id. Switches are 0 / 1,
/// frequencies Hz, gains and levels dB, times ms.
pub const MASTER_PARAMS: &[(u32, &str, f32, f32, f32)] = &[
    (P_EQ_ON, "EQ", 0.0, 1.0, 1.0),
    (P_HP_ON, "HP", 0.0, 1.0, 0.0),
    (P_HP_FREQ, "HP freq", 20.0, 200.0, 30.0),
    (P_LOW_FREQ, "Low freq", 40.0, 400.0, 100.0),
    (P_LOW_GAIN, "Low gain", -12.0, 12.0, 0.0),
    (P_MID1_FREQ, "Mid 1 freq", 100.0, 4_000.0, 500.0),
    (P_MID1_GAIN, "Mid 1 gain", -12.0, 12.0, 0.0),
    (P_MID1_Q, "Mid 1 Q", 0.3, 8.0, 1.0),
    (P_MID2_FREQ, "Mid 2 freq", 400.0, 12_000.0, 2_500.0),
    (P_MID2_GAIN, "Mid 2 gain", -12.0, 12.0, 0.0),
    (P_MID2_Q, "Mid 2 Q", 0.3, 8.0, 1.0),
    (P_HIGH_FREQ, "High freq", 2_000.0, 16_000.0, 8_000.0),
    (P_HIGH_GAIN, "High gain", -12.0, 12.0, 0.0),
    (P_COMP_ON, "Comp", 0.0, 1.0, 0.0),
    (P_COMP_THRESHOLD, "Threshold", -40.0, 0.0, -18.0),
    (P_COMP_RATIO, "Ratio", 1.0, 20.0, 3.0),
    (P_COMP_KNEE, "Knee", 0.0, 12.0, 6.0),
    (P_COMP_ATTACK, "Attack", 0.1, 100.0, 10.0),
    (P_COMP_RELEASE, "Release", 20.0, 1_000.0, 120.0),
    (P_COMP_MAKEUP, "Makeup", 0.0, 18.0, 0.0),
    (P_LEVEL, "Level", -24.0, 18.0, 0.0),
    (P_LIMITER_ON, "Limiter", 0.0, 1.0, 1.0),
    (P_LIMITER_CEILING, "Ceiling", -6.0, -0.1, -1.0),
    (P_LIMITER_RELEASE, "Limiter release", 20.0, 500.0, 120.0),
];

const SWITCHES: [u32; 4] = [P_EQ_ON, P_HP_ON, P_COMP_ON, P_LIMITER_ON];

pub const EQ_BANDS: usize = 5;
pub const SHELF_Q: f32 = std::f32::consts::FRAC_1_SQRT_2;
/// EQ parameters move every EQ_TICK samples, counted from the start of the stream.
const EQ_TICK: usize = 16;
const HP_FADE_STEP: f32 = 1.0 / 256.0;
const SMOOTH_SECONDS: f64 = 0.02;

/// One-pole step of a smoothed value that lands exactly on its target once within `eps`.
fn approach(cur: &mut f32, target: f32, k: f32, eps: f32) -> bool {
    if *cur == target {
        return false;
    }
    let next = *cur + (target - *cur) * k;
    *cur = if (target - next).abs() < eps { target } else { next };
    true
}

fn smoothing_coef(samples_per_step: usize, seconds: f64, rate: f32) -> f32 {
    (1.0 - (-(samples_per_step as f64) / (seconds * rate as f64)).exp()) as f32
}

#[derive(Clone, Copy, Debug)]
struct Band {
    kind: EqFilterType,
    freq: f32,
    gain: f32,
    q: f32,
    lf_target: f32,
    lq_target: f32,
    lf: f32,
    lq: f32,
    g: f32,
    coeffs: BiquadCoeffs,
    st: [BiquadState; 2],
    active: bool,
}

impl Band {
    fn new(kind: EqFilterType, freq: f32, q: f32) -> Band {
        let mut b = Band {
            kind,
            freq,
            gain: 0.0,
            q,
            lf_target: 0.0,
            lq_target: 0.0,
            lf: 0.0,
            lq: 0.0,
            g: 0.0,
            coeffs: BiquadCoeffs::bypass(),
            st: [BiquadState::default(); 2],
            active: false,
        };
        b.set(freq, 0.0, q);
        b.lf = b.lf_target;
        b.lq = b.lq_target;
        b
    }

    fn set(&mut self, freq: f32, gain: f32, q: f32) {
        self.freq = freq.max(1.0);
        self.gain = gain;
        self.q = q.max(0.01);
        self.lf_target = self.freq.log2();
        self.lq_target = self.q.log2();
    }

    fn design(&self, rate: f32) -> BiquadCoeffs {
        design_biquad(self.kind, self.lf.exp2(), self.lq.exp2(), self.g, rate)
    }
}

/// Five-band minimum-phase EQ: high-pass (12 dB/oct, switchable), low shelf, two peaks, high shelf.
/// Bands at 0 dB and a switched-off high-pass are skipped, so a flat EQ is bit-transparent.
#[derive(Clone, Debug)]
pub struct Eq {
    rate: f32,
    on: bool,
    hp_on: bool,
    bands: [Band; EQ_BANDS],
    hp_mix: f32,
    k: f32,
    phase: usize,
}

impl Eq {
    pub fn new(rate: f32) -> Self {
        let rate = rate.max(1_000.0);
        let mut eq = Eq {
            rate,
            on: true,
            hp_on: false,
            bands: [
                Band::new(EqFilterType::HighPass, 30.0, SHELF_Q),
                Band::new(EqFilterType::LowShelf, 100.0, SHELF_Q),
                Band::new(EqFilterType::Peak, 500.0, 1.0),
                Band::new(EqFilterType::Peak, 2_500.0, 1.0),
                Band::new(EqFilterType::HighShelf, 8_000.0, SHELF_Q),
            ],
            hp_mix: 0.0,
            k: smoothing_coef(EQ_TICK, SMOOTH_SECONDS, rate),
            phase: 0,
        };
        eq.snap();
        eq
    }

    pub fn set_on(&mut self, on: bool) {
        self.on = on;
    }

    pub fn set_hp(&mut self, on: bool, freq: f32) {
        self.hp_on = on;
        self.bands[0].set(freq, 0.0, SHELF_Q);
    }

    /// Bands 1..=4: low shelf, mid 1, mid 2, high shelf. Shelves ignore `q` above 0.707.
    pub fn set_band(&mut self, band: usize, freq: f32, gain: f32, q: f32) {
        if band == 0 {
            return;
        }
        if let Some(b) = self.bands.get_mut(band) {
            b.set(freq, gain, q);
        }
    }

    fn hp_target(&self) -> f32 {
        if self.on && self.hp_on {
            1.0
        } else {
            0.0
        }
    }

    /// Jumps every smoothed value to its target and clears the filter states.
    pub fn snap(&mut self) {
        self.hp_mix = self.hp_target();
        let (on, rate) = (self.on, self.rate);
        for (i, b) in self.bands.iter_mut().enumerate() {
            b.lf = b.lf_target;
            b.lq = b.lq_target;
            b.g = if i > 0 && on { b.gain } else { 0.0 };
            b.active = i > 0 && b.g != 0.0;
            b.st = [BiquadState::default(); 2];
            b.coeffs = b.design(rate);
        }
    }

    pub fn reset(&mut self) {
        self.snap();
        self.phase = 0;
    }

    fn update(&mut self) {
        let (on, rate, k) = (self.on, self.rate, self.k);
        for (i, b) in self.bands.iter_mut().enumerate() {
            let tg = if i > 0 && on { b.gain } else { 0.0 };
            let mut changed = approach(&mut b.lf, b.lf_target, k, 1e-4);
            changed |= approach(&mut b.lq, b.lq_target, k, 1e-4);
            changed |= approach(&mut b.g, tg, k, 1e-3);
            if i > 0 {
                let active = b.g != 0.0 || tg != 0.0;
                if active && !b.active {
                    b.st = [BiquadState::default(); 2];
                    changed = true;
                }
                b.active = active;
            }
            if changed {
                b.coeffs = b.design(rate);
            }
        }
    }

    pub fn tick(&mut self, l: f32, r: f32) -> (f32, f32) {
        if self.phase == 0 {
            self.update();
        }
        self.phase = (self.phase + 1) % EQ_TICK;
        let (mut l, mut r) = (l, r);
        let hp_target = self.hp_target();
        if self.hp_mix > 0.0 || hp_target > 0.0 {
            if self.hp_mix == 0.0 {
                self.bands[0].st = [BiquadState::default(); 2];
            }
            if self.hp_mix < hp_target {
                self.hp_mix = (self.hp_mix + HP_FADE_STEP).min(1.0);
            } else if self.hp_mix > hp_target {
                self.hp_mix = (self.hp_mix - HP_FADE_STEP).max(0.0);
            }
            let b = &mut self.bands[0];
            let c = b.coeffs;
            let hl = b.st[0].process(l, &c);
            let hr = b.st[1].process(r, &c);
            if self.hp_mix >= 1.0 {
                l = hl;
                r = hr;
            } else {
                l += (hl - l) * self.hp_mix;
                r += (hr - r) * self.hp_mix;
            }
        }
        for b in self.bands[1..].iter_mut() {
            if b.active {
                let c = b.coeffs;
                l = b.st[0].process(l, &c);
                r = b.st[1].process(r, &c);
            }
        }
        (l, r)
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        for (a, b) in l.iter_mut().zip(r.iter_mut()) {
            let (x, y) = self.tick(*a, *b);
            *a = x;
            *b = y;
        }
    }

    /// Magnitude response in dB at `freq` of the target settings (what the curve should draw).
    pub fn response_db(&self, freq: f32) -> f32 {
        let mut db = 0.0;
        for (i, b) in self.bands.iter().enumerate() {
            let band_on = if i == 0 { self.hp_on } else { b.gain != 0.0 };
            if self.on && band_on {
                let c = design_biquad(b.kind, b.freq, b.q, b.gain, self.rate);
                db += 10.0 * c.mag_sq(freq, self.rate).max(1e-30).log10();
            }
        }
        db
    }
}

/// Gain change in dB (0 or negative) of the soft-knee static curve at `level_db`.
pub fn static_gain_db(level_db: f32, threshold_db: f32, ratio: f32, knee_db: f32) -> f32 {
    let over = level_db - threshold_db;
    let slope = 1.0 / ratio.max(1.0) - 1.0;
    if knee_db > 0.0 && 2.0 * over.abs() <= knee_db {
        let t = over + 0.5 * knee_db;
        slope * t * t / (2.0 * knee_db)
    } else if over > 0.0 {
        slope * over
    } else {
        0.0
    }
}

/// The gain is computed every COMP_GRID samples on a grid counted from the stream start, and
/// interpolated linearly in between.
pub const COMP_GRID: usize = 8;
/// Fixed time constant of the RMS part of the detector; it keeps low notes from being tracked
/// cycle by cycle when the release is short.
const COMP_RMS_SECONDS: f64 = 0.02;

/// Feed-forward, stereo-linked, log-domain compressor with a soft knee. The detector level is the
/// larger of the peak envelope and the RMS scaled by sqrt 2, so a sine reads its peak level either
/// way; attack and release smooth the gain change in dB.
#[derive(Clone, Debug)]
pub struct Compressor {
    rate: f32,
    on: bool,
    active: bool,
    threshold: f32,
    ratio: f32,
    knee: f32,
    makeup: f32,
    thr_s: f32,
    ratio_s: f32,
    knee_s: f32,
    makeup_s: f32,
    att_k: f32,
    rel_k: f32,
    peak_rel: f32,
    rms_k: f32,
    smooth_k: f32,
    peak: f32,
    ms: f32,
    env_db: f32,
    g_from: f32,
    g_to: f32,
    phase: usize,
    max_gr: f32,
}

impl Compressor {
    pub fn new(rate: f32) -> Self {
        let rate = rate.max(1_000.0);
        let mut c = Compressor {
            rate,
            on: false,
            active: false,
            threshold: -18.0,
            ratio: 3.0,
            knee: 6.0,
            makeup: 0.0,
            thr_s: -18.0,
            ratio_s: 3.0,
            knee_s: 6.0,
            makeup_s: 0.0,
            att_k: 1.0,
            rel_k: 1.0,
            peak_rel: 0.0,
            rms_k: (1.0 - (-1.0 / (COMP_RMS_SECONDS * rate as f64)).exp()) as f32,
            smooth_k: smoothing_coef(COMP_GRID, SMOOTH_SECONDS, rate),
            peak: 0.0,
            ms: 0.0,
            env_db: 0.0,
            g_from: 1.0,
            g_to: 1.0,
            phase: 0,
            max_gr: 0.0,
        };
        c.set_attack_ms(10.0);
        c.set_release_ms(120.0);
        c
    }

    pub fn set_on(&mut self, on: bool) {
        self.on = on;
    }

    pub fn set_threshold_db(&mut self, db: f32) {
        self.threshold = db;
    }

    pub fn set_ratio(&mut self, ratio: f32) {
        self.ratio = ratio.max(1.0);
    }

    pub fn set_knee_db(&mut self, db: f32) {
        self.knee = db.max(0.0);
    }

    pub fn set_makeup_db(&mut self, db: f32) {
        self.makeup = db;
    }

    pub fn set_attack_ms(&mut self, ms: f32) {
        self.att_k = smoothing_coef(COMP_GRID, ms.max(0.01) as f64 * 0.001, self.rate);
    }

    pub fn set_release_ms(&mut self, ms: f32) {
        let s = ms.max(1.0) as f64 * 0.001;
        self.rel_k = smoothing_coef(COMP_GRID, s, self.rate);
        self.peak_rel = (-1.0 / (s * self.rate as f64)).exp() as f32;
    }

    /// Jumps the smoothed settings to their targets.
    pub fn snap(&mut self) {
        self.thr_s = self.threshold;
        self.ratio_s = self.ratio;
        self.knee_s = self.knee;
        self.makeup_s = if self.on { self.makeup } else { 0.0 };
    }

    pub fn reset(&mut self) {
        self.snap();
        self.active = false;
        self.peak = 0.0;
        self.ms = 0.0;
        self.env_db = 0.0;
        self.g_from = 1.0;
        self.g_to = 1.0;
        self.phase = 0;
        self.max_gr = 0.0;
    }

    /// Current gain reduction in dB (0 or positive), makeup not included.
    pub fn gain_reduction_db(&self) -> f32 {
        (-self.env_db).max(0.0)
    }

    /// Largest gain reduction since the previous call, in dB.
    pub fn take_gr_db(&mut self) -> f32 {
        let v = self.max_gr;
        self.max_gr = self.gain_reduction_db();
        v
    }

    fn update(&mut self) {
        let k = self.smooth_k;
        approach(&mut self.thr_s, self.threshold, k, 1e-4);
        approach(&mut self.ratio_s, self.ratio, k, 1e-4);
        approach(&mut self.knee_s, self.knee, k, 1e-4);
        let makeup = if self.on { self.makeup } else { 0.0 };
        approach(&mut self.makeup_s, makeup, k, 1e-4);
        let target = if self.on {
            let level = (self.peak * self.peak).max(2.0 * self.ms);
            let level_db = 10.0 * level.max(1e-20).log10();
            static_gain_db(level_db, self.thr_s, self.ratio_s, self.knee_s)
        } else {
            0.0
        };
        let c = if target < self.env_db { self.att_k } else { self.rel_k };
        self.env_db += (target - self.env_db) * c;
        if target == 0.0 && self.env_db > -1e-4 {
            self.env_db = 0.0;
        }
        self.max_gr = self.max_gr.max(-self.env_db);
        self.g_from = self.g_to;
        let total = self.env_db + self.makeup_s;
        self.g_to = if total == 0.0 { 1.0 } else { 10f32.powf(total / 20.0) };
        if !self.on && self.env_db == 0.0 && self.makeup_s == 0.0 && self.g_from == 1.0 {
            self.active = false;
        }
    }

    pub fn tick(&mut self, l: f32, r: f32) -> (f32, f32) {
        let ph = self.phase;
        self.phase = (ph + 1) % COMP_GRID;
        if !self.active {
            if !self.on {
                return (l, r);
            }
            self.active = true;
            self.peak = 0.0;
            self.ms = 0.0;
        }
        if ph == 0 {
            self.update();
        }
        let g = if ph + 1 == COMP_GRID {
            self.g_to
        } else {
            self.g_from + (self.g_to - self.g_from) * ((ph + 1) as f32 / COMP_GRID as f32)
        };
        let p = (self.peak * self.peak_rel).max(l.abs().max(r.abs()));
        self.peak = if p > 1e-20 { p } else { 0.0 };
        let m = self.ms + (0.5 * (l * l + r * r) - self.ms) * self.rms_k;
        self.ms = if m > 1e-30 { m } else { 0.0 };
        (l * g, r * g)
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        for (a, b) in l.iter_mut().zip(r.iter_mut()) {
            let (x, y) = self.tick(*a, *b);
            *a = x;
            *b = y;
        }
    }
}

/// The master chain: EQ -> compressor -> level -> look-ahead limiter, metered at the output.
/// Every stage runs per sample with its own counters, so the output does not depend on how the
/// stream is cut into calls; the worklet and the offline renderer use it the same way.
#[derive(Clone, Debug)]
pub struct Master {
    rate: f32,
    values: [f32; MASTER_PARAM_COUNT],
    eq: Eq,
    comp: Compressor,
    level: f32,
    level_target: f32,
    level_k: f32,
    limiter: Limiter,
    meter: Meter,
}

impl Master {
    pub fn new(rate: f32) -> Self {
        let rate = rate.max(1_000.0);
        let mut values = [0.0; MASTER_PARAM_COUNT];
        for p in MASTER_PARAMS {
            values[p.0 as usize] = p.4;
        }
        let mut m = Master {
            rate,
            values,
            eq: Eq::new(rate),
            comp: Compressor::new(rate),
            level: 1.0,
            level_target: 1.0,
            level_k: smoothing_coef(1, SMOOTH_SECONDS, rate),
            limiter: Limiter::new(rate),
            meter: Meter::new(rate),
        };
        for id in 0..MASTER_PARAM_COUNT as u32 {
            m.apply(id);
        }
        m.snap();
        m
    }

    pub fn rate(&self) -> f32 {
        self.rate
    }

    /// Sets a parameter, clamped to its range (switches to 0 / 1). Unknown ids and non-finite
    /// values are ignored. The change is smoothed inside the stream.
    pub fn set(&mut self, id: u32, value: f32) {
        let Some(&(_, _, lo, hi, _)) = MASTER_PARAMS.get(id as usize) else {
            return;
        };
        if !value.is_finite() {
            return;
        }
        let v = if SWITCHES.contains(&id) {
            if value >= 0.5 {
                1.0
            } else {
                0.0
            }
        } else {
            value.clamp(lo, hi)
        };
        self.values[id as usize] = v;
        self.apply(id);
    }

    pub fn get(&self, id: u32) -> f32 {
        self.values.get(id as usize).copied().unwrap_or(0.0)
    }

    fn apply(&mut self, id: u32) {
        let vals = self.values;
        let v = |p: u32| vals[p as usize];
        match id {
            P_EQ_ON..=P_HIGH_GAIN => {
                self.eq.set_on(v(P_EQ_ON) >= 0.5);
                self.eq.set_hp(v(P_HP_ON) >= 0.5, v(P_HP_FREQ));
                self.eq.set_band(1, v(P_LOW_FREQ), v(P_LOW_GAIN), SHELF_Q);
                self.eq.set_band(2, v(P_MID1_FREQ), v(P_MID1_GAIN), v(P_MID1_Q));
                self.eq.set_band(3, v(P_MID2_FREQ), v(P_MID2_GAIN), v(P_MID2_Q));
                self.eq.set_band(4, v(P_HIGH_FREQ), v(P_HIGH_GAIN), SHELF_Q);
            }
            P_COMP_ON => self.comp.set_on(v(id) >= 0.5),
            P_COMP_THRESHOLD => self.comp.set_threshold_db(v(id)),
            P_COMP_RATIO => self.comp.set_ratio(v(id)),
            P_COMP_KNEE => self.comp.set_knee_db(v(id)),
            P_COMP_ATTACK => self.comp.set_attack_ms(v(id)),
            P_COMP_RELEASE => self.comp.set_release_ms(v(id)),
            P_COMP_MAKEUP => self.comp.set_makeup_db(v(id)),
            P_LEVEL => self.level_target = db_to_gain(v(id), -200.0),
            P_LIMITER_ON => self.limiter.set_on(v(id) >= 0.5),
            P_LIMITER_CEILING => self.limiter.set_ceiling_db(v(id)),
            P_LIMITER_RELEASE => self.limiter.set_release_ms(v(id)),
            _ => {}
        }
    }

    fn snap(&mut self) {
        self.eq.snap();
        self.comp.snap();
        self.level = self.level_target;
    }

    /// Frames between input and output (the limiter look-ahead).
    pub fn latency(&self) -> usize {
        self.limiter.latency()
    }

    /// Clears all audio state; parameters stay and take effect without ramps.
    pub fn reset(&mut self) {
        self.eq.reset();
        self.comp.reset();
        self.limiter.reset();
        self.meter.reset();
        self.level = self.level_target;
    }

    /// EQ curve in dB at `freq`, for drawing.
    pub fn response_db(&self, freq: f32) -> f32 {
        self.eq.response_db(freq)
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        for (a, b) in l.iter_mut().zip(r.iter_mut()) {
            let (x, y) = self.eq.tick(*a, *b);
            let (x, y) = self.comp.tick(x, y);
            if self.level != self.level_target {
                let next = self.level + (self.level_target - self.level) * self.level_k;
                self.level = if (self.level_target - next).abs() < 1e-6 {
                    self.level_target
                } else {
                    next
                };
            }
            let (x, y) = self.limiter.tick(x * self.level, y * self.level);
            self.meter.tick(x, y);
            *a = x;
            *b = y;
        }
    }

    /// Meter readings in the slot order of meter::TELE_SLOTS.
    pub fn write_tele(&mut self, out: &mut [f32]) {
        let comp = self.comp.take_gr_db();
        let lim = self.limiter.take_gr_db();
        self.meter.set_gain_reduction(comp, lim);
        self.meter.write_tele(out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::limiter::tests::XorShift;
    use crate::meter::{TELE_COMP_GR, TELE_LEN, TELE_LIMITER_GR};

    const RATE: f32 = 48_000.0;

    fn sine(hz: f64, amp: f64, n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| (amp * (std::f64::consts::TAU * hz * i as f64 / RATE as f64).sin()) as f32)
            .collect()
    }

    /// Amplitude of the `hz` component; exact for whole periods in `x`.
    fn amp_at(x: &[f32], hz: f64) -> f64 {
        let (mut re, mut im) = (0.0_f64, 0.0_f64);
        for (i, v) in x.iter().enumerate() {
            let ph = std::f64::consts::TAU * hz * i as f64 / RATE as f64;
            re += *v as f64 * ph.cos();
            im -= *v as f64 * ph.sin();
        }
        2.0 * (re * re + im * im).sqrt() / x.len() as f64
    }

    fn db(v: f64) -> f64 {
        20.0 * v.log10()
    }

    fn comp_with(threshold: f32, ratio: f32, knee: f32, attack: f32, release: f32) -> Compressor {
        let mut c = Compressor::new(RATE);
        c.set_on(true);
        c.set_threshold_db(threshold);
        c.set_ratio(ratio);
        c.set_knee_db(knee);
        c.set_attack_ms(attack);
        c.set_release_ms(release);
        c.snap();
        c
    }

    #[test]
    fn compressor_static_curve_is_within_a_tenth_of_a_db_of_the_formula() {
        for knee in [0.0_f32, 6.0, 12.0] {
            for step in 0..21 {
                let level = -40.0 + 2.0 * step as f32;
                let amp = 10f64.powf(level as f64 / 20.0);
                let mut c = comp_with(-20.0, 4.0, knee, 10.0, 120.0);
                let mut l = sine(1_000.0, amp, 48_000);
                let mut r = l.clone();
                c.process(&mut l, &mut r);
                let got = db(amp_at(&l[24_000..], 1_000.0) / amp);
                let want = static_gain_db(level, -20.0, 4.0, knee) as f64;
                assert!(
                    (got - want).abs() <= 0.1,
                    "knee {knee} level {level}: {got:.3} vs {want:.3}"
                );
            }
        }
        assert_eq!(static_gain_db(-30.0, -20.0, 4.0, 6.0), 0.0);
        assert!((static_gain_db(0.0, -20.0, 4.0, 6.0) + 15.0).abs() < 1e-5);
        assert!((static_gain_db(-20.0, -20.0, 4.0, 6.0) + 0.5625).abs() < 1e-5);
    }

    fn thd(x: &[f32], hz: f64) -> (f64, f64) {
        let fundamental = amp_at(x, hz);
        let rest: f64 = (2..=10).map(|h| amp_at(x, hz * h as f64).powi(2)).sum();
        (rest.sqrt() / fundamental, fundamental)
    }

    #[test]
    fn a_50_hz_sine_at_10_db_reduction_with_fastest_release_has_under_1_percent_thd() {
        let amp = 10f64.powf((-20.0 + 40.0 / 3.0) / 20.0);
        for attack in [10.0_f32, 0.1] {
            let mut c = comp_with(-20.0, 4.0, 0.0, attack, 20.0);
            let mut l = sine(50.0, amp, 96_000);
            let mut r = l.clone();
            c.process(&mut l, &mut r);
            let (d, a1) = thd(&l[48_000..], 50.0);
            let gr = -db(a1 / amp);
            assert!((gr - 10.0).abs() < 0.5, "attack {attack}: reduction {gr:.2} dB");
            assert!(d <= 0.01, "attack {attack}: THD {:.3} %", d * 100.0);
        }
    }

    #[test]
    fn a_20_db_step_does_not_overshoot_the_static_curve_after_the_attack() {
        for release in [20.0_f32, 120.0] {
            let mut c = comp_with(-20.0, 4.0, 0.0, 0.1, release);
            let quiet = 10f64.powf(-26.0 / 20.0);
            let loud = 10f64.powf(-6.0 / 20.0);
            let at = 12_000;
            let mut l: Vec<f32> = (0..24_000)
                .map(|i| {
                    let a = if i < at { quiet } else { loud };
                    (a * (std::f64::consts::TAU * 1_000.0 * i as f64 / RATE as f64).sin()) as f32
                })
                .collect();
            let mut r = l.clone();
            c.process(&mut l, &mut r);
            let steady = l[24_000 - 480..].iter().fold(0.0_f32, |m, v| m.max(v.abs())) as f64;
            let want = loud * 10f64.powf(static_gain_db(-6.0, -20.0, 4.0, 0.0) as f64 / 20.0);
            assert!(db(steady / want).abs() < 0.1);
            // The first millisecond is the attack plus one gain-grid step: there is no look-ahead
            // in the compressor (the limiter after it has one).
            for k in 1..200 {
                let cycle = &l[at + 48 * k..at + 48 * (k + 1)];
                let top = cycle.iter().fold(0.0_f32, |m, v| m.max(v.abs())) as f64;
                assert!(
                    db(top / steady) <= 1.0,
                    "release {release} cycle {k}: {:.2} dB over",
                    db(top / steady)
                );
                assert!(
                    db(top / steady) >= -1.0,
                    "release {release} cycle {k}: {:.2} dB under",
                    db(top / steady)
                );
            }
        }
    }

    #[test]
    fn eq_response_at_band_centres_matches_the_design() {
        let mut eq = Eq::new(RATE);
        eq.set_hp(true, 40.0);
        eq.set_band(1, 120.0, 4.0, SHELF_Q);
        eq.set_band(2, 1_000.0, 6.0, 1.5);
        eq.set_band(3, 4_000.0, -5.0, 0.7);
        eq.set_band(4, 10_000.0, 3.0, SHELF_Q);
        eq.snap();
        for hz in [40.0_f64, 120.0, 1_000.0, 4_000.0, 10_000.0] {
            eq.reset();
            let mut l = sine(hz, 0.25, 72_000);
            let mut r = l.clone();
            eq.process(&mut l, &mut r);
            let got = db(amp_at(&l[24_000..], hz) / 0.25);
            let want = eq.response_db(hz as f32) as f64;
            assert!(
                (got - want).abs() <= 0.1,
                "{hz} Hz: measured {got:.3} dB, design {want:.3} dB"
            );
            let got_r = db(amp_at(&r[24_000..], hz) / 0.25);
            assert!((got_r - got).abs() < 1e-6);
        }
        let mut one = Eq::new(RATE);
        one.set_band(2, 1_000.0, 6.0, 1.5);
        assert!((one.response_db(1_000.0) - 6.0).abs() < 0.01);
        one.set_band(2, 1_000.0, 0.0, 1.5);
        assert_eq!(one.response_db(1_000.0), 0.0);
    }

    #[test]
    fn a_flat_eq_is_bit_transparent_and_becomes_so_again() {
        let mut rng = XorShift(7);
        let input: Vec<f32> = (0..48_000).map(|_| (rng.next() * 0.5) as f32).collect();
        let run = |eq: &mut Eq, from: usize, to: usize| {
            let mut l = input[from..to].to_vec();
            let mut r = input[from..to].to_vec();
            eq.process(&mut l, &mut r);
            (l, r)
        };
        let check = |out: &(Vec<f32>, Vec<f32>), from: usize| {
            for (i, (a, b)) in out.0.iter().zip(out.1.iter()).enumerate() {
                assert_eq!(a.to_bits(), input[from + i].to_bits(), "frame {}", from + i);
                assert_eq!(b.to_bits(), input[from + i].to_bits(), "frame {}", from + i);
            }
        };
        let mut eq = Eq::new(RATE);
        let out = run(&mut eq, 0, 8_000);
        check(&out, 0);
        eq.set_band(2, 1_000.0, 6.0, 1.0);
        eq.set_hp(true, 80.0);
        let out = run(&mut eq, 8_000, 12_000);
        assert!(out.0.iter().zip(&input[8_000..12_000]).any(|(a, b)| a != b));
        eq.set_band(2, 1_000.0, 0.0, 1.0);
        eq.set_hp(false, 80.0);
        let _ = run(&mut eq, 12_000, 36_000);
        let out = run(&mut eq, 36_000, 48_000);
        check(&out, 36_000);
        eq.set_band(4, 8_000.0, -6.0, SHELF_Q);
        eq.set_on(false);
        let _ = run(&mut eq, 0, 24_000);
        let out = run(&mut eq, 24_000, 48_000);
        check(&out, 24_000);
    }

    #[test]
    fn eq_changes_glide_without_steps() {
        let mut eq = Eq::new(RATE);
        let mut l = vec![0.25_f32; 24_000];
        let mut r = l.clone();
        eq.set_band(1, 100.0, 12.0, SHELF_Q);
        eq.process(&mut l[..12_000], &mut r[..12_000]);
        eq.set_band(1, 100.0, -12.0, SHELF_Q);
        eq.process(&mut l[12_000..], &mut r[12_000..]);
        let steps = l[100..].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0_f32, f32::max);
        assert!(steps < 0.01, "largest step {steps}");
        assert!((l[11_999] - 0.25 * 10f32.powf(12.0 / 20.0)).abs() < 0.01);
        assert!((l[23_999] - 0.25 * 10f32.powf(-12.0 / 20.0)).abs() < 0.01);
    }

    #[test]
    fn default_master_passes_quiet_audio_delayed_bit_exact() {
        let mut m = Master::new(RATE);
        assert_eq!(m.latency(), 72);
        assert_eq!(Master::new(44_100.0).latency(), 66);
        let mut rng = XorShift(31);
        let l0: Vec<f32> = (0..20_000).map(|_| (rng.next() * 0.25) as f32).collect();
        let r0: Vec<f32> = (0..20_000).map(|_| (rng.next() * 0.25) as f32).collect();
        let (mut l, mut r) = (l0.clone(), r0.clone());
        m.process(&mut l, &mut r);
        let d = m.latency();
        for i in d..l.len() {
            assert_eq!(l[i].to_bits(), l0[i - d].to_bits(), "left frame {i}");
            assert_eq!(r[i].to_bits(), r0[i - d].to_bits(), "right frame {i}");
        }
        assert_eq!(m.response_db(1_000.0), 0.0);
    }

    #[test]
    fn set_clamps_and_get_reads_back() {
        for (i, p) in MASTER_PARAMS.iter().enumerate() {
            assert_eq!(p.0 as usize, i);
            assert!(p.2 <= p.4 && p.4 <= p.3, "{}", p.1);
        }
        assert_eq!(MASTER_PARAMS.len(), MASTER_PARAM_COUNT);
        let mut m = Master::new(RATE);
        for p in MASTER_PARAMS {
            assert_eq!(m.get(p.0), p.4);
        }
        m.set(P_COMP_RATIO, 50.0);
        assert_eq!(m.get(P_COMP_RATIO), 20.0);
        m.set(P_LEVEL, -100.0);
        assert_eq!(m.get(P_LEVEL), -24.0);
        m.set(P_EQ_ON, 0.3);
        assert_eq!(m.get(P_EQ_ON), 0.0);
        m.set(P_LIMITER_CEILING, 3.0);
        assert_eq!(m.get(P_LIMITER_CEILING), -0.1);
        m.set(P_LEVEL, f32::NAN);
        assert_eq!(m.get(P_LEVEL), -24.0);
        m.set(999, 1.0);
        assert_eq!(m.get(999), 0.0);
        m.set(P_MID1_FREQ, 1_000.0);
        m.set(P_MID1_GAIN, 6.0);
        assert_eq!(m.response_db(1_000.0), 0.0);
        m.set(P_EQ_ON, 1.0);
        assert!((m.response_db(1_000.0) - 6.0).abs() < 0.01);
    }

    #[test]
    fn a_level_change_ramps_without_a_step() {
        let mut m = Master::new(RATE);
        let mut l = vec![0.25_f32; 48_000];
        let mut r = l.clone();
        m.process(&mut l[..24_000], &mut r[..24_000]);
        m.set(P_LEVEL, 6.0);
        m.process(&mut l[24_000..], &mut r[24_000..]);
        let d = m.latency();
        let steps = l[d + 1..]
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0_f32, f32::max);
        assert!(steps < 0.001, "largest step {steps}");
        assert!((l[47_999] - 0.25 * 10f32.powf(6.0 / 20.0)).abs() < 1e-4);
    }

    fn full_chain(block: usize) -> (Vec<f32>, Vec<f32>, [f32; TELE_LEN]) {
        let mut m = Master::new(RATE);
        for (id, v) in [
            (P_HP_ON, 1.0),
            (P_HP_FREQ, 50.0),
            (P_LOW_GAIN, 3.0),
            (P_MID1_GAIN, -4.0),
            (P_MID2_GAIN, 5.0),
            (P_HIGH_GAIN, 2.0),
            (P_COMP_ON, 1.0),
            (P_COMP_THRESHOLD, -24.0),
            (P_COMP_RATIO, 4.0),
            (P_COMP_MAKEUP, 6.0),
            (P_LEVEL, 18.0),
        ] {
            m.set(id, v);
        }
        let n = 96_000;
        let mut rng = XorShift(0x9E37_79B9_7F4A_7C15);
        let mut l: Vec<f32> = Vec::with_capacity(n);
        let mut r: Vec<f32> = Vec::with_capacity(n);
        for i in 0..n {
            let s = 0.4 * (std::f64::consts::TAU * 110.0 * i as f64 / RATE as f64).sin();
            l.push((s + 0.3 * rng.next()) as f32);
            r.push((s * 0.5 + 0.3 * rng.next()) as f32);
        }
        let mut at = 0;
        while at < n {
            if at == 49_152 {
                m.set(P_MID1_GAIN, 6.0);
                m.set(P_LEVEL, 12.0);
                m.set(P_COMP_ATTACK, 1.0);
                m.set(P_HP_ON, 0.0);
            }
            let end = (at + block).min(n);
            m.process(&mut l[at..end], &mut r[at..end]);
            at = end;
        }
        let mut tele = [0.0_f32; TELE_LEN];
        m.write_tele(&mut tele);
        (l, r, tele)
    }

    #[test]
    fn the_whole_chain_is_bit_identical_for_1_128_and_4096_frame_calls() {
        let (l128, r128, tele) = full_chain(128);
        assert!(tele[TELE_COMP_GR] > 1.0, "compressor idle: {}", tele[TELE_COMP_GR]);
        assert!(tele[TELE_LIMITER_GR] > 0.5, "limiter idle: {}", tele[TELE_LIMITER_GR]);
        for block in [4_096, 1] {
            let (l, r, _) = full_chain(block);
            for i in 0..l.len() {
                assert_eq!(l[i].to_bits(), l128[i].to_bits(), "block {block} left frame {i}");
                assert_eq!(r[i].to_bits(), r128[i].to_bits(), "block {block} right frame {i}");
            }
        }
    }
}

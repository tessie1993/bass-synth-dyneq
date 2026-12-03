// Ported from SoundCraft (MIT OR Apache-2.0), crates/dsp/src/plugins/reverb.rs
//! Room and plate reverb: pre-delay, allpass input diffusion, 8-line feedback delay network
//! (Hadamard mixing, per-line RT60 gains, in-loop HF damping, gentle delay modulation).

use super::{fin, flush, ms_to_samples, sane_sr, Biquad, DelayLine, Kind, Smoother};

const LINES: usize = 8;
const DIFFUSERS: usize = 4;
pub const FDN_MAX_PREDELAY_MS: f32 = 250.0;
const SIZE_MIN: f32 = 0.35;
const SIZE_MAX: f32 = 1.6;

pub const FDN_MIX: usize = 0;
pub const FDN_PREDELAY: usize = 1;
pub const FDN_DECAY: usize = 2;
pub const FDN_SIZE: usize = 3;
pub const FDN_DAMP: usize = 4;
pub const FDN_DIFFUSION: usize = 5;
pub const FDN_WIDTH: usize = 6;
pub const FDN_LOWCUT: usize = 7;
pub const FDN_MODEL: usize = 8;
pub const FDN_PARAMS: usize = 9;

pub const MODEL_ROOM: usize = 0;
pub const MODEL_PLATE: usize = 1;

/// (min, max, default): mix 0..1, pre-delay ms, decay s (RT60), size 0..1, HF damping Hz,
/// diffusion 0..1, width 0..1, low cut Hz, model 0 room / 1 plate.
pub const FDN_TABLE: [(f32, f32, f32); FDN_PARAMS] = [
    (0.0, 1.0, 0.25),
    (0.0, FDN_MAX_PREDELAY_MS, 10.0),
    (0.1, 20.0, 1.2),
    (0.0, 1.0, 0.5),
    (1000.0, 20000.0, 6000.0),
    (0.0, 1.0, 0.7),
    (0.0, 1.0, 1.0),
    (20.0, 1000.0, 20.0),
    (0.0, 1.0, 0.0),
];

/// Defaults of each model (mix, pre-delay, decay, damping, diffusion differ).
pub fn fdn_defaults(model: usize) -> [f32; FDN_PARAMS] {
    let mut p = FDN_TABLE.map(|t| t.2);
    if model == MODEL_PLATE {
        p[FDN_MIX] = 0.3;
        p[FDN_PREDELAY] = 20.0;
        p[FDN_DECAY] = 2.5;
        p[FDN_DAMP] = 10_000.0;
        p[FDN_DIFFUSION] = 0.85;
        p[FDN_MODEL] = 1.0;
    }
    p
}

struct Config {
    delays_ms: [f32; LINES],
    diffusers_ms: [f32; DIFFUSERS],
    mod_ms: f32,
    mod_hz: f32,
}

const ROOM: Config = Config {
    delays_ms: [23.13, 27.71, 31.87, 36.29, 41.33, 45.67, 51.09, 56.93],
    diffusers_ms: [4.71, 3.59, 12.73, 9.31],
    mod_ms: 0.25,
    mod_hz: 0.7,
};

const PLATE: Config =
    Config { delays_ms: [13.71, 17.93, 21.07, 24.73, 28.31, 32.89, 36.13, 40.31], diffusers_ms: [3.13, 4.27, 7.93, 11.29], mod_ms: 0.4, mod_hz: 1.1 };

#[derive(Default, Clone)]
struct Allpass {
    buf: Vec<f32>,
    pos: usize,
    len: usize,
}

impl Allpass {
    fn allocate(&mut self, max: usize) {
        self.buf = vec![0.0; max.max(1)];
        self.pos = 0;
        self.len = max.max(1);
    }

    fn set_len(&mut self, len: usize) {
        self.len = len.clamp(1, self.buf.len().max(1));
        if self.pos >= self.len {
            self.pos = 0;
        }
    }

    #[inline]
    fn tick(&mut self, x: f32, g: f32) -> f32 {
        let Some(slot) = self.buf.get_mut(self.pos) else { return x };
        let d = *slot;
        let v = x + g * d;
        *slot = flush(v);
        self.pos += 1;
        if self.pos >= self.len {
            self.pos = 0;
        }
        d - g * v
    }
}

#[inline]
fn hadamard8(v: &mut [f32; LINES]) {
    let mut h = 1;
    while h < LINES {
        let mut i = 0;
        while i < LINES {
            for j in i..i + h {
                let (a, b) = (v[j], v[j + h]);
                v[j] = a + b;
                v[j + h] = a - b;
            }
            i += h * 2;
        }
        h *= 2;
    }
    let s = 1.0 / (LINES as f32).sqrt();
    v.iter_mut().for_each(|x| *x *= s);
}

/// Stereo FDN reverb, one sample at a time. All buffers are sized in `new` for both models.
pub struct FdnReverb {
    p: [f32; FDN_PARAMS],
    sr: f32,
    model: usize,
    pre: [DelayLine; 2],
    diff: [[Allpass; DIFFUSERS]; 2],
    lines: [DelayLine; LINES],
    lp: [f32; LINES],
    gains: [f32; LINES],
    base: [f32; LINES],
    damp: f32,
    lowcut: [Biquad; 2],
    mix: Smoother,
    size: Smoother,
    pre_ms: Smoother,
    width: Smoother,
    lfo: f32,
    gain_clock: u32,
}

impl FdnReverb {
    pub fn new(sample_rate: f32) -> Self {
        let sr = sane_sr(sample_rate);
        let mut r = Self {
            p: fdn_defaults(MODEL_ROOM),
            sr,
            model: MODEL_ROOM,
            pre: Default::default(),
            diff: Default::default(),
            lines: Default::default(),
            lp: [0.0; LINES],
            gains: [0.0; LINES],
            base: [0.0; LINES],
            damp: 0.0,
            lowcut: [Biquad::default(); 2],
            mix: Smoother::new(0.0),
            size: Smoother::new(1.0),
            pre_ms: Smoother::new(0.0),
            width: Smoother::new(1.0),
            lfo: 0.0,
            gain_clock: 0,
        };
        let pre_max = ms_to_samples(FDN_MAX_PREDELAY_MS, sr) as usize + 4;
        r.pre.iter_mut().for_each(|d| d.allocate(pre_max));
        for aps in r.diff.iter_mut() {
            for (k, ap) in aps.iter_mut().enumerate() {
                let ms = ROOM.diffusers_ms[k].max(PLATE.diffusers_ms[k]) * 1.071;
                ap.allocate(ms_to_samples(ms, sr) as usize + 2);
            }
        }
        let mod_max = ms_to_samples(ROOM.mod_ms.max(PLATE.mod_ms), sr) + 4.0;
        for (i, l) in r.lines.iter_mut().enumerate() {
            let ms = ROOM.delays_ms[i].max(PLATE.delays_ms[i]);
            l.allocate((ms_to_samples(ms * SIZE_MAX, sr) + 2.0 * mod_max) as usize);
        }
        r.mix.set_time(30.0, sr);
        r.size.set_time(200.0, sr);
        r.pre_ms.set_time(100.0, sr);
        r.width.set_time(30.0, sr);
        r.apply_model();
        r.update();
        r.reset();
        r
    }

    pub fn with_model(sample_rate: f32, model: usize) -> Self {
        let mut r = Self::new(sample_rate);
        r.sync(&fdn_defaults(model));
        r.reset();
        r
    }

    fn cfg(&self) -> &'static Config {
        if self.model == MODEL_PLATE {
            &PLATE
        } else {
            &ROOM
        }
    }

    fn apply_model(&mut self) {
        self.model = if self.p[FDN_MODEL] >= 0.5 { MODEL_PLATE } else { MODEL_ROOM };
        let (cfg, sr) = (self.cfg(), self.sr);
        for (side, aps) in self.diff.iter_mut().enumerate() {
            let spread = if side == 0 { 1.0 } else { 1.071 };
            for (ap, ms) in aps.iter_mut().zip(cfg.diffusers_ms) {
                ap.set_len(ms_to_samples(ms * spread, sr) as usize);
            }
        }
    }

    pub fn param(&self, i: usize) -> f32 {
        self.p.get(i).copied().unwrap_or(0.0)
    }

    pub fn set_param(&mut self, i: usize, v: f32) {
        let Some(&(min, max, _)) = FDN_TABLE.get(i) else { return };
        if v.is_nan() {
            return;
        }
        let v = v.clamp(min, max);
        if self.p[i] != v {
            self.p[i] = v;
            if i == FDN_MODEL {
                self.apply_model();
            }
            self.update();
        }
    }

    pub fn sync(&mut self, p: &[f32; FDN_PARAMS]) {
        let mut changed = false;
        let mut model = false;
        for (i, (&v, &(min, max, _))) in p.iter().zip(FDN_TABLE.iter()).enumerate() {
            if v.is_nan() {
                continue;
            }
            let v = v.clamp(min, max);
            if self.p[i] != v {
                self.p[i] = v;
                changed = true;
                model |= i == FDN_MODEL;
            }
        }
        if model {
            self.apply_model();
        }
        if changed {
            self.update();
        }
    }

    fn size_factor(&self) -> f32 {
        SIZE_MIN + (SIZE_MAX - SIZE_MIN) * self.p[FDN_SIZE]
    }

    fn update(&mut self) {
        self.mix.set(self.p[FDN_MIX]);
        self.pre_ms.set(self.p[FDN_PREDELAY]);
        self.size.set(self.size_factor());
        self.width.set(self.p[FDN_WIDTH]);
        let (lc, sr) = (self.p[FDN_LOWCUT], self.sr);
        for b in &mut self.lowcut {
            b.set(Kind::HighPass, lc, std::f32::consts::FRAC_1_SQRT_2, 0.0, sr);
        }
        self.damp = (-std::f32::consts::TAU * self.p[FDN_DAMP] / sr).exp();
        self.update_gains();
    }

    fn update_gains(&mut self) {
        let rt60 = self.p[FDN_DECAY].max(0.05);
        let size = self.size.value();
        let (cfg, sr) = (self.cfg(), self.sr);
        for i in 0..LINES {
            let ms = cfg.delays_ms[i];
            self.gains[i] = 10f32.powf(-3.0 * ms * size * 0.001 / rt60).min(0.9999);
            self.base[i] = ms_to_samples(ms * size, sr);
        }
    }

    pub fn reset(&mut self) {
        self.pre.iter_mut().for_each(DelayLine::clear);
        for aps in &mut self.diff {
            for ap in aps.iter_mut() {
                ap.buf.iter_mut().for_each(|v| *v = 0.0);
            }
        }
        self.lines.iter_mut().for_each(DelayLine::clear);
        self.lp = [0.0; LINES];
        self.lowcut.iter_mut().for_each(Biquad::reset);
        self.mix.snap();
        self.size.snap();
        self.pre_ms.snap();
        self.width.snap();
        self.update_gains();
        self.lfo = 0.0;
    }

    /// Samples until the tail has decayed (1.3 RT60 plus pre-delay).
    pub fn tail_samples(&self) -> usize {
        ((self.p[FDN_DECAY] * 1.3 + self.p[FDN_PREDELAY] * 0.001 + 0.1) * self.sr) as usize
    }

    /// One stereo sample: dry blended with the wet tail at the mix.
    #[inline]
    pub fn tick(&mut self, l: f32, r: f32) -> (f32, f32) {
        let (xl, xr) = (fin(l), fin(r));
        let (wl, wr) = self.wet(xl, xr);
        let m = self.mix.next();
        (xl * (1.0 - m) + wl * m, xr * (1.0 - m) + wr * m)
    }

    /// One stereo sample of the wet signal only (for send/return use).
    #[inline]
    pub fn wet(&mut self, l: f32, r: f32) -> (f32, f32) {
        let sr = self.sr;
        let cfg = self.cfg();
        let g_diff = 0.7 * self.p[FDN_DIFFUSION];
        let mod_depth = ms_to_samples(cfg.mod_ms, sr);
        let lfo_inc = cfg.mod_hz / sr;
        let damp = self.damp;
        if self.size.settling() {
            self.size.next();
            self.gain_clock += 1;
            if self.gain_clock >= 64 {
                self.gain_clock = 0;
                self.update_gains();
            }
        } else if self.gain_clock != 0 {
            self.gain_clock = 0;
            self.update_gains();
        }
        let pre = ms_to_samples(self.pre_ms.next(), sr);
        let mut ins = [fin(l), fin(r)];
        for (side, x) in ins.iter_mut().enumerate() {
            let d = &mut self.pre[side];
            d.push(*x);
            let mut v = if pre < 1.0 { *x } else { d.read(pre) };
            for ap in &mut self.diff[side] {
                v = ap.tick(v, g_diff);
            }
            *x = v;
        }
        self.lfo += lfo_inc;
        if self.lfo >= 1.0 {
            self.lfo -= 1.0;
        }
        let (s, c) = (self.lfo * std::f32::consts::TAU).sin_cos();
        let mods = [0.0, s, 0.0, c, 0.0, -s, 0.0, -c];
        let mut o = [0.0f32; LINES];
        for i in 0..LINES {
            let raw = self.lines[i].read(self.base[i] + mod_depth * (1.0 + mods[i]));
            self.lp[i] = flush(raw + (self.lp[i] - raw) * damp);
            o[i] = raw;
        }
        let mut fb: [f32; LINES] = std::array::from_fn(|i| self.lp[i] * self.gains[i]);
        hadamard8(&mut fb);
        for (i, (line, f)) in self.lines.iter_mut().zip(fb).enumerate() {
            let inj = if i % 2 == 0 { ins[0] } else { ins[1] };
            line.push(flush(f + inj * 0.5));
        }
        let wl = self.lowcut[0].tick(0.4 * (o[0] - o[2] + o[4] - o[6]));
        let wr = self.lowcut[1].tick(0.4 * (o[1] - o[3] + o[5] - o[7]));
        let w = self.width.next();
        let mid = 0.5 * (wl + wr);
        let side = 0.5 * (wl - wr) * w;
        (mid + side, mid - side)
    }
}

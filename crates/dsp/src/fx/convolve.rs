//! CONVOLVE module: the signal convolved with an impulse response (manual p.164-165).
//!
//! Controls (rack params from 2176, `X2_IN_CONV` and `X2_CONV + k`):
//! - IMPULSE: built-in 0..3 (`builtin`), imported ones from `USER_IR_BASE` (device library ids).
//! - SIZE 10 %..1000 % stretches or contracts the impulse (resampled, so its pitch moves with it).
//! - TONE -100..+100 filters the impulse: below 0 a low pass from 20 kHz down to 200 Hz, above 0 a
//!   high pass from 20 Hz up to 2 kHz (12 dB/oct). Filtering the impulse and filtering its output
//!   are the same linear operation, so TONE runs on the output and needs no new impulse.
//! - MIN PHASE converts the impulse to minimum phase (`prepare::minimum_phase`).
//! - PRE-DLY 0..500 ms offsets the impulse in time; BPM switches it to a tempo division.
//! - ATTACK fades the impulse in, DECAY shortens it, DAMP shortens its high frequencies.
//! - IR GAIN the impulse volume (-24..+12 dB after the normalisation), MIX the rack's dry/wet law.
//!
//! A mono impulse convolves each side with itself; a stereo one convolves the left input with its
//! left channel and the right input with its right channel. SIZE, MIN PHASE, ATTACK, DECAY and DAMP
//! change the impulse: the host prepares a new one off the audio thread (`BassSynthEngine::
//! conv_request`) and the convolver crossfades to it.

pub mod builtin;
pub mod fft;
pub mod kernel;
pub mod prepare;
pub mod rt;
#[cfg(test)]
mod tests;

use super::mix::dry_wet;
use super::sync;
use super::{Cached, FxParams, FxRack, Svf};
use kernel::ConvKernel;
use prepare::{Report, Shape};
use rt::Convolver;
use std::f32::consts::PI;
use std::sync::{Arc, Mutex};

/// In-rack switch of the module.
pub const X2_IN_CONV: usize = 176;
/// 1 in patches saved with the module; patches from before it stored 0 here and zeros in the
/// module's slots, which `FxParams::reset_conv` puts back to their defaults.
pub const X2_CONV_REV: usize = 175;
/// IMPULSE, SIZE, TONE, MIN PHASE, PRE-DLY ms, BPM, PRE-DLY division, ATTACK, DECAY, DAMP, IR GAIN,
/// MIX, at `X2_CONV + C_*`.
pub const X2_CONV: usize = 177;
pub const C_IR: usize = 0;
pub const C_SIZE: usize = 1;
pub const C_TONE: usize = 2;
pub const C_MIN: usize = 3;
pub const C_PRE: usize = 4;
pub const C_SYNC: usize = 5;
pub const C_DIV: usize = 6;
pub const C_ATTACK: usize = 7;
pub const C_DECAY: usize = 8;
pub const C_DAMP: usize = 9;
pub const C_GAIN: usize = 10;
pub const C_MIX: usize = 11;
pub const CONV_PARAMS: usize = 12;
/// IMPULSE values from here up are imported impulses (the device library's ids).
pub const USER_IR_BASE: f32 = 16.0;
pub const IR_ID_MAX: f32 = 4095.0;
pub const PRE_MAX_MS: f32 = 500.0;
/// A synced pre-delay is held to this.
const PRE_SYNC_MAX_MS: f32 = 1000.0;
const PRE_FADE_S: f32 = 0.01;
const TONE_LP: (f32, f32) = (20_000.0, 200.0);
const TONE_HP: (f32, f32) = (20.0, 2000.0);

/// (min, max, default) of the module's params, `X2_CONV + C_*`.
pub const CONV_RANGES: [(f32, f32, f32); CONV_PARAMS] = [
    (0.0, IR_ID_MAX, 0.0),
    (prepare::SIZE_MIN, prepare::SIZE_MAX, 1.0),
    (-1.0, 1.0, 0.0),
    (0.0, 1.0, 0.0),
    (0.0, PRE_MAX_MS, 0.0),
    (0.0, 1.0, 0.0),
    (0.0, sync::SYNC_LAST, sync::DIV_EIGHTH),
    (0.0, 1.0, 0.0),
    (prepare::DECAY_MIN, 1.0, 1.0),
    (0.0, 1.0, 0.0),
    (-24.0, 12.0, 0.0),
    (0.0, 1.0, 0.5),
];

/// Where an impulse comes from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum IrSource {
    Builtin(usize),
    /// Device library id of an imported impulse.
    User(u32),
}

impl IrSource {
    pub fn from_param(v: f32) -> Self {
        if v >= USER_IR_BASE {
            IrSource::User(v.round() as u32)
        } else {
            IrSource::Builtin((v.max(0.0) as usize).min(builtin::BUILTINS - 1))
        }
    }
}

/// The impulse-changing controls of `p` as a preparation shape.
pub fn shape_of(p: &FxParams) -> Shape {
    let x = &p.x2[X2_CONV..X2_CONV + CONV_PARAMS];
    Shape {
        size: x[C_SIZE],
        min_phase: x[C_MIN] >= 0.5,
        attack: x[C_ATTACK],
        decay: x[C_DECAY],
        damp: x[C_DAMP],
    }
}

/// Prepares a kernel from PCM (one or two channels at `rate`). Off the audio thread.
pub fn kernel_from_pcm(chans: &[Vec<f32>], rate: f32, sr: f32, shape: &Shape) -> (Arc<ConvKernel>, Report) {
    let (ir, report) = prepare::prepare(chans, rate, sr, shape);
    (Arc::new(ConvKernel::from_ir(&ir)), report)
}

type BuiltinKey = (usize, u32);
type KernelKey = (usize, u32, [u32; 5]);

static BUILTIN_PCM: Mutex<Vec<(BuiltinKey, Arc<Vec<Vec<f32>>>)>> = Mutex::new(Vec::new());
static BUILTIN_KERNELS: Mutex<Vec<(KernelKey, Arc<ConvKernel>, Report)>> = Mutex::new(Vec::new());
const KERNEL_CACHE: usize = 3;

/// The generated impulse of built-in `index` at `sr`, made once per rate.
pub fn builtin_pcm(index: usize, sr: f32) -> Arc<Vec<Vec<f32>>> {
    let key = (index % builtin::BUILTINS, sr.to_bits());
    let mut cache = BUILTIN_PCM.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, v)) = cache.iter().find(|(k, _)| *k == key) {
        return v.clone();
    }
    let v = Arc::new(builtin::generate(key.0, sr));
    if cache.len() >= 2 * builtin::BUILTINS {
        cache.remove(0);
    }
    cache.push((key, v.clone()));
    v
}

/// Kernel of built-in `index` shaped by `shape` at `sr`; the last few are kept. Off the audio thread.
pub fn builtin_kernel(index: usize, sr: f32, shape: &Shape) -> (Arc<ConvKernel>, Report) {
    let s = [
        shape.size.to_bits(),
        shape.min_phase as u32,
        shape.attack.to_bits(),
        shape.decay.to_bits(),
        shape.damp.to_bits(),
    ];
    let key = (index % builtin::BUILTINS, sr.to_bits(), s);
    {
        let mut cache = BUILTIN_KERNELS.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(i) = cache.iter().position(|(k, _, _)| *k == key) {
            let hit = cache.remove(i);
            let out = (hit.1.clone(), hit.2.clone());
            cache.push(hit);
            return out;
        }
    }
    let pcm = builtin_pcm(index, sr);
    let made = kernel_from_pcm(&pcm, sr, sr, shape);
    let mut cache = BUILTIN_KERNELS.lock().unwrap_or_else(|e| e.into_inner());
    if cache.len() >= KERNEL_CACHE {
        cache.remove(0);
    }
    cache.push((key, made.0.clone(), made.1.clone()));
    made
}

/// The module's state in the rack: pre-delay, convolver, TONE filters. Holds no buffers until the
/// first impulse arrives.
pub struct ConvModule {
    conv: Convolver,
    sr: f32,
    pre: [Vec<f32>; 2],
    pre_w: usize,
    pre_cur: usize,
    pre_to: usize,
    pre_fade: f32,
    pre_set: bool,
    lp: [Svf; 2],
    hp: [Svf; 2],
    lp_g: Cached,
    hp_g: Cached,
    gain: Cached,
}

impl ConvModule {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            conv: Convolver::new(sample_rate),
            sr: sample_rate,
            pre: [Vec::new(), Vec::new()],
            pre_w: 0,
            pre_cur: 0,
            pre_to: 0,
            pre_fade: 0.0,
            pre_set: false,
            lp: [Svf::default(); 2],
            hp: [Svf::default(); 2],
            lp_g: Cached::NEW,
            hp_g: Cached::NEW,
            gain: Cached::NEW,
        }
    }

    /// Hands over a prepared kernel (allocates the buffers the first time). Between blocks only.
    pub fn install(&mut self, k: Arc<ConvKernel>) {
        if self.pre[0].is_empty() {
            let n = (PRE_SYNC_MAX_MS * 0.001 * self.sr).ceil() as usize + 2;
            self.pre = [vec![0.0; n], vec![0.0; n]];
        }
        self.conv.install(k);
    }

    /// Drops kernels the audio thread has let go of. Between blocks only.
    pub fn collect(&mut self) {
        self.conv.collect();
    }

    pub fn clear(&mut self) {
        self.conv.clear();
        for p in &mut self.pre {
            p.fill(0.0);
        }
        self.pre_fade = 0.0;
        self.pre_set = false;
        self.lp = [Svf::default(); 2];
        self.hp = [Svf::default(); 2];
    }

    pub fn convolver(&self) -> &Convolver {
        &self.conv
    }

    /// Pre-delay in samples for the controls `x` at `bpm`.
    fn pre_target(&self, x: &[f32], bpm: f32) -> usize {
        let ms = if x[C_SYNC] >= 0.5 {
            (sync::sync_beats(x[C_DIV]) * sync::beat_ms(bpm)).min(PRE_SYNC_MAX_MS)
        } else {
            x[C_PRE].clamp(0.0, PRE_MAX_MS)
        };
        ((ms * 0.001 * self.sr).round() as usize).min(self.pre[0].len().saturating_sub(1))
    }

    /// Wet signal of one sample: pre-delay (cross-faded when it moves), convolution, TONE, IR GAIN.
    #[inline(always)]
    fn wet(&mut self, l: f32, r: f32, x: &[f32], bpm: f32) -> (f32, f32) {
        if self.pre[0].is_empty() {
            return (0.0, 0.0);
        }
        let len = self.pre[0].len();
        self.pre[0][self.pre_w] = l;
        self.pre[1][self.pre_w] = r;
        let target = self.pre_target(x, bpm);
        if !self.pre_set {
            self.pre_cur = target;
            self.pre_set = true;
        }
        if self.pre_fade == 0.0 && target != self.pre_cur {
            self.pre_to = target;
            self.pre_fade = 1e-9;
        }
        let w = self.pre_w;
        let tap = |buf: &[f32], d: usize| buf[(w + len - d) % len];
        let (mut il, mut ir) = (tap(&self.pre[0], self.pre_cur), tap(&self.pre[1], self.pre_cur));
        if self.pre_fade > 0.0 {
            let a = self.pre_fade.min(1.0);
            il += (tap(&self.pre[0], self.pre_to) - il) * a;
            ir += (tap(&self.pre[1], self.pre_to) - ir) * a;
            self.pre_fade += 1.0 / (PRE_FADE_S * self.sr);
            if self.pre_fade >= 1.0 {
                self.pre_cur = self.pre_to;
                self.pre_fade = 0.0;
            }
        }
        self.pre_w = (self.pre_w + 1) % len;
        let (mut yl, mut yr) = self.conv.process(il, ir);
        let t = x[C_TONE];
        let sr = self.sr;
        let k = std::f32::consts::SQRT_2;
        let g_lp = self.lp_g.get(t.min(0.0), |t| {
            let fc = TONE_LP.0 * (TONE_LP.1 / TONE_LP.0).powf(-t);
            (PI * (fc / sr).min(0.49)).tan()
        });
        let g_hp = self.hp_g.get(t.max(0.0), |t| {
            let fc = TONE_HP.0 * (TONE_HP.1 / TONE_HP.0).powf(t);
            (PI * (fc / sr).min(0.49)).tan()
        });
        let (ll, _, _) = self.lp[0].tick(yl, g_lp, k);
        let (lr, _, _) = self.lp[1].tick(yr, g_lp, k);
        let (_, _, hl) = self.hp[0].tick(yl, g_hp, k);
        let (_, _, hr) = self.hp[1].tick(yr, g_hp, k);
        if t < 0.0 {
            (yl, yr) = (ll, lr);
        } else if t > 0.0 {
            (yl, yr) = (hl, hr);
        }
        let db = x[C_GAIN];
        if db != 0.0 {
            let g = self.gain.get(db, |d| 10.0_f32.powf(d / 20.0));
            yl *= g;
            yr *= g;
        }
        (yl, yr)
    }
}

impl FxParams {
    /// The module's rack slots (bypass, level, bus, order, splitter) and controls back to their
    /// defaults.
    pub fn reset_conv(&mut self) {
        let m = super::M_CONV as usize;
        let slots = [
            super::X2_BYPASS + m,
            super::X2_LEVEL + m,
            super::X2_BUS + m,
            super::X2_ORDER + 2,
            super::X2_SPLIT + 2,
            X2_IN_CONV,
            X2_CONV_REV,
        ];
        for i in slots.into_iter().chain(X2_CONV..X2_CONV + CONV_PARAMS) {
            self.set_x2(i, super::FX2[i].2);
        }
    }
}

impl FxRack {
    pub(super) fn fx_conv(&mut self, l: f32, r: f32, p: &FxParams) -> (f32, f32) {
        let x = &p.x2[X2_CONV..X2_CONV + CONV_PARAMS];
        let mix = x[C_MIX];
        let (wl, wr) = self.conv.wet(l, r, x, p.bpm);
        (dry_wet(l, wl, mix), dry_wet(r, wr, mix))
    }

    /// Hands a prepared kernel to the module (see `ConvModule::install`).
    pub fn conv_install(&mut self, k: Arc<ConvKernel>) {
        self.conv.install(k);
    }

    pub fn conv_collect(&mut self) {
        self.conv.collect();
    }

    pub fn conv_module(&self) -> &ConvModule {
        &self.conv
    }
}

//! Tables kept at their own frame count (1 to `WT_MAX_FRAMES` frames of up to 2048 samples).
//!
//! A table of up to `WT_FRAMES` frames keeps the factory banks' layout (three levels per octave,
//! at least 12 samples per cycle of a level's top harmonic up to 4096). A larger one uses the lean
//! layout: one level per octave, each at least 4 samples per cycle of its top harmonic and, where
//! that costs at most 1024 samples, 12. Levels a source's harmonics cannot fill are not stored, so a
//! table pays for the frames and the cycle length it has. The nearest frame plays alone, or with the
//! oscillator's WT POS smoothing on, frames crossfade with their neighbours (`FrameInterp::Linear`).
//! A table with a morph (`WT_MORPH_*`) is filled to `WT_MAX_FRAMES` frames when it is built.
//!
//! The pyramid is built where there is time for it (`SizedTable::build`, off the audio thread) and
//! handed to an engine's library in slices (`sized_begin`, `sized_data`, `sized_scales`,
//! `sized_commit`); the lanes playing the slot then crossfade to it as to any new pyramid.

use super::morph::{fill as morph_fill, WT_MORPHS, WT_MORPH_NONE};
use super::{
    analyze_pair, comp_table, full_layout, pair_peaks, synth_pair, FrameInterp, Layout, Level, Pool, Spectra,
    WavetableBank, WavetableLibrary, COMP_MIN_LEN, FACTORY_SIZE, FFT_MAX, LEVEL_OVERSAMPLE, MAX_LEVEL_LEN, NUM_WT_ALL,
    NUM_WT_BANKS, NUM_WT_USER_SLOTS, PEAK_TARGET, POOL_SLOTS, SPEC_BINS, TOP_LOG2, WT_FRAMES, WT_LEVELS,
};
use std::sync::Arc;

/// Most frames a table holds.
pub const WT_MAX_FRAMES: usize = 256;
/// Longest source cycle kept as it is; longer ones keep their harmonics below 1024.
pub const WT_MAX_CYCLE: usize = FACTORY_SIZE;
/// Bytes of level pyramids an engine's library keeps for these tables, all slots together: three
/// oscillators each holding a 256-frame table of 2048-sample cycles (3 x 5_286_912 bytes).
pub const SIZED_BUDGET: usize = 16 << 20;
/// Tables an engine's library holds at once: one per user slot and the ones still fading out.
pub(super) const MAX_SIZED: usize = 2 * NUM_WT_USER_SLOTS;
/// `sized_begin` results.
pub const SIZED_OK: u32 = 1;
pub const SIZED_OVER_BUDGET: u32 = 0;
pub const SIZED_INVALID: u32 = 2;

/// Lean levels: octaves spent fading into the next level.
const LEAN_FADE_OCTAVES: f64 = 0.5;
/// Lean levels this long or shorter keep `LEVEL_OVERSAMPLE` samples per cycle of their top harmonic.
const LEAN_MID_LEN: usize = 1024;

/// One level per octave from the first octave whose harmonic cap still holds every harmonic of the
/// source.
fn lean_layout(frames: usize, harm: usize) -> Layout {
    let harm = harm.clamp(1, SPEC_BINS - 1);
    let octaves = TOP_LOG2 + 1;
    let cap_of = |k: usize| (1usize << (TOP_LOG2 - k)).min(SPEC_BINS - 1);
    let first = (0..octaves).rev().find(|&k| cap_of(k) >= harm).unwrap_or(0);
    let mut levels = [Level::ZERO; WT_LEVELS];
    let mut off = 0;
    for (i, k) in (first..octaves).enumerate() {
        let c = (1usize << (TOP_LOG2 - k)) as f64;
        let cap = cap_of(k).min(harm);
        let len = (4 * cap)
            .next_power_of_two()
            .max((LEVEL_OVERSAMPLE * cap).next_power_of_two().min(LEAN_MID_LEN))
            .clamp(COMP_MIN_LEN, MAX_LEVEL_LEN);
        let inc_max = 0.5 / c;
        let fade_from = inc_max * 2.0_f64.powf(-LEAN_FADE_OCTAVES);
        levels[i] = Level {
            off,
            len,
            cap,
            inc_max: inc_max as f32,
            fade_from: fade_from as f32,
            fade_gain: (1.0 / (inc_max - fade_from)) as f32,
        };
        off += frames * len;
    }
    Layout {
        levels,
        count: octaves - first,
        per_octave: 1,
        first,
        frames,
        total: off,
        interp: FrameInterp::Linear,
        morph: WT_MORPH_NONE,
        real: frames,
    }
}

/// The layout of a table of `frames` frames whose source holds `harm` harmonics.
fn sized_layout(frames: usize, harm: usize) -> Layout {
    if frames <= WT_FRAMES {
        full_layout(frames, FrameInterp::Linear)
    } else {
        lean_layout(frames, harm)
    }
}

/// Bytes of the pyramid of a table of `frames` frames with `harm` harmonics.
pub fn sized_bytes(frames: usize, harm: usize) -> usize {
    let lay = sized_layout(frames.clamp(1, WT_MAX_FRAMES), harm);
    lay.total * 2 + lay.count * lay.frames * 4
}

/// Harmonics a source cycle of `cycle` samples holds (its Nyquist bin left out).
pub fn cycle_harmonics(cycle: usize) -> usize {
    (cycle.saturating_sub(1) / 2).clamp(1, SPEC_BINS - 1)
}

/// A built pyramid: per level, every frame as 16-bit samples, and per level and frame the value of
/// one sample step (the table's gain included).
pub struct SizedTable {
    pub frames: usize,
    pub harm: usize,
    /// The `WT_MORPH_*` that filled it (`WT_MORPH_NONE` when it holds its own frames only).
    pub morph: u32,
    /// Frames of the source it was made from.
    pub real: usize,
    pub data: Vec<i16>,
    pub scale: Vec<f32>,
}

/// The morph a table of `real` frames takes when `morph` is asked for: none for one frame, a full
/// table or an unknown mode.
pub fn effective_morph(morph: u32, real: usize) -> u32 {
    if morph < WT_MORPHS && real > 1 && real < WT_MAX_FRAMES {
        morph
    } else {
        WT_MORPH_NONE
    }
}

/// Harmonics `1..=harm` of one cycle of any length into frame `f` of `spec` (as `analyze_pair`).
fn dft_frame(src: &[f32], harm: usize, spec: &mut Spectra, f: usize, cos: &[f64], sin: &[f64]) {
    let n = src.len();
    let at = f * SPEC_BINS;
    spec.re[at..at + SPEC_BINS].fill(0.0);
    spec.im[at..at + SPEC_BINS].fill(0.0);
    for h in 1..=harm {
        let (mut re, mut im) = (0.0_f64, 0.0_f64);
        for (i, &v) in src.iter().enumerate() {
            let v = if v.is_finite() { v.clamp(-1e6, 1e6) as f64 } else { 0.0 };
            let k = (h * i) % n;
            re += v * cos[k];
            im -= v * sin[k];
        }
        spec.re[at + h] = (re / n as f64) as f32;
        spec.im[at + h] = (im / n as f64) as f32;
    }
}

impl SizedTable {
    /// Pyramid of `frames` frames of `cycle` samples each from `pcm`: DC removed, one gain for the
    /// table (its loudest frame, band-limited to 256 harmonics, peaks at 0.95). Cycles of a power
    /// of two up to 2048 samples are transformed as they are; others keep their harmonics up to
    /// 1023 through a direct transform. With a `WT_MORPH_*` other than none, a table of 2 to 255
    /// frames is filled to `WT_MAX_FRAMES` first. `None` when `pcm` holds no whole cycle.
    pub fn build(pcm: &[f32], frames: usize, cycle: usize, morph: u32) -> Option<Self> {
        if cycle < 2 {
            return None;
        }
        let real = frames.min(pcm.len() / cycle).min(WT_MAX_FRAMES);
        if real == 0 {
            return None;
        }
        let morph = effective_morph(morph, real);
        let frames = if morph == WT_MORPH_NONE { real } else { WT_MAX_FRAMES };
        let pow2 = cycle.is_power_of_two() && (4..=WT_MAX_CYCLE).contains(&cycle);
        let harm = cycle_harmonics(cycle);
        let lay = sized_layout(frames, harm);
        let even = real + real % 2;
        let mut padded = vec![0.0_f32; even * cycle];
        padded[..real * cycle].copy_from_slice(&pcm[..real * cycle]);
        let (mut re, mut im) = (vec![0.0_f32; FFT_MAX], vec![0.0_f32; FFT_MAX]);
        let mut src = Spectra::with_frames(even);
        src.harm = harm;
        if pow2 {
            for fa in (0..real).step_by(2) {
                analyze_pair(&padded, cycle, fa, &mut src, &mut re, &mut im);
            }
        } else {
            let (cos, sin): (Vec<f64>, Vec<f64>) = (0..cycle)
                .map(|k| {
                    let (s, c) = (std::f64::consts::TAU * k as f64 / cycle as f64).sin_cos();
                    (c, s)
                })
                .unzip();
            for f in 0..real {
                dft_frame(&padded[f * cycle..(f + 1) * cycle], harm, &mut src, f, &cos, &sin);
            }
        }
        drop(padded);
        let spec = if morph == WT_MORPH_NONE {
            src
        } else {
            let mut out = Spectra::with_frames(WT_MAX_FRAMES);
            morph_fill(&src, real, morph, &mut out);
            out
        };
        let mut data = vec![0_i16; lay.total];
        let mut scale = vec![0.0_f32; lay.count * frames];
        let mut top = 0.0_f32;
        for fa in (0..frames).step_by(2) {
            let nf = (frames - fa).min(2);
            let (p0, p1) = pair_peaks(&spec, fa, &mut re, &mut im);
            top = top.max(p0).max(if nf == 2 { p1 } else { 0.0 });
            for (k, lv) in lay.levels[..lay.count].iter().enumerate() {
                let n = lv.len;
                let (r, i) = (&mut re[..n], &mut im[..n]);
                synth_pair(&spec, Some(comp_table(n)), fa, lv.cap.min(harm), r, i);
                for (j, x) in [&*r, &*i].into_iter().enumerate().take(nf) {
                    let f = fa + j;
                    let peak = x.iter().fold(0.0_f32, |m, v| m.max(v.abs()));
                    let (step_v, inv) = if peak > 0.0 {
                        (peak / 32767.0, 32767.0 / peak)
                    } else {
                        (0.0, 0.0)
                    };
                    for (d, &v) in data[lv.off + f * n..][..n].iter_mut().zip(x) {
                        *d = (v * inv).round() as i16;
                    }
                    scale[k * frames + f] = step_v;
                }
            }
        }
        let g = if top > 1e-4 { PEAK_TARGET / top } else { 1.0 };
        for s in &mut scale {
            *s *= g;
        }
        Some(Self {
            frames,
            harm,
            morph,
            real,
            data,
            scale,
        })
    }
}

impl WavetableBank {
    /// A silent bank with the layout of a table of `frames` frames and `harm` harmonics; its
    /// content arrives through `sized_data` and `sized_scales`.
    fn sized_empty(name: &'static str, frames: usize, harm: usize, morph: u32, real: usize) -> Self {
        let mut lay = sized_layout(frames, harm);
        lay.morph = morph;
        lay.real = real;
        Self {
            name,
            data: std::iter::repeat(0_i16).take(lay.total).collect::<Arc<[i16]>>(),
            scale: vec![0.0_f32; lay.count * frames].into_boxed_slice(),
            lay,
        }
    }

    /// The bank of a built table.
    pub fn from_sized(name: &'static str, t: &SizedTable) -> Self {
        let frames = t.frames.clamp(1, WT_MAX_FRAMES);
        let mut bank = Self::sized_empty(name, frames, t.harm, t.morph, t.real.clamp(1, frames));
        if let Some(d) = Arc::get_mut(&mut bank.data) {
            let n = d.len().min(t.data.len());
            d[..n].copy_from_slice(&t.data[..n]);
        }
        let n = bank.scale.len().min(t.scale.len());
        bank.scale[..n].copy_from_slice(&t.scale[..n]);
        bank
    }
}

/// A sized table an engine's library holds, with the bank and generation it is the content of.
pub(super) struct SizedSlot {
    pub(super) bank: WavetableBank,
    pub(super) holds: (usize, u32),
}

/// A table on its way into user slot `slot`.
pub(super) struct Arriving {
    slot: usize,
    bank: WavetableBank,
    scaled: bool,
}

impl Arriving {
    pub(super) fn scale_len(&self) -> usize {
        self.bank.scale.len()
    }
}

impl Pool {
    /// The bank of pool index `s`: a pool slot, or past `POOL_SLOTS` a sized table.
    pub(super) fn slot_bank(&self, slot: Option<usize>) -> Option<&WavetableBank> {
        let s = slot?;
        match s.checked_sub(POOL_SLOTS) {
            None => self.slots.get(s).map(|x| &x.bank),
            Some(i) => self.sized.get(i)?.as_ref().map(|x| &x.bank),
        }
    }

    pub(super) fn slot_holds(&self, s: usize) -> Option<(usize, u32)> {
        match s.checked_sub(POOL_SLOTS) {
            None => self.slots.get(s)?.holds,
            Some(i) => self.sized.get(i)?.as_ref().map(|x| x.holds),
        }
    }

    /// Pool index of the sized table that is the current content of `bank`.
    pub(super) fn sized_ready(&self, bank: usize) -> Option<usize> {
        let id = (bank, self.gen[bank]);
        self.sized
            .iter()
            .position(|s| s.as_ref().is_some_and(|s| s.holds == id))
            .map(|i| POOL_SLOTS + i)
    }

    pub(super) fn sized_for(&self, bank: usize) -> Option<&WavetableBank> {
        self.slot_bank(self.sized_ready(bank))
    }

    /// Frees the sized tables that are no bank's content and that no lane plays. Message time only.
    fn sized_gc(&mut self) {
        for i in 0..self.sized.len() {
            let Some(s) = &self.sized[i] else { continue };
            let live = s.holds.1 == self.gen[s.holds.0];
            let idx = POOL_SLOTS + i;
            let played = self.lanes.iter().any(|l| l.cur == Some(idx) || l.old == Some(idx));
            if !live && !played {
                self.sized[i] = None;
            }
        }
    }

    /// Bytes of the sized tables held, leaving out the current content of `except`.
    fn sized_bytes_held(&self, except: usize) -> usize {
        let id = (except, self.gen[except]);
        self.sized
            .iter()
            .flatten()
            .filter(|s| s.holds != id)
            .map(|s| s.bank.level_bytes())
            .sum()
    }

    /// `bank` becomes the content of user slot `user`; lanes playing it crossfade to it.
    fn install_sized(&mut self, user: usize, bank: WavetableBank) -> bool {
        let b = NUM_WT_BANKS + user;
        match self.job {
            super::Job::Build { slot, bank: jb, .. } if jb == b => {
                self.slots[slot].holds = None;
                self.job = super::Job::Idle;
            }
            super::Job::Analyze { user: u, .. } if u == user => self.job = super::Job::Idle,
            _ => {}
        }
        self.pending[user] = false;
        self.sized_gc();
        let Some(i) = self.sized.iter().position(Option::is_none) else {
            return false;
        };
        self.gen[b] = self.gen[b].wrapping_add(1);
        self.sized[i] = Some(SizedSlot {
            bank,
            holds: (b, self.gen[b]),
        });
        self.sized_gc();
        true
    }
}

impl WavetableLibrary {
    /// Starts a table of `frames` frames with `harm` harmonics (`cycle_harmonics`) for user slot
    /// `slot`, made from `real` frames by `morph`; allocates its pyramid. Not for the audio
    /// callback. `SIZED_OVER_BUDGET` when an engine's sized tables would pass `SIZED_BUDGET` (the
    /// slot's current table not counted), `SIZED_INVALID` for a frame count of 0 or above
    /// `WT_MAX_FRAMES`, or a morph and frame counts `SizedTable::build` does not make.
    pub fn sized_begin(&mut self, slot: usize, frames: usize, harm: usize, morph: u32, real: usize) -> u32 {
        self.epoch = self.epoch.wrapping_add(1);
        self.rev = self.rev.wrapping_add(1);
        self.arriving = None;
        if frames == 0 || frames > WT_MAX_FRAMES {
            return SIZED_INVALID;
        }
        let made = if morph == WT_MORPH_NONE {
            real == frames
        } else {
            frames == WT_MAX_FRAMES && effective_morph(morph, real) == morph
        };
        if !made {
            return SIZED_INVALID;
        }
        let slot = slot.min(NUM_WT_USER_SLOTS - 1);
        let harm = harm.clamp(1, SPEC_BINS - 1);
        if let Some(p) = self.pool.as_deref_mut() {
            p.sized_gc();
            if p.sized_bytes_held(NUM_WT_BANKS + slot) + sized_bytes(frames, harm) > SIZED_BUDGET {
                return SIZED_OVER_BUDGET;
            }
        }
        let name = super::bank_name(NUM_WT_BANKS + slot);
        self.arriving = Some(Box::new(Arriving {
            slot,
            bank: WavetableBank::sized_empty(name, frames, harm, morph, real),
            scaled: false,
        }));
        SIZED_OK
    }

    /// Samples `at..at + n` of the arriving pyramid, to be written; `None` past its end.
    pub fn sized_data(&mut self, at: usize, n: usize) -> Option<&mut [i16]> {
        self.epoch = self.epoch.wrapping_add(1);
        self.rev = self.rev.wrapping_add(1);
        let a = self.arriving.as_deref_mut()?;
        let d = Arc::get_mut(&mut a.bank.data)?;
        d.get_mut(at..at.checked_add(n)?)
    }

    /// Samples in the arriving pyramid.
    pub fn sized_len(&self) -> usize {
        self.arriving.as_deref().map_or(0, |a| a.bank.data.len())
    }

    /// The step values of the arriving pyramid (`levels x frames`); false when the count is wrong
    /// or a value is not finite.
    pub fn sized_scales(&mut self, v: &[f32]) -> bool {
        self.epoch = self.epoch.wrapping_add(1);
        self.rev = self.rev.wrapping_add(1);
        let Some(a) = self.arriving.as_deref_mut() else {
            return false;
        };
        if v.len() != a.bank.scale.len() || !v.iter().all(|x| x.is_finite()) {
            return false;
        }
        a.bank.scale.copy_from_slice(v);
        a.scaled = true;
        true
    }

    /// Makes the arriving table its slot's content. Not for the audio callback.
    pub fn sized_commit(&mut self) -> bool {
        self.epoch = self.epoch.wrapping_add(1);
        self.rev = self.rev.wrapping_add(1);
        let Some(a) = self.arriving.take() else {
            return false;
        };
        if !a.scaled {
            return false;
        }
        let Arriving { slot, bank, .. } = *a;
        match self.pool.as_deref_mut() {
            Some(p) => p.install_sized(slot, bank),
            None => {
                self.banks[NUM_WT_BANKS + slot] = bank;
                true
            }
        }
    }

    /// `sized_begin`, the whole pyramid and `sized_commit` at once.
    pub fn set_user_sized(&mut self, slot: usize, t: &SizedTable) -> u32 {
        self.epoch = self.epoch.wrapping_add(1);
        self.rev = self.rev.wrapping_add(1);
        let r = self.sized_begin(slot, t.frames, t.harm, t.morph, t.real);
        if r != SIZED_OK {
            return r;
        }
        let n = self.sized_len();
        match self.sized_data(0, n) {
            Some(d) if t.data.len() == n => d.copy_from_slice(&t.data),
            _ => return SIZED_INVALID,
        }
        if !self.sized_scales(&t.scale) || !self.sized_commit() {
            return SIZED_INVALID;
        }
        SIZED_OK
    }

    /// Frames of bank `bank` as it plays now.
    pub fn frames(&self, bank: usize) -> usize {
        self.with_bank(bank, WT_FRAMES, WavetableBank::frames)
    }

    /// The `WT_MORPH_*` that filled bank `bank` as it plays now.
    pub fn morph(&self, bank: usize) -> u32 {
        self.with_bank(bank, WT_MORPH_NONE, WavetableBank::morph)
    }

    /// Frames bank `bank` was made from (its own frames before a morph filled it).
    pub fn real_frames(&self, bank: usize) -> usize {
        self.with_bank(bank, WT_FRAMES, WavetableBank::real_frames)
    }

    /// `get` of bank `bank` as it plays now; `none` for a bank an engine's library keeps as spectra.
    fn with_bank<T>(&self, bank: usize, none: T, get: fn(&WavetableBank) -> T) -> T {
        match self.pool.as_deref() {
            None => get(self.bank(bank)),
            Some(p) => p.sized_for(bank.min(NUM_WT_ALL - 1)).map_or(none, get),
        }
    }
}

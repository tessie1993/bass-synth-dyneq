//! Band-limited wavetable banks.
//!
//! A bank holds `WT_FRAMES` morphing frames. Each frame is stored as `WT_LEVELS` band-limited
//! copies, three per octave, from its full spectrum down to the fundamental alone. Playback picks
//! the copy from the phase increment, fades into the next one before a harmonic can pass Nyquist,
//! reads samples through a cubic B-spline whose droop is cancelled in the stored spectra, and
//! morphs frames with a Catmull-Rom spline. One gain per table keeps the relative level of its
//! frames, and a harmonic has the same level at every pitch. Copies are stored as 16-bit samples
//! with one scale per copy and frame.
//!
//! An engine's library keeps every bank as the gained spectra of its frames and holds level
//! pyramids only in a small pool, for the banks its oscillators play. A pyramid is built a slice at
//! a time from block processing; an oscillator keeps its previous bank until the new pyramid is
//! complete, then crossfades to it.

use std::f32::consts::{FRAC_PI_2, TAU};
use std::sync::{Arc, OnceLock};

mod morph;
#[cfg(test)]
mod morph_tests;
mod sized;
#[cfg(test)]
mod sized_tests;
mod transfer;

pub(crate) use morph::{as_taken as morph_as_taken, between as morph_between};
pub use morph::{
    morph_slot, WT_MORPHS, WT_MORPH_CROSSFADE, WT_MORPH_NONE, WT_MORPH_SPECTRAL, WT_MORPH_ZERO_ALL, WT_MORPH_ZERO_FUND,
};
pub use sized::{
    cycle_harmonics, effective_morph, sized_bytes, SizedTable, SIZED_BUDGET, SIZED_INVALID, SIZED_OK,
    SIZED_OVER_BUDGET, WT_MAX_CYCLE, WT_MAX_FRAMES,
};
pub use transfer::{transfer_accepted, transfer_reason, view_frames, TransferPlan, TRANSFER_DONE, VIEW_MAX};

/// Samples per frame of a table passed to `from_table` / `set_user_slot`.
pub const WT_SIZE: usize = 1024;
pub const WT_MASK: usize = WT_SIZE - 1;
pub const WT_FRAMES: usize = 16;
pub const NUM_WT_BANKS: usize = 8;
pub const NUM_WT_USER_SLOTS: usize = 4;
/// The factory banks, then the user slots.
pub const NUM_WT_ALL: usize = NUM_WT_BANKS + NUM_WT_USER_SLOTS;
/// Oscillators an engine's library serves, each through its own lane.
pub const NUM_WT_LANES: usize = 3;
const FACTORY_NAMES: [&str; NUM_WT_BANKS] = [
    "Basic Shapes",
    "Analog Bass",
    "Monster Growl",
    "Reese Detune",
    "FM Metallic",
    "Acid 303",
    "Sub Harmonic",
    "Digital Brutal",
];
const USER_BANK_NAMES: [&str; NUM_WT_USER_SLOTS] = ["User", "Pack A", "Pack B", "Pack C"];

const LEVELS_PER_OCTAVE: usize = 3;
const TOP_LOG2: usize = 10;
/// Band-limited copies per frame: level `k` keeps harmonics up to `1024 * 2^(-k/3)`.
pub const WT_LEVELS: usize = TOP_LOG2 * LEVELS_PER_OCTAVE + 1;
/// Samples per frame of the built-in tables.
const FACTORY_SIZE: usize = 2048;
const SPEC_BINS: usize = FACTORY_SIZE / 2;
const MAX_LEVEL_LEN: usize = 4096;
const MIN_LEVEL_LEN: usize = 256;
/// Shortest level of any layout (the lean levels of tables with many frames).
const COMP_MIN_LEN: usize = 64;
/// Level lengths `COMP_MIN_LEN` to `MAX_LEVEL_LEN`.
const LEN_CLASSES: usize = 7;
/// A level stores at least this many samples per cycle of its top harmonic, up to `MAX_LEVEL_LEN`.
const LEVEL_OVERSAMPLE: usize = 12;
/// Share of each level's pitch range, in levels, spent fading into the next one.
const FADE_SPAN: f64 = 0.5;
/// A crossfading read this close to a frame, in frames, reads that frame alone.
const FRAME_SNAP: f32 = 1e-4;
/// The loudest frame of a table, band-limited to `NORM_HARMONICS`, peaks at `PEAK_TARGET`.
const NORM_HARMONICS: usize = 256;
const NORM_LEN: usize = 1024;
const PEAK_TARGET: f32 = 0.95;
const FFT_MAX: usize = MAX_LEVEL_LEN;
const PAIRS: usize = WT_FRAMES / 2;
/// Units of a pyramid build: step `k * PAIRS + p` makes frames `2p` and `2p + 1` of level `k`.
const BUILD_STEPS: usize = WT_LEVELS * PAIRS;

/// Bank index an engine gives the params of oscillator `lane`: its reads go through the lane.
const LANE_BASE: usize = 1 << 20;
/// Pyramids an engine's library holds: one per lane and one to build into.
const POOL_SLOTS: usize = NUM_WT_LANES + 1;
/// Seconds an oscillator crossfades from its previous bank once the new pyramid is complete.
const XFADE_S: f32 = 0.02;
/// Seconds an oscillator takes to move between stepped and smooth frame reads when its WT POS
/// smoothing is switched under a note.
pub const WT_SMOOTH_S: f32 = 0.02;
/// Build work, in `synth_cost` units, granted per second of audio: one 4096-point pair (an
/// estimated 100 us in wasm) per 128 samples at 48 kHz.
const BUILD_RATE: f64 = 24_576_000.0;
/// The grant while nothing sounds.
const IDLE_BUILD_SCALE: f64 = 4.0;

/// The bank index under which an engine's oscillator `lane` reads its lane.
pub const fn lane_index(lane: usize) -> usize {
    LANE_BASE + lane
}

#[derive(Clone, Copy)]
struct Level {
    off: usize,
    len: usize,
    cap: usize,
    /// Largest phase increment that keeps harmonic `cap` at or below Nyquist.
    inc_max: f32,
    fade_from: f32,
    fade_gain: f32,
}

impl Level {
    const ZERO: Self = Self {
        off: 0,
        len: 0,
        cap: 0,
        inc_max: 0.0,
        fade_from: 0.0,
        fade_gain: 0.0,
    };
}

/// How a read between two frames weighs them.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum FrameInterp {
    /// Catmull-Rom over four frames: the 16-frame banks, whose morph is part of the bank.
    Cubic,
    /// Tables kept at their own frame count: the nearest frame alone, or with the oscillator's
    /// smoothing on, a crossfade of the two neighbouring frames.
    Linear,
}

#[derive(Clone, Copy)]
struct Layout {
    levels: [Level; WT_LEVELS],
    /// Levels in use.
    count: usize,
    per_octave: usize,
    /// Octave step of level 0 (levels above it would hold the same harmonics).
    first: usize,
    frames: usize,
    total: usize,
    interp: FrameInterp,
    /// `WT_MORPH_*` that filled the table, and the frames it was filled from.
    morph: u32,
    real: usize,
}

/// Three levels per octave, each at least `LEVEL_OVERSAMPLE` samples per cycle of its top harmonic
/// up to `MAX_LEVEL_LEN`: the factory and 16-frame user banks.
fn full_layout(frames: usize, interp: FrameInterp) -> Layout {
    let mut levels = [Level::ZERO; WT_LEVELS];
    let mut off = 0;
    for (k, lv) in levels.iter_mut().enumerate() {
        let c = (1usize << TOP_LOG2) as f64 * 2.0_f64.powf(-(k as f64) / LEVELS_PER_OCTAVE as f64);
        let cap = ((c + 1e-6) as usize).clamp(1, SPEC_BINS - 1);
        let len = (LEVEL_OVERSAMPLE * cap)
            .next_power_of_two()
            .clamp(MIN_LEVEL_LEN, MAX_LEVEL_LEN);
        let inc_max = 0.5 / c;
        let fade_from = inc_max * 2.0_f64.powf(-FADE_SPAN / LEVELS_PER_OCTAVE as f64);
        *lv = Level {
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
        count: WT_LEVELS,
        per_octave: LEVELS_PER_OCTAVE,
        first: 0,
        frames,
        total: off,
        interp,
        morph: WT_MORPH_NONE,
        real: frames,
    }
}

fn layout() -> &'static Layout {
    static LAYOUT: OnceLock<Layout> = OnceLock::new();
    LAYOUT.get_or_init(|| full_layout(WT_FRAMES, FrameInterp::Cubic))
}

/// Whether level `k` of a source holding `harm` harmonics equals level `k - 1`.
fn level_repeats(lay: &Layout, k: usize, harm: usize) -> bool {
    k > 0 && {
        let (a, b) = (&lay.levels[k - 1], &lay.levels[k]);
        a.len == b.len && a.cap.min(harm) == b.cap.min(harm)
    }
}

/// Estimated work of synthesizing a pair of frames at `n` points: the transform and three passes.
fn synth_cost(n: usize) -> u32 {
    (n * (n.trailing_zeros() as usize + 4)) as u32
}

fn step_cost(step: usize, harm: usize) -> u32 {
    let lay = layout();
    let k = step / PAIRS;
    let n = lay.levels[k].len;
    if level_repeats(lay, k, harm) {
        (2 * n) as u32
    } else {
        synth_cost(n)
    }
}

/// The factors that cancel the B-spline read's sinc^4 droop at each harmonic of a level of length `n`.
fn comp_table(n: usize) -> &'static [f32] {
    static COMP: OnceLock<Vec<f32>> = OnceLock::new();
    let all = COMP.get_or_init(|| {
        let mut v = vec![0.0_f32; LEN_CLASSES * SPEC_BINS];
        for j in 0..LEN_CLASSES {
            let n = COMP_MIN_LEN << j;
            for h in 1..SPEC_BINS.min(n / 2) {
                let x = std::f64::consts::PI * h as f64 / n as f64;
                let s = x.sin() / x;
                v[j * SPEC_BINS + h] = (1.0 / (s * s * s * s)) as f32;
            }
        }
        v
    });
    let j = (n / COMP_MIN_LEN).trailing_zeros() as usize;
    &all[j * SPEC_BINS..][..SPEC_BINS]
}

struct WtFftPlan {
    sin_tbl: Vec<f32>,
    cos_tbl: Vec<f32>,
}

fn plan() -> &'static WtFftPlan {
    static PLAN: OnceLock<WtFftPlan> = OnceLock::new();
    PLAN.get_or_init(WtFftPlan::new)
}

impl WtFftPlan {
    fn new() -> Self {
        let mut sin_tbl = Vec::with_capacity(FFT_MAX);
        let mut cos_tbl = Vec::with_capacity(FFT_MAX);
        for i in 0..FFT_MAX {
            let (s, c) = (std::f64::consts::TAU * i as f64 / FFT_MAX as f64).sin_cos();
            sin_tbl.push(s as f32);
            cos_tbl.push(c as f32);
        }
        Self { sin_tbl, cos_tbl }
    }

    /// `sin(2 pi i / FACTORY_SIZE)`.
    #[inline(always)]
    fn sin_i(&self, i: usize) -> f32 {
        self.sin_tbl[(i * (FFT_MAX / FACTORY_SIZE)) & (FFT_MAX - 1)]
    }

    #[inline(always)]
    fn sin_phase(&self, phase_turns: f32) -> f32 {
        let p = phase_turns.rem_euclid(1.0) * (FFT_MAX as f32);
        let i0 = (p as usize) & (FFT_MAX - 1);
        let i1 = (i0 + 1) & (FFT_MAX - 1);
        let frac = p - p.floor();
        self.sin_tbl[i0] + (self.sin_tbl[i1] - self.sin_tbl[i0]) * frac
    }

    /// In-place transform of `re.len()` points (a power of two up to `FFT_MAX`), unscaled both ways.
    fn fft(&self, re: &mut [f32], im: &mut [f32], inverse: bool) {
        let n = re.len();
        debug_assert!(n.is_power_of_two() && n <= FFT_MAX && im.len() == n);
        let mut j = 0usize;
        for i in 1..n {
            let mut bit = n >> 1;
            while j & bit != 0 {
                j ^= bit;
                bit >>= 1;
            }
            j |= bit;
            if i < j {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let sign = if inverse { 1.0_f32 } else { -1.0_f32 };
        let mut len = 2usize;
        while len <= n {
            let half = len >> 1;
            let stride = FFT_MAX / len;
            let mut i = 0usize;
            while i < n {
                for k in 0..half {
                    let tw = k * stride;
                    let w_re = self.cos_tbl[tw];
                    let w_im = sign * self.sin_tbl[tw];
                    let a = i + k;
                    let b = a + half;
                    let u_re = re[a];
                    let u_im = im[a];
                    let b_re = re[b];
                    let b_im = im[b];
                    let v_re = b_re * w_re - b_im * w_im;
                    let v_im = b_re * w_im + b_im * w_re;
                    re[a] = u_re + v_re;
                    im[a] = u_im + v_im;
                    re[b] = u_re - v_re;
                    im[b] = u_im - v_im;
                }
                i += len;
            }
            len <<= 1;
        }
    }
}

/// The gained spectra of a table's frames: harmonic `h` of frame `f` at `f * SPEC_BINS + h`.
struct Spectra {
    re: Vec<f32>,
    im: Vec<f32>,
    /// Highest harmonic the source can hold.
    harm: usize,
}

impl Spectra {
    fn new() -> Self {
        Self::with_frames(WT_FRAMES)
    }

    fn with_frames(frames: usize) -> Self {
        Self {
            re: vec![0.0; frames * SPEC_BINS],
            im: vec![0.0; frames * SPEC_BINS],
            harm: 0,
        }
    }

    fn copy_from(&mut self, other: &Spectra) {
        self.re.copy_from_slice(&other.re);
        self.im.copy_from_slice(&other.im);
        self.harm = other.harm;
    }
}

/// Work buffers of a table build, allocated once so a build allocates nothing.
struct WtScratch {
    spec: Spectra,
    re: Vec<f32>,
    im: Vec<f32>,
}

impl WtScratch {
    fn new() -> Self {
        Self {
            spec: Spectra::new(),
            re: vec![0.0; FFT_MAX],
            im: vec![0.0; FFT_MAX],
        }
    }
}

/// Frames `fa` and `fa + 1` of `src` (`len` samples each, a power of two up to `FACTORY_SIZE`)
/// into `spec`, not yet gained.
fn analyze_pair(src: &[f32], len: usize, fa: usize, spec: &mut Spectra, re: &mut [f32], im: &mut [f32]) {
    let (r, i) = (&mut re[..len], &mut im[..len]);
    for (d, &s) in r.iter_mut().zip(&src[fa * len..(fa + 1) * len]) {
        *d = if s.is_finite() { s.clamp(-1e6, 1e6) } else { 0.0 };
    }
    for (d, &s) in i.iter_mut().zip(&src[(fa + 1) * len..(fa + 2) * len]) {
        *d = if s.is_finite() { s.clamp(-1e6, 1e6) } else { 0.0 };
    }
    plan().fft(r, i, false);
    let harm = len / 2 - 1;
    let scale = 0.5 / len as f32;
    let (a, b) = (fa * SPEC_BINS, (fa + 1) * SPEC_BINS);
    for k in 1..=harm {
        let m = len - k;
        spec.re[a + k] = scale * (r[k] + r[m]);
        spec.im[a + k] = scale * (i[k] - i[m]);
        spec.re[b + k] = scale * (i[k] + i[m]);
        spec.im[b + k] = scale * (r[m] - r[k]);
    }
    for at in [a, b] {
        spec.re[at + harm + 1..at + SPEC_BINS].fill(0.0);
        spec.im[at + harm + 1..at + SPEC_BINS].fill(0.0);
    }
}

/// Peaks of frames `fa` and `fa + 1` band-limited to `NORM_HARMONICS`.
fn pair_peaks(spec: &Spectra, fa: usize, re: &mut [f32], im: &mut [f32]) -> (f32, f32) {
    let (r, i) = (&mut re[..NORM_LEN], &mut im[..NORM_LEN]);
    synth_pair(spec, None, fa, NORM_HARMONICS.min(spec.harm), r, i);
    let peak = |x: &[f32]| x.iter().fold(0.0_f32, |m, v| m.max(v.abs()));
    (peak(r), peak(i))
}

/// `each` levels every frame to the same peak; otherwise one gain serves the table.
fn apply_gains(spec: &mut Spectra, peaks: &[f32; WT_FRAMES], each: bool) {
    let top = peaks.iter().fold(0.0_f32, |m, &p| m.max(p));
    for (f, &p) in peaks.iter().enumerate() {
        let p = if each { p } else { top };
        let g = if p > 1e-4 { PEAK_TARGET / p } else { 1.0 };
        let span = f * SPEC_BINS..(f + 1) * SPEC_BINS;
        for v in spec.re[span.clone()].iter_mut().chain(spec.im[span].iter_mut()) {
            *v *= g;
        }
    }
}

/// `WT_FRAMES` frames of `len` samples into gained spectra, DC removed.
fn analyze(src: &[f32], len: usize, each: bool, spec: &mut Spectra, re: &mut [f32], im: &mut [f32]) {
    spec.harm = len / 2 - 1;
    for fa in (0..WT_FRAMES).step_by(2) {
        analyze_pair(src, len, fa, spec, re, im);
    }
    let mut peaks = [0.0_f32; WT_FRAMES];
    for fa in (0..WT_FRAMES).step_by(2) {
        (peaks[fa], peaks[fa + 1]) = pair_peaks(spec, fa, re, im);
    }
    apply_gains(spec, &peaks, each);
}

/// Frames `fa` and `fa + 1` into `re` and `im`: harmonics `1..=cap` of their spectra, scaled per
/// harmonic by `comp`.
fn synth_pair(spec: &Spectra, comp: Option<&[f32]>, fa: usize, cap: usize, re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    re.fill(0.0);
    im.fill(0.0);
    let (a, b) = (fa * SPEC_BINS, (fa + 1) * SPEC_BINS);
    for h in 1..=cap {
        let c = comp.map_or(1.0, |c| c[h]);
        let (ar, ai) = (spec.re[a + h] * c, spec.im[a + h] * c);
        let (br, bi) = (spec.re[b + h] * c, spec.im[b + h] * c);
        let m = n - h;
        re[h] = ar - bi;
        im[h] = ai + br;
        re[m] = ar + bi;
        im[m] = br - ai;
    }
    plan().fft(re, im, true);
}

/// Frame `f` of `spec` at `out.len()` evenly spaced phases.
fn spectral_preview(spec: &Spectra, f: usize, out: &mut [f32]) {
    const N: usize = 2 * SPEC_BINS;
    let (mut re, mut im) = ([0.0_f32; N], [0.0_f32; N]);
    let a = f.min(WT_FRAMES - 1) * SPEC_BINS;
    for h in 1..=spec.harm.min(SPEC_BINS - 1) {
        let (r, i) = (spec.re[a + h], spec.im[a + h]);
        re[h] = r;
        im[h] = i;
        re[N - h] = r;
        im[N - h] = -i;
    }
    plan().fft(&mut re, &mut im, true);
    let step = N as f32 / out.len().max(1) as f32;
    for (j, o) in out.iter_mut().enumerate() {
        let x = j as f32 * step;
        let i0 = x as usize;
        let t = x - i0 as f32;
        let (v0, v1) = (re[i0 & (N - 1)], re[(i0 + 1) & (N - 1)]);
        *o = v0 + (v1 - v0) * t;
    }
}

/// Where a read lands: up to two adjacent levels and up to four frames, with their weights.
#[derive(Clone, Copy)]
pub struct WtCursor {
    level: [(usize, usize); 2],
    mix: [f32; 2],
    frame: [usize; 4],
    /// Per level and frame: the level's mix, the frame's weight, the read's gain and the frame's
    /// sample scale.
    w: [[f32; 4]; 2],
}

impl WtCursor {
    const SILENT: Self = Self {
        level: [(0, MIN_LEVEL_LEN); 2],
        mix: [0.0; 2],
        frame: [0; 4],
        w: [[0.0; 4]; 2],
    };
}

#[derive(Clone)]
pub struct WavetableBank {
    pub name: &'static str,
    /// Per level, `WT_FRAMES` frames of that level's length.
    data: Arc<[i16]>,
    /// Per level, per frame: the value of one sample step.
    scale: Box<[f32]>,
    lay: Layout,
}

impl WavetableBank {
    fn empty(name: &'static str) -> Self {
        let lay = *layout();
        Self {
            name,
            data: Arc::from(vec![0_i16; lay.total]),
            scale: vec![0.0_f32; WT_LEVELS * WT_FRAMES].into_boxed_slice(),
            lay,
        }
    }

    fn from_spectra(name: &'static str, spec: &Spectra, re: &mut [f32], im: &mut [f32]) -> Self {
        let mut bank = Self::empty(name);
        bank.build_all(spec, re, im);
        bank
    }

    /// One unit of a build from `spec` (see `BUILD_STEPS`). Levels build in order, so a level that
    /// repeats the one before copies it.
    fn build_step(&mut self, spec: &Spectra, step: usize, re: &mut [f32], im: &mut [f32]) {
        let lay = &self.lay;
        let (k, fa) = (step / PAIRS, 2 * (step % PAIRS));
        let lv = lay.levels[k];
        let n = lv.len;
        let Some(data) = Arc::get_mut(&mut self.data) else {
            return;
        };
        if level_repeats(lay, k, spec.harm) {
            let from = lay.levels[k - 1].off + fa * n;
            data.copy_within(from..from + 2 * n, lv.off + fa * n);
            for f in [fa, fa + 1] {
                self.scale[k * WT_FRAMES + f] = self.scale[(k - 1) * WT_FRAMES + f];
            }
            return;
        }
        let (r, i) = (&mut re[..n], &mut im[..n]);
        synth_pair(spec, Some(comp_table(n)), fa, lv.cap.min(spec.harm), r, i);
        for (f, x) in [(fa, &*r), (fa + 1, &*i)] {
            let peak = x.iter().fold(0.0_f32, |m, v| m.max(v.abs()));
            let (step_v, inv) = if peak > 0.0 {
                (peak / 32767.0, 32767.0 / peak)
            } else {
                (0.0, 0.0)
            };
            for (d, &v) in data[lv.off + f * n..][..n].iter_mut().zip(x) {
                *d = (v * inv).round() as i16;
            }
            self.scale[k * WT_FRAMES + f] = step_v;
        }
    }

    fn build_all(&mut self, spec: &Spectra, re: &mut [f32], im: &mut [f32]) {
        for step in 0..BUILD_STEPS {
            self.build_step(spec, step, re, im);
        }
    }

    /// Replaces the content in place.
    fn rebuild(&mut self, spec: &Spectra, re: &mut [f32], im: &mut [f32]) {
        if Arc::get_mut(&mut self.data).is_none() {
            let own: Arc<[i16]> = Arc::from(&self.data[..]);
            self.data = own;
        }
        self.build_all(spec, re, im);
    }

    fn private_copy(&self, name: &'static str) -> Self {
        Self {
            name,
            data: Arc::from(&self.data[..]),
            scale: self.scale.clone(),
            lay: self.lay,
        }
    }

    /// Frames of the table.
    pub fn frames(&self) -> usize {
        self.lay.frames
    }

    /// How reads between frames weigh them.
    pub fn interp(&self) -> FrameInterp {
        self.lay.interp
    }

    /// The `WT_MORPH_*` that filled the table.
    pub fn morph(&self) -> u32 {
        self.lay.morph
    }

    /// Frames the table was made from: its own frames, or those a morph filled it from.
    pub fn real_frames(&self) -> usize {
        self.lay.real
    }

    fn level_bytes(&self) -> usize {
        self.data.len() * std::mem::size_of::<i16>() + self.scale.len() * std::mem::size_of::<f32>()
    }

    /// Levels and frames for a read at frame position `wt_pos` in [0, 1] and phase increment `inc`
    /// (cycles per sample, after every pitch modulation). No level it names holds a harmonic that
    /// `inc` would put above Nyquist; from half a cycle per sample up the read is silent.
    /// A table kept at its own frame count steps from frame to frame (the nearest one sounds).
    #[inline(always)]
    pub fn cursor(&self, wt_pos: f32, inc: f32) -> WtCursor {
        self.cursor_scaled(wt_pos, inc, 1.0, 0.0)
    }

    /// `cursor` with WT POS smoothing `smooth` in [0, 1]: at 1 a table kept at its own frame count
    /// crossfades the two frames around `wt_pos`, at 0 it steps; between, the weights move from one
    /// to the other. The 16-frame banks read the same at any `smooth`.
    #[inline(always)]
    pub fn cursor_smooth(&self, wt_pos: f32, inc: f32, smooth: f32) -> WtCursor {
        self.cursor_scaled(wt_pos, inc, 1.0, smooth)
    }

    /// `cursor_smooth`, with the read scaled by `gain`.
    #[inline(always)]
    fn cursor_scaled(&self, wt_pos: f32, inc: f32, gain: f32, smooth: f32) -> WtCursor {
        let lay = &self.lay;
        let levels = &lay.levels;
        let mut cur = WtCursor::SILENT;
        let a = inc.abs();
        if !(a < 0.5) {
            return cur;
        }
        let last = lay.count - 1;
        let octave = ((a.to_bits() >> 23) & 0xff) as i32 - 126 + TOP_LOG2 as i32;
        let mut k = (octave * lay.per_octave as i32 - lay.first as i32).clamp(0, last as i32) as usize;
        while k < last && a > levels[k].inc_max {
            k += 1;
        }
        let lv = &levels[k];
        let fade = if a > lv.fade_from {
            ((a - lv.fade_from) * lv.fade_gain).min(1.0)
        } else {
            0.0
        };
        let k1 = (k + 1).min(last);
        let mix = [1.0 - fade, if k1 > k { fade } else { 0.0 }];

        let frames = lay.frames;
        let pos = if wt_pos >= 0.0 { wt_pos.min(1.0) } else { 0.0 };
        let fp = pos * (frames - 1) as f32;
        let f = (fp as usize).min(frames - 1);
        let t = fp - f as f32;
        let mut fw = [0.0, 1.0, 0.0, 0.0];
        match lay.interp {
            FrameInterp::Cubic => {
                cur.frame = [f.saturating_sub(1), f, (f + 1).min(frames - 1), (f + 2).min(frames - 1)];
                if t > 0.0 {
                    let t2 = t * t;
                    let t3 = t2 * t;
                    fw = [
                        -0.5 * t3 + t2 - 0.5 * t,
                        1.5 * t3 - 2.5 * t2 + 1.0,
                        -1.5 * t3 + 2.0 * t2 + 0.5 * t,
                        0.5 * t3 - 0.5 * t2,
                    ];
                }
            }
            FrameInterp::Linear => {
                let r = fp.round();
                let (f, t) = if (fp - r).abs() < FRAME_SNAP {
                    ((r as usize).min(frames - 1), 0.0)
                } else {
                    (f, t)
                };
                let near = if t >= 0.5 { 1.0 } else { 0.0 };
                let tw = if smooth >= 1.0 {
                    t
                } else if smooth > 0.0 {
                    near + smooth * (t - near)
                } else {
                    near
                };
                cur.frame = [f, f, (f + 1).min(frames - 1), f];
                fw = [0.0, 1.0 - tw, tw, 0.0];
            }
        }
        for (l, &kl) in [k, k1].iter().enumerate() {
            let lv = &levels[kl];
            cur.level[l] = (lv.off, lv.len);
            cur.mix[l] = mix[l];
            let g = gain * mix[l];
            let sc = &self.scale[kl * frames..][..frames];
            for ((w, &fwj), &fr) in cur.w[l].iter_mut().zip(&fw).zip(&cur.frame) {
                *w = g * fwj * sc[fr];
            }
        }
        cur
    }

    /// The table at `phase` (cycles; any real value) for a cursor of this bank.
    #[inline(always)]
    pub fn read(&self, cur: &WtCursor, phase: f32) -> f32 {
        const SIXTH: f32 = 1.0 / 6.0;
        let ph = phase - phase.floor();
        let data: &[i16] = &self.data;
        let mut out = 0.0_f32;
        for ((&(off, len), &mix), w) in cur.level.iter().zip(&cur.mix).zip(&cur.w) {
            if mix == 0.0 {
                continue;
            }
            let mask = len - 1;
            let x = ph * len as f32;
            let i = x as usize;
            let t = x - i as f32;
            let (i0, i1, i2, i3) = ((i + mask) & mask, i & mask, (i + 1) & mask, (i + 2) & mask);
            let u = 1.0 - t;
            let t2 = t * t;
            let t3 = t2 * t;
            let b0 = u * u * u * SIXTH;
            let b1 = (3.0 * t3 - 6.0 * t2 + 4.0) * SIXTH;
            let b2 = (-3.0 * t3 + 3.0 * t2 + 3.0 * t + 1.0) * SIXTH;
            let b3 = t3 * SIXTH;
            for (&frame, &wf) in cur.frame.iter().zip(w) {
                if wf == 0.0 {
                    continue;
                }
                let s = &data[off + frame * len..][..len];
                out += wf * (b0 * s[i0] as f32 + b1 * s[i1] as f32 + b2 * s[i2] as f32 + b3 * s[i3] as f32);
            }
        }
        out
    }

    /// Sample at phase `phase` (cycles), frame position `wt_pos` in [0, 1] and playback frequency `freq_hz`.
    #[inline(always)]
    pub fn sample(&self, phase: f32, wt_pos: f32, freq_hz: f32, sample_rate: f32) -> f32 {
        self.read(&self.cursor(wt_pos, freq_hz / sample_rate), phase)
    }

    /// Bank from `WT_FRAMES * WT_SIZE` raw samples: DC removed per frame, one gain for the table.
    pub fn from_table(name: &'static str, data: &[f32]) -> Self {
        let mut src = vec![0.0_f32; WT_FRAMES * WT_SIZE];
        let n = data.len().min(src.len());
        src[..n].copy_from_slice(&data[..n]);
        let mut sc = WtScratch::new();
        analyze(&src, WT_SIZE, false, &mut sc.spec, &mut sc.re, &mut sc.im);
        Self::from_spectra(name, &sc.spec, &mut sc.re, &mut sc.im)
    }

    /// One full-bandwidth frame at `out.len()` evenly spaced phases, for the waveform displays.
    pub fn preview_frame(&self, frame_idx: usize, out: &mut [f32]) {
        let f = frame_idx.min(self.lay.frames - 1);
        let top = &self.lay.levels[0];
        let mut cur = WtCursor::SILENT;
        cur.level = [(top.off, top.len); 2];
        cur.mix = [1.0, 0.0];
        cur.frame = [f; 4];
        cur.w[0] = [0.0, self.scale[f], 0.0, 0.0];
        let n = out.len().max(1) as f32;
        for (i, slot) in out.iter_mut().enumerate() {
            *slot = self.read(&cur, i as f32 / n);
        }
    }
}

/// What an oscillator reads: one bank, or the bank it leaves and the bank it enters, crossfading.
#[derive(Clone, Copy)]
pub struct WtView<'a> {
    a: Option<&'a WavetableBank>,
    b: Option<&'a WavetableBank>,
    /// Weight of `b`; `a` gets the rest.
    wb: f32,
    epoch: u32,
}

/// What a cursor of a view was taken from: equal keys read the same tables.
pub type WtViewKey = (usize, usize, u32, u32);

#[derive(Clone, Copy)]
pub struct WtViewCursor {
    a: WtCursor,
    b: WtCursor,
}

impl WtViewCursor {
    pub const SILENT: Self = Self {
        a: WtCursor::SILENT,
        b: WtCursor::SILENT,
    };
}

impl<'a> WtView<'a> {
    fn one(a: Option<&'a WavetableBank>) -> Self {
        Self {
            a,
            b: None,
            wb: 0.0,
            epoch: 0,
        }
    }

    pub fn key(&self) -> WtViewKey {
        let at = |b: Option<&WavetableBank>| b.map_or(0, |b| b as *const WavetableBank as usize);
        (at(self.a), at(self.b), self.wb.to_bits(), self.epoch)
    }

    /// Nothing in view: the library holds no levels of the bank yet.
    pub fn is_empty(&self) -> bool {
        self.a.is_none() && self.b.is_none()
    }

    /// `WavetableBank::cursor` for every bank in view.
    #[inline(always)]
    pub fn cursor(&self, wt_pos: f32, inc: f32) -> WtViewCursor {
        self.cursor_smooth(wt_pos, inc, 0.0)
    }

    /// `WavetableBank::cursor_smooth` for every bank in view.
    #[inline(always)]
    pub fn cursor_smooth(&self, wt_pos: f32, inc: f32, smooth: f32) -> WtViewCursor {
        WtViewCursor {
            a: match self.a {
                Some(bank) if self.wb < 1.0 => bank.cursor_scaled(wt_pos, inc, 1.0 - self.wb, smooth),
                _ => WtCursor::SILENT,
            },
            b: match self.b {
                Some(bank) if self.wb > 0.0 => bank.cursor_scaled(wt_pos, inc, self.wb, smooth),
                _ => WtCursor::SILENT,
            },
        }
    }

    #[inline(always)]
    pub fn read(&self, cur: &WtViewCursor, phase: f32) -> f32 {
        let mut out = 0.0_f32;
        if let Some(bank) = self.a {
            out += bank.read(&cur.a, phase);
        }
        if let Some(bank) = self.b {
            out += bank.read(&cur.b, phase);
        }
        out
    }
}

fn bank_name(bank: usize) -> &'static str {
    if bank < NUM_WT_BANKS {
        FACTORY_NAMES[bank]
    } else {
        USER_BANK_NAMES[(bank - NUM_WT_BANKS).min(NUM_WT_USER_SLOTS - 1)]
    }
}

/// `WT_FRAMES` frames of `FACTORY_SIZE` samples of factory bank `bank`.
fn factory_frames(bank: usize, plan: &WtFftPlan) -> Vec<f32> {
    match bank {
        0 => basic_shapes(plan),
        1 => analog_bass(plan),
        2 => monster_growl(plan),
        3 => reese_detune(plan),
        4 => fm_metallic(plan),
        5 => acid_303(plan),
        6 => sub_harmonic(plan),
        _ => digital_brutal(plan),
    }
}

/// The built-in banks as spectra, every frame levelled to the same peak; made once per process.
fn factory_spectra() -> &'static [Spectra] {
    static SPECTRA: OnceLock<Vec<Spectra>> = OnceLock::new();
    SPECTRA.get_or_init(|| {
        let plan = plan();
        let (mut re, mut im) = (vec![0.0_f32; FFT_MAX], vec![0.0_f32; FFT_MAX]);
        (0..NUM_WT_BANKS)
            .map(|b| {
                let mut spec = Spectra::new();
                analyze(
                    &factory_frames(b, plan),
                    FACTORY_SIZE,
                    true,
                    &mut spec,
                    &mut re,
                    &mut im,
                );
                spec
            })
            .collect()
    })
}

/// The built-in banks with every pyramid built, shared by the libraries made with `new`.
fn factory_banks() -> &'static [WavetableBank] {
    static BANKS: OnceLock<Vec<WavetableBank>> = OnceLock::new();
    BANKS.get_or_init(|| {
        let mut sc = WtScratch::new();
        factory_spectra()
            .iter()
            .zip(FACTORY_NAMES)
            .map(|(spec, name)| WavetableBank::from_spectra(name, spec, &mut sc.re, &mut sc.im))
            .collect()
    })
}

fn spectra(user: &[Spectra], bank: usize) -> &Spectra {
    if bank < NUM_WT_BANKS {
        &factory_spectra()[bank]
    } else {
        &user[bank - NUM_WT_BANKS]
    }
}

/// An oscillator's hold on the pool: the slot it plays and, while it crossfades, the slot it leaves.
#[derive(Clone, Copy)]
struct Lane {
    want: Option<usize>,
    cur: Option<usize>,
    old: Option<usize>,
    /// Samples of crossfade left; `old` weighs `fade * inv`.
    fade: u32,
    inv: f32,
}

impl Lane {
    const OFF: Self = Self {
        want: None,
        cur: None,
        old: None,
        fade: 0,
        inv: 0.0,
    };
}

struct Slot {
    bank: WavetableBank,
    /// Bank and generation of the complete pyramid it holds.
    holds: Option<(usize, u32)>,
    /// Block it was last played in.
    used: u64,
}

#[derive(Clone, Copy, PartialEq)]
enum Job {
    Idle,
    /// A user table to spectra: `PAIRS` transforms, `PAIRS` peak syntheses, then the gains.
    Analyze {
        user: usize,
        step: usize,
    },
    Build {
        slot: usize,
        bank: usize,
        gen: u32,
        step: usize,
    },
}

/// The pyramids of an engine's library and the work that fills them.
struct Pool {
    slots: Vec<Slot>,
    lanes: [Lane; NUM_WT_LANES],
    /// Spectra of the user slots; a slot whose table waits for analysis holds the raw table in `re`.
    user_spec: Vec<Spectra>,
    pending: [bool; NUM_WT_USER_SLOTS],
    /// Bumped each time a bank's content changes.
    gen: [u32; NUM_WT_ALL],
    peaks: [f32; WT_FRAMES],
    /// Tables kept at their own frame count; lanes name them by `POOL_SLOTS + index`.
    sized: Vec<Option<sized::SizedSlot>>,
    job: Job,
    credit: f64,
    clock: u64,
    primed: bool,
}

impl Pool {
    fn new() -> Self {
        let factory = factory_spectra();
        Self {
            slots: (0..POOL_SLOTS)
                .map(|_| Slot {
                    bank: WavetableBank::empty(FACTORY_NAMES[0]),
                    holds: None,
                    used: 0,
                })
                .collect(),
            lanes: [Lane::OFF; NUM_WT_LANES],
            user_spec: (0..NUM_WT_USER_SLOTS)
                .map(|_| {
                    let mut s = Spectra::new();
                    s.copy_from(&factory[0]);
                    s
                })
                .collect(),
            pending: [false; NUM_WT_USER_SLOTS],
            gen: [0; NUM_WT_ALL],
            peaks: [0.0; WT_FRAMES],
            sized: (0..sized::MAX_SIZED).map(|_| None).collect(),
            job: Job::Idle,
            credit: 0.0,
            clock: 0,
            primed: false,
        }
    }

    /// The slot holding the current pyramid of `bank`.
    fn ready(&self, bank: usize) -> Option<usize> {
        if let Some(i) = self.sized_ready(bank) {
            return Some(i);
        }
        let id = Some((bank, self.gen[bank]));
        self.slots.iter().position(|s| s.holds == id)
    }

    /// What the pool's banks hold and what it is doing to them: equal tokens read the same frames.
    fn content_token(&self) -> u64 {
        let mut h = 0xcbf2_9ce4_8422_2325_u64;
        let mut mix = |v: u64| h = (h ^ v).wrapping_mul(0x0100_0000_01b3);
        match self.job {
            Job::Idle => mix(0),
            Job::Analyze { user, step } => {
                mix(1);
                mix(user as u64);
                mix(step as u64);
            }
            Job::Build { slot, bank, gen, step } => {
                mix(2);
                mix(slot as u64);
                mix(bank as u64);
                mix(gen as u64);
                mix(step as u64);
            }
        }
        for s in &self.slots {
            match s.holds {
                Some((bank, gen)) => {
                    mix(3);
                    mix(bank as u64);
                    mix(gen as u64);
                }
                None => mix(4),
            }
        }
        for &p in &self.pending {
            mix(p as u64);
        }
        for &g in &self.gen {
            mix(g as u64);
        }
        h
    }

    /// A slot no lane plays or waits for: an empty one, else the one played longest ago.
    fn free_slot(&self) -> Option<usize> {
        let mut best: Option<usize> = None;
        for (i, s) in self.slots.iter().enumerate() {
            let busy = self.lanes.iter().any(|l| {
                l.cur == Some(i) || l.old == Some(i) || l.want.is_some_and(|b| s.holds == Some((b, self.gen[b])))
            });
            if busy {
                continue;
            }
            let better = match best {
                None => true,
                Some(j) => {
                    let o = &self.slots[j];
                    (s.holds.is_none() && o.holds.is_some())
                        || (s.holds.is_some() == o.holds.is_some() && s.used < o.used)
                }
            };
            if better {
                best = Some(i);
            }
        }
        best
    }

    /// User tables are analysed first (a few blocks' work), then the lanes' banks in lane order.
    fn next_job(&self) -> Job {
        if let Some(user) = self.pending.iter().position(|&p| p) {
            return Job::Analyze { user, step: 0 };
        }
        for lane in &self.lanes {
            let Some(bank) = lane.want else { continue };
            if self.ready(bank).is_some() {
                continue;
            }
            return match self.free_slot() {
                Some(slot) => Job::Build {
                    slot,
                    bank,
                    gen: self.gen[bank],
                    step: 0,
                },
                None => Job::Idle,
            };
        }
        Job::Idle
    }

    fn start(&mut self, job: Job) {
        if let Job::Build { slot, bank, .. } = job {
            let s = &mut self.slots[slot];
            s.holds = None;
            s.bank.name = bank_name(bank);
            s.bank.scale.fill(if cfg!(test) { f32::NAN } else { 0.0 });
        }
        self.job = job;
    }

    fn job_cost(&self) -> f64 {
        match self.job {
            Job::Idle => 0.0,
            Job::Analyze { .. } => synth_cost(WT_SIZE) as f64,
            Job::Build { bank, step, .. } => step_cost(step, spectra(&self.user_spec, bank).harm) as f64,
        }
    }

    fn step(&mut self, sc: &mut WtScratch) {
        match self.job {
            Job::Idle => {}
            Job::Analyze { user, step } => {
                if step < PAIRS {
                    if step == 0 {
                        sc.spec.harm = WT_SIZE / 2 - 1;
                    }
                    let raw = &self.user_spec[user].re[..WT_FRAMES * WT_SIZE];
                    analyze_pair(raw, WT_SIZE, 2 * step, &mut sc.spec, &mut sc.re, &mut sc.im);
                } else if step < 2 * PAIRS {
                    let fa = 2 * (step - PAIRS);
                    (self.peaks[fa], self.peaks[fa + 1]) = pair_peaks(&sc.spec, fa, &mut sc.re, &mut sc.im);
                } else {
                    apply_gains(&mut sc.spec, &self.peaks, false);
                    self.user_spec[user].copy_from(&sc.spec);
                    self.pending[user] = false;
                    let b = NUM_WT_BANKS + user;
                    self.gen[b] = self.gen[b].wrapping_add(1);
                    self.job = Job::Idle;
                    return;
                }
                self.job = Job::Analyze { user, step: step + 1 };
            }
            Job::Build { slot, bank, gen, step } => {
                if self.gen[bank] != gen {
                    self.job = Job::Idle;
                    return;
                }
                let spec = spectra(&self.user_spec, bank);
                self.slots[slot].bank.build_step(spec, step, &mut sc.re, &mut sc.im);
                if step + 1 < BUILD_STEPS {
                    self.job = Job::Build {
                        slot,
                        bank,
                        gen,
                        step: step + 1,
                    };
                } else {
                    let s = &mut self.slots[slot];
                    s.holds = Some((bank, gen));
                    s.used = self.clock;
                    self.job = Job::Idle;
                }
            }
        }
    }

    fn set_user(&mut self, user: usize, data: &[f32]) {
        let b = NUM_WT_BANKS + user;
        match self.job {
            Job::Build { slot, bank, .. } if bank == b => {
                self.slots[slot].holds = None;
                self.job = Job::Idle;
            }
            Job::Analyze { user: u, .. } if u == user => self.job = Job::Idle,
            _ => {}
        }
        let n = data.len().min(WT_FRAMES * WT_SIZE);
        self.user_spec[user].re[..n].copy_from_slice(&data[..n]);
        self.pending[user] = true;
    }

    fn begin_block(
        &mut self,
        want: [Option<usize>; NUM_WT_LANES],
        frames: usize,
        sample_rate: f32,
        idle: bool,
        sc: &mut WtScratch,
    ) {
        self.clock += 1;
        for (lane, w) in self.lanes.iter_mut().zip(want) {
            lane.want = w.map(|b| b.min(NUM_WT_ALL - 1));
        }
        if let Job::Build { slot, bank, .. } = self.job {
            if !self.lanes.iter().any(|l| l.want == Some(bank)) {
                self.slots[slot].holds = None;
                self.job = Job::Idle;
            }
        }
        let instant = idle || !self.primed;
        if self.primed {
            let grant = BUILD_RATE * if idle { IDLE_BUILD_SCALE } else { 1.0 };
            self.credit += grant * frames as f64 / sample_rate.max(1.0) as f64;
        }
        loop {
            if self.job == Job::Idle {
                let job = self.next_job();
                if job == Job::Idle {
                    self.credit = 0.0;
                    break;
                }
                self.start(job);
            }
            if self.primed {
                let cost = self.job_cost();
                if self.credit < cost {
                    break;
                }
                self.credit -= cost;
            }
            self.step(sc);
        }
        self.primed = true;

        let fade = ((XFADE_S * sample_rate).round() as u32).max(1);
        for i in 0..NUM_WT_LANES {
            let Some(bank) = self.lanes[i].want else {
                self.lanes[i] = Lane::OFF;
                continue;
            };
            let Some(t) = self.ready(bank) else { continue };
            if let Some(s) = self.slots.get_mut(t) {
                s.used = self.clock;
            }
            let lane = &mut self.lanes[i];
            if lane.cur == Some(t) || lane.fade > 0 {
                continue;
            }
            if instant {
                lane.old = None;
            } else {
                lane.old = lane.cur;
                lane.fade = fade;
                lane.inv = 1.0 / fade as f32;
            }
            lane.cur = Some(t);
        }
    }
}

pub struct WavetableLibrary {
    /// Every bank, built: a library made with `new`. An engine's library (`for_engine`) keeps
    /// pyramids in its pool instead and leaves this empty.
    pub banks: Vec<WavetableBank>,
    scratch: WtScratch,
    pool: Option<Box<Pool>>,
    /// A sized table being handed over (`sized_begin` .. `sized_commit`).
    arriving: Option<Box<sized::Arriving>>,
    /// Reassembly of a table arriving in messages (`transfer_buf`, `transfer_apply`).
    rx: Option<transfer::Rx>,
    msg: Vec<u8>,
    /// Moves on every change to what a view can read: a cursor taken under one epoch is stale under the next.
    epoch: u32,
    /// Moves on every change to what a bank's frames hold: what a display read under one revision is stale under the next.
    rev: u32,
}

impl WavetableLibrary {
    /// Every bank resident: the built-in banks are built once per process and shared; the user
    /// slots are owned. For offline rendering and tests; an engine uses `for_engine`.
    pub fn new() -> Self {
        let factory = factory_banks();
        let mut banks = factory.to_vec();
        for name in USER_BANK_NAMES {
            banks.push(factory[0].private_copy(name));
        }
        Self {
            banks,
            scratch: WtScratch::new(),
            pool: None,
            arriving: None,
            rx: None,
            msg: Vec::new(),
            epoch: 0,
            rev: 0,
        }
    }

    /// An engine's library: banks rest as spectra, and `POOL_SLOTS` pyramids, allocated here,
    /// serve the oscillator lanes. Its first `begin_block` builds what the lanes need at once;
    /// after that, builds advance by a fixed grant per block.
    pub fn for_engine() -> Self {
        let _ = (plan(), comp_table(MIN_LEVEL_LEN));
        Self {
            banks: Vec::new(),
            scratch: WtScratch::new(),
            pool: Some(Box::new(Pool::new())),
            arriving: None,
            rx: None,
            msg: Vec::new(),
            epoch: 0,
            rev: 0,
        }
    }

    /// What the frames of the banks hold now: a display that read a bank's frames under one revision
    /// reads the same frames under the next.
    pub fn content_rev(&self) -> u32 {
        self.rev
    }

    /// Replace the user bank from `WT_FRAMES * WT_SIZE` raw samples.
    pub fn set_user(&mut self, data: &[f32]) {
        self.set_user_slot(0, data);
    }

    /// Slot 0 is the shared user bank; slots 1.. hold the content-pack table of OSC A/B/C.
    /// Nothing is allocated. A library from `new` rebuilds the slot at once; an engine's library
    /// copies the table and analyses and builds it from block processing, its lanes playing the
    /// old content until then.
    pub fn set_user_slot(&mut self, slot: usize, data: &[f32]) {
        if data.len() < WT_FRAMES * WT_SIZE {
            return;
        }
        self.epoch = self.epoch.wrapping_add(1);
        self.rev = self.rev.wrapping_add(1);
        let slot = slot.min(NUM_WT_USER_SLOTS - 1);
        let data = &data[..WT_FRAMES * WT_SIZE];
        if let Some(pool) = self.pool.as_deref_mut() {
            pool.set_user(slot, data);
            return;
        }
        let sc = &mut self.scratch;
        analyze(data, WT_SIZE, false, &mut sc.spec, &mut sc.re, &mut sc.im);
        let bank = &mut self.banks[NUM_WT_BANKS + slot];
        if bank.lay.interp != FrameInterp::Cubic {
            *bank = WavetableBank::empty(bank_name(NUM_WT_BANKS + slot));
        }
        bank.rebuild(&sc.spec, &mut sc.re, &mut sc.im);
    }

    /// A bank of a library made with `new`.
    #[inline(always)]
    pub fn bank(&self, index: usize) -> &WavetableBank {
        &self.banks[index.min(self.banks.len() - 1)]
    }

    /// What an oscillator reads for bank `index`: in an engine's library, `lane_index(lane)` reads
    /// that lane; a plain bank index reads its pyramid if the pool holds it, else nothing.
    #[inline(always)]
    pub fn view(&self, index: usize) -> WtView<'_> {
        let mut v = self.view_at(index);
        v.epoch = self.epoch;
        v
    }

    fn view_at(&self, index: usize) -> WtView<'_> {
        let Some(p) = self.pool.as_deref() else {
            return WtView::one(Some(self.bank(index)));
        };
        match index.checked_sub(LANE_BASE).and_then(|i| p.lanes.get(i)) {
            Some(l) if l.fade > 0 => WtView {
                a: p.slot_bank(l.old),
                b: p.slot_bank(l.cur),
                wb: 1.0 - l.fade as f32 * l.inv,
                epoch: 0,
            },
            Some(l) => WtView::one(p.slot_bank(l.cur)),
            None => WtView::one(p.slot_bank(p.ready(index.min(NUM_WT_ALL - 1)))),
        }
    }

    /// Once per block, before any read: `want` is the bank each lane's oscillator plays (`None`
    /// when it plays no wavetable), `idle` that nothing sounds. Advances the builds by the block's
    /// grant and starts a crossfade on each lane whose bank became ready.
    pub fn begin_block(&mut self, want: [Option<usize>; NUM_WT_LANES], frames: usize, sample_rate: f32, idle: bool) {
        let before = self.pool.as_deref().map(Pool::content_token);
        self.epoch = self.epoch.wrapping_add(1);
        if let Some(p) = self.pool.as_deref_mut() {
            p.begin_block(want, frames, sample_rate, idle, &mut self.scratch);
        }
        if before != self.pool.as_deref().map(Pool::content_token) {
            self.rev = self.rev.wrapping_add(1);
        }
    }

    /// Once per sample: advances the crossfades.
    #[inline(always)]
    pub fn tick(&mut self) {
        if let Some(p) = self.pool.as_deref_mut() {
            for l in &mut p.lanes {
                if l.fade > 0 {
                    l.fade -= 1;
                    if l.fade == 0 {
                        l.old = None;
                    }
                }
            }
        }
    }

    /// The bank `lane` plays alone; `None` while it crossfades or plays nothing.
    pub fn lane_playing(&self, lane: usize) -> Option<usize> {
        let p = self.pool.as_deref()?;
        let l = p.lanes.get(lane)?;
        if l.fade > 0 {
            return None;
        }
        p.slot_holds(l.cur?).map(|(b, _)| b)
    }

    /// Bytes of level pyramids this library holds.
    pub fn level_bytes(&self) -> usize {
        match self.pool.as_deref() {
            Some(p) => {
                p.slots.iter().map(|s| s.bank.level_bytes()).sum::<usize>()
                    + p.sized.iter().flatten().map(|s| s.bank.level_bytes()).sum::<usize>()
            }
            None => self.banks.iter().map(WavetableBank::level_bytes).sum(),
        }
    }

    /// Harmonic levels (`cycle_levels`) of frame `frame` of bank `bank` as it plays now.
    pub fn frame_levels(&self, bank: usize, frame: usize, out: &mut [f32]) {
        let mut cycle = vec![0.0_f32; 2 * WT_SIZE];
        self.preview_frame(bank, frame, &mut cycle);
        cycle_levels(&cycle, out);
    }

    /// Frame `frame` of bank `bank` at `out.len()` evenly spaced phases, full bandwidth.
    pub fn preview_frame(&self, bank: usize, frame: usize, out: &mut [f32]) {
        let Some(p) = self.pool.as_deref() else {
            self.bank(bank).preview_frame(frame, out);
            return;
        };
        let b = bank.min(NUM_WT_ALL - 1);
        if let Some(sb) = p.sized_for(b) {
            sb.preview_frame(frame, out);
            return;
        }
        if b >= NUM_WT_BANKS && p.pending[b - NUM_WT_BANKS] {
            match p.slots.iter().find(|s| matches!(s.holds, Some((x, _)) if x == b)) {
                Some(s) => s.bank.preview_frame(frame, out),
                None => out.fill(0.0),
            }
            return;
        }
        spectral_preview(spectra(&p.user_spec, b), frame, out);
    }
}

impl Default for WavetableLibrary {
    fn default() -> Self {
        Self::new()
    }
}

/// User table sliced from a recording: 16 single-cycle frames spread across it, each read over
/// up to 2048 source samples (band-limited when squeezed into 1024) and Hann-weighted.
pub fn table_from_recording(mono: &[f32]) -> Vec<f32> {
    let mut out = vec![0.0_f32; WT_FRAMES * WT_SIZE];
    let len = mono.len();
    if len == 0 {
        return out;
    }
    let frame_src = (len / WT_FRAMES).clamp(64, 2048);
    let fc = crate::resample::cutoff_for(WT_SIZE as f64 / frame_src as f64);
    for f in 0..WT_FRAMES {
        let start = ((f as f64 / WT_FRAMES as f64) * len.saturating_sub(frame_src) as f64).floor();
        for i in 0..WT_SIZE {
            let p = start + (i as f64 / WT_SIZE as f64) * frame_src as f64;
            let v = if frame_src <= WT_SIZE {
                let i0 = (p.floor() as usize).min(len - 1);
                let i1 = (i0 + 1).min(len - 1);
                mono[i0] as f64 + (mono[i1] as f64 - mono[i0] as f64) * (p - i0 as f64)
            } else {
                crate::resample::read(mono, p, fc) as f64
            };
            let w = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / WT_SIZE as f64).cos();
            out[f * WT_SIZE + i] = (v * (0.15 + 0.85 * w)) as f32;
        }
    }
    out
}

/// Levels of harmonics 1..=`out.len()` of one cycle of any length, the loudest 1 (all 0 when silent).
pub fn cycle_levels(cycle: &[f32], out: &mut [f32]) {
    let n = cycle.len().max(1) as f64;
    for (h, o) in out.iter_mut().enumerate() {
        let w = std::f64::consts::TAU * (h + 1) as f64 / n;
        let (mut re, mut im) = (0.0_f64, 0.0_f64);
        for (i, &v) in cycle.iter().enumerate() {
            re += v as f64 * (w * i as f64).cos();
            im += v as f64 * (w * i as f64).sin();
        }
        *o = re.hypot(im) as f32;
    }
    let top = out.iter().fold(0.0_f32, |m, &v| m.max(v));
    let g = if top > 1e-9 { 1.0 / top } else { 0.0 };
    out.iter_mut().for_each(|v| *v *= g);
}

/// Additive user table: harmonic magnitudes `a` on frame 1 morphing to `b` on frame 16.
pub fn table_additive(a: &[f32], b: &[f32]) -> Vec<f32> {
    let mut acc = vec![0.0_f64; WT_FRAMES * WT_SIZE];
    let harms = a.len().min(b.len()).min(WT_SIZE / 2 - 1);
    for f in 0..WT_FRAMES {
        let m = f as f32 / (WT_FRAMES - 1) as f32;
        for h in 0..harms {
            let amp = a[h] + (b[h] - a[h]) * m;
            if !(amp >= 0.001) {
                continue;
            }
            let w = std::f64::consts::TAU * (h + 1) as f64 / WT_SIZE as f64;
            for (i, v) in acc[f * WT_SIZE..(f + 1) * WT_SIZE].iter_mut().enumerate() {
                *v += amp as f64 * (w * i as f64).sin();
            }
        }
    }
    acc.into_iter().map(|v| v as f32).collect()
}

/// Content-pack table: `frames` frames of `frame_len` samples to 16 x 1024, frames spread evenly
/// and cross-faded. Longer frames keep harmonics below 512 only; shorter ones are read cubic.
pub fn table_from_frames(pcm: &[f32], frames: usize, frame_len: usize) -> Vec<f32> {
    let mut out = vec![0.0_f32; WT_FRAMES * WT_SIZE];
    let fl = frame_len.max(1);
    if pcm.len() < fl {
        return out;
    }
    let n = frames.min(pcm.len() / fl).max(1);
    let mut cache: Vec<Option<Vec<f64>>> = vec![None; n];
    let mut frame = |k: usize| -> Vec<f64> {
        cache[k]
            .get_or_insert_with(|| resample_cycle(&pcm[k * fl..(k + 1) * fl]))
            .clone()
    };
    for f in 0..WT_FRAMES {
        let at = if n == 1 {
            0.0
        } else {
            (f * (n - 1)) as f64 / (WT_FRAMES - 1) as f64
        };
        let a = (at.floor() as usize).min(n - 1);
        let b = (a + 1).min(n - 1);
        let mix = at - a as f64;
        let va = frame(a);
        let vb = if mix > 0.0 { frame(b) } else { Vec::new() };
        for i in 0..WT_SIZE {
            out[f * WT_SIZE + i] = (if mix > 0.0 {
                va[i] + (vb[i] - va[i]) * mix
            } else {
                va[i]
            }) as f32;
        }
    }
    out
}

/// One periodic cycle of any length to `WT_SIZE` samples.
fn resample_cycle(src: &[f32]) -> Vec<f64> {
    let len = src.len();
    if len == WT_SIZE {
        return src.iter().map(|&v| v as f64).collect();
    }
    if len < WT_SIZE {
        let at = |i: i64| src[i.rem_euclid(len as i64) as usize] as f64;
        return (0..WT_SIZE)
            .map(|i| {
                let x = (i * len) as f64 / WT_SIZE as f64;
                let j = x.floor() as i64;
                let t = x - j as f64;
                let (p0, p1, p2, p3) = (at(j - 1), at(j), at(j + 1), at(j + 2));
                p1 + 0.5 * t * (p2 - p0 + t * (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3 + t * (3.0 * (p1 - p2) + p3 - p0)))
            })
            .collect();
    }
    let harms = (WT_SIZE / 2 - 1).min((len - 1) / 2);
    let (cos_src, sin_src): (Vec<f64>, Vec<f64>) = (0..len)
        .map(|k| (std::f64::consts::TAU * k as f64 / len as f64).sin_cos())
        .map(|(s, c)| (c, s))
        .unzip();
    let mut out = vec![src.iter().map(|&v| v as f64).sum::<f64>() / len as f64; WT_SIZE];
    for h in 1..=harms {
        let (mut re, mut im) = (0.0, 0.0);
        for (i, &v) in src.iter().enumerate() {
            let k = (h * i) % len;
            re += v as f64 * cos_src[k];
            im -= v as f64 * sin_src[k];
        }
        let (re, im) = (2.0 * re / len as f64, 2.0 * im / len as f64);
        for (i, o) in out.iter_mut().enumerate() {
            let ang = std::f64::consts::TAU * ((h * i) % WT_SIZE) as f64 / WT_SIZE as f64;
            *o += re * ang.cos() - im * ang.sin();
        }
    }
    out
}

/// The table a missing content-pack item falls back to: sine on frame 1 morphing to saw on frame 16.
pub fn table_sine_to_saw() -> Vec<f32> {
    let mut out = vec![0.0_f32; WT_FRAMES * WT_SIZE];
    for f in 0..WT_FRAMES {
        let m = f as f64 / (WT_FRAMES - 1) as f64;
        for i in 0..WT_SIZE {
            let p = i as f64 / WT_SIZE as f64;
            out[f * WT_SIZE + i] = ((1.0 - m) * (std::f64::consts::TAU * p).sin() + m * (1.0 - 2.0 * p)) as f32;
        }
    }
    out
}

/// Short band-limited preview of a 16 x 1024 table: `hz` for `seconds`, stepping through its frames.
pub fn render_audition(table: &[f32], sample_rate: f32, hz: f32, seconds: f32) -> Vec<f32> {
    let bank = WavetableBank::from_table("Audition", table);
    let sr = sample_rate.max(8000.0);
    let len = (sr * seconds.clamp(0.0, 10.0)).round() as usize;
    let mut ph = 0.0_f32;
    (0..len)
        .map(|i| {
            let t = i as f32 / len as f32;
            let f = ((t * WT_FRAMES as f32) as usize).min(WT_FRAMES - 1);
            let env = (i as f32 / 200.0).min(1.0) * ((len - i) as f32 / 2000.0).min(1.0);
            let v = bank.sample(ph, f as f32 / (WT_FRAMES - 1) as f32, hz, sr) * env * 0.6;
            ph = (ph + hz / sr).fract();
            v
        })
        .collect()
}

/// `WT_FRAMES` frames of `FACTORY_SIZE` samples from `f(sample index, phase, morph)`.
fn gen_frames<F: Fn(usize, f32, f32) -> f32>(f: F) -> Vec<f32> {
    let mut out = Vec::with_capacity(WT_FRAMES * FACTORY_SIZE);
    for frame in 0..WT_FRAMES {
        let morph = (frame as f32) / ((WT_FRAMES - 1) as f32);
        for i in 0..FACTORY_SIZE {
            out.push(f(i, (i as f32) / (FACTORY_SIZE as f32), morph));
        }
    }
    out
}

/// Synthesize additive harmonic frames via paired inverse FFTs, then apply `post(sample, morph)`.
fn gen_harmonic_frames<F, P>(plan: &WtFftPlan, fill_spec: F, post: P) -> Vec<f32>
where
    F: Fn(f32, &mut Vec<(usize, f32, f32)>),
    P: Fn(f32, f32) -> f32,
{
    let mut out = vec![0.0_f32; WT_FRAMES * FACTORY_SIZE];
    let mut re = vec![0.0_f32; FACTORY_SIZE];
    let mut im = vec![0.0_f32; FACTORY_SIZE];
    let mut harms_a: Vec<(usize, f32, f32)> = Vec::with_capacity(80);
    let mut harms_b: Vec<(usize, f32, f32)> = Vec::with_capacity(80);

    for pair in 0..(WT_FRAMES / 2) {
        let f_a = pair * 2;
        let f_b = f_a + 1;
        let m_a = (f_a as f32) / ((WT_FRAMES - 1) as f32);
        let m_b = (f_b as f32) / ((WT_FRAMES - 1) as f32);
        harms_a.clear();
        harms_b.clear();
        fill_spec(m_a, &mut harms_a);
        fill_spec(m_b, &mut harms_b);

        re.fill(0.0);
        im.fill(0.0);
        for &(h, amp, phi) in &harms_a {
            let (s, c) = phi.sin_cos();
            let ar = 0.5 * amp * s;
            let ai = -0.5 * amp * c;
            let m = FACTORY_SIZE - h;
            re[h] += ar;
            im[h] += ai;
            re[m] += ar;
            im[m] -= ai;
        }
        for &(h, amp, phi) in &harms_b {
            let (s, c) = phi.sin_cos();
            let br = 0.5 * amp * s;
            let bi = -0.5 * amp * c;
            let m = FACTORY_SIZE - h;
            re[h] -= bi;
            im[h] += br;
            re[m] += bi;
            im[m] += br;
        }
        plan.fft(&mut re, &mut im, true);

        let (a, b) = out[f_a * FACTORY_SIZE..(f_b + 1) * FACTORY_SIZE].split_at_mut(FACTORY_SIZE);
        for ((o, &v), (p, &w)) in a.iter_mut().zip(&re).zip(b.iter_mut().zip(&im)) {
            *o = post(v, m_a);
            *p = post(w, m_b);
        }
    }
    out
}

fn basic_shapes(plan: &WtFftPlan) -> Vec<f32> {
    // Sine -> Triangle -> Saw -> Square -> Narrow Pulse
    gen_frames(|i, p, m| {
        let sine = plan.sin_i(i);
        let tri = 1.0 - 4.0 * (p - 0.5).abs();
        let saw = 2.0 * p - 1.0;
        let sq = if p < 0.5 { 1.0 } else { -1.0 };
        let pulse = if p < 0.18 { 1.0 } else { -1.0 };
        let seg = m * 4.0;
        if seg < 1.0 {
            sine * (1.0 - seg) + tri * seg
        } else if seg < 2.0 {
            let t = seg - 1.0;
            tri * (1.0 - t) + saw * t
        } else if seg < 3.0 {
            let t = seg - 2.0;
            saw * (1.0 - t) + sq * t
        } else {
            let t = seg - 3.0;
            sq * (1.0 - t) + pulse * t
        }
    })
}

fn analog_bass(plan: &WtFftPlan) -> Vec<f32> {
    // Warm rounded saw -> saturated pulse -> thick sub-rich brass bass
    gen_harmonic_frames(
        plan,
        |m, out| {
            for h in 1..=28 {
                let hf = h as f32;
                let amp = (1.0 / hf) * (-0.03 * hf * (1.2 - m)).exp();
                let odd_boost = if h % 2 == 1 { 1.0 + 0.6 * m } else { 1.0 - 0.35 * m };
                let phase_shift = m * 0.4 * hf;
                out.push((h, amp * odd_boost, phase_shift));
            }
        },
        |s, m| (s * (1.2 + m * 1.4)).tanh(),
    )
}

fn monster_growl(plan: &WtFftPlan) -> Vec<f32> {
    // Dubstep / Neuro formant-sculpted growl wavetable ("Yoi / Aa-Ee-Oo")
    gen_harmonic_frames(
        plan,
        |m, out| {
            let f1 = 2.5 + m * 7.5;
            let f2 = 14.0 - m * 6.0;
            out.push((1, 0.7, 0.0));
            for h in 2..=32 {
                let hf = h as f32;
                let g1 = (-((hf - f1) * 0.55).powi(2)).exp();
                let g2 = (-((hf - f2) * 0.35).powi(2)).exp();
                let amp = (0.12 / hf.sqrt()) + 0.85 * g1 + 0.55 * g2;
                out.push((h, amp, 0.25 * m * hf));
            }
        },
        |s, _| (s * 0.85).tanh(),
    )
}

fn reese_detune(plan: &WtFftPlan) -> Vec<f32> {
    // Phase-dispersed dual/triple harmonic stacks reminiscent of classic DnB Reese bass
    gen_harmonic_frames(
        plan,
        |m, out| {
            for h in 1..=36 {
                let hf = h as f32;
                let spread = m * TAU * 0.5 * (hf * 0.37).sin();
                let weight = if h == 1 { 1.3 } else { 1.0 / hf.powf(0.85) };
                out.push((h, weight * 0.5, spread));
                out.push((h, weight * 0.5, 0.7 * m - spread));
            }
        },
        |s, _| (s * 0.9).tanh(),
    )
}

fn fm_metallic(plan: &WtFftPlan) -> Vec<f32> {
    // Classic 2-op and 3-op FM bass morphing from warm rubbery Donk to metallic neuro growl
    let inv_tau = 1.0 / TAU;
    gen_frames(|i, p, m| {
        let idx1 = 0.3 + m * 5.2;
        let idx2 = m * m * 3.0;
        let mod2 = plan.sin_i(3 * i) * idx2;
        let mod1 = plan.sin_phase(2.0 * p + mod2 * inv_tau) * idx1;
        let carrier = plan.sin_phase(p + mod1 * inv_tau);
        0.4 * plan.sin_i(i) + 0.75 * carrier
    })
}

fn acid_303(plan: &WtFftPlan) -> Vec<f32> {
    // Diode-shaped saw -> squelchy resonant square hybrid
    gen_frames(|_, p, m| {
        let saw = 2.0 * p - 1.0;
        let sq = if p < (0.5 - 0.28 * m) { 1.0 } else { -1.0 };
        let res_ring = plan.sin_phase((4.0 + m * 10.0) * p) * (-3.5 * p).exp() * (0.3 + 0.7 * m);
        let raw = saw * (1.0 - m * 0.7) + sq * (m * 0.7) + res_ring;
        (raw * 1.4).tanh()
    })
}

fn sub_harmonic(plan: &WtFftPlan) -> Vec<f32> {
    // Pure club sub -> warm 2nd/3rd harmonics -> crunchy distorted octave sub
    gen_frames(|i, _, m| {
        let h1 = plan.sin_i(i);
        let h2 = plan.sin_i(2 * i) * (m * 0.55);
        let h3 = plan.sin_i(3 * i) * (m * m * 0.45);
        let h5 = plan.sin_i(5 * i) * (m.powi(3) * 0.3);
        let h7 = plan.sin_i(7 * i) * (m.powi(4) * 0.22);
        ((h1 + h2 + h3 + h5 + h7) * (1.0 + m * 0.8)).tanh()
    })
}

fn digital_brutal(plan: &WtFftPlan) -> Vec<f32> {
    // Wavefolded Chebyshev & sync-edge modern bass waves
    gen_frames(|i, p, m| {
        let base = plan.sin_i(i) * (1.0 + m * 5.5);
        let folded = (base * FRAC_PI_2).sin();
        let sync_mult = 1.0 + m * 5.0;
        let sync_p = (p * sync_mult).fract();
        let sync_wave = (2.0 * sync_p - 1.0) * (1.0 - p);
        (folded * 0.7 + sync_wave * 0.5).tanh()
    })
}

#[cfg(test)]
mod user_slot_tests {
    use super::*;

    fn probe(bank: &WavetableBank) -> [f32; 2] {
        [
            bank.sample(1.0 / 12.0, 0.5, 55.0, 48_000.0),
            bank.sample(0.25, 0.5, 55.0, 48_000.0),
        ]
    }

    fn is_third_harmonic(p: [f32; 2]) -> bool {
        p[0] > 0.3 && (p[0] + p[1]).abs() < 0.05 * p[0]
    }

    #[test]
    fn each_oscillator_gets_its_own_content_slot() {
        let mut lib = WavetableLibrary::new();
        assert_eq!(lib.banks.len(), NUM_WT_BANKS + NUM_WT_USER_SLOTS);
        let before: Vec<[f32; 2]> = (0..NUM_WT_USER_SLOTS)
            .map(|s| probe(lib.bank(NUM_WT_BANKS + s)))
            .collect();
        let table: Vec<f32> = (0..WT_FRAMES * WT_SIZE)
            .map(|i| 0.1 * (std::f32::consts::TAU * 3.0 * (i % WT_SIZE) as f32 / WT_SIZE as f32).sin())
            .collect();
        lib.set_user_slot(2, &table);
        for s in 0..NUM_WT_USER_SLOTS {
            let now = probe(lib.bank(NUM_WT_BANKS + s));
            if s == 2 {
                assert!(is_third_harmonic(now), "slot 2 holds the new table, got {now:?}");
            } else {
                assert_eq!(now, before[s], "slot {s} untouched");
                assert!(!is_third_harmonic(now));
            }
        }
        assert_eq!(lib.bank(NUM_WT_BANKS + 2).name, "Pack B");
        lib.set_user(&table);
        assert!(is_third_harmonic(probe(lib.bank(NUM_WT_BANKS))));
    }

    #[test]
    fn frame_levels_read_back_the_harmonics_a_table_was_drawn_with() {
        let saw: Vec<f32> = (1..=32).map(|k| 1.0 / k as f32).collect();
        let square: Vec<f32> = (1..=32)
            .map(|k| if k % 2 == 1 { 1.0 / k as f32 } else { 0.0 })
            .collect();
        let mut lib = WavetableLibrary::new();
        lib.set_user(&table_additive(&saw, &square));
        let mut got = [0.0_f32; 32];
        for (frame, want) in [(0, &saw), (WT_FRAMES - 1, &square)] {
            lib.frame_levels(NUM_WT_BANKS, frame, &mut got);
            for k in 0..32 {
                assert!(
                    (got[k] - want[k]).abs() < 0.01,
                    "frame {frame} harmonic {}: {} vs {}",
                    k + 1,
                    got[k],
                    want[k]
                );
            }
        }
        let mut silent = [1.0_f32; 4];
        cycle_levels(&[0.0; 64], &mut silent);
        assert_eq!(silent, [0.0; 4]);
    }
}

#[cfg(test)]
mod builder_tests {
    use super::*;

    fn js_recording_table(mono: &[f32]) -> Vec<f32> {
        let len = mono.len();
        let frame_src = (len / 16).clamp(64, 2048) as f64;
        let mut out = vec![0.0; 16 * 1024];
        for f in 0..16 {
            let start = ((f as f64 / 16.0) * (len as f64 - frame_src).max(0.0)).floor();
            for i in 0..1024 {
                let p = start + (i as f64 / 1024.0) * frame_src;
                let i0 = (p.floor() as usize).min(len - 1);
                let i1 = (i0 + 1).min(len - 1);
                let w = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / 1024.0).cos();
                out[f * 1024 + i] = ((mono[i0] as f64 + (mono[i1] as f64 - mono[i0] as f64) * (p - i0 as f64))
                    * (0.15 + 0.85 * w)) as f32;
            }
        }
        out
    }

    fn max_err(a: &[f32], b: &[f32]) -> f32 {
        a.iter().zip(b).map(|(x, y)| (x - y).abs()).fold(0.0, f32::max)
    }

    #[test]
    fn recording_table_matches_the_old_slicer_and_band_limits_long_frames() {
        let short: Vec<f32> = (0..8000).map(|i| (i as f32 * 0.02).sin()).collect();
        assert!(max_err(&table_from_recording(&short), &js_recording_table(&short)) < 1e-5);
        let long: Vec<f32> = (0..48_000).map(|i| (i as f32 * 0.02).sin()).collect();
        assert!(max_err(&table_from_recording(&long), &js_recording_table(&long)) < 0.02);
        // Nyquist-rate content in 2048-sample frames would alias when read at stride 2.
        let buzz: Vec<f32> = (0..48_000).map(|i| if i % 2 == 0 { 0.5 } else { -0.5 }).collect();
        let t = table_from_recording(&buzz);
        assert!(
            t[16..].iter().all(|v| v.abs() < 0.02),
            "{}",
            t[16..].iter().fold(0.0_f32, |m, v| m.max(v.abs()))
        );
        assert!(js_recording_table(&buzz).iter().any(|v| v.abs() > 0.3));
        assert!(table_from_recording(&[]).iter().all(|v| *v == 0.0));
    }

    #[test]
    fn additive_table_sums_sines_and_morphs() {
        let a = [1.0, 0.0, 0.5];
        let b = [0.0, 1.0, 0.0];
        let t = table_additive(&a, &b);
        let i = 37;
        let w = std::f64::consts::TAU * i as f64 / 1024.0;
        assert!((t[i] as f64 - (w.sin() + 0.5 * (3.0 * w).sin())).abs() < 1e-6);
        assert!((t[15 * 1024 + i] as f64 - (2.0 * w).sin()).abs() < 1e-6);
        assert!(t[8 * 1024..9 * 1024].iter().any(|v| v.abs() > 0.1));
    }

    #[test]
    fn pack_frames_cubic_below_1024_and_band_limited_above() {
        let sine = |len: usize, h: f64| -> Vec<f32> {
            (0..len)
                .map(|i| (std::f64::consts::TAU * h * i as f64 / len as f64).sin() as f32)
                .collect()
        };
        let exact = sine(1024, 3.0);
        let mut two: Vec<f32> = sine(1024, 3.0);
        two.extend(sine(1024, 5.0));
        let t = table_from_frames(&two, 2, 1024);
        assert!(max_err(&t[..1024], &exact) < 1e-6);
        assert!(max_err(&t[15 * 1024..], &sine(1024, 5.0)) < 1e-6);
        let mid: Vec<f32> = exact
            .iter()
            .zip(sine(1024, 5.0))
            .map(|(a, b)| a + (b - a) * (7.0 / 15.0))
            .collect();
        assert!(max_err(&t[7 * 1024..8 * 1024], &mid) < 1e-5);
        assert!(max_err(&table_from_frames(&sine(256, 3.0), 1, 256)[..1024], &exact) < 2e-3);
        assert!(max_err(&table_from_frames(&sine(2048, 3.0), 1, 2048)[..1024], &exact) < 1e-5);
        // Harmonic 900 of a 2048 frame has no place in 1024 samples: dropped, not folded to 124.
        let t = table_from_frames(&sine(2048, 900.0), 1, 2048);
        assert!(t[..1024].iter().all(|v| v.abs() < 1e-4));
    }

    #[test]
    fn audition_is_band_limited_and_enveloped() {
        let saw: Vec<f32> = (0..16 * 1024).map(|i| 1.0 - 2.0 * (i % 1024) as f32 / 1024.0).collect();
        let out = render_audition(&saw, 44_100.0, 82.41, 0.9);
        assert_eq!(out.len(), 39_690);
        assert_eq!(out[0], 0.0);
        let peak = out.iter().fold(0.0_f32, |m, v| m.max(v.abs()));
        assert!(peak > 0.4 && peak <= 0.6);
        assert!(out[out.len() - 1].abs() < 1e-3);
        let fb = table_sine_to_saw();
        assert!((fb[256] - 1.0).abs() < 1e-6);
        assert!((fb[15 * 1024 + 256] - 0.5).abs() < 1e-6);
    }
}

#[cfg(test)]
pub(crate) mod quality_tests {
    use super::*;

    /// Render length: a tone of `m` cycles per window sits on bin `m` exactly.
    const N: usize = 32768;
    const PITCHES: [usize; 17] = [
        13, 19, 29, 43, 75, 139, 301, 421, 601, 1201, 1733, 3415, 5461, 7001, 8191, 11003, 13999,
    ];

    fn fft(re: &mut [f64], im: &mut [f64]) {
        let n = re.len();
        assert!(n.is_power_of_two() && im.len() == n);
        let mut j = 0usize;
        for i in 1..n {
            let mut bit = n >> 1;
            while j & bit != 0 {
                j ^= bit;
                bit >>= 1;
            }
            j |= bit;
            if i < j {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let mut len = 2usize;
        while len <= n {
            let half = len / 2;
            for k in 0..half {
                let (s, c) = (-std::f64::consts::TAU * k as f64 / len as f64).sin_cos();
                let mut a = k;
                while a < n {
                    let b = a + half;
                    let (vr, vi) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                    re[b] = re[a] - vr;
                    im[b] = im[a] - vi;
                    re[a] += vr;
                    im[a] += vi;
                    a += len;
                }
            }
            len <<= 1;
        }
    }

    fn spectrum(mut re: Vec<f64>) -> Vec<f64> {
        let n = re.len();
        let mut im = vec![0.0_f64; n];
        fft(&mut re, &mut im);
        (0..n / 2)
            .map(|k| 2.0 * (re[k] * re[k] + im[k] * im[k]).sqrt() / n as f64)
            .collect()
    }

    /// Amplitude at each bin below Nyquist; a sine of amplitude `a` on a bin reads `a`.
    pub(crate) fn amplitudes(x: &[f32]) -> Vec<f64> {
        spectrum(x.iter().map(|&v| v as f64).collect())
    }

    /// Power off the multiples of bin `m` over the power on them, in dB. The power on them counts
    /// as at least -60 dBFS so a silent render reads as clean.
    pub(crate) fn inharmonic_db(x: &[f32], m: usize) -> f64 {
        let (mut harm, mut other) = (0.0_f64, 0.0_f64);
        for (k, a) in amplitudes(x).iter().enumerate().skip(1) {
            if k % m == 0 {
                harm += a * a;
            } else {
                other += a * a;
            }
        }
        10.0 * (other.max(1e-30) / harm.max(1e-6)).log10()
    }

    /// The same for a tone whose fundamental sits near the fractional bin `bin`: the render is
    /// windowed and everything within 8 bins of a harmonic counts as that harmonic.
    pub(crate) fn off_harmonic_db(x: &[f32], bin: f64) -> f64 {
        off_harmonic_db_below(x, bin, usize::MAX)
    }

    /// `off_harmonic_db` over the bins under `top` only.
    pub(crate) fn off_harmonic_db_below(x: &[f32], bin: f64, top: usize) -> f64 {
        let n = x.len();
        let windowed: Vec<f64> = x
            .iter()
            .enumerate()
            .map(|(i, &v)| {
                let t = std::f64::consts::TAU * i as f64 / n as f64;
                let w = 0.35875 - 0.48829 * t.cos() + 0.14128 * (2.0 * t).cos() - 0.01168 * (3.0 * t).cos();
                v as f64 * w
            })
            .collect();
        let (mut harm, mut other) = (0.0_f64, 0.0_f64);
        for (k, a) in spectrum(windowed).iter().enumerate().take(top).skip(8) {
            let h = (k as f64 / bin).round();
            if h >= 1.0 && (k as f64 - h * bin).abs() <= 8.0 {
                harm += a * a;
            } else {
                other += a * a;
            }
        }
        10.0 * (other.max(1e-30) / harm.max(1e-6)).log10()
    }

    fn render(bank: &WavetableBank, pos: f32, m: usize) -> Vec<f32> {
        let cur = bank.cursor(pos, m as f32 / N as f32);
        (0..N)
            .map(|n| bank.read(&cur, ((n * m) % N) as f32 / N as f32))
            .collect()
    }

    fn db(ratio: f64) -> f64 {
        20.0 * ratio.log10()
    }

    fn saw_table() -> Vec<f32> {
        (0..WT_FRAMES * WT_SIZE)
            .map(|i| 1.0 - 2.0 * (i % WT_SIZE) as f32 / WT_SIZE as f32)
            .collect()
    }

    fn sine_frames(amp: impl Fn(usize) -> f32) -> Vec<f32> {
        (0..WT_FRAMES * WT_SIZE)
            .map(|i| amp(i / WT_SIZE) * (TAU * (i % WT_SIZE) as f32 / WT_SIZE as f32).sin())
            .collect()
    }

    /// Highest harmonic that is guaranteed to play at full level at `m` cycles per window.
    fn full_harmonics(m: usize) -> usize {
        ((0.7 * N as f64 / (2 * m) as f64) as usize).saturating_sub(1)
    }

    fn top_harmonic(bank: &WavetableBank, cur: &WtCursor) -> usize {
        let mut top = 0;
        for (&(off, _), &mix) in cur.level.iter().zip(&cur.mix) {
            if mix != 0.0 {
                if let Some(lv) = bank.lay.levels.iter().find(|lv| lv.off == off) {
                    top = top.max(lv.cap);
                }
            }
        }
        top
    }

    #[test]
    fn output_holds_nothing_but_harmonics_at_any_pitch() {
        let saw = WavetableBank::from_table("saw", &saw_table());
        for m in PITCHES {
            let d = inharmonic_db(&render(&saw, 0.3, m), m);
            assert!(d < -80.0, "saw at {m} cycles: {d:.1} dBc");
        }
        let lib = WavetableLibrary::new();
        for bank in lib.banks.iter().take(NUM_WT_BANKS) {
            for pos in [0.0, 0.4, 1.0] {
                for m in [19, 29, 43, 139, 601, 1733, 5461, 11003] {
                    // Below 43 cycles (63 Hz at 48 kHz) the widest levels hold fewer samples per
                    // cycle of their top harmonics, so their read images sit higher.
                    let floor = match m {
                        19 => -50.0,
                        29 => -70.0,
                        _ => -80.0,
                    };
                    let d = inharmonic_db(&render(bank, pos, m), m);
                    assert!(d < floor, "{} at {pos}, {m} cycles: {d:.1} dBc", bank.name);
                }
            }
        }
    }

    #[test]
    fn harmonics_reach_seven_tenths_of_nyquist_at_their_exact_level() {
        let saw = WavetableBank::from_table("saw", &saw_table());
        let x = std::f64::consts::PI / WT_SIZE as f64;
        for m in PITCHES {
            let h = full_harmonics(m).min(WT_SIZE / 2 - 1);
            if h < 2 {
                continue;
            }
            let a = amplitudes(&render(&saw, 0.0, m));
            let want = x.sin() / (x * h as f64).sin();
            let err = db(a[h * m] / a[m] / want);
            assert!(err.abs() < 0.05, "harmonic {h} at {m} cycles is off by {err:.3} dB");
        }
    }

    #[test]
    fn a_harmonic_has_the_same_level_at_every_pitch() {
        let lib = WavetableLibrary::new();
        let saw = WavetableBank::from_table("saw", &saw_table());
        let mut banks: Vec<&WavetableBank> = lib.banks.iter().take(NUM_WT_BANKS).collect();
        banks.push(&saw);
        for bank in banks {
            let low = amplitudes(&render(bank, 0.5, PITCHES[0]));
            for m in PITCHES {
                let a = amplitudes(&render(bank, 0.5, m));
                for h in [1usize, 2, 3, 5, 9] {
                    let want = low[h * PITCHES[0]];
                    if (h > 1 && h > full_harmonics(m)) || want < 0.01 {
                        continue;
                    }
                    let err = db(a[h * m] / want);
                    assert!(
                        err.abs() < 0.05,
                        "{}: harmonic {h} at {m} cycles is off by {err:.3} dB",
                        bank.name
                    );
                }
            }
        }
    }

    #[test]
    fn one_gain_per_table_keeps_relative_frame_level() {
        let ramp = WavetableBank::from_table("ramp", &sine_frames(|f| (f + 1) as f32 / WT_FRAMES as f32));
        for hz in [55.0, 1760.0, 7040.0] {
            for f in 0..WT_FRAMES {
                let pos = f as f32 / (WT_FRAMES - 1) as f32;
                let got = ramp.sample(0.25, pos, hz, 48_000.0);
                let want = PEAK_TARGET * (f + 1) as f32 / WT_FRAMES as f32;
                assert!((got - want).abs() < 2e-3, "frame {f} at {hz} Hz: {got} vs {want}");
            }
        }

        let mut table = vec![0.0_f32; WT_FRAMES * WT_SIZE];
        table[..WT_SIZE].copy_from_slice(&saw_table()[..WT_SIZE]);
        let quiet = sine_frames(|_| 0.25);
        table[(WT_FRAMES - 1) * WT_SIZE..].copy_from_slice(&quiet[..WT_SIZE]);
        let bank = WavetableBank::from_table("mixed", &table);
        let loud = amplitudes(&render(&bank, 0.0, 139))[139];
        let soft = amplitudes(&render(&bank, 1.0, 139))[139];
        let x = std::f64::consts::PI / WT_SIZE as f64;
        let want = 2.0 / (WT_SIZE as f64 * x.sin()) / 0.25;
        assert!((loud / soft / want - 1.0).abs() < 2e-3, "{} vs {want}", loud / soft);
    }

    #[test]
    fn sweeping_pitch_across_levels_never_steps() {
        let saw = WavetableBank::from_table("saw", &saw_table());
        let ratio = 2.0_f64.powf(1.0 / 4800.0);
        for phase in [0.0007_f32, 0.003, 0.013, 0.26, 0.5, 0.9993] {
            let mut inc = 3e-4_f64;
            let mut last = saw.read(&saw.cursor(0.3, inc as f32), phase);
            let mut worst = 0.0_f32;
            while inc < 0.6 {
                inc *= ratio;
                let now = saw.read(&saw.cursor(0.3, inc as f32), phase);
                worst = worst.max((now - last).abs());
                last = now;
            }
            assert!(worst < 3e-3, "phase {phase}: step of {worst}");
            assert_eq!(last, 0.0);
        }
    }

    #[test]
    fn no_level_in_use_holds_a_harmonic_above_nyquist() {
        let lib = WavetableLibrary::new();
        let bank = lib.bank(0);
        let mut inc = 1e-5_f32;
        while inc < 0.5 {
            for signed in [inc, -inc] {
                let cur = bank.cursor(0.5, signed);
                let top = top_harmonic(bank, &cur);
                assert!(top as f32 * inc <= 0.50005, "harmonic {top} at {inc} cycles per sample");
                if inc < 0.4 {
                    let least = ((0.5 / inc / 1.6) as usize).min(SPEC_BINS - 1);
                    assert!(top + 1 >= least, "only {top} harmonics at {inc} cycles per sample");
                }
            }
            inc *= 1.003;
        }
        for inc in [0.5, 0.75, 3.0, -0.5, f32::INFINITY, f32::NAN] {
            let cur = bank.cursor(0.5, inc);
            assert_eq!(top_harmonic(bank, &cur), 0);
            for phase in [0.0, 0.1, 0.77] {
                assert_eq!(bank.read(&cur, phase), 0.0);
            }
        }
    }

    #[test]
    fn frames_morph_through_a_cubic() {
        let last = (WT_FRAMES - 1) as f32;
        let curve = WavetableBank::from_table("curve", &sine_frames(|f| (f * f) as f32 / (last * last)));
        for f in 1..WT_FRAMES - 2 {
            let fp = f as f32 + 0.5;
            let got = curve.sample(0.25, fp / last, 110.0, 48_000.0);
            let want = PEAK_TARGET * fp * fp / (last * last);
            // A straight line between the two frames would miss by 1.06e-3.
            assert!(
                (got - want).abs() < 1e-4,
                "between frames {f} and {}: {got} vs {want}",
                f + 1
            );
        }
    }

    #[test]
    fn a_level_keeps_at_least_twice_nyquist_and_the_documented_memory() {
        let lay = layout();
        assert_eq!(lay.levels[0].cap, SPEC_BINS - 1);
        assert_eq!(lay.levels[WT_LEVELS - 1].cap, 1);
        for pair in lay.levels.windows(2) {
            assert!(pair[1].cap <= pair[0].cap && pair[1].inc_max > pair[0].inc_max);
        }
        for lv in &lay.levels {
            assert!(lv.len.is_power_of_two() && lv.len >= 4 * lv.cap);
            if lv.len < MAX_LEVEL_LEN {
                assert!(lv.len >= LEVEL_OVERSAMPLE * lv.cap);
            }
        }
        assert_eq!(lay.total, WT_FRAMES * 47_104);
    }
}

#[cfg(test)]
mod pool_tests {
    use super::*;

    const BLOCK: usize = 128;
    const SR: f32 = 48_000.0;

    fn block(lib: &mut WavetableLibrary, want: [Option<usize>; NUM_WT_LANES], idle: bool) {
        lib.begin_block(want, BLOCK, SR, idle);
        for _ in 0..BLOCK {
            lib.tick();
        }
    }

    fn sines(sign: f32) -> Vec<f32> {
        (0..WT_FRAMES * WT_SIZE)
            .map(|i| sign * (TAU * (i % WT_SIZE) as f32 / WT_SIZE as f32).sin())
            .collect()
    }

    #[test]
    fn an_engine_library_holds_pyramids_only_in_its_pool() {
        let per_bank = layout().total * 2 + WT_LEVELS * WT_FRAMES * 4;
        assert_eq!(WavetableLibrary::new().level_bytes(), NUM_WT_ALL * per_bank);
        let mut lib = WavetableLibrary::for_engine();
        let bound = POOL_SLOTS * per_bank;
        assert_eq!(lib.level_bytes(), bound);
        assert!(bound < 12_000_000, "{bound} bytes");
        block(&mut lib, [Some(0), Some(3), Some(NUM_WT_BANKS + 1)], false);
        for b in 0..NUM_WT_ALL {
            let other = (b + 5) % NUM_WT_ALL;
            for _ in 0..200 {
                block(&mut lib, [Some(b), Some(other), Some(2)], true);
            }
            assert_eq!(lib.level_bytes(), bound);
            assert_eq!(lib.lane_playing(0), Some(b));
            assert_eq!(lib.lane_playing(1), Some(other));
            assert_eq!(lib.lane_playing(2), Some(2));
        }
    }

    #[test]
    fn a_new_table_under_a_held_note_waits_for_its_pyramid_then_crossfades() {
        let (old, new) = (NUM_WT_BANKS, NUM_WT_BANKS + 1);
        let mut lib = WavetableLibrary::for_engine();
        lib.set_user_slot(0, &sines(1.0));
        block(&mut lib, [Some(old), None, None], false);
        assert_eq!(lib.lane_playing(0), Some(old));
        lib.set_user_slot(1, &sines(-1.0));

        let inc = 55.0 / SR;
        let fade = (XFADE_S * SR).round();
        let bound = PEAK_TARGET * (TAU * inc + 2.0 / fade) + 1e-4;
        let (mut ph, mut last, mut worst) = (0.0_f32, None::<f32>, 0.0_f32);
        let mut live = None;
        for blk in 1..=120 {
            lib.begin_block([Some(new), None, None], BLOCK, SR, false);
            for _ in 0..BLOCK {
                lib.tick();
                let p = lib.pool.as_deref().unwrap();
                let lane = &p.lanes[0];
                for s in [lane.cur, lane.old].into_iter().flatten() {
                    assert!(p.slots[s].holds.is_some(), "block {blk} reads a pyramid being built");
                }
                let view = lib.view(lane_index(0));
                let y = view.read(&view.cursor(0.0, inc), ph);
                assert!(y.is_finite(), "block {blk}");
                let want = PEAK_TARGET * (TAU * ph).sin();
                if blk < 70 {
                    assert!(
                        (y - want).abs() < 1e-3,
                        "block {blk}: the old table keeps playing, {y} vs {want}"
                    );
                }
                if live.is_some() {
                    assert!((y + want).abs() < 1e-3, "block {blk}: the new table, {y} vs {}", -want);
                }
                if let Some(l) = last {
                    worst = worst.max((y - l).abs());
                }
                last = Some(y);
                ph = (ph + inc).fract();
            }
            if live.is_none() && lib.lane_playing(0) == Some(new) {
                live = Some(blk);
            }
        }
        // 17 analysis units of 14336 and a pyramid of 4_341_760 take 70 grants of 65536; the
        // crossfade starts in block 70 and its 960 samples end in block 77.
        assert_eq!(live, Some(77));
        assert!(worst <= bound, "step {worst} against {bound}");
    }

    #[test]
    fn a_factory_bank_is_live_95_blocks_after_the_change() {
        let mut lib = WavetableLibrary::for_engine();
        block(&mut lib, [Some(0), None, None], false);
        let mut live = None;
        for blk in 1..=100 {
            block(&mut lib, [Some(3), None, None], false);
            if blk < 88 {
                assert_eq!(lib.lane_playing(0), Some(0), "block {blk}");
            }
            if live.is_none() && lib.lane_playing(0) == Some(3) {
                live = Some(blk);
            }
        }
        // 5_718_016 units of pyramid take 88 grants; the crossfade ends 7 blocks later.
        assert_eq!(live, Some(95));
        let cost: u32 = (0..BUILD_STEPS).map(|s| step_cost(s, SPEC_BINS - 1)).sum();
        assert_eq!(cost, 5_718_016);
        let user: u32 = (0..BUILD_STEPS).map(|s| step_cost(s, WT_SIZE / 2 - 1)).sum();
        assert_eq!(user, 4_341_760);
    }

    #[test]
    fn a_silent_engine_swaps_without_a_crossfade_and_the_first_block_builds_at_once() {
        let mut lib = WavetableLibrary::for_engine();
        block(&mut lib, [Some(5), Some(5), Some(7)], false);
        assert_eq!(lib.lane_playing(0), Some(5));
        assert_eq!(lib.lane_playing(2), Some(7));
        let mut blocks = 0;
        while lib.lane_playing(0) != Some(1) {
            block(&mut lib, [Some(1), None, None], true);
            blocks += 1;
            assert!(blocks <= 22, "an idle build takes a quarter of the blocks");
        }
        assert_eq!(lib.lane_playing(1), None);
    }

    #[test]
    fn previews_of_an_engine_library_match_the_built_banks() {
        let lib = WavetableLibrary::for_engine();
        let full = WavetableLibrary::new();
        let (mut a, mut b) = ([0.0_f32; 64], [0.0_f32; 64]);
        for bank in 0..NUM_WT_ALL {
            for frame in [0, 7, 15] {
                lib.preview_frame(bank, frame, &mut a);
                full.preview_frame(bank, frame, &mut b);
                let err = a.iter().zip(&b).fold(0.0_f32, |m, (x, y)| m.max((x - y).abs()));
                assert!(err < 0.03, "bank {bank} frame {frame}: {err}");
            }
        }
    }
}

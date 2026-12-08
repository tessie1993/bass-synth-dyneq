//! Band-limited wavetable banks.
//!
//! A bank holds `WT_FRAMES` morphing frames. Each frame is stored as `WT_LEVELS` band-limited
//! copies, three per octave, from its full spectrum down to the fundamental alone. Playback picks
//! the copy from the phase increment, fades into the next one before a harmonic can pass Nyquist,
//! reads samples through a cubic B-spline whose droop is cancelled in the stored spectra, and
//! morphs frames with a Catmull-Rom spline. One gain per table keeps the relative level of its
//! frames, and a harmonic has the same level at every pitch.

use std::f32::consts::{FRAC_PI_2, TAU};
use std::sync::{Arc, OnceLock};

/// Samples per frame of a table passed to `from_table` / `set_user_slot`.
pub const WT_SIZE: usize = 1024;
pub const WT_MASK: usize = WT_SIZE - 1;
pub const WT_FRAMES: usize = 16;
pub const NUM_WT_BANKS: usize = 8;
pub const NUM_WT_USER_SLOTS: usize = 4;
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
/// A level stores at least this many samples per cycle of its top harmonic, up to `MAX_LEVEL_LEN`.
const LEVEL_OVERSAMPLE: usize = 12;
/// Share of each level's pitch range, in levels, spent fading into the next one.
const FADE_SPAN: f64 = 0.5;
/// The loudest frame of a table, band-limited to `NORM_HARMONICS`, peaks at `PEAK_TARGET`.
const NORM_HARMONICS: usize = 256;
const NORM_LEN: usize = 1024;
const PEAK_TARGET: f32 = 0.95;
const FFT_MAX: usize = MAX_LEVEL_LEN;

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

struct Layout {
    levels: [Level; WT_LEVELS],
    total: usize,
}

fn layout() -> &'static Layout {
    static LAYOUT: OnceLock<Layout> = OnceLock::new();
    LAYOUT.get_or_init(|| {
        let mut levels = [Level {
            off: 0,
            len: 0,
            cap: 0,
            inc_max: 0.0,
            fade_from: 0.0,
            fade_gain: 0.0,
        }; WT_LEVELS];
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
            off += WT_FRAMES * len;
        }
        Layout { levels, total: off }
    })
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

/// Work buffers of a table build, allocated once so a build allocates nothing.
struct WtScratch {
    spec_re: Vec<f32>,
    spec_im: Vec<f32>,
    re: Vec<f32>,
    im: Vec<f32>,
    comp: Vec<f32>,
}

impl WtScratch {
    fn new() -> Self {
        Self {
            spec_re: vec![0.0; WT_FRAMES * SPEC_BINS],
            spec_im: vec![0.0; WT_FRAMES * SPEC_BINS],
            re: vec![0.0; FFT_MAX],
            im: vec![0.0; FFT_MAX],
            comp: vec![0.0; SPEC_BINS],
        }
    }
}

/// Frames `fa` and `fa + 1` into `re` and `im`: harmonics `1..=cap` of their spectra, scaled by
/// `gains` and, per harmonic, by `comp`.
fn synth_pair(
    spec_re: &[f32],
    spec_im: &[f32],
    comp: Option<&[f32]>,
    fa: usize,
    cap: usize,
    gains: (f32, f32),
    re: &mut [f32],
    im: &mut [f32],
) {
    let n = re.len();
    re.fill(0.0);
    im.fill(0.0);
    let (a, b) = (fa * SPEC_BINS, (fa + 1) * SPEC_BINS);
    for h in 1..=cap {
        let c = comp.map_or(1.0, |c| c[h]);
        let (ar, ai) = (spec_re[a + h] * gains.0 * c, spec_im[a + h] * gains.0 * c);
        let (br, bi) = (spec_re[b + h] * gains.1 * c, spec_im[b + h] * gains.1 * c);
        let m = n - h;
        re[h] = ar - bi;
        im[h] = ai + br;
        re[m] = ar + bi;
        im[m] = br - ai;
    }
    plan().fft(re, im, true);
}

/// Fills a bank's level data from `WT_FRAMES` frames of `len` samples (a power of two up to
/// `FACTORY_SIZE`). `each` levels every frame to the same peak; otherwise one gain serves the table.
fn build_levels(data: &mut [f32], src: &[f32], len: usize, each: bool, sc: &mut WtScratch) {
    let lay = layout();
    let WtScratch {
        spec_re,
        spec_im,
        re,
        im,
        comp,
    } = sc;
    let harm = len / 2 - 1;
    let scale = 0.5 / len as f32;
    for fa in (0..WT_FRAMES).step_by(2) {
        let (r, i) = (&mut re[..len], &mut im[..len]);
        for (d, &s) in r.iter_mut().zip(&src[fa * len..(fa + 1) * len]) {
            *d = if s.is_finite() { s.clamp(-1e6, 1e6) } else { 0.0 };
        }
        for (d, &s) in i.iter_mut().zip(&src[(fa + 1) * len..(fa + 2) * len]) {
            *d = if s.is_finite() { s.clamp(-1e6, 1e6) } else { 0.0 };
        }
        plan().fft(r, i, false);
        let (a, b) = (fa * SPEC_BINS, (fa + 1) * SPEC_BINS);
        for k in 1..=harm {
            let m = len - k;
            spec_re[a + k] = scale * (r[k] + r[m]);
            spec_im[a + k] = scale * (i[k] - i[m]);
            spec_re[b + k] = scale * (i[k] + i[m]);
            spec_im[b + k] = scale * (r[m] - r[k]);
        }
    }
    let spec_re: &[f32] = &spec_re[..];
    let spec_im: &[f32] = &spec_im[..];

    let mut peaks = [0.0_f32; WT_FRAMES];
    for fa in (0..WT_FRAMES).step_by(2) {
        let (r, i) = (&mut re[..NORM_LEN], &mut im[..NORM_LEN]);
        synth_pair(spec_re, spec_im, None, fa, NORM_HARMONICS.min(harm), (1.0, 1.0), r, i);
        peaks[fa] = r.iter().fold(0.0_f32, |m, v| m.max(v.abs()));
        peaks[fa + 1] = i.iter().fold(0.0_f32, |m, v| m.max(v.abs()));
    }
    let top = peaks.iter().fold(0.0_f32, |m, &p| m.max(p));
    let mut gains = [1.0_f32; WT_FRAMES];
    for (g, &p) in gains.iter_mut().zip(&peaks) {
        let p = if each { p } else { top };
        if p > 1e-4 {
            *g = PEAK_TARGET / p;
        }
    }

    let mut built: Option<(usize, usize, usize)> = None;
    for lv in &lay.levels {
        let (n, cap) = (lv.len, lv.cap.min(harm));
        if let Some((off, prev_n, prev_cap)) = built {
            if prev_n == n && prev_cap == cap {
                data.copy_within(off..off + WT_FRAMES * n, lv.off);
                continue;
            }
        }
        // The B-spline read has a sinc^4 response; dividing it out here leaves every harmonic exact.
        for (h, c) in comp.iter_mut().enumerate().take(cap + 1).skip(1) {
            let x = std::f64::consts::PI * h as f64 / n as f64;
            let s = x.sin() / x;
            *c = (1.0 / (s * s * s * s)) as f32;
        }
        for fa in (0..WT_FRAMES).step_by(2) {
            let (r, i) = (&mut re[..n], &mut im[..n]);
            synth_pair(
                spec_re,
                spec_im,
                Some(&comp[..]),
                fa,
                cap,
                (gains[fa], gains[fa + 1]),
                r,
                i,
            );
            data[lv.off + fa * n..][..n].copy_from_slice(r);
            data[lv.off + (fa + 1) * n..][..n].copy_from_slice(i);
        }
        built = Some((lv.off, n, cap));
    }
}

/// Where a read lands: up to two adjacent levels and up to four frames, with their weights.
#[derive(Clone, Copy)]
pub struct WtCursor {
    level: [(usize, usize); 2],
    mix: [f32; 2],
    frame: [usize; 4],
    frame_w: [f32; 4],
}

#[derive(Clone)]
pub struct WavetableBank {
    pub name: &'static str,
    /// Per level, `WT_FRAMES` frames of that level's length.
    data: Arc<[f32]>,
    lay: &'static Layout,
}

impl WavetableBank {
    fn build(name: &'static str, src: &[f32], len: usize, each: bool, sc: &mut WtScratch) -> Self {
        let lay = layout();
        let mut data = vec![0.0_f32; lay.total];
        build_levels(&mut data, src, len, each, sc);
        Self {
            name,
            data: Arc::from(data),
            lay,
        }
    }

    /// Replaces the content in place from `WT_FRAMES * WT_SIZE` samples.
    fn rebuild(&mut self, src: &[f32], sc: &mut WtScratch) {
        if Arc::get_mut(&mut self.data).is_none() {
            let own: Arc<[f32]> = Arc::from(&self.data[..]);
            self.data = own;
        }
        if let Some(data) = Arc::get_mut(&mut self.data) {
            build_levels(data, src, WT_SIZE, false, sc);
        }
    }

    fn private_copy(&self, name: &'static str) -> Self {
        Self {
            name,
            data: Arc::from(&self.data[..]),
            lay: self.lay,
        }
    }

    /// Levels and frames for a read at frame position `wt_pos` in [0, 1] and phase increment `inc`
    /// (cycles per sample, after every pitch modulation). No level it names holds a harmonic that
    /// `inc` would put above Nyquist; from half a cycle per sample up the read is silent.
    #[inline(always)]
    pub fn cursor(&self, wt_pos: f32, inc: f32) -> WtCursor {
        let levels = &self.lay.levels;
        let mut cur = WtCursor {
            level: [(0, MIN_LEVEL_LEN); 2],
            mix: [0.0; 2],
            frame: [0; 4],
            frame_w: [0.0, 1.0, 0.0, 0.0],
        };
        let a = inc.abs();
        if !(a < 0.5) {
            return cur;
        }
        let octave = ((a.to_bits() >> 23) & 0xff) as i32 - 126 + TOP_LOG2 as i32;
        let mut k = (octave * LEVELS_PER_OCTAVE as i32).clamp(0, WT_LEVELS as i32 - 1) as usize;
        while k < WT_LEVELS - 1 && a > levels[k].inc_max {
            k += 1;
        }
        let lv = &levels[k];
        let fade = if a > lv.fade_from {
            ((a - lv.fade_from) * lv.fade_gain).min(1.0)
        } else {
            0.0
        };
        cur.level[0] = (lv.off, lv.len);
        cur.mix[0] = 1.0 - fade;
        if k + 1 < WT_LEVELS {
            cur.level[1] = (levels[k + 1].off, levels[k + 1].len);
            cur.mix[1] = fade;
        }

        let pos = if wt_pos >= 0.0 { wt_pos.min(1.0) } else { 0.0 };
        let fp = pos * (WT_FRAMES - 1) as f32;
        let f = (fp as usize).min(WT_FRAMES - 1);
        let t = fp - f as f32;
        cur.frame = [
            f.saturating_sub(1),
            f,
            (f + 1).min(WT_FRAMES - 1),
            (f + 2).min(WT_FRAMES - 1),
        ];
        if t > 0.0 {
            let t2 = t * t;
            let t3 = t2 * t;
            cur.frame_w = [
                -0.5 * t3 + t2 - 0.5 * t,
                1.5 * t3 - 2.5 * t2 + 1.0,
                -1.5 * t3 + 2.0 * t2 + 0.5 * t,
                0.5 * t3 - 0.5 * t2,
            ];
        }
        cur
    }

    /// The table at `phase` (cycles; any real value) for a cursor of this bank.
    #[inline(always)]
    pub fn read(&self, cur: &WtCursor, phase: f32) -> f32 {
        const SIXTH: f32 = 1.0 / 6.0;
        let ph = phase - phase.floor();
        let data: &[f32] = &self.data;
        let mut out = 0.0_f32;
        for (&(off, len), &mix) in cur.level.iter().zip(&cur.mix) {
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
            let mut acc = 0.0_f32;
            for (&frame, &w) in cur.frame.iter().zip(&cur.frame_w) {
                if w == 0.0 {
                    continue;
                }
                let s = &data[off + frame * len..][..len];
                acc += w * (b0 * s[i0] + b1 * s[i1] + b2 * s[i2] + b3 * s[i3]);
            }
            out += mix * acc;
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
        Self::build(name, &src, WT_SIZE, false, &mut WtScratch::new())
    }

    /// One full-bandwidth frame at `out.len()` evenly spaced phases, for the waveform displays.
    pub fn preview_frame(&self, frame_idx: usize, out: &mut [f32]) {
        let f = frame_idx.min(WT_FRAMES - 1);
        let top = &self.lay.levels[0];
        let cur = WtCursor {
            level: [(top.off, top.len); 2],
            mix: [1.0, 0.0],
            frame: [f; 4],
            frame_w: [0.0, 1.0, 0.0, 0.0],
        };
        let n = out.len().max(1) as f32;
        for (i, slot) in out.iter_mut().enumerate() {
            *slot = self.read(&cur, i as f32 / n);
        }
    }
}

fn factory_banks() -> &'static [WavetableBank] {
    static BANKS: OnceLock<Vec<WavetableBank>> = OnceLock::new();
    BANKS.get_or_init(|| {
        let plan = plan();
        let sc = &mut WtScratch::new();
        vec![
            build_basic_shapes(plan, sc),
            build_analog_bass(plan, sc),
            build_monster_growl(plan, sc),
            build_reese_detune(plan, sc),
            build_fm_metallic(plan, sc),
            build_acid_303(plan, sc),
            build_sub_harmonic(plan, sc),
            build_digital_brutal(plan, sc),
        ]
    })
}

pub struct WavetableLibrary {
    pub banks: Vec<WavetableBank>,
    scratch: WtScratch,
}

impl WavetableLibrary {
    /// The built-in banks are built once per process and shared; the user slots are owned.
    pub fn new() -> Self {
        let factory = factory_banks();
        let mut banks = factory.to_vec();
        for name in USER_BANK_NAMES {
            banks.push(factory[0].private_copy(name));
        }
        Self {
            banks,
            scratch: WtScratch::new(),
        }
    }

    /// Replace the user bank from `WT_FRAMES * WT_SIZE` raw samples.
    pub fn set_user(&mut self, data: &[f32]) {
        self.set_user_slot(0, data);
    }

    /// Slot 0 is the shared user bank; slots 1.. hold the content-pack table of OSC A/B/C.
    /// The slot is rebuilt in place: nothing is allocated.
    pub fn set_user_slot(&mut self, slot: usize, data: &[f32]) {
        if data.len() < WT_FRAMES * WT_SIZE {
            return;
        }
        let slot = slot.min(NUM_WT_USER_SLOTS - 1);
        self.banks[NUM_WT_BANKS + slot].rebuild(&data[..WT_FRAMES * WT_SIZE], &mut self.scratch);
    }

    #[inline(always)]
    pub fn bank(&self, index: usize) -> &WavetableBank {
        &self.banks[index.min(self.banks.len() - 1)]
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

/// A built-in bank: every frame levelled to the same peak.
fn factory_bank(name: &'static str, frames: &[f32], sc: &mut WtScratch) -> WavetableBank {
    WavetableBank::build(name, frames, FACTORY_SIZE, true, sc)
}

fn build_basic_shapes(plan: &WtFftPlan, sc: &mut WtScratch) -> WavetableBank {
    // Sine -> Triangle -> Saw -> Square -> Narrow Pulse
    let frames = gen_frames(|i, p, m| {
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
    });
    factory_bank("Basic Shapes", &frames, sc)
}

fn build_analog_bass(plan: &WtFftPlan, sc: &mut WtScratch) -> WavetableBank {
    // Warm rounded saw -> saturated pulse -> thick sub-rich brass bass
    let frames = gen_harmonic_frames(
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
    );
    factory_bank("Analog Bass", &frames, sc)
}

fn build_monster_growl(plan: &WtFftPlan, sc: &mut WtScratch) -> WavetableBank {
    // Dubstep / Neuro formant-sculpted growl wavetable ("Yoi / Aa-Ee-Oo")
    let frames = gen_harmonic_frames(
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
    );
    factory_bank("Monster Growl", &frames, sc)
}

fn build_reese_detune(plan: &WtFftPlan, sc: &mut WtScratch) -> WavetableBank {
    // Phase-dispersed dual/triple harmonic stacks reminiscent of classic DnB Reese bass
    let frames = gen_harmonic_frames(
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
    );
    factory_bank("Reese Detune", &frames, sc)
}

fn build_fm_metallic(plan: &WtFftPlan, sc: &mut WtScratch) -> WavetableBank {
    // Classic 2-op and 3-op FM bass morphing from warm rubbery Donk to metallic neuro growl
    let inv_tau = 1.0 / TAU;
    let frames = gen_frames(|i, p, m| {
        let idx1 = 0.3 + m * 5.2;
        let idx2 = m * m * 3.0;
        let mod2 = plan.sin_i(3 * i) * idx2;
        let mod1 = plan.sin_phase(2.0 * p + mod2 * inv_tau) * idx1;
        let carrier = plan.sin_phase(p + mod1 * inv_tau);
        0.4 * plan.sin_i(i) + 0.75 * carrier
    });
    factory_bank("FM Metallic", &frames, sc)
}

fn build_acid_303(plan: &WtFftPlan, sc: &mut WtScratch) -> WavetableBank {
    // Diode-shaped saw -> squelchy resonant square hybrid
    let frames = gen_frames(|_, p, m| {
        let saw = 2.0 * p - 1.0;
        let sq = if p < (0.5 - 0.28 * m) { 1.0 } else { -1.0 };
        let res_ring = plan.sin_phase((4.0 + m * 10.0) * p) * (-3.5 * p).exp() * (0.3 + 0.7 * m);
        let raw = saw * (1.0 - m * 0.7) + sq * (m * 0.7) + res_ring;
        (raw * 1.4).tanh()
    });
    factory_bank("Acid 303", &frames, sc)
}

fn build_sub_harmonic(plan: &WtFftPlan, sc: &mut WtScratch) -> WavetableBank {
    // Pure club sub -> warm 2nd/3rd harmonics -> crunchy distorted octave sub
    let frames = gen_frames(|i, _, m| {
        let h1 = plan.sin_i(i);
        let h2 = plan.sin_i(2 * i) * (m * 0.55);
        let h3 = plan.sin_i(3 * i) * (m * m * 0.45);
        let h5 = plan.sin_i(5 * i) * (m.powi(3) * 0.3);
        let h7 = plan.sin_i(7 * i) * (m.powi(4) * 0.22);
        ((h1 + h2 + h3 + h5 + h7) * (1.0 + m * 0.8)).tanh()
    });
    factory_bank("Sub Harmonic", &frames, sc)
}

fn build_digital_brutal(plan: &WtFftPlan, sc: &mut WtScratch) -> WavetableBank {
    // Wavefolded Chebyshev & sync-edge modern bass waves
    let frames = gen_frames(|i, p, m| {
        let base = plan.sin_i(i) * (1.0 + m * 5.5);
        let folded = (base * FRAC_PI_2).sin();
        let sync_mult = 1.0 + m * 5.0;
        let sync_p = (p * sync_mult).fract();
        let sync_wave = (2.0 * sync_p - 1.0) * (1.0 - p);
        (folded * 0.7 + sync_wave * 0.5).tanh()
    });
    factory_bank("Digital Brutal", &frames, sc)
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
        for (k, a) in spectrum(windowed).iter().enumerate().skip(8) {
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

//! The running convolution: a direct-form head for taps `0..HEAD`, then one frequency-domain delay
//! line per level (see `kernel`). It works in ticks of `HEAD` samples. At a tick the smallest
//! level transforms its block in full (offset `HEAD`: its output is due at once); each larger level
//! starts a job when its block is complete and spreads that job (load, FFT, spectra into the delay
//! line, multiply-accumulate, inverse FFT, store) over every tick of the following period, a fixed
//! number of butterflies and products per tick. The job of period `j` is read during period `j + 1`,
//! which is exactly when its taps (from `2 S`) are due, so nothing is late and no block does more
//! than its share.
//!
//! Everything is allocated in `ConvState::new` and the kernels arrive as `Arc`s made off the audio
//! thread; `tick` only indexes fixed buffers and moves `Arc`s between slots, so the audio thread
//! never allocates or frees. A replaced kernel is parked in `retired` and dropped by `collect`,
//! which the host calls between blocks.

use super::fft::Plan;
use super::kernel::{bins, ConvKernel, HEAD, LEVELS, MAX_TAPS, PARTS_CAP, SIZES};
use std::sync::Arc;

/// Input history: the largest level reads `2 S` samples that end where its job starts while up to
/// `S` newer ones arrive, so `3 * 8192` must fit.
const HIST: usize = 32_768;
const MASK: usize = HIST - 1;
/// Silence long enough that every delay-line spectrum and every pending output is zero.
const QUIET: u64 = (MAX_TAPS + 4 * SIZES[LEVELS - 1]) as u64;
/// Kernel slots: the one playing and the one fading in.
const SLOTS: usize = 2;
const RETIRED: usize = 2;
/// Length of the crossfade from one kernel to the next.
pub const SWAP_FADE_S: f32 = 0.05;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Step {
    Load,
    Fft,
    Unpack,
    Mac,
    Pack,
    Ifft,
    Store,
    Done,
}

#[derive(Clone, Copy)]
struct Job {
    step: Step,
    at: usize,
    /// Kernel slots this job computes, and the one it is on.
    kmask: u8,
    k: usize,
    /// The slot being computed has no partitions on this level: store silence.
    zero: bool,
    start: u64,
    budget: usize,
}

const IDLE: Job = Job {
    step: Step::Done,
    at: 0,
    kmask: 0,
    k: 0,
    zero: true,
    start: 0,
    budget: 0,
};

struct Level {
    l: usize,
    s: usize,
    m: usize,
    nb: usize,
    cap: usize,
    plan: Plan,
    /// Input spectra, `[side][slot][bin]`.
    fdl_re: Vec<f32>,
    fdl_im: Vec<f32>,
    newest: usize,
    wr: Vec<f32>,
    wi: Vec<f32>,
    /// Accumulated product, `[side][bin]`.
    acc_re: Vec<f32>,
    acc_im: Vec<f32>,
    /// Output, `[kernel slot][buffer][side][sample]`.
    out: Vec<f32>,
    read: usize,
    /// Kernel slots the readable buffer was computed with.
    valid: u8,
    job: Job,
}

/// Work counters, for the bounded-work tests and a CPU readout.
#[derive(Clone, Copy, Default, Debug)]
pub struct Work {
    pub ops: u64,
    pub butterflies: u64,
}

impl Level {
    fn new(l: usize) -> Self {
        let (s, nb, cap) = (SIZES[l], bins(l), PARTS_CAP[l]);
        let m = 2 * s;
        Self {
            l,
            s,
            m,
            nb,
            cap,
            plan: Plan::new(m),
            fdl_re: vec![0.0; 2 * cap * nb],
            fdl_im: vec![0.0; 2 * cap * nb],
            newest: 0,
            wr: vec![0.0; m],
            wi: vec![0.0; m],
            acc_re: vec![0.0; 2 * nb],
            acc_im: vec![0.0; 2 * nb],
            out: vec![0.0; SLOTS * 2 * 2 * s],
            read: 0,
            valid: 0,
            job: IDLE,
        }
    }

    fn immediate(&self) -> bool {
        self.l == 0
    }

    #[inline(always)]
    fn out_at(&self, slot: usize, buf: usize, side: usize) -> usize {
        ((slot * 2 + buf) * 2 + side) * self.s
    }

    fn parts_of(&self, kern: &[Option<Arc<ConvKernel>>; SLOTS], k: usize) -> usize {
        kern[k].as_ref().map_or(0, |kn| kn.parts[self.l])
    }

    /// Ops of one job computing `kmask`.
    fn job_ops(&self, kern: &[Option<Arc<ConvKernel>>; SLOTS], kmask: u8) -> usize {
        let bfly = self.plan.butterflies();
        let mut ops = self.m + bfly + 2 * self.nb;
        for k in 0..SLOTS {
            if kmask & (1 << k) != 0 {
                let p = self.parts_of(kern, k);
                ops += if p == 0 {
                    self.s
                } else {
                    2 * p * self.nb + self.m + bfly + self.s
                };
            }
        }
        ops
    }

    fn start(&mut self, now: u64, kmask: u8, kern: &[Option<Arc<ConvKernel>>; SLOTS]) {
        let ticks = if self.immediate() { 1 } else { self.s / HEAD };
        self.newest = (self.newest + 1) % self.cap;
        self.job = Job {
            step: Step::Load,
            at: 0,
            kmask,
            k: 0,
            zero: true,
            start: now,
            budget: self.job_ops(kern, kmask).div_ceil(ticks),
        };
    }

    /// The next kernel of the job from slot `from` on, or Done.
    fn next_kernel(&mut self, from: usize, kern: &[Option<Arc<ConvKernel>>; SLOTS]) {
        let j = &mut self.job;
        j.at = 0;
        match (from..SLOTS).find(|&k| j.kmask & (1 << k) != 0) {
            Some(k) => {
                j.k = k;
                j.zero = kern[k].as_ref().is_none_or(|kn| kn.parts[self.l] == 0);
                j.step = if j.zero { Step::Store } else { Step::Mac };
                if !j.zero {
                    self.acc_re.fill(0.0);
                    self.acc_im.fill(0.0);
                }
            }
            None => j.step = Step::Done,
        }
    }

    /// Does at least `budget` ops of the job (all of it with `usize::MAX`).
    fn advance(
        &mut self,
        budget: usize,
        hist: &[Vec<f32>; 2],
        kern: &[Option<Arc<ConvKernel>>; SLOTS],
        work: &mut Work,
    ) {
        let mut left = budget;
        while left > 0 && self.job.step != Step::Done {
            let at = self.job.at;
            let done = match self.job.step {
                Step::Load => {
                    let n = (self.m - at).min(left);
                    let base = self.job.start.wrapping_sub(self.m as u64) as usize;
                    for i in at..at + n {
                        let h = (base.wrapping_add(i)) & MASK;
                        let r = self.plan.rev(i);
                        self.wr[r] = hist[0][h];
                        self.wi[r] = hist[1][h];
                    }
                    self.job.at += n;
                    work.ops += n as u64;
                    left -= n;
                    self.job.at == self.m
                }
                Step::Fft | Step::Ifft => {
                    let total = self.plan.butterflies();
                    let n = (total - at).min(left);
                    self.plan
                        .run(&mut self.wr, &mut self.wi, self.job.step == Step::Ifft, at, at + n);
                    self.job.at += n;
                    work.ops += n as u64;
                    work.butterflies += n as u64;
                    left -= n;
                    self.job.at == total
                }
                Step::Unpack => {
                    let n = (self.nb - at).min(left.div_ceil(2));
                    let (m, nb, slot) = (self.m, self.nb, self.newest);
                    for k in at..at + n {
                        let (a, b) = (self.wr[k], self.wi[k]);
                        let mk = (m - k) & (m - 1);
                        let (c, d) = (self.wr[mk], self.wi[mk]);
                        let il = slot * nb + k;
                        let ir = (self.cap + slot) * nb + k;
                        self.fdl_re[il] = 0.5 * (a + c);
                        self.fdl_im[il] = 0.5 * (b - d);
                        self.fdl_re[ir] = 0.5 * (b + d);
                        self.fdl_im[ir] = 0.5 * (c - a);
                    }
                    self.job.at += n;
                    work.ops += 2 * n as u64;
                    left = left.saturating_sub(2 * n);
                    self.job.at == self.nb
                }
                Step::Mac => {
                    let kn = kern[self.job.k].as_deref();
                    let parts = kn.map_or(0, |kn| kn.parts[self.l]);
                    let total = parts * self.nb;
                    let mut n = total.saturating_sub(at).min(left.div_ceil(2));
                    let mut u = at;
                    if let Some(kn) = kn {
                        while n > 0 {
                            let (p, k0) = (u / self.nb, u % self.nb);
                            let k1 = (k0 + n).min(self.nb);
                            let slot = (self.newest + self.cap - p) % self.cap;
                            for side in 0..2 {
                                let (hr, hi) = kn.spectrum(self.l, side, p);
                                let x = (side * self.cap + slot) * self.nb;
                                let a = side * self.nb;
                                for k in k0..k1 {
                                    let (xr, xi) = (self.fdl_re[x + k], self.fdl_im[x + k]);
                                    self.acc_re[a + k] += xr * hr[k] - xi * hi[k];
                                    self.acc_im[a + k] += xr * hi[k] + xi * hr[k];
                                }
                            }
                            n -= k1 - k0;
                            u += k1 - k0;
                        }
                    } else {
                        u = total;
                    }
                    let did = u.saturating_sub(at);
                    work.ops += 2 * did as u64;
                    left = left.saturating_sub(2 * did);
                    self.job.at = u.max(at);
                    self.job.at >= total
                }
                Step::Pack => {
                    let n = (self.m - at).min(left);
                    let (m, nb) = (self.m, self.nb);
                    for k in at..at + n {
                        let (y_re, y_im) = if k <= m / 2 {
                            (
                                self.acc_re[k] - self.acc_im[nb + k],
                                self.acc_im[k] + self.acc_re[nb + k],
                            )
                        } else {
                            let j = m - k;
                            (
                                self.acc_re[j] + self.acc_im[nb + j],
                                self.acc_re[nb + j] - self.acc_im[j],
                            )
                        };
                        let r = self.plan.rev(k);
                        self.wr[r] = y_re;
                        self.wi[r] = y_im;
                    }
                    self.job.at += n;
                    work.ops += n as u64;
                    left -= n;
                    self.job.at == self.m
                }
                Step::Store => {
                    let n = (self.s - at).min(left);
                    let w = 1 - self.read;
                    let (ol, or) = (self.out_at(self.job.k, w, 0), self.out_at(self.job.k, w, 1));
                    for j in at..at + n {
                        let (vl, vr) = if self.job.zero {
                            (0.0, 0.0)
                        } else {
                            (self.wr[self.s + j], self.wi[self.s + j])
                        };
                        self.out[ol + j] = vl;
                        self.out[or + j] = vr;
                    }
                    self.job.at += n;
                    work.ops += n as u64;
                    left -= n;
                    self.job.at == self.s
                }
                Step::Done => true,
            };
            if done {
                match self.job.step {
                    Step::Load => self.goto(Step::Fft),
                    Step::Fft => self.goto(Step::Unpack),
                    Step::Unpack => self.next_kernel(0, kern),
                    Step::Mac => self.goto(Step::Pack),
                    Step::Pack => self.goto(Step::Ifft),
                    Step::Ifft => self.goto(Step::Store),
                    Step::Store => {
                        let k = self.job.k;
                        self.next_kernel(k + 1, kern);
                    }
                    Step::Done => {}
                }
            }
        }
    }

    fn goto(&mut self, step: Step) {
        self.job.step = step;
        self.job.at = 0;
    }

    /// Makes the finished job's buffer the readable one.
    fn swap(&mut self) {
        self.read = 1 - self.read;
        self.valid = self.job.kmask;
    }
}

/// All the convolver's buffers, sized for `MAX_TAPS`.
pub struct ConvState {
    levels: Vec<Level>,
    hist: [Vec<f32>; 2],
    kern: [Option<Arc<ConvKernel>>; SLOTS],
    cur: Option<usize>,
    next: Option<usize>,
    draining: Option<(usize, u64)>,
    fade: Option<usize>,
    fade_len: usize,
    now: u64,
    quiet: u64,
    pub work: Work,
}

impl ConvState {
    /// Allocates about 4.3 MB: input spectra 3.15 MB, history, transform, accumulator and output buffers.
    pub fn new(sample_rate: f32) -> Self {
        Self {
            levels: (0..LEVELS).map(Level::new).collect(),
            hist: [vec![0.0; HIST], vec![0.0; HIST]],
            kern: [None, None],
            cur: None,
            next: None,
            draining: None,
            fade: None,
            fade_len: ((SWAP_FADE_S * sample_rate.max(8000.0)) as usize).max(HEAD),
            now: HIST as u64,
            quiet: QUIET,
            work: Work::default(),
        }
    }

    /// Bytes `new` allocates.
    pub fn bytes() -> usize {
        let per_level: usize = (0..LEVELS)
            .map(|l| {
                let (s, nb) = (SIZES[l], bins(l));
                4 * (2 * 2 * PARTS_CAP[l] * nb + 2 * 2 * s + 2 * 2 * nb + SLOTS * 4 * s + 2 * s + 2 * s)
            })
            .sum();
        per_level + 4 * 2 * HIST
    }

    pub fn clear(&mut self) {
        let cur = self.cur;
        for lv in &mut self.levels {
            lv.fdl_re.fill(0.0);
            lv.fdl_im.fill(0.0);
            lv.out.fill(0.0);
            lv.job = IDLE;
            lv.valid = cur.map_or(0, |c| 1 << c);
        }
        for h in &mut self.hist {
            h.fill(0.0);
        }
        self.quiet = QUIET;
    }

    fn free_slot(&self) -> Option<usize> {
        (0..SLOTS).find(|&k| self.kern[k].is_none())
    }

    fn park(retired: &mut [Option<Arc<ConvKernel>>; RETIRED], k: Arc<ConvKernel>) -> Result<(), Arc<ConvKernel>> {
        match retired.iter_mut().find(|r| r.is_none()) {
            Some(r) => {
                *r = Some(k);
                Ok(())
            }
            None => Err(k),
        }
    }

    /// Kernel hand-over, crossfade and retirement; runs at every tick.
    fn schedule(&mut self, pending: &mut Option<Arc<ConvKernel>>, retired: &mut [Option<Arc<ConvKernel>>; RETIRED]) {
        if let Some((k, until)) = self.draining {
            if self.now >= until {
                if let Some(old) = self.kern[k].take() {
                    if let Err(old) = Self::park(retired, old) {
                        self.kern[k] = Some(old);
                        return;
                    }
                }
                self.draining = None;
            }
        }
        if self.next.is_some() || self.draining.is_some() || pending.is_none() {
            return;
        }
        if self.quiet >= QUIET {
            // Nothing sounds and nothing is queued: the new kernel can play from now.
            if let Some(c) = self.cur {
                if let Some(old) = self.kern[c].take() {
                    if let Err(old) = Self::park(retired, old) {
                        self.kern[c] = Some(old);
                        return;
                    }
                }
            }
            let slot = self.cur.or_else(|| self.free_slot()).unwrap_or(0);
            self.kern[slot] = pending.take();
            self.cur = Some(slot);
            // Every buffer and delay line holds silence: drop the jobs in flight and read zeros.
            for lv in &mut self.levels {
                lv.job = IDLE;
                lv.valid = 1 << slot;
            }
            return;
        }
        if let Some(slot) = self.free_slot() {
            self.kern[slot] = pending.take();
            self.next = Some(slot);
            self.fade = None;
            // Buffers still marked with this slot were computed with the kernel it held before.
            for lv in &mut self.levels {
                lv.valid &= !(1 << slot);
                lv.job.kmask &= !(1 << slot);
            }
        }
    }

    fn kmask(&self) -> u8 {
        self.cur.map_or(0, |k| 1 << k) | self.next.map_or(0, |k| 1 << k)
    }

    fn tick(&mut self, pending: &mut Option<Arc<ConvKernel>>, retired: &mut [Option<Arc<ConvKernel>>; RETIRED]) {
        self.schedule(pending, retired);
        let kmask = self.kmask();
        let now = self.now;
        let Self {
            levels,
            hist,
            kern,
            work,
            ..
        } = self;
        for lv in levels.iter_mut() {
            if now % lv.s as u64 == 0 {
                if lv.immediate() {
                    lv.start(now, kmask, kern);
                    lv.advance(usize::MAX, hist, kern, work);
                    lv.swap();
                } else {
                    if lv.job.step != Step::Done {
                        lv.advance(usize::MAX, hist, kern, work);
                    }
                    if lv.job.start != 0 {
                        lv.swap();
                    }
                    lv.start(now, kmask, kern);
                    let b = lv.job.budget;
                    lv.advance(b, hist, kern, work);
                }
            } else {
                let b = lv.job.budget;
                lv.advance(b, hist, kern, work);
            }
        }
        if let (Some(n), None) = (self.next, self.fade) {
            if self.levels.iter().all(|lv| lv.valid & (1 << n) != 0) {
                self.fade = Some(0);
            }
        }
    }

    /// Output of kernel slot `k` at the current sample (the head reads the newest input).
    #[inline(always)]
    fn slot_out(&self, k: usize) -> (f32, f32) {
        let Some(kn) = self.kern[k].as_deref() else {
            return (0.0, 0.0);
        };
        let now = self.now as usize;
        let mut y = [0.0_f32; 2];
        for (side, ys) in y.iter_mut().enumerate() {
            let h = kn.head(side);
            let x = &self.hist[side];
            let mut acc = 0.0_f32;
            for (d, &hd) in h.iter().enumerate() {
                acc += hd * x[(now.wrapping_sub(d)) & MASK];
            }
            *ys = acc;
        }
        for lv in &self.levels {
            if lv.valid & (1 << k) != 0 {
                let pos = now % lv.s;
                y[0] += lv.out[lv.out_at(k, lv.read, 0) + pos];
                y[1] += lv.out[lv.out_at(k, lv.read, 1) + pos];
            }
        }
        (y[0], y[1])
    }

    /// One stereo sample in, the convolved sample out.
    #[inline(always)]
    pub fn process(
        &mut self,
        l: f32,
        r: f32,
        pending: &mut Option<Arc<ConvKernel>>,
        retired: &mut [Option<Arc<ConvKernel>>; RETIRED],
    ) -> (f32, f32) {
        if self.now % HEAD as u64 == 0 {
            self.tick(pending, retired);
        }
        let i = self.now as usize & MASK;
        self.hist[0][i] = l;
        self.hist[1][i] = r;
        self.quiet = if l == 0.0 && r == 0.0 {
            self.quiet.saturating_add(1)
        } else {
            0
        };
        let a = self.cur.map_or((0.0, 0.0), |k| self.slot_out(k));
        let out = match (self.next, self.fade) {
            (Some(n), Some(f)) => {
                let b = self.slot_out(n);
                let g = 0.5 - 0.5 * (std::f32::consts::PI * f as f32 / self.fade_len as f32).cos();
                let o = (a.0 + (b.0 - a.0) * g, a.1 + (b.1 - a.1) * g);
                if f + 1 >= self.fade_len {
                    self.draining = self
                        .cur
                        .map(|c| (c, self.now + 2 * SIZES[LEVELS - 1] as u64 + HEAD as u64));
                    self.cur = Some(n);
                    self.next = None;
                    self.fade = None;
                } else {
                    self.fade = Some(f + 1);
                }
                o
            }
            _ => a,
        };
        self.now += 1;
        out
    }

    /// A kernel is playing (not silence).
    pub fn has_kernel(&self) -> bool {
        self.cur.is_some_and(|k| self.kern[k].is_some())
    }

    /// A new kernel waits for its first blocks or is fading in.
    pub fn swapping(&self) -> bool {
        self.next.is_some()
    }

    /// Taps of the kernel playing.
    pub fn taps(&self) -> usize {
        self.cur.and_then(|k| self.kern[k].as_ref()).map_or(0, |k| k.taps)
    }
}

/// The convolver as the rack holds it: no buffers until the first kernel arrives.
pub struct Convolver {
    state: Option<Box<ConvState>>,
    pending: Option<Arc<ConvKernel>>,
    retired: [Option<Arc<ConvKernel>>; RETIRED],
    sample_rate: f32,
}

impl Convolver {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            state: None,
            pending: None,
            retired: [None, None],
            sample_rate,
        }
    }

    /// Hands a kernel to the audio thread: it fades in as soon as the delay lines have run it.
    /// Allocates the buffers the first time. Call between blocks.
    pub fn install(&mut self, k: Arc<ConvKernel>) {
        if self.state.is_none() {
            self.state = Some(Box::new(ConvState::new(self.sample_rate)));
        }
        self.pending = Some(k);
        self.collect();
    }

    /// Drops the kernels the audio thread let go of. Call between blocks.
    pub fn collect(&mut self) {
        for r in &mut self.retired {
            *r = None;
        }
    }

    pub fn clear(&mut self) {
        if let Some(s) = self.state.as_deref_mut() {
            s.clear();
        }
    }

    #[inline(always)]
    pub fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        match self.state.as_deref_mut() {
            Some(s) => s.process(l, r, &mut self.pending, &mut self.retired),
            None => (0.0, 0.0),
        }
    }

    pub fn state(&self) -> Option<&ConvState> {
        self.state.as_deref()
    }

    /// A kernel waits to be taken by the audio thread.
    pub fn pending(&self) -> bool {
        self.pending.is_some()
    }
}

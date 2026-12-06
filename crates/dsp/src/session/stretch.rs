//! Time-stretch engines for warped audio: granular overlap-add with waveform-similarity search
//! (TONES), granular with random grain offsets (TEXTURE) and a phase vocoder with identity phase
//! locking, transient phase reset and spectral-envelope formant correction (COMPLEX, COMPLEX PRO).
//!
//! Every frame starts on a fixed synthesis hop and reads the source around the position the warp
//! map gives for the frame's centre, looked up ahead of the output; tempo, marker and loop changes
//! therefore land per frame and the output stays on the grid without added latency. Buffers are
//! allocated once in `new`; `tick` never allocates.

use super::clips::WarpMode;

pub const FFT_MAX: usize = 8192;
pub const GRAIN_MAX: usize = 16384;
const RING: usize = 32768;
const MASK: usize = RING - 1;
const STRIP: usize = 65536;
const TAIL: usize = 256;
const TAU64: f64 = std::f64::consts::TAU;

/// Where a stretcher reads from: the warp map and the source audio.
pub trait WarpSource {
    /// Source frame `d` output samples from now (negative `d` looks back).
    fn at(&self, d: f64) -> f64;
    /// Channel `ch` at fractional source frame `x`; silent or wrapped outside the played region.
    fn read(&self, ch: usize, x: f64) -> f32;
    fn stereo(&self) -> bool;
    /// Source frames of the transients, ascending.
    fn transients(&self) -> &[f64];
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StretchCfg {
    pub mode: WarpMode,
    /// Pitch ratio independent of the tempo (2.0 = an octave up).
    pub pitch: f64,
    /// 0 LOW, 1 NORMAL, 2 HIGH.
    pub quality: u8,
    pub grain_ms: f32,
    /// TEXTURE grain offset randomness 0..100.
    pub flux: f32,
    /// COMPLEX PRO formant preservation 0..100.
    pub formants: f32,
    /// COMPLEX PRO envelope resolution: cepstral coefficients kept (at 48 kHz).
    pub env_res: f32,
}

impl Default for StretchCfg {
    fn default() -> Self {
        Self {
            mode: WarpMode::Complex,
            pitch: 1.0,
            quality: 1,
            grain_ms: 40.0,
            flux: 0.0,
            formants: 100.0,
            env_res: 128.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameSize {
    pub n: usize,
    pub hop: usize,
    pub spectral: bool,
}

/// Frame length and synthesis hop for a mode and quality at sample rate `sr`.
pub fn frame_size(cfg: &StretchCfg, sr: f32) -> FrameSize {
    let scale = if sr > 64_000.0 { 2 } else { 1 };
    match cfg.mode {
        WarpMode::Complex | WarpMode::ComplexPro => {
            let pro = cfg.mode == WarpMode::ComplexPro;
            let (n, ov) = match (pro, cfg.quality) {
                (false, 0) => (1024, 2),
                (false, 1) => (2048, 4),
                (false, _) => (4096, 4),
                (true, 0) => (2048, 2),
                (true, 1) => (4096, 4),
                (true, _) => (4096, 8),
            };
            let n = (n * scale).min(FFT_MAX);
            FrameSize {
                n,
                hop: n / ov,
                spectral: true,
            }
        }
        _ => {
            let ms = if cfg.grain_ms.is_finite() {
                cfg.grain_ms.clamp(10.0, 200.0)
            } else {
                40.0
            };
            let n = ((ms * 0.001 * sr) as usize).clamp(64, GRAIN_MAX) & !3;
            let ov = if cfg.quality >= 2 { 4 } else { 2 };
            FrameSize {
                n,
                hop: n / ov,
                spectral: false,
            }
        }
    }
}

/// Whether a mode runs through a `Stretcher` (the others are read sample by sample).
#[inline]
pub fn is_stretch_mode(m: WarpMode) -> bool {
    matches!(
        m,
        WarpMode::Tones | WarpMode::Texture | WarpMode::Complex | WarpMode::ComplexPro
    )
}

/// In-place radix-2 complex FFT for power-of-two sizes up to `FFT_MAX`, sharing one twiddle table.
pub struct Fft {
    tw_re: Vec<f32>,
    tw_im: Vec<f32>,
}

impl Fft {
    pub fn new() -> Self {
        let h = FFT_MAX / 2;
        let mut tw_re = Vec::with_capacity(h);
        let mut tw_im = Vec::with_capacity(h);
        for k in 0..h {
            let a = -TAU64 * k as f64 / FFT_MAX as f64;
            tw_re.push(a.cos() as f32);
            tw_im.push(a.sin() as f32);
        }
        Self { tw_re, tw_im }
    }

    /// Unnormalised transform of the first `n` values; `inverse` uses conjugate twiddles.
    pub fn run(&self, re: &mut [f32], im: &mut [f32], n: usize, inverse: bool) {
        debug_assert!(n.is_power_of_two() && n <= FFT_MAX);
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
        let sign = if inverse { -1.0 } else { 1.0 };
        let mut len = 2;
        while len <= n {
            let half = len / 2;
            let step = FFT_MAX / len;
            let mut start = 0;
            while start < n {
                for k in 0..half {
                    let wr = self.tw_re[k * step];
                    let wi = self.tw_im[k * step] * sign;
                    let (a, b) = (start + k, start + k + half);
                    let xr = re[b] * wr - im[b] * wi;
                    let xi = re[b] * wi + im[b] * wr;
                    re[b] = re[a] - xr;
                    im[b] = im[a] - xi;
                    re[a] += xr;
                    im[a] += xi;
                }
                start += len;
            }
            len <<= 1;
        }
    }
}

impl Default for Fft {
    fn default() -> Self {
        Self::new()
    }
}

#[inline]
fn princarg(p: f64) -> f64 {
    p - TAU64 * (p / TAU64).round()
}

pub struct Stretcher {
    sr: f32,
    fft: Fft,
    ring: [Vec<f32>; 2],
    tail: [Vec<f32>; 2],
    tail_n: usize,
    tail_i: usize,
    pos: usize,
    j: usize,
    fs: FrameSize,
    key: u64,
    live: bool,
    win: Vec<f32>,
    norm: Vec<f32>,
    a_re: Vec<f32>,
    a_im: Vec<f32>,
    b_re: Vec<f32>,
    b_im: Vec<f32>,
    mag: Vec<f32>,
    mag_b: Vec<f32>,
    ph_a: Vec<f32>,
    out_ph: Vec<f32>,
    ph_b: Vec<f32>,
    xl: [Vec<f32>; 2],
    xr: [Vec<f32>; 2],
    yl: [Vec<f32>; 2],
    yr: [Vec<f32>; 2],
    env: Vec<f32>,
    peaks: Vec<u32>,
    strip: Vec<f32>,
    nat: Vec<f32>,
    offs: Vec<i32>,
    prev_x: f64,
    has_prev: bool,
    reset_next: bool,
    was_reset: bool,
    lock_t: f64,
    last_v: f64,
    rng: u32,
}

impl Stretcher {
    pub fn new(sr: f32) -> Self {
        let h = FFT_MAX / 2 + 1;
        let z = |n: usize| vec![0.0_f32; n];
        Self {
            sr,
            fft: Fft::new(),
            ring: [z(RING), z(RING)],
            tail: [z(TAIL), z(TAIL)],
            tail_n: 0,
            tail_i: 0,
            pos: 0,
            j: 0,
            fs: FrameSize {
                n: 0,
                hop: 1,
                spectral: false,
            },
            key: u64::MAX,
            live: false,
            win: z(GRAIN_MAX),
            norm: z(GRAIN_MAX),
            a_re: z(FFT_MAX),
            a_im: z(FFT_MAX),
            b_re: z(FFT_MAX),
            b_im: z(FFT_MAX),
            mag: z(h),
            mag_b: z(h),
            ph_a: z(h),
            out_ph: z(h),
            ph_b: z(h),
            xl: [z(h), z(h)],
            xr: [z(h), z(h)],
            yl: [z(h), z(h)],
            yr: [z(h), z(h)],
            env: z(FFT_MAX),
            peaks: vec![0; h],
            strip: z(STRIP),
            nat: z(GRAIN_MAX),
            offs: vec![0; GRAIN_MAX],
            prev_x: 0.0,
            has_prev: false,
            reset_next: true,
            was_reset: false,
            lock_t: f64::NAN,
            last_v: 1.0,
            rng: 0x9E37_79B9,
        }
    }

    /// Forgets the playing material; the next `tick` starts afresh (frames before now are rebuilt).
    #[inline]
    pub fn idle(&mut self) {
        self.live = false;
    }

    /// Output delay the read-ahead compensates, in output frames.
    pub fn lookahead(cfg: &StretchCfg, sr: f32) -> usize {
        frame_size(cfg, sr).n / 2
    }

    /// One output frame. `key` names the material (placement and edit epoch): a new key keeps the
    /// frames already overlapping now, so the change crossfades over one frame.
    pub fn tick<S: WarpSource>(&mut self, key: u64, cfg: &StretchCfg, src: &S) -> (f32, f32) {
        let fs = frame_size(cfg, self.sr);
        if !self.live || fs != self.fs {
            self.restart(fs, cfg, src);
            self.key = key;
        } else if key != self.key {
            self.key = key;
            self.has_prev = false;
            self.reset_next = true;
        }
        if self.j == 0 {
            self.frame(0, cfg, src);
        }
        let i = self.pos & MASK;
        let k = 1.0 / self.norm[self.j];
        let (mut l, mut r) = (self.ring[0][i] * k, self.ring[1][i] * k);
        self.ring[0][i] = 0.0;
        self.ring[1][i] = 0.0;
        if self.tail_i < self.tail_n {
            let w = self.tail_i as f32 / self.tail_n as f32;
            l = l * w + self.tail[0][self.tail_i];
            r = r * w + self.tail[1][self.tail_i];
            self.tail_i += 1;
        }
        self.pos = self.pos.wrapping_add(1);
        self.j += 1;
        if self.j >= self.fs.hop {
            self.j = 0;
        }
        if !(l.is_finite() && r.is_finite()) {
            return (0.0, 0.0);
        }
        (l, r)
    }

    fn restart<S: WarpSource>(&mut self, fs: FrameSize, cfg: &StretchCfg, src: &S) {
        // Keep a short faded copy of what was sounding so a mode or size change does not click.
        self.tail_n = 0;
        self.tail_i = 0;
        if self.live && self.fs.n > 0 {
            let valid = (self.fs.hop - self.j).min(TAIL);
            let mut jj = self.j;
            for t in 0..valid {
                let i = self.pos.wrapping_add(t) & MASK;
                let k = 1.0 / self.norm[jj];
                let g = 1.0 - t as f32 / valid as f32;
                self.tail[0][t] = self.ring[0][i] * k * g;
                self.tail[1][t] = self.ring[1][i] * k * g;
                jj += 1;
            }
            self.tail_n = valid;
        }
        self.ring[0].iter_mut().for_each(|v| *v = 0.0);
        self.ring[1].iter_mut().for_each(|v| *v = 0.0);
        self.fs = fs;
        let n = fs.n;
        for i in 0..n {
            self.win[i] = (0.5 - 0.5 * (TAU64 * i as f64 / n as f64).cos()) as f32;
        }
        for j in 0..fs.hop {
            let mut s = 0.0;
            let mut i = j;
            while i < n {
                s += if fs.spectral {
                    self.win[i] * self.win[i]
                } else {
                    self.win[i]
                };
                i += fs.hop;
            }
            self.norm[j] = s.max(1e-3);
        }
        self.out_ph.iter_mut().for_each(|v| *v = 0.0);
        self.has_prev = false;
        self.reset_next = true;
        self.was_reset = false;
        self.lock_t = f64::NAN;
        self.live = true;
        self.j = 0;
        let ov = (n / fs.hop) as isize;
        for k in (1..ov).rev() {
            self.frame(-k * fs.hop as isize, cfg, src);
        }
    }

    #[inline]
    fn rand(&mut self) -> f64 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        x as f64 / u32::MAX as f64
    }

    /// Source position and signed speed (source frames per output frame) for a frame centred `d` ahead.
    fn locate<S: WarpSource>(&mut self, d: f64, src: &S) -> (f64, f64) {
        let x = src.at(d);
        let v = src.at(d + 0.5) - src.at(d - 0.5);
        let v = if v.is_finite() && v.abs() < 64.0 {
            v
        } else {
            self.last_v
        };
        self.last_v = v;
        (if x.is_finite() { x } else { 0.0 }, v)
    }

    /// Moves `x` so the source runs at its own speed around a transient inside the frame: every
    /// frame that would contain it then places it at the same output sample.
    /// Returns (locked, entered a new transient).
    fn lock(&mut self, x: &mut f64, v: f64, n: usize, tr: &[f64]) -> (bool, bool) {
        if tr.is_empty() || v <= 1e-6 {
            self.lock_t = f64::NAN;
            return (false, false);
        }
        let k = tr.partition_point(|&t| t < *x);
        let mut best: Option<(f64, f64)> = None;
        for idx in [k.wrapping_sub(1), k] {
            if let Some(&t) = tr.get(idx) {
                let dt = (t - *x).abs();
                if dt < n as f64 * 0.5 && best.map_or(true, |(b, _)| dt < b) {
                    best = Some((dt, t));
                }
            }
        }
        match best {
            Some((_, t)) => {
                *x = t - (t - *x) / v;
                let entered = self.lock_t != t;
                self.lock_t = t;
                (true, entered)
            }
            None => {
                self.lock_t = f64::NAN;
                (false, false)
            }
        }
    }

    fn frame<S: WarpSource>(&mut self, so: isize, cfg: &StretchCfg, src: &S) {
        if self.fs.spectral {
            self.pv_frame(so, cfg, src);
        } else {
            self.grain_frame(so, cfg, src);
        }
    }

    #[inline]
    fn add(&mut self, so: isize, i: usize, l: f32, r: f32) {
        let at = self.pos.wrapping_add((so + i as isize) as usize) & MASK;
        self.ring[0][at] += l;
        self.ring[1][at] += r;
    }

    fn grain_frame<S: WarpSource>(&mut self, so: isize, cfg: &StretchCfg, src: &S) {
        let n = self.fs.n;
        let (mut x, v) = self.locate(so as f64 + n as f64 * 0.5, src);
        let dir = if v < 0.0 { -1.0 } else { 1.0 };
        let p = if cfg.pitch.is_finite() {
            cfg.pitch.clamp(0.0625, 16.0)
        } else {
            1.0
        };
        let (locked, _) = self.lock(&mut x, v, n, src.transients());
        match cfg.mode {
            WarpMode::Texture => {
                let f = (cfg.flux.clamp(0.0, 100.0) as f64) * 0.01;
                if f > 0.0 && !locked {
                    x += (self.rand() * 2.0 - 1.0) * f * n as f64 * 0.5 * p;
                }
            }
            _ => {
                if !locked && self.has_prev && !self.reset_next {
                    x = self.wsola(x, dir, p, cfg.quality, src);
                }
            }
        }
        self.reset_next = false;
        self.prev_x = x;
        self.has_prev = true;
        let c = n as f64 * 0.5;
        let start = if so < 0 { (-so) as usize } else { 0 };
        let stereo = src.stereo();
        for i in start..n {
            let xi = x + (i as f64 - c) * p * dir;
            let w = self.win[i];
            let l = src.read(0, xi) * w;
            let r = if stereo { src.read(1, xi) * w } else { l };
            self.add(so, i, l, r);
        }
    }

    /// Waveform-similarity search: the grain start within +-tolerance whose first overlap region
    /// best correlates with the natural continuation of the previous grain.
    fn wsola<S: WarpSource>(&mut self, x: f64, dir: f64, p: f64, quality: u8, src: &S) -> f64 {
        let n = self.fs.n;
        let hop = self.fs.hop;
        let nat = self.prev_x + dir * hop as f64 * p;
        let len = n - hop;
        let (stride, coarse) = match quality {
            0 => (8usize, 8isize),
            1 => (4, 4),
            _ => (2, 2),
        };
        let tol = (n / 4).min((0.012 * self.sr) as usize) as isize;
        let m = len / stride;
        if m < 4 || tol < 2 {
            return x;
        }
        let c = n as f64 * 0.5;
        let stereo = src.stereo();
        let mono = |xx: f64| {
            if stereo {
                0.5 * (src.read(0, xx) + src.read(1, xx))
            } else {
                src.read(0, xx)
            }
        };
        let (mut omin, mut omax) = (i32::MAX, i32::MIN);
        for t in 0..m {
            let u = (t * stride) as f64 - c;
            self.nat[t] = mono(nat + u * p * dir);
            let o = (u * p * dir).round() as i32;
            self.offs[t] = o;
            omin = omin.min(o);
            omax = omax.max(o);
        }
        let span = (omax - omin) as isize + 2 * tol + 1;
        if span as usize > STRIP {
            return x;
        }
        let base = x.round() - tol as f64 + omin as f64;
        for k in 0..span as usize {
            self.strip[k] = mono(base + k as f64);
        }
        let corr = |d: isize, nat: &[f32], offs: &[i32], strip: &[f32]| -> f32 {
            let mut s = 0.0;
            let sh = (d + tol) as i32 - omin;
            for t in 0..m {
                s += nat[t] * strip[(offs[t] + sh) as usize];
            }
            s
        };
        let (mut best, mut best_v) = (0isize, f32::NEG_INFINITY);
        let mut d = -tol;
        while d <= tol {
            let v = corr(d, &self.nat, &self.offs, &self.strip);
            if v > best_v {
                best_v = v;
                best = d;
            }
            d += coarse;
        }
        let (lo, hi) = ((best - coarse + 1).max(-tol), (best + coarse - 1).min(tol));
        for d in lo..=hi {
            let v = corr(d, &self.nat, &self.offs, &self.strip);
            if v > best_v {
                best_v = v;
                best = d;
            }
        }
        if best_v <= 0.0 {
            return x;
        }
        x.round() + best as f64
    }

    fn fill<S: WarpSource>(re: &mut [f32], im: &mut [f32], win: &[f32], n: usize, x: f64, dir: f64, src: &S) {
        let c = n as f64 * 0.5;
        let stereo = src.stereo();
        for i in 0..n {
            let xi = x + (i as f64 - c) * dir;
            re[i] = src.read(0, xi) * win[i];
            im[i] = if stereo { src.read(1, xi) * win[i] } else { 0.0 };
        }
    }

    fn pv_frame<S: WarpSource>(&mut self, so: isize, cfg: &StretchCfg, src: &S) {
        let n = self.fs.n;
        let hop = self.fs.hop;
        let h = n / 2;
        let (mut x, v) = self.locate(so as f64 + n as f64 * 0.5, src);
        let dir = if v < 0.0 { -1.0 } else { 1.0 };
        let p = if cfg.pitch.is_finite() {
            cfg.pitch.clamp(0.0625, 16.0)
        } else {
            1.0
        };
        let (_, entered) = self.lock(&mut x, v, n, src.transients());
        let stereo = src.stereo();
        Self::fill(&mut self.a_re, &mut self.a_im, &self.win, n, x, dir, src);
        Self::fill(
            &mut self.b_re,
            &mut self.b_im,
            &self.win,
            n,
            x - dir * hop as f64,
            dir,
            src,
        );
        self.fft.run(&mut self.a_re, &mut self.a_im, n, false);
        self.fft.run(&mut self.b_re, &mut self.b_im, n, false);
        // Split the packed stereo spectra; the mid spectrum drives the phases.
        let (mut sum_a, mut flux) = (0.0_f64, 0.0_f64);
        let mut peak_max = 0.0_f32;
        for k in 0..=h {
            let nk = (n - k) & (n - 1);
            let (zr, zi, cr, ci) = (self.a_re[k], self.a_im[k], self.a_re[nk], -self.a_im[nk]);
            let (lr, li, rr, ri) = if stereo {
                (0.5 * (zr + cr), 0.5 * (zi + ci), 0.5 * (zi - ci), -0.5 * (zr - cr))
            } else {
                (zr, zi, zr, zi)
            };
            self.xl[0][k] = lr;
            self.xl[1][k] = li;
            self.xr[0][k] = rr;
            self.xr[1][k] = ri;
            let (mr, mi) = (lr + rr, li + ri);
            let m = (mr * mr + mi * mi).sqrt();
            self.mag[k] = m;
            self.ph_a[k] = mi.atan2(mr);
            peak_max = peak_max.max(m);
            let (zr, zi, cr, ci) = (self.b_re[k], self.b_im[k], self.b_re[nk], -self.b_im[nk]);
            let (br, bi) = if stereo {
                (0.5 * (zr + cr) + 0.5 * (zi - ci), 0.5 * (zi + ci) - 0.5 * (zr - cr))
            } else {
                (2.0 * zr, 2.0 * zi)
            };
            self.mag_b[k] = (br * br + bi * bi).sqrt();
            self.ph_b[k] = bi.atan2(br);
            sum_a += m as f64;
            flux += (m - self.mag_b[k]).max(0.0) as f64;
        }
        let spike = sum_a > 1e-6 && flux / sum_a > 0.45 && !self.was_reset;
        let reset = self.reset_next || entered || spike;
        self.was_reset = reset;
        self.reset_next = false;
        // Spectral envelope of the mid spectrum (cepstral smoothing) for formant correction.
        let fam = if cfg.mode == WarpMode::ComplexPro && (p - 1.0).abs() > 1e-3 {
            (cfg.formants.clamp(0.0, 100.0) * 0.01) as f64
        } else {
            0.0
        };
        if fam > 0.0 {
            for k in 0..=h {
                let lv = (self.mag[k].max(1e-9)).ln();
                self.b_re[k] = lv;
                self.b_im[k] = 0.0;
                if k > 0 && k < h {
                    self.b_re[n - k] = lv;
                    self.b_im[n - k] = 0.0;
                }
            }
            self.fft.run(&mut self.b_re, &mut self.b_im, n, true);
            let q = ((cfg.env_res.clamp(8.0, 256.0) * self.sr / 48_000.0) as usize).clamp(2, h - 1);
            for k in 0..n {
                let keep = k < q || k > n - q;
                self.b_re[k] = if keep { self.b_re[k] / n as f32 } else { 0.0 };
                self.b_im[k] = 0.0;
            }
            self.fft.run(&mut self.b_re, &mut self.b_im, n, false);
            for k in 0..=h {
                self.env[k] = self.b_re[k];
            }
        }
        // Peaks of the mid magnitude.
        let floor = peak_max * 1e-5;
        let mut np = 0;
        for k in 0..=h {
            let m = self.mag[k];
            if m <= floor {
                continue;
            }
            let l1 = if k >= 1 { self.mag[k - 1] } else { 0.0 };
            let l2 = if k >= 2 { self.mag[k - 2] } else { 0.0 };
            let r1 = if k + 1 <= h { self.mag[k + 1] } else { 0.0 };
            let r2 = if k + 2 <= h { self.mag[k + 2] } else { 0.0 };
            if m > l1 && m > l2 && m >= r1 && m >= r2 {
                self.peaks[np] = k as u32;
                np += 1;
            }
        }
        for c in 0..2 {
            self.yl[c][..=h].iter_mut().for_each(|v| *v = 0.0);
            self.yr[c][..=h].iter_mut().for_each(|v| *v = 0.0);
        }
        // Output phases are first collected into `b_im` (free now), then copied to `out_ph`.
        for k in 0..=h {
            self.b_im[k] = self.out_ph[k];
        }
        let w_hop = hop as f64;
        for pi in 0..np {
            let kp = self.peaks[pi] as usize;
            let lo = if pi == 0 {
                0
            } else {
                (self.peaks[pi - 1] as usize + kp) / 2 + 1
            };
            let hi = if pi + 1 == np {
                h
            } else {
                (kp + self.peaks[pi + 1] as usize) / 2
            };
            let jp = ((kp as f64 * p).round() as isize).clamp(0, h as isize) as usize;
            let shift = jp as isize - kp as isize;
            let theta = if reset {
                0.0
            } else {
                let omega_k = TAU64 * kp as f64 / n as f64;
                let dphi = self.ph_a[kp] as f64 - self.ph_b[kp] as f64 - omega_k * w_hop;
                let omega = omega_k + princarg(dphi) / w_hop;
                let target = self.out_ph[jp] as f64 + p * omega * w_hop;
                princarg(target - self.ph_a[kp] as f64)
            };
            let (cs, sn) = (theta.cos() as f32, theta.sin() as f32);
            for k in lo..=hi {
                let j = k as isize + shift;
                if j < 0 || j > h as isize {
                    continue;
                }
                let j = j as usize;
                let g = if fam > 0.0 {
                    let e = (self.env[j] - self.env[k]) as f64 * fam;
                    (e.clamp(-4.0, 3.0)).exp() as f32
                } else {
                    1.0
                };
                let (a, b) = (self.xl[0][k], self.xl[1][k]);
                self.yl[0][j] += (a * cs - b * sn) * g;
                self.yl[1][j] += (a * sn + b * cs) * g;
                let (a, b) = (self.xr[0][k], self.xr[1][k]);
                self.yr[0][j] += (a * cs - b * sn) * g;
                self.yr[1][j] += (a * sn + b * cs) * g;
                self.b_im[j] = princarg(self.ph_a[k] as f64 + theta) as f32;
            }
        }
        for k in 0..=h {
            self.out_ph[k] = self.b_im[k];
        }
        // Pack both channels into one inverse transform.
        for j in 0..=h {
            let (a, b, c, d) = (self.yl[0][j], self.yl[1][j], self.yr[0][j], self.yr[1][j]);
            self.a_re[j] = a - d;
            self.a_im[j] = b + c;
            if j > 0 && j < h {
                self.a_re[n - j] = a + d;
                self.a_im[n - j] = c - b;
            }
        }
        self.fft.run(&mut self.a_re, &mut self.a_im, n, true);
        let scale = 1.0 / n as f32;
        let start = if so < 0 { (-so) as usize } else { 0 };
        for i in start..n {
            let w = self.win[i] * scale;
            let l = self.a_re[i] * w;
            let r = if stereo { self.a_im[i] * w } else { l };
            self.add(so, i, l, r);
        }
    }
}

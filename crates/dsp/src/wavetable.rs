//! band-limited mipmapped wavetable banks for bass synthesis.
//! Each bank holds 16 morphing frames × 2048 samples with 8 octave mipmaps so
//! aliasing stays controlled across the entire MIDI range.

use std::f32::consts::{FRAC_PI_2, TAU};

pub const WT_SIZE: usize = 1024;
pub const WT_MASK: usize = WT_SIZE - 1;
pub const WT_FRAMES: usize = 16;
pub const WT_MIPS: usize = 6;
pub const NUM_WT_BANKS: usize = 8;
pub const NUM_WT_USER_SLOTS: usize = 4;
const USER_BANK_NAMES: [&str; NUM_WT_USER_SLOTS] = ["User", "Pack A", "Pack B", "Pack C"];

/// Maximum harmonic allowed in each mipmap level (0 = full bandwidth up to 256 harmonics).
const MIP_MAX_HARMONICS: [usize; WT_MIPS] = [256, 128, 64, 32, 16, 8];

struct WtFftPlan {
    sin_tbl: Vec<f32>,
    cos_tbl: Vec<f32>,
    bit_rev: Vec<usize>,
}

impl WtFftPlan {
    fn new() -> Self {
        let mut sin_tbl = Vec::with_capacity(WT_SIZE);
        let mut cos_tbl = Vec::with_capacity(WT_SIZE);
        for i in 0..WT_SIZE {
            let ang = TAU * (i as f32) / (WT_SIZE as f32);
            let (s, c) = ang.sin_cos();
            sin_tbl.push(s);
            cos_tbl.push(c);
        }
        let mut bit_rev = vec![0usize; WT_SIZE];
        let mut j = 0usize;
        for (i, slot) in bit_rev.iter_mut().enumerate().skip(1) {
            let mut bit = WT_SIZE >> 1;
            while j & bit != 0 {
                j ^= bit;
                bit >>= 1;
            }
            j ^= bit;
            *slot = j;
            let _ = i;
        }
        Self {
            sin_tbl,
            cos_tbl,
            bit_rev,
        }
    }

    #[inline(always)]
    fn sin_phase(&self, phase_turns: f32) -> f32 {
        let p = phase_turns.rem_euclid(1.0) * (WT_SIZE as f32);
        let i0 = (p as usize) & WT_MASK;
        let i1 = (i0 + 1) & WT_MASK;
        let frac = p - p.floor();
        self.sin_tbl[i0] + (self.sin_tbl[i1] - self.sin_tbl[i0]) * frac
    }

    fn fft(&self, re: &mut [f32], im: &mut [f32], inverse: bool) {
        for (i, &j) in self.bit_rev.iter().enumerate() {
            if i < j {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let sign = if inverse { 1.0_f32 } else { -1.0_f32 };
        let mut len = 2usize;
        while len <= WT_SIZE {
            let half = len >> 1;
            let stride = WT_SIZE / len;
            let mut i = 0usize;
            while i < WT_SIZE {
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
        if inverse {
            let inv_n = 1.0_f32 / (WT_SIZE as f32);
            for k in 0..WT_SIZE {
                re[k] *= inv_n;
                im[k] *= inv_n;
            }
        }
    }
}

pub struct WavetableBank {
    pub name: &'static str,
    /// `[mip][frame][sample]`
    mips: Vec<Vec<Vec<f32>>>,
}

impl WavetableBank {
    fn from_base_frames(name: &'static str, base_frames: &[Vec<f32>], plan: &WtFftPlan) -> Self {
        let max_keep = MIP_MAX_HARMONICS[0] + 1;
        let mut specs_re = vec![vec![0.0_f32; max_keep]; WT_FRAMES];
        let mut specs_im = vec![vec![0.0_f32; max_keep]; WT_FRAMES];

        // Pack 2 real frames per complex forward FFT
        let mut buf_re = vec![0.0_f32; WT_SIZE];
        let mut buf_im = vec![0.0_f32; WT_SIZE];
        for pair in 0..(WT_FRAMES / 2) {
            let f_a = pair * 2;
            let f_b = f_a + 1;
            buf_re.copy_from_slice(&base_frames[f_a]);
            buf_im.copy_from_slice(&base_frames[f_b]);
            plan.fft(&mut buf_re, &mut buf_im, false);

            for k in 1..max_keep {
                let m = WT_SIZE - k;
                specs_re[f_a][k] = 0.5 * (buf_re[k] + buf_re[m]);
                specs_im[f_a][k] = 0.5 * (buf_im[k] - buf_im[m]);
                specs_re[f_b][k] = 0.5 * (buf_im[k] + buf_im[m]);
                specs_im[f_b][k] = 0.5 * (buf_re[m] - buf_re[k]);
            }
        }

        let mut mips = Vec::with_capacity(WT_MIPS);
        for &max_h in &MIP_MAX_HARMONICS {
            let mut mip_frames = vec![Vec::new(); WT_FRAMES];
            for pair in 0..(WT_FRAMES / 2) {
                let f_a = pair * 2;
                let f_b = f_a + 1;
                buf_re.fill(0.0);
                buf_im.fill(0.0);
                for k in 1..=max_h {
                    let ar = specs_re[f_a][k];
                    let ai = specs_im[f_a][k];
                    let br = specs_re[f_b][k];
                    let bi = specs_im[f_b][k];
                    let m = WT_SIZE - k;
                    buf_re[k] = ar - bi;
                    buf_im[k] = ai + br;
                    buf_re[m] = ar + bi;
                    buf_im[m] = br - ai;
                }
                plan.fft(&mut buf_re, &mut buf_im, true);

                let mut out_a = buf_re.clone();
                let mut out_b = buf_im.clone();
                normalize_peak(&mut out_a);
                normalize_peak(&mut out_b);
                mip_frames[f_a] = out_a;
                mip_frames[f_b] = out_b;
            }
            mips.push(mip_frames);
        }

        Self { name, mips }
    }

    /// Sample wavetable at phase `p` in [0, 1), wavetable frame position `wt_pos` in [0, 1],
    /// and playback frequency `freq_hz` for automatic band-limited mip selection.
    #[inline(always)]
    pub fn sample(&self, phase: f32, wt_pos: f32, freq_hz: f32, sample_rate: f32) -> f32 {
        let nyquist = 0.45 * sample_rate;
        let max_harm = (nyquist / freq_hz.max(20.0)).max(2.0);
        // Pick lowest mip whose harmonic limit <= max_harm
        let mut mip = WT_MIPS - 1;
        for (i, &h) in MIP_MAX_HARMONICS.iter().enumerate() {
            if (h as f32) <= max_harm {
                mip = i;
                break;
            }
        }
        let frames = &self.mips[mip];
        let f_pos = wt_pos.clamp(0.0, 1.0) * ((WT_FRAMES - 1) as f32);
        let f0 = (f_pos as usize).min(WT_FRAMES - 1);
        let f1 = (f0 + 1).min(WT_FRAMES - 1);
        let f_frac = f_pos - (f0 as f32);

        let p = phase.rem_euclid(1.0) * (WT_SIZE as f32);
        let i0 = (p as usize) & WT_MASK;
        let i1 = (i0 + 1) & WT_MASK;
        let p_frac = p - p.floor();

        let a0 = frames[f0][i0] + (frames[f0][i1] - frames[f0][i0]) * p_frac;
        if f0 == f1 {
            a0
        } else {
            let a1 = frames[f1][i0] + (frames[f1][i1] - frames[f1][i0]) * p_frac;
            a0 + (a1 - a0) * f_frac
        }
    }

    /// Bank from `WT_FRAMES * WT_SIZE` raw samples (each frame's DC removed).
    pub fn from_table(name: &'static str, data: &[f32]) -> Self {
        let plan = WtFftPlan::new();
        let frames: Vec<Vec<f32>> = (0..WT_FRAMES)
            .map(|f| {
                let mut fr: Vec<f32> = (0..WT_SIZE)
                    .map(|i| data.get(f * WT_SIZE + i).copied().unwrap_or(0.0))
                    .collect();
                let mean = fr.iter().filter(|v| v.is_finite()).sum::<f32>() / WT_SIZE as f32;
                for v in fr.iter_mut() {
                    *v = if v.is_finite() { *v - mean } else { 0.0 };
                }
                fr
            })
            .collect();
        Self::from_base_frames(name, &frames, &plan)
    }

    /// Read raw full-bandwidth frame for UI waveform / 3D wavetable visualization.
    pub fn preview_frame(&self, frame_idx: usize, out: &mut [f32]) {
        let f = frame_idx.min(WT_FRAMES - 1);
        let src = &self.mips[0][f];
        let step = WT_SIZE / out.len().max(1);
        for (i, slot) in out.iter_mut().enumerate() {
            *slot = src[(i * step) & WT_MASK];
        }
    }
}

#[inline]
fn normalize_peak(buf: &mut [f32]) {
    let peak = buf.iter().fold(0.0_f32, |m, &v| m.max(v.abs()));
    if peak > 1e-4 {
        let scale = 0.95 / peak;
        for v in buf {
            *v *= scale;
        }
    }
}

pub struct WavetableLibrary {
    pub banks: Vec<WavetableBank>,
}

impl WavetableLibrary {
    pub fn new() -> Self {
        let plan = WtFftPlan::new();
        let banks = vec![
            build_basic_shapes(&plan),
            build_analog_bass(&plan),
            build_monster_growl(&plan),
            build_reese_detune(&plan),
            build_fm_metallic(&plan),
            build_acid_303(&plan),
            build_sub_harmonic(&plan),
            build_digital_brutal(&plan),
        ];
        let mut banks = banks;
        for name in USER_BANK_NAMES {
            let mut bank = build_basic_shapes(&plan);
            bank.name = name;
            banks.push(bank);
        }
        Self { banks }
    }

    /// Replace the user bank from `WT_FRAMES * WT_SIZE` raw samples.
    pub fn set_user(&mut self, data: &[f32]) {
        self.set_user_slot(0, data);
    }

    /// Slot 0 is the shared user bank; slots 1.. hold the content-pack table of OSC A/B/C.
    pub fn set_user_slot(&mut self, slot: usize, data: &[f32]) {
        if data.len() < WT_FRAMES * WT_SIZE {
            return;
        }
        let slot = slot.min(NUM_WT_USER_SLOTS - 1);
        self.banks[NUM_WT_BANKS + slot] = WavetableBank::from_table(USER_BANK_NAMES[slot], data);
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
    let fc = crate::session::resample::cutoff_for(WT_SIZE as f64 / frame_src as f64);
    for f in 0..WT_FRAMES {
        let start = ((f as f64 / WT_FRAMES as f64) * len.saturating_sub(frame_src) as f64).floor();
        for i in 0..WT_SIZE {
            let p = start + (i as f64 / WT_SIZE as f64) * frame_src as f64;
            let v = if frame_src <= WT_SIZE {
                let i0 = (p.floor() as usize).min(len - 1);
                let i1 = (i0 + 1).min(len - 1);
                mono[i0] as f64 + (mono[i1] as f64 - mono[i0] as f64) * (p - i0 as f64)
            } else {
                crate::session::resample::read(mono, p, fc) as f64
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

fn gen_frames<F: Fn(usize, f32, f32) -> f32>(f: F) -> Vec<Vec<f32>> {
    (0..WT_FRAMES)
        .map(|frame| {
            let morph = (frame as f32) / ((WT_FRAMES - 1) as f32);
            (0..WT_SIZE)
                .map(|i| {
                    let phase = (i as f32) / (WT_SIZE as f32);
                    f(i, phase, morph)
                })
                .collect()
        })
        .collect()
}

/// Synthesize additive harmonic frames via paired inverse FFTs, then apply `post(sample, morph)`.
fn gen_harmonic_frames<F, P>(plan: &WtFftPlan, fill_spec: F, post: P) -> Vec<Vec<f32>>
where
    F: Fn(f32, &mut Vec<(usize, f32, f32)>),
    P: Fn(f32, f32) -> f32,
{
    let mut frames = vec![Vec::new(); WT_FRAMES];
    let mut re = vec![0.0_f32; WT_SIZE];
    let mut im = vec![0.0_f32; WT_SIZE];
    let mut harms_a: Vec<(usize, f32, f32)> = Vec::with_capacity(40);
    let mut harms_b: Vec<(usize, f32, f32)> = Vec::with_capacity(40);
    let half_n = (WT_SIZE / 2) as f32;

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
            let ar = half_n * amp * s;
            let ai = -half_n * amp * c;
            let m = WT_SIZE - h;
            re[h] += ar;
            im[h] += ai;
            re[m] += ar;
            im[m] -= ai;
        }
        for &(h, amp, phi) in &harms_b {
            let (s, c) = phi.sin_cos();
            let br = half_n * amp * s;
            let bi = -half_n * amp * c;
            let m = WT_SIZE - h;
            re[h] -= bi;
            im[h] += br;
            re[m] += bi;
            im[m] += br;
        }
        plan.fft(&mut re, &mut im, true);

        frames[f_a] = re.iter().map(|&v| post(v, m_a)).collect();
        frames[f_b] = im.iter().map(|&v| post(v, m_b)).collect();
    }
    frames
}

fn build_basic_shapes(plan: &WtFftPlan) -> WavetableBank {
    // Smooth the reference synth Basic Shapes: Sine -> Triangle -> Saw -> Square -> Narrow Pulse
    let frames = gen_frames(|i, p, m| {
        let sine = plan.sin_tbl[i];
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
    WavetableBank::from_base_frames("Basic Shapes", &frames, plan)
}

fn build_analog_bass(plan: &WtFftPlan) -> WavetableBank {
    // Moog-style warm rounded saw -> saturated Juno pulse -> thick sub-rich brass bass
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
    WavetableBank::from_base_frames("Analog Bass", &frames, plan)
}

fn build_monster_growl(plan: &WtFftPlan) -> WavetableBank {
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
    WavetableBank::from_base_frames("Monster Growl", &frames, plan)
}

fn build_reese_detune(plan: &WtFftPlan) -> WavetableBank {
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
    WavetableBank::from_base_frames("Reese Detune", &frames, plan)
}

fn build_fm_metallic(plan: &WtFftPlan) -> WavetableBank {
    // Classic 2-op and 3-op FM bass morphing from warm rubbery Donk to metallic neuro growl
    let inv_tau = 1.0 / TAU;
    let frames = gen_frames(|i, p, m| {
        let idx1 = 0.3 + m * 5.2;
        let idx2 = m * m * 3.0;
        let mod2 = plan.sin_tbl[(3 * i) & WT_MASK] * idx2;
        let mod1 = plan.sin_phase(2.0 * p + mod2 * inv_tau) * idx1;
        let carrier = plan.sin_phase(p + mod1 * inv_tau);
        0.4 * plan.sin_tbl[i] + 0.75 * carrier
    });
    WavetableBank::from_base_frames("FM Metallic", &frames, plan)
}

fn build_acid_303(plan: &WtFftPlan) -> WavetableBank {
    // TB-303 diode-shaped saw -> squelchy resonant square hybrid
    let frames = gen_frames(|_, p, m| {
        let saw = 2.0 * p - 1.0;
        let sq = if p < (0.5 - 0.28 * m) { 1.0 } else { -1.0 };
        let res_ring = plan.sin_phase((4.0 + m * 10.0) * p) * (-3.5 * p).exp() * (0.3 + 0.7 * m);
        let raw = saw * (1.0 - m * 0.7) + sq * (m * 0.7) + res_ring;
        (raw * 1.4).tanh()
    });
    WavetableBank::from_base_frames("Acid 303", &frames, plan)
}

fn build_sub_harmonic(plan: &WtFftPlan) -> WavetableBank {
    // Pure club sub -> warm 2nd/3rd harmonics -> crunchy distorted octave sub
    let frames = gen_frames(|i, _, m| {
        let h1 = plan.sin_tbl[i];
        let h2 = plan.sin_tbl[(2 * i) & WT_MASK] * (m * 0.55);
        let h3 = plan.sin_tbl[(3 * i) & WT_MASK] * (m * m * 0.45);
        let h5 = plan.sin_tbl[(5 * i) & WT_MASK] * (m.powi(3) * 0.3);
        let h7 = plan.sin_tbl[(7 * i) & WT_MASK] * (m.powi(4) * 0.22);
        ((h1 + h2 + h3 + h5 + h7) * (1.0 + m * 0.8)).tanh()
    });
    WavetableBank::from_base_frames("Sub Harmonic", &frames, plan)
}

fn build_digital_brutal(plan: &WtFftPlan) -> WavetableBank {
    // Wavefolded Chebyshev & sync-edge modern bass waves
    let frames = gen_frames(|i, p, m| {
        let base = plan.sin_tbl[i] * (1.0 + m * 5.5);
        let folded = (base * FRAC_PI_2).sin();
        let sync_mult = 1.0 + m * 5.0;
        let sync_p = (p * sync_mult).fract();
        let sync_wave = (2.0 * sync_p - 1.0) * (1.0 - p);
        (folded * 0.7 + sync_wave * 0.5).tanh()
    });
    WavetableBank::from_base_frames("Digital Brutal", &frames, plan)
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

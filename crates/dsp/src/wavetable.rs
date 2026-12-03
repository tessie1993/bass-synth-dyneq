//! Serum 2-inspired band-limited mipmapped wavetable banks for bass synthesis.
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
        let plan = WtFftPlan::new();
        let frames: Vec<Vec<f32>> = (0..WT_FRAMES)
            .map(|f| {
                let mut fr = data[f * WT_SIZE..(f + 1) * WT_SIZE].to_vec();
                let mean = fr.iter().sum::<f32>() / WT_SIZE as f32;
                for v in fr.iter_mut() {
                    *v = if v.is_finite() { *v - mean } else { 0.0 };
                }
                fr
            })
            .collect();
        self.banks[NUM_WT_BANKS + slot] = WavetableBank::from_base_frames(USER_BANK_NAMES[slot], &frames, &plan);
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
    // Smooth Serum Basic Shapes: Sine -> Triangle -> Saw -> Square -> Narrow Pulse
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
        [bank.sample(1.0 / 12.0, 0.5, 55.0, 48_000.0), bank.sample(0.25, 0.5, 55.0, 48_000.0)]
    }

    fn is_third_harmonic(p: [f32; 2]) -> bool {
        p[0] > 0.3 && (p[0] + p[1]).abs() < 0.05 * p[0]
    }

    #[test]
    fn each_oscillator_gets_its_own_content_slot() {
        let mut lib = WavetableLibrary::new();
        assert_eq!(lib.banks.len(), NUM_WT_BANKS + NUM_WT_USER_SLOTS);
        let before: Vec<[f32; 2]> = (0..NUM_WT_USER_SLOTS).map(|s| probe(lib.bank(NUM_WT_BANKS + s))).collect();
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

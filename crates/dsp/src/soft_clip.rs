//! Master output ADAA (Antiderivative Anti-Aliasing) soft clipper with transfer-curve view
//! projection and driven in/out + clip telemetry.
//!
//! Real-time contract: zero heap allocations, no panics, denormals flushed, outputs sanitized.

use crate::math::{db_to_lin, flush_denormal, lin_to_db, ms_to_coeff, sanitize, OnePole};

pub const DRIVE_MIN_DB: f32 = 0.0;
pub const DRIVE_MAX_DB: f32 = 24.0;
pub const THRESH_MIN_DB: f32 = -24.0;
pub const THRESH_MAX_DB: f32 = 0.0;
pub const POST_MIN_DB: f32 = -24.0;
pub const POST_MAX_DB: f32 = 12.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SoftClipParams {
    /// Pre-clip drive in dB (`0..24`).
    pub drive_db: f32,
    /// Clipping ceiling/threshold in dB (`-24..0`).
    pub thresh_db: f32,
    /// Post-clip makeup gain in dB (`-24..12`).
    pub post_db: f32,
    /// Dry/wet blend (`0..1`). `0` is transparent bypass.
    pub mix: f32,
}

impl Default for SoftClipParams {
    fn default() -> Self {
        Self {
            drive_db: 0.0,
            thresh_db: 0.0,
            post_db: 0.0,
            mix: 0.0,
        }
    }
}

impl SoftClipParams {
    pub fn clamped(self) -> Self {
        Self {
            drive_db: if self.drive_db.is_finite() {
                self.drive_db.clamp(DRIVE_MIN_DB, DRIVE_MAX_DB)
            } else {
                0.0
            },
            thresh_db: if self.thresh_db.is_finite() {
                self.thresh_db.clamp(THRESH_MIN_DB, THRESH_MAX_DB)
            } else {
                0.0
            },
            post_db: if self.post_db.is_finite() {
                self.post_db.clamp(POST_MIN_DB, POST_MAX_DB)
            } else {
                0.0
            },
            mix: if self.mix.is_finite() {
                self.mix.clamp(0.0, 1.0)
            } else {
                0.0
            },
        }
    }
}

/// First antiderivative of `tanh(x)`: `F1(x) = ln(cosh(x))`, computed stably for all finite `x`.
#[inline(always)]
fn f1_tanh(x: f32) -> f32 {
    let a = x.abs();
    // ln(cosh(a)) = a + ln(1 + exp(-2a)) - ln(2)
    a + (-2.0 * a).exp().ln_1p() - core::f32::consts::LN_2
}

/// 1st-order ADAA `tanh` channel state.
#[derive(Clone, Copy, Debug, Default)]
struct AdaaTanh {
    x1: f32,
    f1_x1: f32,
}

impl AdaaTanh {
    #[inline(always)]
    fn reset(&mut self) {
        self.x1 = 0.0;
        self.f1_x1 = 0.0;
    }

    #[inline(always)]
    fn process(&mut self, x: f32) -> f32 {
        let f1_x = f1_tanh(x);
        let dx = x - self.x1;
        let y = if dx.abs() < 1e-4 {
            (0.5 * (x + self.x1)).tanh()
        } else {
            (f1_x - self.f1_x1) / dx
        };
        self.x1 = flush_denormal(x);
        self.f1_x1 = flush_denormal(f1_x);
        flush_denormal(y)
    }
}

/// Stereo master ADAA soft clipper with smoothed parameters and live metering.
#[derive(Clone, Debug)]
pub struct MasterSoftClip {
    pub params: SoftClipParams,
    ch_l: AdaaTanh,
    ch_r: AdaaTanh,
    drive_sm: OnePole,
    thresh_sm: OnePole,
    post_sm: OnePole,
    mix_sm: OnePole,
    meter_release: f32,
    /// Peak driven input level in dBFS.
    pub driven_in_db: f32,
    /// Peak clipped output level in dBFS.
    pub driven_out_db: f32,
    /// Peak gain reduction / clipping amount in dB (`>= 0`).
    pub clip_db: f32,
}

impl MasterSoftClip {
    pub fn new(sample_rate: f32) -> Self {
        let p = SoftClipParams::default();
        let sr = sample_rate.max(1.0);
        Self {
            params: p,
            ch_l: AdaaTanh::default(),
            ch_r: AdaaTanh::default(),
            drive_sm: OnePole::new(db_to_lin(p.drive_db), 8.0, sr),
            thresh_sm: OnePole::new(db_to_lin(p.thresh_db), 8.0, sr),
            post_sm: OnePole::new(db_to_lin(p.post_db), 8.0, sr),
            mix_sm: OnePole::new(p.mix, 8.0, sr),
            meter_release: ms_to_coeff(120.0, sr),
            driven_in_db: -120.0,
            driven_out_db: -120.0,
            clip_db: 0.0,
        }
    }

    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        let sr = sample_rate.max(1.0);
        self.drive_sm.set_time(8.0, sr);
        self.thresh_sm.set_time(8.0, sr);
        self.post_sm.set_time(8.0, sr);
        self.mix_sm.set_time(8.0, sr);
        self.meter_release = ms_to_coeff(120.0, sr);
    }

    pub fn reset(&mut self) {
        let p = self.params.clamped();
        self.ch_l.reset();
        self.ch_r.reset();
        self.drive_sm.value = db_to_lin(p.drive_db);
        self.thresh_sm.value = db_to_lin(p.thresh_db).max(1e-4);
        self.post_sm.value = db_to_lin(p.post_db);
        self.mix_sm.value = p.mix;
        self.driven_in_db = -120.0;
        self.driven_out_db = -120.0;
        self.clip_db = 0.0;
    }

    /// Process a stereo block in-place. Sleeps with zero distortion when `mix == 0` and settled.
    pub fn process_block(&mut self, out_l: &mut [f32], out_r: &mut [f32]) {
        let n = out_l.len().min(out_r.len());
        let p = self.params.clamped();
        let t_drive = db_to_lin(p.drive_db);
        let t_thresh = db_to_lin(p.thresh_db).max(1e-4);
        let t_post = db_to_lin(p.post_db);
        let t_mix = p.mix;

        // Fast bypass when mix is zero and already settled.
        if t_mix <= 1e-6 && self.mix_sm.value <= 1e-6 {
            self.mix_sm.value = 0.0;
            self.drive_sm.value = t_drive;
            self.thresh_sm.value = t_thresh;
            self.post_sm.value = t_post;
            self.ch_l.reset();
            self.ch_r.reset();
            self.driven_in_db = -120.0;
            self.driven_out_db = -120.0;
            self.clip_db = 0.0;
            return;
        }

        let mut peak_in = 0.0_f32;
        let mut peak_out = 0.0_f32;
        let mut peak_clip_ratio = 1.0_f32;

        for i in 0..n {
            let drive = self.drive_sm.process(t_drive);
            let thresh = self.thresh_sm.process(t_thresh).max(1e-4);
            let post = self.post_sm.process(t_post);
            let mix = self.mix_sm.process(t_mix);
            let inv_thresh = 1.0 / thresh;

            let dry_l = out_l[i];
            let dry_r = out_r[i];

            let drv_l = dry_l * drive;
            let drv_r = dry_r * drive;

            let wet_l = self.ch_l.process(drv_l * inv_thresh) * thresh * post;
            let wet_r = self.ch_r.process(drv_r * inv_thresh) * thresh * post;

            let d_in = drv_l.abs().max(drv_r.abs());
            let d_clip = (wet_l / post.max(1e-4)).abs().max((wet_r / post.max(1e-4)).abs());
            peak_in = peak_in.max(d_in);
            peak_out = peak_out.max(wet_l.abs().max(wet_r.abs()));
            if d_in > 1e-5 {
                peak_clip_ratio = peak_clip_ratio.min((d_clip / d_in).min(1.0));
            }

            out_l[i] = sanitize(dry_l + mix * (wet_l - dry_l));
            out_r[i] = sanitize(dry_r + mix * (wet_r - dry_r));
        }

        let block_decay = self.meter_release.powi(n as i32);
        let in_db = lin_to_db(peak_in);
        let out_db = lin_to_db(peak_out);
        let clip_now = (-lin_to_db(peak_clip_ratio)).max(0.0);

        self.driven_in_db = if in_db > self.driven_in_db {
            in_db
        } else {
            self.driven_in_db * block_decay + in_db * (1.0 - block_decay)
        };
        self.driven_out_db = if out_db > self.driven_out_db {
            out_db
        } else {
            self.driven_out_db * block_decay + out_db * (1.0 - block_decay)
        };
        self.clip_db = if clip_now > self.clip_db {
            clip_now
        } else {
            flush_denormal(self.clip_db * block_decay)
        };
    }

    /// Evaluate the static transfer curve `y = transfer(x)` for normalized input `x in -1..=1`.
    /// Used by Rust view projection so JS never computes saturation math.
    pub fn transfer_curve(params: SoftClipParams, out_y: &mut [f32]) {
        let n = out_y.len();
        if n == 0 {
            return;
        }
        let p = params.clamped();
        let drive = db_to_lin(p.drive_db);
        let thresh = db_to_lin(p.thresh_db).max(1e-4);
        let post = db_to_lin(p.post_db);
        let mix = p.mix;
        let denom = (n - 1).max(1) as f32;
        for (i, dst) in out_y.iter_mut().enumerate() {
            let x = -1.0 + 2.0 * (i as f32 / denom);
            let wet = (x * drive / thresh).tanh() * thresh * post;
            *dst = (x + mix * (wet - x)).clamp(-1.0, 1.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bypass_is_bit_transparent() {
        let mut sc = MasterSoftClip::new(48_000.0);
        sc.params.mix = 0.0;
        let mut l = [0.25, -0.5, 0.75, -0.1];
        let mut r = [-0.25, 0.5, -0.75, 0.1];
        let orig_l = l;
        let orig_r = r;
        sc.process_block(&mut l, &mut r);
        assert_eq!(l, orig_l);
        assert_eq!(r, orig_r);
        assert_eq!(sc.clip_db, 0.0);
    }

    #[test]
    fn clipper_limits_peaks_near_threshold() {
        let mut sc = MasterSoftClip::new(48_000.0);
        sc.params = SoftClipParams {
            drive_db: 18.0,
            thresh_db: -6.0,
            post_db: 0.0,
            mix: 1.0,
        };
        // Settle smoothers with a short warm-up
        let mut l = vec![0.0_f32; 2048];
        let mut r = vec![0.0_f32; 2048];
        for i in 0..l.len() {
            let phase = (i as f32) * 2.0 * core::f32::consts::PI * 220.0 / 48_000.0;
            l[i] = phase.sin();
            r[i] = phase.sin();
        }
        sc.process_block(&mut l, &mut r);
        let ceiling = db_to_lin(-6.0);
        let tail_peak = l[1024..].iter().map(|v| v.abs()).fold(0.0_f32, f32::max);
        assert!(
            tail_peak <= ceiling + 1e-3,
            "peak {tail_peak} exceeded ceiling {ceiling}"
        );
        assert!(
            sc.clip_db > 6.0,
            "expected audible clip meter > 6 dB, got {}",
            sc.clip_db
        );
    }

    #[test]
    fn block_size_independent() {
        let make = || {
            let mut sc = MasterSoftClip::new(44_100.0);
            sc.params = SoftClipParams {
                drive_db: 12.0,
                thresh_db: -3.0,
                post_db: 1.5,
                mix: 0.8,
            };
            sc
        };
        let input: Vec<f32> = (0..512).map(|i| ((i as f32) * 0.07).sin() * 0.9).collect();
        let (mut l1, mut r1) = (input.clone(), input.clone());
        make().process_block(&mut l1, &mut r1);

        let (mut l2, mut r2) = (input.clone(), input.clone());
        let mut sc2 = make();
        for c in (0..512).step_by(32) {
            sc2.process_block(&mut l2[c..c + 32], &mut r2[c..c + 32]);
        }
        let max_err = l1
            .iter()
            .zip(l2.iter())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0_f32, f32::max);
        assert!(max_err < 1e-6, "block-size mismatch: {max_err}");
    }

    #[test]
    fn transfer_curve_is_odd_symmetric_and_monotonic() {
        let p = SoftClipParams {
            drive_db: 12.0,
            thresh_db: -6.0,
            post_db: 0.0,
            mix: 1.0,
        };
        let mut curve = [0.0_f32; 65];
        MasterSoftClip::transfer_curve(p, &mut curve);
        assert!(curve[32].abs() < 1e-6);
        for i in 0..32 {
            assert!((curve[i] + curve[64 - i]).abs() < 1e-5);
        }
        for i in 1..65 {
            assert!(curve[i] >= curve[i - 1] - 1e-6);
        }
    }
}

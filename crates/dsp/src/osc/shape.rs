//! First-order antiderivative anti-aliasing of the shaper warps: each output is the mean of the
//! shaper over the straight line between consecutive inputs, `(F(x) - F(x1)) / (x - x1)`.

use super::{apply_amp_warp, WarpMode};
use std::f64::consts::{FRAC_PI_2, LN_2};
use std::sync::OnceLock;

/// Input steps shorter than this read the shaper at their midpoint.
const TOL: f64 = 1e-6;
const SINE_TOP: f64 = 8.0;
const SINE_STEPS: usize = 1024;

fn ln_cosh(z: f64) -> f64 {
    let a = z.abs();
    a + (-2.0 * a).exp().ln_1p() - LN_2
}

fn clip_int(z: f64) -> f64 {
    if z.abs() <= 1.0 {
        0.5 * z * z
    } else {
        z.abs() - 0.5
    }
}

fn sine_shaper(z: f64) -> f64 {
    (FRAC_PI_2 * z.tanh()).sin()
}

/// `G(z)` (the integral of `sin(pi/2 tanh t)` from 0) at `SINE_STEPS + 1` points over `[0, SINE_TOP]`.
fn sine_table() -> &'static [f64] {
    static T: OnceLock<Vec<f64>> = OnceLock::new();
    T.get_or_init(|| {
        let h = SINE_TOP / SINE_STEPS as f64;
        let mut g = vec![0.0; SINE_STEPS + 1];
        for i in 0..SINE_STEPS {
            let a = i as f64 * h;
            let sub = 16;
            let k = h / sub as f64;
            let mut acc = 0.0;
            for j in 0..sub {
                let x = a + j as f64 * k;
                acc += k / 6.0 * (sine_shaper(x) + 4.0 * sine_shaper(x + 0.5 * k) + sine_shaper(x + k));
            }
            g[i + 1] = g[i] + acc;
        }
        g
    })
}

fn sine_shaper_int(z: f64) -> f64 {
    let a = z.abs();
    let g = sine_table();
    if a >= SINE_TOP {
        return g[SINE_STEPS] + (a - SINE_TOP);
    }
    let h = SINE_TOP / SINE_STEPS as f64;
    let x = a / h;
    let i = (x as usize).min(SINE_STEPS - 1);
    let t = x - i as f64;
    let (x0, x1) = (i as f64 * h, (i + 1) as f64 * h);
    let (d0, d1) = (sine_shaper(x0) * h, sine_shaper(x1) * h);
    let (t2, t3) = (t * t, t * t * t);
    (2.0 * t3 - 3.0 * t2 + 1.0) * g[i] + (t3 - 2.0 * t2 + t) * d0 + (-2.0 * t3 + 3.0 * t2) * g[i + 1] + (t3 - t2) * d1
}

/// An antiderivative over the input of the shaper `apply_amp_warp` runs for `mode` at `amt`;
/// `None` for the modes that are not memoryless shapers, and at an amount that leaves them dry.
pub(super) fn antiderivative(mode: WarpMode, amt: f32, s: f64) -> Option<f64> {
    if amt <= 1e-5 {
        return None;
    }
    let a = amt as f64;
    let d = (1.0 + amt * 15.0) as f64;
    Some(match mode {
        WarpMode::Wavefold => {
            let g = (1.0 + amt * 5.0) as f64 * FRAC_PI_2;
            -(g * s).cos() / g
        }
        WarpMode::Tube => {
            let c = 0.3 * a;
            ln_cosh(d * s + c) / d - c.tanh() * s
        }
        WarpMode::SoftClip => ln_cosh(d * s) / d,
        WarpMode::HardClip => clip_int(d * s) / d,
        WarpMode::Diode1 => {
            let z = d * s;
            if z >= 0.0 {
                (z + (-z).exp() - 1.0) / d
            } else {
                -0.8 * (z - 2.0 * (0.5 * z).exp() + 2.0) / d
            }
        }
        WarpMode::Diode2 => {
            let z = d * s;
            (if z.abs() <= FRAC_PI_2 {
                1.0 - z.cos()
            } else {
                1.0 + z.abs() - FRAC_PI_2
            }) / d
        }
        WarpMode::LinearFold => {
            let g = (1.0 + amt * 5.0) as f64;
            let u = (g * s + 1.0) * 0.25;
            let r = u - u.floor();
            (if r < 0.5 {
                8.0 * r * r - 4.0 * r
            } else {
                -8.0 * r * r + 12.0 * r - 4.0
            }) / g
        }
        WarpMode::ZeroSquare => {
            let t = (amt * 0.8) as f64;
            let m = s.abs() - t;
            if m <= 0.0 {
                0.0
            } else {
                let p = (1.0 + amt) as f64 + 1.0;
                (1.0 - t) / p * (m / (1.0 - t)).powf(p)
            }
        }
        WarpMode::AsymDist => {
            if s >= 0.0 {
                ln_cosh(d * s) / d
            } else {
                0.5 * s * s * (1.0 - amt * 0.75) as f64
            }
        }
        WarpMode::Rectify => 0.5 * s * s * (1.0 - a) + a * (s * s.abs() - 1.273_24 * s),
        WarpMode::SineShaper => sine_shaper_int(d * s) / d,
        WarpMode::StompBox => {
            let k = 1.5 * d;
            let c = (0.2 * amt) as f64;
            let z = k * s + c;
            (0.5 * ln_cosh(z) + 0.5 * clip_int(z)) / k - c * s
        }
        WarpMode::TapeSat => {
            let k = 0.5 * d;
            let w = k * s;
            let g = |w: f64| 0.5 * w * w - w * w * w * w / 27.0;
            (if w.abs() <= 1.5 { g(w) } else { g(1.5) + w.abs() - 1.5 }) / k
        }
        WarpMode::SoftSat => {
            let k = (1.0 + amt * 4.0) as f64;
            let z = (k * s).abs();
            let u = a * z;
            (if u < 1e-4 {
                0.5 * z * z - a * z * z * z / 3.0 + a * a * z * z * z * z / 4.0
            } else {
                z / a - u.ln_1p() / (a * a)
            }) / k
        }
        _ => return None,
    })
}

/// One warp slot's shaper with its antiderivative state.
#[derive(Clone, Copy)]
pub(super) struct Adaa {
    x: f64,
    big: f64,
    amt: f32,
    live: bool,
}

impl Adaa {
    pub(super) const NEW: Self = Self {
        x: 0.0,
        big: 0.0,
        amt: 0.0,
        live: false,
    };

    /// `apply_amp_warp`, anti-aliased for the shapers.
    #[allow(clippy::too_many_arguments)]
    #[inline(always)]
    pub(super) fn shape(
        &mut self,
        s: f32,
        mode: WarpMode,
        amt: f32,
        mod_val: f32,
        filt: &mut [f32; 2],
        freq: f32,
        rate: f32,
    ) -> f32 {
        let x = s as f64;
        let Some(big) = antiderivative(mode, amt, x) else {
            self.live = false;
            return apply_amp_warp(s, mode, amt, mod_val, filt, freq, rate);
        };
        if !self.live {
            *self = Self {
                x,
                big,
                amt,
                live: true,
            };
            return apply_amp_warp(s, mode, amt, mod_val, filt, freq, rate);
        }
        if self.amt != amt {
            self.big = antiderivative(mode, amt, self.x).unwrap_or(big);
            self.amt = amt;
        }
        let dx = x - self.x;
        let y = if dx.abs() > TOL {
            ((big - self.big) / dx) as f32
        } else {
            apply_amp_warp((0.5 * (x + self.x)) as f32, mode, amt, mod_val, filt, freq, rate)
        };
        self.x = x;
        self.big = big;
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::osc::WARP_ALL;

    #[test]
    fn each_antiderivative_slopes_like_its_shaper() {
        let mut filt = [0.0_f32; 2];
        for mode in WARP_ALL.into_iter().filter(|m| m.shapes()) {
            for amt in [0.01, 0.3, 0.5, 0.77, 1.0] {
                for i in -130..=130 {
                    let s = i as f64 / 100.0 + 0.003;
                    let h = 1e-5;
                    let slope = (antiderivative(mode, amt, s + h).unwrap() - antiderivative(mode, amt, s - h).unwrap())
                        / (2.0 * h);
                    let f = apply_amp_warp(s as f32, mode, amt, 0.0, &mut filt, 100.0, 48_000.0) as f64;
                    assert!(
                        (slope - f).abs() < 2e-4,
                        "{mode:?} {amt} at {s}: slope {slope}, shaper {f}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_slow_input_reads_the_shaper_itself() {
        let mut filt = [0.0_f32; 2];
        for mode in WARP_ALL.into_iter().filter(|m| m.shapes()) {
            let mut a = Adaa::NEW;
            let mut err = 0.0_f32;
            for i in 0..2000 {
                let s = (i as f32 * 0.001).sin() * 0.9;
                let y = a.shape(s, mode, 0.6, 0.0, &mut filt, 100.0, 48_000.0);
                let mid = ((i as f32 - 0.5) * 0.001).sin() * 0.9;
                let want = apply_amp_warp(mid, mode, 0.6, 0.0, &mut filt, 100.0, 48_000.0);
                if i > 0 {
                    err = err.max((y - want).abs());
                }
            }
            assert!(err < 1e-3, "{mode:?}: {err}");
        }
    }
}

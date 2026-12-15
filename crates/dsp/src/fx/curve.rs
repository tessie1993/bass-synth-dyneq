//! Preview curves of the FX rack modules, computed from the same code the rack runs.

use super::*;
use crate::filter::{response_db, FilterExtra};

/// Which preview `fx_curve` draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FxCurve {
    /// Distortion transfer: output for inputs evenly spaced over -1..1.
    DistShape = 0,
    /// Distortion PRE/POST filter: dB at log-spaced frequencies 20 Hz..20 kHz.
    DistFilter = 1,
    /// Three-band EQ: dB at log-spaced frequencies.
    Eq = 2,
    /// Delay feedback band filter: dB at log-spaced frequencies.
    DelayFilter = 3,
    /// Filter module: dB at log-spaced frequencies.
    Filter = 4,
    /// Compressor static curve: output dB for inputs evenly spaced over -60..0 dB, makeup and mix included.
    Comp = 5,
}

impl FxCurve {
    pub fn from_u32(v: u32) -> Option<Self> {
        use FxCurve::*;
        [DistShape, DistFilter, Eq, DelayFilter, Filter, Comp]
            .get(v as usize)
            .copied()
    }
}

pub const COMP_CURVE_MIN_DB: f32 = -60.0;

/// Frequency of point `i` of `n` log-spaced points from 20 Hz to 20 kHz.
pub fn curve_hz(i: usize, n: usize) -> f32 {
    20.0 * 1000f32.powf(i as f32 / (n.max(2) - 1) as f32)
}

fn biquad_db(b: &Biquad, hz: f32, sr: f32) -> f32 {
    let w = TAU * hz / sr;
    let (s1, c1) = w.sin_cos();
    let (s2, c2) = (2.0 * w).sin_cos();
    let (nr, ni) = (b.b0 + b.b1 * c1 + b.b2 * c2, -(b.b1 * s1 + b.b2 * s2));
    let (dr, di) = (1.0 + b.a1 * c1 + b.a2 * c2, -(b.a1 * s1 + b.a2 * s2));
    10.0 * ((nr * nr + ni * ni) / (dr * dr + di * di)).max(1e-12).log10()
}

/// |H| of the one-pole low pass `y += c * (x - y)` at `hz`, as a complex number.
fn one_pole(c: f32, hz: f32, sr: f32) -> (f32, f32) {
    let (s, co) = (TAU * hz / sr).sin_cos();
    let (dr, di) = (1.0 - (1.0 - c) * co, (1.0 - c) * s);
    let d = dr * dr + di * di;
    (c * dr / d, -c * di / d)
}

fn mul(a: (f32, f32), b: (f32, f32)) -> (f32, f32) {
    (a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0)
}

fn mag_db(z: (f32, f32)) -> f32 {
    10.0 * (z.0 * z.0 + z.1 * z.1).max(1e-12).log10()
}

/// Analog magnitude of the rack's state-variable filter (lp, normalised bp, hp) at `hz`.
fn svf_db(p: &FxParams, hz: f32, sr: f32) -> f32 {
    let g = (PI * (p.x2[X2_DIST + 2] / sr).min(0.45)).tan();
    let k = 1.0 / p.x2[X2_DIST + 3].max(0.5);
    let (s, c) = (TAU * hz / sr).sin_cos();
    // Bilinear SVF transfer at z = e^jw: s = (1 - z^-1) / (1 + z^-1) / g
    let (zr, zi) = (c, -s);
    let (nr, ni) = (1.0 - zr, -zi);
    let (dr, di) = (1.0 + zr, zi);
    let dd = dr * dr + di * di;
    let sc = ((nr * dr + ni * di) / dd / g, (ni * dr - nr * di) / dd / g);
    let s2 = mul(sc, sc);
    let den = (s2.0 + k * sc.0 + 1.0, s2.1 + k * sc.1);
    let inv = {
        let d = den.0 * den.0 + den.1 * den.1;
        (den.0 / d, -den.1 / d)
    };
    let lp = inv;
    let bp = mul((k * sc.0, k * sc.1), inv);
    let hp = mul(s2, inv);
    let t = p.x2[X2_DIST + 1];
    let (a, b, f) = if t < 0.5 {
        (lp, bp, t * 2.0)
    } else {
        (bp, hp, t * 2.0 - 1.0)
    };
    mag_db((a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f))
}

fn eq_bands(p: &FxParams, sr: f32) -> [Biquad; 3] {
    let mut b = [Biquad::default(); 3];
    let e = &p.ext[X_EQ + 1..X_EQ + 8];
    let x = &p.x2[X2_EQ..X2_EQ + 4];
    b[0].design([0, 1, 3][(x[0] as usize).min(2)], e[1], x[1], e[0], sr);
    b[1].design(1, e[3], e[4], e[2], sr);
    b[2].design([2, 1, 4][(x[2] as usize).min(2)], e[6], x[3], e[5], sr);
    b
}

fn delay_db(p: &FxParams, hz: f32, sr: f32) -> f32 {
    let x = &p.x2[X2_DLY..X2_DLY + 10];
    let width = 0.25 + x[9] * 7.0;
    let c_hp = lp_coeff((x[8] * 2.0_f32.powf(-width)).max(10.0), sr);
    let c_lp = lp_coeff((x[8] * 2.0_f32.powf(width)).min(sr * 0.45), sr);
    let lp_of_hp = one_pole(c_hp, hz, sr);
    let hp = (1.0 - lp_of_hp.0, -lp_of_hp.1);
    mag_db(mul(hp, one_pole(c_lp, hz, sr)))
}

fn comp_db(p: &FxParams, in_db: f32) -> f32 {
    let (thr, ratio, makeup) = (p.ext[X_CMP + 1], p.ext[X_CMP + 2].max(1.0), comp_makeup_db(p));
    let mode = p.x2[X2_COMP_MODE];
    if mode >= 1.5 {
        let g = 10.0_f32.powf(((in_db + makeup).min(thr) - in_db) / 20.0);
        let mix = p.x2[X2_COMP_MIX];
        return in_db + 20.0 * (1.0 + (g - 1.0) * mix).abs().max(1e-6).log10();
    }
    let knee = if mode >= 0.5 { p.x2[X2_COMP_KNEE] } else { 0.0 };
    let gr = dynamics::knee_gr_db(in_db - thr, knee, 1.0 - 1.0 / ratio);
    let auto = if p.x2[X2_COMP_COMP] >= 0.5 {
        -thr * (1.0 - 1.0 / ratio) * 0.5
    } else {
        0.0
    };
    let g = 10.0_f32.powf((makeup + auto - gr) / 20.0);
    let mix = p.x2[X2_COMP_MIX];
    in_db + 20.0 * (1.0 + (g - 1.0) * mix).abs().max(1e-6).log10()
}

fn filter_params(p: &FxParams) -> SynthFilterParams {
    let x = &p.x2[X2_FLT..X2_FLT + 7];
    SynthFilterParams {
        enabled: true,
        kind: SynthFilterType::from_u8(x[0] as u8),
        cutoff_hz: x[1],
        resonance: x[2],
        drive: x[3],
        fat: x[4],
        mix: x[6],
        keytrack: 0.0,
    }
}

/// Fills `out` with the preview `kind` of rack params `p` at sample rate `sr`.
pub fn fx_curve(p: &FxParams, kind: FxCurve, sr: f32, out: &mut [f32]) {
    let n = out.len();
    match kind {
        FxCurve::DistShape => {
            let drive = p.dist_drive;
            for (i, o) in out.iter_mut().enumerate() {
                let x = 2.0 * i as f32 / (n.max(2) - 1) as f32 - 1.0;
                *o = apply_distortion(x, p.dist_type, drive);
            }
        }
        FxCurve::DistFilter => {
            for (i, o) in out.iter_mut().enumerate() {
                *o = svf_db(p, curve_hz(i, n), sr);
            }
        }
        FxCurve::Eq => {
            let b = eq_bands(p, sr);
            for (i, o) in out.iter_mut().enumerate() {
                let hz = curve_hz(i, n);
                *o = b.iter().map(|b| biquad_db(b, hz, sr)).sum();
            }
        }
        FxCurve::DelayFilter => {
            for (i, o) in out.iter_mut().enumerate() {
                *o = delay_db(p, curve_hz(i, n), sr);
            }
        }
        FxCurve::Filter => {
            let freqs: Vec<f32> = (0..n).map(|i| curve_hz(i, n)).collect();
            let mut r = vec![0.0; n];
            response_db(&filter_params(p), &FilterExtra::default(), sr, &freqs, out, &mut r);
        }
        FxCurve::Comp => {
            for (i, o) in out.iter_mut().enumerate() {
                *o = comp_db(p, COMP_CURVE_MIN_DB * (1.0 - i as f32 / (n.max(2) - 1) as f32));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn curve(p: &FxParams, kind: FxCurve, n: usize) -> Vec<f32> {
        let mut out = vec![0.0; n];
        fx_curve(p, kind, 48_000.0, &mut out);
        out
    }

    fn at(c: &[f32], hz: f32) -> f32 {
        let n = c.len();
        let i = ((hz / 20.0).log10() / 3.0 * (n - 1) as f32).round() as usize;
        c[i.min(n - 1)]
    }

    #[test]
    fn dist_shape_matches_the_rack_shaper_and_downsample_is_linear() {
        let mut p = FxParams::default();
        p.dist_type = DistType::Wavefold;
        p.dist_drive = 0.6;
        let c = curve(&p, FxCurve::DistShape, 65);
        assert!((c[48] - apply_distortion(0.5, DistType::Wavefold, 0.6)).abs() < 1e-6);
        p.dist_type = DistType::Downsample;
        let c = curve(&p, FxCurve::DistShape, 65);
        assert!(c
            .iter()
            .enumerate()
            .all(|(i, &y)| (y - (i as f32 / 32.0 - 1.0)).abs() < 1e-6));
    }

    #[test]
    fn dist_shape_covers_new_distortion_modes() {
        for kind in [
            DistType::Diode2,
            DistType::StompBox,
            DistType::TapeSat,
            DistType::SoftSat,
        ] {
            let mut p = FxParams::default();
            p.dist_type = kind;
            p.dist_drive = 0.7;
            let c = curve(&p, FxCurve::DistShape, 65);
            assert!(c.iter().all(|v| v.is_finite() && v.abs() <= 1.2));
            assert!((c[48] - apply_distortion(0.5, kind, 0.7)).abs() < 1e-6);
            assert!((c[16] - apply_distortion(-0.5, kind, 0.7)).abs() < 1e-6);
            assert!(c[64] > c[0], "{kind:?} transfer curve should rise across -1..1");
        }
    }

    #[test]
    fn eq_curve_matches_a_sine_through_the_rack_eq() {
        let mut p = FxParams::default();
        p.ext[X_EQ + 3] = 9.0;
        p.ext[X_EQ + 4] = 1000.0;
        let c = curve(&p, FxCurve::Eq, 301);
        assert!((at(&c, 1000.0) - 9.0).abs() < 0.3, "{}", at(&c, 1000.0));
        assert!(at(&c, 50.0).abs() < 0.5);
    }

    #[test]
    fn dist_filter_low_pass_rolls_off_above_cutoff() {
        let mut p = FxParams::default();
        p.x2[X2_DIST + 1] = 0.0;
        p.x2[X2_DIST + 2] = 500.0;
        p.x2[X2_DIST + 3] = 0.707;
        let c = curve(&p, FxCurve::DistFilter, 301);
        assert!(at(&c, 50.0).abs() < 0.5);
        assert!(at(&c, 5000.0) < -30.0);
        p.x2[X2_DIST + 1] = 1.0;
        let c = curve(&p, FxCurve::DistFilter, 301);
        assert!(at(&c, 50.0) < -30.0 && at(&c, 10_000.0).abs() < 1.0);
    }

    #[test]
    fn delay_band_filter_passes_its_centre_only() {
        let mut p = FxParams::default();
        p.x2[X2_DLY + 8] = 800.0;
        p.x2[X2_DLY + 9] = 0.1;
        let c = curve(&p, FxCurve::DelayFilter, 301);
        assert!(at(&c, 800.0) > -4.0);
        assert!(at(&c, 30.0) < at(&c, 800.0) - 6.0 && at(&c, 15_000.0) < at(&c, 800.0) - 6.0);
    }

    #[test]
    fn comp_curve_includes_auto_makeup_and_mix() {
        let mut p = FxParams::default();
        p.ext[X_CMP + 1] = -20.0;
        p.ext[X_CMP + 2] = 4.0;
        p.ext[X_CMP + 5] = 0.0;
        p.x2[X2_COMP_MIX] = 1.0;
        p.x2[X2_COMP_COMP] = 0.0;
        let c = curve(&p, FxCurve::Comp, 61);
        assert!((c[0] - -60.0).abs() < 1e-3);
        assert!((c[60] - -15.0).abs() < 1e-3, "{}", c[60]);
        p.x2[X2_COMP_COMP] = 1.0;
        let c = curve(&p, FxCurve::Comp, 61);
        assert!((c[0] - -52.5).abs() < 1e-3, "{}", c[0]);
    }

    #[test]
    fn comp_curve_follows_the_mode() {
        let mut p = FxParams::default();
        p.ext[X_CMP + 1] = -20.0;
        p.ext[X_CMP + 2] = 4.0;
        p.ext[X_CMP + 5] = 0.0;
        p.x2[X2_COMP_MIX] = 1.0;
        p.x2[X2_COMP_COMP] = 0.0;
        p.x2[X2_COMP_KNEE] = 12.0;
        let classic = curve(&p, FxCurve::Comp, 61);
        p.x2[X2_COMP_MODE] = 1.0;
        let modern = curve(&p, FxCurve::Comp, 61);
        assert!((classic[40] - -20.0).abs() < 1e-3, "{}", classic[40]);
        assert!((modern[40] - -21.125).abs() < 1e-3, "{}", modern[40]);
        assert!((modern[30] - classic[30]).abs() < 1e-3 && (modern[60] - classic[60]).abs() < 1e-3);
        p.x2[X2_COMP_MODE] = 2.0;
        p.ext[X_CMP + 5] = 6.0;
        let limit = curve(&p, FxCurve::Comp, 61);
        assert!((limit[30] - -24.0).abs() < 1e-3, "{}", limit[30]);
        assert!((limit[50] - -20.0).abs() < 1e-3 && (limit[60] - -20.0).abs() < 1e-3);
    }

    #[test]
    fn filter_curve_is_the_synth_filter_response() {
        let mut p = FxParams::default();
        p.x2[X2_FLT] = 1.0;
        p.x2[X2_FLT + 1] = 1000.0;
        let c = curve(&p, FxCurve::Filter, 128);
        assert!(
            at(&c, 100.0) > -6.0 && at(&c, 10_000.0) < at(&c, 100.0) - 30.0,
            "{} {}",
            at(&c, 100.0),
            at(&c, 10_000.0)
        );
    }
}

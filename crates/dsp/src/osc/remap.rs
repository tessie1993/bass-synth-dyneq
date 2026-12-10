//! The drawn phase remaps of the Remap 1, 2 and 4 warps: the oscillator phase read through a curve
//! (Remap 1), through the curve on each half with the second half mirrored (Remap 2), or on each
//! quarter, every other quarter mirrored (Remap 4). WARP moves from the dry phase to the curve.

use super::WarpMode;
use crate::matrix::ModCurve;

/// Segments of the baked curve.
const PTS: usize = 128;

/// The curve a new patch draws for each oscillator's remaps.
pub fn default_remap_curve() -> ModCurve {
    ModCurve::from_points(&[(0.0, 0.0, 0.0), (0.5, 0.2, 0.0), (1.0, 1.0, 0.0)])
}

/// An oscillator's remap curve baked for reading at audio rate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RemapShape {
    /// The curve it was baked from.
    pub src: ModCurve,
    y: [f32; PTS + 1],
    /// Steepest slope of the curve, at least 1.
    slope: f32,
}

impl Default for RemapShape {
    fn default() -> Self {
        Self::from_curve(&default_remap_curve())
    }
}

impl RemapShape {
    pub fn from_curve(c: &ModCurve) -> Self {
        let y: [f32; PTS + 1] = core::array::from_fn(|i| c.eval(i as f32 / PTS as f32));
        let slope = y
            .windows(2)
            .fold(1.0_f32, |m, w| m.max((w[1] - w[0]).abs() * PTS as f32));
        Self { src: *c, y, slope }
    }

    #[inline(always)]
    fn at(&self, x: f32) -> f32 {
        let u = x.clamp(0.0, 1.0) * PTS as f32;
        let i = (u as usize).min(PTS - 1);
        let t = u - i as f32;
        self.y[i] + (self.y[i + 1] - self.y[i]) * t
    }

    /// Phase `p` through `mode` (Remap 1, 2 or 4) at WARP `amt`; any other mode leaves it.
    #[inline(always)]
    pub fn warp(&self, p: f32, mode: WarpMode, amt: f32) -> f32 {
        let parts = match mode {
            WarpMode::Remap1 => 1.0,
            WarpMode::Remap2 => 2.0,
            WarpMode::Remap4 => 4.0,
            _ => return p,
        };
        if amt <= 1e-5 {
            return p;
        }
        let u = p * parts;
        let k = u.floor().min(parts - 1.0);
        let r = u - k;
        let q = if (k as u32) & 1 == 0 {
            (k + self.at(r)) / parts
        } else {
            (k + 1.0 - self.at(1.0 - r)) / parts
        };
        p + (q - p) * amt
    }

    /// How many times faster than the oscillator phase a remap reads the table at its steepest.
    #[inline(always)]
    pub fn read_rate(&self, amt: f32) -> f32 {
        (1.0 - amt + amt * self.slope).max(1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_diagonal_leaves_the_phase_and_the_curve_sets_it_at_full_warp() {
        let flat = RemapShape::from_curve(&ModCurve::default());
        let shape = RemapShape::default();
        for i in 0..100 {
            let p = i as f32 / 100.0;
            for m in [WarpMode::Remap1, WarpMode::Remap2, WarpMode::Remap4] {
                assert!((flat.warp(p, m, 1.0) - p).abs() < 1e-5, "{m:?} {p}");
                assert_eq!(shape.warp(p, m, 0.0), p);
            }
            let want = default_remap_curve().eval(p);
            assert!((shape.warp(p, WarpMode::Remap1, 1.0) - want).abs() < 2e-3, "{p}");
            let half = shape.warp(p * 0.5, WarpMode::Remap2, 1.0);
            assert!((half - 0.5 * want).abs() < 2e-3, "{p}");
        }
    }

    #[test]
    fn remap_2_and_4_mirror_their_parts() {
        let shape = RemapShape::default();
        for i in 1..100 {
            let p = i as f32 / 200.0;
            let a = shape.warp(p, WarpMode::Remap2, 1.0);
            let b = shape.warp(1.0 - p, WarpMode::Remap2, 1.0);
            assert!((a + b - 1.0).abs() < 1e-5, "{p}");
            let q = p * 0.5;
            let a = shape.warp(q, WarpMode::Remap4, 1.0);
            let b = shape.warp(0.5 - q, WarpMode::Remap4, 1.0);
            assert!((a + b - 0.5).abs() < 1e-5, "{q}");
        }
        assert!((shape.read_rate(1.0) - 1.6).abs() < 1e-3);
    }
}

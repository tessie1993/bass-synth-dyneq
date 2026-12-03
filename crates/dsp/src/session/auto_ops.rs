// Ported from SoundCraft (MIT OR Apache-2.0), craft-libs crates/scraft-format/src/automation.rs, crates/engine/src/cmd/edit_more.rs
use super::automation::{level, paste, value_at, Point};

const EPS: f64 = 1e-9;

fn straight(p: &Point) -> bool {
    p.curve.abs() < 1e-4
}

/// Removes points inside [b0, b1] so that every removed point stays within `tol` of the line that
/// replaces it: a cone of slopes from the last kept point holds every point dropped since. Curved
/// segments and vertical jumps are kept.
pub fn thin(p: &mut Vec<Point>, b0: f64, b1: f64, tol: f32) -> usize {
    let n = p.len();
    if n < 3 || !(tol >= 0.0) {
        return 0;
    }
    let tol = tol as f64;
    let mut keep = vec![true; n];
    let mut last = 0usize;
    let (mut lo, mut hi) = (f64::NEG_INFINITY, f64::INFINITY);
    let mut line = straight(&p[0]);
    for i in 1..n - 1 {
        let (a, b, c) = (p[last], p[i], p[i + 1]);
        let dt = b.beat - a.beat;
        let dc = c.beat - a.beat;
        line &= straight(&b);
        let open = line && b.beat >= b0 && b.beat <= b1 && dt > EPS && c.beat - b.beat > EPS && dc > EPS;
        if open {
            let rise = b.value as f64 - a.value as f64;
            lo = lo.max((rise - tol) / dt);
            hi = hi.min((rise + tol) / dt);
            let slope = (c.value as f64 - a.value as f64) / dc;
            if lo <= slope && slope <= hi {
                keep[i] = false;
                continue;
            }
        }
        last = i;
        lo = f64::NEG_INFINITY;
        hi = f64::INFINITY;
        line = straight(&b);
    }
    let mut it = keep.iter();
    p.retain(|_| *it.next().unwrap_or(&true));
    n - p.len()
}

/// Writes the constant `v` over [b0, b1]; the envelope outside keeps its values (anchored jumps at both edges).
pub fn write_range(p: &mut Vec<Point>, b0: f64, b1: f64, v: f32) -> usize {
    if !(b1 > b0) || !v.is_finite() {
        return 0;
    }
    let v = v.clamp(0.0, 1.0);
    paste(p, &[Point { beat: 0.0, value: v, curve: 0.0 }, Point { beat: b1 - b0, value: v, curve: 0.0 }], b0)
}

/// Ramps from the envelope's value at b0 to `v` at b1, then returns to the envelope after b1.
pub fn glide(p: &mut Vec<Point>, b0: f64, b1: f64, v: f32) -> usize {
    if !(b1 > b0) || !v.is_finite() {
        return 0;
    }
    let from = value_at(p, b0).unwrap_or(v);
    paste(p, &[Point { beat: 0.0, value: from, curve: 0.0 }, Point { beat: b1 - b0, value: v.clamp(0.0, 1.0), curve: 0.0 }], b0)
}

/// Shifts the envelope inside [b0, b1) by the change that brings its value at b0 to `v`.
pub fn trim(p: &mut Vec<Point>, b0: f64, b1: f64, v: f32) -> usize {
    if !(b1 > b0) || !v.is_finite() {
        return 0;
    }
    let Some(from) = value_at(p, b0) else { return write_range(p, b0, b1, v) };
    level(p, b0, b1, v.clamp(0.0, 1.0) - from)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pt(beat: f64, value: f32) -> Point {
        Point { beat, value, curve: 0.0 }
    }

    #[test]
    fn thin_removes_collinear() {
        let mut p: Vec<Point> = (0..=10).map(|i| pt(i as f64, i as f32 / 10.0)).collect();
        assert_eq!(thin(&mut p, 0.0, 100.0, 0.01), 9);
        assert_eq!(p.len(), 2);
    }

    #[test]
    fn thin_keeps_removed_points_within_tolerance() {
        for dir in [1.0f32, -1.0] {
            let base = 0.5;
            let mut p: Vec<Point> = [(0.0, 0.0), (1.0, 0.0), (2.0, 0.0), (3.0, 0.12), (4.0, 0.26)].iter().map(|&(b, v)| pt(b, base + v * dir)).collect();
            let orig = p.clone();
            assert!(thin(&mut p, 0.0, 10.0, 0.1) > 0);
            for q in orig {
                let e = (value_at(&p, q.beat).unwrap() - q.value).abs();
                assert!(e <= 0.1 + 1e-6, "at {}: {e}", q.beat);
            }
        }
    }

    #[test]
    fn thin_error_does_not_accumulate_on_a_slow_curve() {
        let mut p: Vec<Point> = (0..200).map(|i| pt(i as f64 * 0.1, ((i as f32 * 0.03).sin() * 0.4 + 0.5))).collect();
        let orig = p.clone();
        thin(&mut p, 0.0, 100.0, 0.02);
        assert!(p.len() < orig.len() / 2);
        for q in orig {
            assert!((value_at(&p, q.beat).unwrap() - q.value).abs() <= 0.02 + 1e-5);
        }
    }

    #[test]
    fn thin_keeps_jumps_curves_and_the_outside() {
        let mut p = vec![pt(0.0, 0.0), pt(1.0, 0.0), pt(1.0, 1.0), pt(2.0, 1.0), pt(3.0, 1.0)];
        thin(&mut p, 0.0, 10.0, 0.1);
        assert_eq!(value_at(&p, 0.99).unwrap(), 0.0);
        assert_eq!(value_at(&p, 1.0).unwrap(), 1.0);
        let mut c = vec![pt(0.0, 0.0), Point { beat: 1.0, value: 0.5, curve: 0.5 }, pt(2.0, 1.0)];
        assert_eq!(thin(&mut c, 0.0, 10.0, 0.5), 0);
        let mut o: Vec<Point> = (0..=10).map(|i| pt(i as f64, i as f32 / 10.0)).collect();
        thin(&mut o, 3.0, 6.0, 0.01);
        assert_eq!(o.len(), 11 - 4);
    }

    #[test]
    fn write_range_preserves_outside() {
        let mut p = vec![pt(0.0, 0.0), pt(10.0, 0.0)];
        write_range(&mut p, 2.0, 4.0, 0.8);
        assert_eq!(value_at(&p, 1.0), Some(0.0));
        assert_eq!(value_at(&p, 3.0), Some(0.8));
        assert_eq!(value_at(&p, 6.0), Some(0.0));
        let mut q = vec![pt(0.0, 0.0), pt(4.5, 1.0)];
        write_range(&mut q, 1.0, 4.0, 0.3);
        assert_eq!(value_at(&q, 4.5), Some(1.0));
    }

    #[test]
    fn glide_ramps_then_returns() {
        let mut p = vec![pt(0.0, 0.2), pt(10.0, 0.2)];
        glide(&mut p, 2.0, 4.0, 0.6);
        assert!((value_at(&p, 3.0).unwrap() - 0.4).abs() < 1e-5);
        assert!((value_at(&p, 1.0).unwrap() - 0.2).abs() < 1e-6);
        assert!((value_at(&p, 5.0).unwrap() - 0.2).abs() < 1e-6);
    }

    #[test]
    fn trim_shifts_the_range() {
        let mut p = vec![pt(0.0, 0.2), pt(2.0, 0.2), pt(3.0, 0.4), pt(10.0, 0.2)];
        trim(&mut p, 2.0, 4.0, 0.5);
        assert!((value_at(&p, 3.0).unwrap() - 0.7).abs() < 1e-5);
        assert!((value_at(&p, 1.0).unwrap() - 0.2).abs() < 1e-6);
    }
}

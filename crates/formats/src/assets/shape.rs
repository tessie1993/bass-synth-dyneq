//! LFO shape files without the shape magic: 64 float64 tensions (0.5 straight), 64 x positions
//! (0..388), 64 y positions (0..240, 0 at the top), 64 unused values, then a u32 point count.

use crate::preset::{Graph, Point};
use alloc::vec::Vec;

const X_SPAN: f64 = 388.0;
const Y_SPAN: f64 = 240.0;
const SLOTS: usize = 64;
const COUNT_AT: usize = 2048;
const MAX_LEN: usize = 65_536;
const BAD: &str = "Not an LFO shape file";

fn f64_at(b: &[u8], i: usize) -> f64 {
    let o = i * 8;
    let mut a = [0u8; 8];
    a.copy_from_slice(&b[o..o + 8]);
    f64::from_le_bytes(a)
}

/// Shape bytes -> graph points as the LFO editor stores them ([x, y, curve], y up, curve -1..1).
pub fn read(b: &[u8]) -> Result<Graph, &'static str> {
    if b.len() < COUNT_AT + 4 || b.len() > MAX_LEN {
        return Err(BAD);
    }
    let count = crate::assets::audio::le32(b, COUNT_AT) as usize;
    let xs: Vec<f64> = (0..SLOTS).map(|i| f64_at(b, SLOTS + i)).collect();
    let ys: Vec<f64> = (0..SLOTS).map(|i| f64_at(b, 2 * SLOTS + i)).collect();
    let ts: Vec<f64> = (0..SLOTS).map(|i| f64_at(b, i)).collect();
    let slack = 1e-6;
    let fits = |v: f64, span: f64| v.is_finite() && v >= -slack && v <= span + slack;
    let end = match xs.iter().position(|x| *x >= X_SPAN - 1e-6) {
        Some(i) => i + 1,
        None => count.min(SLOTS),
    };
    if end < 2 || !xs[..end].iter().all(|x| fits(*x, X_SPAN)) || !ys[..end].iter().all(|y| fits(*y, Y_SPAN)) {
        return Err(BAD);
    }
    let mut points: Vec<Point> = Vec::with_capacity(end);
    let mut bent = false;
    for i in 0..end {
        let x = (xs[i] / X_SPAN).clamp(0.0, 1.0);
        let y = (1.0 - ys[i] / Y_SPAN).clamp(0.0, 1.0);
        let c = if ts[i].is_finite() {
            ((ts[i] - 0.5) * 2.0).clamp(-1.0, 1.0)
        } else {
            0.0
        };
        bent |= c.abs() > 1e-3;
        let x = points.last().map_or(x, |p: &Point| x.max(p[0]));
        points.push([x, y, c]);
    }
    points[0][0] = 0.0;
    points[end - 1][0] = 1.0;
    Ok(Graph {
        points,
        bent,
        truncated: false,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use alloc::vec;

    /// Shape file from (x 0..1, y 0..1 up, tension 0..1) points.
    pub(crate) fn shp_bytes(pts: &[(f64, f64, f64)]) -> Vec<u8> {
        let mut vals = vec![0.0f64; 4 * SLOTS];
        for (i, (x, y, t)) in pts.iter().enumerate() {
            vals[i] = *t;
            vals[SLOTS + i] = x * X_SPAN;
            vals[2 * SLOTS + i] = (1.0 - y) * Y_SPAN;
        }
        let mut out: Vec<u8> = vals.iter().flat_map(|v| v.to_le_bytes()).collect();
        out.extend_from_slice(&(pts.len() as u32).to_le_bytes());
        out
    }

    #[test]
    fn reproduces_its_points() {
        let src = [(0.0, 0.0, 0.5), (0.25, 1.0, 0.8), (0.6, 0.3, 0.2), (1.0, 0.0, 0.5)];
        let g = read(&shp_bytes(&src)).unwrap();
        assert_eq!(g.points.len(), 4);
        for (p, s) in g.points.iter().zip(&src) {
            assert!((p[0] - s.0).abs() < 1e-12);
            assert!((p[1] - s.1).abs() < 1e-12);
            assert!((p[2] - (s.2 - 0.5) * 2.0).abs() < 1e-12);
        }
        assert!(g.bent);
    }

    #[test]
    fn rejects_other_files() {
        assert_eq!(read(&[0u8; 100]).err(), Some(BAD));
        let mut b = shp_bytes(&[(0.0, 0.0, 0.5), (1.0, 1.0, 0.5)]);
        b[SLOTS * 8..SLOTS * 8 + 8].copy_from_slice(&f64::NAN.to_le_bytes());
        assert_eq!(read(&b).err(), Some(BAD));
        let mut far = shp_bytes(&[(0.0, 0.0, 0.5), (1.0, 1.0, 0.5)]);
        far[2 * SLOTS * 8..2 * SLOTS * 8 + 8].copy_from_slice(&9999.0f64.to_le_bytes());
        assert_eq!(read(&far).err(), Some(BAD));
        let zero = vec![0u8; COUNT_AT + 4];
        assert_eq!(read(&zero).err(), Some(BAD));
    }
}

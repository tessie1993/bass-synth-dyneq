//! Morph frames: a table of 2 to 255 frames filled to `WT_MAX_FRAMES` at load time, its own frames
//! spread evenly over the slots (frame `k` of `n` at slot `round(k * 255 / (n - 1))`, so a frame
//! keeps its WT POS) and the slots between two of them made from those two.
//!
//! Crossfade mixes the two frames' spectra (the same as mixing their waveforms). Spectral
//! interpolates each harmonic's magnitude, and its phase along the shorter way round the circle.
//! The zero-phase variants first set the phase of the fundamental, or of every harmonic, of the
//! table's own frames to zero (cosine phase), so those frames change too.

use super::sized::WT_MAX_FRAMES;
use super::{Spectra, SPEC_BINS};

/// No morph frames: the table plays its own frames.
pub const WT_MORPH_NONE: u32 = 0;
pub const WT_MORPH_CROSSFADE: u32 = 1;
pub const WT_MORPH_SPECTRAL: u32 = 2;
/// Spectral, the fundamental's phase zeroed in every frame of the table.
pub const WT_MORPH_ZERO_FUND: u32 = 3;
/// Spectral, every phase zeroed.
pub const WT_MORPH_ZERO_ALL: u32 = 4;
pub const WT_MORPHS: u32 = 5;

/// Slot of frame `k` of a table of `real` frames once filled.
pub fn morph_slot(k: usize, real: usize) -> usize {
    if real < 2 {
        return 0;
    }
    ((k * (WT_MAX_FRAMES - 1)) as f64 / (real - 1) as f64).round() as usize
}

/// Harmonic `h` of frame `f` of `src` as `mode` takes it: magnitude only where it zeroes phase.
fn source(src: &Spectra, f: usize, h: usize, mode: u32) -> (f64, f64) {
    let at = f * SPEC_BINS + h;
    as_taken((src.re[at] as f64, src.im[at] as f64), h, mode)
}

/// Harmonic `h` (1 the fundamental) of a frame as `mode` takes it.
pub(crate) fn as_taken((re, im): (f64, f64), h: usize, mode: u32) -> (f64, f64) {
    let zero = mode == WT_MORPH_ZERO_ALL || (mode == WT_MORPH_ZERO_FUND && h == 1);
    if zero {
        (re.hypot(im), 0.0)
    } else {
        (re, im)
    }
}

/// A harmonic `t` of the way from `a` to `b` (both as `as_taken` gives them) by `mode`.
pub(crate) fn between(a: (f64, f64), b: (f64, f64), t: f64, mode: u32) -> (f64, f64) {
    if mode == WT_MORPH_CROSSFADE {
        (a.0 + t * (b.0 - a.0), a.1 + t * (b.1 - a.1))
    } else {
        spectral(a, b, t)
    }
}

/// Fills `out` (`WT_MAX_FRAMES` frames) from the first `real` frames of `src` (2 to 255) by `mode`.
pub(super) fn fill(src: &Spectra, real: usize, mode: u32, out: &mut Spectra) {
    let harm = src.harm.min(SPEC_BINS - 1);
    out.harm = src.harm;
    out.re.fill(0.0);
    out.im.fill(0.0);
    for k in 0..real - 1 {
        let (sa, sb) = (morph_slot(k, real), morph_slot(k + 1, real));
        let span = (sb - sa) as f64;
        let last = if k + 2 == real { sb } else { sb - 1 };
        for s in sa..=last {
            let t = (s - sa) as f64 / span;
            let at = s * SPEC_BINS;
            for h in 1..=harm {
                let a = source(src, k, h, mode);
                let b = source(src, k + 1, h, mode);
                let (re, im) = if s == sa {
                    a
                } else if s == sb {
                    b
                } else {
                    between(a, b, t, mode)
                };
                out.re[at + h] = re as f32;
                out.im[at + h] = im as f32;
            }
        }
    }
}

/// Magnitude from `a`'s to `b`'s, phase from `a`'s to `b`'s the shorter way; a silent side takes
/// the other side's phase.
fn spectral(a: (f64, f64), b: (f64, f64), t: f64) -> (f64, f64) {
    use std::f64::consts::{PI, TAU};
    let (ma, mb) = (a.0.hypot(a.1), b.0.hypot(b.1));
    let pa = if ma > 0.0 { a.1.atan2(a.0) } else { b.1.atan2(b.0) };
    let pb = if mb > 0.0 { b.1.atan2(b.0) } else { pa };
    let mut d = (pb - pa) % TAU;
    if d > PI {
        d -= TAU;
    } else if d <= -PI {
        d += TAU;
    }
    let m = ma + t * (mb - ma);
    let p = pa + t * d;
    (m * p.cos(), m * p.sin())
}

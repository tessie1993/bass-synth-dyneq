//! Radix-2 decimation-in-time FFT with its bit-reversal and twiddle tables computed once, in f64,
//! when the plan is made. It is the algorithm of `math::fft_in_place`, which works out its twiddles
//! by recurrence on every call and runs a transform in one go; the convolver needs to stop a
//! transform after any butterfly and carry on in the next audio block, and needs no trigonometry
//! on the audio thread, so `run` takes a range of butterflies.

use std::f64::consts::TAU;

pub struct Plan {
    n: usize,
    log2: u32,
    rev: Vec<u32>,
    cos: Vec<f32>,
    sin: Vec<f32>,
}

impl Plan {
    /// Plan for `n` points (a power of two, at least 2). Allocates.
    pub fn new(n: usize) -> Self {
        assert!(n.is_power_of_two() && n >= 2, "FFT size {n}");
        let log2 = n.trailing_zeros();
        let rev = (0..n as u32).map(|i| i.reverse_bits() >> (32 - log2)).collect();
        let half = n / 2;
        let (cos, sin) = (0..half)
            .map(|k| {
                let a = -TAU * k as f64 / n as f64;
                (a.cos() as f32, a.sin() as f32)
            })
            .unzip();
        Self { n, log2, rev, cos, sin }
    }

    pub fn len(&self) -> usize {
        self.n
    }

    pub fn is_empty(&self) -> bool {
        self.n == 0
    }

    /// Where input sample `i` goes so the butterflies can run in place.
    #[inline(always)]
    pub fn rev(&self, i: usize) -> usize {
        self.rev[i] as usize
    }

    /// Butterflies of one whole transform.
    pub fn butterflies(&self) -> usize {
        self.n / 2 * self.log2 as usize
    }

    /// Butterflies `from..to` of a transform whose input already sits in bit-reversed order;
    /// unscaled both ways (an inverse needs a 1/n somewhere else).
    pub fn run(&self, re: &mut [f32], im: &mut [f32], inverse: bool, from: usize, to: usize) {
        let half_n = self.n / 2;
        let to = to.min(self.butterflies());
        let (re, im) = (&mut re[..self.n], &mut im[..self.n]);
        let mut b = from;
        while b < to {
            let stage = b / half_n;
            let half = 1usize << stage;
            let stride = half_n >> stage;
            let first = stage * half_n;
            let end = to.min(first + half_n) - first;
            for j in b - first..end {
                let k = j & (half - 1);
                let i0 = ((j >> stage) << (stage + 1)) + k;
                let i1 = i0 + half;
                let wr = self.cos[k * stride];
                let wi = if inverse {
                    -self.sin[k * stride]
                } else {
                    self.sin[k * stride]
                };
                let (xr, xi) = (re[i1], im[i1]);
                let tr = xr * wr - xi * wi;
                let ti = xr * wi + xi * wr;
                re[i1] = re[i0] - tr;
                im[i1] = im[i0] - ti;
                re[i0] += tr;
                im[i0] += ti;
            }
            b = first + end;
        }
    }

    /// Whole unscaled transform in natural order.
    pub fn transform(&self, re: &mut [f32], im: &mut [f32], inverse: bool) {
        for i in 0..self.n {
            let j = self.rev(i);
            if i < j {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        self.run(re, im, inverse, 0, self.butterflies());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::fft_in_place;

    fn signal(n: usize, seed: u32) -> (Vec<f32>, Vec<f32>) {
        let mut s = seed;
        let mut next = || {
            s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (s >> 8) as f32 / (1u32 << 24) as f32 - 0.5
        };
        let re = (0..n).map(|_| next()).collect();
        let im = (0..n).map(|_| next()).collect();
        (re, im)
    }

    #[test]
    fn planned_transform_matches_the_crate_fft_both_ways() {
        for n in [2usize, 8, 64, 256, 4096] {
            let plan = Plan::new(n);
            for inverse in [false, true] {
                let (mut a_re, mut a_im) = signal(n, n as u32 + inverse as u32);
                let (mut b_re, mut b_im) = (a_re.clone(), a_im.clone());
                plan.transform(&mut a_re, &mut a_im, inverse);
                fft_in_place(&mut b_re, &mut b_im, inverse);
                // The crate FFT scales its inverse by 1/n; the plan leaves that to the caller.
                let scale = if inverse { 1.0 / n as f32 } else { 1.0 };
                let tol = 2e-5 * (n as f32).sqrt() * (n as f32).log2().max(1.0);
                for k in 0..n {
                    assert!((a_re[k] * scale - b_re[k]).abs() < tol, "n {n} bin {k}");
                    assert!((a_im[k] * scale - b_im[k]).abs() < tol, "n {n} bin {k}");
                }
            }
        }
    }

    #[test]
    fn a_transform_split_at_any_butterflies_equals_one_run() {
        let plan = Plan::new(1024);
        let (re, im) = signal(1024, 7);
        let (mut a_re, mut a_im) = (re.clone(), im.clone());
        plan.transform(&mut a_re, &mut a_im, false);
        let (mut b_re, mut b_im) = (vec![0.0; 1024], vec![0.0; 1024]);
        for i in 0..1024 {
            b_re[plan.rev(i)] = re[i];
            b_im[plan.rev(i)] = im[i];
        }
        let total = plan.butterflies();
        let mut at = 0;
        for step in [1usize, 7, 511, 512, 13, 1000].iter().cycle() {
            let to = (at + step).min(total);
            plan.run(&mut b_re, &mut b_im, false, at, to);
            at = to;
            if at == total {
                break;
            }
        }
        assert_eq!(a_re, b_re);
        assert_eq!(a_im, b_im);
    }
}

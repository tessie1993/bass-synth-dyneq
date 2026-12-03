// Ported from SoundCraft (MIT OR Apache-2.0), craft-libs crates/audio/src/peaks.rs
//! Multi-resolution min/max/RMS overview for waveform drawing. Level 0 sums each block of `BLOCK`
//! samples; each next level merges `FANOUT` blocks. Range queries combine the coarsest whole
//! blocks inside the range and read the partial blocks at its edges, so they are exact in O(log n).

pub const BLOCK: usize = 32;
pub const FANOUT: usize = 4;
pub const MAX_COLUMNS: usize = 1 << 20;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Peaks {
    len: usize,
    levels: Vec<Vec<Block>>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Block {
    min: f32,
    max: f32,
    squares: f64,
}

impl Block {
    const EMPTY: Block = Block { min: f32::INFINITY, max: f32::NEG_INFINITY, squares: 0.0 };

    fn point(s: f32) -> Block {
        if s.is_finite() {
            Block { min: s, max: s, squares: f64::from(s) * f64::from(s) }
        } else {
            Block::EMPTY
        }
    }

    fn of(samples: &[f32]) -> Block {
        samples.iter().fold(Block::EMPTY, |b, &s| b.merge(Block::point(s)))
    }

    fn merge(self, o: Block) -> Block {
        Block { min: self.min.min(o.min), max: self.max.max(o.max), squares: self.squares + o.squares }
    }

    fn range(self) -> (f32, f32) {
        if self.min > self.max {
            (0.0, 0.0)
        } else {
            (self.min, self.max)
        }
    }
}

impl Peaks {
    /// Overview of one channel; non-finite samples are ignored.
    pub fn build(samples: &[f32]) -> Peaks {
        if samples.is_empty() {
            return Peaks::default();
        }
        let mut levels: Vec<Vec<Block>> = vec![samples.chunks(BLOCK).map(Block::of).collect()];
        while let Some(last) = levels.last().filter(|l| l.len() > 1) {
            let next = last.chunks(FANOUT).map(|c| c.iter().fold(Block::EMPTY, |a, &b| a.merge(b))).collect();
            levels.push(next);
        }
        Peaks { len: samples.len(), levels }
    }

    pub fn len_samples(&self) -> usize {
        self.len
    }

    pub fn num_levels(&self) -> usize {
        self.levels.len()
    }

    /// (min, max) over `[start, end)`; `samples` must be the data the overview was built from.
    pub fn minmax(&self, samples: &[f32], start: usize, end: usize) -> (f32, f32) {
        self.sum(samples, start, end).range()
    }

    /// RMS over `[start, end)`.
    pub fn rms(&self, samples: &[f32], start: usize, end: usize) -> f32 {
        let e = end.min(self.len).min(samples.len());
        (self.sum(samples, start, e).squares / e.saturating_sub(start).max(1) as f64).sqrt() as f32
    }

    fn sum(&self, samples: &[f32], start: usize, end: usize) -> Block {
        let end = end.min(self.len).min(samples.len());
        if start >= end {
            return Block::EMPTY;
        }
        let (first, last) = (start.div_ceil(BLOCK), end / BLOCK);
        let raw = |a: usize, b: usize| Block::of(samples.get(a..b).unwrap_or_default());
        if first >= last {
            return raw(start, end);
        }
        raw(start, first * BLOCK).merge(raw(last * BLOCK, end)).merge(self.blocks(first, last))
    }

    fn blocks(&self, mut lo: usize, mut hi: usize) -> Block {
        let mut acc = Block::EMPTY;
        for (lvl, level) in self.levels.iter().enumerate() {
            let mut add = |i: usize| acc = acc.merge(level.get(i).copied().unwrap_or(Block::EMPTY));
            if lvl + 1 == self.levels.len() || hi.saturating_sub(lo) < 2 * FANOUT {
                (lo..hi).for_each(add);
                break;
            }
            while lo % FANOUT != 0 {
                add(lo);
                lo += 1;
            }
            while hi % FANOUT != 0 {
                hi -= 1;
                add(hi);
            }
            lo /= FANOUT;
            hi /= FANOUT;
        }
        acc
    }

    fn window(&self, samples: &[f32], start: f64, step: f64, overlap: f64, c: usize) -> Option<(f64, f64)> {
        let n = self.len.min(samples.len());
        let valid = n > 0 && start.is_finite() && step.is_finite() && step > 0.0 && overlap.is_finite() && overlap >= 0.0;
        let last = n.saturating_sub(1) as f64;
        let (a, b) = (start + step * c as f64, start + step * (c + 1) as f64 + overlap);
        (valid && b >= 0.0 && a <= last).then(|| (a.max(0.0), b.min(last)))
    }

    /// (min, max) of the line through `samples` over span `c` of
    /// `[start + c * step, start + (c + 1) * step + overlap]`; None outside the data.
    pub fn span(&self, samples: &[f32], start: f64, step: f64, overlap: f64, c: usize) -> Option<(f32, f32)> {
        let at = |t: f64| {
            let i = t.floor();
            let a = samples.get(i as usize).copied().unwrap_or(0.0);
            let b = samples.get(i as usize + 1).copied().unwrap_or(a);
            Block::point(a + (b - a) * (t - i) as f32)
        };
        self.window(samples, start, step, overlap, c)
            .map(|(a, b)| self.sum(samples, a.ceil() as usize, b.floor() as usize + 1).merge(at(a)).merge(at(b)).range())
    }

    /// `span` for `cols` columns.
    pub fn spans(&self, samples: &[f32], start: f64, step: f64, overlap: f64, cols: usize) -> Vec<Option<(f32, f32)>> {
        (0..cols.min(MAX_COLUMNS)).map(|c| self.span(samples, start, step, overlap, c)).collect()
    }

    /// RMS over span `c` including the samples just outside its ends.
    pub fn rms_span(&self, samples: &[f32], start: f64, step: f64, overlap: f64, c: usize) -> Option<f32> {
        self.window(samples, start, step, overlap, c).map(|(a, b)| {
            let (s, e) = (a.floor() as usize, (b.ceil() as usize).saturating_add(1).min(self.len).min(samples.len()));
            (self.sum(samples, s, e).squares / e.saturating_sub(s).max(1) as f64).sqrt() as f32
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn brute(samples: &[f32], start: usize, end: usize) -> (f32, f32) {
        let s = &samples[start..end];
        (s.iter().copied().fold(f32::INFINITY, f32::min), s.iter().copied().fold(f32::NEG_INFINITY, f32::max))
    }

    fn signal(n: usize) -> Vec<f32> {
        (0..n).map(|i| ((i as f32 * 0.037).sin() * (i as f32 * 0.0011).cos()) + if i % 997 == 0 { 0.5 } else { 0.0 }).collect()
    }

    #[test]
    fn every_range_is_exact() {
        let x = signal(100_003);
        let p = Peaks::build(&x);
        for &(a, b) in &[(0, 32), (0, 100_003), (32, 64_000), (3200, 3232), (96, 99_968), (64, 100_003), (5, 6), (31, 33), (1000, 1031)] {
            assert_eq!(p.minmax(&x, a, b), brute(&x, a, b), "range {a}..{b}");
        }
        let mut seed = 12345u64;
        for _ in 0..2000 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let a = (seed >> 33) as usize % 100_003;
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let b = a + 1 + (seed >> 33) as usize % (100_003 - a);
            assert_eq!(p.minmax(&x, a, b), brute(&x, a, b), "range {a}..{b}");
        }
    }

    #[test]
    fn spans_connect_and_cover() {
        let x = signal(10_000);
        let p = Peaks::build(&x);
        let s = p.spans(&x, 0.0, 100.0, 0.0, 120);
        assert!(s[..99].iter().all(|v| v.is_some()));
        assert!(s[101..].iter().all(|v| v.is_none()));
        for c in 0..98 {
            let (a, b) = (s[c].unwrap(), s[c + 1].unwrap());
            assert!(a.0 <= b.1 && b.0 <= a.1, "column {c} disconnected");
        }
        let (lo, hi) = p.minmax(&x, 0, 10_000);
        let all = p.spans(&x, 0.0, 10_000.0, 0.0, 1)[0].unwrap();
        assert!((all.0 - lo).abs() < 1e-6 && (all.1 - hi).abs() < 1e-6);
        let sine: Vec<f32> = (0..48_000).map(|i| (i as f32 * 0.05).sin()).collect();
        let r = Peaks::build(&sine).rms(&sine, 0, 48_000);
        assert!((r - std::f32::consts::FRAC_1_SQRT_2).abs() < 0.01, "{r}");
    }

    #[test]
    fn empty_and_nan() {
        let p = Peaks::build(&[]);
        assert_eq!(p.minmax(&[], 0, 10), (0.0, 0.0));
        let x = [f32::NAN, 0.5, -0.25, f32::NAN];
        assert_eq!(Peaks::build(&x).minmax(&x, 0, 4), (-0.25, 0.5));
        assert!(Peaks::build(&x).spans(&x, f64::NAN, 1.0, 0.0, 3).iter().all(|v| v.is_none()));
    }
}

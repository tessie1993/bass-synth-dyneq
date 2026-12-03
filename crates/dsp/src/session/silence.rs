// Ported from SoundCraft (MIT OR Apache-2.0), crates/dsp/src/offline.rs
//! Strip-silence scanner: ranges whose peak across channels exceeds a threshold.

/// Ranges `(start, end)` (end exclusive) of material whose peak across channels exceeds
/// `threshold_db`. Silent gaps shorter than `min_gap` samples do not split a region. Each region
/// is padded by `pad_before`/`pad_after` (clamped to the buffer) and overlapping regions merge.
pub fn non_silent_ranges(ch: &[&[f32]], threshold_db: f32, min_gap: usize, pad_before: usize, pad_after: usize) -> Vec<(usize, usize)> {
    let mut scan = SilenceScan::new(threshold_db, min_gap as u64);
    scan.push(ch);
    let at = |x: u64| usize::try_from(x).unwrap_or(usize::MAX);
    scan.finish(pad_before as u64, pad_after as u64).into_iter().map(|(s, e)| (at(s), at(e))).collect()
}

/// `non_silent_ranges` over audio that arrives a block at a time.
#[derive(Clone, Debug)]
pub struct SilenceScan {
    thr: f32,
    min_gap: u64,
    len: u64,
    start: Option<u64>,
    last_loud: u64,
    raw: Vec<(u64, u64)>,
}

impl SilenceScan {
    pub fn new(threshold_db: f32, min_gap: u64) -> Self {
        let db = if threshold_db.is_nan() { -48.0 } else { threshold_db };
        let thr = if db <= -144.0 { 0.0 } else { 10f32.powf(db.min(200.0) / 20.0) };
        Self { thr, min_gap, len: 0, start: None, last_loud: 0, raw: Vec::new() }
    }

    /// Scan the next block (planar), which follows the audio scanned so far.
    pub fn push(&mut self, ch: &[&[f32]]) {
        let n = ch.iter().map(|c| c.len()).max().unwrap_or(0);
        for k in 0..n {
            if !ch.iter().any(|c| c.get(k).map_or(false, |v| v.is_finite() && v.abs() > self.thr)) {
                continue;
            }
            let i = self.len.saturating_add(k as u64);
            match self.start {
                Some(s) if i - self.last_loud > self.min_gap.max(1) => {
                    self.raw.push((s, self.last_loud.saturating_add(1)));
                    self.start = Some(i);
                }
                None => self.start = Some(i),
                _ => {}
            }
            self.last_loud = i;
        }
        self.len = self.len.saturating_add(n as u64);
    }

    /// Pass over `n` samples known to be silent.
    pub fn skip(&mut self, n: u64) {
        self.len = self.len.saturating_add(n);
    }

    /// The regions found, padded and merged.
    pub fn finish(mut self, pad_before: u64, pad_after: u64) -> Vec<(u64, u64)> {
        if let Some(s) = self.start {
            self.raw.push((s, self.last_loud.saturating_add(1)));
        }
        let mut out: Vec<(u64, u64)> = Vec::with_capacity(self.raw.len());
        for (s, e) in self.raw {
            let s = s.saturating_sub(pad_before);
            let e = e.saturating_add(pad_after).min(self.len);
            match out.last_mut() {
                Some(last) if s <= last.1 => last.1 = last.1.max(e),
                _ => out.push((s, e)),
            }
        }
        out
    }
}

/// Drops ranges shorter than `min_len` samples.
pub fn drop_short(ranges: &mut Vec<(usize, usize)>, min_len: usize) {
    ranges.retain(|(s, e)| e.saturating_sub(*s) >= min_len.max(1));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bursts() -> Vec<f32> {
        let mut x = vec![0.0f32; 48_000];
        for i in 0..4800 {
            let v = 0.5 * (std::f32::consts::TAU * 500.0 * i as f32 / 48_000.0).sin();
            x[10_000 + i] = v;
            x[30_000 + i] = v;
        }
        x
    }

    #[test]
    fn non_silent_ranges_finds_bursts() {
        let x = bursts();
        let r = non_silent_ranges(&[&x], -40.0, 480, 100, 200);
        assert_eq!(r.len(), 2, "{r:?}");
        assert!((r[0].0 as i64 - 9_900).abs() <= 5 && (r[0].1 as i64 - 15_000).abs() <= 5, "{r:?}");
        assert!((r[1].0 as i64 - 29_900).abs() <= 5, "{r:?}");
        let r = non_silent_ranges(&[&x], -40.0, 30_000, 0, 0);
        assert_eq!(r.len(), 1);
        assert!(non_silent_ranges(&[&[0.0; 100]], -40.0, 10, 5, 5).is_empty());
    }

    #[test]
    fn silence_scan_in_blocks_finds_what_one_pass_finds() {
        let x = bursts();
        let whole: Vec<(u64, u64)> = non_silent_ranges(&[&x], -40.0, 480, 100, 200).into_iter().map(|(a, b)| (a as u64, b as u64)).collect();
        let mut blocks = SilenceScan::new(-40.0, 480);
        x.chunks(1000).for_each(|b| blocks.push(&[b]));
        assert_eq!(blocks.finish(100, 200), whole);
        let mut skipped = SilenceScan::new(-40.0, 480);
        skipped.push(&[&x[..20_000]]);
        skipped.skip(10_000);
        skipped.push(&[&x[30_000..]]);
        assert_eq!(skipped.finish(100, 200), whole);
    }

    #[test]
    fn short_regions_dropped_and_stereo_uses_either_channel() {
        let mut l = vec![0.0f32; 10_000];
        let mut r = vec![0.0f32; 10_000];
        l[1000] = 0.9;
        for v in &mut r[5000..7000] {
            *v = 0.3;
        }
        let mut got = non_silent_ranges(&[&l, &r], -30.0, 100, 0, 0);
        assert_eq!(got, vec![(1000, 1001), (5000, 7000)]);
        drop_short(&mut got, 50);
        assert_eq!(got, vec![(5000, 7000)]);
    }
}

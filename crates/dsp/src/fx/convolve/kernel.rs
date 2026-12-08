//! How an impulse response is cut up, and the prepared spectra of one.
//!
//! Non-uniform partitioning after Gardner ("Efficient convolution without input-output delay",
//! JAES 43(3), 1995) in the multiple-FDL form of Garcia ("Optimal filter partition for efficient
//! convolution with short input/output delay", AES 113, 2002) and Wefers ("Partitioned convolution
//! algorithms for real-time auralization", 2015): taps `0..HEAD` are a direct-form FIR, so the
//! first output sample needs no block; then levels of uniform partitions run frequency-domain delay
//! lines (overlap-save, FFT size twice the partition). A level of partition `S` starting at tap `S`
//! is computed in full when its block of input is complete (only the smallest, `S = HEAD`); every
//! larger level starts at tap `2 S`, which leaves it one whole period of `S` samples to finish, so
//! its FFTs are spread evenly over that period instead of landing in one audio block.

use super::fft::Plan;

/// Direct-form head, the smallest partition and the tick the convolver works in (divides the
/// 128-frame AudioWorklet block).
pub const HEAD: usize = 32;
pub const LEVELS: usize = 5;
/// Partition size of each level.
pub const SIZES: [usize; LEVELS] = [32, 128, 512, 2048, 8192];
/// First tap of each level: `HEAD`, then twice the level's partition.
pub const OFFSETS: [usize; LEVELS] = [32, 256, 1024, 4096, 16384];
/// Longest kernel in taps: 22 partitions of 8192 after tap 16384 (4.1 s at 48 kHz).
pub const MAX_TAPS: usize = 16_384 + 22 * 8192;
/// Partitions each level holds at most; each level but the last ends where the next starts.
pub const PARTS_CAP: [usize; LEVELS] = [7, 6, 6, 6, 22];

/// Partitions of level `l` a kernel of `taps` taps uses.
pub fn parts_for(l: usize, taps: usize) -> usize {
    let (s, off) = (SIZES[l], OFFSETS[l]);
    if taps <= off {
        0
    } else {
        ((taps - off).div_ceil(s)).min(PARTS_CAP[l])
    }
}

/// Spectrum bins kept per partition (the real input's half spectrum, DC to Nyquist).
pub const fn bins(l: usize) -> usize {
    SIZES[l] + 1
}

/// Prepared impulse response: the head taps and, per level, the spectra of its partitions,
/// already scaled by 1 / FFT size so the inverse transform needs no pass of its own.
pub struct ConvKernel {
    /// 1 (both sides convolve with it) or 2 (left input with the left IR, right with the right).
    pub chans: usize,
    pub taps: usize,
    pub head: Vec<f32>,
    pub parts: [usize; LEVELS],
    pub re: [Vec<f32>; LEVELS],
    pub im: [Vec<f32>; LEVELS],
}

fn channel(ir: &[Vec<f32>], c: usize) -> &[f32] {
    ir.get(c).map_or(&[][..], |v| &v[..v.len().min(MAX_TAPS)])
}

const BLOB_MAGIC: f32 = 1_329_877.0;
const BLOB_VERSION: f32 = 1.0;
const BLOB_HEAD: usize = 4 + LEVELS;

impl ConvKernel {
    /// From one or two channels of at most `MAX_TAPS` taps each (longer ones are cut there; a
    /// shorter right channel is padded with silence). Allocates and runs FFTs: off the audio thread.
    pub fn from_ir(ir: &[Vec<f32>]) -> Self {
        let chans = ir.len().clamp(1, 2);
        let ch = |c: usize| channel(ir, c);
        let taps = (0..chans).map(|c| ch(c).len()).max().unwrap_or(0).max(1);
        let mut head = vec![0.0_f32; chans * HEAD];
        for c in 0..chans {
            let h = ch(c);
            let n = h.len().min(HEAD);
            head[c * HEAD..c * HEAD + n].copy_from_slice(&h[..n]);
        }
        let mut parts = [0usize; LEVELS];
        let mut re: [Vec<f32>; LEVELS] = Default::default();
        let mut im: [Vec<f32>; LEVELS] = Default::default();
        for l in 0..LEVELS {
            let p = parts_for(l, taps);
            parts[l] = p;
            if p == 0 {
                continue;
            }
            let (s, m, nb) = (SIZES[l], 2 * SIZES[l], bins(l));
            let plan = Plan::new(m);
            let scale = 1.0 / m as f32;
            let (mut lre, mut lim) = (vec![0.0_f32; chans * p * nb], vec![0.0_f32; chans * p * nb]);
            let (mut wr, mut wi) = (vec![0.0_f32; m], vec![0.0_f32; m]);
            for c in 0..chans {
                let h = ch(c);
                for k in 0..p {
                    wr.fill(0.0);
                    wi.fill(0.0);
                    let a = OFFSETS[l] + k * s;
                    if a < h.len() {
                        let b = (a + s).min(h.len());
                        wr[..b - a].copy_from_slice(&h[a..b]);
                    }
                    plan.transform(&mut wr, &mut wi, false);
                    let at = (c * p + k) * nb;
                    for j in 0..nb {
                        lre[at + j] = wr[j] * scale;
                        lim[at + j] = wi[j] * scale;
                    }
                }
            }
            re[l] = lre;
            im[l] = lim;
        }
        Self {
            chans,
            taps,
            head,
            parts,
            re,
            im,
        }
    }

    /// Spectrum of partition `k` of level `l` for side `c` (a mono kernel serves both sides).
    #[inline(always)]
    pub fn spectrum(&self, l: usize, c: usize, k: usize) -> (&[f32], &[f32]) {
        let nb = bins(l);
        let at = ((c.min(self.chans - 1)) * self.parts[l] + k) * nb;
        (&self.re[l][at..at + nb], &self.im[l][at..at + nb])
    }

    #[inline(always)]
    pub fn head(&self, c: usize) -> &[f32] {
        let at = c.min(self.chans - 1) * HEAD;
        &self.head[at..at + HEAD]
    }

    /// Floats the kernel holds (4 bytes each).
    pub fn floats(&self) -> usize {
        self.head.len() + self.re.iter().chain(self.im.iter()).map(Vec::len).sum::<usize>()
    }

    /// Flat form for the trip from the page thread to the audio worklet.
    pub fn to_blob(&self) -> Vec<f32> {
        let mut out = Vec::with_capacity(BLOB_HEAD + self.floats());
        out.extend_from_slice(&[BLOB_MAGIC, BLOB_VERSION, self.chans as f32, self.taps as f32]);
        out.extend(self.parts.iter().map(|&p| p as f32));
        out.extend_from_slice(&self.head);
        for l in 0..LEVELS {
            out.extend_from_slice(&self.re[l]);
            out.extend_from_slice(&self.im[l]);
        }
        out
    }

    /// Reads `to_blob` output; None when the floats are not a kernel of this layout.
    pub fn from_blob(b: &[f32]) -> Option<Self> {
        if b.len() < BLOB_HEAD || b[0] != BLOB_MAGIC || b[1] != BLOB_VERSION {
            return None;
        }
        let chans = b[2] as usize;
        let taps = b[3] as usize;
        if !(1..=2).contains(&chans) || !(1..=MAX_TAPS).contains(&taps) {
            return None;
        }
        let mut parts = [0usize; LEVELS];
        for l in 0..LEVELS {
            parts[l] = b[4 + l] as usize;
            if parts[l] != parts_for(l, taps) {
                return None;
            }
        }
        let mut at = BLOB_HEAD;
        let mut take = |n: usize| -> Option<Vec<f32>> {
            let v = b.get(at..at + n)?.to_vec();
            at += n;
            Some(v)
        };
        let head = take(chans * HEAD)?;
        let mut re: [Vec<f32>; LEVELS] = Default::default();
        let mut im: [Vec<f32>; LEVELS] = Default::default();
        for l in 0..LEVELS {
            let n = chans * parts[l] * bins(l);
            re[l] = take(n)?;
            im[l] = take(n)?;
        }
        if at != b.len()
            || !head
                .iter()
                .chain(re.iter().flatten())
                .chain(im.iter().flatten())
                .all(|v| v.is_finite())
        {
            return None;
        }
        Some(Self {
            chans,
            taps,
            head,
            parts,
            re,
            im,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_tile_the_kernel_without_gaps() {
        assert_eq!(OFFSETS[0], HEAD);
        for l in 0..LEVELS - 1 {
            assert_eq!(OFFSETS[l] + PARTS_CAP[l] * SIZES[l], OFFSETS[l + 1], "level {l}");
        }
        assert_eq!(
            OFFSETS[LEVELS - 1] + PARTS_CAP[LEVELS - 1] * SIZES[LEVELS - 1],
            MAX_TAPS
        );
        for l in 1..LEVELS {
            assert_eq!(OFFSETS[l], 2 * SIZES[l], "level {l} has one period of slack");
            assert_eq!(SIZES[l] % HEAD, 0);
        }
        assert_eq!(128 % HEAD, 0);
        assert_eq!(parts_for(0, 32), 0);
        assert_eq!(parts_for(0, 33), 1);
        assert_eq!(parts_for(4, MAX_TAPS), 22);
        assert_eq!(parts_for(4, 10 * MAX_TAPS), 22);
    }

    #[test]
    fn blob_round_trip_is_exact_and_rejects_damage() {
        let ir: Vec<Vec<f32>> = (0..2)
            .map(|c| (0..3000).map(|i| ((i * 7 + c * 13) % 17) as f32 / 17.0 - 0.5).collect())
            .collect();
        let k = ConvKernel::from_ir(&ir);
        let blob = k.to_blob();
        assert_eq!(blob.len(), BLOB_HEAD + k.floats());
        let back = ConvKernel::from_blob(&blob).unwrap();
        assert_eq!((back.chans, back.taps, back.parts), (k.chans, k.taps, k.parts));
        assert_eq!(back.to_blob(), blob);
        assert!(ConvKernel::from_blob(&blob[..blob.len() - 1]).is_none());
        let mut bad = blob.clone();
        bad[0] = 0.0;
        assert!(ConvKernel::from_blob(&bad).is_none());
        let mut nan = blob;
        let last = nan.len() - 1;
        nan[last] = f32::NAN;
        assert!(ConvKernel::from_blob(&nan).is_none());
    }
}

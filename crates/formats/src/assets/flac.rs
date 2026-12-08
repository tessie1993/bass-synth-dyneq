//! FLAC decoding: STREAMINFO, then frames of constant, verbatim, fixed and LPC subframes with Rice
//! residuals and the four channel layouts. Damaged data ends the stream: what decoded before it is
//! kept and reported as cut. CRCs are not checked; every read is bounds-checked.

use super::audio::KEEP_CHANNELS;
use alloc::vec;
use alloc::vec::Vec;

const BAD: &str = "FLAC data is corrupt";
const UNSUPPORTED: &str = "Unsupported FLAC encoding";
const MAX_BLOCK: usize = 65_535;
const MAX_UNARY: u64 = 1 << 24;

pub struct Flac {
    pub rate: u32,
    pub channels: usize,
    pub data: Vec<Vec<f32>>,
    pub truncated: bool,
}

struct Bits<'a> {
    b: &'a [u8],
    pos: usize,
}

impl<'a> Bits<'a> {
    fn new(b: &'a [u8], byte: usize) -> Self {
        Bits { b, pos: byte * 8 }
    }

    fn bit(&mut self) -> Option<u64> {
        self.read(1)
    }

    /// Next `n` bits (n <= 48), most significant first.
    fn read(&mut self, n: u32) -> Option<u64> {
        let end = self.pos.checked_add(n as usize)?;
        if end > self.b.len() * 8 {
            return None;
        }
        let (mut v, mut left) = (0u64, n);
        while left > 0 {
            let byte = self.b[self.pos >> 3] as u64;
            let avail = 8 - (self.pos & 7) as u32;
            let take = avail.min(left);
            v = (v << take) | ((byte >> (avail - take)) & ((1u64 << take) - 1));
            self.pos += take as usize;
            left -= take;
        }
        Some(v)
    }

    /// Two's complement value of `n` bits (n <= 40).
    fn signed(&mut self, n: u32) -> Option<i64> {
        if n == 0 {
            return Some(0);
        }
        let v = self.read(n)? as i64;
        Some(if (v >> (n - 1)) & 1 == 1 { v - (1i64 << n) } else { v })
    }

    /// Zero bits before the next one bit.
    fn unary(&mut self) -> Option<u64> {
        let mut q = 0u64;
        loop {
            let byte = *self.b.get(self.pos >> 3)?;
            let off = self.pos & 7;
            let rest = byte << off;
            if rest == 0 {
                q += (8 - off) as u64;
                self.pos += 8 - off;
                if q > MAX_UNARY {
                    return None;
                }
                continue;
            }
            let lz = rest.leading_zeros() as usize;
            self.pos += lz + 1;
            return Some(q + lz as u64);
        }
    }

    fn align(&mut self) {
        self.pos = self.pos.div_ceil(8) * 8;
    }

    fn byte_pos(&self) -> usize {
        self.pos / 8
    }
}

struct Info {
    rate: u32,
    channels: usize,
    bps: u32,
}

fn stream_info(b: &[u8]) -> Result<(Info, usize), &'static str> {
    let mut pos = 4;
    let mut info = None;
    loop {
        let head = *b.get(pos).ok_or(BAD)?;
        let len = b
            .get(pos + 1..pos + 4)
            .map(|s| u32::from_be_bytes([0, s[0], s[1], s[2]]) as usize)
            .ok_or(BAD)?;
        let body = pos + 4;
        if head & 0x7f == 0 {
            let s = b.get(body..body + 34).ok_or(BAD)?;
            let mut r = Bits::new(s, 10);
            let rate = r.read(20).ok_or(BAD)? as u32;
            let channels = r.read(3).ok_or(BAD)? as usize + 1;
            let bps = r.read(5).ok_or(BAD)? as u32 + 1;
            if bps < 4 {
                return Err(UNSUPPORTED);
            }
            info = Some(Info { rate, channels, bps });
        }
        pos = body.checked_add(len).ok_or(BAD)?;
        if head & 0x80 != 0 {
            break;
        }
    }
    Ok((info.ok_or(BAD)?, pos))
}

fn residual(r: &mut Bits, order: usize, out: &mut [i64]) -> Option<()> {
    let bs = out.len();
    let (pbits, escape) = match r.read(2)? {
        0 => (4, 15),
        1 => (5, 31),
        _ => return None,
    };
    let porder = r.read(4)? as u32;
    let per = bs >> porder;
    if per << porder != bs || per < order {
        return None;
    }
    let mut i = order;
    for p in 0..1usize << porder {
        let n = if p == 0 { per - order } else { per };
        let k = r.read(pbits)? as u32;
        if k == escape {
            let bits = r.read(5)? as u32;
            for s in out[i..i + n].iter_mut() {
                *s = r.signed(bits)?;
            }
        } else {
            for s in out[i..i + n].iter_mut() {
                let v = (r.unary()? << k) | r.read(k)?;
                *s = ((v >> 1) as i64) ^ -((v & 1) as i64);
            }
        }
        i += n;
    }
    Some(())
}

fn subframe(r: &mut Bits, bps: u32, out: &mut [i64]) -> Option<()> {
    let bs = out.len();
    if r.bit()? != 0 {
        return None;
    }
    let kind = r.read(6)? as usize;
    let wasted = if r.bit()? == 1 { r.unary()? as u32 + 1 } else { 0 };
    if wasted >= bps {
        return None;
    }
    let bps = bps - wasted;
    match kind {
        0 => {
            let v = r.signed(bps)?;
            out.iter_mut().for_each(|s| *s = v);
        }
        1 => {
            for s in out.iter_mut() {
                *s = r.signed(bps)?;
            }
        }
        8..=12 => {
            let order = kind - 8;
            if order > bs {
                return None;
            }
            for s in out[..order].iter_mut() {
                *s = r.signed(bps)?;
            }
            residual(r, order, out)?;
            for i in order..bs {
                let p = match order {
                    0 => 0,
                    1 => out[i - 1],
                    2 => out[i - 1].wrapping_mul(2).wrapping_sub(out[i - 2]),
                    3 => out[i - 1]
                        .wrapping_sub(out[i - 2])
                        .wrapping_mul(3)
                        .wrapping_add(out[i - 3]),
                    _ => out[i - 1]
                        .wrapping_add(out[i - 3])
                        .wrapping_mul(4)
                        .wrapping_sub(out[i - 2].wrapping_mul(6))
                        .wrapping_sub(out[i - 4]),
                };
                out[i] = out[i].wrapping_add(p);
            }
        }
        32..=63 => {
            let order = kind - 31;
            if order > bs {
                return None;
            }
            for s in out[..order].iter_mut() {
                *s = r.signed(bps)?;
            }
            let prec = r.read(4)? as u32;
            if prec == 15 {
                return None;
            }
            let shift = r.signed(5)?;
            if shift < 0 {
                return None;
            }
            let mut coef = [0i64; 32];
            for c in coef[..order].iter_mut() {
                *c = r.signed(prec + 1)?;
            }
            residual(r, order, out)?;
            for i in order..bs {
                let sum = coef[..order]
                    .iter()
                    .enumerate()
                    .fold(0i64, |acc, (j, c)| acc.wrapping_add(c.wrapping_mul(out[i - 1 - j])));
                out[i] = out[i].wrapping_add(sum >> shift);
            }
        }
        _ => return None,
    }
    if wasted > 0 {
        out.iter_mut().for_each(|s| *s = s.wrapping_shl(wasted));
    }
    Some(())
}

/// One frame at byte `at` -> its channels (as integers) and the byte after it.
fn frame(b: &[u8], at: usize, info: &Info, chans: &mut Vec<Vec<i64>>) -> Option<(usize, u32)> {
    let mut r = Bits::new(b, at);
    if r.read(14)? != 0x3ffe {
        return None;
    }
    r.read(2)?;
    let bs_code = r.read(4)?;
    let rate_code = r.read(4)?;
    let layout = r.read(4)? as usize;
    let size_code = r.read(3)?;
    r.read(1)?;
    let first = r.read(8)? as u8;
    let extra = match first.leading_ones() {
        0 => 0,
        n @ 2..=7 => n - 1,
        _ => return None,
    };
    r.read(8 * extra as u32)?;
    let bs = match bs_code {
        1 => 192,
        2..=5 => 576 << (bs_code - 2),
        6 => r.read(8)? as usize + 1,
        7 => r.read(16)? as usize + 1,
        8..=15 => 256 << (bs_code - 8),
        _ => return None,
    };
    match rate_code {
        12 => {
            r.read(8)?;
        }
        13 | 14 => {
            r.read(16)?;
        }
        15 => return None,
        _ => {}
    }
    r.read(8)?;
    let bps = match size_code {
        0 => info.bps,
        1 => 8,
        2 => 12,
        4 => 16,
        5 => 20,
        6 => 24,
        7 => 32,
        _ => return None,
    };
    let nch = match layout {
        0..=7 => layout + 1,
        8..=10 => 2,
        _ => return None,
    };
    if bs > MAX_BLOCK || nch != info.channels {
        return None;
    }
    chans.resize(nch, Vec::new());
    for (c, ch) in chans.iter_mut().enumerate() {
        let side = matches!((layout, c), (8, 1) | (9, 0) | (10, 1));
        ch.clear();
        ch.resize(bs, 0);
        subframe(&mut r, bps + u32::from(side), ch)?;
    }
    if nch == 2 {
        let (a, rest) = chans.split_at_mut(1);
        let (a, s) = (&mut a[0], &mut rest[0]);
        for i in 0..bs {
            let (x, y) = (a[i], s[i]);
            let (l, rr) = match layout {
                8 => (x, x.wrapping_sub(y)),
                9 => (x.wrapping_add(y), y),
                10 => {
                    let mid = x.wrapping_shl(1) | (y & 1);
                    (mid.wrapping_add(y) >> 1, mid.wrapping_sub(y) >> 1)
                }
                _ => (x, y),
            };
            a[i] = l;
            s[i] = rr;
        }
    }
    r.align();
    r.read(16)?;
    Some((r.byte_pos(), bps))
}

/// FLAC bytes -> the first `KEEP_CHANNELS` channels, at most `max` frames.
pub fn decode(b: &[u8], max: usize) -> Result<Flac, &'static str> {
    if !b.starts_with(b"fLaC") {
        return Err(BAD);
    }
    let (info, mut at) = stream_info(b)?;
    if info.channels == 0 || info.channels > 8 {
        return Err(UNSUPPORTED);
    }
    let keep = info.channels.min(KEEP_CHANNELS);
    let mut data: Vec<Vec<f32>> = vec![Vec::new(); keep];
    let mut chans: Vec<Vec<i64>> = Vec::new();
    let mut truncated = false;
    while at < b.len() {
        let Some((next, bps)) = frame(b, at, &info, &mut chans) else {
            truncated = !data[0].is_empty();
            break;
        };
        at = next;
        let scale = 1.0 / (1u64 << (bps.clamp(1, 33) - 1)) as f64;
        let room = max - data[0].len();
        for (d, c) in data.iter_mut().zip(&chans) {
            d.extend(
                c.iter()
                    .take(room)
                    .map(|&v| ((v as f64 * scale) as f32).clamp(-8.0, 8.0)),
            );
        }
        if data[0].len() >= max {
            truncated = at < b.len();
            break;
        }
    }
    if data[0].is_empty() {
        return Err(BAD);
    }
    Ok(Flac {
        rate: info.rate,
        channels: info.channels,
        data,
        truncated,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// MSB-first bit writer for building test streams.
    pub(crate) struct Writer {
        pub out: Vec<u8>,
        acc: u64,
        n: u32,
    }

    impl Writer {
        pub fn new() -> Self {
            Writer {
                out: Vec::new(),
                acc: 0,
                n: 0,
            }
        }

        pub fn put(&mut self, v: u64, bits: u32) {
            for i in (0..bits).rev() {
                self.acc = (self.acc << 1) | ((v >> i) & 1);
                self.n += 1;
                if self.n == 8 {
                    self.out.push(self.acc as u8);
                    self.acc = 0;
                    self.n = 0;
                }
            }
        }

        pub fn signed(&mut self, v: i64, bits: u32) {
            self.put((v as u64) & ((1u64 << bits) - 1), bits);
        }

        pub fn align(&mut self) {
            while self.n != 0 {
                self.put(0, 1);
            }
        }
    }

    fn rice(w: &mut Writer, v: i64, k: u32) {
        let u = if v >= 0 {
            (v as u64) << 1
        } else {
            ((-v as u64) << 1) - 1
        };
        for _ in 0..(u >> k) {
            w.put(0, 1);
        }
        w.put(1, 1);
        w.put(u & ((1 << k) - 1), k);
    }

    /// 16-bit stream: one frame per block; channel 0 as a FIXED order-2 subframe, channel 1 (if any)
    /// as VERBATIM, stored left/side when `side`.
    pub(crate) fn flac_bytes(chans: &[Vec<i64>], rate: u32, block: usize, side: bool) -> Vec<u8> {
        let nch = chans.len();
        let total = chans[0].len();
        let mut w = Writer::new();
        w.out.extend_from_slice(b"fLaC");
        w.put(0x80, 8);
        w.put(34, 24);
        w.put(block as u64, 16);
        w.put(block as u64, 16);
        w.put(0, 24);
        w.put(0, 24);
        w.put(rate as u64, 20);
        w.put(nch as u64 - 1, 3);
        w.put(15, 5);
        w.put(total as u64, 36);
        w.put(0, 64);
        w.put(0, 64);
        for (fi, start) in (0..total).step_by(block).enumerate() {
            let n = block.min(total - start);
            w.put(0x3ffe, 14);
            w.put(0, 2);
            w.put(7, 4);
            w.put(0, 4);
            w.put(if side { 8 } else { nch as u64 - 1 }, 4);
            w.put(4, 3);
            w.put(0, 1);
            w.put(fi as u64 & 0x7f, 8);
            w.put(n as u64 - 1, 16);
            w.put(0, 8);
            for c in 0..nch {
                let s: Vec<i64> = if side && c == 1 {
                    (0..n).map(|i| chans[0][start + i] - chans[1][start + i]).collect()
                } else {
                    chans[c][start..start + n].to_vec()
                };
                let bps = if side && c == 1 { 17 } else { 16 };
                if c == 0 && n >= 2 {
                    w.put(0, 1);
                    w.put(8 + 2, 6);
                    w.put(0, 1);
                    w.signed(s[0], bps);
                    w.signed(s[1], bps);
                    w.put(0, 2);
                    w.put(0, 4);
                    w.put(4, 4);
                    for i in 2..n {
                        rice(&mut w, s[i] - (2 * s[i - 1] - s[i - 2]), 4);
                    }
                } else {
                    w.put(0, 1);
                    w.put(1, 6);
                    w.put(0, 1);
                    for &v in &s {
                        w.signed(v, bps);
                    }
                }
            }
            w.align();
            w.put(0, 16);
        }
        w.out
    }

    fn tone(n: usize, f: f64, amp: f64) -> Vec<i64> {
        (0..n)
            .map(|i| (amp * (core::f64::consts::TAU * f * i as f64).sin()).round() as i64)
            .collect()
    }

    #[test]
    fn decodes_fixed_and_verbatim_frames_with_side_channel() {
        let l = tone(1000, 0.01, 20000.0);
        let r = tone(1000, 0.013, 9000.0);
        for side in [false, true] {
            let f = decode(&flac_bytes(&[l.clone(), r.clone()], 44_100, 256, side), usize::MAX).unwrap();
            assert_eq!(f.rate, 44_100);
            assert_eq!(f.channels, 2);
            assert!(!f.truncated);
            for (c, src) in [&l, &r].into_iter().enumerate() {
                assert_eq!(f.data[c].len(), 1000);
                for (a, b) in f.data[c].iter().zip(src) {
                    assert_eq!(*a, *b as f32 / 32768.0);
                }
            }
        }
    }

    #[test]
    fn frame_cap_and_damage_keep_what_decoded() {
        let l = tone(1000, 0.02, 10000.0);
        let bytes = flac_bytes(&[l.clone()], 48_000, 256, false);
        let f = decode(&bytes, 300).unwrap();
        assert_eq!(f.data[0].len(), 300);
        assert!(f.truncated);
        let cut = decode(&bytes[..bytes.len() - 40], usize::MAX).unwrap();
        assert!(cut.truncated);
        assert_eq!(cut.data[0].len(), 768);
        for n in 0..bytes.len() {
            let _ = decode(&bytes[..n], usize::MAX);
        }
        let mut junk = bytes.clone();
        for i in (46..junk.len()).step_by(7) {
            junk[i] ^= 0x5a;
        }
        let _ = decode(&junk, usize::MAX);
        assert_eq!(decode(b"fLaC", 10).err(), Some(BAD));
    }
}

//! PNG images in (8- or 16-bit grey, grey + alpha, RGB, RGBA, 8-bit palette; not interlaced) and
//! out as one luminance byte per pixel, rows top to bottom.

use alloc::vec;
use alloc::vec::Vec;
use miniz_oxide::inflate::decompress_to_vec_zlib_with_limit;

pub const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
pub const MAX_SIDE: usize = 8192;
pub const MAX_PIXELS: usize = 1 << 22;

const BAD: &str = "PNG image is corrupt";
const UNSUPPORTED: &str = "Unsupported PNG image (use an 8-bit, non-interlaced PNG)";

pub struct Image {
    pub width: usize,
    pub height: usize,
    /// width * height luminance values, row by row.
    pub luma: Vec<u8>,
}

impl Image {
    pub fn at(&self, x: usize, y: usize) -> u8 {
        self.luma[y * self.width + x]
    }
}

fn be32(b: &[u8], o: usize) -> usize {
    b.get(o..o + 4)
        .map_or(0, |s| u32::from_be_bytes([s[0], s[1], s[2], s[3]]) as usize)
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let p = a as i16 + b as i16 - c as i16;
    let (pa, pb, pc) = ((p - a as i16).abs(), (p - b as i16).abs(), (p - c as i16).abs());
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

fn luma(r: u8, g: u8, b: u8) -> u8 {
    ((299 * r as u32 + 587 * g as u32 + 114 * b as u32 + 500) / 1000) as u8
}

pub fn decode(b: &[u8]) -> Result<Image, &'static str> {
    if !b.starts_with(&SIGNATURE) {
        return Err(BAD);
    }
    let mut pos = 8;
    let mut head: Option<(usize, usize, u8, u8)> = None;
    let mut palette: Vec<u8> = Vec::new();
    let mut idat: Vec<u8> = Vec::new();
    while pos + 8 <= b.len() {
        let len = be32(b, pos);
        let kind = &b[pos + 4..pos + 8];
        let body = pos + 8;
        let end = body.checked_add(len).filter(|e| *e <= b.len()).ok_or(BAD)?;
        let data = &b[body..end];
        match kind {
            b"IHDR" => {
                if data.len() < 13 {
                    return Err(BAD);
                }
                let (w, h) = (be32(data, 0), be32(data, 4));
                let (depth, color, interlace) = (data[8], data[9], data[12]);
                if w == 0 || h == 0 {
                    return Err(BAD);
                }
                if w > MAX_SIDE || h > MAX_SIDE || w * h > MAX_PIXELS {
                    return Err("PNG image is too large");
                }
                let ok_depth = match color {
                    3 => depth == 8,
                    0 | 2 | 4 | 6 => depth == 8 || depth == 16,
                    _ => false,
                };
                if !ok_depth || interlace != 0 || data[10] != 0 || data[11] != 0 {
                    return Err(UNSUPPORTED);
                }
                head = Some((w, h, depth, color));
            }
            b"PLTE" => palette = data.to_vec(),
            b"IDAT" => idat.extend_from_slice(data),
            b"IEND" => break,
            _ => {}
        }
        pos = end + 4;
    }
    let (w, h, depth, color) = head.ok_or(BAD)?;
    let channels = match color {
        0 | 3 => 1,
        4 => 2,
        2 => 3,
        _ => 4,
    };
    let bpp = channels * depth as usize / 8;
    let stride = w * bpp;
    let expected = h * (stride + 1);
    let raw = decompress_to_vec_zlib_with_limit(&idat, expected).map_err(|_| BAD)?;
    if raw.len() < expected {
        return Err(BAD);
    }
    let mut prev = vec![0u8; stride];
    let mut row = vec![0u8; stride];
    let mut out = Vec::with_capacity(w * h);
    for y in 0..h {
        let line = &raw[y * (stride + 1)..(y + 1) * (stride + 1)];
        let filter = line[0];
        row.copy_from_slice(&line[1..]);
        for i in 0..stride {
            let a = if i >= bpp { row[i - bpp] } else { 0 };
            let up = prev[i];
            let c = if i >= bpp { prev[i - bpp] } else { 0 };
            let pred = match filter {
                0 => 0,
                1 => a,
                2 => up,
                3 => ((a as u16 + up as u16) / 2) as u8,
                4 => paeth(a, up, c),
                _ => return Err(BAD),
            };
            row[i] = row[i].wrapping_add(pred);
        }
        let sample = |px: &[u8], k: usize| px[k * depth as usize / 8];
        for px in row.chunks_exact(bpp) {
            let v = match color {
                0 | 4 => sample(px, 0),
                3 => {
                    let i = px[0] as usize * 3;
                    match palette.get(i..i + 3) {
                        Some(p) => luma(p[0], p[1], p[2]),
                        None => 0,
                    }
                }
                _ => luma(sample(px, 0), sample(px, 1), sample(px, 2)),
            };
            out.push(v);
        }
        core::mem::swap(&mut prev, &mut row);
    }
    Ok(Image {
        width: w,
        height: h,
        luma: out,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use miniz_oxide::deflate::compress_to_vec_zlib;

    fn chunk(out: &mut Vec<u8>, kind: &[u8], data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        out.extend_from_slice(kind);
        out.extend_from_slice(data);
        out.extend_from_slice(&[0, 0, 0, 0]);
    }

    /// Grey 8-bit PNG; each row stored with `filter` (rows pre-filtered here with Sub when 1, Up when 2).
    pub(crate) fn grey_png(w: usize, h: usize, px: &dyn Fn(usize, usize) -> u8, filter: u8) -> Vec<u8> {
        let mut raw = Vec::new();
        for y in 0..h {
            raw.push(filter);
            for x in 0..w {
                let v = px(x, y);
                let pred = match filter {
                    1 if x > 0 => px(x - 1, y),
                    2 if y > 0 => px(x, y - 1),
                    _ => 0,
                };
                raw.push(v.wrapping_sub(pred));
            }
        }
        let mut out = SIGNATURE.to_vec();
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&(w as u32).to_be_bytes());
        ihdr.extend_from_slice(&(h as u32).to_be_bytes());
        ihdr.extend_from_slice(&[8, 0, 0, 0, 0]);
        chunk(&mut out, b"IHDR", &ihdr);
        chunk(&mut out, b"IDAT", &compress_to_vec_zlib(&raw, 6));
        chunk(&mut out, b"IEND", &[]);
        out
    }

    #[test]
    fn grey_rows_unfilter() {
        let px = |x: usize, y: usize| (x * 37 + y * 11) as u8;
        for filter in 0..3 {
            let img = decode(&grey_png(5, 4, &px, filter)).unwrap();
            assert_eq!((img.width, img.height), (5, 4));
            for y in 0..4 {
                for x in 0..5 {
                    assert_eq!(img.at(x, y), px(x, y));
                }
            }
        }
    }

    #[test]
    fn paeth_and_luma() {
        assert_eq!(paeth(10, 20, 15), 15);
        assert_eq!(paeth(10, 10, 10), 10);
        assert_eq!(luma(255, 255, 255), 255);
        assert_eq!(luma(0, 0, 0), 0);
    }

    #[test]
    fn hostile_images_fail_cleanly() {
        let good = grey_png(4, 4, &|x: usize, y: usize| (x + y) as u8, 0);
        for n in 0..good.len() {
            let _ = decode(&good[..n]);
        }
        let mut wide = good.clone();
        wide[16..20].copy_from_slice(&100_000u32.to_be_bytes());
        assert!(decode(&wide).is_err());
        let mut laced = good.clone();
        laced[28] = 1;
        assert_eq!(decode(&laced).err(), Some(UNSUPPORTED));
        let mut long = good;
        long[33..37].copy_from_slice(&u32::MAX.to_be_bytes());
        assert_eq!(decode(&long).err(), Some(BAD));
    }
}

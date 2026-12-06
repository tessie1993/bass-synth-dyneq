//! Deflate / zlib streams from untrusted input: output capped, the bytes consumed returned so streams
//! stored back to back can be read one after the other.

use alloc::vec;
use alloc::vec::Vec;
use miniz_oxide::inflate::core::inflate_flags::{
    TINFL_FLAG_COMPUTE_ADLER32, TINFL_FLAG_PARSE_ZLIB_HEADER, TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF,
};
use miniz_oxide::inflate::core::{decompress, DecompressorOxide};
use miniz_oxide::inflate::TINFLStatus;

/// One stream starting at `input[0]` -> (data, bytes consumed).
pub fn inflate(input: &[u8], zlib: bool, max_out: usize) -> Result<(Vec<u8>, usize), &'static str> {
    if zlib {
        check_zlib_header(input)?;
    }
    let mut flags = TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF;
    if zlib {
        flags |= TINFL_FLAG_PARSE_ZLIB_HEADER | TINFL_FLAG_COMPUTE_ADLER32;
    }
    let mut r = DecompressorOxide::new();
    let mut out = vec![0u8; input.len().saturating_mul(4).max(1024).min(max_out.max(1))];
    let (mut in_pos, mut out_pos) = (0, 0);
    loop {
        let (status, read, written) = decompress(&mut r, &input[in_pos..], &mut out, out_pos, flags);
        in_pos += read;
        out_pos += written;
        match status {
            TINFLStatus::Done => {
                out.truncate(out_pos);
                return Ok((out, in_pos));
            }
            TINFLStatus::HasMoreOutput => {
                if out.len() >= max_out {
                    return Err("decompressed data is too large");
                }
                let grow = out.len().saturating_mul(2).min(max_out);
                out.resize(grow, 0);
            }
            TINFLStatus::Adler32Mismatch => return Err("zlib checksum mismatch"),
            TINFLStatus::FailedCannotMakeProgress | TINFLStatus::NeedsMoreInput => {
                return Err("compressed data is truncated")
            }
            _ => return Err("compressed data is corrupt"),
        }
    }
}

fn check_zlib_header(b: &[u8]) -> Result<(), &'static str> {
    let (cmf, flg) = match b {
        [c, f, ..] => (*c as u32, *f as u32),
        _ => return Err("zlib header missing"),
    };
    if cmf & 15 != 8 || cmf >> 4 > 7 || ((cmf << 8) | flg) % 31 != 0 {
        return Err("not zlib data");
    }
    if flg & 32 != 0 {
        return Err("zlib dictionary not supported");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use miniz_oxide::deflate::{compress_to_vec, compress_to_vec_zlib};

    #[test]
    fn reads_back_to_back_zlib_streams() {
        let a: Vec<u8> = (0..5000u32).map(|i| (i * 7 % 251) as u8).collect();
        let b = b"second stream".to_vec();
        let mut buf = compress_to_vec_zlib(&a, 6);
        let first = buf.len();
        buf.extend(compress_to_vec_zlib(&b, 6));
        let (out, end) = inflate(&buf, true, 1 << 20).unwrap();
        assert_eq!((out, end), (a, first));
        assert_eq!(inflate(&buf[end..], true, 1 << 20).unwrap().0, b);
    }

    #[test]
    fn raw_deflate_and_limits() {
        let a = vec![42u8; 100_000];
        let raw = compress_to_vec(&a, 6);
        assert_eq!(inflate(&raw, false, 1 << 20).unwrap().0, a);
        assert_eq!(inflate(&raw, false, 1000), Err("decompressed data is too large"));
    }

    #[test]
    fn rejects_malformed_streams() {
        let z = compress_to_vec_zlib(b"hello hello hello", 6);
        assert_eq!(
            inflate(&z[..z.len() - 6], true, 1 << 20),
            Err("compressed data is truncated")
        );
        let mut bad = z.clone();
        let n = bad.len();
        bad[n - 1] ^= 1;
        assert_eq!(inflate(&bad, true, 1 << 20), Err("zlib checksum mismatch"));
        assert_eq!(inflate(b"\x00\x01", true, 10), Err("not zlib data"));
        assert_eq!(inflate(b"\x78", true, 10), Err("zlib header missing"));
        assert_eq!(inflate(b"\x78\xbb", true, 10), Err("zlib dictionary not supported"));
        assert!(inflate(&[0xff; 64], false, 1 << 20).is_err());
    }
}

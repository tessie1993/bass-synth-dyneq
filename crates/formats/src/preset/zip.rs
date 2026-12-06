//! Zip archives: the central directory, then one entry at a time (stored or deflate).

use super::inflate::inflate;
use alloc::string::String;
use alloc::vec::Vec;

const EOCD: &[u8] = b"PK\x05\x06";
const CENTRAL: &[u8] = b"PK\x01\x02";
const LOCAL: &[u8] = b"PK\x03\x04";
pub const MAX_ENTRIES: usize = 65_535;

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub path: String,
    method: u16,
    flags: u16,
    packed: usize,
    size: usize,
    local: usize,
}

pub fn is_zip(b: &[u8]) -> bool {
    b.starts_with(LOCAL) || b.starts_with(EOCD)
}

fn u16_at(b: &[u8], o: usize) -> Option<usize> {
    b.get(o..o + 2).map(|s| u16::from_le_bytes([s[0], s[1]]) as usize)
}

fn u32_at(b: &[u8], o: usize) -> Option<usize> {
    b.get(o..o + 4)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]) as usize)
}

fn find_eocd(b: &[u8]) -> Option<usize> {
    let lo = b.len().saturating_sub(22 + 65_535);
    (lo..=b.len().checked_sub(22)?).rev().find(|&i| &b[i..i + 4] == EOCD)
}

/// File entries of the archive (directories left out).
pub fn entries(b: &[u8]) -> Result<Vec<Entry>, &'static str> {
    let e = find_eocd(b).ok_or("zip archive has no directory")?;
    let count = u16_at(b, e + 10).ok_or("zip directory is truncated")?;
    let mut p = u32_at(b, e + 16).ok_or("zip directory is truncated")?;
    if count == 0xffff || p == 0xffff_ffff {
        return Err("zip64 archives are not supported");
    }
    let mut out = Vec::new();
    for _ in 0..count.min(MAX_ENTRIES) {
        if b.get(p..p + 4) != Some(CENTRAL) {
            return Err("zip directory is corrupt");
        }
        let field = |o: usize| u16_at(b, p + o).ok_or("zip directory is truncated");
        let (flags, method, name_len) = (field(8)?, field(10)?, field(28)?);
        let skip = name_len + field(30)? + field(32)?;
        let packed = u32_at(b, p + 20).ok_or("zip directory is truncated")?;
        let size = u32_at(b, p + 24).ok_or("zip directory is truncated")?;
        let local = u32_at(b, p + 42).ok_or("zip directory is truncated")?;
        let name = b.get(p + 46..p + 46 + name_len).ok_or("zip directory is truncated")?;
        let path = String::from_utf8_lossy(name).replace('\\', "/");
        p += 46 + skip;
        if path.ends_with('/') {
            continue;
        }
        out.push(Entry {
            path,
            method: method as u16,
            flags: flags as u16,
            packed,
            size,
            local,
        });
    }
    Ok(out)
}

/// Uncompressed bytes of one entry, at most `max` long.
pub fn read(b: &[u8], e: &Entry, max: usize) -> Result<Vec<u8>, &'static str> {
    if e.flags & 1 != 0 {
        return Err("encrypted zip entries are not supported");
    }
    if e.size > max || e.packed == 0xffff_ffff {
        return Err("zip entry is too large");
    }
    if b.get(e.local..e.local + 4) != Some(LOCAL) {
        return Err("zip entry is corrupt");
    }
    let skip = u16_at(b, e.local + 26)
        .zip(u16_at(b, e.local + 28))
        .ok_or("zip entry is truncated")?;
    let start = e.local + 30 + skip.0 + skip.1;
    let data = start
        .checked_add(e.packed)
        .and_then(|end| b.get(start..end))
        .ok_or("zip entry is truncated")?;
    let out = match e.method {
        0 => data.to_vec(),
        8 => inflate(data, false, e.size.max(1))?.0,
        _ => return Err("zip compression method is not supported"),
    };
    if out.len() != e.size {
        return Err("zip entry is corrupt (size)");
    }
    Ok(out)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use alloc::vec;
    use miniz_oxide::deflate::compress_to_vec;

    fn crc32(data: &[u8]) -> u32 {
        let mut c = !0u32;
        for &b in data {
            c ^= b as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { (c >> 1) ^ 0xedb8_8320 } else { c >> 1 };
            }
        }
        !c
    }

    /// Minimal zip writer for tests: (path, data, deflate?).
    pub fn build(files: &[(&str, &[u8], bool)]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut dir = Vec::new();
        for &(path, data, deflate) in files {
            let packed = if deflate {
                compress_to_vec(data, 6)
            } else {
                data.to_vec()
            };
            let local = out.len() as u32;
            let head = |sig: &[u8], v: &mut Vec<u8>| {
                v.extend_from_slice(sig);
                if sig == CENTRAL {
                    v.extend_from_slice(&20u16.to_le_bytes());
                }
                v.extend_from_slice(&20u16.to_le_bytes());
                v.extend_from_slice(&0x800u16.to_le_bytes());
                v.extend_from_slice(&(if deflate { 8u16 } else { 0 }).to_le_bytes());
                v.extend_from_slice(&[0; 4]);
                v.extend_from_slice(&crc32(data).to_le_bytes());
                v.extend_from_slice(&(packed.len() as u32).to_le_bytes());
                v.extend_from_slice(&(data.len() as u32).to_le_bytes());
                v.extend_from_slice(&(path.len() as u16).to_le_bytes());
                v.extend_from_slice(&0u16.to_le_bytes());
            };
            head(LOCAL, &mut out);
            out.extend_from_slice(path.as_bytes());
            out.extend_from_slice(&packed);
            head(CENTRAL, &mut dir);
            dir.extend_from_slice(&[0; 10]);
            dir.extend_from_slice(&local.to_le_bytes());
            dir.extend_from_slice(path.as_bytes());
        }
        let at = out.len() as u32;
        out.extend_from_slice(&dir);
        out.extend_from_slice(EOCD);
        out.extend_from_slice(&[0; 4]);
        let n = (files.len() as u16).to_le_bytes();
        out.extend_from_slice(&n);
        out.extend_from_slice(&n);
        out.extend_from_slice(&(dir.len() as u32).to_le_bytes());
        out.extend_from_slice(&at.to_le_bytes());
        out.extend_from_slice(&[0; 2]);
        out
    }

    #[test]
    fn lists_and_reads_stored_and_deflated_entries() {
        let big = vec![7u8; 4000];
        let z = build(&[
            ("Presets/Bass/A.SerumPreset", b"abc", false),
            ("dir/", b"", false),
            ("B.fxp", &big, true),
        ]);
        assert!(is_zip(&z));
        let list = entries(&z).unwrap();
        assert_eq!(
            list.iter().map(|e| e.path.as_str()).collect::<Vec<_>>(),
            ["Presets/Bass/A.SerumPreset", "B.fxp"]
        );
        assert_eq!(read(&z, &list[0], 100).unwrap(), b"abc");
        assert_eq!(read(&z, &list[1], 1 << 20).unwrap(), big);
        assert_eq!(read(&z, &list[1], 100), Err("zip entry is too large"));
    }

    #[test]
    fn rejects_damaged_archives() {
        let z = build(&[("a", b"hello", false)]);
        assert!(entries(&z[..z.len() - 3]).is_err());
        assert!(entries(b"PK\x03\x04 not really").is_err());
        let list = entries(&z).unwrap();
        let mut cut = z.clone();
        cut[0] = b'X';
        assert_eq!(read(&cut, &list[0], 100), Err("zip entry is corrupt"));
        for n in 0..z.len() {
            for e in entries(&z[..n]).unwrap_or_default() {
                let _ = read(&z[..n], &e, 100);
            }
        }
    }
}

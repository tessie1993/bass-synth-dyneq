//! Storage text of the wavetables embedded in an imported preset:
//! `[{"osc":0,"d":"<base64 of little-endian int16 samples>"}, ...]`. The host stores the text as is.

use alloc::string::String;
use alloc::vec::Vec;

/// Most tables a text carries (one per oscillator).
pub const MAX_TABLES: usize = 3;

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub(crate) fn quantize(x: f32) -> i16 {
    let t = f64::from(x.clamp(-1.0, 1.0)) * 32767.0 + 0.5;
    let mut q = t as i32;
    if f64::from(q) > t {
        q -= 1;
    }
    q as i16
}

pub(crate) fn push_base64(out: &mut String, bytes: impl Iterator<Item = u8>) {
    let mut acc = 0u32;
    let mut n = 0;
    for b in bytes {
        acc = (acc << 8) | u32::from(b);
        n += 1;
        if n == 3 {
            for shift in [18, 12, 6, 0] {
                out.push(B64[(acc >> shift) as usize & 63] as char);
            }
            acc = 0;
            n = 0;
        }
    }
    if n > 0 {
        acc <<= 8 * (3 - n);
        for (i, shift) in [18, 12, 6, 0].into_iter().enumerate() {
            out.push(if i <= n {
                B64[(acc >> shift) as usize & 63] as char
            } else {
                '='
            });
        }
    }
}

pub(crate) fn base64_bytes(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let mut acc = 0u32;
    let mut bits = 0;
    let mut ended = false;
    for c in text.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => {
                ended = true;
                continue;
            }
            b' ' | b'\t' | b'\n' | b'\r' | 0x0c => continue,
            _ => return None,
        };
        if ended {
            return None;
        }
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

/// Text for `tables` (oscillator index, samples); empty when there is nothing to store.
pub fn pack(tables: &[(usize, &[f32])]) -> String {
    let mut s = String::new();
    if tables.is_empty() {
        return s;
    }
    s.push('[');
    for (i, (osc, pcm)) in tables.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s.push_str("{\"osc\":");
        s.push_str(&alloc::format!("{}", osc));
        s.push_str(",\"d\":\"");
        push_base64(&mut s, pcm.iter().flat_map(|&x| quantize(x).to_le_bytes()));
        s.push_str("\"}");
    }
    s.push(']');
    s
}

fn member<'a>(obj: &'a str, key: &str) -> Option<&'a str> {
    let mut rest = obj;
    loop {
        let at = rest.find(key)?;
        let after = rest[at + key.len()..].trim_start();
        if let Some(v) = after.strip_prefix(':') {
            return Some(v.trim_start());
        }
        rest = &rest[at + key.len()..];
    }
}

fn osc_of(obj: &str) -> usize {
    let Some(v) = member(obj, "\"osc\"") else {
        return 0;
    };
    let neg = v.starts_with('-');
    let digits: String = v
        .trim_start_matches('-')
        .chars()
        .take_while(char::is_ascii_digit)
        .take(9)
        .collect();
    if neg {
        return 0;
    }
    digits.parse::<usize>().unwrap_or(0).min(MAX_TABLES - 1)
}

/// Tables of a stored text: the first `MAX_TABLES` entries, those of exactly `table_len` samples.
/// Text that is not a table list, or carries damaged data, gives nothing.
pub fn unpack(text: &str, table_len: usize) -> Vec<(usize, Vec<f32>)> {
    let mut out = Vec::new();
    let body = text.trim();
    let Some(body) = body.strip_prefix('[').and_then(|b| b.strip_suffix(']')) else {
        return out;
    };
    let mut rest = body;
    for _ in 0..MAX_TABLES {
        let Some(open) = rest.find('{') else { break };
        let Some(close) = rest[open..].find('}') else {
            return Vec::new();
        };
        let obj = &rest[open + 1..open + close];
        rest = &rest[open + close + 1..];
        let data = member(obj, "\"d\"")
            .and_then(|v| v.strip_prefix('"'))
            .and_then(|v| v.split('"').next())
            .unwrap_or("");
        let Some(bytes) = base64_bytes(data) else {
            return Vec::new();
        };
        if bytes.len() != table_len * 2 {
            continue;
        }
        let pcm = bytes
            .chunks_exact(2)
            .map(|b| (f64::from(i16::from_le_bytes([b[0], b[1]])) / 32767.0) as f32)
            .collect();
        out.push((osc_of(obj), pcm));
    }
    out
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use alloc::vec;
    use std::format;

    fn table(len: usize, seed: f32) -> Vec<f32> {
        (0..len).map(|i| ((i as f32) * 0.37 + seed).sin() * 0.9).collect()
    }

    #[test]
    fn text_matches_the_format_already_in_storage() {
        let pcm = [0.0f32, 1.0, -1.0, 0.5, -0.5, 2.0, -3.0];
        let text = pack(&[(1, &pcm)]);
        // int16 LE: 0, 32767, -32767, 16384 (16383.5 rounds up), -16383 (-16383.5 rounds up), 32767, -32767
        assert_eq!(text, "[{\"osc\":1,\"d\":\"AAD/fwGAAEABwP9/AYA=\"}]");
        assert_eq!(pack(&[]), "");
        let two = pack(&[(0, &pcm[..3]), (2, &pcm[..1])]);
        assert_eq!(two, "[{\"osc\":0,\"d\":\"AAD/fwGA\"},{\"osc\":2,\"d\":\"AAA=\"}]");
    }

    #[test]
    fn round_trip_keeps_every_sample_within_one_step() {
        let len = 16 * 1024;
        let (a, b) = (table(len, 0.0), table(len, 2.0));
        let text = pack(&[(0, &a), (2, &b)]);
        let back = unpack(&text, len);
        assert_eq!(back.len(), 2);
        assert_eq!((back[0].0, back[1].0), (0, 2));
        for (src, got) in [(&a, &back[0].1), (&b, &back[1].1)] {
            assert_eq!(got.len(), len);
            let near = |(x, y): (&f32, &f32)| (x - y).abs() <= 0.5 / 32767.0 + 1e-6;
            assert!(src.iter().zip(got.iter()).all(near));
        }
        assert_eq!(pack(&[(0, &back[0].1), (2, &back[1].1)]), text);
    }

    #[test]
    fn table_length_comes_from_the_caller() {
        let text = pack(&[(0, &table(2048, 0.0)), (1, &table(512, 0.0))]);
        assert_eq!(unpack(&text, 2048).len(), 1);
        assert_eq!(unpack(&text, 512)[0].0, 1);
        assert!(unpack(&text, 16 * 1024).is_empty());
    }

    #[test]
    fn only_the_first_three_entries_are_read_and_the_oscillator_is_clamped() {
        let t = table(8, 0.0);
        let short = table(4, 0.0);
        let text = pack(&[(0, &short), (1, &t), (7, &t), (2, &t)]);
        let back = unpack(&text, 8);
        assert_eq!(back.iter().map(|x| x.0).collect::<Vec<_>>(), vec![1, 2]);
        let d = &pack(&[(0, &t)])[15..];
        let d = &d[..d.len() - 1];
        let loose = format!("[ {{ \"d\" : \"{d}, {{\"osc\": -4, \"d\":\"{d}, {{\"osc\":1.9,\"d\":\"{d} ]\n");
        let back = unpack(&loose, 8);
        assert_eq!(back.iter().map(|x| x.0).collect::<Vec<_>>(), vec![0, 0, 1]);
    }

    #[test]
    fn damaged_text_gives_no_tables() {
        let t = table(8, 0.0);
        let good = pack(&[(0, &t)]);
        assert_eq!(unpack(&good, 8).len(), 1);
        for bad in [
            "",
            "null",
            "{\"osc\":0}",
            "[",
            "[{\"osc\":0,\"d\":\"***\"}]",
            &good[..good.len() - 2],
            &format!("{},{{\"osc\":1,\"d\":\"!\"}}]", &good[..good.len() - 1]),
        ] {
            assert!(unpack(bad, 8).is_empty(), "{bad}");
        }
    }
}

//! What a reference container holds, for files whose contents have no published layout: the header's
//! file type and product version and the names of the top-level entries, never their values.

use super::value::{decode_cbor, Map, Value};
use super::{inflate_body, json, read_container, type_name, u32_le, Error, Limits, MAGIC, PRESET_LIMITS};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

const SURVEY_LIMITS: Limits = Limits {
    max_file: super::MAX_IMPORT_BYTES,
    max_header: 1 << 20,
    max_body: 32 << 20,
    max_depth: PRESET_LIMITS.max_depth,
};
/// Top-level entries named one by one; the rest are counted.
pub const MAX_LISTED: usize = 24;
const MAX_SUBKEYS: usize = 6;
const NAME_CHARS: usize = 40;

pub struct Survey {
    pub file_type: Option<String>,
    pub product_version: Option<String>,
    /// `name` or `name {sub, keys}` for each listed top-level entry.
    pub entries: Vec<String>,
    pub total: usize,
}

fn clean(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).take(NAME_CHARS).collect()
}

fn describe(key: &str, v: &Value) -> String {
    let name = clean(key);
    match v {
        Value::Map(m) => {
            let keys: Vec<String> = m.iter().take(MAX_SUBKEYS).map(|(k, _)| clean(k)).collect();
            let more = m.iter().count().saturating_sub(MAX_SUBKEYS);
            let tail = if more > 0 {
                format!(", +{}", more)
            } else {
                String::new()
            };
            format!("{} {{{}{}}}", name, keys.join(", "), tail)
        }
        Value::Arr(a) => format!("{} [{} items]", name, a.len()),
        _ => name,
    }
}

fn list(m: &Map) -> (Vec<String>, usize) {
    let entries = m.iter().take(MAX_LISTED).map(|(k, v)| describe(k, v)).collect();
    (entries, m.iter().count())
}

/// Opens the newer container (any file type) and lists its top-level entries.
pub fn survey(b: &[u8]) -> Result<Survey, Error> {
    let c = read_container(b, &SURVEY_LIMITS)?;
    let head_len = u32_le(b, MAGIC.len());
    let head = b.get(MAGIC.len() + 8..MAGIC.len() + 8 + head_len).unwrap_or(&[]);
    let text = String::from_utf8_lossy(head);
    let product_version = json::object_member(&text, "productVersion")
        .ok()
        .and_then(|m| type_name(&m))
        .map(|s| clean(&s));
    let file_type = type_name(&c.file_type).map(|s| clean(&s));
    let body = inflate_body(c.compressed, c.body_len)?;
    let (entries, total) = match decode_cbor(&body, SURVEY_LIMITS.max_depth) {
        Ok(Value::Map(m)) => list(&m),
        Ok(Value::Arr(a)) => (Vec::from([format!("a list of {} items", a.len())]), 1),
        Ok(_) => (Vec::from([String::from("a single value")]), 1),
        Err(e) => {
            return Err(Error {
                code: "cbor",
                message: String::from(e.message()),
            })
        }
    };
    Ok(Survey {
        file_type,
        product_version,
        entries,
        total,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Newer container around `cbor`: magic, header length, header JSON, body length, format 2, and a
    /// zstd frame that stores `cbor` in one raw block with its content size declared.
    pub fn container(header: &str, cbor: &[u8]) -> Vec<u8> {
        let mut b = Vec::from(MAGIC);
        b.extend_from_slice(&(header.len() as u32).to_le_bytes());
        b.extend_from_slice(&0u32.to_le_bytes());
        b.extend_from_slice(header.as_bytes());
        b.extend_from_slice(&(cbor.len() as u32).to_le_bytes());
        b.extend_from_slice(&2u32.to_le_bytes());
        b.extend_from_slice(&[0x28, 0xb5, 0x2f, 0xfd]);
        // Frame header: 4-byte content size, single segment.
        b.push(0b1010_0000);
        b.extend_from_slice(&(cbor.len() as u32).to_le_bytes());
        // Last block, raw, size in the upper 21 bits.
        let bh = ((cbor.len() as u32) << 3) | 1;
        b.extend_from_slice(&bh.to_le_bytes()[..3]);
        b.extend_from_slice(cbor);
        b
    }

    fn text(s: &str) -> Vec<u8> {
        let mut v = Vec::from([0x60 | s.len() as u8]);
        v.extend_from_slice(s.as_bytes());
        v
    }

    /// CBOR map { "Arp0": { "plainParams": "default" }, "ArpClip0": [1, 2] }.
    pub fn sample_cbor() -> Vec<u8> {
        let mut c = Vec::from([0xa2]);
        c.extend(text("Arp0"));
        c.push(0xa1);
        c.extend(text("plainParams"));
        c.extend(text("default"));
        c.extend(text("ArpClip0"));
        c.extend_from_slice(&[0x82, 0x01, 0x02]);
        c
    }

    #[test]
    fn survey_names_the_file_type_version_and_top_level_entries() {
        let b = container(
            "{\"fileType\":\"XferArpBank\",\"productVersion\":\"2.1.5\"}",
            &sample_cbor(),
        );
        let s = survey(&b).unwrap();
        assert_eq!(s.file_type.as_deref(), Some("XferArpBank"));
        assert_eq!(s.product_version.as_deref(), Some("2.1.5"));
        assert_eq!(s.entries, ["Arp0 {plainParams}", "ArpClip0 [2 items]"]);
        assert_eq!(s.total, 2);
    }

    #[test]
    fn survey_refuses_truncated_and_hostile_containers_without_panicking() {
        let b = container("{\"fileType\":\"X\"}", &sample_cbor());
        for n in 0..b.len() {
            assert!(survey(&b[..n]).is_err(), "prefix {}", n);
        }
        let mut huge = b.clone();
        let at = MAGIC.len() + 8 + "{\"fileType\":\"X\"}".len();
        huge[at..at + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(survey(&huge).is_err());
        let mut bad_header = b.clone();
        bad_header[MAGIC.len()..MAGIC.len() + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(survey(&bad_header).is_err());
        assert!(survey(b"not a container at all").is_err());
        let nested = [0x81u8; 4096];
        let deep = container("{}", &nested);
        assert!(survey(&deep).is_err());
    }
}

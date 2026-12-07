//! Patch files as the page exports and imports them: bare patch text, the JSON wrapper around patch
//! text (version 2), or the version 1 JSON map of parameters.

use crate::preset::json::{self, Member};
use alloc::string::String;
use alloc::vec::Vec;
use bass_synth_dsp::patch::is_patch_text;
use bass_synth_dsp::BassSynthEngine;

#[derive(Debug, PartialEq)]
pub enum Body {
    /// Patch text, bare or from the wrapper's `patch`.
    Patch(String),
    /// `params` of a version 1 file: (id, value) as written.
    V1Params(Vec<(u32, f32)>),
}

#[derive(Debug, PartialEq)]
pub struct PatchFile {
    pub body: Body,
    /// False for bare patch text, which carries nothing but the sound.
    pub wrapped: bool,
    pub preset_index: Option<i64>,
    pub locks: Option<Vec<u32>>,
}

/// Top-level items of a JSON object's or array's source text.
fn items(src: &str) -> Vec<&str> {
    let mut out = Vec::new();
    if src.len() < 2 {
        return out;
    }
    let end = src.len() - 1;
    let (mut depth, mut in_str, mut escaped) = (0usize, false, false);
    let mut start = 1;
    for (i, c) in src.bytes().enumerate().take(end).skip(1) {
        if in_str {
            if escaped {
                escaped = false;
            } else if c == b'\\' {
                escaped = true;
            } else if c == b'"' {
                in_str = false;
            }
            continue;
        }
        match c {
            b'"' => in_str = true,
            b'{' | b'[' => depth += 1,
            b'}' | b']' => depth = depth.saturating_sub(1),
            b',' if depth == 0 => {
                out.push(src[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    let last = src[start..end].trim();
    if !last.is_empty() {
        out.push(last);
    }
    out
}

fn v1_params(src: &str) -> Vec<(u32, f32)> {
    let pair = |item: &str| {
        let (key, value) = item.split_once(':')?;
        let id = key.trim().strip_prefix('"')?.strip_suffix('"')?.parse::<u32>().ok()?;
        Some((id, value.trim().parse::<f32>().ok()?))
    };
    items(src).into_iter().filter_map(pair).collect()
}

fn lock_ids(src: &str) -> Vec<u32> {
    let id = |item: &str| item.parse::<f64>().ok().filter(|v| *v >= 0.0).map(|v| v as u32);
    items(src).into_iter().filter_map(id).collect()
}

/// Reads a patch file; `None` when it is none of the three forms.
pub fn parse(text: &str) -> Option<PatchFile> {
    if is_patch_text(text) {
        return Some(PatchFile {
            body: Body::Patch(String::from(text)),
            wrapped: false,
            preset_index: None,
            locks: None,
        });
    }
    let body = match json::object_member(text, "patch").ok()? {
        Member::Str(patch) if is_patch_text(&patch) => Body::Patch(patch),
        Member::Str(_) => return None,
        _ => match json::object_member(text, "params").ok()? {
            Member::Other(src) if src.starts_with('{') => Body::V1Params(v1_params(&src)),
            _ => return None,
        },
    };
    let preset_index = match json::object_member(text, "presetIndex").ok()? {
        Member::Other(src) => src.parse::<f64>().ok().map(|v| v as i64),
        _ => None,
    };
    let locks = match json::object_member(text, "locks").ok()? {
        Member::Other(src) if src.starts_with('[') => Some(lock_ids(&src)),
        _ => None,
    };
    Some(PatchFile {
        body,
        wrapped: true,
        preset_index,
        locks,
    })
}

/// Loads the file's sound. Patch text replaces the sound; version 1 parameters go over the current one.
/// False (engine untouched) when the patch text is not a patch.
pub fn load(engine: &mut BassSynthEngine, file: &PatchFile) -> bool {
    match &file.body {
        Body::Patch(patch) => engine.import_patch(patch),
        Body::V1Params(params) => {
            engine.import_v1_params(params);
            true
        }
    }
}

/// The version 2 wrapper around `patch`, laid out as the page has always written it.
pub fn write(name: &str, preset_index: u32, locks: &[u32], patch: &str) -> String {
    use core::fmt::Write;
    let mut out = String::with_capacity(patch.len() + patch.len() / 8 + 256);
    out.push_str("{\n  \"format\": \"bass-synth-patch\",\n  \"version\": 2,\n  \"name\": ");
    json::push_str(&mut out, name);
    let _ = write!(out, ",\n  \"presetIndex\": {preset_index},\n  \"locks\": [");
    for (i, id) in locks.iter().enumerate() {
        out.push_str(if i == 0 { "\n    " } else { ",\n    " });
        let _ = write!(out, "{id}");
    }
    out.push_str(if locks.is_empty() { "]" } else { "\n  ]" });
    out.push_str(",\n  \"patch\": ");
    json::push_str(&mut out, patch);
    out.push_str("\n}");
    out
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use alloc::vec;

    /// A version 1 export, cut down to a few parameters: `params` held every parameter by id, the matrix at
    /// 300..347 as source, destination enum, amount, bipolar.
    const V1_FILE: &str = r#"{
  "format": "bass-synth-patch",
  "version": 1,
  "presetIndex": 3,
  "locks": [
    182,
    0
  ],
  "params": {
    "0": 0.5,
    "3": 80,
    "8": 1,
    "182": 1234,
    "300": 4,
    "301": 7,
    "302": 0.4,
    "303": 0,
    "308": 2,
    "309": 1,
    "310": -0.3,
    "311": 1,
    "1800": 1
  }
}"#;

    #[test]
    fn bare_patch_text_is_a_patch_file() {
        let f = parse("BSP8\n0=0.5\n").unwrap();
        assert_eq!(f.body, Body::Patch(String::from("BSP8\n0=0.5\n")));
        assert!(!f.wrapped);
        assert_eq!((f.preset_index, f.locks), (None, None));
    }

    #[test]
    fn version_1_files_parse() {
        let f = parse(V1_FILE).unwrap();
        assert!(f.wrapped);
        assert_eq!(f.preset_index, Some(3));
        assert_eq!(f.locks, Some(vec![182, 0]));
        let Body::V1Params(params) = &f.body else {
            panic!("not a version 1 body")
        };
        assert_eq!(params.len(), 13);
        assert_eq!(params[0], (0, 0.5));
        assert_eq!(params[5], (301, 7.0));
        assert_eq!(params[10], (310, -0.3));
        assert_eq!(params[12], (1800, 1.0));
    }

    #[test]
    fn version_1_files_load_with_their_matrix_migrated() {
        let f = parse(V1_FILE).unwrap();
        let mut e = BassSynthEngine::new(48_000.0);
        e.set_param(1800, 0.25);
        assert!(load(&mut e, &f));
        assert!((e.get_param(0) - 0.5).abs() < 1e-6);
        assert!((e.get_param(3) - 80.0).abs() < 1e-3);
        assert_eq!(e.get_param(800), 4.0);
        assert_eq!(e.get_param(801), 182.0);
        assert!((e.get_param(802) - 0.4).abs() < 1e-6);
        assert_eq!(e.get_param(803), 0.0);
        assert_eq!(e.get_param(816), 2.0);
        assert_eq!(e.get_param(817), 106.0);
        assert!((e.get_param(818) + 0.6).abs() < 1e-6);
        assert_eq!(e.get_param(819), 1.0);
        assert_eq!(e.get_param(8), 0.0, "transport is live state");
        assert_eq!(e.get_param(1800), 0.25, "the mod wheel is live state");
    }

    #[test]
    fn version_2_files_round_trip() {
        let mut e = BassSynthEngine::new(48_000.0);
        e.set_param(0, 0.5);
        let patch = e.export_patch();
        let text = write("Sub \"One\" \\ 2", 7, &[182, 800], &patch);
        let f = parse(&text).unwrap();
        assert_eq!(f.body, Body::Patch(patch.clone()));
        assert!(f.wrapped);
        assert_eq!(f.preset_index, Some(7));
        assert_eq!(f.locks, Some(vec![182, 800]));
        let mut other = BassSynthEngine::new(48_000.0);
        assert!(load(&mut other, &f));
        assert!((other.get_param(0) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn the_wrapper_is_laid_out_as_before() {
        assert_eq!(
            write("A\"b", 2, &[], "BSP8\n0=1\n"),
            "{\n  \"format\": \"bass-synth-patch\",\n  \"version\": 2,\n  \"name\": \"A\\\"b\",\n  \"presetIndex\": 2,\n  \
             \"locks\": [],\n  \"patch\": \"BSP8\\n0=1\\n\"\n}"
        );
        let two = write("P", 0, &[5, 182], "BSP8\n");
        assert!(
            two.contains("  \"locks\": [\n    5,\n    182\n  ],\n  \"patch\": \"BSP8\\n\"\n}"),
            "{two}"
        );
    }

    #[test]
    fn wrappers_without_locks_or_preset_index_parse() {
        let f = parse(r#"{"patch":"BSP7\n0=0.5\n"}"#).unwrap();
        assert_eq!(f.body, Body::Patch(String::from("BSP7\n0=0.5\n")));
        assert_eq!((f.preset_index, f.locks), (None, None));
        let f = parse(r#"{"params":{},"presetIndex":"2","locks":null}"#).unwrap();
        assert_eq!(f.body, Body::V1Params(vec![]));
        assert_eq!((f.preset_index, f.locks), (None, None));
        let f =
            parse(r#"{"params":{"5":1,"x":2,"6":"a","7":[1,2],"9":{"a":1},"10":2e0},"locks":[1,"a",-2,3.0]}"#).unwrap();
        assert_eq!(f.body, Body::V1Params(vec![(5, 1.0), (10, 2.0)]));
        assert_eq!(f.locks, Some(vec![1, 3]));
    }

    #[test]
    fn other_text_is_not_a_patch_file() {
        for bad in [
            "",
            "BSP9\n0=1\n",
            "not json",
            "[]",
            "{}",
            r#"{"format":"bass-synth-patch"}"#,
            r#"{"patch":"hello"}"#,
            r#"{"patch":""}"#,
            r#"{"params":[1,2]}"#,
            r#"{"params":null}"#,
            r#"{"patch":"BSP8\n""#,
        ] {
            assert_eq!(parse(bad), None, "{bad:?}");
        }
        assert_eq!(parse(&V1_FILE[..V1_FILE.len() - 1]), None);
    }
}

//! Patch files as the page exports and imports them: bare patch text, or the JSON wrapper around patch text.

use crate::preset::json::{self, Member};
use alloc::string::String;
use alloc::vec::Vec;
use bass_synth_dsp::asset_ref::{self, AssetRef};
use bass_synth_dsp::patch::is_patch_text;
use bass_synth_dsp::BassSynthEngine;

#[derive(Debug, PartialEq)]
pub struct PatchFile {
    /// Patch text, bare or from the wrapper's `patch`.
    pub patch: String,
    /// False for bare patch text, which carries nothing but the sound.
    pub wrapped: bool,
    pub preset_index: Option<i64>,
    pub locks: Option<Vec<u32>>,
}

/// Top-level items of a JSON object's or array's source text.
pub(crate) fn items(src: &str) -> Vec<&str> {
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

fn lock_ids(src: &str) -> Vec<u32> {
    let id = |item: &str| item.parse::<f64>().ok().filter(|v| *v >= 0.0).map(|v| v as u32);
    items(src).into_iter().filter_map(id).collect()
}

/// Reads a patch file; `None` when it is neither form or its patch text is not the current version.
pub fn parse(text: &str) -> Option<PatchFile> {
    if is_patch_text(text) {
        return Some(PatchFile {
            patch: String::from(text),
            wrapped: false,
            preset_index: None,
            locks: None,
        });
    }
    let patch = match json::object_member(text, "patch").ok()? {
        Member::Str(patch) if is_patch_text(&patch) => patch,
        _ => return None,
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
        patch,
        wrapped: true,
        preset_index,
        locks,
    })
}

/// Loads the file's sound. False (engine untouched) when the patch text is not a patch.
pub fn load(engine: &mut BassSynthEngine, file: &PatchFile) -> bool {
    engine.import_patch(&file.patch)
}

/// Asset lines of a patch (`A<slot>=...`): whether it has any, and the assets it names without
/// carrying them (those the loading device must have in its store).
pub fn referenced_assets(patch: &str) -> (bool, Vec<AssetRef>) {
    let mut any = false;
    let mut refs = Vec::new();
    for line in patch.lines() {
        let Some((k, v)) = line.split_once('=') else { continue };
        if !k.starts_with(asset_ref::LINE_PREFIX) {
            continue;
        }
        any = true;
        if let Some(a) = asset_ref::resolve_asset(v).filter(|a| a.embedded.is_none()) {
            refs.push(a.r);
        }
    }
    (any, refs)
}

/// The JSON wrapper around `patch`, laid out as the page has always written it. A patch with asset
/// lines also says whether the file is self-contained and which assets it needs from the device.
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
    let (assets, needs) = referenced_assets(patch);
    if assets {
        let _ = write!(out, ",\n  \"selfContained\": {},\n  \"needs\": [", needs.is_empty());
        for (i, r) in needs.iter().enumerate() {
            out.push_str(if i == 0 {
                "\n    {\"kind\": "
            } else {
                ",\n    {\"kind\": "
            });
            json::push_str(&mut out, r.kind.tag());
            out.push_str(", \"name\": ");
            json::push_str(&mut out, &r.name);
            let _ = write!(out, ", \"hash\": \"{:016x}\"}}", r.hash);
        }
        out.push_str(if needs.is_empty() { "]" } else { "\n  ]" });
    }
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

    /// A version 1 export: `params` held every parameter by id. No longer a patch file.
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
    "182": 1234
  }
}"#;

    #[test]
    fn bare_patch_text_is_a_patch_file() {
        let f = parse("BSP8\n0=0.5\n").unwrap();
        assert_eq!(f.patch, "BSP8\n0=0.5\n");
        assert!(!f.wrapped);
        assert_eq!((f.preset_index, f.locks), (None, None));
    }

    #[test]
    fn wrapped_files_round_trip() {
        let mut e = BassSynthEngine::new(48_000.0);
        e.set_param(0, 0.5);
        let patch = e.export_patch();
        let text = write("Sub \"One\" \\ 2", 7, &[182, 800], &patch);
        let f = parse(&text).unwrap();
        assert_eq!(f.patch, patch);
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
    fn a_file_says_whether_it_carries_every_asset_it_needs() {
        let mut e = BassSynthEngine::new(48_000.0);
        e.set_tuning_named(&[0.5; 128], Some("Quarter up"));
        let own = write("P", 0, &[], &e.export_patch());
        assert!(own.contains("\"selfContained\": true,\n  \"needs\": [],"), "{own}");
        e.ms_begin(2, &[0.0; 0], 0, "Choir", 0xfeed);
        let needs = write("P", 0, &[], &e.export_patch());
        assert!(
            needs.contains("\"selfContained\": false,\n  \"needs\": [\n    {\"kind\": \"instrument\", \"name\": \"Choir\", \"hash\": \"000000000000feed\"}\n  ],"),
            "{needs}"
        );
        let f = parse(&needs).unwrap();
        let mut other = BassSynthEngine::new(48_000.0);
        assert!(load(&mut other, &f));
        assert!(other.tuning.is_on());
        assert_eq!(referenced_assets(&f.patch).1.len(), 1);
    }

    #[test]
    fn wrappers_without_locks_or_preset_index_parse() {
        let f = parse(r#"{"patch":"BSP8\n0=0.5\n"}"#).unwrap();
        assert_eq!(f.patch, "BSP8\n0=0.5\n");
        assert_eq!((f.preset_index, f.locks), (None, None));
        let f = parse(r#"{"patch":"BSP8\n","presetIndex":"2","locks":null}"#).unwrap();
        assert_eq!((f.preset_index, f.locks), (None, None));
        let f = parse(r#"{"patch":"BSP8\n","locks":[1,"a",-2,3.0]}"#).unwrap();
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
            r#"{"params":{}}"#,
            r#"{"patch":"BSP8\n""#,
        ] {
            assert_eq!(parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn old_versions_are_not_patch_files() {
        for v in 1..=7 {
            assert_eq!(parse(&alloc::format!("BSP{v}\n0=0.5\n")), None, "BSP{v}");
            let wrapped = write("Old", 0, &[], &alloc::format!("BSP{v}\n0=0.5\n"));
            assert_eq!(parse(&wrapped), None, "wrapped BSP{v}");
        }
        assert_eq!(parse(V1_FILE), None);
    }
}

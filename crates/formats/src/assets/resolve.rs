//! Which stored item answers an asset a patch names, and what the UI layer does about each one the
//! engine reports missing. The libraries are the device store's index lists (`[{ "id", "name",
//! "hash", ... }]`): an item matches by content hash; an item stored before hashes were kept matches
//! by name.

use crate::patch_file::items;
use crate::preset::json::{self, Member};
use crate::preset::push_json_str;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

fn member(item: &str, key: &str) -> Option<String> {
    match json::object_member(item, key).ok()? {
        Member::Str(s) => Some(s),
        Member::Other(s) => Some(s),
        Member::Missing => None,
    }
}

/// The id of the item of `list` (a JSON array) with content `hash`, else of an unhashed item named
/// `name`; `None` when there is neither.
pub fn lookup(list: &str, hash: &str, name: &str) -> Option<u32> {
    let all: Vec<&str> = items(list.trim());
    let id = |item: &str| member(item, "id").and_then(|v| v.parse::<f64>().ok()).map(|v| v as u32);
    all.iter()
        .find(|i| member(i, "hash").is_some_and(|h| h.eq_ignore_ascii_case(hash)))
        .and_then(|i| id(i))
        .or_else(|| {
            all.iter()
                .find(|i| member(i, "hash").is_none() && member(i, "name").as_deref() == Some(name))
                .and_then(|i| id(i))
        })
}

/// What plays while an asset of `kind` is missing.
pub fn fallback(kind: &str) -> &'static str {
    match kind {
        "instrument" => "the built-in multisample banks play instead",
        "noise" => "the NOISE Sample type is silent",
        "wavetable" => "a saw table plays instead",
        "tuning" => "equal temperament",
        "impulse" => "the module passes the signal dry",
        _ => "nothing plays in its place",
    }
}

/// From the engine's asset report (`slot \t kind \t hash \t state \t name` lines) and the libraries
/// (`{"noise": [...], "wavetable": [...], "instrument": [...]}`): `{"load": [...], "missing": [...]}`.
/// Each load is `{"action", "id", "osc", "slot", "name", "fallback"}`, action `instrument` (into OSC
/// `osc`), `noise`, `osc-table` (content table of OSC `osc`), `user-table` or `resolver` (a kind another
/// module registered a resolver for); each missing item `{"slot", "kind", "name", "fallback"}`.
pub fn plan(report: &str, libraries: &str) -> String {
    let lib = |kind: &str| match json::object_member(libraries, kind) {
        Ok(Member::Other(s)) => s,
        _ => String::from("[]"),
    };
    let (mut load, mut missing) = (Vec::new(), Vec::new());
    for line in report.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 5 || f[3] != "missing" {
            continue;
        }
        let (slot, kind, hash, name) = (f[0], f[1], f[2], f[4]);
        let index = |prefix: &str| slot.strip_prefix(prefix).and_then(|n| n.parse::<i32>().ok());
        let (action, library, osc) = match kind {
            "instrument" => ("instrument", "instrument", index("ms").unwrap_or(-1)),
            "noise" => ("noise", "noise", -1),
            "wavetable" => match index("wt") {
                Some(0) => ("user-table", "wavetable", -1),
                Some(s) => ("osc-table", "wavetable", s - 1),
                None => ("", "", -1),
            },
            "tuning" => ("", "", -1),
            _ => ("resolver", "", -1),
        };
        let id = if library.is_empty() {
            None
        } else {
            lookup(&lib(library), hash, name)
        };
        let mut s = String::new();
        if action == "resolver" || id.is_some() {
            s.push_str("{\"action\":");
            push_json_str(&mut s, action);
            s.push_str(&format!(",\"id\":{},\"osc\":{},\"slot\":", id.unwrap_or(0), osc));
            push_json_str(&mut s, slot);
            s.push_str(",\"kind\":");
            push_json_str(&mut s, kind);
            s.push_str(",\"hash\":");
            push_json_str(&mut s, hash);
            s.push_str(",\"name\":");
            push_json_str(&mut s, name);
            s.push_str(",\"fallback\":");
            push_json_str(&mut s, fallback(kind));
            s.push('}');
            load.push(s);
        } else {
            s.push_str("{\"slot\":");
            push_json_str(&mut s, slot);
            s.push_str(",\"kind\":");
            push_json_str(&mut s, kind);
            s.push_str(",\"name\":");
            push_json_str(&mut s, name);
            s.push_str(",\"fallback\":");
            push_json_str(&mut s, fallback(kind));
            s.push('}');
            missing.push(s);
        }
    }
    format!("{{\"load\":[{}],\"missing\":[{}]}}", load.join(","), missing.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_item_is_found_by_hash_else_by_name_when_it_was_stored_without_one() {
        let list =
            r#"[{"id":3,"name":"Rain","hash":"00000000000000aa"},{"id":4,"name":"Wind"},{"id":5,"name":"Rain"}]"#;
        assert_eq!(lookup(list, "00000000000000AA", "x"), Some(3));
        assert_eq!(lookup(list, "00000000000000bb", "Wind"), Some(4));
        assert_eq!(
            lookup(list, "00000000000000bb", "Rain"),
            Some(5),
            "only unhashed items match by name"
        );
        assert_eq!(lookup(list, "00000000000000bb", "Snow"), None);
        assert_eq!(lookup("[]", "1", "Rain"), None);
    }

    #[test]
    fn missing_assets_become_loads_or_named_notices_with_their_fallback() {
        let report = "ms1\tinstrument\t000000000000feed\tmissing\tPiano\n\
                      wt2\twavetable\t0000000000000001\tmissing\tCubed\n\
                      wt0\twavetable\t0000000000000002\tmissing\tMine\n\
                      noise\tnoise\t0000000000000003\tmissing\tRain\n\
                      ms0\tinstrument\t0000000000000004\tloaded\tHere\n\
                      ir0\timpulse\t0000000000000005\tmissing\tHall\n";
        let libs = r#"{"instrument":[{"id":7,"name":"Piano","hash":"000000000000feed"}],"wavetable":[{"id":900003,"name":"Cubed","hash":"0000000000000001"}],"noise":[]}"#;
        let out = plan(report, libs);
        assert!(
            out.contains(r#"{"action":"instrument","id":7,"osc":1,"slot":"ms1""#),
            "{out}"
        );
        assert!(
            out.contains(r#"{"action":"osc-table","id":900003,"osc":1,"slot":"wt2""#),
            "{out}"
        );
        assert!(
            out.contains(r#"{"action":"resolver","id":0,"osc":-1,"slot":"ir0""#),
            "{out}"
        );
        assert!(
            out.contains(r#"{"slot":"wt0","kind":"wavetable","name":"Mine","fallback":"a saw table plays instead"}"#),
            "{out}"
        );
        assert!(
            out.contains(
                r#"{"slot":"noise","kind":"noise","name":"Rain","fallback":"the NOISE Sample type is silent"}"#
            ),
            "{out}"
        );
        assert!(!out.contains("Here"), "loaded assets need nothing");
    }
}

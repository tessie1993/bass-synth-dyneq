//! The page's stored user presets: a JSON array of {"name", "patch", "category"} objects, kept in name order.

use crate::patch_file::items;
use crate::preset::json::{self, Member};
use alloc::string::String;
use alloc::vec::Vec;

const MAX_NAME_CHARS: usize = 48;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserPreset {
    pub name: String,
    pub patch: String,
    pub category: Option<String>,
}

fn text(src: &str, key: &str) -> Option<String> {
    match json::object_member(src, key) {
        Ok(Member::Str(s)) => Some(s),
        _ => None,
    }
}

fn entry(src: &str) -> Option<UserPreset> {
    Some(UserPreset {
        name: text(src, "name")?,
        patch: text(src, "patch")?,
        category: text(src, "category").filter(|c| !c.is_empty()),
    })
}

/// Presets of stored list text; entries without a name and a patch are left out.
pub fn parse(stored: &str) -> Vec<UserPreset> {
    let src = stored.trim();
    if !(src.starts_with('[') && src.ends_with(']')) {
        return Vec::new();
    }
    items(src).into_iter().filter_map(entry).collect()
}

/// The name a preset is stored under: trimmed, at most 48 characters.
pub fn clean_name(name: &str) -> String {
    name.trim().chars().take(MAX_NAME_CHARS).collect()
}

/// Adds `preset`, replacing the one of the same name, and keeps the list in name order.
pub fn put(list: &mut Vec<UserPreset>, preset: UserPreset) {
    list.retain(|p| p.name != preset.name);
    list.push(preset);
    list.sort_by(|a, b| {
        let (x, y) = (a.name.to_lowercase(), b.name.to_lowercase());
        x.cmp(&y).then_with(|| a.name.cmp(&b.name))
    });
}

/// Removes the preset called `name`; false when there is none.
pub fn remove(list: &mut Vec<UserPreset>, name: &str) -> bool {
    let before = list.len();
    list.retain(|p| p.name != name);
    list.len() != before
}

/// The list as stored text.
pub fn write(list: &[UserPreset]) -> String {
    let mut out = String::from("[");
    for (i, p) in list.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str("{\"name\":");
        json::push_str(&mut out, &p.name);
        out.push_str(",\"patch\":");
        json::push_str(&mut out, &p.patch);
        if let Some(c) = &p.category {
            out.push_str(",\"category\":");
            json::push_str(&mut out, c);
        }
        out.push('}');
    }
    out.push(']');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn preset(name: &str, patch: &str, category: Option<&str>) -> UserPreset {
        UserPreset {
            name: name.into(),
            patch: patch.into(),
            category: category.map(String::from),
        }
    }

    #[test]
    fn reads_only_entries_with_a_name_and_a_patch() {
        let stored = r#" [{"name":"Sub, \"One\"","patch":"p1\n[x]","category":"Bass","extra":[1,{"a":2}]},
            {"name":"No patch"}, 7, null, {"name":3,"patch":"p"}, {"patch":"p2","name":"Lead","category":""}] "#;
        let list = parse(stored);
        assert_eq!(
            list,
            [
                preset("Sub, \"One\"", "p1\n[x]", Some("Bass")),
                preset("Lead", "p2", None)
            ]
        );
        assert_eq!(parse(&write(&list)), list);
        for bad in ["", "null", "{}", "[", "{\"name\":\"a\",\"patch\":\"b\"}", "[oops"] {
            assert!(parse(bad).is_empty(), "{bad}");
        }
        assert_eq!(write(&[]), "[]");
    }

    #[test]
    fn names_are_trimmed_and_capped() {
        assert_eq!(clean_name("  Wide Bass \n"), "Wide Bass");
        assert_eq!(clean_name(" \t "), "");
        assert_eq!(clean_name(&"é".repeat(60)).chars().count(), 48);
    }

    #[test]
    fn put_replaces_by_name_and_keeps_name_order() {
        let mut list = Vec::new();
        for (name, patch) in [("beta", "1"), ("Alpha", "2"), ("Gamma", "3"), ("beta", "4")] {
            put(&mut list, preset(name, patch, None));
        }
        let names: Vec<&str> = list.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Alpha", "beta", "Gamma"]);
        assert_eq!(list[1].patch, "4");
        assert!(remove(&mut list, "Alpha"));
        assert!(!remove(&mut list, "Alpha"));
        assert_eq!(list.len(), 2);
    }
}

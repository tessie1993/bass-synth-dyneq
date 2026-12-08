//! The page's stored user presets: a JSON array of {"name", "patch", "category"} objects, kept in name order.
//! Browser metadata rides along when set: "author", "description", "notes", "tags", "rating", "modified" (ms since
//! 1970) and "origin" ("imported" for a preset the importer stored).

use crate::patch_file::items;
use crate::preset::json::{self, Member};
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

const MAX_NAME_CHARS: usize = 48;
const MAX_TAG_CHARS: usize = 32;
const MAX_TAGS: usize = 16;
const MAX_TEXT_CHARS: usize = 2000;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct UserPreset {
    pub name: String,
    pub patch: String,
    pub category: Option<String>,
    pub author: String,
    pub description: String,
    pub notes: String,
    pub tags: Vec<String>,
    /// 0 unrated, else 1..5 stars.
    pub rating: u8,
    pub modified: f64,
    pub imported: bool,
}

impl UserPreset {
    pub fn new(name: &str, patch: &str, category: Option<&str>) -> Self {
        Self {
            name: name.into(),
            patch: patch.into(),
            category: category.map(String::from),
            ..Self::default()
        }
    }
}

fn text(src: &str, key: &str) -> Option<String> {
    match json::object_member(src, key) {
        Ok(Member::Str(s)) => Some(s),
        _ => None,
    }
}

fn number(src: &str, key: &str) -> f64 {
    match json::object_member(src, key) {
        Ok(Member::Other(n)) => n.trim().parse().ok().filter(|v: &f64| v.is_finite()).unwrap_or(0.0),
        _ => 0.0,
    }
}

/// The strings of a JSON array text; other items are left out.
pub fn string_list(src: &str) -> Vec<String> {
    let src = src.trim();
    if !(src.starts_with('[') && src.ends_with(']')) {
        return Vec::new();
    }
    items(src)
        .into_iter()
        .filter_map(
            |item| match json::object_member(&alloc::format!("{{\"v\":{item}}}"), "v") {
                Ok(Member::Str(s)) => Some(s),
                _ => None,
            },
        )
        .collect()
}

/// A tag as stored: trimmed, single spaced, at most 32 characters.
pub fn clean_tag(tag: &str) -> String {
    let words: Vec<&str> = tag.split_whitespace().collect();
    words.join(" ").chars().take(MAX_TAG_CHARS).collect()
}

/// Tags as stored: cleaned, without empty ones or repeats (case ignored), at most 16.
pub fn clean_tags(tags: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for t in tags.into_iter().map(|t| clean_tag(&t)) {
        if !t.is_empty() && out.len() < MAX_TAGS && !out.iter().any(|o| o.to_lowercase() == t.to_lowercase()) {
            out.push(t);
        }
    }
    out
}

/// Free text as stored: trimmed, at most 2000 characters.
pub fn clean_text(s: &str) -> String {
    s.trim().chars().take(MAX_TEXT_CHARS).collect()
}

fn entry(src: &str) -> Option<UserPreset> {
    let tags = match json::object_member(src, "tags") {
        Ok(Member::Other(list)) => clean_tags(string_list(&list)),
        _ => Vec::new(),
    };
    Some(UserPreset {
        name: text(src, "name")?,
        patch: text(src, "patch")?,
        category: text(src, "category").filter(|c| !c.is_empty()),
        author: text(src, "author").unwrap_or_default(),
        description: text(src, "description").unwrap_or_default(),
        notes: text(src, "notes").unwrap_or_default(),
        tags,
        rating: number(src, "rating").clamp(0.0, 5.0) as u8,
        modified: number(src, "modified").max(0.0),
        imported: text(src, "origin").as_deref() == Some("imported"),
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

/// Saves `preset` over the one of the same name: metadata it leaves empty (author, description, notes, tags,
/// category) and the rating are kept from the earlier one.
pub fn put_keeping(list: &mut Vec<UserPreset>, mut preset: UserPreset) {
    if let Some(old) = list.iter().find(|p| p.name == preset.name) {
        for (new, was) in [
            (&mut preset.author, &old.author),
            (&mut preset.description, &old.description),
            (&mut preset.notes, &old.notes),
        ] {
            if new.is_empty() {
                new.clone_from(was);
            }
        }
        if preset.tags.is_empty() {
            preset.tags.clone_from(&old.tags);
        }
        if preset.category.is_none() {
            preset.category.clone_from(&old.category);
        }
        if preset.rating == 0 {
            preset.rating = old.rating;
        }
        if preset.modified == 0.0 {
            preset.modified = old.modified;
        }
        preset.imported |= old.imported;
    }
    put(list, preset);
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
        for (key, v) in [
            ("author", &p.author),
            ("description", &p.description),
            ("notes", &p.notes),
        ] {
            if !v.is_empty() {
                let _ = write!(out, ",\"{key}\":");
                json::push_str(&mut out, v);
            }
        }
        if !p.tags.is_empty() {
            out.push_str(",\"tags\":[");
            for (k, t) in p.tags.iter().enumerate() {
                if k > 0 {
                    out.push(',');
                }
                json::push_str(&mut out, t);
            }
            out.push(']');
        }
        if p.rating > 0 {
            let _ = write!(out, ",\"rating\":{}", p.rating.min(5));
        }
        if p.modified > 0.0 {
            let _ = write!(out, ",\"modified\":{}", p.modified.floor());
        }
        if p.imported {
            out.push_str(",\"origin\":\"imported\"");
        }
        out.push('}');
    }
    out.push(']');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    fn preset(name: &str, patch: &str, category: Option<&str>) -> UserPreset {
        UserPreset::new(name, patch, category)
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

    #[test]
    fn metadata_round_trips_and_is_left_out_when_empty() {
        let mut p = preset("Glass", "p", Some("Keys"));
        p.author = "Me".into();
        p.description = "Bright \"glass\"\nkeys".into();
        p.notes = "use with reverb".into();
        p.tags = vec!["Bright".into(), "Digital".into()];
        p.rating = 4;
        p.modified = 1_700_000_000_123.0;
        p.imported = true;
        let text = write(&[p.clone()]);
        assert!(
            text.contains(r#""tags":["Bright","Digital"],"rating":4,"modified":1700000000123,"origin":"imported"}"#),
            "{text}"
        );
        assert_eq!(parse(&text), [p]);
        assert_eq!(write(&[preset("A", "b", None)]), r#"[{"name":"A","patch":"b"}]"#);
        let odd =
            r#"[{"name":"A","patch":"b","tags":[" x  y ",3,"X Y","",null],"rating":9,"modified":-4,"origin":"user"}]"#;
        let read = &parse(odd)[0];
        assert_eq!(
            (read.tags.clone(), read.rating, read.modified, read.imported),
            (vec![String::from("x y")], 5, 0.0, false)
        );
    }

    #[test]
    fn saving_over_a_preset_keeps_its_metadata() {
        let mut list = Vec::new();
        let mut first = preset("Pad", "1", Some("Pad"));
        first.tags = vec!["Warm".into()];
        first.rating = 3;
        first.author = "A".into();
        put(&mut list, first);
        let mut again = preset("Pad", "2", None);
        again.modified = 5.0;
        put_keeping(&mut list, again);
        let p = &list[0];
        assert_eq!(
            (p.patch.as_str(), p.category.as_deref(), p.rating, p.author.as_str()),
            ("2", Some("Pad"), 3, "A")
        );
        assert_eq!((p.tags.len(), p.modified), (1, 5.0));
        let mut other = preset("Pad", "3", Some("Bass"));
        other.author = "B".into();
        put_keeping(&mut list, other);
        assert_eq!(
            (list[0].category.as_deref(), list[0].author.as_str()),
            (Some("Bass"), "B")
        );
    }

    #[test]
    fn tags_are_cleaned_and_capped() {
        let many = (0..20).map(|i| alloc::format!("t{i}"));
        assert_eq!(clean_tags(many).len(), 16);
        assert_eq!(clean_tag(&"y".repeat(40)).chars().count(), 32);
        assert_eq!(string_list(r#"["a", 1, "b\"c"]"#), ["a", "b\"c"]);
        assert!(string_list("oops").is_empty());
    }
}

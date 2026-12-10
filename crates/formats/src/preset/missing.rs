//! Wavetables an imported preset names that this synth does not have: which oscillators play each,
//! the prompt asking the user to upload them, the answers remembered by table name and the ranked
//! file search the prompt opens.

use super::json::{self, Member};
use super::push_json_str;
use crate::patch_file::items;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

/// A table the preset names and no built-in table matches, with the enabled oscillators playing it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissingTable {
    pub key: String,
    pub name: String,
    pub oscs: Vec<usize>,
}

const AUDIO_EXTS: [&str; 5] = [".wav", ".flac", ".aif", ".aiff", ".aifc"];
const MAX_ROWS: usize = 200;

fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

fn strip_ext(name: &str) -> &str {
    let lower = name.to_ascii_lowercase();
    AUDIO_EXTS
        .iter()
        .find(|e| lower.ends_with(*e) && name.is_char_boundary(name.len() - e.len()))
        .map_or(name, |e| &name[..name.len() - e.len()])
}

/// The name a table is shown and remembered by: file name without folder and audio extension.
pub fn table_name(path: &str) -> String {
    strip_ext(file_name(path.trim())).trim().to_string()
}

/// Key two names of the same table share: the shown name in lower case, spaces collapsed.
pub fn table_key(path: &str) -> String {
    let name = table_name(path).to_lowercase();
    name.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn words(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// `(osc, table path)` of the oscillators playing a table we do not have -> one entry per table, in
/// order of first use, holding only the oscillators `enabled` says play.
pub fn group(named: &[(usize, String)], enabled: impl Fn(usize) -> bool) -> Vec<MissingTable> {
    let mut out: Vec<MissingTable> = Vec::new();
    for (osc, path) in named.iter().filter(|(o, _)| enabled(*o)) {
        let key = table_key(path);
        if key.is_empty() {
            continue;
        }
        match out.iter_mut().find(|m| m.key == key) {
            Some(m) if !m.oscs.contains(osc) => m.oscs.push(*osc),
            Some(_) => {}
            None => out.push(MissingTable {
                key,
                name: table_name(path),
                oscs: alloc::vec![*osc],
            }),
        }
    }
    out
}

/// "A, B use 'Name'" / "C uses 'Name'".
pub fn label(m: &MissingTable) -> String {
    let oscs: Vec<String> = m
        .oscs
        .iter()
        .map(|&o| ["A", "B", "C"].get(o).copied().unwrap_or("?").to_string())
        .collect();
    let verb = if oscs.len() == 1 { "uses" } else { "use" };
    format!("{} {} '{}'", oscs.join(", "), verb, m.name)
}

/// The report member: `[{"key","name","oscs":[...],"label"}]`.
pub fn to_json(list: &[MissingTable]) -> String {
    let mut s = String::from("[");
    for (i, m) in list.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s.push_str("{\"key\":");
        push_json_str(&mut s, &m.key);
        s.push_str(",\"name\":");
        push_json_str(&mut s, &m.name);
        let oscs: Vec<String> = m.oscs.iter().map(|o| o.to_string()).collect();
        s.push_str(&format!(",\"oscs\":[{}],\"label\":", oscs.join(",")));
        push_json_str(&mut s, &label(m));
        s.push('}');
    }
    s.push(']');
    s
}

fn member(item: &str, key: &str) -> Option<String> {
    match json::object_member(item, key).ok()? {
        Member::Str(s) | Member::Other(s) => Some(s),
        Member::Missing => None,
    }
}

/// The report member read back (what `to_json` wrote).
pub fn from_json(text: &str) -> Vec<MissingTable> {
    items(text.trim())
        .into_iter()
        .filter_map(|it| {
            let key = member(it, "key")?;
            let oscs = member(it, "oscs").map_or_else(Vec::new, |s| {
                items(s.trim())
                    .into_iter()
                    .filter_map(|o| o.parse::<usize>().ok())
                    .filter(|&o| o < 3)
                    .collect()
            });
            Some(MissingTable {
                name: member(it, "name").unwrap_or_else(|| key.clone()),
                key,
                oscs,
            })
        })
        .collect()
}

/// Remembered answers: `key \t id` lines.
fn remembered(text: &str) -> Vec<(String, u32)> {
    text.lines()
        .filter_map(|l| {
            let (k, id) = l.rsplit_once('\t')?;
            Some((k.to_string(), id.trim().parse().ok()?))
        })
        .collect()
}

/// Remembered answers with table `key` answered by stored table `id` (a later answer replaces one).
pub fn remember(text: &str, key: &str, id: u32) -> String {
    let key = table_key(key);
    let mut out = String::new();
    for (k, i) in remembered(text).into_iter().filter(|(k, _)| *k != key) {
        out.push_str(&format!("{}\t{}\n", k, i));
    }
    out.push_str(&format!("{}\t{}\n", key, id));
    out
}

/// The stored table answering `key`: a remembered answer still in the library, else the latest
/// library table of the same name.
fn answer(key: &str, library: &[(u32, String)], answers: &[(String, u32)]) -> Option<u32> {
    let present = |id: u32| library.iter().any(|(i, _)| *i == id);
    answers
        .iter()
        .rev()
        .find(|(k, id)| k == key && present(*id))
        .map(|(_, id)| *id)
        .or_else(|| {
            library
                .iter()
                .rev()
                .find(|(_, n)| table_key(n) == key)
                .map(|(id, _)| *id)
        })
}

fn library_of(text: &str) -> Vec<(u32, String)> {
    items(text.trim())
        .into_iter()
        .filter_map(|it| {
            let id = member(it, "id")?.parse::<f64>().ok()? as u32;
            Some((id, member(it, "name").unwrap_or_default()))
        })
        .collect()
}

/// What to do with a preset's missing tables, given the wavetable library (`[{"id","name",...}]`)
/// and the remembered answers: `{"load":[{"osc","id"}],"prompt":null|{...}}`. Tables with an answer
/// load into every oscillator naming them; the rest are rows of the prompt.
pub fn plan(missing: &str, library: &str, answers: &str) -> String {
    let lib = library_of(library);
    let ans = remembered(answers);
    let (mut load, mut ask) = (Vec::new(), Vec::new());
    for m in from_json(missing) {
        match answer(&m.key, &lib, &ans) {
            Some(id) => load.extend(m.oscs.iter().map(|o| format!("{{\"osc\":{},\"id\":{}}}", o, id))),
            None => ask.push(m),
        }
    }
    let mut s = format!("{{\"load\":[{}],\"prompt\":", load.join(","));
    if ask.is_empty() {
        s.push_str("null}");
        return s;
    }
    let text = if ask.len() == 1 {
        "This wavetable was not found. Please upload the needed table (wavetables):"
    } else {
        "These wavetables were not found. Please upload the needed tables (wavetables):"
    };
    s.push_str("{\"title\":\"WAVETABLES NOT FOUND\",\"text\":");
    push_json_str(&mut s, text);
    s.push_str(",\"rows\":[");
    for (i, m) in ask.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s.push_str("{\"key\":");
        push_json_str(&mut s, &m.key);
        s.push_str(",\"name\":");
        push_json_str(&mut s, &m.name);
        s.push_str(",\"label\":");
        push_json_str(&mut s, &label(m));
        s.push_str(",\"choose\":\"Choose file…\"}");
    }
    s.push_str("],\"keep\":\"Keep substitute\"}}");
    s
}

/// How well file `path` matches table `key`: 3 same name, 2 one name holds the other, 1 shared
/// words, 0 none; then the shared word count.
fn score(key: &str, path: &str) -> (u8, usize) {
    let file = table_key(path);
    let (kw, fw) = (words(key), words(&file));
    let shared = kw.iter().filter(|w| fw.contains(w)).count();
    let rank = if file == key {
        3
    } else if !file.is_empty() && (file.contains(key) || key.contains(file.as_str())) {
        2
    } else if shared > 0 {
        1
    } else {
        0
    };
    (rank, shared)
}

/// The search screen for table `name` over the files `paths` (one relative path per line) whose
/// path holds every word of `filter`: audio files only, best match first.
/// `{"title","head","pick","filter","rows":[{"index","name","folder","match"}],"more","empty"}`.
pub fn search(name: &str, paths: &str, filter: &str) -> String {
    let key = table_key(name);
    let want = words(filter);
    let mut hits: Vec<(usize, &str, (u8, usize))> = paths
        .lines()
        .enumerate()
        .filter(|(_, p)| {
            let lower = p.to_ascii_lowercase();
            AUDIO_EXTS.iter().any(|e| lower.ends_with(e))
        })
        .filter(|(_, p)| {
            let have = words(p);
            want.iter().all(|w| have.iter().any(|h| h.contains(w.as_str())))
        })
        .map(|(i, p)| (i, p, score(&key, p)))
        .collect();
    hits.sort_by(|a, b| {
        b.2.cmp(&a.2)
            .then_with(|| file_name(a.1).to_lowercase().cmp(&file_name(b.1).to_lowercase()))
            .then(a.0.cmp(&b.0))
    });
    let total = hits.len();
    let mut s = String::from("{\"title\":");
    push_json_str(&mut s, &format!("FIND '{}'", table_name(name)));
    s.push_str(",\"head\":");
    push_json_str(
        &mut s,
        &format!(
            "Choose the folder that holds '{}'. Audio files in it are listed, best match first; tap one to use it.",
            table_name(name)
        ),
    );
    s.push_str(",\"pick\":\"Choose folder…\",\"filter\":\"Filter by name\",\"rows\":[");
    for (n, (i, p, (rank, _))) in hits.iter().take(MAX_ROWS).enumerate() {
        if n > 0 {
            s.push(',');
        }
        let folder = p.len() - file_name(p).len();
        s.push_str(&format!("{{\"index\":{},\"name\":", i));
        push_json_str(&mut s, file_name(p));
        s.push_str(",\"folder\":");
        push_json_str(&mut s, p[..folder].trim_end_matches(['/', '\\']));
        s.push_str(",\"match\":");
        push_json_str(
            &mut s,
            match rank {
                3 => "same name",
                2 | 1 => "similar name",
                _ => "",
            },
        );
        s.push('}');
    }
    s.push_str("],\"more\":");
    let more = if total > MAX_ROWS {
        format!("{} more: type in the filter to narrow the list", total - MAX_ROWS)
    } else {
        String::new()
    };
    push_json_str(&mut s, &more);
    s.push_str(",\"empty\":");
    let empty = if !paths.trim().is_empty() && total == 0 {
        "No audio files match"
    } else {
        ""
    };
    push_json_str(&mut s, empty);
    s.push('}');
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    fn mt(key: &str, name: &str, oscs: &[usize]) -> MissingTable {
        MissingTable {
            key: key.into(),
            name: name.into(),
            oscs: oscs.to_vec(),
        }
    }

    #[test]
    fn names_and_keys_drop_folders_extensions_case_and_extra_spaces() {
        assert_eq!(table_name("Lib/Acid/OV.FM - Phreak.wav"), "OV.FM - Phreak");
        assert_eq!(table_name("C:\\Tables\\Grit.WAV"), "Grit");
        assert_eq!(table_key("Lib/OV.FM  -  Phreak.wav"), "ov.fm - phreak");
        assert_eq!(table_key("OV.FM - Phreak"), table_key("other/ov.fm - phreak.flac"));
    }

    #[test]
    fn tables_group_by_name_over_the_enabled_oscillators_only() {
        let named = vec![
            (0, "Lib/Phreak.wav".to_string()),
            (1, "Other/phreak.wav".to_string()),
            (2, "Lib/Grit.wav".to_string()),
        ];
        assert_eq!(
            group(&named, |_| true),
            vec![mt("phreak", "Phreak", &[0, 1]), mt("grit", "Grit", &[2])]
        );
        assert_eq!(group(&named, |o| o == 1), vec![mt("phreak", "phreak", &[1])]);
        assert!(group(&named, |_| false).is_empty());
    }

    #[test]
    fn labels_name_the_oscillators_and_the_table() {
        assert_eq!(label(&mt("p", "OV.FM - Phreak", &[0, 1])), "A, B use 'OV.FM - Phreak'");
        assert_eq!(label(&mt("g", "Grit", &[2])), "C uses 'Grit'");
    }

    #[test]
    fn the_report_member_reads_back() {
        let list = vec![
            mt("ov.fm - phreak", "OV.FM - Phreak", &[0, 1]),
            mt("g\"x", "G\"x", &[2]),
        ];
        let text = to_json(&list);
        assert!(text.contains(r#""label":"A, B use 'OV.FM - Phreak'""#), "{text}");
        assert_eq!(from_json(&text), list);
    }

    #[test]
    fn every_unanswered_table_is_a_row_of_one_prompt_asking_for_an_upload() {
        let missing = to_json(&[mt("phreak", "Phreak", &[0, 1]), mt("grit", "Grit", &[2])]);
        let out = plan(&missing, "[]", "");
        assert!(
            out.starts_with(r#"{"load":[],"prompt":{"title":"WAVETABLES NOT FOUND""#),
            "{out}"
        );
        assert!(out.contains("Please upload the needed tables (wavetables)"), "{out}");
        assert!(
            out.contains(r#"{"key":"phreak","name":"Phreak","label":"A, B use 'Phreak'","choose":"Choose file…"}"#),
            "{out}"
        );
        assert!(out.contains(r#""label":"C uses 'Grit'""#), "{out}");
        assert!(out.ends_with(r#"],"keep":"Keep substitute"}}"#), "{out}");
        assert_eq!(plan("[]", "[]", ""), r#"{"load":[],"prompt":null}"#);
    }

    #[test]
    fn a_remembered_or_same_named_table_loads_into_every_oscillator_without_asking() {
        let missing = to_json(&[mt("phreak", "Phreak", &[0, 1]), mt("grit", "Grit", &[2])]);
        let lib = r#"[{"id":900004,"name":"my upload"},{"id":900007,"name":"Grit","frames":64}]"#;
        let answers = remember("", "Lib/Phreak.wav", 900004);
        assert_eq!(answers, "phreak\t900004\n");
        let out = plan(&missing, lib, &answers);
        assert_eq!(
            out,
            r#"{"load":[{"osc":0,"id":900004},{"osc":1,"id":900004},{"osc":2,"id":900007}],"prompt":null}"#
        );
        let gone = plan(&missing, r#"[{"id":900007,"name":"Grit"}]"#, &answers);
        assert!(
            gone.contains(r#""label":"A, B use 'Phreak'""#),
            "an answer whose table was removed asks again: {gone}"
        );
        assert_eq!(
            remember(&answers, "PHREAK", 900009),
            "phreak\t900009\n",
            "a later answer replaces one"
        );
    }

    #[test]
    fn the_search_lists_audio_files_best_match_first_and_filters_by_words() {
        let paths = "Packs/Acid/OV.FM - Phreak.wav\nPacks/Acid/readme.txt\nPacks/Other/Phreak Lead 2.wav\nPacks/Zz.flac\nPacks/acid/grit.aif";
        let out = search("OV.FM - Phreak", paths, "");
        let order: Vec<usize> = ["\"index\":0", "\"index\":2", "\"index\":4", "\"index\":3"]
            .iter()
            .map(|k| out.find(k).unwrap_or_else(|| panic!("{k} missing in {out}")))
            .collect();
        assert!(order.windows(2).all(|w| w[0] < w[1]), "{out}");
        assert!(!out.contains("\"index\":1"), "only audio files: {out}");
        assert!(
            out.contains(r#"{"index":0,"name":"OV.FM - Phreak.wav","folder":"Packs/Acid","match":"same name"}"#),
            "{out}"
        );
        assert!(out.contains(r#""title":"FIND 'OV.FM - Phreak'""#), "{out}");
        let filtered = search("OV.FM - Phreak", paths, "acid");
        assert!(
            filtered.contains("\"index\":0") && filtered.contains("\"index\":4"),
            "{filtered}"
        );
        assert!(
            !filtered.contains("\"index\":2") && !filtered.contains("\"index\":3"),
            "{filtered}"
        );
        assert!(search("x", paths, "nothing").contains(r#""empty":"No audio files match""#));
        assert!(search("x", "", "").contains(r#""rows":[],"more":"","empty":"""#));
    }
}

//! One import run: files and folders (with their relative paths) and zip archives in, one result per
//! preset or shape out. Chooses each file's kind, skips other files and duplicates, names and
//! categorises what it keeps, and writes the per-item result the UI draws.

use super::value::js_num;
use super::{detect, group, import, json, shape_points, shape_report, zip, Error, Imported, Kind, MAX_IMPORT_BYTES};
use alloc::collections::VecDeque;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt::Write;

/// Presets and shapes kept per run.
pub const MAX_ITEMS: usize = 2048;
/// Largest zip archive read.
pub const MAX_ARCHIVE_BYTES: usize = 256 << 20;
const NAME_LEN: usize = 48;
const IMPORT_EXTS: &[&str] = &["serumpreset", "fxp", "xfershape", "shp", "zip"];
const OTHER_EXTS: &[&str] = &[
    "wav",
    "aif",
    "aiff",
    "flac",
    "mp3",
    "ogg",
    "m4a",
    "mid",
    "midi",
    "txt",
    "md",
    "pdf",
    "png",
    "jpg",
    "jpeg",
    "gif",
    "json",
    "html",
    "url",
    "exe",
    "dmg",
    "dll",
    "vst3",
    "component",
];
const SHAPE_NAME_LEN: usize = 32;
const ERROR_LEN: usize = 160;

enum Src {
    Bytes(Vec<u8>),
    Zip(usize, zip::Entry),
    Failed(Error),
}

struct Pending {
    path: String,
    src: Src,
}

/// The result of one item: report JSON, the patch text of a preset, and the PCM buffers the JSON
/// refers to (embedded tables as `frames` x `cycle` samples, samples at their rate).
pub struct Output {
    pub json: String,
    pub patch: Option<String>,
    pub bufs: Vec<Vec<f32>>,
}

#[derive(Default)]
pub struct Batch {
    queue: VecDeque<Pending>,
    archives: Vec<Vec<u8>>,
    names: Vec<(Kind, String)>,
    hashes: Vec<u64>,
    kept: usize,
    skipped: usize,
    duplicates: usize,
    over_limit: usize,
}

fn fnv1a(b: &[u8]) -> u64 {
    b.iter().fold(0xcbf2_9ce4_8422_2325, |h, &c| {
        (h ^ c as u64).wrapping_mul(0x100_0000_01b3)
    })
}

fn error(code: &'static str, message: impl Into<String>) -> Error {
    Error {
        code,
        message: message.into(),
    }
}

fn strip_ext(s: &str) -> &str {
    match s.rfind('.') {
        Some(i) => &s[..i],
        None => s,
    }
}

impl Batch {
    pub fn new() -> Self {
        Self::default()
    }

    /// Queues one picked file (`path` relative to the picked folder, or just its name). Zip archives are
    /// opened here and queue their entries under `<archive name>/<entry path>`. Returns the queue length.
    pub fn add(&mut self, path: &str, bytes: Vec<u8>) -> usize {
        let path = path.replace('\\', "/");
        if !zip::is_zip(&bytes) {
            self.queue.push_back(Pending {
                path,
                src: Src::Bytes(bytes),
            });
            return self.queue.len();
        }
        if bytes.len() > MAX_ARCHIVE_BYTES {
            let e = error("size", format!("Archive is too large ({} MB)", super::mb(bytes.len())));
            self.queue.push_back(Pending {
                path,
                src: Src::Failed(e),
            });
            return self.queue.len();
        }
        match zip::entries(&bytes) {
            Ok(list) => {
                let a = self.archives.len();
                let root = strip_ext(&path).to_string();
                for e in list.into_iter().filter(|e| !is_metadata(&e.path)) {
                    let p = format!("{}/{}", root, e.path);
                    self.queue.push_back(Pending {
                        path: p,
                        src: Src::Zip(a, e),
                    });
                }
                self.archives.push(bytes);
            }
            Err(e) => self.queue.push_back(Pending {
                path,
                src: Src::Failed(error("zip", capitalise(e))),
            }),
        }
        self.queue.len()
    }

    /// Whether a picked file of `size` bytes is worth reading; the others are counted as skipped unread.
    pub fn wants(&mut self, path: &str, size: usize) -> bool {
        let ext = path
            .rsplit_once('.')
            .map(|(_, e)| e.to_ascii_lowercase())
            .unwrap_or_default();
        let keep = IMPORT_EXTS.contains(&ext.as_str())
            || (!OTHER_EXTS.contains(&ext.as_str()) && size <= MAX_IMPORT_BYTES && !is_metadata(path));
        if !keep {
            self.skipped += 1;
        }
        keep
    }

    pub fn pending(&self) -> usize {
        self.queue.len()
    }

    /// Imports the next preset or shape; `None` once the queue is empty.
    pub fn next_item(&mut self) -> Option<Output> {
        while let Some(p) = self.queue.pop_front() {
            let bytes = match p.src {
                Src::Bytes(b) => b,
                Src::Zip(a, e) => match zip::read(&self.archives[a], &e, MAX_IMPORT_BYTES) {
                    Ok(b) => b,
                    Err(e) => return Some(self.failed(&p.path, Kind::Preset, error("zip", capitalise(e)))),
                },
                Src::Failed(e) => return Some(self.failed(&p.path, Kind::Preset, e)),
            };
            if self.queue.iter().all(|q| !matches!(q.src, Src::Zip(..))) {
                self.archives.clear();
            }
            let Some(kind) = detect(&bytes, &p.path) else {
                self.skipped += 1;
                continue;
            };
            let h = fnv1a(&bytes);
            if self.hashes.contains(&h) {
                self.duplicates += 1;
                continue;
            }
            if self.kept >= MAX_ITEMS {
                self.over_limit += 1;
                continue;
            }
            self.hashes.push(h);
            self.kept += 1;
            if bytes.len() > MAX_IMPORT_BYTES {
                let e = error("size", format!("File is too large ({} MB)", super::mb(bytes.len())));
                return Some(self.failed(&p.path, kind, e));
            }
            return Some(match import(&bytes, kind) {
                Ok(item) => self.output(&p.path, kind, item, &super::header_meta(&bytes)),
                Err(e) => self.failed(&p.path, kind, e),
            });
        }
        None
    }

    /// Lines for what the run left out.
    pub fn summary(&self) -> Vec<String> {
        let mut out = Vec::new();
        let plural = |n: usize| if n == 1 { "" } else { "s" };
        if self.skipped > 0 {
            out.push(format!(
                "{} file{} of other types skipped",
                self.skipped,
                plural(self.skipped)
            ));
        }
        if self.duplicates > 0 {
            out.push(format!(
                "{} duplicate file{} skipped",
                self.duplicates,
                plural(self.duplicates)
            ));
        }
        if self.over_limit > 0 {
            out.push(format!(
                "{} file{} left out: only {} per import",
                self.over_limit,
                plural(self.over_limit),
                MAX_ITEMS
            ));
        }
        out
    }

    pub fn summary_json(&self) -> String {
        let mut s = String::from("{\"kept\":");
        let _ = write!(s, "{},\"lines\":", self.kept);
        push_list(&mut s, &self.summary());
        s.push('}');
        s
    }

    fn unique_name(&mut self, path: &str, kind: Kind) -> String {
        let max = if kind == Kind::Shape { SHAPE_NAME_LEN } else { NAME_LEN };
        let base = base_name(path, max);
        let mut name = base.clone();
        let mut n = 2;
        while self.names.iter().any(|(k, s)| *k == kind && *s == name) {
            let suffix = format!(" {}", n);
            let keep: String = base.chars().take(max.saturating_sub(suffix.len())).collect();
            name = format!("{}{}", keep.trim_end(), suffix);
            n += 1;
        }
        self.names.push((kind, name.clone()));
        name
    }

    fn head(&mut self, path: &str, kind: Kind, tag: &str) -> String {
        let name = self.unique_name(path, kind);
        let mut s = String::from("{\"kind\":");
        json::push_str(&mut s, tag);
        s.push_str(",\"name\":");
        json::push_str(&mut s, &name);
        s.push_str(",\"category\":");
        json::push_str(&mut s, &category(path, &name));
        s.push_str(",\"path\":");
        json::push_str(&mut s, path);
        s
    }

    fn failed(&mut self, path: &str, kind: Kind, e: Error) -> Output {
        let mut s = self.head(path, kind, "error");
        s.push_str(",\"error\":");
        json::push_str(&mut s, &e.message.chars().take(ERROR_LEN).collect::<String>());
        s.push('}');
        Output {
            json: s,
            patch: None,
            bufs: Vec::new(),
        }
    }

    fn output(&mut self, path: &str, kind: Kind, item: Imported, meta: &super::HeaderMeta) -> Output {
        match item {
            Imported::Shape(g) => {
                let mut s = self.head(path, kind, "shape");
                let (mapped, approx) = shape_report(&g);
                let _ = write!(s, ",\"mapped\":{},\"approx\":", mapped);
                push_list(&mut s, &group(&approx));
                s.push_str(
                    ",\"dropped\":[],\"notes\":[\"saved as a user LFO shape (LFO editor, User folder)\"],\"points\":[",
                );
                for (i, p) in shape_points(&g).iter().enumerate() {
                    let sep = if i == 0 { "" } else { "," };
                    let _ = write!(s, "{}[{},{},{}]", sep, js_num(p[0]), js_num(p[1]), js_num(p[2]));
                }
                s.push_str("]}");
                Output {
                    json: s,
                    patch: None,
                    bufs: Vec::new(),
                }
            }
            Imported::Preset(m) => {
                let mut s = self.head(path, kind, "preset");
                s.push_str(",\"author\":");
                json::push_str(&mut s, &meta.author);
                s.push_str(",\"description\":");
                json::push_str(&mut s, &meta.description);
                s.push_str(",\"tags\":");
                push_list(&mut s, &meta.tags);
                let r = &m.report;
                let _ = write!(s, ",\"mapped\":{},\"approx\":", r.mapped());
                push_list(&mut s, &group(&r.approximated));
                s.push_str(",\"dropped\":");
                push_list(&mut s, &group(&r.unsupported));
                let _ = write!(
                    s,
                    ",\"approxCount\":{},\"droppedCount\":{}",
                    r.approximated.len(),
                    r.unsupported.len()
                );
                let mut bufs = Vec::new();
                s.push_str(",\"wavetables\":[");
                for (i, (osc, f)) in m.wavetables.iter().filter(|w| w.0 < 3 && w.1.count > 0).enumerate() {
                    let _ = write!(
                        s,
                        "{}{{\"osc\":{},\"buf\":{},\"frames\":{},\"cycle\":{}}}",
                        if i == 0 { "" } else { "," },
                        osc,
                        bufs.len(),
                        f.count,
                        crate::assets::wavetable::FRAME
                    );
                    bufs.push(f.data[..f.count * crate::assets::wavetable::FRAME].to_vec());
                }
                s.push_str("],\"samples\":[");
                for (i, smp) in m.samples.iter().filter(|x| x.osc < 3 && !x.pcm.is_empty()).enumerate() {
                    let sep = if i == 0 { "" } else { "," };
                    let _ = write!(
                        s,
                        "{}{{\"osc\":{},\"buf\":{},\"rate\":{}}}",
                        sep,
                        smp.osc,
                        bufs.len(),
                        js_num(smp.rate)
                    );
                    bufs.push(smp.pcm.clone());
                }
                s.push_str("],\"missing\":");
                s.push_str(&super::missing::to_json(&super::missing_tables(&m)));
                s.push('}');
                Output {
                    json: s,
                    patch: Some(super::patch_text(&m)),
                    bufs,
                }
            }
        }
    }
}

fn push_list(s: &mut String, items: &[String]) {
    s.push('[');
    for (i, t) in items.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        json::push_str(s, t);
    }
    s.push(']');
}

fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}

/// macOS resource forks and folder metadata inside archives.
fn is_metadata(path: &str) -> bool {
    path.starts_with("__MACOSX/")
        || path
            .rsplit('/')
            .next()
            .is_some_and(|b| b.starts_with("._") || b == ".DS_Store")
}

/// File name without folders and extension, control characters removed, trimmed, at most `max` characters.
pub fn base_name(path: &str, max: usize) -> String {
    let base = strip_ext(path.rsplit(['/', '\\']).next().unwrap_or(""));
    let clean: String = base.chars().filter(|c| (*c as u32) >= 0x20).collect();
    let cut: String = clean.trim().chars().take(max).collect();
    if cut.is_empty() {
        "Imported".to_string()
    } else {
        cut
    }
}

const CATEGORIES: &[(&str, &[&str])] = &[
    (
        "Bass",
        &["bass", "basses", "ba", "bs", "bas", "sub", "subs", "reese", "808"],
    ),
    ("Lead", &["lead", "leads", "ld", "lds"]),
    ("Pad", &["pad", "pads", "pd"]),
    ("Pluck", &["pluck", "plucks", "pl", "plk"]),
    ("Keys", &["keys", "key", "ky", "kys", "piano", "organ", "ep"]),
    ("Arp", &["arp", "arps", "ar", "arpeggio"]),
    ("Sequence", &["seq", "sequence", "sequences", "sq", "sqn"]),
    ("Chord", &["chord", "chords", "ch", "chd", "stab", "stabs"]),
    ("Synth", &["synth", "synths", "sy", "syn"]),
    ("FX", &["fx", "sfx", "effect", "effects", "riser", "risers"]),
    ("Drum", &["drum", "drums", "dr", "perc", "percussion", "kick", "kicks"]),
    ("Vocal", &["vocal", "vocals", "vox", "vx", "voice"]),
    (
        "Atmosphere",
        &[
            "atmosphere",
            "atmospheres",
            "atmos",
            "atmo",
            "atm",
            "ambient",
            "texture",
            "textures",
            "tx",
        ],
    ),
    ("Bell", &["bell", "bells", "bl"]),
    ("Brass", &["brass", "br"]),
    ("Strings", &["strings", "string", "str"]),
];

const GENERIC_FOLDERS: &[&str] = &[
    "presets",
    "preset",
    "user",
    "factory",
    "serum",
    "serum 2",
    "serum2",
    "serum presets",
    "serum 2 presets",
    "lfo shapes",
    "lfos",
    "shapes",
    "imported",
    "patches",
    "sounds",
];

fn known_category(word: &str) -> Option<&'static str> {
    let w = word.trim().to_ascii_lowercase();
    CATEGORIES
        .iter()
        .find(|(_, aliases)| aliases.contains(&w.as_str()))
        .map(|c| c.0)
}

/// Category from the nearest folder naming one, then the preset name's prefix ("BA Wobble", "[LD] Saw",
/// "PAD_Air"), then the nearest folder that is not a generic one, else "Imported".
pub fn category(path: &str, name: &str) -> String {
    let mut dirs: Vec<&str> = path.split('/').filter(|d| !d.trim().is_empty()).collect();
    dirs.pop();
    if let Some(c) = dirs.iter().rev().find_map(|d| known_category(d)) {
        return c.into();
    }
    let token = name
        .trim_start_matches(['[', '('])
        .split([' ', '_', '-', ']', ')', '.'])
        .next()
        .unwrap_or("");
    if let Some(c) = known_category(token) {
        return c.into();
    }
    dirs.iter()
        .rev()
        .map(|d| d.trim())
        .find(|d| !GENERIC_FOLDERS.contains(&d.to_ascii_lowercase().as_str()) && !d.contains('.'))
        .map_or_else(|| "Imported".to_string(), |d| d.chars().take(24).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_follow_js_rules() {
        assert_eq!(base_name("Presets/Bass/Wobble 1.SerumPreset", 48), "Wobble 1");
        assert_eq!(base_name("C:\\x\\ Odd\u{1}Name .fxp", 48), "OddName");
        assert_eq!(base_name("folder/.fxp", 48), "Imported");
        assert_eq!(base_name("a.b.c", 48), "a.b");
        assert_eq!(base_name(&"x".repeat(60), 48).len(), 48);
    }

    #[test]
    fn categories_from_folders_then_prefix() {
        assert_eq!(
            category("Serum 2 Presets/Presets/User/Basses/Growl.SerumPreset", "Growl"),
            "Bass"
        );
        assert_eq!(category("Pack/Leads/Bass Lead.SerumPreset", "Bass Lead"), "Lead");
        assert_eq!(category("Presets/BA Wobble.SerumPreset", "BA Wobble"), "Bass");
        assert_eq!(category("[PD] Air.fxp", "[PD] Air"), "Pad");
        assert_eq!(category("My Pack/Presets/Thing.SerumPreset", "Thing"), "My Pack");
        assert_eq!(category("Presets/Thing.SerumPreset", "Thing"), "Imported");
        assert_eq!(category("Thing.fxp", "PAD_Thing"), "Pad");
    }

    #[test]
    fn duplicate_names_get_a_number() {
        let mut b = Batch::new();
        assert_eq!(b.unique_name("a/Init.SerumPreset", Kind::Preset), "Init");
        assert_eq!(b.unique_name("b/Init.SerumPreset", Kind::Preset), "Init 2");
        assert_eq!(b.unique_name("c/Init.SerumPreset", Kind::Preset), "Init 3");
        assert_eq!(b.unique_name("Init.XferShape", Kind::Shape), "Init");
        let long = format!("{}.fxp", "y".repeat(48));
        b.unique_name(&long, Kind::Preset);
        let second = b.unique_name(&long, Kind::Preset);
        assert_eq!((second.len(), second.ends_with(" 2")), (48, true));
    }

    #[test]
    fn preset_items_carry_their_wavetables_at_their_own_frame_count() {
        let path = super::super::std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("fixtures")
            .join("fixture.SerumPreset");
        let bytes = super::super::std::fs::read(path).unwrap();
        let kind = detect(&bytes, "fixture.SerumPreset").unwrap();
        let Ok(Imported::Preset(m)) = import(&bytes, kind) else {
            panic!("the fixture is a preset")
        };
        assert!(!m.wavetables.is_empty());
        let mut b = Batch::new();
        b.add("fixture.SerumPreset", bytes);
        let out = b.next_item().unwrap();
        for (i, (osc, f)) in m.wavetables.iter().enumerate() {
            assert!((1..=256).contains(&f.count), "{}", f.count);
            let entry = format!("{{\"osc\":{osc},\"buf\":{i},\"frames\":{},\"cycle\":2048}}", f.count);
            assert!(out.json.contains(&entry), "{}", out.json);
            assert_eq!(out.bufs[i], f.data[..f.count * 2048]);
        }
        assert!(!out.json.contains("to 16 frames"), "{}", out.json);
        b.add("shape.XferShape", b"garbage".to_vec());
        assert!(b.next_item().unwrap().bufs.is_empty());
    }

    fn cbor_text(c: &mut Vec<u8>, s: &str) {
        if s.len() < 24 {
            c.push(0x60 | s.len() as u8);
        } else {
            c.extend_from_slice(&[0x78, s.len() as u8]);
        }
        c.extend_from_slice(s.as_bytes());
    }

    /// Oscillator `o` (enabled or not) playing the table at `path`, as a CBOR map entry.
    fn cbor_osc(c: &mut Vec<u8>, o: usize, on: bool, path: &str) {
        cbor_text(c, &format!("Oscillator{o}"));
        c.push(0xa2);
        cbor_text(c, "plainParams");
        c.push(0xa1);
        cbor_text(c, "kParamEnable");
        c.push(0xfb);
        c.extend_from_slice(&(if on { 1.0f64 } else { 0.0 }).to_be_bytes());
        cbor_text(c, &format!("WTOsc{o}"));
        c.push(0xa1);
        cbor_text(c, "relativePathToWT");
        cbor_text(c, path);
    }

    #[test]
    fn preset_items_name_the_tables_their_enabled_oscillators_need() {
        let mut c = Vec::from([0xa3]);
        cbor_osc(&mut c, 0, true, "Lib/Acid/OV.FM - Phreak.wav");
        cbor_osc(&mut c, 1, true, "Other/ov.fm - phreak.wav");
        cbor_osc(&mut c, 2, false, "Lib/Grit.wav");
        let bytes = super::super::survey::tests::container("{}", &c);
        let mut b = Batch::new();
        b.add("Lead", bytes);
        let out = b.next_item().unwrap();
        assert!(
            out.json.ends_with(
                r#","missing":[{"key":"ov.fm - phreak","name":"OV.FM - Phreak","oscs":[0,1],"label":"A, B use 'OV.FM - Phreak'"}]}"#
            ),
            "{}",
            out.json
        );
        let mut c = Vec::from([0xa1]);
        cbor_osc(&mut c, 0, true, "Tables/Basic Shapes.wav");
        let bytes = super::super::survey::tests::container("{}", &c);
        b.add("Init", bytes);
        let out = b.next_item().unwrap();
        assert!(
            out.json.ends_with(r#","missing":[]}"#),
            "a table we have asks for nothing: {}",
            out.json
        );
    }

    #[test]
    fn skips_other_files_and_duplicates() {
        let mut b = Batch::new();
        b.add("notes.txt", b"hello".to_vec());
        b.add("x.SerumPreset", b"garbage".to_vec());
        b.add("y.SerumPreset", b"garbage".to_vec());
        let out = b.next_item().unwrap();
        assert!(out.json.contains("\"kind\":\"error\""), "{}", out.json);
        assert!(
            out.json.contains("Not a reference preset file (too short)"),
            "{}",
            out.json
        );
        assert!(b.next_item().is_none());
        assert_eq!(
            b.summary(),
            ["1 file of other types skipped", "1 duplicate file skipped"]
        );
    }

    #[test]
    fn leaves_media_and_metadata_unread() {
        let mut b = Batch::new();
        assert!(b.wants("Pack/Bass/A.SerumPreset", 9 << 20));
        assert!(b.wants("Pack/odd.bin", 100));
        assert!(!b.wants("Pack/Tables/Saw.wav", 100));
        assert!(!b.wants("Pack/huge.bin", MAX_IMPORT_BYTES + 1));
        assert!(!b.wants("Pack/._A.SerumPreset.bin", 10));
        assert_eq!(b.summary(), ["3 files of other types skipped"]);
    }

    #[test]
    fn opens_zip_archives() {
        let z = zip::tests::build(&[
            ("Leads/A.SerumPreset", b"bad one", true),
            ("__MACOSX/Leads/._A.SerumPreset", b"meta", false),
            ("readme.txt", b"hi", false),
        ]);
        let mut b = Batch::new();
        assert_eq!(b.add("Pack.zip", z), 2);
        let out = b.next_item().unwrap();
        assert!(
            out.json.contains("\"path\":\"Pack/Leads/A.SerumPreset\""),
            "{}",
            out.json
        );
        assert!(out.json.contains("\"category\":\"Lead\""), "{}", out.json);
        assert!(b.next_item().is_none());
        assert_eq!(b.summary(), ["1 file of other types skipped"]);
        b.add("Broken.zip", b"PK\x03\x04 nothing else".to_vec());
        assert!(b.next_item().unwrap().json.contains("Zip archive has no directory"));
    }
}

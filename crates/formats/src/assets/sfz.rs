//! SFZ instrument files, read from the format reference at sfzformat.com: `<control>`, `<global>`,
//! `<master>`, `<group>` and `<region>` headers, each lower header inheriting the opcodes above it and
//! overriding them with its own; `#define $NAME value` and `#include "file"` (paths relative to the
//! main file); `//` and `/* */` comments; values that run to the next opcode or header (sample paths
//! may hold spaces). Note names are IPN with C4 = MIDI 60.
//!
//! Opcodes read: `default_path` (control); per region `sample`, `key`, `lokey`, `hikey`, `lovel`,
//! `hivel`, `pitch_keycenter` (a note or `sample`), `tune`, `transpose`, `volume`, `pan`, `offset`,
//! `end`, `loop_mode`, `loop_start`, `loop_end`, `ampeg_delay` / `attack` / `hold` / `decay` /
//! `sustain` / `release`, the round robin opcodes `seq_length`, `seq_position`, `lorand`, `hirand`
//! and `amp_veltrack`. Every other opcode and header is listed once per file as not supported.

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

/// Nesting depth of `#include`.
pub const MAX_INCLUDE_DEPTH: usize = 8;
/// Regions read per instrument.
pub const MAX_REGIONS: usize = 4096;
/// Largest SFZ text read, including what it includes.
pub const MAX_TEXT: usize = 4 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyCenter {
    Note(u8),
    /// `pitch_keycenter=sample`: the sample file's root note (MIDI 0 when it has none).
    FromSample,
}

/// Loop mode as written; `None` takes the sample's own (looped when the file defines a loop).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoopMode {
    NoLoop = 0,
    OneShot = 1,
    Continuous = 2,
    Sustain = 3,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Region {
    /// The sample's path inside the imported tree.
    pub sample: String,
    pub lokey: u8,
    pub hikey: u8,
    pub lovel: u8,
    pub hivel: u8,
    pub keycenter: KeyCenter,
    pub transpose: i32,
    pub tune: i32,
    pub volume: f32,
    pub pan: f32,
    pub offset: u32,
    /// Inclusive last frame.
    pub end: Option<u32>,
    pub loop_mode: Option<LoopMode>,
    pub loop_start: Option<u32>,
    /// Inclusive.
    pub loop_end: Option<u32>,
    /// ampeg delay, attack, hold, decay (s), sustain (%), release (s).
    pub ampeg: [f32; 6],
    /// Round robin: plays on note `seq_position` of every `seq_length` that matches the region.
    pub seq_length: u32,
    pub seq_position: u32,
    /// Plays when the note's random draw (0..1) falls in `lorand..hirand`.
    pub lorand: f32,
    pub hirand: f32,
    /// Velocity tracking, %: 100 makes the level follow velocity squared.
    pub amp_veltrack: f32,
}

#[derive(Debug, Default)]
pub struct Sfz {
    pub regions: Vec<Region>,
    /// Opcodes and headers not supported, each once, in the order met.
    pub unsupported: Vec<String>,
    /// What was read differently from the file, or left out, each once.
    pub notes: Vec<String>,
}

/// Opens a path inside the imported tree.
pub type Open<'a> = &'a mut dyn FnMut(&str) -> Option<Vec<u8>>;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Level {
    Control,
    Global,
    Master,
    Group,
    Region,
    /// A header this reader does not support: its opcodes are skipped.
    Other,
}

type Ops = Vec<(String, String)>;

struct Reader<'a> {
    main_dir: String,
    open: Open<'a>,
    defines: Vec<(String, String)>,
    level: Level,
    control: Ops,
    global: Ops,
    master: Ops,
    group: Ops,
    region: Option<Ops>,
    out: Sfz,
    text_read: usize,
}

const SUPPORTED: &[&str] = &[
    "sample",
    "key",
    "lokey",
    "hikey",
    "lovel",
    "hivel",
    "pitch_keycenter",
    "tune",
    "transpose",
    "volume",
    "pan",
    "offset",
    "end",
    "loop_mode",
    "loop_start",
    "loop_end",
    "ampeg_delay",
    "ampeg_attack",
    "ampeg_hold",
    "ampeg_decay",
    "ampeg_sustain",
    "ampeg_release",
    "seq_length",
    "seq_position",
    "lorand",
    "hirand",
    "amp_veltrack",
];

/// Directory part of a path, with its trailing slash ("" at the root).
pub fn dir_of(path: &str) -> &str {
    match path.rfind('/') {
        Some(i) => &path[..=i],
        None => "",
    }
}

/// `rel` resolved against `dir` inside the imported tree: backslashes become slashes, `.` and `..`
/// are applied; `None` for an absolute path or one that climbs out of the tree.
pub fn resolve(dir: &str, rel: &str) -> Option<String> {
    let rel = rel.trim().replace('\\', "/");
    let b = rel.as_bytes();
    let drive = b.len() >= 2 && b[1] == b':' && b[0].is_ascii_alphabetic();
    if rel.is_empty() || rel.starts_with('/') || drive {
        return None;
    }
    let mut parts: Vec<&str> = dir.split('/').filter(|p| !p.is_empty()).collect();
    for p in rel.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            p => parts.push(p),
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// IPN note name (`c4` = 60, `c#4`, `db4`, `c-1` = 0) or number.
pub fn note_value(v: &str) -> Option<i32> {
    let v = v.trim();
    if let Ok(n) = v.parse::<i32>() {
        return Some(n);
    }
    let lower = v.to_ascii_lowercase();
    let mut c = lower.chars();
    let pc = match c.next()? {
        'c' => 0,
        'd' => 2,
        'e' => 4,
        'f' => 5,
        'g' => 7,
        'a' => 9,
        'b' => 11,
        _ => return None,
    };
    let rest: String = c.collect();
    let (acc, oct) = match rest.chars().next()? {
        '#' => (1, &rest[1..]),
        'b' => (-1, &rest[1..]),
        _ => (0, &rest[..]),
    };
    let oct = oct.parse::<i32>().ok()?;
    Some((oct + 1) * 12 + pc + acc)
}

fn strip_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    loop {
        let line = rest.find("//");
        let block = rest.find("/*");
        let line_first = match (line, block) {
            (Some(l), Some(b)) => l < b,
            (Some(_), None) => true,
            _ => false,
        };
        match (line, block) {
            (Some(l), _) if line_first => {
                out.push_str(&rest[..l]);
                rest = rest[l..].find('\n').map_or("", |e| &rest[l + e..]);
            }
            (_, Some(b)) => {
                out.push_str(&rest[..b]);
                out.push(' ');
                rest = rest[b + 2..].find("*/").map_or("", |e| &rest[b + 2 + e + 2..]);
            }
            _ => {
                out.push_str(rest);
                return out;
            }
        }
    }
}

fn is_name(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

/// Where the next opcode (`name=`) or header starts after `from` in `line`, else the line's end.
fn value_end(line: &str, from: usize) -> usize {
    let b = line.as_bytes();
    let mut i = from;
    while i < b.len() {
        if b[i] == b'<' {
            return i;
        }
        if b[i].is_ascii_whitespace() {
            let start = i + 1 + line[i + 1..].len() - line[i + 1..].trim_start().len();
            if start < b.len() {
                if b[start] == b'<' {
                    return i;
                }
                if let Some(eq) = line[start..].find('=') {
                    let word = &line[start..start + eq];
                    if is_name(word) {
                        return i;
                    }
                }
            }
            i = start.max(i + 1);
            continue;
        }
        i += 1;
    }
    b.len()
}

impl Reader<'_> {
    fn unsupported(&mut self, what: String) {
        if !self.out.unsupported.contains(&what) {
            self.out.unsupported.push(what);
        }
    }

    fn note(&mut self, what: String) {
        if !self.out.notes.contains(&what) {
            self.out.notes.push(what);
        }
    }

    fn expand(&self, line: &str) -> String {
        let mut s = line.to_string();
        for (k, v) in &self.defines {
            if s.contains(k.as_str()) {
                s = s.replace(k.as_str(), v);
            }
        }
        s
    }

    fn file(&mut self, text: &str, depth: usize) {
        let text = strip_comments(text);
        for raw in text.lines() {
            let line = raw.trim();
            if let Some(d) = line.strip_prefix("#define") {
                let mut it = d.trim().splitn(2, char::is_whitespace);
                if let (Some(name), Some(value)) = (it.next(), it.next()) {
                    if name.starts_with('$') && name.len() > 1 {
                        self.defines.retain(|(k, _)| k != name);
                        self.defines.push((name.to_string(), value.trim().to_string()));
                        // longest first, so $AB is not read as $A followed by B
                        self.defines.sort_by(|a, b| b.0.len().cmp(&a.0.len()));
                    }
                }
                continue;
            }
            if let Some(inc) = line.strip_prefix("#include") {
                self.include(inc, depth);
                continue;
            }
            if line.starts_with('#') {
                self.unsupported(line.split_whitespace().next().unwrap_or("#").to_string());
                continue;
            }
            let line = self.expand(line);
            self.tokens(&line);
        }
    }

    fn include(&mut self, arg: &str, depth: usize) {
        let arg = arg.trim();
        let Some(name) = arg.strip_prefix('"').and_then(|a| a.split('"').next()) else {
            self.note(format!("#include without a quoted path skipped: {arg}"));
            return;
        };
        if depth >= MAX_INCLUDE_DEPTH {
            self.note(format!(
                "#include \"{name}\" skipped: more than {MAX_INCLUDE_DEPTH} levels deep"
            ));
            return;
        }
        let Some(path) = resolve(&self.main_dir, name) else {
            self.note(format!(
                "#include \"{name}\" skipped: the path leaves the imported folder"
            ));
            return;
        };
        match (self.open)(&path) {
            Some(b) if self.text_read + b.len() <= MAX_TEXT => {
                self.text_read += b.len();
                let text = String::from_utf8_lossy(&b).into_owned();
                self.file(&text, depth + 1);
            }
            Some(_) => self.note(format!("#include \"{name}\" skipped: the instrument text is too large")),
            None => self.note(format!("#include \"{name}\" skipped: not in the imported files")),
        }
    }

    fn tokens(&mut self, line: &str) {
        let b = line.as_bytes();
        let mut i = 0;
        while i < b.len() {
            if b[i].is_ascii_whitespace() {
                i += 1;
                continue;
            }
            if b[i] == b'<' {
                let Some(close) = line[i..].find('>') else {
                    return;
                };
                self.header(&line[i + 1..i + close]);
                i += close + 1;
                continue;
            }
            let Some(eq) = line[i..].find('=') else {
                return;
            };
            let name = line[i..i + eq].trim();
            if !is_name(name) {
                // not an opcode: skip the word
                i += line[i..].find(char::is_whitespace).unwrap_or(b.len() - i);
                continue;
            }
            let vs = i + eq + 1;
            let ve = value_end(line, vs);
            self.opcode(name, line[vs..ve].trim());
            i = ve;
        }
    }

    fn header(&mut self, name: &str) {
        self.flush();
        self.level = match name.trim() {
            "control" => Level::Control,
            "global" => {
                self.global.clear();
                self.master.clear();
                self.group.clear();
                Level::Global
            }
            "master" => {
                self.master.clear();
                self.group.clear();
                Level::Master
            }
            "group" => {
                self.group.clear();
                Level::Group
            }
            "region" => {
                self.region = Some(Vec::new());
                Level::Region
            }
            other => {
                self.unsupported(format!("<{other}>"));
                Level::Other
            }
        };
    }

    fn opcode(&mut self, name: &str, value: &str) {
        let pair = (name.to_string(), value.to_string());
        match self.level {
            Level::Control if name == "default_path" => self.control.push(pair),
            Level::Control => self.unsupported(name.to_string()),
            Level::Other => {}
            _ if !SUPPORTED.contains(&name) => self.unsupported(name.to_string()),
            Level::Global => self.global.push(pair),
            Level::Master => self.master.push(pair),
            Level::Group => self.group.push(pair),
            Level::Region => {
                if let Some(r) = &mut self.region {
                    r.push(pair);
                }
            }
        }
    }

    /// Ends the open region: its opcodes over the group's, master's and global's.
    fn flush(&mut self) {
        let Some(own) = self.region.take() else {
            return;
        };
        if self.out.regions.len() >= MAX_REGIONS {
            self.note(format!("regions after the first {MAX_REGIONS} left out"));
            return;
        }
        let mut r = Region {
            sample: String::new(),
            lokey: 0,
            hikey: 127,
            lovel: 1,
            hivel: 127,
            keycenter: KeyCenter::Note(60),
            transpose: 0,
            tune: 0,
            volume: 0.0,
            pan: 0.0,
            offset: 0,
            end: None,
            loop_mode: None,
            loop_start: None,
            loop_end: None,
            ampeg: [0.0, 0.0, 0.0, 0.0, 100.0, 0.001],
            seq_length: 1,
            seq_position: 1,
            lorand: 0.0,
            hirand: 1.0,
            amp_veltrack: 100.0,
        };
        let mut sample = None;
        let mut silent = false;
        let all: Vec<(String, String)> = self
            .global
            .iter()
            .chain(&self.master)
            .chain(&self.group)
            .chain(&own)
            .cloned()
            .collect();
        for (name, v) in &all {
            if !Self::apply(&mut r, name, v, &mut sample, &mut silent) {
                self.note(format!("{name}={v} is not a valid value: ignored"));
            }
        }
        if silent {
            return;
        }
        let Some(s) = sample else {
            self.note("regions without a sample left out".to_string());
            return;
        };
        if s.starts_with('*') {
            self.note(format!("built-in waveform {s} is not supported: its regions left out"));
            return;
        }
        let prefix = self
            .control
            .iter()
            .rev()
            .find(|(k, _)| k == "default_path")
            .map_or(String::new(), |(_, v)| v.replace('\\', "/"));
        let joined = if prefix.is_empty() || prefix.ends_with('/') {
            format!("{prefix}{s}")
        } else {
            format!("{prefix}/{s}")
        };
        match resolve(&self.main_dir, &joined) {
            Some(p) => {
                r.sample = p;
                self.out.regions.push(r);
            }
            None => self.note(format!(
                "sample {joined} left out: absolute or outside the imported folder"
            )),
        }
    }

    /// One opcode onto a region; false when the value does not read.
    fn apply(r: &mut Region, name: &str, v: &str, sample: &mut Option<String>, silent: &mut bool) -> bool {
        let num = || v.trim().parse::<f32>().ok().filter(|x| x.is_finite());
        let int = || v.trim().parse::<i64>().ok();
        let key = || note_value(v);
        let frames = |x: i64| u32::try_from(x).ok();
        match name {
            "sample" => *sample = Some(v.trim().to_string()),
            "key" | "lokey" | "hikey" => {
                let Some(k) = key() else { return false };
                if k == -1 {
                    // SFZ 2: not triggered by notes
                    *silent = true;
                    return true;
                }
                let Ok(k) = u8::try_from(k).map(|k| k.min(127)) else {
                    return false;
                };
                match name {
                    "lokey" => r.lokey = k,
                    "hikey" => r.hikey = k,
                    _ => {
                        r.lokey = k;
                        r.hikey = k;
                        r.keycenter = KeyCenter::Note(k);
                    }
                }
            }
            "lovel" | "hivel" => {
                let Some(x) = int().filter(|x| (1..=127).contains(x)) else {
                    return false;
                };
                if name == "lovel" {
                    r.lovel = x as u8;
                } else {
                    r.hivel = x as u8;
                }
            }
            "pitch_keycenter" if v.trim() == "sample" => r.keycenter = KeyCenter::FromSample,
            "pitch_keycenter" => match key().filter(|k| (0..=127).contains(k)) {
                Some(k) => r.keycenter = KeyCenter::Note(k as u8),
                None => return false,
            },
            "tune" => match int() {
                Some(x) => r.tune = x.clamp(-100, 100) as i32,
                None => return false,
            },
            "transpose" => match int() {
                Some(x) => r.transpose = x.clamp(-127, 127) as i32,
                None => return false,
            },
            "volume" => match num() {
                Some(x) => r.volume = x.clamp(-144.0, 24.0),
                None => return false,
            },
            "pan" => match num() {
                Some(x) => r.pan = x.clamp(-100.0, 100.0),
                None => return false,
            },
            "offset" => match int().and_then(frames) {
                Some(x) => r.offset = x,
                None => return false,
            },
            "end" => match int() {
                Some(-1) => *silent = true,
                Some(x) => match frames(x) {
                    Some(x) => r.end = Some(x),
                    None => return false,
                },
                None => return false,
            },
            "loop_mode" => {
                r.loop_mode = Some(match v.trim() {
                    "no_loop" => LoopMode::NoLoop,
                    "one_shot" => LoopMode::OneShot,
                    "loop_continuous" => LoopMode::Continuous,
                    "loop_sustain" => LoopMode::Sustain,
                    _ => return false,
                })
            }
            "loop_start" => match int().and_then(frames) {
                Some(x) => r.loop_start = Some(x),
                None => return false,
            },
            "loop_end" => match int().and_then(frames) {
                Some(x) => r.loop_end = Some(x),
                None => return false,
            },
            "seq_length" | "seq_position" => {
                let Some(x) = int().filter(|x| (1..=100).contains(x)) else {
                    return false;
                };
                if name == "seq_length" {
                    r.seq_length = x as u32;
                } else {
                    r.seq_position = x as u32;
                }
            }
            "lorand" | "hirand" => {
                let Some(x) = num().filter(|x| (0.0..=1.0).contains(x)) else {
                    return false;
                };
                if name == "lorand" {
                    r.lorand = x;
                } else {
                    r.hirand = x;
                }
            }
            "amp_veltrack" => match num() {
                Some(x) => r.amp_veltrack = x.clamp(-100.0, 100.0),
                None => return false,
            },
            _ => {
                let i = match name {
                    "ampeg_delay" => 0,
                    "ampeg_attack" => 1,
                    "ampeg_hold" => 2,
                    "ampeg_decay" => 3,
                    "ampeg_sustain" => 4,
                    "ampeg_release" => 5,
                    _ => return true,
                };
                match num() {
                    Some(x) => r.ampeg[i] = x.clamp(0.0, 100.0),
                    None => return false,
                }
            }
        }
        true
    }
}

/// Reads the SFZ file at `path` (its `text`), opening what it includes through `open`.
pub fn read(path: &str, text: &str, open: Open<'_>) -> Sfz {
    let mut r = Reader {
        main_dir: dir_of(path).to_string(),
        open,
        defines: Vec::new(),
        level: Level::Other,
        control: Vec::new(),
        global: Vec::new(),
        master: Vec::new(),
        group: Vec::new(),
        region: None,
        out: Sfz::default(),
        text_read: text.len(),
    };
    r.file(text, 0);
    r.flush();
    r.out
}

/// Paths a text includes (`#include "..."`), resolved against `dir`.
pub fn includes(dir: &str, text: &str) -> Vec<String> {
    strip_comments(text)
        .lines()
        .filter_map(|l| l.trim().strip_prefix("#include"))
        .filter_map(|a| a.trim().strip_prefix('"').and_then(|a| a.split('"').next()))
        .filter_map(|n| resolve(dir, n))
        .collect()
}

/// Unique sample paths of the regions in first-use order, and each region's index into them.
pub fn sample_table(regions: &[Region]) -> (Vec<String>, Vec<usize>) {
    let mut paths: Vec<String> = Vec::new();
    let mut at: BTreeMap<String, usize> = BTreeMap::new();
    let mut idx = Vec::with_capacity(regions.len());
    for r in regions {
        let i = *at.entry(r.sample.clone()).or_insert_with(|| {
            paths.push(r.sample.clone());
            paths.len() - 1
        });
        idx.push(i);
    }
    (paths, idx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    fn no_files(_: &str) -> Option<Vec<u8>> {
        None
    }

    #[test]
    fn regions_inherit_from_group_master_and_global_and_override_them() {
        let text = "// piano\n<control> default_path=Samples\\\n<global> volume=-6 ampeg_release=0.5\n\
                    <group> lovel=1 hivel=64 tune=10\n<region> sample=C4 soft.wav key=c4\n\
                    <region> sample=D4 soft.wav lokey=61 hikey=63 pitch_keycenter=d4 volume=-3 /* own volume */\n\
                    <group> lovel=65\n<region>sample=C4 loud.wav key=60 ampeg_release=1\n";
        let mut open = no_files;
        let s = read("Piano/piano.sfz", text, &mut open);
        assert_eq!(s.regions.len(), 3);
        let r = &s.regions;
        assert_eq!(r[0].sample, "Piano/Samples/C4 soft.wav");
        assert_eq!((r[0].lokey, r[0].hikey, r[0].keycenter), (60, 60, KeyCenter::Note(60)));
        assert_eq!((r[0].lovel, r[0].hivel, r[0].tune, r[0].volume), (1, 64, 10, -6.0));
        assert_eq!(r[0].ampeg[5], 0.5);
        assert_eq!((r[1].lokey, r[1].hikey, r[1].keycenter), (61, 63, KeyCenter::Note(62)));
        assert_eq!(r[1].volume, -3.0, "the region overrides the global");
        // a new group drops the previous group's opcodes but keeps the global's
        assert_eq!((r[2].lovel, r[2].hivel, r[2].tune, r[2].volume), (65, 127, 0, -6.0));
        assert_eq!(r[2].ampeg[5], 1.0);
        assert!(s.unsupported.is_empty(), "{:?}", s.unsupported);
    }

    #[test]
    fn round_robin_random_and_velocity_opcodes_are_read() {
        let text = "<group> seq_length=3 amp_veltrack=50\n<region> sample=a.wav seq_position=1\n\
                    <region> sample=b.wav seq_position=3 amp_veltrack=-20\n\
                    <group> lorand=0.5 hirand=0.75\n<region> sample=c.wav\n<region> sample=d.wav seq_length=0";
        let mut open = no_files;
        let s = read("x.sfz", text, &mut open);
        assert!(s.unsupported.is_empty(), "{:?}", s.unsupported);
        let r = &s.regions;
        assert_eq!((r[0].seq_length, r[0].seq_position, r[0].amp_veltrack), (3, 1, 50.0));
        assert_eq!((r[1].seq_length, r[1].seq_position, r[1].amp_veltrack), (3, 3, -20.0));
        assert_eq!(
            (r[2].seq_length, r[2].lorand, r[2].hirand, r[2].amp_veltrack),
            (1, 0.5, 0.75, 100.0)
        );
        assert_eq!(r[3].seq_length, 1, "out of range: ignored");
        assert!(s.notes.iter().any(|n| n.contains("seq_length=0")), "{:?}", s.notes);
    }

    #[test]
    fn an_unsupported_opcode_is_reported_once_per_file() {
        let text = "<group> fil_type=lpf_2p cutoff=500\n<region> sample=a.wav resonance=3 fil_type=hpf_2p\n\
                    <region> sample=b.wav resonance=2\n<curve> curve_index=1 v000=0\n<region> sample=c.wav";
        let mut open = no_files;
        let s = read("x.sfz", text, &mut open);
        assert_eq!(s.regions.len(), 3);
        assert_eq!(s.unsupported, vec!["fil_type", "cutoff", "resonance", "<curve>"]);
    }

    #[test]
    fn defines_and_includes_expand_within_the_imported_folder() {
        let mut files = |p: &str| match p {
            "Kit/map.sfz" => Some(b"<region> sample=$DIR/kick.wav key=$KICK\n".to_vec()),
            "Kit/deep/loop.sfz" => Some(b"#include \"deep/loop.sfz\"\n".to_vec()),
            _ => None,
        };
        let text = "#define $KICK 36\n#define $DIR drums\n#include \"map.sfz\"\n#include \"../../etc/x.sfz\"\n\
                    #include \"deep/loop.sfz\"\n#include \"gone.sfz\"\n";
        let s = read("Kit/kit.sfz", text, &mut files);
        assert_eq!(s.regions.len(), 1);
        assert_eq!(s.regions[0].sample, "Kit/drums/kick.wav");
        assert_eq!(s.regions[0].lokey, 36);
        assert!(
            s.notes.iter().any(|n| n.contains("leaves the imported folder")),
            "{:?}",
            s.notes
        );
        assert!(s.notes.iter().any(|n| n.contains("levels deep")), "{:?}", s.notes);
        assert!(s.notes.iter().any(|n| n.contains("gone.sfz")));
        assert_eq!(
            includes("Kit/", text),
            vec!["Kit/map.sfz", "Kit/deep/loop.sfz", "Kit/gone.sfz"]
        );
    }

    #[test]
    fn sample_paths_stay_inside_the_imported_tree() {
        assert_eq!(resolve("A/B/", "..\\C\\x.wav").as_deref(), Some("A/C/x.wav"));
        assert_eq!(resolve("A/", "./x.wav").as_deref(), Some("A/x.wav"));
        assert_eq!(resolve("A/", "../../x.wav"), None);
        assert_eq!(resolve("A/", "/etc/x.wav"), None);
        assert_eq!(resolve("A/", "C:\\x.wav"), None);
        assert_eq!(resolve("A/", ".."), None);
        let mut open = no_files;
        let s = read(
            "A/i.sfz",
            "<region> sample=../../up.wav\n<region> sample=*sine",
            &mut open,
        );
        assert!(s.regions.is_empty());
        assert_eq!(s.notes.len(), 2, "{:?}", s.notes);
    }

    #[test]
    fn note_names_loop_modes_end_and_silent_regions() {
        assert_eq!(note_value("c4"), Some(60));
        assert_eq!(note_value("C#4"), Some(61));
        assert_eq!(note_value("eb5"), Some(75));
        assert_eq!(note_value("c-1"), Some(0));
        assert_eq!(note_value("g9"), Some(127));
        assert_eq!(note_value("h4"), None);
        let text = "<region> sample=a.wav loop_mode=loop_sustain loop_start=10 loop_end=99 end=199 offset=5\n\
                    <region> sample=b.wav end=-1\n<region> sample=c.wav lokey=-1 hikey=-1\n\
                    <region> sample=d.wav pitch_keycenter=sample loop_mode=bogus";
        let mut open = no_files;
        let s = read("i.sfz", text, &mut open);
        assert_eq!(s.regions.len(), 2);
        let a = &s.regions[0];
        assert_eq!(
            (a.loop_mode, a.loop_start, a.loop_end, a.end, a.offset),
            (Some(LoopMode::Sustain), Some(10), Some(99), Some(199), 5)
        );
        assert_eq!(s.regions[1].keycenter, KeyCenter::FromSample);
        assert_eq!(s.regions[1].loop_mode, None);
        assert!(s.notes.iter().any(|n| n.contains("loop_mode=bogus")));
        let (paths, idx) = sample_table(&s.regions);
        assert_eq!((paths.len(), idx), (2, vec![0, 1]));
    }

    #[test]
    fn values_with_spaces_end_at_the_next_opcode_or_header() {
        assert_eq!(value_end("a b c.wav key=60", 0), 9);
        assert_eq!(value_end("a b.wav<region>", 0), 7);
        assert_eq!(value_end("x = y", 0), 5);
        let mut open = no_files;
        let s = read(
            "i.sfz",
            "<region>sample=My Pad C3.wav lokey=48 hikey=50<region>sample=b.wav",
            &mut open,
        );
        assert_eq!(s.regions.len(), 2);
        assert_eq!(s.regions[0].sample, "My Pad C3.wav");
        assert_eq!(strip_comments("a // b\nc /* d\ne */ f"), "a \nc   f");
    }
}

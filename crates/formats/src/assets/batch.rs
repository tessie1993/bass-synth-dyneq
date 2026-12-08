//! One asset import run: picked files, folders (relative paths) and zip archives in; one result per
//! item out. Presets and LFO shape files go through the preset importer unchanged; audio, images,
//! plain shape files, tuning files and MIDI files are read here and routed by the place the import
//! started from, else by folder name and content. Each result says what was imported, where it goes
//! and what was left out.

use super::audio::{self, Audio, KEEP_CHANNELS};
use super::instrument::{self, SamplePlan};
use super::instrument_store;
use super::sfz;
use super::wavetable::{self, Frames, Mode, MorphSource, MAX_FRAMES};
use super::{ext_of, is_compressed_refusal, note, num, png, shape, sniff, tuning, Kind, RefKind};
use crate::preset::batch::{self as preset_batch, base_name, category, MAX_ARCHIVE_BYTES};
use crate::preset::{group, push_json_str, shape_points, shape_report, survey, zip, MAX_IMPORT_BYTES};
use alloc::collections::VecDeque;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use bass_synth_dsp::asset_ref::content_hash;
use core::fmt::Write;

/// Longest noise kept, in frames (about 23 s at 44.1 kHz).
pub const NOISE_MAX_FRAMES: usize = 1 << 20;
/// Longest oscillator sample kept, in frames (the engine's user sample buffer).
pub const SAMPLE_MAX_FRAMES: usize = 262_144;
/// Items kept per run.
pub const MAX_ITEMS: usize = 2048;
const NAME_LEN: usize = 48;
const ERROR_LEN: usize = 160;
const OVERRIDE_MAX: usize = 4096;
const SKIP_EXTS: &[&str] = &[
    "md",
    "pdf",
    "html",
    "htm",
    "url",
    "exe",
    "dmg",
    "dll",
    "vst3",
    "component",
    "jpg",
    "jpeg",
    "gif",
    "json",
    "nfo",
    "rtf",
    "doc",
    "docx",
];

/// Where audio goes when the import has no place of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// Wavetable files (with a frame-size chunk) and audio in a wavetable folder become wavetables,
    /// audio in a noise folder noises, audio in a sample folder samples, other audio wavetables.
    Auto,
    Wavetable,
    Sample,
    Noise,
    /// An impulse response for the CONVOLVE module.
    Impulse,
}

impl Target {
    /// 0 auto, 1 wavetable, 2 sample, 3 noise, 4 impulse response.
    pub fn from_code(code: u32) -> Target {
        match code {
            1 => Target::Wavetable,
            2 => Target::Sample,
            3 => Target::Noise,
            4 => Target::Impulse,
            _ => Target::Auto,
        }
    }
}

/// Longest impulse kept, in seconds at the file's own rate: what the CONVOLVE module plays at
/// SIZE 100 %.
pub const IMPULSE_MAX_SECONDS: f32 = bass_synth_dsp::fx::convolve::prepare::MAX_SECONDS;

/// Folder names impulse-response collections use. The reference manual names no impulse folder
/// (its file-structure appendix lists none); these are the common names of IR libraries.
const IMPULSE_DIRS: &[&str] = &[
    "impulse responses",
    "impulse response",
    "impulses",
    "impulse",
    "irs",
    "ir",
    "convolution",
    "reverb irs",
];

#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub target: Target,
    /// Oscillator a wavetable or sample is meant for (0..=2); OSC B takes the right channel.
    pub osc: usize,
    pub mode: Mode,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            target: Target::Auto,
            osc: 0,
            mode: Mode::Auto,
        }
    }
}

/// One result: the report JSON, the patch text of a preset, bytes (a MIDI file) and the PCM buffers
/// the JSON names.
pub struct Output {
    pub json: String,
    pub patch: Option<String>,
    pub bytes: Vec<u8>,
    pub bufs: Vec<Vec<f32>>,
}

enum Src {
    Bytes(Vec<u8>),
    Zip(usize, zip::Entry),
    Failed(String),
}

struct Pending {
    path: String,
    src: Src,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Override {
    split: usize,
    interp: bool,
}

pub struct Batch {
    opts: Options,
    queue: VecDeque<Pending>,
    archives: Vec<Vec<u8>>,
    overrides: Vec<(String, Override)>,
    presets: preset_batch::Batch,
    hashes: Vec<u64>,
    names: Vec<(&'static str, String)>,
    kept: usize,
    from_presets: usize,
    skipped: usize,
    duplicates: usize,
    over_limit: usize,
    too_large: usize,
    /// Multisample instruments: whether the drop was searched for included SFZ files, those files
    /// (`#include` reads them), the audio the instruments use (not imported again on its own) and the
    /// samples still to hand over: (instrument name, hash, index, count, sample).
    sfz_scanned: bool,
    sfz_parts: Vec<(String, Vec<u8>)>,
    ms_used: Vec<String>,
    ms_pending: VecDeque<(String, String, usize, usize, SamplePlan)>,
    /// Results wait until every picked file is in (`input_done`): set by `read_order` when an SFZ file
    /// needs the audio after it or single cycles make one table together.
    hold: bool,
    input_done: bool,
}

fn fnv1a(b: &[u8]) -> u64 {
    b.iter().fold(0xcbf2_9ce4_8422_2325, |h, &c| {
        (h ^ c as u64).wrapping_mul(0x100_0000_01b3)
    })
}

/// Path without the file name's extension (dots in folder names stay).
fn strip_ext(s: &str) -> &str {
    match s.rfind('.') {
        Some(i) if !s[i..].contains('/') => &s[..i],
        _ => s,
    }
}

fn is_metadata(path: &str) -> bool {
    path.starts_with("__MACOSX/")
        || path.contains("/__MACOSX/")
        || path
            .rsplit('/')
            .next()
            .is_some_and(|b| b.starts_with("._") || b == ".DS_Store")
}

fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}

fn push_list(s: &mut String, items: &[String]) {
    s.push('[');
    for (i, t) in items.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        push_json_str(s, t);
    }
    s.push(']');
}

/// `[512]` then optionally `[no interp]`: cycle length 32..=9999.
fn parse_override(b: &[u8]) -> Option<Override> {
    if b.len() > OVERRIDE_MAX {
        return None;
    }
    let text = String::from_utf8_lossy(b);
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    let first = lines.next()?.strip_prefix('[')?.strip_suffix(']')?.trim();
    let split = first
        .parse::<usize>()
        .ok()
        .filter(|n| (note::MIN_SPLIT..=note::MAX_SPLIT).contains(n))?;
    let interp = !lines
        .next()
        .is_some_and(|l| l.to_ascii_lowercase().replace(' ', "") == "[nointerp]");
    Some(Override { split, interp })
}

/// Audio without a place of its own: by the folders it sits in.
fn folder_target(path: &str) -> Target {
    let lower = path.to_ascii_lowercase();
    let dirs: Vec<&str> = lower.split('/').collect();
    let dirs = &dirs[..dirs.len().saturating_sub(1)];
    if dirs.iter().any(|d| IMPULSE_DIRS.contains(&d.trim())) {
        return Target::Impulse;
    }
    if dirs.iter().any(|d| matches!(d.trim(), "noise" | "noises")) {
        return Target::Noise;
    }
    if dirs.iter().any(|d| {
        matches!(
            d.trim(),
            "samples" | "sample" | "one shots" | "oneshots" | "one-shots" | "loops"
        )
    }) {
        return Target::Sample;
    }
    Target::Wavetable
}

impl Batch {
    pub fn new(opts: Options) -> Self {
        Batch {
            opts,
            queue: VecDeque::new(),
            archives: Vec::new(),
            overrides: Vec::new(),
            presets: preset_batch::Batch::new(),
            hashes: Vec::new(),
            names: Vec::new(),
            kept: 0,
            from_presets: 0,
            skipped: 0,
            duplicates: 0,
            over_limit: 0,
            too_large: 0,
            sfz_scanned: false,
            sfz_parts: Vec::new(),
            ms_used: Vec::new(),
            ms_pending: VecDeque::new(),
            hold: false,
            input_done: false,
        }
    }

    /// The order to read the picked files in (indices into `paths`): cycle-length text files first, so
    /// the audio after them finds them. Holds the results until `input_done` when an SFZ file is among
    /// them (it needs the audio it names) or single cycles make one table.
    pub fn read_order(&mut self, paths: &[&str]) -> Vec<usize> {
        let text = |p: &str| ext_of(p) == "txt";
        self.hold =
            self.opts.mode == Mode::SingleCycle || paths.iter().any(|p| matches!(ext_of(p).as_str(), "sfz" | "sfzh"));
        let mut order: Vec<usize> = (0..paths.len()).filter(|&i| text(paths[i])).collect();
        order.extend((0..paths.len()).filter(|&i| !text(paths[i])));
        order
    }

    /// Every picked file has been added: held results come out.
    pub fn input_done(&mut self) {
        self.input_done = true;
    }

    pub fn options(&self) -> Options {
        self.opts
    }

    /// Whether a picked file of `size` bytes is worth reading; the others are counted unread.
    pub fn wants(&mut self, path: &str, size: usize) -> bool {
        let ext = ext_of(path);
        if is_metadata(path) || SKIP_EXTS.contains(&ext.as_str()) {
            self.skipped += 1;
            return false;
        }
        let cap = if ext == "zip" || ext == "serumpack" {
            MAX_ARCHIVE_BYTES
        } else {
            MAX_IMPORT_BYTES
        };
        if size > cap {
            self.too_large += 1;
            return false;
        }
        true
    }

    /// Queues one picked file (`path` relative to the picked folder, or its name). Zip archives queue
    /// their entries under `<archive name>/<entry path>`; cycle-length text files are noted, not
    /// queued. Returns the queue length.
    pub fn add(&mut self, path: &str, bytes: Vec<u8>) -> usize {
        let path = path.replace('\\', "/");
        if !zip::is_zip(&bytes) {
            if ext_of(&path) == "txt" {
                if !self.note_override(&path, &bytes) {
                    self.skipped += 1;
                }
            } else {
                self.queue.push_back(Pending {
                    path,
                    src: Src::Bytes(bytes),
                });
            }
            return self.queue.len();
        }
        if bytes.len() > MAX_ARCHIVE_BYTES {
            let m = format!("Archive is too large ({} MB)", bytes.len() >> 20);
            self.queue.push_back(Pending {
                path,
                src: Src::Failed(m),
            });
            return self.queue.len();
        }
        match zip::entries(&bytes) {
            Ok(list) => {
                let a = self.archives.len();
                let root = strip_ext(&path).to_string();
                for e in list.into_iter().filter(|e| !is_metadata(&e.path)) {
                    let p = format!("{}/{}", root, e.path);
                    if ext_of(&p) == "txt" {
                        let noted = zip::read(&bytes, &e, OVERRIDE_MAX + 1)
                            .map(|t| self.note_override(&p, &t))
                            .unwrap_or(false);
                        if !noted {
                            self.skipped += 1;
                        }
                        continue;
                    }
                    self.queue.push_back(Pending {
                        path: p,
                        src: Src::Zip(a, e),
                    });
                }
                self.archives.push(bytes);
            }
            Err(e) => self.queue.push_back(Pending {
                path,
                src: Src::Failed(capitalise(e)),
            }),
        }
        self.queue.len()
    }

    pub fn pending(&self) -> usize {
        self.queue.len() + self.presets.pending()
    }

    /// The next result; `None` once everything queued is done.
    pub fn next_item(&mut self) -> Option<Output> {
        if self.hold && !self.input_done {
            return None;
        }
        loop {
            if let Some(o) = self.presets.next_item() {
                self.from_presets += 1;
                return Some(Output {
                    json: o.json,
                    patch: o.patch,
                    bytes: Vec::new(),
                    bufs: o.bufs,
                });
            }
            if let Some(o) = self.instrument_sample() {
                return Some(o);
            }
            if let Some(o) = self.instrument() {
                return Some(o);
            }
            let p = self.queue.pop_front()?;
            if self.ms_used.iter().any(|u| u.eq_ignore_ascii_case(&p.path)) {
                continue;
            }
            let bytes = match p.src {
                Src::Bytes(b) => b,
                Src::Zip(a, e) => match zip::read(&self.archives[a], &e, MAX_IMPORT_BYTES) {
                    Ok(b) => b,
                    Err(e) => return Some(self.failed(&p.path, capitalise(e))),
                },
                Src::Failed(m) => return Some(self.failed(&p.path, m)),
            };
            if self.queue.iter().all(|q| !matches!(q.src, Src::Zip(..))) {
                self.archives.clear();
            }
            let Some(kind) = sniff(&bytes, &p.path) else {
                self.skipped += 1;
                continue;
            };
            match kind {
                Kind::Preset => {
                    self.presets.add(&p.path, bytes);
                    continue;
                }
                Kind::Override => {
                    if !self.note_override(&p.path, &bytes) {
                        self.skipped += 1;
                    }
                    continue;
                }
                // an included part no instrument in this import uses
                Kind::Instrument => {
                    self.skipped += 1;
                    continue;
                }
                _ => {}
            }
            let h = fnv1a(&bytes);
            if self.hashes.contains(&h) {
                self.duplicates += 1;
                continue;
            }
            if self.kept + self.from_presets >= MAX_ITEMS {
                self.over_limit += 1;
                continue;
            }
            self.hashes.push(h);
            self.kept += 1;
            return Some(match kind {
                Kind::PlainShape => self.shape(&p.path, &bytes),
                Kind::Audio => self.audio(&p.path, &bytes),
                Kind::Image => self.image(&p.path, &bytes),
                Kind::Tuning => self.tuning(&p.path, &bytes),
                Kind::Midi => self.midi(&p.path, bytes),
                Kind::Reference(k) => self.reference(&p.path, &bytes, k),
                Kind::Unreadable(m) => self.refused(&p.path, m),
                Kind::Archive => self.failed(&p.path, "Archives inside archives are not opened".to_string()),
                Kind::Preset | Kind::Override | Kind::Instrument => self.failed(&p.path, "Not imported".to_string()),
            });
        }
    }

    /// Lines for what the run left out.
    pub fn summary(&self) -> Vec<String> {
        let mut out = self.presets.summary();
        let plural = |n: usize| if n == 1 { "" } else { "s" };
        let mut line = |n: usize, what: &str| {
            if n > 0 {
                out.push(format!("{} {}{} {}", n, "file", plural(n), what));
            }
        };
        line(self.skipped, "of other types skipped");
        line(self.duplicates, "repeated in the import skipped");
        line(self.too_large, "too large to read skipped");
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
        let _ = write!(s, "{},\"lines\":", self.kept + self.from_presets);
        push_list(&mut s, &self.summary());
        s.push('}');
        s
    }

    fn note_override(&mut self, path: &str, b: &[u8]) -> bool {
        let Some(ov) = parse_override(b) else {
            return false;
        };
        let lower = path.to_ascii_lowercase();
        let key = match lower.rsplit_once('/') {
            Some((dir, "folderinfo.txt")) => format!("{}/", dir),
            None if lower == "folderinfo.txt" => "/".to_string(),
            _ => strip_ext(&lower).to_string(),
        };
        self.overrides.retain(|(k, _)| *k != key);
        self.overrides.push((key, ov));
        true
    }

    /// `<name>.txt` next to the file, else `FolderInfo.txt` in its folder.
    fn override_for(&self, path: &str) -> Option<Override> {
        let lower = path.to_ascii_lowercase();
        let stem = strip_ext(&lower);
        let dir = match lower.rsplit_once('/') {
            Some((d, _)) => format!("{}/", d),
            None => "/".to_string(),
        };
        let find = |key: &str| self.overrides.iter().find(|(k, _)| k == key).map(|(_, o)| *o);
        find(stem).or_else(|| find(&dir))
    }

    fn unique_name(&mut self, path: &str, kind: &'static str) -> String {
        let base = base_name(path, NAME_LEN);
        let mut name = base.clone();
        let mut n = 2;
        while self.names.iter().any(|(k, s)| *k == kind && *s == name) {
            let suffix = format!(" {}", n);
            let keep: String = base.chars().take(NAME_LEN.saturating_sub(suffix.len())).collect();
            name = format!("{}{}", keep.trim_end(), suffix);
            n += 1;
        }
        self.names.push((kind, name.clone()));
        name
    }

    fn head(&mut self, path: &str, kind: &'static str) -> String {
        let name = self.unique_name(path, kind);
        let mut s = String::from("{\"kind\":");
        push_json_str(&mut s, kind);
        s.push_str(",\"name\":");
        push_json_str(&mut s, &name);
        s.push_str(",\"category\":");
        push_json_str(&mut s, &category(path, &name));
        s.push_str(",\"path\":");
        push_json_str(&mut s, path);
        s
    }

    fn plain(json: String) -> Output {
        Output {
            json,
            patch: None,
            bytes: Vec::new(),
            bufs: Vec::new(),
        }
    }

    fn failed(&mut self, path: &str, message: String) -> Output {
        let mut s = self.head(path, "error");
        s.push_str(",\"error\":");
        push_json_str(&mut s, &message.chars().take(ERROR_LEN).collect::<String>());
        s.push('}');
        Self::plain(s)
    }

    fn refused(&mut self, path: &str, message: &'static str) -> Output {
        let mut s = self.head(path, "error");
        s.push_str(",\"error\":");
        push_json_str(&mut s, message);
        if is_compressed_refusal(message) {
            s.push_str(",\"code\":\"compressed\"");
        }
        s.push('}');
        Self::plain(s)
    }

    /// A reference file with no published layout: refused, with what its container holds.
    fn reference(&mut self, path: &str, bytes: &[u8], k: RefKind) -> Output {
        let what = match k {
            RefKind::ArpPattern => "Arp pattern file",
            RefKind::ArpBank => "Arp bank file",
            RefKind::ClipBank => "Clip file",
            RefKind::Pack => "Preset pack",
            RefKind::Other => "Reference file of a kind the importer cannot map",
        };
        let message = match k {
            RefKind::Pack => format!(
                "{}: its layout is not published. Install it with Import Preset Pack in the reference instrument, then import the installed folder",
                what
            ),
            _ => format!(
                "{}: the layout of its contents is not published and no example file has been checked, so nothing was imported",
                what
            ),
        };
        let notes = Self::survey_lines(bytes);
        let mut s = self.head(path, "error");
        s.push_str(",\"error\":");
        push_json_str(&mut s, &message);
        s.push_str(",\"code\":\"reference\"");
        Self::lists(&mut s, &notes, &[]);
        s.push('}');
        Self::plain(s)
    }

    fn survey_lines(bytes: &[u8]) -> Vec<String> {
        match survey::survey(bytes) {
            Ok(v) => {
                let mut out = vec![format!(
                    "container opened: file type {}, saved by version {}",
                    v.file_type.map_or("not named".to_string(), |t| format!("\"{}\"", t)),
                    v.product_version.as_deref().unwrap_or("not named")
                )];
                let more = v.total.saturating_sub(v.entries.len());
                let tail = if more > 0 {
                    format!("; +{} more", more)
                } else {
                    String::new()
                };
                out.push(format!(
                    "top-level entries ({}): {}{}",
                    v.total,
                    v.entries.join("; "),
                    tail
                ));
                out
            }
            Err(e) => vec![format!("not opened as the reference's newer container: {}", e.message)],
        }
    }

    fn lists(s: &mut String, notes: &[String], dropped: &[String]) {
        s.push_str(",\"notes\":");
        push_list(s, notes);
        s.push_str(",\"dropped\":");
        push_list(s, dropped);
    }

    fn src_bytes(&self, src: &Src) -> Result<Vec<u8>, String> {
        match src {
            Src::Bytes(b) => Ok(b.clone()),
            Src::Zip(a, e) => zip::read(&self.archives[*a], e, MAX_IMPORT_BYTES).map_err(capitalise),
            Src::Failed(m) => Err(m.clone()),
        }
    }

    /// A file of the import by its path (exact, else ignoring case as the file systems SFZ files are
    /// written on do), for an instrument.
    fn open_path(&self, path: &str) -> Option<Vec<u8>> {
        let part = |exact: bool| {
            self.sfz_parts
                .iter()
                .find(|(p, _)| if exact { p == path } else { p.eq_ignore_ascii_case(path) })
                .map(|(_, b)| b.clone())
        };
        let queued = |exact: bool| {
            self.queue
                .iter()
                .find(|q| {
                    if exact {
                        q.path == path
                    } else {
                        q.path.eq_ignore_ascii_case(path)
                    }
                })
                .and_then(|q| self.src_bytes(&q.src).ok())
        };
        part(true)
            .or_else(|| queued(true))
            .or_else(|| part(false))
            .or_else(|| queued(false))
    }

    /// The next SFZ file of the import as an instrument: its zone table, then (from
    /// `instrument_sample`) each sample it plays. Files other SFZ files include are parts, not
    /// instruments.
    fn instrument(&mut self) -> Option<Output> {
        if !self.sfz_scanned {
            self.sfz_scanned = true;
            let mut included = Vec::new();
            for q in &self.queue {
                if matches!(ext_of(&q.path).as_str(), "sfz" | "sfzh") {
                    if let Ok(b) = self.src_bytes(&q.src) {
                        included.extend(sfz::includes(sfz::dir_of(&q.path), &String::from_utf8_lossy(&b)));
                    }
                }
            }
            let mut i = 0;
            while i < self.queue.len() {
                let q = &self.queue[i];
                let part = ext_of(&q.path) == "sfzh" || included.iter().any(|x| x.eq_ignore_ascii_case(&q.path));
                if part && matches!(ext_of(&q.path).as_str(), "sfz" | "sfzh") {
                    if let Some(q) = self.queue.remove(i) {
                        if let Ok(b) = self.src_bytes(&q.src) {
                            self.sfz_parts.push((q.path, b));
                        }
                    }
                } else {
                    i += 1;
                }
            }
        }
        let i = self.queue.iter().position(|q| ext_of(&q.path) == "sfz")?;
        let p = self.queue.remove(i)?;
        let bytes = match self.src_bytes(&p.src) {
            Ok(b) if b.len() <= sfz::MAX_TEXT => b,
            Ok(_) => return Some(self.failed(&p.path, "The SFZ file is too large".to_string())),
            Err(e) => return Some(self.failed(&p.path, e)),
        };
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let planned = {
            let mut open = |path: &str| self.open_path(path);
            instrument::plan(&p.path, &text, &mut open)
        };
        let plan = match planned {
            Ok(plan) => plan,
            Err(e) => return Some(self.failed(&p.path, e)),
        };
        if self.kept + self.from_presets >= MAX_ITEMS {
            self.over_limit += 1;
            return self.next_item();
        }
        self.kept += 1;
        let hash = format!("{:016x}", plan.hash);
        let mut s = self.head(&p.path, "instrument");
        let name = self.names.last().map(|(_, n)| n.clone()).unwrap_or_default();
        let _ = write!(
            s,
            ",\"osc\":{},\"zones\":{},\"samples\":{},\"hash\":\"{}\",\"bytes\":{},\"seconds\":{}",
            self.opts.osc.min(2),
            plan.zone_count(),
            plan.samples.len(),
            hash,
            plan.bytes(),
            num(plan.seconds())
        );
        Self::lists(&mut s, &plan.notes, &plan.dropped);
        // the head file to store; with no samples the instrument is complete already
        let _ = write!(
            s,
            ",\"files\":{},\"complete\":{}}}",
            plan.samples.len(),
            plan.samples.is_empty()
        );
        let head = instrument_store::encode_head(&name, &plan);
        let of = plan.samples.len();
        for (k, sp) in plan.samples.into_iter().enumerate() {
            self.ms_used.push(sp.path.clone());
            self.ms_pending.push_back((name.clone(), hash.clone(), k, of, sp));
        }
        Some(Output {
            json: s,
            patch: None,
            bytes: head,
            bufs: Vec::new(),
        })
    }

    /// The next sample file of the instrument last read, one at a time; `last` marks the one that
    /// completes the instrument. A sample that cannot be read gives an empty file (its zones stay
    /// silent when the instrument loads).
    fn instrument_sample(&mut self) -> Option<Output> {
        let (name, hash, index, of, sp) = self.ms_pending.pop_front()?;
        let mut s = String::from("{\"kind\":\"instrument-sample\",\"name\":");
        push_json_str(&mut s, &name);
        s.push_str(",\"path\":");
        push_json_str(&mut s, &sp.path);
        let _ = write!(
            s,
            ",\"instrument\":\"{}\",\"index\":{},\"of\":{},\"last\":{}",
            hash,
            index,
            of,
            index + 1 == of
        );
        let pcm = self
            .open_path(&sp.path)
            .ok_or("The sample is no longer in the import")
            .and_then(|b| instrument::sample_pcm(&b, &sp));
        Some(match pcm {
            Ok(pcm) => {
                s.push('}');
                Output {
                    json: s,
                    patch: None,
                    bytes: instrument_store::encode_sample(index, &sp, &pcm),
                    bufs: Vec::new(),
                }
            }
            Err(e) => {
                s.push_str(",\"error\":");
                push_json_str(&mut s, e);
                s.push('}');
                Self::plain(s)
            }
        })
    }

    fn audio(&mut self, path: &str, bytes: &[u8]) -> Output {
        let a = match audio::decode(bytes) {
            Ok(a) => a,
            Err(e) => return self.failed(path, e.to_string()),
        };
        let target = match self.opts.target {
            Target::Auto if a.clm.is_some() => Target::Wavetable,
            Target::Auto => folder_target(path),
            t => t,
        };
        match target {
            Target::Sample => self.sample(path, a),
            Target::Noise => self.noise(path, a),
            Target::Impulse => self.impulse(path, a, fnv1a(bytes)),
            _ if self.opts.mode == Mode::SingleCycle => self.single_cycles(path, a),
            _ => self.wavetable(path, a),
        }
    }

    fn source_lines(a: &Audio, notes: &mut Vec<String>, dropped: &mut Vec<String>) {
        if a.channels > KEEP_CHANNELS {
            dropped.push(format!("{} channels beyond the first two", a.channels - KEEP_CHANNELS));
        }
        if a.truncated {
            dropped.push(format!("audio after {:.1} s not read", a.seconds()));
        }
        if let Some(r) = a.root {
            notes.push(format!(
                "the file's sampler chunk gives root {} (MIDI {})",
                note::note_name(r),
                r
            ));
        }
    }

    fn right(&self) -> bool {
        self.opts.osc == 1
    }

    fn wavetable(&mut self, path: &str, a: Audio) -> Output {
        let (mut notes, mut dropped) = (Vec::new(), Vec::new());
        Self::source_lines(&a, &mut notes, &mut dropped);
        let right = self.right();
        if a.data.len() > 1 {
            notes.push(format!(
                "stereo file: {} channel used (OSC A and C take the left channel, OSC B the right)",
                if right { "right" } else { "left" }
            ));
        }
        let mut morph = if a.clm.is_some() {
            MorphSource::Chunk(a.clm_interp)
        } else {
            MorphSource::Unstated
        };
        let mode = match (self.opts.mode, self.override_for(path)) {
            (Mode::Auto, Some(ov)) if a.clm.is_none() => {
                notes.push(format!(
                    "cycle length from a text file: {}",
                    note::split_label(ov.split)
                ));
                morph = MorphSource::Text { interp: ov.interp };
                Mode::Split(ov.split)
            }
            (m, _) => m,
        };
        match wavetable::from_audio(a.channel(right), a.rate, mode, a.clm) {
            Ok(f) => self.table_output(path, f, notes, dropped, morph),
            Err(e) => self.failed(path, e.to_string()),
        }
    }

    /// Single-cycle mode: this file and the audio files queued right after it make one table.
    fn single_cycles(&mut self, path: &str, a: Audio) -> Output {
        let right = self.right();
        let mut sources = vec![a.channel(right).to_vec()];
        let mut dropped = Vec::new();
        while sources.len() < MAX_FRAMES {
            let next_is_audio = matches!(
                self.queue.front(),
                Some(Pending { path: q, src: Src::Bytes(b) }) if sniff(b, q) == Some(Kind::Audio)
            );
            if !next_is_audio {
                break;
            }
            let Some(Pending {
                path: q,
                src: Src::Bytes(b),
            }) = self.queue.pop_front()
            else {
                break;
            };
            match audio::decode(&b) {
                Ok(x) => sources.push(x.channel(right).to_vec()),
                Err(e) => dropped.push(format!("{}: {}", base_name(&q, NAME_LEN), e)),
            }
        }
        match wavetable::from_single_cycles(&sources) {
            Ok(f) => self.table_output(path, f, Vec::new(), dropped, MorphSource::Unstated),
            Err(e) => self.failed(path, e.to_string()),
        }
    }

    /// The frames as they are (`count` x `FRAME` samples in buffer 0) and the morph (`WT_MORPH_*`)
    /// the engine fills the table with when it loads it.
    fn table_output(
        &mut self,
        path: &str,
        f: Frames,
        notes: Vec<String>,
        mut dropped: Vec<String>,
        morph_src: MorphSource,
    ) -> Output {
        let (morph, morph_note) = wavetable::import_morph(morph_src, f.count);
        let mut s = self.head(path, "wavetable");
        let _ = write!(
            s,
            ",\"osc\":{},\"frames\":{},\"cycle\":{},\"morph\":{},\"mode\":",
            self.opts.osc.min(2),
            f.count,
            wavetable::FRAME,
            morph
        );
        push_json_str(&mut s, &f.mode.label());
        let mut all = f.notes.clone();
        all.extend(notes);
        all.push(morph_note);
        all.push(wavetable::memory_note(f.count, morph));
        dropped.extend(f.dropped.iter().cloned());
        Self::lists(&mut s, &all, &dropped);
        let _ = write!(s, ",\"hash\":\"{:016x}\"", content_hash(&f.engine_table()));
        s.push_str(",\"buf\":0}");
        let mut data = f.data;
        data.truncate(f.count * wavetable::FRAME);
        Output {
            json: s,
            patch: None,
            bytes: Vec::new(),
            bufs: vec![data],
        }
    }

    fn sample(&mut self, path: &str, a: Audio) -> Output {
        let (mut notes, mut dropped) = (Vec::new(), Vec::new());
        Self::source_lines(&a, &mut notes, &mut dropped);
        let mut pcm = a.mono();
        if a.data.len() > 1 {
            notes.push("stereo file mixed to mono (the sample player is mono)".to_string());
        }
        if pcm.len() > SAMPLE_MAX_FRAMES {
            pcm.truncate(SAMPLE_MAX_FRAMES);
            dropped.push(format!(
                "cut to {:.1} s: the sample player holds {} samples",
                SAMPLE_MAX_FRAMES as f64 / a.rate as f64,
                SAMPLE_MAX_FRAMES
            ));
        }
        let root = match (note::root_from_name(path), a.root) {
            (Some(r), _) => {
                notes.push(format!("root {} (MIDI {}) from the file name", note::note_name(r), r));
                r
            }
            (None, Some(r)) => r,
            (None, None) => {
                notes.push("root C3 (MIDI 60): no note in the file name".to_string());
                60
            }
        };
        let mut s = self.head(path, "sample");
        let _ = write!(
            s,
            ",\"osc\":{},\"rate\":{},\"root\":{},\"seconds\":{}",
            self.opts.osc.min(2),
            a.rate,
            root,
            num(pcm.len() as f64 / a.rate as f64)
        );
        Self::lists(&mut s, &notes, &dropped);
        s.push_str(",\"buf\":0}");
        Output {
            json: s,
            patch: None,
            bytes: Vec::new(),
            bufs: vec![pcm],
        }
    }

    fn noise(&mut self, path: &str, a: Audio) -> Output {
        let (mut notes, mut dropped) = (Vec::new(), Vec::new());
        Self::source_lines(&a, &mut notes, &mut dropped);
        let rate = a.rate;
        let mut data = a.data;
        if data[0].len() > NOISE_MAX_FRAMES {
            data.iter_mut().for_each(|c| c.truncate(NOISE_MAX_FRAMES));
            dropped.push(format!(
                "cut to {:.1} s (longest noise kept)",
                NOISE_MAX_FRAMES as f64 / rate as f64
            ));
        }
        notes.push(if data.len() > 1 { "stereo noise" } else { "mono noise" }.to_string());
        // the engine's identity of a noise: its frames interleaved, as `asset_ref` hashes them
        let hash = if data.len() > 1 {
            content_hash(
                &data[0]
                    .iter()
                    .zip(&data[1])
                    .flat_map(|(l, r)| [*l, *r])
                    .collect::<Vec<f32>>(),
            )
        } else {
            content_hash(&data[0])
        };
        let mut s = self.head(path, "noise");
        let _ = write!(
            s,
            ",\"rate\":{},\"channels\":{},\"seconds\":{},\"hash\":\"{:016x}\"",
            rate,
            data.len(),
            num(data[0].len() as f64 / rate as f64),
            hash
        );
        Self::lists(&mut s, &notes, &dropped);
        s.push_str(",\"buf\":0}");
        Output {
            json: s,
            patch: None,
            bytes: Vec::new(),
            bufs: data,
        }
    }

    /// An impulse response: the first two channels at the file's rate, cut to what the module
    /// plays, with a content hash that lets a patch find it again on another device.
    fn impulse(&mut self, path: &str, a: Audio, hash: u64) -> Output {
        let (mut notes, mut dropped) = (Vec::new(), Vec::new());
        Self::source_lines(&a, &mut notes, &mut dropped);
        let rate = a.rate;
        let mut data = a.data;
        let full = data[0].len();
        let max = ((IMPULSE_MAX_SECONDS as f64 * rate as f64).ceil() as usize).max(1);
        if full > max {
            data.iter_mut().for_each(|c| c.truncate(max));
            dropped.push(format!(
                "cut from {:.2} s to {:.1} s (the longest impulse CONVOLVE plays)",
                full as f64 / rate as f64,
                IMPULSE_MAX_SECONDS
            ));
        }
        if data.len() > 1 && data[0] == data[1] {
            data.truncate(1);
        }
        notes.push(
            if data.len() > 1 {
                "stereo impulse: the left input plays through its left channel, the right input through its right"
            } else {
                "mono impulse: both sides play through it"
            }
            .to_string(),
        );
        notes.push("resampled to the engine rate and normalised to unit energy when it plays".to_string());
        let mut s = self.head(path, "impulse");
        let _ = write!(
            s,
            ",\"rate\":{},\"channels\":{},\"seconds\":{},\"hash\":\"{:016x}\"",
            rate,
            data.len(),
            num(data[0].len() as f64 / rate as f64),
            hash
        );
        Self::lists(&mut s, &notes, &dropped);
        s.push_str(",\"buf\":0}");
        Output {
            json: s,
            patch: None,
            bytes: Vec::new(),
            bufs: data,
        }
    }

    fn image(&mut self, path: &str, bytes: &[u8]) -> Output {
        match png::decode(bytes).and_then(|img| wavetable::from_image(&img)) {
            Ok(f) => self.table_output(path, f, Vec::new(), Vec::new(), MorphSource::Unstated),
            Err(e) => self.failed(path, e.to_string()),
        }
    }

    fn shape(&mut self, path: &str, bytes: &[u8]) -> Output {
        let g = match shape::read(bytes) {
            Ok(g) => g,
            Err(e) => return self.failed(path, e.to_string()),
        };
        let mut s = self.head(path, "shape");
        let (mapped, approx) = shape_report(&g);
        let _ = write!(s, ",\"mapped\":{},\"approx\":", mapped);
        push_list(&mut s, &group(&approx));
        s.push_str(",\"dropped\":[],\"notes\":[\"saved as a user LFO shape (LFO editor, User folder)\"],\"points\":[");
        for (i, p) in shape_points(&g).iter().enumerate() {
            let sep = if i == 0 { "" } else { "," };
            let _ = write!(s, "{}[{},{},{}]", sep, num(p[0]), num(p[1]), num(p[2]));
        }
        s.push_str("]}");
        Self::plain(s)
    }

    fn tuning(&mut self, path: &str, bytes: &[u8]) -> Output {
        let t = match tuning::read(bytes, path) {
            Ok(t) => t,
            Err(e) => return self.failed(path, e.to_string()),
        };
        let mut s = self.head(path, "tuning");
        Self::lists(&mut s, &t.notes, &[]);
        s.push_str(",\"buf\":0}");
        Output {
            json: s,
            patch: None,
            bytes: Vec::new(),
            bufs: vec![t.offsets],
        }
    }

    fn midi(&mut self, path: &str, bytes: Vec<u8>) -> Output {
        let mut s = self.head(path, "midi");
        s.push_str(",\"notes\":[\"loaded into the selected clip\"],\"dropped\":[]}");
        Output {
            json: s,
            patch: None,
            bytes,
            bufs: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::audio::tests::{wav_bytes, wav_bytes_clm};
    use crate::assets::shape::tests::shp_bytes;

    fn cycle(n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| (core::f64::consts::TAU * i as f64 / n as f64).sin() as f32 * 0.5)
            .collect()
    }

    fn drain(b: &mut Batch) -> Vec<Output> {
        let mut out = Vec::new();
        while let Some(o) = b.next_item() {
            out.push(o);
        }
        out
    }

    fn kind_of(o: &Output) -> String {
        let j = &o.json;
        let at = j.find("\"kind\":\"").unwrap() + 8;
        j[at..at + j[at..].find('"').unwrap()].to_string()
    }

    #[test]
    fn impulses_route_by_folder_or_place_keep_two_channels_and_are_cut_to_what_the_module_plays() {
        let mut b = Batch::new(Options::default());
        let tail: Vec<f32> = (0..20_000)
            .map(|i| ((i * 37 % 101) as f32 / 101.0 - 0.5) * (-(i as f32) / 4000.0).exp())
            .collect();
        let other: Vec<f32> = tail.iter().map(|v| -v).collect();
        b.add(
            "Lib/Impulse Responses/Room.wav",
            wav_bytes(&[&tail, &other], 48_000, None, None),
        );
        b.add("Lib/IRs/Mono.wav", wav_bytes(&[&tail, &tail], 48_000, None, None));
        let long = vec![0.25_f32; 8000 * 6];
        let mut placed = Batch::new(Options {
            target: Target::Impulse,
            ..Options::default()
        });
        placed.add("Long.wav", wav_bytes(&[&long], 8000, None, None));
        let out = drain(&mut b);
        assert_eq!(out.iter().map(kind_of).collect::<Vec<_>>(), ["impulse", "impulse"]);
        assert_eq!(out[0].bufs.len(), 2);
        assert!(out[0].json.contains("\"channels\":2") && out[0].json.contains("\"hash\":\""));
        assert_eq!(out[1].bufs.len(), 1, "identical sides are one channel");
        let cut = drain(&mut placed);
        assert_eq!(kind_of(&cut[0]), "impulse");
        assert_eq!(cut[0].bufs[0].len(), (IMPULSE_MAX_SECONDS * 8000.0) as usize);
        assert!(cut[0].json.contains("cut from 6.00 s to 4.0 s"), "{}", cut[0].json);
    }

    #[test]
    fn routes_by_folder_and_wavetable_chunk() {
        let mut b = Batch::new(Options::default());
        let long: Vec<f32> = cycle(500).repeat(40);
        b.add("Pack/Noises/Air.wav", wav_bytes(&[&long], 44_100, None, None));
        b.add(
            "Pack/Samples/Bass F2.wav",
            wav_bytes(&[&long[..15_000]], 44_100, None, None),
        );
        b.add(
            "Pack/Tables/Saw.wav",
            wav_bytes(&[&cycle(2048).repeat(4)], 44_100, Some(2048), None),
        );
        b.add(
            "Pack/Image.png",
            crate::assets::png::tests::grey_png(4, 16, &|x: usize, y: usize| (x * 40 + y * 9) as u8, 1),
        );
        let out = drain(&mut b);
        let kinds: Vec<String> = out.iter().map(kind_of).collect();
        assert_eq!(kinds, ["noise", "sample", "wavetable", "wavetable"]);
        assert_eq!(out[0].bufs[0].len(), long.len());
        assert!(out[1].json.contains("\"root\":53"));
        assert!(out[2].json.contains("\"frames\":4"));
        assert!(out[2].json.contains("\"cycle\":2048,\"morph\":0"), "{}", out[2].json);
        assert!(out[2].json.contains("asks for no morph frames"), "{}", out[2].json);
        assert_eq!(out[2].bufs[0].len(), 4 * 2048);
        assert!(!out[2].json.contains("blended"));
        assert!(b.summary_json().starts_with("{\"kept\":4,"));
    }

    #[test]
    fn stereo_rule_text_override_and_single_cycles() {
        let l = cycle(1000).repeat(8);
        let r: Vec<f32> = l.iter().map(|v| -v).collect();
        let opts = Options {
            target: Target::Wavetable,
            osc: 1,
            mode: Mode::Auto,
        };
        let mut b = Batch::new(opts);
        b.add("Bass.txt", b"[1000]\n[no interp]\n".to_vec());
        b.add("Bass.wav", wav_bytes(&[&l, &r], 44_100, None, None));
        let out = drain(&mut b);
        assert_eq!(out.len(), 1);
        assert!(out[0].json.contains("right channel used"), "{}", out[0].json);
        assert!(out[0].json.contains("\"frames\":8"), "{}", out[0].json);
        assert!(out[0].json.contains("\"morph\":0"), "{}", out[0].json);
        assert!(out[0].json.contains("[no interp]: no morph frames"), "{}", out[0].json);
        assert_eq!(out[0].bufs[0].len(), 8 * 2048);

        let mut b = Batch::new(Options {
            target: Target::Wavetable,
            osc: 0,
            mode: Mode::SingleCycle,
        });
        for (i, n) in [600, 900, 1200].iter().enumerate() {
            b.add(&format!("w{}.wav", i), wav_bytes(&[&cycle(*n)], 44_100, None, None));
        }
        let out = drain(&mut b);
        assert_eq!(out.len(), 1);
        assert!(out[0].json.contains("\"frames\":3"), "{}", out[0].json);
    }

    #[test]
    fn a_table_takes_the_morph_its_file_or_text_file_names() {
        let table = cycle(2048).repeat(4);
        let mut b = Batch::new(Options::default());
        for (i, text) in [
            "<!>2048 10000000 wavetable",
            "<!>2048 30000000 x",
            "<!>2048 70000000",
            "<!>2048",
        ]
        .iter()
        .enumerate()
        {
            b.add(&format!("t{i}.wav"), wav_bytes_clm(&[&table], 44_100, Some(text), None));
        }
        let out = drain(&mut b);
        assert_eq!(out.len(), 4);
        assert!(out[0].json.contains("\"morph\":1"), "{}", out[0].json);
        assert!(
            out[0].json.contains("played as 256 with the morph frames"),
            "{}",
            out[0].json
        );
        assert!(out[1].json.contains("\"morph\":2"), "{}", out[1].json);
        assert!(out[1].json.contains("not established"), "{}", out[1].json);
        assert!(
            out[2].json.contains("\"morph\":0") && out[2].json.contains("code 7"),
            "{}",
            out[2].json
        );
        assert!(
            out[3].json.contains("\"morph\":0") && out[3].json.contains("names no interpolation"),
            "{}",
            out[3].json
        );

        let mut b = Batch::new(Options {
            target: Target::Wavetable,
            osc: 0,
            mode: Mode::Auto,
        });
        b.add("Lead.txt", b"[1000]\n".to_vec());
        b.add("Lead.wav", wav_bytes(&[&cycle(1000).repeat(8)], 44_100, None, None));
        b.add("Pad.wav", wav_bytes(&[&cycle(1000).repeat(9)], 44_100, None, None));
        let out = drain(&mut b);
        assert_eq!(out.len(), 2);
        assert!(out[0].json.contains("\"morph\":1"), "{}", out[0].json);
        assert!(out[0].json.contains("asks for interpolated frames"), "{}", out[0].json);
        assert!(
            out[1].json.contains("\"morph\":0") && out[1].json.contains("no morph type"),
            "{}",
            out[1].json
        );
    }

    #[test]
    fn shapes_tunings_midi_and_refusals() {
        let mut b = Batch::new(Options::default());
        b.add("Shapes/Ramp.shp", shp_bytes(&[(0.0, 0.0, 0.5), (1.0, 1.0, 0.5)]));
        b.add(
            "et.scl",
            b"twelve\n12\n100.0\n200.0\n300.0\n400.0\n500.0\n600.0\n700.0\n800.0\n900.0\n1000.0\n1100.0\n2/1\n"
                .to_vec(),
        );
        b.add("clip.mid", b"MThd\0\0\0\x06\0\0\0\x01\0\x60".to_vec());
        b.add("Up.XferArp", b"XferJson\0".to_vec());
        let cbor = crate::preset::survey::tests::sample_cbor();
        b.add(
            "Banks/Mine.XferArpBank",
            crate::preset::survey::tests::container(
                "{\"fileType\":\"XferArpBank\",\"productVersion\":\"2.1.5\"}",
                &cbor,
            ),
        );
        b.add("song.mp3", b"ID3".to_vec());
        b.add("Bad.wav", b"RIFF\0\0\0\0WAVE".to_vec());
        b.add("readme.txt", b"hello".to_vec());
        let out = drain(&mut b);
        let kinds: Vec<String> = out.iter().map(kind_of).collect();
        assert_eq!(kinds, ["shape", "tuning", "midi", "error", "error", "error", "error"]);
        assert!(out[3].json.contains("\"code\":\"reference\""), "{}", out[3].json);
        assert!(out[3].json.contains("not opened as the reference"), "{}", out[3].json);
        assert!(
            out[4]
                .json
                .contains("file type \\\"XferArpBank\\\", saved by version 2.1.5"),
            "{}",
            out[4].json
        );
        assert!(out[4]
            .json
            .contains("top-level entries (2): Arp0 {plainParams}; ArpClip0 [2 items]"));
        assert!(out[0].json.contains("\"points\":[[0,0,0],[1,1,0]]"), "{}", out[0].json);
        assert_eq!(out[1].bufs[0].len(), 128);
        assert!(out[1].bufs[0].iter().all(|v| v.abs() < 1e-3));
        assert_eq!(&out[2].bytes[..4], b"MThd");
        assert!(out[5].json.contains("\"code\":\"compressed\""));
        assert!(b.summary_json().contains("of other types skipped"));
    }

    #[test]
    fn zips_route_entries_and_duplicates_are_skipped() {
        let wav = wav_bytes(&[&cycle(2048).repeat(2)], 44_100, Some(2048), None);
        let shp = shp_bytes(&[(0.0, 1.0, 0.5), (1.0, 0.0, 0.5)]);
        let zip = crate::preset::zip::tests::build(&[
            ("Tables/A.wav", &wav[..], true),
            ("Tables/B.wav", &wav[..], false),
            ("LFO Shapes/Down.shp", &shp[..], true),
            ("__MACOSX/._A.wav", b"junk", false),
            ("Tables/FolderInfo.txt", b"[1024]", false),
        ]);
        let mut b = Batch::new(Options::default());
        assert!(b.wants("Pack.zip", zip.len()));
        assert!(!b.wants("Pack/readme.pdf", 10));
        assert!(b.wants("Big.SerumPack", MAX_IMPORT_BYTES + 1));
        b.add("Pack.zip", zip);
        let out = drain(&mut b);
        let kinds: Vec<String> = out.iter().map(kind_of).collect();
        assert_eq!(kinds, ["wavetable", "shape"]);
        assert!(out[0].json.contains("\"path\":\"Pack/Tables/A.wav\""));
        assert!(b.summary_json().contains("repeated in the import skipped"));
        assert_eq!(
            parse_override(b"[1024]"),
            Some(Override {
                split: 1024,
                interp: true
            })
        );
        assert_eq!(parse_override(b"[12]"), None);
        assert_eq!(folder_target("A/Noise/x.wav"), Target::Noise);
        assert_eq!(folder_target("Lib/Impulse Responses/Hall.wav"), Target::Impulse);
        assert_eq!(folder_target("IRs/Plate.flac"), Target::Impulse);
        assert_eq!(folder_target("Hall IR.wav"), Target::Wavetable);
        assert_eq!(Target::from_code(4), Target::Impulse);
        assert_eq!(folder_target("noise.wav"), Target::Wavetable);
        assert_eq!(strip_ext("a.b/c"), "a.b/c");
    }

    #[test]
    fn a_pack_that_is_a_zip_is_unpacked_like_a_folder_and_any_other_pack_is_reported() {
        let wav = wav_bytes(&[&cycle(2048).repeat(2)], 44_100, Some(2048), None);
        let zip = crate::preset::zip::tests::build(&[("Tables/A.wav", &wav[..], true)]);
        let mut b = Batch::new(Options::default());
        b.add("Mine.SerumPack", zip);
        b.add("Other.SerumPack", b"not a zip".to_vec());
        let out = drain(&mut b);
        let kinds: Vec<String> = out.iter().map(kind_of).collect();
        assert_eq!(kinds, ["wavetable", "error"]);
        assert!(
            out[0].json.contains("\"path\":\"Mine/Tables/A.wav\""),
            "{}",
            out[0].json
        );
        assert!(out[1].json.contains("Import Preset Pack"), "{}", out[1].json);
    }

    #[test]
    fn an_sfz_folder_becomes_one_instrument_whose_samples_are_not_imported_again() {
        use crate::assets::instrument::tests::wav16;
        let mut b = Batch::new(Options::default());
        b.add("Keys/Samples/c4.wav", wav16(&[&[0.25; 64]], 44_100, None, None));
        b.add(
            "Keys/keys.sfz",
            b"<control> default_path=Samples/\n<region> sample=C4.WAV key=60 amp_veltrack=10\n#include \"part.sfz\"\n"
                .to_vec(),
        );
        b.add(
            "Keys/part.sfz",
            b"<region> sample=e4.wav key=64 amp_veltrack=20\n<region> sample=../../../up.wav\n".to_vec(),
        );
        b.add(
            "Keys/Samples/e4.wav",
            wav16(&[&[0.5; 32], &[0.5; 32]], 48_000, Some(64), None),
        );
        b.add(
            "Keys/Other/pad.wav",
            wav16(&[&cycle(512).repeat(8)], 44_100, None, None),
        );
        let out = drain(&mut b);
        let kinds: Vec<String> = out.iter().map(kind_of).collect();
        assert_eq!(
            kinds,
            ["instrument", "instrument-sample", "instrument-sample", "wavetable"]
        );
        let head = &out[0].json;
        assert!(head.contains("\"name\":\"keys\""), "{head}");
        assert!(head.contains("\"zones\":2,\"samples\":2"), "{head}");
        assert_eq!(
            head.matches("amp_veltrack").count(),
            1,
            "reported once per file: {head}"
        );
        assert!(head.contains("outside the imported folder"), "{head}");
        let head = instrument_store::decode_head(&out[0].bytes).unwrap();
        assert_eq!(head.zones.len(), 2 * bass_synth_dsp::multisample::ZONE_FLOATS);
        assert_eq!(
            (head.samples[0].channels, head.samples[0].frames, head.samples[0].int16),
            (1, 64, true)
        );
        assert_eq!(
            (head.samples[1].channels, head.samples[1].frames, head.samples[1].int16),
            (2, 32, true)
        );
        assert!(
            out[1].json.contains("\"index\":0,\"of\":2,\"last\":false"),
            "{}",
            out[1].json
        );
        assert!(
            out[2].json.contains("\"index\":1,\"of\":2,\"last\":true"),
            "{}",
            out[2].json
        );
        assert_eq!(out[2].bytes.len(), 24 + 32 * 2 * 2, "16-bit frames after the file head");
        assert!(b.summary_json().starts_with("{\"kept\":2,"), "{}", b.summary_json());
    }

    #[test]
    fn an_sfz_in_a_zip_reads_its_samples_from_the_zip() {
        use crate::assets::instrument::tests::wav16;
        let wav = wav16(&[&[0.25; 64]], 44_100, None, Some((8, 47)));
        let zip = crate::preset::zip::tests::build(&[
            ("Keys/keys.sfz", &b"<region> sample=Samples\\c4.wav"[..], true),
            ("Keys/Samples/c4.wav", &wav[..], true),
        ]);
        let mut b = Batch::new(Options::default());
        b.add("Pack.zip", zip);
        let out = drain(&mut b);
        let kinds: Vec<String> = out.iter().map(kind_of).collect();
        assert_eq!(kinds, ["instrument", "instrument-sample"]);
        assert!(
            out[1].json.contains("\"path\":\"Pack/Keys/Samples/c4.wav\""),
            "{}",
            out[1].json
        );
        let z = instrument_store::decode_head(&out[0].bytes).unwrap().zones;
        assert_eq!(&z[12..15], &[2.0, 8.0, 48.0], "the file's loop, continuous by default");
    }

    #[test]
    fn an_sfz_whose_samples_leave_the_drop_is_refused() {
        let mut b = Batch::new(Options::default());
        b.add(
            "Keys/keys.sfz",
            b"<region> sample=../../secret.wav\n<region> sample=/etc/x.wav".to_vec(),
        );
        let out = drain(&mut b);
        assert_eq!(out.len(), 1);
        assert_eq!(kind_of(&out[0]), "error");
    }

    #[test]
    fn text_files_are_read_first_and_results_wait_for_every_file_when_an_sfz_is_picked() {
        let mut b = Batch::new(Options::default());
        let order = b.read_order(&["Keys/a.wav", "Keys/a.txt", "Keys/keys.sfz", "x.TXT"]);
        assert_eq!(order, [1, 3, 0, 2]);
        b.add("Keys/keys.sfz", b"<region> sample=a.wav".to_vec());
        assert!(b.next_item().is_none(), "held until the audio is in");
        b.add(
            "Keys/a.wav",
            crate::assets::instrument::tests::wav16(&[&[0.25; 16]], 44_100, None, None),
        );
        b.input_done();
        assert_eq!(kind_of(&b.next_item().unwrap()), "instrument");
        let mut plain = Batch::new(Options::default());
        plain.read_order(&["a.wav"]);
        plain.add("a.wav", wav_bytes(&[&cycle(512).repeat(4)], 44_100, None, None));
        assert!(plain.next_item().is_some(), "nothing to wait for");
    }
}

//! Reference preset and LFO shape files: container readers, the mapping to our parameters and the
//! import entry point. Every failure is an `Error` with a message fit for the user; nothing panics.

extern crate std;

pub mod batch;
pub mod export;
mod fxp;
mod inflate;
pub(crate) mod json;
mod map;
pub mod missing;
mod report;
pub mod survey;
mod value;
pub mod zip;

pub use export::{export_ref_preset, export_ref_shape};
pub use map::{FxCopy, Graph, Mapped, Point, Sample};
pub use report::{group, Entry, Report};

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use bass_synth_dsp::modulation::LFO_MAX_POINTS;
use bass_synth_dsp::BassSynthEngine;
use map::{curve_to_points, Curve};
use value::{decode_cbor, js_round, Value};

pub(crate) mod fm {
    pub fn pow(a: f64, b: f64) -> f64 {
        a.powf(b)
    }

    pub fn log10(a: f64) -> f64 {
        a.log10()
    }

    pub fn log2(a: f64) -> f64 {
        a.log2()
    }

    pub fn ln(a: f64) -> f64 {
        a.ln()
    }

    pub fn floor(a: f64) -> f64 {
        a.floor()
    }

    pub fn exp(a: f64) -> f64 {
        a.exp()
    }
}

pub struct Limits {
    pub max_file: usize,
    pub max_header: usize,
    pub max_body: usize,
    pub max_depth: usize,
}

pub const PRESET_LIMITS: Limits = Limits {
    max_file: 128 << 20,
    max_header: 1 << 20,
    max_body: 192 << 20,
    max_depth: 48,
};

pub struct LegacyLimits {
    pub max_file: usize,
    pub min_blob: usize,
    pub max_blob: usize,
    pub max_extra: usize,
}

pub const LEGACY_LIMITS: LegacyLimits = LegacyLimits {
    max_file: 64 << 20,
    min_blob: 0x4b00,
    max_blob: 1 << 20,
    max_extra: 96 << 20,
};

/// Largest single file the importer reads.
pub const MAX_IMPORT_BYTES: usize = 64 << 20;

const MAGIC: &[u8] = b"XferJson\0";
const BODY_FORMAT: usize = 2;
const PRESET_TYPE: &str = "SerumPreset";
const SHAPE_TYPE: &str = "XferShape";
const LEGACY_MAGIC: &[u8] = b"CcnK";
const LEGACY_SHAPE_MAGIC: &[u8] = b"SERUMSHP";

#[derive(Clone, Debug, PartialEq)]
pub struct Error {
    pub code: &'static str,
    pub message: String,
}

fn fail<T>(code: &'static str, message: impl Into<String>) -> Result<T, Error> {
    Err(Error {
        code,
        message: message.into(),
    })
}

fn mb(n: usize) -> f64 {
    js_round(n as f64 / 1_048_576.0)
}

fn u32_le(b: &[u8], o: usize) -> usize {
    b.get(o..o + 4)
        .map_or(0, |s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]) as usize)
}

fn u32_be(b: &[u8], o: usize) -> usize {
    b.get(o..o + 4)
        .map_or(0, |s| u32::from_be_bytes([s[0], s[1], s[2], s[3]]) as usize)
}

/// What a file holds. New asset kinds (wavetables, noises, effect racks...) get a variant here and in `Imported`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Preset,
    Shape,
}

pub enum Imported {
    Preset(Mapped),
    Shape(Graph),
}

struct Container<'a> {
    file_type: json::Member,
    header: String,
    body_len: usize,
    compressed: &'a [u8],
}

fn read_container<'a>(b: &'a [u8], limits: &Limits) -> Result<Container<'a>, Error> {
    if b.len() > limits.max_file {
        return fail("size", format!("File is too large ({} MB)", mb(b.len())));
    }
    if b.len() < MAGIC.len() + 8 {
        return fail("magic", "Not a reference preset file (too short)");
    }
    if !b.starts_with(MAGIC) {
        return fail("magic", "Not a reference preset file (unknown format)");
    }
    let mut o = MAGIC.len();
    let head_len = u32_le(b, o);
    if u32_le(b, o + 4) != 0 || head_len > limits.max_header {
        return fail("header", "Preset header is too large");
    }
    o += 8;
    if o + head_len + 8 > b.len() {
        return fail("truncated", "Preset file is truncated (header)");
    }
    let text = String::from_utf8_lossy(&b[o..o + head_len]).into_owned();
    let file_type = match json::object_member(&text, "fileType") {
        Ok(m) => m,
        Err(()) if json::object_member(&format!("{{\"v\":{}}}", text), "v").is_ok() => {
            return fail("header", "Preset header is not an object")
        }
        Err(()) => return fail("header", "Preset header is not valid JSON"),
    };
    o += head_len;
    let body_len = u32_le(b, o);
    let body_format = u32_le(b, o + 4);
    o += 8;
    if body_format != BODY_FORMAT {
        return fail("format", format!("Unsupported preset body format {}", body_format));
    }
    if body_len == 0 {
        return fail("body", "Preset body is empty");
    }
    if body_len > limits.max_body {
        return fail("size", format!("Preset body is too large ({} MB)", mb(body_len)));
    }
    if o >= b.len() {
        return fail("truncated", "Preset file is truncated (body)");
    }
    Ok(Container {
        file_type,
        header: text,
        body_len,
        compressed: &b[o..],
    })
}

/// zstd frame -> exactly `length` bytes; anything else is an error (decompression-bomb guard).
fn inflate_body(z: &[u8], length: usize) -> Result<Vec<u8>, Error> {
    if z.len() < 6 || !z.starts_with(&[0x28, 0xb5, 0x2f, 0xfd]) {
        return fail("body", "Preset body is not zstd data");
    }
    let fhd = z[4];
    let (fcs_flag, single, dict) = (fhd >> 6, (fhd >> 5) & 1, fhd & 3);
    if dict != 0 {
        return fail("body", "Preset body needs a zstd dictionary (unsupported)");
    }
    if fcs_flag == 0 && single == 0 {
        return fail("body", "Preset body does not declare its size");
    }
    let p = 5 + if single == 1 { 0 } else { 1 };
    let fcs_bytes = if fcs_flag == 0 { 1 } else { 1 << fcs_flag };
    let mut declared: u64 = 0;
    for i in (0..fcs_bytes).rev() {
        declared = declared.wrapping_mul(256) + *z.get(p + i).unwrap_or(&0) as u64;
    }
    if fcs_flag == 1 {
        declared += 256;
    }
    if declared != length as u64 {
        return fail("body", "Preset body size does not match its header");
    }
    let mut out = alloc::vec![0u8; length];
    match ruzstd::decoding::FrameDecoder::new().decode_all(z, &mut out) {
        Ok(n) if n == length => Ok(out),
        Ok(_) => fail("body", "Preset body is corrupt (size)"),
        Err(e) => fail("body", format!("Preset body is corrupt ({})", e)),
    }
}

/// Author, description and tags a newer container's header names (all empty for other files).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HeaderMeta {
    pub author: String,
    pub description: String,
    pub tags: Vec<String>,
}

pub fn header_meta(b: &[u8]) -> HeaderMeta {
    let Ok(c) = read_container(b, &PRESET_LIMITS) else {
        return HeaderMeta::default();
    };
    let text = c.header.as_str();
    let str_of = |key: &str| match json::object_member(text, key) {
        Ok(json::Member::Str(s)) => crate::user_presets::clean_text(&s),
        _ => String::new(),
    };
    let tags = match json::object_member(text, "tags") {
        Ok(json::Member::Other(list)) => crate::user_presets::clean_tags(crate::user_presets::string_list(&list)),
        _ => Vec::new(),
    };
    HeaderMeta {
        author: str_of("presetAuthor"),
        description: str_of("presetDescription"),
        tags,
    }
}

fn type_name(m: &json::Member) -> Option<String> {
    match m {
        json::Member::Missing => None,
        json::Member::Str(s) | json::Member::Other(s) => Some(s.chars().take(40).collect()),
    }
}

/// Newer container -> decoded parameter tree, checked against the expected file type.
fn parse_container(b: &[u8], want: &str) -> Result<value::Map, Error> {
    let c = read_container(b, &PRESET_LIMITS)?;
    if let Some(t) = type_name(&c.file_type).filter(|t| t != want) {
        let what = if want == SHAPE_TYPE { "an LFO shape" } else { "a preset" };
        return fail("type", format!("This file is a \"{}\", not {}", t, what));
    }
    let body = inflate_body(c.compressed, c.body_len)?;
    match decode_cbor(&body, PRESET_LIMITS.max_depth) {
        Ok(Value::Map(m)) => Ok(m),
        Ok(_) => fail("cbor", "Preset body is not a parameter map"),
        Err(e) => fail("cbor", e.message()),
    }
}

fn ascii(b: &[u8], o: usize, len: usize) -> &[u8] {
    b.get(o..o + len).unwrap_or(&[])
}

struct Legacy {
    blob: Vec<u8>,
    extra: Option<Vec<u8>>,
}

/// Older preset: big-endian program header, opaque chunk = zlib(parameter blob)
/// [+ zlib(embedded tables and tuning)].
fn read_legacy(b: &[u8], limits: &LegacyLimits) -> Result<Legacy, Error> {
    if b.len() > limits.max_file {
        return fail("size", format!("File is too large ({} MB)", mb(b.len())));
    }
    if b.len() < 64 || !b.starts_with(LEGACY_MAGIC) {
        return fail("magic", "Not a reference preset file (unknown format)");
    }
    match ascii(b, 8, 4) {
        b"FPCh" => {}
        b"FxCk" => return fail("type", "Preset stores no chunk (unsupported)"),
        _ => return fail("type", "Not a single-preset file"),
    }
    if ascii(b, 16, 4) != b"XfsX" {
        return fail("type", "Preset belongs to another plug-in");
    }
    let chunk_len = u32_be(b, 56);
    if chunk_len < 8 || 60 + chunk_len > b.len() {
        return fail("truncated", "Preset file is truncated (chunk)");
    }
    let chunk = &b[60..60 + chunk_len];
    let (blob, end) = match inflate::inflate(chunk, true, limits.max_blob) {
        Ok(r) => r,
        Err(e) => return fail("body", format!("Preset data is corrupt ({})", e)),
    };
    if blob.len() < limits.min_blob {
        return fail("body", "Preset data is too short");
    }
    let extra = match chunk.get(end..) {
        Some(rest) if rest.len() >= 2 && rest[0] == 0x78 => {
            inflate::inflate(rest, true, limits.max_extra).ok().map(|x| x.0)
        }
        _ => None,
    };
    Ok(Legacy { blob, extra })
}

/// Older LFO shape file: magic, five u32, u32 flags; curve, x and y arrays of 480 doubles; u32, u32, point count.
fn read_legacy_shape(b: &[u8]) -> Result<Curve, Error> {
    const ARRAYS: usize = 0x20;
    const CAP: usize = 480;
    const TAIL: usize = ARRAYS + 8 * 3 * CAP;
    if b.len() < TAIL + 12 || b.len() > 65536 || !b.starts_with(LEGACY_SHAPE_MAGIC) {
        return fail("magic", "Not a reference LFO shape file");
    }
    let n = u32_le(b, TAIL + 8);
    if !(1..CAP).contains(&n) {
        return fail("body", "LFO shape has an invalid point count");
    }
    let read = |k: usize| -> Vec<f64> {
        (0..=n)
            .map(|i| {
                let o = ARRAYS + 8 * (k * CAP + i);
                let v = f64::from_le_bytes(b[o..o + 8].try_into().unwrap_or([0; 8]));
                if v.is_finite() {
                    v
                } else {
                    0.0
                }
            })
            .collect()
    };
    Ok(Curve {
        c: Some(read(0)),
        x: read(1),
        y: read(2),
    })
}

fn read_shape(b: &[u8]) -> Result<Curve, Error> {
    if b.starts_with(LEGACY_SHAPE_MAGIC) {
        return read_legacy_shape(b);
    }
    let data = parse_container(b, SHAPE_TYPE)?;
    match data.obj("LFO").filter(|l| l.truthy("xVals")).and_then(Curve::from_map) {
        Some(c) => Ok(c),
        None => fail("body", "LFO shape file holds no curve"),
    }
}

fn header_type(b: &[u8]) -> Option<String> {
    read_container(b, &PRESET_LIMITS)
        .ok()
        .and_then(|c| type_name(&c.file_type))
}

/// File type named in a newer container's header, when the file is one and names it.
pub fn container_type(b: &[u8]) -> Option<String> {
    if b.starts_with(MAGIC) {
        header_type(b)
    } else {
        None
    }
}

/// True for the file types the preset importer maps (presets and LFO shapes).
pub fn is_mapped_type(t: &str) -> bool {
    t == PRESET_TYPE || t == SHAPE_TYPE
}

/// Chooses what a file holds from its first bytes, then its header, then its extension.
/// `None`: not a file this importer reads.
pub fn detect(b: &[u8], path: &str) -> Option<Kind> {
    let ext = path
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    if b.starts_with(LEGACY_SHAPE_MAGIC) {
        return Some(Kind::Shape);
    }
    if b.starts_with(LEGACY_MAGIC) {
        return Some(Kind::Preset);
    }
    if b.starts_with(MAGIC) {
        return Some(match header_type(b).as_deref() {
            Some(SHAPE_TYPE) => Kind::Shape,
            None if ext == "xfershape" => Kind::Shape,
            _ => Kind::Preset,
        });
    }
    match ext.as_str() {
        "serumpreset" | "fxp" => Some(Kind::Preset),
        "xfershape" | "shp" => Some(Kind::Shape),
        _ => None,
    }
}

/// File bytes of a known kind -> mapped preset or LFO shape.
pub fn import(b: &[u8], kind: Kind) -> Result<Imported, Error> {
    if b.len() > MAX_IMPORT_BYTES {
        return fail("size", format!("File is too large ({} MB)", mb(b.len())));
    }
    match kind {
        Kind::Shape => {
            let g = curve_to_points(&read_shape(b)?).filter(|g| g.points.len() >= 2);
            g.map(Imported::Shape)
                .map_or_else(|| fail("body", "LFO shape holds no usable points"), Ok)
        }
        Kind::Preset if b.len() >= 60 && b.starts_with(LEGACY_MAGIC) => {
            let l = read_legacy(b, &LEGACY_LIMITS)?;
            match fxp::map_legacy(&l.blob, l.extra.as_deref()) {
                Some(m) => Ok(Imported::Preset(m)),
                None => fail("body", "Preset data is too short"),
            }
        }
        Kind::Preset => Ok(Imported::Preset(map::map_preset(&parse_container(b, PRESET_TYPE)?))),
    }
}

fn round_to(v: f64, scale: f64) -> f64 {
    js_round(v * scale) / scale
}

/// The tables the enabled oscillators of a mapped preset name and this synth does not have.
pub fn missing_tables(m: &Mapped) -> Vec<missing::MissingTable> {
    missing::group(&m.missing_tables, |o| {
        m.get(map::osc_id(o, 0)).is_some_and(|v| v >= 0.5)
    })
}

/// Our patch text for a mapped preset: init patch, mapped parameters, LFO graphs.
pub fn patch_text(m: &Mapped) -> String {
    let mut e = BassSynthEngine::new(48_000.0);
    e.init_patch();
    for &(id, v) in &m.params {
        e.set_param(id, v as f32);
    }
    for (lfo, pts) in &m.graphs {
        let n = pts.len().min(LFO_MAX_POINTS);
        let mut blob = Vec::with_capacity(4 + 3 * n);
        blob.extend_from_slice(&[1.0, 8.0, 8.0, n as f32]);
        for p in &pts[..n] {
            blob.extend_from_slice(&[
                round_to(p[0], 1e6) as f32,
                round_to(p[1], 1e6) as f32,
                round_to(p[2], 1e4) as f32,
            ]);
        }
        e.set_lfo_graph_blob(*lfo, &blob);
    }
    let mut text = e.export_patch();
    for line in m.fx_copy_lines() {
        text.push_str(&line);
        text.push('\n');
    }
    for line in m.curve_lines() {
        text.push_str(&line);
        text.push('\n');
    }
    text
}

/// Graph points as stored in the LFO editor's user shapes.
pub fn shape_points(g: &Graph) -> Vec<Point> {
    g.points
        .iter()
        .map(|p| [round_to(p[0], 1e5), round_to(p[1], 1e5), round_to(p[2], 1e4)])
        .collect()
}

/// Report lines for a shape: (mapped, approximated).
pub fn shape_report(g: &Graph) -> (usize, Vec<Entry>) {
    let mut approx = Vec::new();
    let e = |note: &str| Entry {
        label: "LFO shape".to_string(),
        note: note.to_string(),
    };
    if g.bent {
        approx.push(e("segment curvature approximated"));
    }
    if g.truncated {
        approx.push(e("shape cut to 64 points"));
    }
    (g.points.len().saturating_sub(approx.len()), approx)
}

pub use json::push_str as push_json_str;
pub use value::js_num;

#[cfg(test)]
mod tests;

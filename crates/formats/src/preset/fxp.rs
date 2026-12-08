//! Older reference preset (parameter blob + embedded tables) -> the parameter tree `map` reads, then
//! the parts that tree cannot express (matrix, FX order) written straight to our ids. Offsets and value
//! laws were worked out from saved files; anything not decoded is reported.

use super::fm;
use super::map::{map_preset, osc_id, ref_cutoff_hz, Mapped};
use super::report::Entry;
use super::value::{jclamp, jmax, js_num, js_num3, js_round, Map, Value};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use bass_synth_dsp::modulation::{is_mod_dest, mod_slot_param_id};

const PARAMS: usize = 0x3460;
const COUNT: usize = 248;
const MTX_LOW: usize = 0x20;
const MTX_HIGH: usize = 0x5100;
const MTX_STRIDE: usize = 0x28;
const TABLE_A: usize = 0x3c08;
const TABLE_B: usize = 0x3e08;
const NOISE: usize = 0x4008;
const PATH_LEN: usize = 0x200;
const FX_ORDER: usize = 0x3be0;
const MACRO_NAMES: usize = 0x4a60;

// Parameter indices inside the blob (normalised 0..1 floats).
const P_MASTER: usize = 0;
const P_OSC: [usize; 2] = [1, 14];
const P_NOISE_LEVEL: usize = 27;
const P_NOISE_PAN: usize = 30;
const P_SUB_LEVEL: usize = 33;
const P_SUB_PAN: usize = 34;
const P_ENV: [usize; 3] = [35, 51, 56];
const P_ENV_CURVE: usize = 71;
const P_OSC_ON: usize = 40;
const P_FILTER: usize = 44;
const P_LFO_RATE: usize = 61;
const P_FX_ON: usize = 154;
const P_MTX_AMOUNT: usize = 180;
const P_TO_FILTER: usize = 212;
const P_FILTER_ON: usize = 216;
const P_MACRO: usize = 217;

// Offsets inside an oscillator block.
const O_VOL: usize = 0;
const O_PAN: usize = 1;
const O_OCTAVE: usize = 2;
const O_FINE: usize = 3;
const O_COARSE: usize = 4;
const O_UNISON: usize = 5;
const O_DETUNE: usize = 6;
const O_BLEND: usize = 7;
const O_WARP: usize = 8;
const O_SEMI: usize = 9;
const O_POS: usize = 10;
const O_RAND_PHASE: usize = 11;
const O_PHASE: usize = 12;

/// Index ranges this module turns into something; any other index holding a non-neutral value is reported.
const DECODED: [(usize, usize); 20] = [
    (0, 1),
    (1, 13),
    (14, 13),
    (27, 1),
    (30, 1),
    (33, 2),
    (35, 5),
    (40, 4),
    (44, 6),
    (51, 10),
    (61, 4),
    (71, 9),
    (154, 10),
    (180, 32),
    (212, 9),
    (28, 1),
    (50, 1),
    (65, 2),
    (170, 2),
    (81, 73),
];

/// Most common value of each index across saved files (an untouched control).
const DEFAULTS: [f64; 248] = [
    0.7, 0.75, 0.5, 0.5, 0.5, 0.5, 0.0, 0.5, 0.75, 0.0, 0.5, 0.0, 1.0, 0.5, 0.0, 0.5, 0.5, 0.5, 0.5, 0.0, 0.5, 0.75,
    0.0, 0.5, 0.0, 1.0, 0.5, 0.25, 0.5, 0.5, 0.5, 0.0, 0.0, 0.75, 0.5, 0.11, 0.0, 0.5, 1.0, 0.215, 1.0, 1.0, 0.0, 0.0,
    0.0112, 0.5, 0.1, 0.0, 0.0, 1.0, 0.5, 0.11, 0.0, 0.5, 1.0, 0.215, 0.11, 0.0, 0.5, 1.0, 0.215, 0.5, 0.5, 0.5, 0.5,
    0.0, 0.5, 0.0, 0.0, 0.2512, 0.2512, 0.4995, 0.6, 0.666, 0.4995, 0.6, 0.666, 0.4995, 0.666, 0.6, 0.5, 0.2, 0.35,
    0.35, 0.0, 0.25, 0.35, 0.2, 0.333, 0.666, 0.6, 0.6, 0.5, 0.5, 0.0, 0.0, 1.0, 0.25, 0.0, 0.0, 0.5, 0.5, 0.0, 1.0,
    0.0, 0.25, 1.0, 0.5, 0.5, 1.0, 0.0, 0.25, 0.5, 0.5, 0.8, 0.5, 0.5, 0.0, 0.25, 0.5, 0.0, 1.0, 0.1, 0.5, 0.3, 0.5,
    0.8, 1.0, 0.0, 0.625, 0.625, 0.0, 0.4, 0.5, 0.5, 0.5, 0.75, 0.3, 0.3, 0.0, 0.0, 1.0, 0.0, 0.5, 0.0, 0.0, 0.0, 0.5,
    0.4, 0.25, 0.5714, 0.0, 0.5, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.0, 1.0, 1.0, 0.5417, 0.4583, 0.0,
    0.0, 0.0, 0.5, 1.0, 1.0, 0.5, 0.5, 0.5, 0.5, 0.0, 0.0, 0.5, 1.0, 1.0, 1.0, 0.5, 1.0, 0.5, 1.0, 0.5, 1.0, 0.5, 1.0,
    0.5, 1.0, 0.5, 1.0, 0.5, 1.0, 0.5, 1.0, 0.5, 1.0, 0.5, 1.0, 0.5, 1.0, 0.5, 1.0, 0.5, 1.0, 0.5, 1.0, 1.0, 1.0, 0.0,
    0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.5, 0.0, 0.0, 0.0, 0.0, 0.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
    0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
];

/// Filter menu order assumed: the plain slopes first, then the dual (multi) types.
const FILTER_KEYS: [&str; 43] = [
    "MgL6",
    "MgL12",
    "MgL18",
    "MgL24",
    "L6",
    "L12",
    "L18",
    "L24",
    "H6",
    "H12",
    "H18",
    "H24",
    "B12",
    "B24",
    "P12",
    "P24",
    "N12",
    "N24",
    "LH12",
    "LH12",
    "LB12",
    "LP12",
    "LN12",
    "HB12",
    "HP12",
    "HN12",
    "BP12x2",
    "PP12",
    "PN12",
    "NN12",
    "LBH12",
    "LPH12",
    "LNH12",
    "BPN12",
    "CombL6P",
    "FlangeL6P",
    "PhaseL6P",
    "CombH6P2",
    "FlangeH6P",
    "PhaseH6P",
    "CombHL6P",
    "FlangeHL6P",
    "Phase48HL6P",
];

/// Matrix source ids (assumed from how presets use them) -> ids of the newer format, with labels; the newer id
/// goes through the engine's table (`matrix::import_source`).
const SOURCES: [(u16, u32, &str); 14] = [
    (1, 1, "mod wheel"),
    (2, 2, "ENV 1"),
    (3, 3, "ENV 2"),
    (4, 4, "ENV 3"),
    (5, 6, "LFO 1"),
    (6, 7, "LFO 2"),
    (7, 8, "LFO 3"),
    (8, 9, "LFO 4"),
    (9, 16, "velocity"),
    (10, 17, "note"),
    (24, 25, "macro 1"),
    (25, 26, "macro 2"),
    (26, 27, "macro 3"),
    (27, 28, "macro 4"),
];

fn source(id: u16) -> Option<(f64, &'static str)> {
    SOURCES
        .iter()
        .find(|s| s.0 == id)
        .map(|s| (bass_synth_dsp::matrix::import_source(s.1) as u8 as f64, s.2))
}

/// Matrix destination (blob parameter index) -> (our id, amount scale, label).
fn dest(i: u16) -> Option<(u32, f64, String)> {
    let i = i as usize;
    let cut_scale = fm::log2(22050.0 / 8.1758) / fm::log2(20000.0 / 20.0);
    for (o, &b) in P_OSC.iter().enumerate() {
        let n = if o == 1 { "OSC B" } else { "OSC A" };
        let hit = match i.checked_sub(b) {
            Some(O_VOL) => Some((osc_id(o, 18), 1.0, "level")),
            Some(O_PAN) => Some((osc_id(o, 17), 1.0, "pan")),
            Some(O_FINE) => Some((osc_id(o, 5), 1.0, "fine")),
            Some(O_COARSE) => Some((3700 + o as u32, 1.0, "coarse pitch")),
            Some(O_DETUNE) => Some((osc_id(o, 8), 1.0, "detune")),
            Some(O_BLEND) => Some((osc_id(o, 9), 1.0, "blend")),
            Some(O_WARP) => Some((osc_id(o, 14), 1.0, "warp")),
            Some(O_POS) => Some((osc_id(o, 6), 1.0, "table position")),
            Some(O_OCTAVE) => Some((3700 + o as u32, 96.0 / 128.0, "octave (as coarse pitch)")),
            Some(O_SEMI) => Some((3700 + o as u32, 24.0 / 128.0, "semitone (as coarse pitch)")),
            _ => None,
        };
        if let Some((id, scale, what)) = hit {
            return Some((id, scale, format!("{} {}", n, what)));
        }
    }
    let simple = |id: u32, scale: f64, label: &str| Some((id, scale, label.to_string()));
    match i {
        P_NOISE_LEVEL => return simple(172, 1.0, "NOISE level"),
        P_SUB_LEVEL => return simple(163, 1.0, "SUB level"),
        P_SUB_PAN => return simple(164, 1.0, "SUB pan"),
        45 => return simple(182, cut_scale, "FILTER cutoff"),
        46 => return simple(183, 1.0, "FILTER resonance"),
        47 => return simple(184, 1.0, "FILTER drive"),
        48 => return simple(185, 1.0, "FILTER var"),
        49 => return simple(186, 1.0, "FILTER mix"),
        28 => return simple(173, 1.0, "NOISE pitch"),
        50 => return simple(188, 1.0, "FILTER pan"),
        61..=64 => return Some((233 + 10 * (i - 61) as u32, 1.0, format!("LFO {} rate", i - 60))),
        217..=220 => return Some((10 + (i - 217) as u32, 1.0, format!("MACRO {}", i - 216))),
        _ => {}
    }
    for (e, &b) in P_ENV.iter().enumerate() {
        if (b..b + 5).contains(&i) {
            let k = i - b;
            let stage = ["attack", "hold", "decay", "sustain", "release"][k];
            return Some((200 + 10 * e as u32 + k as u32, 1.0, format!("ENV {} {}", e + 1, stage)));
        }
    }
    let fx = match i {
        81 => (1459, "Reverb mix"),
        82 => (1456, "Reverb size"),
        88 => (1472, "EQ low freq"),
        89 => (1477, "EQ high freq"),
        92 => (1471, "EQ low gain"),
        93 => (1476, "EQ high gain"),
        96 => (273, "Distortion mix"),
        97 => (272, "Distortion drive"),
        100 => (2072, "Distortion filter freq"),
        98 => (2071, "Distortion filter type"),
        103 => (1449, "Flanger mix"),
        105 => (1446, "Flanger rate"),
        106 => (1447, "Flanger depth"),
        107 => (1448, "Flanger feedback"),
        109 => (1454, "Phaser mix"),
        111 => (1451, "Phaser rate"),
        112 => (1452, "Phaser depth"),
        113 => (2107, "Phaser freq"),
        114 => (1453, "Phaser feedback"),
        116 => (1443, "Chorus mix"),
        118 => (1441, "Chorus rate"),
        119 => (2098, "Chorus delay 1"),
        120 => (2099, "Chorus delay 2"),
        121 => (1442, "Chorus depth"),
        122 => (2100, "Chorus feedback"),
        123 => (2101, "Chorus filter"),
        124 => (286, "Delay mix"),
        125 => (2094, "Delay filter freq"),
        126 => (2095, "Delay filter width"),
        132 => (285, "Delay feedback"),
        135 => (1461, "Compressor threshold"),
        139 => (1465, "Compressor gain"),
        141 => (2132, "FX filter mix"),
        143 => (2127, "FX filter cutoff"),
        144 => (2128, "FX filter resonance"),
        145 => (2129, "FX filter drive"),
        146 => (2130, "FX filter var"),
        147 => (2076, "Hyper rate"),
        148 => (278, "Dimension size"),
        149 => (277, "Hyper detune"),
        152 => (276, "Hyper mix"),
        153 => (279, "Dimension mix"),
        _ => return None,
    };
    Some((fx.0, 1.0, format!("{} (effect range differs)", fx.1)))
}

/// Effect rack ids of the stored order list -> newer-format module keys; on/off switches 154.. in this order.
const FX_NAMES: [&str; 10] = [
    "FXFilter",
    "FXHyperD",
    "FXDistortion",
    "FXFlanger",
    "FXPhaser",
    "FXChorus",
    "FXDelay",
    "FXComp",
    "FXReverb",
    "FXEQ",
];
const FX_ENABLE_ORDER: [usize; 10] = [2, 3, 4, 5, 6, 7, 8, 9, 0, 1];

/// Values of an untouched effect module (most common value in saved files), indices 81..=153.
const FX_DEFAULTS: [f64; 73] = [
    0.2,
    0.35,
    0.35,
    0.0,
    0.25,
    0.35,
    0.2,
    0.333,
    0.666,
    0.6,
    0.6,
    0.5,
    0.5,
    0.0,
    0.0,
    1.0,
    0.25,
    0.0,
    0.0,
    0.5,
    0.5,
    0.0,
    1.0,
    0.0,
    0.25,
    1.0,
    0.5,
    0.5,
    1.0,
    0.0,
    0.25,
    0.5,
    0.5,
    0.8,
    0.5,
    0.5,
    0.0,
    0.25,
    0.5,
    0.0,
    1.0,
    0.1,
    0.5,
    0.3,
    0.5,
    0.8,
    1.0,
    0.0,
    0.625,
    0.625,
    0.0,
    0.4,
    0.5,
    0.5,
    0.5,
    0.75,
    0.3,
    0.3,
    0.0,
    0.0,
    1.0,
    0.0,
    0.5,
    0.0,
    0.0,
    0.0,
    0.5,
    0.4,
    0.25,
    4.0 / 7.0,
    0.0,
    0.5,
    0.0,
];

/// Distortion modes: 13 in the shorter parameter blob, 16 in the longer ones (stored as index / (n - 1)).
const DIST_MODES: [&str; 16] = [
    "kTube",
    "kSoftClip",
    "kHardClip",
    "kDiode1",
    "kDiode2",
    "kLinFold",
    "kSinFold",
    "kZeroSquare",
    "kDownsample",
    "kAsym",
    "kRectify",
    "kXShaper",
    "kXShaperAsym",
    "kSineShaper",
    "kStompBox",
    "kTapeStop",
];
const SHORT_BLOB: usize = 28232;
const SUB_SHAPES: [&str; 6] = ["kSine", "kRoundRect", "kTriangle", "kSaw", "kSquare", "kPulse"];
const FACTORY_TABLE_DIRS: [&str; 5] = ["analog", "digital", "spectral", "vowel", "misc"];

fn f32_at(b: &[u8], o: usize) -> Option<f64> {
    let s = b.get(o..o + 4)?;
    Some(f32::from_le_bytes([s[0], s[1], s[2], s[3]]) as f64)
}

fn u16_at(b: &[u8], o: usize) -> u16 {
    b.get(o..o + 2).map_or(0, |s| u16::from_le_bytes([s[0], s[1]]))
}

fn i32_at(b: &[u8], o: usize) -> i32 {
    b.get(o..o + 4)
        .map_or(-1, |s| i32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn cstr(b: &[u8], o: usize, max: usize) -> String {
    b.iter()
        .skip(o)
        .take(max)
        .take_while(|&&c| c != 0)
        .map(|&c| if (32..127).contains(&c) { c as char } else { '?' })
        .collect()
}

fn read_params(blob: &[u8]) -> Option<[f64; COUNT]> {
    let mut out = [0.0; COUNT];
    for (i, o) in out.iter_mut().enumerate() {
        let v = f32_at(blob, PARAMS + 4 * i)?;
        *o = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
    }
    Some(out)
}

struct Row {
    slot: usize,
    src: u16,
    aux: u16,
    dest: u16,
    amount: f64,
}

fn read_matrix(blob: &[u8], prm: &[f64; COUNT]) -> Vec<Row> {
    let mut rows = Vec::new();
    for s in 0..32 {
        let m = (if s < 16 { MTX_LOW } else { MTX_HIGH }) + MTX_STRIDE * (s % 16);
        if blob.get(m..m + 4) != Some(&[0x80, 0x80, s as u8, 0xff][..]) || m + 8 > blob.len() {
            continue;
        }
        let src = u16_at(blob, m - 12);
        if src == 0 {
            continue;
        }
        let amt = if s < 16 {
            prm[P_MTX_AMOUNT + 2 * s] * 2.0 - 1.0
        } else {
            f32_at(blob, m - 28).unwrap_or(0.0)
        };
        let amt = if amt.is_finite() { amt } else { 0.0 };
        rows.push(Row {
            slot: s,
            src,
            aux: u16_at(blob, m - 10),
            dest: u16_at(blob, m - 6),
            amount: amt.clamp(-1.0, 1.0),
        });
    }
    rows
}

fn table_path(blob: &[u8], o: usize) -> String {
    let s = cstr(blob, o, PATH_LEN).replace('\\', "/");
    s.trim_start_matches('/').to_string()
}

fn is_embedded_table(path: &str) -> bool {
    let first = path.split('/').next().unwrap_or("").to_ascii_lowercase();
    path.is_empty() || !FACTORY_TABLE_DIRS.contains(&first.as_str())
}

/// Leading float frames of the extra stream (tables are stored back to back, then text such as tuning).
fn table_frames(extra: Option<&[u8]>) -> usize {
    let Some(x) = extra.filter(|x| x.len() >= 8192) else {
        return 0;
    };
    let total = x.len() / 8192;
    for f in 0..total {
        for i in (0..2048).step_by(61) {
            let v = f32_at(x, f * 8192 + 4 * i).unwrap_or(f64::NAN);
            if !v.is_finite() || v.abs() > 8.0 {
                return f;
            }
        }
    }
    total
}

/// Two embedded tables share one stream: split where neighbouring frames differ most.
fn split_frames(x: &[u8], frames: usize) -> usize {
    let mut best = (frames / 2).max(1);
    let mut best_d = -1.0;
    for f in 1..frames {
        let mut d = 0.0;
        for i in (0..2048).step_by(16) {
            let a = f32_at(x, f * 8192 + 4 * i).unwrap_or(0.0);
            let b = f32_at(x, (f - 1) * 8192 + 4 * i).unwrap_or(0.0);
            d += (a - b).abs();
        }
        if d > best_d {
            best_d = d;
            best = f;
        }
    }
    best
}

fn frame_slice(x: &[u8], from: usize, count: usize) -> Vec<f32> {
    (0..count * 2048)
        .map(|i| f32_at(x, from * 8192 + 4 * i).unwrap_or(0.0) as f32)
        .collect()
}

fn pct(v: f64) -> f64 {
    v * 100.0
}

/// Filter menu: 90 entries in the shorter blob, 96 in the longer ones, stored as index / (n - 1).
fn filter_key(v: f64, short: bool) -> String {
    let i = js_round(v * if short { 89.0 } else { 95.0 }) as usize;
    FILTER_KEYS
        .get(i)
        .map_or_else(|| format!("type {}", i), |s| (*s).to_string())
}

fn env_seconds(v: f64) -> f64 {
    32.0 * fm::pow(v, 5.0)
}

fn n(v: f64) -> Value {
    Value::Num(v)
}

fn s(v: &str) -> Value {
    Value::str_v(v)
}

fn obj(pairs: &[(&str, Value)]) -> Map {
    pairs.iter().fold(Map::new(), |m, (k, v)| m.with(k, v.clone()))
}

fn plain(pairs: &[(&str, Value)]) -> Value {
    Value::Map(Map::new().with("plainParams", Value::Map(obj(pairs))))
}

#[derive(Default)]
struct Notes {
    approx: Vec<(String, String, String)>,
    drop: Vec<(String, String, String)>,
    pos: [Option<f64>; 2],
    ids: Vec<(u32, f64)>,
}

impl Notes {
    fn approx(&mut self, key: &str, label: &str, note: impl Into<String>) {
        self.approx.push((key.into(), label.into(), note.into()));
    }

    fn drop(&mut self, key: &str, label: &str, note: impl Into<String>) {
        self.drop.push((key.into(), label.into(), note.into()));
    }
}

/// One effect block -> newer-format plain params, plus our ids the tree cannot express,
/// notes (what, note) and undecoded indices.
#[derive(Default)]
struct FxOut {
    pp: Vec<(&'static str, Value)>,
    ids: Vec<(u32, f64)>,
    approx: Vec<(&'static str, &'static str)>,
    unknown: Vec<usize>,
}

fn fx_rate_hz(v: f64) -> f64 {
    20.0 * v * v
}

fn fx_division(v: f64) -> f64 {
    jclamp(js_round(v * 6.0), 0.0, 6.0)
}

/// `old`, an index into the division list param `id` had before the FX shared one, in the shared list.
fn synced(id: u32, old: f64) -> f64 {
    bass_synth_dsp::fx::sync::legacy_division(id, old as f32).map_or(old, f64::from)
}

fn fx_module(id: usize, prm: &[f64; COUNT], short: bool) -> FxOut {
    let p = |i: usize| prm[i];
    let changed = |i: usize| (prm[i] - FX_DEFAULTS[i - 81]).abs() > 1e-3;
    let mut out = FxOut::default();
    let sync_rate = |out: &mut FxOut, sync: usize, rate: usize, ids: (u32, u32), what: &'static str| {
        if p(sync) >= 0.5 {
            out.ids
                .extend([(ids.0, 1.0), (ids.1, synced(ids.1, fx_division(p(rate))))]);
            out.approx
                .push((what, "synced division: knob position to division law assumed"));
        } else {
            out.pp.push(("kParamRate", n(fx_rate_hz(p(rate)))));
            if changed(rate) {
                out.approx.push((what, "free rate: knob to Hz law assumed (0..20 Hz)"));
            }
        }
    };
    match id {
        2 => {
            let modes = if short { 13.0 } else { 16.0 };
            out.pp = alloc::vec![
                ("kParamWet", n(pct(p(96)))),
                ("kParamDrive", n(pct(p(97)))),
                ("kParamLPHP", n(pct(p(98)))),
                ("kParamMode", s(DIST_MODES[js_round(p(99) * (modes - 1.0)) as usize])),
                ("kParamFreq", n(p(100))),
                ("kParamPrePost", n(js_round(p(102) * 2.0))),
            ];
            if changed(101) {
                out.ids
                    .push((2073, jclamp(1.9 * fm::pow(2.0, (0.5 - p(101)) * 4.0), 0.5, 12.0)));
                out.approx
                    .push(("Distortion filter Q", "bandwidth knob to Q law assumed"));
            }
        }
        3 => {
            out.pp = alloc::vec![
                ("kParamWet", n(pct(p(103)))),
                ("kParamDepth", n(pct(p(106)))),
                ("kParamFeedback", n((p(107) - 0.5) * 200.0)),
                ("kParamWidth", n(p(108) * 360.0)),
            ];
            sync_rate(&mut out, 104, 105, (2154, 2155), "Flanger rate");
        }
        4 => {
            out.pp = alloc::vec![
                ("kParamWet", n(pct(p(109)))),
                ("kParamDepth", n(pct(p(112)))),
                ("kParamFreq", n(ref_cutoff_hz(p(113)) * 0.5)),
                ("kParamFeedback", n(pct(p(114)))),
                ("kParamWidth", n(p(115) * 360.0)),
            ];
            sync_rate(&mut out, 110, 111, (2156, 2157), "Phaser rate");
            if changed(113) {
                out.approx.push(("Phaser frequency", "knob to Hz law assumed"));
            }
        }
        5 => {
            out.pp = alloc::vec![
                ("kParamWet", n(pct(p(116)))),
                ("kParamDelay", n(0.5 + 19.5 * p(119))),
                ("kParamDelay2", n(0.5 + 19.5 * p(120))),
                ("kParamDepth", n(25.0 * p(121))),
                ("kParamFeedback", n(pct(p(122)))),
                ("kParamFilt", n(ref_cutoff_hz(p(123)))),
            ];
            sync_rate(&mut out, 117, 118, (2152, 2153), "Chorus rate");
            if changed(119) || changed(120) {
                out.approx.push(("Chorus delay", "knob to ms law assumed (0.5..20 ms)"));
            }
            if changed(123) {
                out.approx.push(("Chorus filter", "knob to Hz law assumed"));
            }
        }
        6 => {
            out.pp = alloc::vec![
                ("kParamWet", n(pct(p(124)))),
                ("kParamFreq", n(ref_cutoff_hz(p(125)))),
                ("kParamLink", n(if p(128) >= 0.5 { 1.0 } else { 0.0 })),
                ("kParamMode", n(js_round(p(131) * 2.0))),
                ("kParamFeedback", n(pct(p(132)))),
                ("kParamOffsetL", n(fm::pow(2.0, (p(133) - 0.5) * 2.0))),
                ("kParamOffsetR", n(fm::pow(2.0, (p(134) - 0.5) * 2.0))),
            ];
            out.ids.push((2095, p(126)));
            if p(127) >= 0.5 {
                let div = |v: f64| jclamp(js_round(v * 8.0) - 3.0, 0.0, 5.0);
                out.ids.extend([
                    (2091, 1.0),
                    (2092, synced(2092, div(p(129)))),
                    (2093, synced(2093, div(p(130)))),
                ]);
            } else {
                let ms = |v: f64| jclamp(1000.0 * v * v, 20.0, 900.0);
                out.ids.extend([(284, ms(p(129))), (2090, ms(p(130)))]);
            }
            if changed(129) || changed(130) {
                out.approx.push(("Delay time", "knob to time law assumed"));
            }
            if changed(125) || changed(126) {
                out.approx.push(("Delay filter", "knob to Hz / width law assumed"));
            }
            if changed(133) || changed(134) {
                out.approx.push(("Delay offset", "knob to time scale law assumed"));
            }
        }
        7 => {
            let multi = p(140) >= 0.5;
            out.pp = if multi {
                alloc::vec![("kParamMultiband", n(1.0)), ("kParamWet", n(100.0))]
            } else {
                alloc::vec![
                    ("kParamThresh", n(jmax(1e-3, p(135) * p(135)))),
                    ("kParamRatio", n((1.0 / jmax(0.05, 1.0 - p(136))).min(20.0))),
                    ("kParamAttack", n(0.1 + 200.0 * p(137) * p(137))),
                    ("kParamRelease", n(5.0 + 1000.0 * p(138) * p(138))),
                    ("kParamMakeup", n(fm::pow(10.0, 30.0 * p(139) / 20.0))),
                ]
            };
            if [135, 136, 137, 138, 139].into_iter().any(changed) {
                out.approx.push((
                    "Compressor",
                    if multi {
                        "multiband: threshold, ratio and gain have no equivalent on our multiband"
                    } else {
                        "threshold, ratio, time and gain knob laws assumed"
                    },
                ));
            }
        }
        8 => {
            out.pp = alloc::vec![
                ("kParamWet", n(pct(p(81)))),
                ("kParamSize", n(pct(p(82)))),
                ("kParamFreq", n(pct(p(84)))),
            ];
            out.ids.extend([(2111, p(85)), (1457, p(86))]);
            if changed(85) || changed(86) {
                out.approx
                    .push(("Reverb", "high cut and damping identified by position only"));
            }
            out.unknown.extend([83, 87].into_iter().filter(|&i| changed(i)));
        }
        9 => {
            out.pp = alloc::vec![
                ("kParamFreq1", n(ref_cutoff_hz(p(88)))),
                ("kParamFreq2", n(ref_cutoff_hz(p(89)))),
                ("kParamReso1", n(pct(p(90)))),
                ("kParamReso2", n(pct(p(91)))),
                ("kParamGain1", n((p(92) - 0.5) * 48.0)),
                ("kParamGain2", n((p(93) - 0.5) * 48.0)),
                ("kParamType1", n(js_round(p(94) * 2.0))),
                ("kParamType2", n(js_round(p(95) * 2.0))),
            ];
            if [88, 89, 90, 91, 92, 93].into_iter().any(changed) {
                out.approx.push(("EQ", "frequency, Q and gain knob laws assumed"));
            }
        }
        0 => {
            out.pp = alloc::vec![
                ("kParamWet", n(pct(p(141)))),
                ("kParamType", Value::Str(filter_key(p(142), short))),
                ("kParamFreq", n(p(143))),
                ("kParamReso", n(pct(p(144)))),
                ("kParamDrive", n(pct(p(145)))),
                ("kParamVar", n(pct(p(146)))),
            ];
            if changed(142) {
                out.approx
                    .push(("Filter type", "menu order verified only for the first entries"));
            }
        }
        1 => {
            out.pp = alloc::vec![
                ("kParamRate", n(pct(p(147)))),
                ("kParamDimESize", n(pct(p(148)))),
                ("kParamDetune", n(pct(p(149)))),
                ("kParamUnison", n(js_round(p(150) * 7.0))),
                ("kParamWet", n(pct(p(152)))),
                ("kParamDimEWet", n(pct(p(153)))),
            ];
            out.ids.push((2078, if p(151) >= 0.5 { 1.0 } else { 0.0 }));
        }
        _ => {}
    }
    out
}

fn osc_name(o: usize) -> &'static str {
    if o == 1 {
        "OSC B"
    } else {
        "OSC A"
    }
}

fn build_oscillators(data: &mut Map, blob: &[u8], extra: Option<&[u8]>, prm: &[f64; COUNT], notes: &mut Notes) {
    let paths = [table_path(blob, TABLE_A), table_path(blob, TABLE_B)];
    let embedded = [is_embedded_table(&paths[0]), is_embedded_table(&paths[1])];
    let frames = table_frames(extra);
    let mut counts = [0, 0];
    if embedded[0] && embedded[1] {
        if frames >= 2 {
            counts[0] = split_frames(extra.unwrap_or(&[]), frames);
            counts[1] = frames - counts[0];
            notes.approx(
                "Oscillator#.WTOsc#.embeddedWTData",
                "OSC A/B",
                format!(
                    "frames of the two embedded tables split at {} of {} by content",
                    counts[0], frames
                ),
            );
        }
    } else if embedded[0] {
        counts[0] = frames;
    } else if embedded[1] {
        counts[1] = frames;
    }
    let mut at = 0;
    for (o, &b) in P_OSC.iter().enumerate() {
        let v = |k: usize| prm[b + k];
        let pp = [
            ("kParamEnable", n(prm[P_OSC_ON + o])),
            ("kParamVolume", n(v(O_VOL))),
            ("kParamPan", n((v(O_PAN) - 0.5) * 200.0)),
            (
                "kParamOctave",
                n(jclamp(js_round((v(O_OCTAVE) - 0.5) * 8.0), -4.0, 4.0)),
            ),
            ("kParamPitch", n(js_round((v(O_SEMI) - 0.5) * 24.0))),
            ("kParamCoarsePit", n((v(O_COARSE) - 0.5) * 128.0)),
            ("kParamFine", n((v(O_FINE) - 0.5) * 200.0)),
            ("kParamUnison", n(1.0 + js_round(v(O_UNISON) * 15.0))),
            ("kParamDetune", n(v(O_DETUNE) * v(O_DETUNE))),
            ("kParamDetuneWid", n(pct(v(O_BLEND)))),
        ];
        let mut wt = obj(&[
            ("kParamRandomPhase", n(pct(v(O_RAND_PHASE)))),
            ("kParamInitialPhase", n(v(O_PHASE) * 360.0)),
        ]);
        let mut sub = Map::new();
        let cnt = counts[o];
        let wt_path = format!("Oscillator{}.WTOsc{}", o, o);
        match extra {
            Some(x) if cnt > 0 => {
                sub.insert("embeddedWTData", Value::F32s(frame_slice(x, at, cnt)));
                sub.insert("numFrames", n(2048.0 * cnt as f64));
                let base = paths[o].rsplit('/').next().unwrap_or("");
                sub.insert("tableDisplayName", s(if base.is_empty() { "Embedded" } else { base }));
                wt.insert("kParamTablePos", n(1.0 + v(O_POS) * cnt.saturating_sub(1) as f64));
                at += cnt;
            }
            _ => {
                sub.insert("numFrames", n(2048.0));
                if !paths[o].is_empty() {
                    sub.insert("relativePathToWT", Value::Str(paths[o].clone()));
                }
                if v(O_POS) > 0.0 {
                    notes.approx(
                        &format!("{}.kParamTablePos", wt_path),
                        &format!("{} · TablePos", osc_name(o)),
                        "position kept as a fraction of our 16-frame table",
                    );
                }
                wt.insert("kParamTablePos", n(1.0));
                notes.pos[o] = Some(v(O_POS));
            }
        }
        sub.insert("plainParams", Value::Map(wt));
        if v(O_WARP) > 0.0 {
            notes.drop(
                &format!("{}.kParamWarp", wt_path),
                &format!("{} · Warp", osc_name(o)),
                format!(
                    "warp amount {}% dropped (warp mode not decoded)",
                    js_num(js_round(v(O_WARP) * 100.0))
                ),
            );
        }
        let osc = Map::new()
            .with("plainParams", Value::Map(obj(&pp)))
            .with(&format!("WTOsc{}", o), Value::Map(sub));
        data.insert(&format!("Oscillator{}", o), Value::Map(osc));
    }
}

fn build_sources(data: &mut Map, blob: &[u8], prm: &[f64; COUNT], notes: &mut Notes) {
    data.insert("Oscillator2", plain(&[("kParamEnable", n(0.0))]));
    let noise_path = table_path(blob, NOISE);
    let noise_osc = if noise_path.is_empty() {
        Map::new()
    } else {
        obj(&[("relativePathToNoiseSample", Value::Str(noise_path))])
    };
    let noise = obj(&[
        (
            "plainParams",
            Value::Map(obj(&[
                ("kParamEnable", n(prm[P_OSC_ON + 2])),
                ("kParamVolume", n(prm[P_NOISE_LEVEL])),
            ])),
        ),
        ("NoiseOsc3", Value::Map(noise_osc)),
    ]);
    data.insert("Oscillator3", Value::Map(noise));
    let sub_pp = obj(&[
        ("kParamEnable", n(prm[P_OSC_ON + 3])),
        ("kParamVolume", n(prm[P_SUB_LEVEL])),
        ("kParamPan", n((prm[P_SUB_PAN] - 0.5) * 200.0)),
        ("kParamOctave", n(js_round((prm[171] - 0.5) * 8.0))),
    ]);
    let shape = SUB_SHAPES[js_round(prm[170] * 5.0) as usize];
    let sub = obj(&[
        ("plainParams", Value::Map(sub_pp)),
        ("SubOsc4", plain(&[("kParamShape", s(shape))])),
    ]);
    data.insert("Oscillator4", Value::Map(sub));
    if prm[170] > 0.0 {
        notes.approx(
            "Oscillator4.SubOsc4.kParamShape",
            "SUB · Shape",
            "shape menu order assumed",
        );
    }
    notes.ids.push((173, jclamp(prm[28], 0.0, 1.0)));
    if (prm[28] - 0.5).abs() > 1e-3 {
        notes.approx("Oscillator3.kParamPitch", "NOISE · Pitch", "noise pitch law assumed");
    }
    notes.ids.push((188, prm[50]));
    notes.ids.push((1803, jclamp((prm[66] - 0.5) * 2.0, -1.0, 1.0)));
    if (prm[P_NOISE_PAN] - 0.5).abs() > 1e-3 {
        notes.drop("Oscillator3.kParamPan", "NOISE · Pan", "noise pan has no equivalent");
    }
    for slot in 0..4 {
        let target = if prm[P_TO_FILTER + slot] >= 0.5 {
            "kRoutingDestFilter"
        } else {
            "kRoutingDestMain"
        };
        let idx = [0, 1, 3, 4][slot];
        data.insert(
            &format!("RoutingSlot{}", idx),
            plain(&[("kParamRoutingDest", s(target))]),
        );
    }
}

fn build_modulators(data: &mut Map, blob: &[u8], prm: &[f64; COUNT], notes: &mut Notes) {
    let f = P_FILTER;
    let short = blob.len() == SHORT_BLOB;
    let ti = js_round(prm[f] * if short { 89.0 } else { 95.0 });
    data.insert(
        "VoiceFilter0",
        plain(&[
            ("kParamEnable", n(prm[P_FILTER_ON])),
            ("kParamType", Value::Str(filter_key(prm[f], short))),
            ("kParamFreq", n(prm[f + 1])),
            ("kParamReso", n(pct(prm[f + 2]))),
            ("kParamDrive", n(pct(prm[f + 3]))),
            ("kParamVar", n(pct(prm[f + 4]))),
            ("kParamWet", n(pct(prm[f + 5]))),
        ]),
    );
    if ti > 11.0 {
        notes.approx(
            "VoiceFilter0.kParamType",
            "FILTER 1 · Type",
            format!(
                "filter type #{}: menu order verified only for the first 12 entries",
                js_num(ti)
            ),
        );
    }
    for (i, &e) in P_ENV.iter().enumerate() {
        let c = P_ENV_CURVE + 3 * i;
        data.insert(
            &format!("Env{}", i),
            plain(&[
                ("kParamAttack", n(env_seconds(prm[e]))),
                ("kParamHold", n(env_seconds(prm[e + 1]))),
                ("kParamDecay", n(env_seconds(prm[e + 2]))),
                ("kParamSustain", n(prm[e + 3])),
                ("kParamRelease", n(env_seconds(prm[e + 4]))),
                ("kParamCurve1", n(pct(prm[c]))),
                ("kParamCurve2", n(pct(prm[c + 1]))),
                ("kParamCurve3", n(pct(prm[c + 2]))),
            ]),
        );
    }
    for l in 0..4 {
        data.insert(
            &format!("LFO{}", l),
            plain(&[("kParamRate", n(100.0 * fm::pow(prm[P_LFO_RATE + l], 4.0)))]),
        );
    }
    for m in 0..4 {
        let name = cstr(blob, MACRO_NAMES + 32 * m, 31).trim().to_string();
        let mac = obj(&[
            ("name", Value::Str(name)),
            (
                "plainParams",
                Value::Map(obj(&[("kParamValue", n(pct(prm[P_MACRO + m])))])),
            ),
        ]);
        data.insert(&format!("Macro{}", m), Value::Map(mac));
    }
    data.insert(
        "Global0",
        plain(&[
            ("kParamMasterVolume", n(0.5 * prm[P_MASTER] / 0.7)),
            ("kParamPortamentoTime", n(10.0 * fm::pow(prm[65], 3.0))),
        ]),
    );
    if prm[65] > 0.0 {
        notes.approx(
            "Global0.kParamPortamentoTime",
            "GLOBAL · Portamento",
            "glide knob to time law assumed",
        );
    }
}

fn build_fx(data: &mut Map, blob: &[u8], prm: &[f64; COUNT], notes: &mut Notes) {
    let mut order: Vec<usize> = Vec::new();
    for i in 0..10 {
        let id = i32_at(blob, FX_ORDER + 4 * i);
        if (0..10).contains(&id) && !order.contains(&(id as usize)) {
            order.push(id as usize);
        }
    }
    for id in FX_ENABLE_ORDER {
        if !order.contains(&id) {
            order.push(id);
        }
    }
    let short = blob.len() == SHORT_BLOB;
    let mut fx = Vec::new();
    for id in order {
        let slot = FX_ENABLE_ORDER.iter().position(|&x| x == id).unwrap_or(0);
        if prm[P_FX_ON + slot] < 0.5 {
            continue;
        }
        let m = fx_module(id, prm, short);
        let name = FX_NAMES[id];
        let label = format!("FX · {}", &name[2..]);
        let key = format!("FXRack0.{}", name);
        fx.push(Value::Map(Map::new().with(name, plain(&m.pp))));
        for (what, note) in m.approx {
            notes.approx(&key, &format!("{} · {}", label, what), note);
        }
        for i in m.unknown {
            notes.drop(
                &key,
                &format!("{} · parameter #{}", label, i),
                format!("value {} not decoded", js_num3(prm[i])),
            );
        }
        notes.ids.extend(m.ids);
    }
    data.insert("FXRack0", Value::Map(Map::new().with("FX", Value::Arr(fx))));
}

fn map_matrix(rows: &[Row], mapped: &mut Mapped, notes: &mut Notes) {
    let mut ids = Vec::new();
    for r in rows {
        let label = format!("MATRIX {}", r.slot + 1);
        let key = format!("ModSlot{}", r.slot);
        let Some((src, src_label)) = source(r.src) else {
            notes.drop(
                &format!("{}.source", key),
                &label,
                format!("mod source #{} not identified", r.src),
            );
            continue;
        };
        let Some((id, scale, dest_label)) = dest(r.dest).filter(|d| is_mod_dest(d.0)) else {
            notes.drop(
                &format!("{}.dest", key),
                &label,
                format!("destination parameter #{} not decoded", r.dest),
            );
            continue;
        };
        let aux = if r.aux != 0 { source(r.aux) } else { None };
        ids.push((src, aux.map_or(0.0, |a| a.0), id, jclamp(r.amount * scale, -1.0, 1.0)));
        let mut why = alloc::vec![format!("{} → {}: source identity assumed", src_label, dest_label)];
        if r.aux != 0 && aux.is_none() {
            why.push(format!("aux source #{} dropped", r.aux));
        }
        if scale != 1.0 && (r.amount * scale).abs() > 1.0 {
            why.push("amount clamped".into());
        }
        notes.approx(&format!("{}.dest", key), &label, why.join("; "));
    }
    for (s, &(src, aux, dest, amount)) in ids.iter().take(32).enumerate() {
        mapped.put(mod_slot_param_id(s, 0), src);
        mapped.put(mod_slot_param_id(s, 1), dest as f64);
        mapped.put(mod_slot_param_id(s, 2), amount);
        mapped.put(mod_slot_param_id(s, 3), 0.0);
        mapped.put(mod_slot_param_id(s, 5), aux);
    }
    if ids.len() > 32 {
        notes.drop(
            "ModSlot#.dest",
            "MATRIX",
            format!("{} rows beyond our 32 slots", ids.len() - 32),
        );
    }
}

/// Parameter blob (and the optional stream of embedded tables) -> mapped preset.
pub fn map_legacy(blob: &[u8], extra: Option<&[u8]>) -> Option<Mapped> {
    let prm = read_params(blob)?;
    let mut notes = Notes::default();
    let mut data = Map::new();
    build_oscillators(&mut data, blob, extra, &prm, &mut notes);
    build_sources(&mut data, blob, &prm, &mut notes);
    build_modulators(&mut data, blob, &prm, &mut notes);
    build_fx(&mut data, blob, &prm, &mut notes);
    let mut mapped = map_preset(&data);
    for (o, p) in notes.pos.iter().enumerate() {
        if let Some(p) = p {
            mapped.put(osc_id(o, 6), *p);
        }
    }
    for &(id, v) in &notes.ids {
        mapped.put(id, v);
    }
    map_matrix(&read_matrix(blob, &prm), &mut mapped, &mut notes);
    for (i, &v) in prm.iter().enumerate() {
        if DECODED.iter().any(|&(a, len)| (a..a + len).contains(&i)) || (v - DEFAULTS[i]).abs() < 1e-3 {
            continue;
        }
        notes.drop(
            &format!("Param{}", i),
            &format!("parameter #{}", i),
            format!("value {} not decoded", js_num3(v)),
        );
    }
    let rep = &mut mapped.report;
    rep.applied += notes.approx.iter().filter(|a| a.0.starts_with("ModSlot")).count();
    rep.approximated
        .extend(notes.approx.into_iter().map(|(_, label, note)| Entry { label, note }));
    rep.unsupported
        .extend(notes.drop.into_iter().map(|(_, label, note)| Entry { label, note }));
    Some(mapped)
}

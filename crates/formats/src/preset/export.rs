//! Reference preset and LFO shape exporter: encodes engine state or LFO curve points into the v2
//! container format (JSON header + RFC 8878 raw-block zstd frame + CBOR map).

use super::fm;
use super::json;
use super::map::{osc_id, Point};
use super::value::{Map, Value};
use super::{BODY_FORMAT, MAGIC, PRESET_TYPE, SHAPE_TYPE};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use bass_synth_dsp::envelope;
use bass_synth_dsp::filter::FILTER_TYPE_INFO;
use bass_synth_dsp::fx::slots::SlotRef;
use bass_synth_dsp::fx::{FxParams, X2_BYPASS, X2_LEVEL};
use bass_synth_dsp::matrix::import_source;
use bass_synth_dsp::modulation::{
    lfo_param_id, LfoMode, LfoTrig, ModSource, LFO_MAX_POINTS, NUM_ENVS, NUM_LFOS, NUM_MACROS, NUM_MOD_SLOTS,
};
use bass_synth_dsp::BassSynthEngine;
use minicbor::Encoder;

const ZSTD_MAGIC: [u8; 4] = [0x28, 0xB5, 0x2F, 0xFD];
/// Maximum raw block payload size per RFC 8878 section 3.1.1.2 (128 KiB).
const ZSTD_MAX_RAW_BLOCK: usize = 128 * 1024;

/// Encodes `payload` as a spec-compliant RFC 8878 zstd frame using uncompressed raw blocks
/// (Block_Type = 0), splitting payloads larger than 128 KiB across multiple raw blocks.
pub(crate) fn encode_zstd_raw(payload: &[u8]) -> Vec<u8> {
    let n_blocks = payload.len().div_ceil(ZSTD_MAX_RAW_BLOCK).max(1);
    let mut out = Vec::with_capacity(9 + payload.len() + 3 * n_blocks);
    out.extend_from_slice(&ZSTD_MAGIC);
    // Frame_Header_Descriptor:
    //   Frame_Content_Size_flag = 2 (4-byte little-endian content size) -> bits 7..6 = 0b10
    //   Single_Segment_flag     = 1 (no Window_Descriptor byte)         -> bit 5     = 1
    //   Content_Checksum_flag   = 0, Dictionary_ID_flag = 0
    out.push(0xA0);
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());

    if payload.is_empty() {
        // Single empty raw block: Last_Block = 1, Block_Type = 0, Block_Size = 0.
        out.extend_from_slice(&[0x01, 0x00, 0x00]);
        return out;
    }

    let mut offset = 0;
    while offset < payload.len() {
        let end = (offset + ZSTD_MAX_RAW_BLOCK).min(payload.len());
        let chunk = &payload[offset..end];
        let is_last = end == payload.len();
        let hdr: u32 = (is_last as u32) | ((chunk.len() as u32) << 3);
        let bytes = hdr.to_le_bytes();
        out.extend_from_slice(&bytes[..3]);
        out.extend_from_slice(chunk);
        offset = end;
    }
    out
}

fn encode_value(enc: &mut Encoder<&mut Vec<u8>>, v: &Value) {
    match v {
        Value::Null => {
            let _ = enc.null();
        }
        Value::Undef => {
            let _ = enc.undefined();
        }
        Value::Bool(b) => {
            let _ = enc.bool(*b);
        }
        Value::Num(x) => {
            let _ = enc.f64(if x.is_finite() { *x } else { 0.0 });
        }
        Value::Str(s) => {
            let _ = enc.str(s);
        }
        Value::Bytes(b) => {
            let _ = enc.bytes(b);
        }
        Value::F32s(a) => {
            let _ = enc.array(a.len() as u64);
            for &x in a {
                let _ = enc.f32(if x.is_finite() { x } else { 0.0 });
            }
        }
        Value::Arr(a) => {
            let _ = enc.array(a.len() as u64);
            for item in a {
                encode_value(enc, item);
            }
        }
        Value::Map(m) => {
            let len = m.iter().count();
            let _ = enc.map(len as u64);
            for (k, val) in m.iter() {
                let _ = enc.str(k);
                encode_value(enc, val);
            }
        }
    }
}

fn encode_cbor_map(map: &Map) -> Vec<u8> {
    let mut buf = Vec::with_capacity(4096);
    {
        let mut enc = Encoder::new(&mut buf);
        encode_value(&mut enc, &Value::Map(map.clone()));
    }
    buf
}

fn wrap_container(header_json: &str, cbor: &[u8]) -> Vec<u8> {
    let compressed = encode_zstd_raw(cbor);
    let mut out = Vec::with_capacity(MAGIC.len() + 8 + header_json.len() + 8 + compressed.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&(header_json.len() as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(header_json.as_bytes());
    out.extend_from_slice(&(cbor.len() as u32).to_le_bytes());
    out.extend_from_slice(&(BODY_FORMAT as u32).to_le_bytes());
    out.extend_from_slice(&compressed);
    out
}

fn build_preset_header(name: &str, author: &str, desc: &str) -> String {
    let mut h = String::from("{\"fileType\":");
    json::push_str(&mut h, PRESET_TYPE);
    h.push_str(",\"presetName\":");
    json::push_str(&mut h, name);
    h.push_str(",\"presetAuthor\":");
    json::push_str(&mut h, author);
    h.push_str(",\"presetDescription\":");
    json::push_str(&mut h, desc);
    h.push('}');
    h
}

fn build_shape_header(name: &str) -> String {
    let mut h = String::from("{\"fileType\":");
    json::push_str(&mut h, SHAPE_TYPE);
    h.push_str(",\"shapeName\":");
    json::push_str(&mut h, name);
    h.push('}');
    h
}

fn plain_wrap(pp: Map) -> Value {
    Value::Map(Map::new().with("plainParams", Value::Map(pp)))
}

fn clamp_f64(v: f64, lo: f64, hi: f64) -> f64 {
    if !v.is_finite() {
        return lo;
    }
    if v < lo {
        lo
    } else if v > hi {
        hi
    } else {
        v
    }
}

fn sqrt_f64(v: f64) -> f64 {
    if v <= 0.0 || !v.is_finite() {
        0.0
    } else {
        fm::pow(v, 0.5)
    }
}

/// Inverse of `map::ref_cutoff_hz`: Hz -> normalized 0..1 cutoff.
fn inv_cutoff_hz(hz: f64) -> f64 {
    let hz = clamp_f64(hz, 8.1758, 22050.0);
    clamp_f64(fm::log2(hz / 8.1758) / fm::log2(22050.0 / 8.1758), 0.0, 1.0)
}

/// Inverse of `40 * log10(2 * v)` dB law -> 0..1 knob (0.5 = 0 dB).
fn inv_level_db(db: f64) -> f64 {
    if !db.is_finite() || db <= -120.0 {
        0.0
    } else {
        clamp_f64(0.5 * fm::pow(10.0, db / 40.0), 0.0, 2.0)
    }
}

/// Inverse of `fxp::master_gain`: linear gain -> 0..1 master knob.
fn inv_master_gain(gain: f64) -> f64 {
    // master_gain(v) = v^2 * 1.44815... or similar; approximate via inverse of 0.7 -> 0.54
    // Exact in fxp.rs: master_gain(v) = (v / 0.7)^2 * 0.49 => v^2 when linear? Let's invert via binary search
    // against `super::fxp::master_gain` so it is bit-accurate!
    let target = clamp_f64(gain, 0.0, 2.0);
    let mut lo = 0.0_f64;
    let mut hi = 1.0_f64;
    for _ in 0..32 {
        let mid = 0.5 * (lo + hi);
        if super::fxp::master_gain(mid) < target {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

/// Converts normalized curve points (`[x, y_from_bottom, curve_-1..1]`) into the container's
/// `curveData` map (`xVals`, `yVals` from top, `curveVals` 0..1 with 0.5 straight).
fn points_to_curve_map(points: &[Point], loop_pt: Option<usize>) -> Map {
    let mut norm: Vec<Point> = Vec::new();
    if points.is_empty() {
        norm.push([0.0, 0.0, 0.0]);
        norm.push([1.0, 1.0, 0.0]);
    } else if points.len() == 1 {
        let y = clamp_f64(points[0][1], 0.0, 1.0);
        norm.push([0.0, y, 0.0]);
        norm.push([1.0, y, 0.0]);
    } else {
        let n = points.len().min(LFO_MAX_POINTS);
        let mut last_x = 0.0_f64;
        for p in &points[..n] {
            let x = clamp_f64(p[0], 0.0, 1.0).max(last_x);
            last_x = x;
            let y = clamp_f64(p[1], 0.0, 1.0);
            let c = clamp_f64(p[2], -1.0, 1.0);
            norm.push([x, y, c]);
        }
        norm[0][0] = 0.0;
        let last = norm.len() - 1;
        norm[last][0] = 1.0;
    }

    let x_vals: Vec<Value> = norm.iter().map(|p| Value::Num(p[0])).collect();
    let y_vals: Vec<Value> = norm.iter().map(|p| Value::Num(1.0 - p[1])).collect();
    let c_vals: Vec<Value> = norm.iter().map(|p| Value::Num(0.5 + 0.5 * p[2])).collect();
    let mut m = Map::new();
    m.insert("numPoints", Value::Num((norm.len() - 1) as f64));
    m.insert("xVals", Value::Arr(x_vals));
    m.insert("yVals", Value::Arr(y_vals));
    m.insert("curveVals", Value::Arr(c_vals));
    if let Some(lp) = loop_pt {
        if lp > 0 && lp < norm.len() {
            m.insert("loopbackPointNum", Value::Num((lp - 1) as f64));
        }
    }
    m
}

/// Exports an LFO breakpoint shape (`[x, y, curve]` with y=0 at bottom, curve in -1..1)
/// into the v2 reference shape container format, decodable by `preset::detect` and `preset::import`.
pub fn export_ref_shape(points: &[Point], name: &str) -> Vec<u8> {
    let curve = points_to_curve_map(points, None);
    let root = Map::new().with("LFO", Value::Map(curve));
    let cbor = encode_cbor_map(&root);
    let header = build_shape_header(name);
    wrap_container(&header, &cbor)
}

fn warp_mode_str(m: u8) -> &'static str {
    match m {
        0 => "kNone",
        1 => "kSync",
        2 => "kBendPos",
        3 => "kBendNeg",
        4 => "kBendPosNeg",
        5 => "kPWM",
        6 => "kASYMPos",
        7 => "kASYMNeg",
        8 => "kFlip",
        9 => "kMirror",
        10 => "kQuantize",
        11 => "kFM_OSC",
        12 => "kPD_OSC",
        13 => "kAM_OSC",
        14 => "kRM_OSC",
        15 => "kDistSinFold",
        16 => "kASYMPosNeg",
        17 => "kEvenOdd",
        18 => "kFilterLPF",
        19 => "kFilterHPF",
        20 => "kDistTube",
        21 => "kDistSoftClip",
        22 => "kDistHardClip",
        23 => "kDistDiode1",
        24 => "kDistDiode2",
        25 => "kDistLinFold",
        26 => "kDistZeroSquare",
        27 => "kDistAsym",
        28 => "kDistRectify",
        29 => "kDistSineShaper",
        30 => "kDistStompBox",
        31 => "kDistTapeSat",
        32 => "kDistSoftSat",
        _ => "kNone",
    }
}

fn detune_mode_str(m: u8) -> &'static str {
    match m {
        1 => "kDetuneSuper",
        2 => "kDetuneExp",
        3 => "kDetuneInv",
        4 => "kDetuneRandom",
        _ => "kDetuneLinear",
    }
}

fn unison_stack_str(m: u8) -> &'static str {
    match m {
        1 => "kOctave1",
        2 => "kOctave2",
        3 => "kOctave3",
        4 => "kOctaveFifth1",
        5 => "kOctaveFifth2",
        6 => "kOctaveFifth3",
        7 => "kCenter12",
        8 => "kCenter24",
        _ => "kNone",
    }
}

fn sub_shape_str(m: u8) -> &'static str {
    match m {
        1 => "kTriangle",
        2 => "kSaw",
        3 => "kSquare",
        4 => "kPulse",
        5 => "kRoundRect",
        _ => "kSine",
    }
}

fn dist_mode_str(m: u8) -> &'static str {
    match m {
        1 => "kSoftClip",
        2 => "kHardClip",
        3 => "kDiode1",
        4 => "kSinFold",
        6 => "kLinFold",
        7 => "kZeroSquare",
        8 => "kDownsample",
        9 => "kAsym",
        10 => "kRectify",
        11 => "kSineShaper",
        _ => "kTube",
    }
}

fn filter_type_str(ty: usize) -> &'static str {
    FILTER_TYPE_INFO.get(ty).map_or("MgL12", |info| info.name)
}

fn lfo_type_str(mode: LfoMode) -> &'static str {
    match mode {
        LfoMode::ChaosLorenz => "Lorenz",
        LfoMode::ChaosRossler => "Rossler",
        LfoMode::SampleAndHold => "RandomSH",
        LfoMode::Path => "Path",
        _ => "Normal",
    }
}

fn lfo_trig_str(trig: LfoTrig) -> &'static str {
    match trig {
        LfoTrig::Free => "Free",
        LfoTrig::Envelope => "Envelope",
        LfoTrig::Retrig => "Retrig",
    }
}

/// Synced LFO division index -> `kParamRate` value (`100 * (step/228)^4`) that decodes back to `div`.
fn inv_lfo_sync_div(div: u8) -> f64 {
    // Match `fxp::LFO_BPM_STEPS` and `fxp::LFO_BPM_OURS`.
    const PAIRS: [(u8, usize); 13] = [
        (13, 0),
        (12, 14),
        (10, 30),
        (0, 47),
        (1, 63),
        (2, 79),
        (3, 95),
        (4, 112),
        (5, 128),
        (7, 144),
        (9, 161),
        (11, 177),
        (14, 193),
    ];
    let step = PAIRS.iter().find(|&&(d, _)| d == div).map_or(112, |&(_, s)| s);
    let knob = step as f64 / 228.0;
    100.0 * fm::pow(knob, 4.0)
}

fn route_str(route: u8) -> &'static str {
    match route {
        0 => "kRoutingDestFilter",
        1 => "kRoutingDestFilter",
        2 => "kRoutingDestMain",
        3 => "kRoutingDestDirectOut",
        4 => "kRoutingDestBus1",
        5 => "kRoutingDestBus2",
        _ => "kRoutingDestMain",
    }
}

/// Reverse lookup for `bass_synth_dsp::matrix::import_source(ref_id) == src`.
fn export_mod_source(src: ModSource) -> Option<u32> {
    if src == ModSource::None {
        return None;
    }
    for key in 1..=59u32 {
        if import_source(key) == src {
            return Some(key);
        }
    }
    None
}

/// Reverse-maps an engine modulation destination parameter ID to `(module_type, param_name, module_id, scale)`.
fn export_mod_dest(dest: u32, fx_positions: &[(u8, usize)]) -> Option<(&'static str, &'static str, usize, f64)> {
    const OUR_CUTOFF_OCT: f64 = 9.965_784_284_662_087;
    const REF_CUTOFF_OCT: f64 = 11.397_116_625_842_08; // log2(22050 / 8.1758)

    if (10..=17).contains(&dest) {
        return Some(("Macro", "kParamValue", (dest - 10) as usize, 1.0));
    }
    if (100..=159).contains(&dest) {
        let o = ((dest - 100) / 20) as usize;
        let k = (dest - 100) % 20;
        return match k {
            5 => Some(("Oscillator", "kParamFine", o, 1.0)),
            6 => Some(("WTOsc", "kParamTablePos", o, 1.0)),
            8 => Some(("Oscillator", "kParamDetune", o, 1.0)),
            9 => Some(("Oscillator", "kParamDetuneWid", o, 1.0)),
            10 => Some(("Oscillator", "kParamUnisonStereo", o, 1.0)),
            14 => Some(("WTOsc", "kParamWarp", o, 1.0)),
            16 => Some(("WTOsc", "kParamWarp2", o, 1.0)),
            17 => Some(("Oscillator", "kParamPan", o, 1.0)),
            18 => Some(("Oscillator", "kParamVolume", o, 1.0)),
            _ => None,
        };
    }
    if (3700..=3702).contains(&dest) {
        return Some(("Oscillator", "kParamCoarsePit", (dest - 3700) as usize, 1.0));
    }
    if dest == 163 {
        return Some(("Oscillator", "kParamVolume", 4, 1.0));
    }
    if dest == 164 {
        return Some(("Oscillator", "kParamPan", 4, 1.0));
    }
    if dest == 172 {
        return Some(("Oscillator", "kParamVolume", 3, 1.0));
    }
    if (180..=199).contains(&dest) {
        let f = if dest < 190 { 0 } else { 1 };
        return match dest % 10 {
            2 => Some(("VoiceFilter", "kParamFreq", f, OUR_CUTOFF_OCT / REF_CUTOFF_OCT)),
            3 => Some(("VoiceFilter", "kParamReso", f, 1.0)),
            4 => Some(("VoiceFilter", "kParamDrive", f, 1.0)),
            5 => Some(("VoiceFilter", "kParamVar", f, 1.0)),
            6 => Some(("VoiceFilter", "kParamWet", f, 1.0)),
            _ => None,
        };
    }
    for e in 0..NUM_ENVS {
        let base = if e < 3 { 200 + 10 * e as u32 } else { 290 };
        if dest >= base && dest < base + 5 {
            let p = match dest - base {
                0 => "kParamAttack",
                1 => "kParamHold",
                2 => "kParamDecay",
                3 => "kParamSustain",
                _ => "kParamRelease",
            };
            return Some(("Env", p, e, 1.0));
        }
    }
    for l in 0..NUM_LFOS {
        if dest == lfo_param_id(l, 3) {
            return Some(("LFO", "kParamRate", l, 1.0));
        }
    }
    // Primary FX destinations (only primaries have mod targets).
    let fx_pair: Option<(u8, &'static str, &'static str)> = match dest {
        272 => Some((0, "FXDistortion", "kParamDrive")),
        273 => Some((0, "FXDistortion", "kParamWet")),
        276 => Some((1, "FXHyperD", "kParamWet")),
        277 => Some((1, "FXHyperD", "kParamDetune")),
        278 => Some((1, "FXHyperD", "kParamDimESize")),
        279 => Some((1, "FXHyperD", "kParamDimEWet")),
        285 => Some((3, "FXDelay", "kParamFeedback")),
        286 => Some((3, "FXDelay", "kParamWet")),
        1443 => Some((4, "FXChorus", "kParamWet")),
        1449 => Some((5, "FXFlanger", "kParamWet")),
        1454 => Some((6, "FXPhaser", "kParamWet")),
        1456 => Some((7, "FXReverb", "kParamSize")),
        1459 => Some((7, "FXReverb", "kParamWet")),
        1471 => Some((9, "FXEQ", "kParamGain1")),
        1476 => Some((9, "FXEQ", "kParamGain2")),
        1483 => Some((10, "FXBode", "kParamWet")),
        2128 => Some((11, "FXFilter", "kParamReso")),
        2132 => Some((11, "FXFilter", "kParamWet")),
        _ => None,
    };
    if let Some((kind, ty, param)) = fx_pair {
        let pos = fx_positions.iter().find(|&&(k, _)| k == kind).map(|&(_, p)| p)?;
        return Some((ty, param, pos, 1.0));
    }
    None
}

fn export_fx_module(kind: u8, p: &FxParams) -> Option<(&'static str, Map)> {
    let g = |id: u32| p.get_id(id).unwrap_or(0.0) as f64;
    let bypassed = p.x2[X2_BYPASS + kind as usize] >= 0.5;
    let level_db = p.x2[X2_LEVEL + kind as usize] as f64;
    let mut pp = Map::new();
    pp.insert("kParamEnable", Value::Num(if bypassed { 0.0 } else { 1.0 }));
    pp.insert("kParamLevelOut", Value::Num(inv_level_db(level_db)));

    let ty = match kind {
        0 => {
            pp.insert("kParamMode", Value::str_v(dist_mode_str(g(271).round() as u8)));
            pp.insert("kParamDrive", Value::Num(g(272) * 100.0));
            pp.insert("kParamWet", Value::Num(g(273) * 100.0));
            pp.insert("kParamPrePost", Value::Num(g(2070).round()));
            pp.insert("kParamLPHP", Value::Num(g(2071) * 100.0));
            pp.insert("kParamFreq", Value::Num(inv_cutoff_hz(g(2072))));
            "FXDistortion"
        }
        1 => {
            pp.insert("kParamWet", Value::Num(g(276) * 100.0));
            pp.insert("kParamDetune", Value::Num(g(277) * 100.0));
            pp.insert("kParamDimESize", Value::Num(g(278) * 100.0));
            pp.insert("kParamDimEWet", Value::Num(g(279) * 100.0));
            pp.insert("kParamRate", Value::Num(g(2076) * 100.0));
            pp.insert("kParamUnison", Value::Num(g(2077).round()));
            "FXHyperD"
        }
        2 => {
            pp.insert("kParamMultiband", Value::Num(1.0));
            pp.insert("kParamWet", Value::Num(g(281) * 100.0));
            pp.insert("kParamGain0", Value::Num(g(2084)));
            pp.insert("kParamGain1", Value::Num(g(2083)));
            pp.insert("kParamGain2", Value::Num(g(2082)));
            "FXComp"
        }
        3 => {
            pp.insert("kParamWet", Value::Num(g(286) * 100.0));
            pp.insert("kParamFeedback", Value::Num(g(285) * 100.0));
            pp.insert("kParamMode", Value::Num(g(2086).round()));
            pp.insert("kParamLink", Value::Num(if g(2087) >= 0.5 { 1.0 } else { 0.0 }));
            pp.insert("kParamOffsetL", Value::Num(g(2088)));
            pp.insert("kParamOffsetR", Value::Num(g(2089)));
            pp.insert("kParamFreq", Value::Num(g(2094)));
            let sync = g(2091) >= 0.5;
            pp.insert("kParamBeatSync", Value::Num(if sync { 1.0 } else { 0.0 }));
            if !sync {
                pp.insert("kParamTimeL", Value::Num(g(284) / 1000.0));
                pp.insert("kParamTimeR", Value::Num(g(2090) / 1000.0));
            }
            "FXDelay"
        }
        4 => {
            pp.insert("kParamRate", Value::Num(g(1441)));
            pp.insert("kParamDepth", Value::Num(g(1442) * 6.0));
            pp.insert("kParamWet", Value::Num(g(1443) * 100.0));
            pp.insert("kParamDelay", Value::Num(g(2098)));
            pp.insert("kParamDelay2", Value::Num(g(2099)));
            pp.insert("kParamFeedback", Value::Num(g(2100) * 100.0));
            pp.insert("kParamFilt", Value::Num(g(2101)));
            "FXChorus"
        }
        5 => {
            pp.insert("kParamRate", Value::Num(g(1446)));
            pp.insert("kParamDepth", Value::Num(g(1447) * 100.0));
            pp.insert("kParamFeedback", Value::Num(g(1448) * 100.0));
            pp.insert("kParamWet", Value::Num(g(1449) * 100.0));
            pp.insert("kParamWidth", Value::Num(g(2104) * 360.0));
            "FXFlanger"
        }
        6 => {
            pp.insert("kParamRate", Value::Num(g(1451)));
            pp.insert("kParamDepth", Value::Num(g(1452) * 100.0));
            pp.insert("kParamFeedback", Value::Num(g(1453) * 100.0));
            pp.insert("kParamWet", Value::Num(g(1454) * 100.0));
            pp.insert("kParamNumPoles", Value::Num(g(2106).round()));
            pp.insert("kParamFreq", Value::Num(g(2107)));
            pp.insert("kParamWidth", Value::Num(g(2108) * 360.0));
            "FXPhaser"
        }
        7 => {
            let rty = if g(2113).round() as u8 == 2 { "kHall" } else { "kPlate" };
            pp.insert("kParamType", Value::str_v(rty));
            pp.insert("kParamSize", Value::Num(g(1456) * 100.0));
            pp.insert("kParamWidth", Value::Num(g(1458) * 100.0));
            pp.insert("kParamWet", Value::Num(g(1459) * 100.0));
            pp.insert("kParamFreq", Value::Num(g(2110) * 100.0));
            pp.insert("kParamFreqB", Value::Num(g(2111) * 100.0));
            pp.insert("kParamFreqC", Value::Num(g(1457) * 100.0));
            pp.insert("kParamPreDelay", Value::Num(g(2112) / 1000.0));
            "FXReverb"
        }
        8 => {
            pp.insert("kParamMultiband", Value::Num(0.0));
            let thresh_db = clamp_f64(g(1461), -120.0, 0.0);
            let thresh_v = clamp_f64(1.0 - fm::pow(10.0, thresh_db / 60.0), 0.0, 1.0);
            pp.insert("kParamThresh", Value::Num(thresh_v));
            pp.insert("kParamRatio", Value::Num(g(1462)));
            pp.insert("kParamAttack", Value::Num(g(1463)));
            pp.insert("kParamRelease", Value::Num(g(1464)));
            pp.insert("kParamMakeup", Value::Num(fm::pow(10.0, g(1465) / 20.0)));
            pp.insert("kParamWet", Value::Num(g(2062) * 100.0));
            "FXComp"
        }
        9 => {
            pp.insert("kParamFreq1", Value::Num(g(1472)));
            pp.insert("kParamGain1", Value::Num(g(1471)));
            pp.insert(
                "kParamReso1",
                Value::Num(clamp_f64((g(2117) - 0.3) / 7.7, 0.0, 1.0) * 100.0),
            );
            pp.insert("kParamType1", Value::Num(g(2116).round()));
            pp.insert("kParamFreq2", Value::Num(g(1477)));
            pp.insert("kParamGain2", Value::Num(g(1476)));
            pp.insert(
                "kParamReso2",
                Value::Num(clamp_f64((g(2119) - 0.3) / 7.7, 0.0, 1.0) * 100.0),
            );
            pp.insert("kParamType2", Value::Num(g(2118).round()));
            "FXEQ"
        }
        10 => {
            pp.insert("kParamRange", Value::Num(1000.0));
            pp.insert("kParamShift", Value::Num(g(1481) / 10.0));
            pp.insert("kParamFeedback", Value::Num(g(1482) * 100.0));
            pp.insert("kParamWet", Value::Num(g(1483) * 100.0));
            "FXBode"
        }
        11 => {
            pp.insert("kParamType", Value::str_v(filter_type_str(g(2126).round() as usize)));
            pp.insert("kParamFreq", Value::Num(inv_cutoff_hz(g(2127))));
            pp.insert("kParamReso", Value::Num(g(2128) * 100.0));
            pp.insert("kParamDrive", Value::Num(g(2129) * 100.0));
            pp.insert("kParamVar", Value::Num(g(2130) * 100.0));
            pp.insert("kParamWet", Value::Num(g(2132) * 100.0));
            "FXFilter"
        }
        12 => {
            pp.insert("kParamPolarityL", Value::Num(if g(2136) >= 0.5 { 1.0 } else { 0.0 }));
            pp.insert("kParamPolarityR", Value::Num(if g(2137) >= 0.5 { 1.0 } else { 0.0 }));
            pp.insert("kParamLPF", Value::Num(g(2138)));
            pp.insert("kParamHPF", Value::Num(g(2139)));
            pp.insert("kParamLFMono", Value::Num(if g(2140) >= 0.5 { 1.0 } else { 0.0 }));
            pp.insert("kParamLFXover", Value::Num(g(2141)));
            pp.insert("kParamWidth", Value::Num(g(2142) * 100.0));
            pp.insert("kParamWet", Value::Num(g(2144) * 100.0));
            "FXUtils"
        }
        _ => return None,
    };
    Some((ty, pp))
}

/// Exports the current synth state of `engine` into a v2 reference preset container
/// (`JSON header + RFC 8878 raw-block zstd frame + CBOR map`), decodable by `preset::detect`
/// and `preset::import`.
pub fn export_ref_preset(engine: &BassSynthEngine, name: &str, author: &str, desc: &str) -> Vec<u8> {
    let g = |id: u32| engine.get_param(id) as f64;
    let mut root = Map::new();

    // 1. Oscillators A, B, C
    for o in 0..3 {
        let mut pp = Map::new();
        pp.insert(
            "kParamEnable",
            Value::Num(if g(osc_id(o, 0)) >= 0.5 { 1.0 } else { 0.0 }),
        );
        pp.insert("kParamVolume", Value::Num(sqrt_f64(g(osc_id(o, 18)))));
        pp.insert("kParamPan", Value::Num(g(osc_id(o, 17)) * 100.0));
        pp.insert("kParamOctave", Value::Num(g(osc_id(o, 3)).round()));
        pp.insert("kParamPitch", Value::Num(g(osc_id(o, 4)).round()));
        pp.insert("kParamFine", Value::Num(g(osc_id(o, 5))));
        pp.insert("kParamUnison", Value::Num(g(osc_id(o, 7)).round()));
        pp.insert("kParamDetune", Value::Num(g(osc_id(o, 8))));
        pp.insert("kParamDetuneWid", Value::Num(g(osc_id(o, 9)) * 100.0));
        pp.insert("kParamUnisonStereo", Value::Num(g(osc_id(o, 10)) * 100.0));
        pp.insert(
            "kParamDetuneMode",
            Value::str_v(detune_mode_str(g(2500 + 20 * o as u32 + 1).round() as u8)),
        );
        pp.insert(
            "kParamUnisonStack",
            Value::str_v(unison_stack_str(g(1810 + o as u32).round() as u8)),
        );
        pp.insert("kParamOscType", Value::str_v("kOsc_WT"));

        let mut wt_pp = Map::new();
        wt_pp.insert("kParamTablePos", Value::Num(g(osc_id(o, 6))));
        wt_pp.insert("kParamWarp", Value::Num(g(osc_id(o, 14))));
        wt_pp.insert("kParamWarp2", Value::Num(g(osc_id(o, 16))));
        wt_pp.insert(
            "kParamWarpMenu",
            Value::str_v(warp_mode_str(g(osc_id(o, 13)).round() as u8)),
        );
        wt_pp.insert(
            "kParamWarpMenu2",
            Value::str_v(warp_mode_str(g(osc_id(o, 15)).round() as u8)),
        );
        wt_pp.insert("kParamInitialPhase", Value::Num(g(osc_id(o, 11)) * 360.0));
        wt_pp.insert("kParamRandomPhase", Value::Num(g(osc_id(o, 12)) * 100.0));

        let mut osc = Map::new();
        osc.insert("plainParams", Value::Map(pp));
        osc.insert(&format!("WTOsc{}", o), plain_wrap(wt_pp));
        root.insert(&format!("Oscillator{}", o), Value::Map(osc));

        let route = g(osc_id(o, 19)).round() as u8;
        let mut rpp = Map::new();
        rpp.insert("kParamRoutingDest", Value::str_v(route_str(route)));
        if route == 1 {
            rpp.insert("kParamFilterBalance", Value::Num(100.0));
        } else {
            rpp.insert("kParamFilterBalance", Value::Num(-100.0));
        }
        root.insert(&format!("RoutingSlot{}", o), plain_wrap(rpp));
    }

    // 2. Noise (Oscillator3)
    {
        let mut pp = Map::new();
        pp.insert("kParamEnable", Value::Num(if g(170) >= 0.5 { 1.0 } else { 0.0 }));
        pp.insert("kParamVolume", Value::Num(sqrt_f64(g(172))));
        let mut npp = Map::new();
        let ntype = match g(171).round() as u8 {
            1 => "Pink",
            2 => "Crackle",
            5 => "Brown",
            _ => "White",
        };
        npp.insert("kParamNoiseType", Value::str_v(ntype));
        npp.insert("kParamOneShot", Value::Num(if g(174) >= 0.5 { 1.0 } else { 0.0 }));
        let mut osc = Map::new();
        osc.insert("plainParams", Value::Map(pp));
        osc.insert("NoiseOsc3", plain_wrap(npp));
        root.insert("Oscillator3", Value::Map(osc));

        let route = g(175).round() as u8;
        let mut rpp = Map::new();
        rpp.insert("kParamRoutingDest", Value::str_v(route_str(route)));
        root.insert("RoutingSlot3", plain_wrap(rpp));
    }

    // 3. Sub (Oscillator4)
    {
        let mut pp = Map::new();
        pp.insert("kParamEnable", Value::Num(if g(160) >= 0.5 { 1.0 } else { 0.0 }));
        pp.insert("kParamVolume", Value::Num(sqrt_f64(g(163))));
        pp.insert("kParamPan", Value::Num(g(164) * 100.0));
        pp.insert("kParamOctave", Value::Num(g(162).round()));
        let mut spp = Map::new();
        spp.insert("kParamShape", Value::str_v(sub_shape_str(g(161).round() as u8)));
        let mut osc = Map::new();
        osc.insert("plainParams", Value::Map(pp));
        osc.insert("SubOsc4", plain_wrap(spp));
        root.insert("Oscillator4", Value::Map(osc));

        let route = g(2404).round() as u8;
        let mut rpp = Map::new();
        rpp.insert("kParamRoutingDest", Value::str_v(route_str(route)));
        root.insert("RoutingSlot4", plain_wrap(rpp));
    }

    // 4. Filters 1 & 2
    for f in 0..2 {
        let base = 180 + 10 * f as u32;
        let mut pp = Map::new();
        pp.insert("kParamEnable", Value::Num(if g(base) >= 0.5 { 1.0 } else { 0.0 }));
        pp.insert(
            "kParamType",
            Value::str_v(filter_type_str(g(base + 1).round() as usize)),
        );
        pp.insert("kParamFreq", Value::Num(inv_cutoff_hz(g(base + 2))));
        pp.insert("kParamReso", Value::Num(g(base + 3) * 100.0));
        pp.insert("kParamDrive", Value::Num(g(base + 4) * 100.0));
        pp.insert("kParamVar", Value::Num(g(base + 5) * 100.0));
        pp.insert("kParamWet", Value::Num(g(base + 6) * 100.0));
        pp.insert("kParamKeyTrack", Value::Num(if g(base + 7) >= 0.5 { 1.0 } else { 0.0 }));
        root.insert(&format!("VoiceFilter{}", f), plain_wrap(pp));
    }

    // Filter routing (series vs parallel)
    {
        let mut r5 = Map::new();
        r5.insert(
            "kParamRoutingDest",
            Value::str_v(if g(5) >= 0.5 {
                "kRoutingDestFilter"
            } else {
                "kRoutingDestMain"
            }),
        );
        root.insert("RoutingSlot5", plain_wrap(r5));
        let mut r6 = Map::new();
        r6.insert("kParamRoutingDest", Value::str_v("kRoutingDestMain"));
        root.insert("RoutingSlot6", plain_wrap(r6));
    }

    // 5. Envelopes 1..4
    for e in 0..NUM_ENVS {
        let base = if e < 3 { 200 + 10 * e as u32 } else { 290 };
        let mut pp = Map::new();
        pp.insert("kParamAttack", Value::Num(g(base) / 1000.0));
        pp.insert("kParamHold", Value::Num(g(base + 1) / 1000.0));
        pp.insert("kParamDecay", Value::Num(g(base + 2) / 1000.0));
        pp.insert("kParamSustain", Value::Num(g(base + 3)));
        pp.insert("kParamRelease", Value::Num(g(base + 4) / 1000.0));
        pp.insert("kParamCurve1", Value::Num(g(envelope::curve_id(e, 0))));
        pp.insert("kParamCurve2", Value::Num(g(envelope::curve_id(e, 1))));
        pp.insert("kParamCurve3", Value::Num(g(envelope::curve_id(e, 2))));
        pp.insert("kParamStart", Value::Num(g(envelope::extra_id(e, envelope::X_START))));
        pp.insert("kParamEnd", Value::Num(g(envelope::extra_id(e, envelope::X_END))));
        pp.insert(
            "kParamLegatoInverted",
            Value::Num(if g(1806 + e as u32) >= 0.5 { 1.0 } else { 0.0 }),
        );
        pp.insert(
            "kParamVoiceStealRestart",
            Value::Num(if g(envelope::extra_id(e, envelope::X_STEAL)) >= 0.5 {
                1.0
            } else {
                0.0
            }),
        );
        root.insert(&format!("Env{}", e), plain_wrap(pp));
    }

    // 6. LFOs 1..10 (params + breakpoint graphs)
    for l in 0..NUM_LFOS {
        let lp = &engine.params.lfo_params[l];
        let mut pp = Map::new();
        pp.insert("kParamType", Value::str_v(lfo_type_str(lp.mode)));
        pp.insert("kParamMode", Value::str_v(lfo_trig_str(lp.trig)));
        pp.insert("kParamSmooth", Value::Num(lp.smooth as f64 * 100.0));
        pp.insert("kParamPhase", Value::Num(lp.phase as f64 * 360.0));
        pp.insert("kParamDelay", Value::Num(lp.delay_ms as f64 / 1000.0));
        pp.insert("kParamRise", Value::Num(lp.rise_ms as f64 / 1000.0));
        pp.insert("kParamDirection", Value::Num(lp.direction as f64));
        pp.insert("kParamMono", Value::Num(if lp.mono { 1.0 } else { 0.0 }));
        pp.insert("kParamBeatSync", Value::Num(if lp.bpm_sync { 1.0 } else { 0.0 }));
        if lp.bpm_sync {
            pp.insert("kParamRate", Value::Num(inv_lfo_sync_div(lp.sync_div)));
        } else {
            pp.insert("kParamRate", Value::Num(lp.rate_hz as f64));
        }
        pp.insert("kParamTriplets", Value::Num(if lp.trip_dot == 1 { 1.0 } else { 0.0 }));
        pp.insert("kParamDotted", Value::Num(if lp.trip_dot == 2 { 1.0 } else { 0.0 }));
        pp.insert(
            "kParamRate10x",
            Value::Num(if (lp.rate_opts & 4) != 0 { 1.0 } else { 0.0 }),
        );

        let mut lfo_obj = Map::new();
        lfo_obj.insert("plainParams", Value::Map(pp));
        if lp.graph_on {
            let n = (lp.graph.n as usize).clamp(2, LFO_MAX_POINTS);
            let pts: Vec<Point> = (0..n)
                .map(|i| [lp.graph.x[i] as f64, lp.graph.y[i] as f64, lp.graph.curve[i] as f64])
                .collect();
            let loop_pt = (lp.loop_pt > 0).then_some(lp.loop_pt as usize);
            lfo_obj.insert("curveData", Value::Map(points_to_curve_map(&pts, loop_pt)));
        }
        root.insert(&format!("LFO{}", l), Value::Map(lfo_obj));
    }

    // 7. Macros 1..8
    for m in 0..NUM_MACROS {
        let mut pp = Map::new();
        pp.insert("kParamValue", Value::Num(g(10 + m as u32) * 100.0));
        root.insert(&format!("Macro{}", m), plain_wrap(pp));
    }

    // 8. Global settings
    {
        let mut pp = Map::new();
        pp.insert("kParamMonoToggle", Value::Num(if g(2) >= 0.5 { 1.0 } else { 0.0 }));
        pp.insert("kParamLegato", Value::Num(if g(18) >= 0.5 { 1.0 } else { 0.0 }));
        pp.insert("kParamPortaAlways", Value::Num(if g(19) >= 0.5 { 1.0 } else { 0.0 }));
        pp.insert("kParamPortaScaled", Value::Num(if g(1804) >= 0.5 { 1.0 } else { 0.0 }));
        pp.insert("kParamPortamentoTime", Value::Num(g(3) / 1000.0));
        pp.insert("kParamPolyCount", Value::Num(g(2401).round()));
        pp.insert(
            "kParamLimitSameNotePolyphony",
            Value::Num(if g(2402) >= 0.5 { 1.0 } else { 0.0 }),
        );
        pp.insert("kParamModWheel", Value::Num(g(1800) * 100.0));
        pp.insert("kParamMasterVolume", Value::Num(inv_master_gain(g(0))));
        root.insert("Global0", plain_wrap(pp));
    }

    // 9. FX Racks 0..2 (primaries AND SlotRack::copies in exact processing order!)
    let mut primary_fx_positions: Vec<(u8, usize)> = Vec::new();
    for bus in 0..3u8 {
        let slots = engine.fx.slots.bus_list(&engine.params.fx_params, bus);
        let mut entries: Vec<Value> = Vec::new();
        for sref in slots {
            let (kind, params_ref, is_primary) = match sref {
                SlotRef::Primary(m) => (m, &engine.params.fx_params, true),
                SlotRef::Copy(c) => {
                    let copy = &engine.fx.slots.copies[c as usize];
                    (copy.kind, &copy.params, false)
                }
            };
            if let Some((ty, pp)) = export_fx_module(kind, params_ref) {
                let pos = entries.len();
                if is_primary {
                    primary_fx_positions.push((kind, pos));
                }
                entries.push(Value::Map(Map::new().with(ty, plain_wrap(pp))));
            }
        }
        root.insert(
            &format!("FXRack{}", bus),
            Value::Map(Map::new().with("FX", Value::Arr(entries))),
        );
    }

    // 10. Modulation Matrix
    let mut out_slot = 0usize;
    for s in 0..NUM_MOD_SLOTS {
        let slot = &engine.params.mod_slots[s];
        if slot.source == ModSource::None || slot.dest == 0 {
            continue;
        }
        let Some(src_key) = export_mod_source(slot.source) else {
            continue;
        };
        let Some((dest_ty, dest_param, dest_id, scale)) = export_mod_dest(slot.dest, &primary_fx_positions) else {
            continue;
        };
        let aux_key = export_mod_source(slot.aux).unwrap_or(0);
        let mut pp = Map::new();
        pp.insert("kParamAmount", Value::Num((slot.amount as f64 * scale) * 100.0));
        pp.insert("kParamBiDirectional", Value::Num(if slot.bipolar { 1.0 } else { 0.0 }));
        pp.insert("kParamBypass", Value::Num(if slot.bypass { 1.0 } else { 0.0 }));
        pp.insert("kParamOutput", Value::Num(slot.output as f64 * 100.0));
        pp.insert("kParamCurve", Value::Num(slot.curve as f64));

        let mut row = Map::new();
        row.insert(
            "source",
            Value::Arr(alloc::vec![Value::Num(src_key as f64), Value::Num(aux_key as f64)]),
        );
        row.insert("destModuleTypeString", Value::str_v(dest_ty));
        row.insert("destModuleParamName", Value::str_v(dest_param));
        row.insert("destModuleID", Value::Num(dest_id as f64));
        row.insert("plainParams", Value::Map(pp));
        root.insert(&format!("ModSlot{}", out_slot), Value::Map(row));
        out_slot += 1;
    }

    let cbor = encode_cbor_map(&root);
    let header = build_preset_header(name, author, desc);
    wrap_container(&header, &cbor)
}

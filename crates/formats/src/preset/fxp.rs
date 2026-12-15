//! Older reference preset (parameter blob + embedded tables) -> the parameter tree `map` reads, plus the
//! controls that tree cannot express, written straight to our ids. The blob holds the plugin's 299 host
//! parameters (normalised 0..1, in host order) in two blocks, the matrix records, the effect order, the
//! table and sample names and a block of switches that are not host parameters. Menu orders and knob laws
//! come from the plugin's own read-outs; anything without an equivalent here is reported.

use super::fm;
use super::map::{curve_to_points, map_preset, osc_id, Curve, Mapped};
use super::report::Entry;
use super::value::{jclamp, js_num, js_num3, js_round, Map, Value};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use bass_synth_dsp::fx::sync::SYNC_BEATS;
use bass_synth_dsp::fx::{COMP_MAKEUP_MAX_DB, FX_REV, RATE_MAX_HZ, X2_FX_REV};
use bass_synth_dsp::modulation::{
    is_mod_dest, lfo_param_id, mod_slot_param_id, LfoMode, LfoTrig, LFO_KNOB_MAX_HZ, LFO_MIN_HZ, MOD_SLOT_OUTPUT_BASE,
    NUM_LFOS,
};

const LOW_PARAMS: usize = 0x3460;
const LOW_COUNT: usize = 228;
const HIGH_PARAMS: usize = 0x4ae0;
pub(super) const COUNT: usize = 299;
const MTX_RECORD: usize = 40;
const MTX_MARKER: usize = 0x21;
const TABLE_A: usize = 0x3c08;
const TABLE_B: usize = 0x3e08;
const NOISE: usize = 0x4008;
const PATH_LEN: usize = 0x200;
const FX_ORDER: usize = 0x3be0;
const MACRO_NAMES: usize = 0x4a60;
const REVERB_HALL_BYTE: usize = 0x3b04;
const SETTINGS_BASES: [usize; 3] = [0x4c48, 0x4c44, 0x4b9c];
const LFO_RECORDS: [usize; 2] = [0x1ae0, 0x6db8];
const LFO_FLAGS: usize = 0x14;
const NEW_LFO_BASE: usize = 0x84d8;
const NEW_LFO_STRIDE: usize = 0x2d28;
const NEW_LFO_FLAGS: usize = 0x2d08;
const CLASSIC_SHAPES: usize = 0x280;

// Host parameter indices.
const P_MASTER: usize = 0;
const P_OSC: [usize; 2] = [1, 14];
const P_NOISE_LEVEL: usize = 27;
const P_NOISE_PITCH: usize = 28;
const P_NOISE_FINE: usize = 29;
const P_NOISE_PAN: usize = 30;
const P_NOISE_PHASE: [usize; 2] = [31, 32];
const P_SUB_LEVEL: usize = 33;
const P_SUB_PAN: usize = 34;
const P_ENV: [usize; 3] = [35, 51, 56];
const P_TO_FILTER: usize = 40;
const P_FILTER: usize = 44;
const P_LFO_RATE: [usize; 8] = [61, 62, 63, 64, 260, 261, 262, 263];
const P_PORTA: usize = 65;
const P_PORTA_CURVE: usize = 66;
const P_CHAOS: [[usize; 2]; 2] = [[67, 69], [68, 70]];
const P_ENV_CURVE: usize = 71;
const P_FX_ON: usize = 154;
const P_PITCH_TRACK: usize = 164;
const P_BEND: usize = 166;
const P_WARP_MODE: usize = 168;
const P_SUB_SHAPE: usize = 170;
const P_SUB_OCTAVE: usize = 171;
const P_UNI_WIDTH: usize = 172;
const P_UNI_WARP: usize = 174;
const P_UNI_POS: usize = 176;
const P_UNI_STACK: usize = 178;
const P_MTX: [usize; 2] = [180, 228];
const P_OSC_ON: usize = 212;
const P_FILTER_ON: usize = 216;
const P_MOD_WHEEL: usize = 217;
const P_MACRO: usize = 218;
const P_LFO_SMOOTH: [usize; 8] = [223, 224, 225, 226, 264, 265, 266, 267];
const P_WHEEL: usize = 227;
const P_FX_FILTER_PAN: usize = 268;
const P_COMP_WET: usize = 269;
const P_COMP_BANDS: usize = 270;
const P_LFO_RISE: usize = 273;
const P_LFO_DELAY: usize = 281;
const P_FX_LEVEL: usize = 289;

// Offsets inside an oscillator block.
const O_VOL: usize = 0;
const O_PAN: usize = 1;
const O_OCTAVE: usize = 2;
const O_SEMI: usize = 3;
const O_FINE: usize = 4;
const O_UNISON: usize = 5;
const O_DETUNE: usize = 6;
const O_BLEND: usize = 7;
const O_WARP: usize = 8;
const O_COARSE: usize = 9;
const O_POS: usize = 10;
const O_RAND_PHASE: usize = 11;
const O_PHASE: usize = 12;

/// Factory default of every host parameter, normalised (the plugin's parameter listing).
pub(super) const DEFAULTS: [f64; COUNT] = [
    0.7, 0.75, 0.5, 0.5, 0.5, 0.5, 0.0, 0.5, 0.75, 0.0, 0.5, 0.0, 1.0, 0.5, 0.75, 0.5, 0.5, 0.5, 0.5, 0.0, 0.5, 0.75,
    0.0, 0.5, 0.0, 1.0, 0.5, 0.25, 0.5, 0.5, 0.5, 0.0, 0.0, 0.75, 0.5, 0.11, 0.0, 0.5, 1.0, 0.215, 1.0, 0.0, 0.0, 0.0,
    0.011364, 0.5, 0.1, 0.0, 0.0, 1.0, 0.5, 0.11, 0.0, 0.5, 1.0, 0.215, 0.11, 0.0, 0.5, 1.0, 0.215, 0.5, 0.5, 0.5, 0.5,
    0.0, 0.5, 0.0, 0.0, 0.251189, 0.251189, 0.5, 0.67, 0.67, 0.5, 0.67, 0.67, 0.5, 0.67, 0.67, 0.5, 0.33, 0.33, 0.12,
    0.0, 0.25, 0.5, 0.2, 0.333, 0.666, 0.6, 0.6, 0.5, 0.5, 0.0, 0.0, 1.0, 0.25, 0.0, 0.0, 0.5, 0.5, 0.0, 1.0, 0.0,
    0.25, 1.0, 0.5, 0.5, 1.0, 0.0, 0.25, 0.5, 0.5, 0.8, 0.5, 0.5, 0.0, 0.25, 0.5, 0.0, 1.0, 0.1, 0.5, 0.3, 0.5,
    0.810811, 1.0, 0.0, 0.625, 0.625, 0.0, 0.4, 0.5, 0.5, 0.5, 0.75, 0.3, 0.3, 0.0, 0.0, 1.0, 0.0, 0.5, 0.0, 0.0, 0.0,
    0.5, 0.4, 0.25, 0.571429, 0.0, 0.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 0.541667,
    0.458333, 0.0, 0.0, 0.0, 0.5, 1.0, 1.0, 0.5, 0.5, 0.5, 0.5, 0.0, 0.0, 0.5, 1.0, 0.5, 1.0, 0.5, 1.0, 0.5, 1.0, 0.5,
    1.0, 0.5, 1.0, 0.5, 1.0, 0.5, 1.0, 0.5, 1.0, 0.5, 1.0, 0.5, 1.0, 0.5, 1.0, 0.5, 1.0, 0.5, 1.0, 0.5, 1.0, 0.5, 1.0,
    1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.5, 0.0, 0.0, 0.0, 0.0, 0.5, 0.5, 1.0, 0.5, 1.0, 0.5, 1.0, 0.5,
    1.0, 0.5, 1.0, 0.5, 1.0, 0.5, 1.0, 0.5, 1.0, 0.5, 1.0, 0.5, 1.0, 0.5, 1.0, 0.5, 1.0, 0.5, 1.0, 0.5, 1.0, 0.5, 1.0,
    0.5, 1.0, 0.5, 0.5, 0.5, 0.5, 0.0, 0.0, 0.0, 0.0, 0.5, 0.5, 0.5, 0.5, 0.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
    0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.5, 0.5, 0.5, 0.5, 0.5, 0.5, 0.5, 0.5, 0.5, 0.5,
];

/// How many host parameters a blob of this size holds reliably: older builds wrote the second block before
/// all of its entries existed, and the plugin itself ignores the rest.
pub(super) fn trusted_params(blob_len: usize) -> usize {
    if blob_len < HIGH_PARAMS + 4 * (COUNT - LOW_COUNT) || blob_len < 21_000 {
        LOW_COUNT
    } else if blob_len < 28_000 {
        260
    } else if blob_len < 33_000 {
        273
    } else {
        COUNT
    }
}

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

pub(super) fn read_params(blob: &[u8]) -> Option<[f64; COUNT]> {
    let mut out = DEFAULTS;
    let trusted = trusted_params(blob.len());
    for (i, o) in out.iter_mut().enumerate().take(trusted) {
        let at = if i < LOW_COUNT {
            LOW_PARAMS + 4 * i
        } else {
            HIGH_PARAMS + 4 * (i - LOW_COUNT)
        };
        let v = f32_at(blob, at)?;
        *o = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
    }
    Some(out)
}

/// Menu entry of a value stored as `index / (count - 1)`: the first divisor (newest build first) that lands
/// on a whole index; `false` when none does and the nearest entry of the first divisor is used.
pub(super) fn menu_index(v: f64, divisors: &[f64], len: usize) -> (usize, bool) {
    for &d in divisors {
        let x = v * d;
        if (x - js_round(x)).abs() < 0.01 && (js_round(x) as usize) < len {
            return (js_round(x) as usize, true);
        }
    }
    let first = divisors.first().copied().unwrap_or(1.0);
    ((jclamp(js_round(v * first), 0.0, (len - 1) as f64)) as usize, false)
}

/// Filter menu in stored order (96 entries; older builds hold the first 90 or 89) -> our filter type and
/// what differs (empty when the type is the same).
pub(super) const FILTER_MENU: [(u8, &str); 96] = [
    (20, ""),
    (0, ""),
    (21, ""),
    (1, ""),
    (22, ""),
    (2, ""),
    (23, ""),
    (3, ""),
    (24, ""),
    (4, ""),
    (25, ""),
    (12, ""),
    (5, ""),
    (13, ""),
    (7, ""),
    (27, ""),
    (6, ""),
    (26, ""),
    (28, "6 dB slopes played at 12 dB"),
    (28, ""),
    (29, ""),
    (30, ""),
    (31, ""),
    (32, ""),
    (33, ""),
    (34, ""),
    (35, ""),
    (36, ""),
    (37, ""),
    (38, ""),
    (39, ""),
    (15, ""),
    (15, "24 dB slopes played at 12 dB"),
    (40, ""),
    (40, "24 dB slopes played at 12 dB"),
    (41, ""),
    (41, "24 dB slopes played at 12 dB"),
    (42, ""),
    (42, "24 dB slopes played at 12 dB"),
    (8, ""),
    (9, ""),
    (43, ""),
    (43, "negative feedback has no equivalent"),
    (46, ""),
    (46, "negative feedback has no equivalent"),
    (49, ""),
    (49, "negative feedback has no equivalent"),
    (44, "no unfiltered flanger here; the low-pass one is used"),
    (44, "no unfiltered flanger here; the low-pass one is used"),
    (44, ""),
    (44, "negative feedback has no equivalent"),
    (47, ""),
    (47, "negative feedback has no equivalent"),
    (50, ""),
    (50, "negative feedback has no equivalent"),
    (10, "stage count and feedback sign of the phaser differ"),
    (10, "stage count and feedback sign of the phaser differ"),
    (10, "stage count and feedback sign of the phaser differ"),
    (10, "stage count and feedback sign of the phaser differ"),
    (10, "stage count and feedback sign of the phaser differ"),
    (10, "stage count and feedback sign of the phaser differ"),
    (10, "stage count and feedback sign of the phaser differ"),
    (10, "stage count and feedback sign of the phaser differ"),
    (45, ""),
    (45, "negative feedback has no equivalent"),
    (48, ""),
    (48, "negative feedback has no equivalent"),
    (51, "band phaser differs"),
    (51, "band phaser differs"),
    (51, "feedback phaser played by our band phaser"),
    (51, "feedback phaser played by our band phaser"),
    (52, ""),
    (53, ""),
    (54, ""),
    (55, ""),
    (56, ""),
    (86, ""),
    (57, ""),
    (17, ""),
    (58, ""),
    (59, ""),
    (60, ""),
    (61, ""),
    (62, ""),
    (63, ""),
    (64, ""),
    (84, ""),
    (65, ""),
    (66, ""),
    (67, ""),
    (68, ""),
    (69, ""),
    (70, ""),
    (71, ""),
    (85, ""),
    (72, ""),
];
const FILTER_DIVISORS: [f64; 3] = [95.0, 89.0, 88.0];

/// Stored filter type -> (our type, menu index, note when not the same type).
pub(super) fn filter_type(v: f64) -> (u8, usize, Option<String>) {
    let (i, whole) = menu_index(v, &FILTER_DIVISORS, FILTER_MENU.len());
    let (ours, diff) = FILTER_MENU[i];
    let mut notes: Vec<String> = Vec::new();
    if !whole {
        notes.push(format!(
            "stored value {} lies between menu entries; nearest used",
            js_num3(v)
        ));
    }
    if !diff.is_empty() {
        notes.push(format!("menu entry #{}: {}", i, diff));
    }
    (ours, i, (!notes.is_empty()).then(|| notes.join("; ")))
}

/// Warp menu in stored order (24 entries) -> our warp mode, or why it has none.
pub(super) const WARP_MENU: [(u8, &str); 24] = [
    (0, ""),
    (1, ""),
    (1, "half-window sync played as plain sync"),
    (1, "window sync played as plain sync"),
    (2, ""),
    (3, ""),
    (4, ""),
    (5, ""),
    (6, ""),
    (7, ""),
    (16, ""),
    (8, ""),
    (9, ""),
    (0, "-remap 1: the drawn remap curve is not decoded"),
    (0, "-remap 2: the drawn remap curve is not decoded"),
    (0, "-remap 3: the drawn remap curve is not decoded"),
    (0, "-remap 4: the drawn remap curve is not decoded"),
    (10, ""),
    (11, ""),
    (13, ""),
    (14, ""),
    (0, "-FM from the noise oscillator has no equivalent"),
    (0, "-FM from the sub oscillator has no equivalent"),
    (0, ""),
];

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
    "kTapeSat",
];
const SUB_SHAPES: [&str; 5] = ["kSine", "kRoundRect", "kSaw", "kSquare", "kPulse"];
const UNISON_STACKS: [&str; 9] = [
    "kNone",
    "kOctave1",
    "kOctave2",
    "kOctave3",
    "kOctaveFifth1",
    "kOctaveFifth2",
    "kOctaveFifth3",
    "kCenter12",
    "kCenter24",
];
const DETUNE_MODES: [&str; 5] = [
    "kDetuneLinear",
    "kDetuneSuper",
    "kDetuneExp",
    "kDetuneInv",
    "kDetuneRandom",
];
const FACTORY_TABLE_DIRS: [&str; 5] = ["analog", "digital", "spectral", "vowel", "misc"];

// ---------- knob laws (fitted to the plugin's own read-outs over all 229 knob steps) ----------

pub(super) fn env_seconds(v: f64) -> f64 {
    32.0 * fm::pow(v, 5.0)
}

pub(super) fn portamento_seconds(v: f64) -> f64 {
    8.0 * fm::pow(v, 5.0)
}

/// Main level knob -> our master gain.
pub(super) fn master_gain(v: f64) -> f64 {
    v * v
}

pub(super) fn lfo_hz(v: f64) -> f64 {
    100.0 * fm::pow(v, 4.0)
}

/// Chorus, flanger and phaser rate in Hz mode.
pub(super) fn fx_rate_hz(v: f64) -> f64 {
    20.0 * fm::pow(v, 4.0)
}

pub(super) fn log_hz(v: f64, lo: f64, hi: f64) -> f64 {
    lo * fm::pow(hi / lo, jclamp(v, 0.0, 1.0))
}

pub(super) fn chorus_delay_ms(v: f64) -> f64 {
    20.0 * v * v
}

pub(super) fn chorus_depth_ms(v: f64) -> f64 {
    26.0 * v * v
}

pub(super) fn delay_ms(v: f64) -> f64 {
    1.0 + 500.0 * fm::pow(v, 4.0)
}

pub(super) fn comp_threshold_db(v: f64) -> f64 {
    if v >= 1.0 {
        -120.0
    } else {
        (60.0 * fm::log10(1.0 - v)).max(-120.0)
    }
}

/// 1 + 2v up to 2:1, then 1 / (1 - v); the read-out shows coarse labels above 10:1.
pub(super) fn comp_ratio(v: f64) -> f64 {
    if v <= 0.5 {
        1.0 + 2.0 * v
    } else if v >= 1.0 {
        f64::INFINITY
    } else {
        1.0 / (1.0 - v)
    }
}

pub(super) fn comp_attack_ms(v: f64) -> f64 {
    (0.1 + 1000.0 * v * v).min(1000.0)
}

pub(super) fn comp_release_ms(v: f64) -> f64 {
    0.1 + 999.0 * v * v
}

pub(super) fn comp_gain_db(v: f64) -> f64 {
    20.0 * fm::log10(1.0 + 31.0 * v * v)
}

/// Effect output trims: 40 log10(2v) dB, 0.5 = 0 dB.
pub(super) fn fx_level_db(v: f64) -> f64 {
    if v > 0.0 {
        40.0 * fm::log10(2.0 * v)
    } else {
        f64::NEG_INFINITY
    }
}

/// BPM rate knob of the LFOs (229 steps): first step of each division, slowest first.
const LFO_BPM_STEPS: [usize; 15] = [0, 14, 30, 47, 63, 79, 95, 112, 128, 144, 161, 177, 193, 209, 226];
const LFO_BPM_NAMES: [&str; 15] = [
    "32 bars", "16 bars", "8 bars", "4 bars", "2 bars", "1 bar", "1/2", "1/4", "1/8", "1/16", "1/32", "1/64", "1/128",
    "1/256", "fast",
];
/// Those divisions -> our sync division (`modulation::SYNC_BEATS`); `None`: no such division here.
const LFO_BPM_OURS: [Option<u8>; 15] = [
    Some(13),
    Some(12),
    Some(10),
    Some(0),
    Some(1),
    Some(2),
    Some(3),
    Some(4),
    Some(5),
    Some(7),
    Some(9),
    Some(11),
    Some(14),
    None,
    None,
];
const OUR_FASTEST_DIVISION: u8 = 14;

/// LFO knob in BPM mode -> (our division, note when not exact).
pub(super) fn lfo_division(v: f64) -> (u8, Option<String>) {
    let x = v * 228.0;
    let step = jclamp(js_round(x), 0.0, 228.0) as usize;
    let d = LFO_BPM_STEPS.iter().rposition(|&s| s <= step).unwrap_or(0);
    let mut notes: Vec<String> = Vec::new();
    if (x - js_round(x)).abs() > 0.01 {
        notes.push("rate between knob steps; nearest step used".into());
    }
    let ours = match LFO_BPM_OURS[d] {
        Some(o) => o,
        None => {
            notes.push(format!("division {} has no equivalent; 1/128 used", LFO_BPM_NAMES[d]));
            OUR_FASTEST_DIVISION
        }
    };
    (ours, (!notes.is_empty()).then(|| notes.join("; ")))
}

/// Synced delay time knob (229 steps): first step and length in beats of each division (0 = "fast").
const DELAY_SYNC_STEPS: [(usize, f64); 12] = [
    (0, 0.0),
    (11, 1.0 / 64.0),
    (32, 1.0 / 32.0),
    (52, 1.0 / 16.0),
    (73, 0.125),
    (94, 0.25),
    (115, 0.5),
    (135, 1.0),
    (156, 2.0),
    (177, 4.0),
    (197, 8.0),
    (218, 16.0),
];
/// Synced delay knob -> (our division, exact).
pub(super) fn delay_division(v: f64) -> (usize, bool) {
    let step = jclamp(js_round(v * 228.0), 0.0, 228.0) as usize;
    let beats = DELAY_SYNC_STEPS.iter().rev().find(|s| s.0 <= step).map_or(0.0, |s| s.1);
    if beats <= 0.0 {
        return (0, false);
    }
    nearest_beats(beats)
}

/// Synced rate knob of chorus, flanger and phaser (229 steps): first step and cycle length in beats of each
/// entry (0 = off); plain, dotted and triplet divisions interleave.
const FX_SYNC_STEPS: [(usize, f64); 31] = [
    (0, 0.0),
    (4, 96.0),
    (12, 256.0 / 3.0),
    (19, 64.0),
    (27, 48.0),
    (35, 128.0 / 3.0),
    (42, 32.0),
    (50, 24.0),
    (57, 64.0 / 3.0),
    (65, 16.0),
    (73, 12.0),
    (80, 32.0 / 3.0),
    (88, 8.0),
    (95, 6.0),
    (103, 16.0 / 3.0),
    (111, 4.0),
    (118, 3.0),
    (126, 8.0 / 3.0),
    (133, 2.0),
    (141, 1.5),
    (149, 4.0 / 3.0),
    (156, 1.0),
    (164, 0.75),
    (171, 2.0 / 3.0),
    (179, 0.5),
    (187, 0.375),
    (194, 1.0 / 3.0),
    (202, 0.25),
    (209, 0.1875),
    (217, 1.0 / 6.0),
    (225, 0.125),
];
/// Synced rate knob -> (our division, cycle in beats, exact).
pub(super) fn fx_sync_division(v: f64) -> (usize, f64, bool) {
    let step = jclamp(js_round(v * 228.0), 0.0, 228.0) as usize;
    let beats = FX_SYNC_STEPS.iter().rev().find(|s| s.0 <= step).map_or(0.0, |s| s.1);
    if beats <= 0.0 {
        return (SYNC_BEATS.len() - 1, beats, false);
    }
    let (d, exact) = nearest_beats(beats);
    (d, beats, exact)
}

/// Nearest division of the rack's shared tempo table (`fx::sync::SYNC_BEATS`) to `beats`.
fn nearest_beats(beats: f64) -> (usize, bool) {
    let mut best = (0, f64::INFINITY);
    for (i, &b) in SYNC_BEATS.iter().enumerate() {
        let e = (fm::log2(b as f64) - fm::log2(beats)).abs();
        if e < best.1 {
            best = (i, e);
        }
    }
    (best.0, best.1 < 1e-6)
}

// ---------- matrix ----------

/// Matrix source ids -> source ids of the newer format (the engine's `matrix::import_source` table), with
/// labels. 17 and 18 are the chaos generators, which have no equivalent here.
pub(super) const SOURCES: [(u16, u32, &str); 31] = [
    (1, 1, "mod wheel"),
    (2, 2, "ENV 1"),
    (3, 3, "ENV 2"),
    (4, 4, "ENV 3"),
    (5, 6, "LFO 1"),
    (6, 7, "LFO 2"),
    (7, 8, "LFO 3"),
    (8, 9, "LFO 4"),
    (9, 10, "LFO 5"),
    (10, 11, "LFO 6"),
    (11, 12, "LFO 7"),
    (12, 13, "LFO 8"),
    (13, 16, "velocity"),
    (14, 17, "note"),
    (15, 18, "aftertouch"),
    (16, 19, "poly aftertouch"),
    (19, 20, "noise"),
    (20, 21, "note-on random 1"),
    (21, 22, "note-on random 2"),
    (22, 23, "note-on alternate 1"),
    (23, 24, "note-on alternate 2"),
    (24, 25, "macro 1"),
    (25, 26, "macro 2"),
    (26, 27, "macro 3"),
    (27, 28, "macro 4"),
    (28, 33, "pitch bend"),
    (29, 34, "MPE X"),
    (30, 35, "MPE Y"),
    (31, 36, "MPE Z"),
    (32, 37, "release velocity"),
    (33, 38, "fixed"),
];
const CHAOS_SOURCES: [u16; 2] = [17, 18];

pub(super) fn source(id: u16) -> Option<(f64, &'static str)> {
    SOURCES
        .iter()
        .find(|s| s.0 == id)
        .map(|s| (bass_synth_dsp::matrix::import_source(s.1) as u8 as f64, s.2))
}

fn lfo_mod_source(l: usize) -> f64 {
    if l < 4 {
        (4 + l) as f64
    } else {
        (15 + (l - 4)) as f64
    }
}

/// Allocates free LFO slots for Chaos 1 (Lorenz) and Chaos 2 (Rossler) when either is used
/// in the matrix or configured away from default. Prefers LFO 9 & 10 (indices 8 & 9), then
/// falls back to unused lower LFO slots.
pub(super) fn allocate_chaos_slots(
    rows: &[Row],
    prm: &[f64; COUNT],
    used_lfos: &[bool; NUM_LFOS],
) -> [Option<usize>; 2] {
    let mut used = *used_lfos;
    let mut slots = [None; 2];
    const PREF_ORDER: [usize; NUM_LFOS] = [8, 9, 7, 6, 5, 4, 3, 2, 1, 0];
    for c in 0..2 {
        let in_matrix = rows
            .iter()
            .any(|r| r.src == CHAOS_SOURCES[c] || r.aux == CHAOS_SOURCES[c]);
        let modified = P_CHAOS[c].iter().any(|&i| (prm[i] - DEFAULTS[i]).abs() > 1e-3);
        if in_matrix || modified {
            if let Some(&l) = PREF_ORDER.iter().find(|&&l| !used[l]) {
                used[l] = true;
                slots[c] = Some(l);
            }
        }
    }
    slots
}

fn detect_used_lfos(rows: &[Row], prm: &[f64; COUNT]) -> [bool; NUM_LFOS] {
    let mut used = [false; NUM_LFOS];
    for l in 0..8 {
        let src_id = (5 + l) as u16;
        let in_matrix = rows.iter().any(|r| r.src == src_id || r.aux == src_id);
        let modified = (prm[P_LFO_RATE[l]] - DEFAULTS[P_LFO_RATE[l]]).abs() > 1e-3
            || (prm[P_LFO_SMOOTH[l]] - DEFAULTS[P_LFO_SMOOTH[l]]).abs() > 1e-3
            || (prm[P_LFO_RISE + l] - DEFAULTS[P_LFO_RISE + l]).abs() > 1e-3
            || (prm[P_LFO_DELAY + l] - DEFAULTS[P_LFO_DELAY + l]).abs() > 1e-3;
        if in_matrix || modified {
            used[l] = true;
        }
    }
    used
}

/// A matrix destination: our id, amount scale, label and what differs (`None`: the same range and law).
pub(super) struct Dest {
    pub id: u32,
    pub scale: f64,
    pub label: String,
    pub note: Option<&'static str>,
}

const LEVEL_LAW: &str = "level law differs";
const TIME_LAW: &str = "envelope time law differs";
const FX_RANGE: &str = "effect parameter range differs";

/// Octaves the reference cutoff spans over those of ours (20..20000 Hz).
fn cutoff_scale() -> f64 {
    fm::log2(22050.0 / 8.1758) / fm::log2(20000.0 / 20.0)
}

/// Host parameter index -> our matrix destination. `None`: nothing here takes modulation of that control.
pub(super) fn dest(i: usize) -> Option<Dest> {
    let d = |id: u32, label: String, note: Option<&'static str>| {
        Some(Dest {
            id,
            scale: 1.0,
            label,
            note,
        })
    };
    for (o, &b) in P_OSC.iter().enumerate() {
        let n = osc_name(o);
        let Some(k) = i.checked_sub(b).filter(|&k| k < 13) else {
            continue;
        };
        return match k {
            O_VOL => d(osc_id(o, 18), format!("{} level", n), Some(LEVEL_LAW)),
            O_PAN => d(osc_id(o, 17), format!("{} pan", n), None),
            O_OCTAVE => d(osc_id(o, 3), format!("{} octave", n), None),
            O_SEMI => d(osc_id(o, 4), format!("{} semitone", n), None),
            O_FINE => d(osc_id(o, 5), format!("{} fine", n), None),
            O_DETUNE => d(osc_id(o, 8), format!("{} detune", n), Some("detune law differs")),
            O_BLEND => d(osc_id(o, 9), format!("{} blend", n), None),
            O_WARP => d(osc_id(o, 14), format!("{} warp", n), None),
            O_COARSE => d(3700 + o as u32, format!("{} coarse pitch", n), None),
            O_POS => d(osc_id(o, 6), format!("{} table position", n), None),
            O_PHASE => d(osc_id(o, 11), format!("{} phase", n), None),
            O_RAND_PHASE => d(osc_id(o, 12), format!("{} phase randomness", n), None),
            _ => d(osc_id(o, 7), format!("{} unison", n), None),
        };
    }
    for (e, &b) in P_ENV.iter().enumerate() {
        if (b..b + 5).contains(&i) {
            let k = i - b;
            let stage = ["attack", "hold", "decay", "sustain", "release"][k];
            let note = (k != 3).then_some(TIME_LAW);
            return d(200 + 10 * e as u32 + k as u32, format!("ENV {} {}", e + 1, stage), note);
        }
    }
    if let Some(l) = P_LFO_RATE.iter().position(|&p| p == i) {
        return d(lfo_param_id(l, 3), format!("LFO {} rate", l + 1), None);
    }
    if let Some(l) = P_LFO_SMOOTH.iter().position(|&p| p == i) {
        return d(lfo_param_id(l, 6), format!("LFO {} smooth", l + 1), None);
    }
    if (P_LFO_RISE..P_LFO_RISE + 8).contains(&i) {
        let l = i - P_LFO_RISE;
        return d(lfo_param_id(l, 9), format!("LFO {} rise", l + 1), None);
    }
    if (P_LFO_DELAY..P_LFO_DELAY + 8).contains(&i) {
        let l = i - P_LFO_DELAY;
        return d(lfo_param_id(l, 8), format!("LFO {} delay", l + 1), None);
    }
    if (P_MACRO..P_MACRO + 4).contains(&i) {
        return d(10 + (i - P_MACRO) as u32, format!("MACRO {}", i - P_MACRO + 1), None);
    }
    if (P_FX_LEVEL..P_FX_LEVEL + 10).contains(&i) {
        let m = FX_LEVEL_MODULES[i - P_FX_LEVEL]?;
        return d(2016 + m, format!("{} level", FX_NAMES[i - P_FX_LEVEL]), Some(FX_RANGE));
    }
    let (id, label, note): (u32, &str, Option<&'static str>) = match i {
        P_NOISE_LEVEL => (172, "NOISE level", Some(LEVEL_LAW)),
        P_NOISE_PITCH => (173, "NOISE pitch", Some("noise pitch law differs")),
        P_NOISE_PAN => (177, "NOISE pan", None),
        P_SUB_LEVEL => (163, "SUB level", Some(LEVEL_LAW)),
        P_SUB_PAN => (164, "SUB pan", None),
        45 => {
            return Some(Dest {
                id: 182,
                scale: cutoff_scale(),
                label: "FILTER cutoff".into(),
                note: None,
            })
        }
        46 => (183, "FILTER resonance", None),
        47 => (184, "FILTER drive", None),
        48 => (185, "FILTER var", None),
        49 => (186, "FILTER mix", None),
        50 => (188, "FILTER stereo (as pan)", Some("stereo spread played as pan")),
        P_PORTA => (3, "portamento", Some("glide law differs")),
        P_PORTA_CURVE => (1803, "portamento curve", None),
        81 => (1459, "Reverb mix", None),
        82 => (1456, "Reverb size", None),
        83 => (2114, "Reverb decay", Some(FX_RANGE)),
        84 => (2110, "Reverb low cut", Some(FX_RANGE)),
        86 => (2111, "Reverb high cut", Some(FX_RANGE)),
        88 => (1472, "EQ low freq", Some(FX_RANGE)),
        89 => (1477, "EQ high freq", Some(FX_RANGE)),
        90 => (2117, "EQ low Q", Some(FX_RANGE)),
        91 => (2119, "EQ high Q", Some(FX_RANGE)),
        92 => (1471, "EQ low gain", Some(FX_RANGE)),
        93 => (1476, "EQ high gain", Some(FX_RANGE)),
        96 => (273, "Distortion mix", None),
        97 => (272, "Distortion drive", None),
        98 => (2071, "Distortion filter type", None),
        100 => {
            return Some(Dest {
                id: 2072,
                scale: fm::log2(13290.0 / 8.1758) / fm::log2(20000.0 / 20.0),
                label: "Distortion filter freq".into(),
                note: None,
            })
        }
        101 => (2073, "Distortion filter Q", Some(FX_RANGE)),
        103 => (1449, "Flanger mix", None),
        105 => (1446, "Flanger rate", Some(FX_RANGE)),
        106 => (1447, "Flanger depth", None),
        107 => (1448, "Flanger feedback", None),
        108 => (2104, "Flanger stereo", None),
        109 => (1454, "Phaser mix", None),
        111 => (1451, "Phaser rate", Some(FX_RANGE)),
        112 => (1452, "Phaser depth", None),
        113 => (2107, "Phaser freq", Some(FX_RANGE)),
        114 => (1453, "Phaser feedback", None),
        115 => (2108, "Phaser stereo", None),
        116 => (1443, "Chorus mix", None),
        118 => (1441, "Chorus rate", Some(FX_RANGE)),
        119 => (2098, "Chorus delay 1", Some(FX_RANGE)),
        120 => (2099, "Chorus delay 2", Some(FX_RANGE)),
        121 => (1442, "Chorus depth", Some(FX_RANGE)),
        122 => (2100, "Chorus feedback", None),
        123 => (2101, "Chorus filter", Some(FX_RANGE)),
        124 => (286, "Delay mix", None),
        125 => (2094, "Delay filter freq", Some(FX_RANGE)),
        126 => (2095, "Delay filter width", Some(FX_RANGE)),
        129 => (284, "Delay time L", Some(FX_RANGE)),
        130 => (2090, "Delay time R", Some(FX_RANGE)),
        132 => (285, "Delay feedback", None),
        133 => (2088, "Delay offset L", Some(FX_RANGE)),
        134 => (2089, "Delay offset R", Some(FX_RANGE)),
        135 => (1461, "Compressor threshold", Some(FX_RANGE)),
        136 => (1462, "Compressor ratio", Some(FX_RANGE)),
        137 => (1463, "Compressor attack", Some(FX_RANGE)),
        138 => (1464, "Compressor release", Some(FX_RANGE)),
        139 => (1465, "Compressor gain", Some(FX_RANGE)),
        141 => (2132, "FX filter mix", None),
        143 => {
            return Some(Dest {
                id: 2127,
                scale: cutoff_scale(),
                label: "FX filter cutoff".into(),
                note: None,
            })
        }
        144 => (2128, "FX filter resonance", None),
        145 => (2129, "FX filter drive", None),
        146 => (2130, "FX filter var", None),
        147 => (276, "Hyper mix", None),
        148 => (2076, "Hyper rate", None),
        149 => (277, "Hyper detune", None),
        152 => (278, "Dimension size", None),
        153 => (279, "Dimension mix", None),
        P_COMP_WET => (2062, "Compressor mix", None),
        _ => return None,
    };
    d(id, label.to_string(), note)
}

/// How the reference knob of an effect destination maps to our units, for matrix amounts.
#[derive(Clone, Copy)]
pub(super) enum Law {
    /// The same 0..1 range and law as ours.
    Same,
    /// Linear from `lo` to `hi` in our units (destinations we modulate linearly).
    Lin(f64, f64),
    /// Exponential from `lo` to `hi` in our units (destinations we modulate in ratios).
    Exp(f64, f64),
    /// Any other curve, in our units.
    Curve(fn(f64) -> f64),
    /// No public source gives the knob law.
    Unknown,
}

fn reverb_decay_s(v: f64) -> f64 {
    0.8 + 11.2 * v
}

fn chorus_sweep(v: f64) -> f64 {
    chorus_depth_ms(v) / 6.0
}

fn comp_ratio_ours(v: f64) -> f64 {
    comp_ratio(v).min(20.0)
}

/// Knob law of the effect parameters the matrix can reach (`None`: not an effect destination).
pub(super) fn fx_law(i: usize) -> Option<Law> {
    use Law::*;
    Some(match i {
        81 | 82 | 96 | 97 | 98 | 103 | 106 | 108 | 109 | 112 | 115 | 116 | 124 | 132 | 141 | 144 | 145 | 146 | 147
        | 148 | 149 | 152 | 153 | P_COMP_WET => Same,
        83 => Curve(reverb_decay_s),
        84 | 86 | 90 | 91 | 101 | 126 => Unknown,
        88 | 89 => Exp(21.535, 20000.0),
        92 | 93 => Lin(-24.0, 24.0),
        100 => Exp(8.1758, 13290.0),
        105 | 111 | 118 => Curve(fx_rate_hz),
        107 | 114 => Lin(0.0, 1.0),
        113 => Exp(20.0, 18000.0),
        119 | 120 => Curve(chorus_delay_ms),
        121 => Curve(chorus_sweep),
        122 => Lin(0.0, 0.95),
        123 => Exp(50.0, 20000.0),
        125 => Exp(40.0, 18000.0),
        129 | 130 => Curve(delay_ms),
        133 | 134 => Lin(0.5, 1.5),
        135 => Curve(comp_threshold_db),
        136 => Curve(comp_ratio_ours),
        137 => Curve(comp_attack_ms),
        138 => Curve(comp_release_ms),
        139 => Curve(comp_gain_db),
        143 => Exp(8.1758, 22050.0),
        289..=298 => Curve(fx_level_db),
        _ => return None,
    })
}

/// Our amount for a reference row of `amount` (full knob = 1) on effect param `id` whose stored knob is
/// `base`: the same swing in real units, and what still differs.
pub(super) fn fx_amount(id: u32, law: Law, base: f64, amount: f64) -> (f64, Option<&'static str>) {
    let Some(spec) = bass_synth_dsp::fx::fx_mod_spec(id) else {
        return (amount, Some(FX_RANGE));
    };
    let (lo, hi, span) = (spec.min as f64, spec.max as f64, spec.span as f64);
    let swing = |a: f64, b: f64| {
        let (a, b) = (jclamp(a, lo, hi), jclamp(b, lo, hi));
        if spec.log {
            fm::ln(b.max(1e-9) / a.max(1e-9))
        } else {
            b - a
        }
    };
    match law {
        Law::Same => (amount, None),
        Law::Lin(a, b) if !spec.log => (amount * (b - a) / span, None),
        Law::Exp(a, b) if spec.log => (amount * fm::ln(b / a) / span, None),
        Law::Lin(a, b) | Law::Exp(a, b) => {
            let at = |v: f64| match law {
                Law::Exp(..) => a * fm::pow(b / a, jclamp(v, 0.0, 1.0)),
                _ => a + (b - a) * jclamp(v, 0.0, 1.0),
            };
            (
                swing(at(base), at(base + amount)) / span,
                Some("knob curve differs between the ends; the full swing is matched from the stored value"),
            )
        }
        Law::Curve(f) => (
            swing(f(jclamp(base, 0.0, 1.0)), f(jclamp(base + amount, 0.0, 1.0))) / span,
            Some("knob curve differs between the ends; the full swing is matched from the stored value"),
        ),
        Law::Unknown => (
            amount,
            Some("the reference's knob law for this effect parameter is not published"),
        ),
    }
}

pub(super) struct Row {
    pub slot: usize,
    pub src: u16,
    pub aux: u16,
    pub dest: u16,
    pub amount: f64,
    pub out: f64,
    pub bipolar: bool,
}

fn record_ok(blob: &[u8], base: usize) -> bool {
    let amount = f32_at(blob, base + 4).unwrap_or(f64::NAN);
    base + MTX_RECORD <= blob.len()
        && (-8.0..=8.0).contains(&amount)
        && u16_at(blob, base + 0x14) <= 64
        && u16_at(blob, base + 0x16) <= 64
        && u16_at(blob, base + 0x1a) < 1024
}

/// Record of a matrix slot: slots 1-16 sit at fixed offsets, 17-32 move with the build and are found by
/// their `80 <slot> ff` marker.
fn record_of(blob: &[u8], s: usize) -> Option<usize> {
    let marker = [0x80, s as u8, 0xff];
    if s < 16 {
        let base = MTX_RECORD * s;
        return (blob.get(base + MTX_MARKER..base + MTX_MARKER + 3) == Some(&marker[..]) && record_ok(blob, base))
            .then_some(base);
    }
    let from = HIGH_PARAMS;
    let hay = blob.get(from..)?;
    hay.windows(3)
        .enumerate()
        .filter(|(_, w)| *w == &marker[..])
        .map(|(p, _)| from + p)
        .filter_map(|p| p.checked_sub(MTX_MARKER))
        .find(|&base| record_ok(blob, base))
}

pub(super) fn read_matrix(blob: &[u8], prm: &[f64; COUNT]) -> Vec<Row> {
    let trusted = trusted_params(blob.len());
    let mut rows = Vec::new();
    for s in 0..32 {
        let Some(base) = record_of(blob, s) else { continue };
        let src = u16_at(blob, base + 0x14);
        if src == 0 {
            continue;
        }
        let p = if s < 16 {
            P_MTX[0] + 2 * s
        } else {
            P_MTX[1] + 2 * (s - 16)
        };
        let (amount, out) = if p + 1 < trusted {
            (prm[p] * 2.0 - 1.0, prm[p + 1])
        } else {
            (
                f32_at(blob, base + 4).unwrap_or(0.0),
                f32_at(blob, base + 8).unwrap_or(1.0),
            )
        };
        let fin = |v: f64, d: f64| if v.is_finite() { v } else { d };
        rows.push(Row {
            slot: s,
            src,
            aux: u16_at(blob, base + 0x16),
            dest: u16_at(blob, base + 0x1a),
            amount: jclamp(fin(amount, 0.0), -1.0, 1.0),
            out: jclamp(fin(out, 1.0), 0.0, 1.0),
            bipolar: blob.get(base + 0x0c) == Some(&1),
        });
    }
    rows
}

// ---------- switches outside the host parameters ----------

#[derive(Clone, Copy)]
pub(super) struct LfoFlags {
    pub hz: bool,
    pub dotted: bool,
    pub triplet: bool,
    /// 0 free running, 1 retrigger, 2 envelope (one shot)
    pub mode: u8,
}

const LFO_DEFAULT: LfoFlags = LfoFlags {
    hz: false,
    dotted: false,
    triplet: false,
    mode: 0,
};

fn flags_from(f: [u8; 6]) -> Option<LfoFlags> {
    if f.iter().any(|&x| x > 1) {
        return None;
    }
    Some(LfoFlags {
        hz: f[1] == 1,
        dotted: f[2] == 1,
        triplet: f[3] == 1,
        mode: match (f[4], f[5]) {
            (1, 1) => 2,
            (1, _) => 1,
            _ => 0,
        },
    })
}

/// LFO switches (anchor, Hz, dotted, triplet, on, envelope) of LFO 1-8; `None` where the file has none.
pub(super) fn lfo_flags(blob: &[u8]) -> [Option<LfoFlags>; 8] {
    let mut out = [None; 8];
    let new_layout = blob.len() >= NEW_LFO_BASE + 8 * NEW_LFO_STRIDE
        && blob
            .get(CLASSIC_SHAPES..CLASSIC_SHAPES + 1024)
            .is_some_and(|r| r.iter().all(|&b| b == 0));
    for (l, o) in out.iter_mut().enumerate() {
        let mut f = [0u8; 6];
        let ok = if new_layout {
            let at = NEW_LFO_BASE + NEW_LFO_STRIDE * l + NEW_LFO_FLAGS;
            match blob.get(at..at + 6) {
                Some(s) => {
                    f.copy_from_slice(s);
                    true
                }
                None => false,
            }
        } else {
            let rec = LFO_RECORDS[l / 4] + LFO_FLAGS;
            (0..6).all(|k| match blob.get(rec + 4 * k + l % 4) {
                Some(&b) => {
                    f[k] = b;
                    true
                }
                None => false,
            })
        };
        if ok {
            *o = flags_from(f);
        }
    }
    out
}

/// Voicing, unison, noise, filter and reverb switches (not host parameters), found by their invariants.
pub(super) struct Switches {
    pub a4_hz: f64,
    pub detune_mode: [usize; 2],
    pub mono: bool,
    pub legato: bool,
    pub porta_always: bool,
    pub porta_scaled: bool,
    pub noise_one_shot: bool,
    pub noise_pitch_track: bool,
    pub voices: f64,
    pub filter_keytrack: bool,
    pub unison_range: [f64; 2],
    pub chorus_mono: bool,
    pub reverb_hall: bool,
}

pub(super) fn switches(blob: &[u8]) -> Option<Switches> {
    let f = |o: usize| f32_at(blob, o).unwrap_or(f64::NAN);
    let base = SETTINGS_BASES.iter().copied().find(|&b| {
        let poly = f(b + 0x2c);
        let score = [
            (f(b) - 0.5).abs() < 1e-5,
            (f(b + 0x20) - 0.5).abs() < 1e-5,
            (f(b + 0x30) - 1.0).abs() < 1e-5,
            poly > 0.0 && poly <= 1.0 && (poly * 31.0 - js_round(poly * 31.0)).abs() < 1e-3,
        ];
        b + 0x64 <= blob.len() && score.iter().filter(|&&x| x).count() >= 3
    })?;
    let on = |o: usize| f(base + o) > 0.5;
    let idx = |o: usize| jclamp(js_round(f(base + o) * 4.0), 0.0, 4.0) as usize;
    let st = |o: usize| jclamp(48.0 * f(base + o), 0.0, 48.0);
    Some(Switches {
        a4_hz: 430.0 + 20.0 * jclamp(f(base), 0.0, 1.0),
        detune_mode: [idx(0x08), idx(0x0c)],
        mono: on(0x10),
        legato: on(0x14),
        porta_always: on(0x18),
        porta_scaled: on(0x1c),
        noise_one_shot: on(0x24),
        noise_pitch_track: on(0x28),
        voices: jclamp(js_round(f(base + 0x2c) * 31.0) + 1.0, 1.0, 32.0),
        filter_keytrack: on(0x34),
        unison_range: [st(0x38), st(0x3c)],
        chorus_mono: on(0x48),
        reverb_hall: on(0x5c),
    })
}

fn f64s(b: &[u8], o: usize, count: usize) -> Option<Vec<f64>> {
    let s = b.get(o..o + 8 * count)?;
    Some(
        s.chunks_exact(8)
            .map(|c| f64::from_le_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]]))
            .collect(),
    )
}

/// Drawn LFO shapes (x, y from the top, tension 0.5 = straight) of LFO 1-8. Classic files keep four LFOs
/// per block (tension, x and y arrays of 65 doubles, point counts in the switch record); current builds keep
/// one block per LFO with arrays of 480.
pub(super) fn lfo_shapes(blob: &[u8]) -> [Option<Curve>; 8] {
    let mut out: [Option<Curve>; 8] = Default::default();
    let classic = blob
        .get(CLASSIC_SHAPES..CLASSIC_SHAPES + 1024)
        .is_some_and(|r| r.iter().any(|&b| b != 0));
    let new_layout = !classic && blob.len() >= NEW_LFO_BASE + 8 * NEW_LFO_STRIDE;
    for (l, o) in out.iter_mut().enumerate() {
        let (c, x, y, count) = if new_layout {
            let base = NEW_LFO_BASE + NEW_LFO_STRIDE * l;
            let count = i32_at(blob, base + NEW_LFO_FLAGS + 8);
            (
                f64s(blob, base + 8, 480),
                f64s(blob, base + 0xf08, 480),
                f64s(blob, base + 0x1e08, 480),
                count,
            )
        } else if classic {
            let block = [CLASSIC_SHAPES, 0x1b70][l / 4];
            let arr = |k: usize| f64s(blob, block + 520 * (4 * k + l % 4), 65);
            let count = blob.get(LFO_RECORDS[l / 4] + l % 4).map_or(-1, |&b| b as i32);
            (arr(0), arr(1), arr(2), count)
        } else {
            continue;
        };
        let (Some(c), Some(x), Some(y)) = (c, x, y) else {
            continue;
        };
        let end = x.iter().position(|&v| v >= 1.0 - 1e-9).map_or(x.len(), |p| p + 1);
        let len = if count >= 2 && (count as usize) <= x.len() {
            count as usize
        } else {
            end
        };
        let ok = len >= 2
            && x[..len]
                .iter()
                .chain(&y[..len])
                .all(|v| v.is_finite() && (-0.001..=1.001).contains(v))
            && x[..len].windows(2).all(|w| w[1] >= w[0] - 1e-9);
        if ok {
            *o = Some(Curve {
                x: x[..len].to_vec(),
                y: y[..len].to_vec(),
                c: Some(c[..len].to_vec()),
            });
        }
    }
    out
}

// ---------- tables ----------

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

// ---------- tree building ----------

fn pct(v: f64) -> f64 {
    v * 100.0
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

fn osc_name(o: usize) -> &'static str {
    if o == 1 {
        "OSC B"
    } else {
        "OSC A"
    }
}

/// Notes and values the tree cannot carry. `counted` controls are written here and counted as mapped.
#[derive(Default)]
struct Notes {
    approx: Vec<(String, String)>,
    drop: Vec<(String, String)>,
    counted: usize,
    pos: [Option<f64>; 2],
    ids: Vec<(u32, f64)>,
}

impl Notes {
    /// A control the tree already counted.
    fn approx(&mut self, label: &str, note: impl Into<String>) {
        self.approx.push((label.into(), note.into()));
    }

    fn drop(&mut self, label: &str, note: impl Into<String>) {
        self.drop.push((label.into(), note.into()));
    }

    /// A control written straight to our id: exact, or approximated with a note.
    fn put(&mut self, id: u32, v: f64, label: &str, note: Option<String>) {
        self.ids.push((id, v));
        self.counted += 1;
        if let Some(note) = note {
            self.approx.push((label.into(), note));
        }
    }

    /// Our value clamped to our range, with a note when it had to be.
    fn put_range(&mut self, id: u32, v: f64, lo: f64, hi: f64, label: &str, what: &str) {
        let c = jclamp(v, lo, hi);
        let note = ((v - c).abs() > 1e-9).then(|| {
            format!(
                "{} {} clamped to {}..{}",
                what,
                js_num(js_round(v * 1000.0) / 1000.0),
                js_num(lo),
                js_num(hi)
            )
        });
        self.put(id, c, label, note);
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
                "OSC A/B",
                format!(
                    "both embedded tables arrive as one run of {} frames and no known field says where A's ends; \
                     split at frame {} where neighbouring frames differ most",
                    frames, counts[0]
                ),
            );
        }
    } else if embedded[0] {
        counts[0] = frames;
    } else if embedded[1] {
        counts[1] = frames;
    }
    let sw = switches(blob);
    let mut at = 0;
    for (o, &b) in P_OSC.iter().enumerate() {
        let v = |k: usize| prm[b + k];
        let name = osc_name(o);
        let mut pp = alloc::vec![
            ("kParamEnable", n(prm[P_OSC_ON + o])),
            ("kParamVolume", n(v(O_VOL))),
            ("kParamPan", n((v(O_PAN) - 0.5) * 200.0)),
            ("kParamOctave", n(js_round((v(O_OCTAVE) - 0.5) * 8.0))),
            ("kParamPitch", n(js_round((v(O_SEMI) - 0.5) * 24.0))),
            ("kParamCoarsePit", n((v(O_COARSE) - 0.5) * 128.0)),
            ("kParamFine", n((v(O_FINE) - 0.5) * 200.0)),
            ("kParamUnison", n(js_round(v(O_UNISON) * 16.0).max(1.0))),
            ("kParamDetune", n(v(O_DETUNE) * v(O_DETUNE))),
            ("kParamDetuneWid", n(pct(v(O_BLEND)))),
            ("kParamUnisonStereo", n(pct(prm[P_UNI_WIDTH + o]))),
            ("kParamUnisonWarp", n((prm[P_UNI_WARP + o] - 0.5) * 200.0)),
        ];
        let (stack, whole) = menu_index(prm[P_UNI_STACK + o], &[8.0], UNISON_STACKS.len());
        pp.push(("kParamUnisonStack", s(UNISON_STACKS[stack])));
        if !whole {
            notes.approx(
                &format!("{} · UnisonStack", name),
                "stored value between menu entries; nearest used",
            );
        }
        if let Some(sw) = &sw {
            pp.push(("kParamDetuneMode", s(DETUNE_MODES[sw.detune_mode[o]])));
            notes.put(
                2502 + 20 * o as u32,
                sw.unison_range[o],
                &format!("{} · Unison range", name),
                None,
            );
        }
        if prm[P_PITCH_TRACK + o] < 0.5 {
            notes.drop(
                &format!("{} · Pitch track", name),
                "keyboard tracking off has no equivalent for wavetable oscillators",
            );
        }
        let mut wt = obj(&[
            ("kParamRandomPhase", n(pct(v(O_RAND_PHASE)))),
            ("kParamInitialPhase", n(v(O_PHASE) * 360.0)),
            ("kParamUnisonWTPos", n((prm[P_UNI_POS + o] - 0.5) * 200.0)),
            ("kParamWarp", n(v(O_WARP))),
        ]);
        let mut sub = Map::new();
        let cnt = counts[o];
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
                        &format!("{} · TablePos", name),
                        "position kept as a fraction of our 16-frame table",
                    );
                }
                wt.insert("kParamTablePos", n(1.0));
                notes.pos[o] = Some(v(O_POS));
            }
        }
        sub.insert("plainParams", Value::Map(wt));
        let (wi, whole) = menu_index(prm[P_WARP_MODE + o], &[23.0], WARP_MENU.len());
        let (mode, gone_why) = WARP_MENU[wi];
        let label = format!("{} · Warp mode", name);
        if let Some(gone) = gone_why.strip_prefix('-') {
            notes.ids.push((osc_id(o, 13), 0.0));
            if v(O_WARP) > 0.0 {
                notes.drop(
                    &label,
                    format!(
                        "warp {}; warp amount {}% left unused",
                        gone,
                        js_num(js_round(v(O_WARP) * 100.0))
                    ),
                );
            }
        } else {
            let mut why: Vec<String> = Vec::new();
            if !whole {
                why.push("stored value between menu entries; nearest used".into());
            }
            if !gone_why.is_empty() {
                why.push(gone_why.into());
            }
            notes.put(
                osc_id(o, 13),
                mode as f64,
                &label,
                (!why.is_empty()).then(|| why.join("; ")),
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
    let sw = switches(blob);
    let noise_path = table_path(blob, NOISE);
    let mut noise_osc = Map::new();
    if !noise_path.is_empty() {
        noise_osc.insert("relativePathToNoiseSample", Value::Str(noise_path));
    }
    if let Some(sw) = &sw {
        noise_osc.insert(
            "plainParams",
            Value::Map(obj(&[("kParamOneShot", n(if sw.noise_one_shot { 1.0 } else { 0.0 }))])),
        );
        if sw.noise_pitch_track {
            notes.drop("NOISE · Pitch track", "keyboard-tracked noise pitch has no equivalent");
        }
    }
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
        ("kParamOctave", n(js_round((prm[P_SUB_OCTAVE] - 0.5) * 8.0))),
    ]);
    let (shape, whole) = menu_index(prm[P_SUB_SHAPE], &[4.0], SUB_SHAPES.len());
    let sub = obj(&[
        ("plainParams", Value::Map(sub_pp)),
        ("SubOsc4", plain(&[("kParamShape", s(SUB_SHAPES[shape]))])),
    ]);
    data.insert("Oscillator4", Value::Map(sub));
    if !whole {
        notes.approx("SUB · Shape", "stored value between menu entries; nearest used");
    }
    let pitch_note = ((prm[P_NOISE_PITCH] - 0.5).abs() > 1e-3).then(|| {
        "the reference's pitch knob sets the noise sample's playback rate; ours is a tone control".to_string()
    });
    notes.put(173, prm[P_NOISE_PITCH], "NOISE · Pitch", pitch_note);
    notes.put(177, (prm[P_NOISE_PAN] - 0.5) * 2.0, "NOISE · Pan", None);
    if (prm[P_NOISE_FINE] - DEFAULTS[P_NOISE_FINE]).abs() > 1e-3 {
        notes.drop("NOISE · Fine", "noise fine tuning has no equivalent");
    }
    if P_NOISE_PHASE.iter().any(|&i| (prm[i] - DEFAULTS[i]).abs() > 1e-3) {
        notes.drop("NOISE · Phase", "noise start phase is not adjustable here");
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
    let sw = switches(blob);
    let mut filter = alloc::vec![
        ("kParamEnable", n(prm[P_FILTER_ON])),
        ("kParamFreq", n(prm[f + 1])),
        ("kParamReso", n(pct(prm[f + 2]))),
        ("kParamDrive", n(pct(prm[f + 3]))),
        ("kParamVar", n(pct(prm[f + 4]))),
        ("kParamWet", n(pct(prm[f + 5]))),
    ];
    if let Some(sw) = &sw {
        filter.push(("kParamKeyTrack", n(if sw.filter_keytrack { 1.0 } else { 0.0 })));
    }
    data.insert("VoiceFilter0", plain(&filter));
    let (ty, _, note) = filter_type(prm[f]);
    notes.put(181, ty as f64, "FILTER 1 · Type", note);
    let stereo_note = ((prm[f + 6] - 0.5).abs() > 1e-3).then(|| "stereo spread played as filter pan".to_string());
    notes.put(188, prm[f + 6], "FILTER 1 · Stereo", stereo_note);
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
    let flags = lfo_flags(blob);
    for (l, fl) in flags.iter().enumerate() {
        let known = fl.is_some();
        let fl = fl.unwrap_or(LFO_DEFAULT);
        let rate = prm[P_LFO_RATE[l]];
        let mode = ["Free", "Retrig", "Envelope"][fl.mode as usize];
        let mut pp = alloc::vec![
            ("kParamMode", s(mode)),
            ("kParamSmooth", n(pct(prm[P_LFO_SMOOTH[l]]))),
            ("kParamRise", n(4.0 * prm[P_LFO_RISE + l])),
            ("kParamDelay", n(4.0 * prm[P_LFO_DELAY + l])),
        ];
        let label = format!("LFO {} · Rate", l + 1);
        if fl.hz {
            pp.extend([("kParamBeatSync", n(0.0)), ("kParamRate", n(lfo_hz(rate)))]);
        } else {
            pp.push(("kParamBeatSync", n(1.0)));
            let (div, mut note) = lfo_division(rate);
            if !known && l >= 4 && (rate - DEFAULTS[P_LFO_RATE[l]]).abs() > 1e-3 {
                note = Some("file predates the LFO 5-8 switches; BPM mode assumed as the plugin does".into());
            }
            notes.put(lfo_param_id(l, 5), div as f64, &label, note);
            let tripdot = if fl.triplet {
                1.0
            } else if fl.dotted {
                2.0
            } else {
                0.0
            };
            notes.ids.push((lfo_param_id(l, 4), 1.0));
            notes.ids.push((1703 + 8 * l as u32, tripdot));
        }
        if fl.hz {
            pp.extend([
                ("kParamTriplets", n(if fl.triplet { 1.0 } else { 0.0 })),
                ("kParamDotted", n(if fl.dotted { 1.0 } else { 0.0 })),
            ]);
        }
        data.insert(&format!("LFO{}", l), plain(&pp));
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
    let mut global = alloc::vec![
        ("kParamPortamentoTime", n(portamento_seconds(prm[P_PORTA]))),
        ("kParamModWheel", n(pct(prm[P_MOD_WHEEL]))),
    ];
    if let Some(sw) = &sw {
        let b = |x: bool| n(if x { 1.0 } else { 0.0 });
        global.extend([
            ("kParamMonoToggle", b(sw.mono)),
            ("kParamLegato", b(sw.legato)),
            ("kParamPortaAlways", b(sw.porta_always)),
            ("kParamPortaScaled", b(sw.porta_scaled)),
            ("kParamPolyCount", n(sw.voices)),
        ]);
        if (sw.a4_hz - 440.0).abs() > 0.05 {
            notes.drop(
                "GLOBAL · Tuning",
                format!("A4 = {} Hz has no equivalent (we tune to 440 Hz)", js_num3(sw.a4_hz)),
            );
        }
    }
    data.insert("Global0", plain(&global));
    let master = prm[P_MASTER];
    notes.put(0, master_gain(master), "GLOBAL · MasterVolume", None);
    notes.put(
        1803,
        (prm[P_PORTA_CURVE] - 0.5) * 2.0,
        "GLOBAL · Portamento curve",
        None,
    );
    let up = js_round(prm[P_BEND] * 48.0 - 24.0);
    let down = js_round(prm[P_BEND + 1] * 48.0 - 24.0);
    let bend_note = (up < 0.0 || down > 0.0).then(|| "inverted bend ranges are played upright".to_string());
    notes.put(1510, up.abs(), "GLOBAL · Bend up", bend_note);
    notes.put(1511, down.abs(), "GLOBAL · Bend down", None);
    if (prm[P_WHEEL] - 0.5).abs() > 1e-3 {
        notes.drop(
            "GLOBAL · Pitch wheel",
            "the stored wheel position is performance state; it starts centred here",
        );
    }
}

/// Effects in the order of their enable switches, the order list and the level trims.
const FX_NAMES: [&str; 10] = [
    "Distortion",
    "Flanger",
    "Phaser",
    "Chorus",
    "Delay",
    "Comp",
    "Reverb",
    "EQ",
    "Filter",
    "Hyper",
];
const FX_KEYS: [&str; 10] = [
    "FXDistortion",
    "FXFlanger",
    "FXPhaser",
    "FXChorus",
    "FXDelay",
    "FXComp",
    "FXReverb",
    "FXEQ",
    "FXFilter",
    "FXHyperD",
];
/// Level trims (dist, flanger, phaser, chorus, delay, comp, reverb, dimension, filter, hyper) -> our module.
const FX_LEVEL_MODULES: [Option<u32>; 10] = [
    Some(0),
    Some(5),
    Some(6),
    Some(4),
    Some(3),
    Some(8),
    Some(7),
    None,
    Some(11),
    Some(1),
];
/// Wet knob of each effect (the EQ has none).
const FX_WET: [usize; 10] = [96, 103, 109, 116, 124, P_COMP_WET, 81, 0, 141, 147];
/// Our rack module of each effect (the compressor in multiband mode is our module 2).
const FX_MODULES: [u32; 10] = [0, 5, 6, 4, 3, 8, 7, 9, 11, 1];

/// Rack order: the stored list gives each effect's position; the default rack when it is not a permutation.
fn fx_order(blob: &[u8]) -> ([usize; 10], bool) {
    let mut pos = [0usize; 10];
    let mut seen = [false; 10];
    for (i, p) in pos.iter_mut().enumerate() {
        let v = i32_at(blob, FX_ORDER + 4 * i);
        if !(0..10).contains(&v) || seen[v as usize] {
            return ([9, 0, 1, 2, 3, 4, 5, 6, 7, 8], false);
        }
        seen[v as usize] = true;
        *p = v as usize;
    }
    let mut order = [0usize; 10];
    for (fx, &p) in pos.iter().enumerate() {
        order[p] = fx;
    }
    (order, true)
}

fn changed(prm: &[f64; COUNT], i: usize) -> bool {
    (prm[i] - DEFAULTS[i]).abs() > 1e-3
}

/// One effect -> newer-format plain params (only keys whose law is the same), our ids for the rest.
fn fx_module(fx: usize, prm: &[f64; COUNT], blob: &[u8], notes: &mut Notes) -> Vec<(&'static str, Value)> {
    let p = |i: usize| prm[i];
    let lab = |what: &str| format!("FX · {} · {}", FX_NAMES[fx], what);
    let short = blob.len() < 28_000;
    let sync_rate = |notes: &mut Notes, sync: usize, rate: usize, ids: (u32, u32, u32), lo: f64, hi: f64| {
        if p(sync) >= 0.5 {
            let (d, beats, exact) = fx_sync_division(p(rate));
            notes.ids.push((ids.1, 1.0));
            let note = (!exact).then(|| {
                if beats <= 0.0 {
                    "rate off (stopped) has no equivalent; slowest division used".to_string()
                } else {
                    format!(
                        "cycle of {} beats has no equivalent; nearest division used",
                        js_num3(beats)
                    )
                }
            });
            notes.put(ids.2, d as f64, &lab("Rate"), note);
        } else {
            notes.ids.push((ids.1, 0.0));
            notes.put_range(ids.0, fx_rate_hz(p(rate)), lo, hi, &lab("Rate"), "rate Hz");
        }
    };
    match fx {
        0 => {
            let (mode, whole) = menu_index(p(99), if short { &[12.0, 15.0] } else { &[15.0, 12.0] }, 16);
            if !whole {
                notes.approx(&lab("Mode"), "stored value between menu entries; nearest used");
            }
            notes.put_range(
                2072,
                log_hz(p(100), 8.1758, 13290.0),
                20.0,
                20000.0,
                &lab("Freq"),
                "filter Hz",
            );
            let q = jclamp(1.9 * fm::pow(2.0, (0.5 - p(101)) * 4.0), 0.5, 12.0);
            let q_note = changed(prm, 101).then(|| "bandwidth knob to Q law not published".to_string());
            notes.put(2073, q, &lab("Q"), q_note);
            alloc::vec![
                ("kParamWet", n(pct(p(96)))),
                ("kParamDrive", n(pct(p(97)))),
                ("kParamLPHP", n(pct(p(98)))),
                ("kParamMode", s(DIST_MODES[mode])),
                ("kParamPrePost", n(js_round(p(102) * 2.0))),
            ]
        }
        1 => {
            sync_rate(notes, 104, 105, (1446, 2154, 2155), 0.02, RATE_MAX_HZ as f64);
            alloc::vec![
                ("kParamWet", n(pct(p(103)))),
                ("kParamDepth", n(pct(p(106)))),
                ("kParamFeedback", n(pct(p(107)))),
                ("kParamWidth", n(p(108) * 360.0)),
            ]
        }
        2 => {
            sync_rate(notes, 110, 111, (1451, 2156, 2157), 0.02, RATE_MAX_HZ as f64);
            alloc::vec![
                ("kParamWet", n(pct(p(109)))),
                ("kParamDepth", n(pct(p(112)))),
                ("kParamFreq", n(log_hz(p(113), 20.0, 18000.0))),
                ("kParamFeedback", n(pct(p(114)))),
                ("kParamWidth", n(p(115) * 360.0)),
            ]
        }
        3 => {
            sync_rate(notes, 117, 118, (1441, 2152, 2153), 0.05, RATE_MAX_HZ as f64);
            let depth = chorus_depth_ms(p(121));
            notes.put(
                1442,
                jclamp(depth / 6.0, 0.0, 1.0),
                &lab("Depth"),
                changed(prm, 121).then(|| {
                    format!(
                        "{} ms read as our sweep width (0..6 ms); the reference's sweep shape is not published",
                        js_num3(depth)
                    )
                }),
            );
            if changed(prm, 120) {
                notes.approx(&lab("Delay 2"), "law taken from delay 1 (no read-out of its own)");
            }
            if switches(blob).is_some_and(|sw| sw.chorus_mono) {
                notes.drop(&lab("Mono"), "the in-phase (mono) chorus switch has no equivalent");
            }
            alloc::vec![
                ("kParamWet", n(pct(p(116)))),
                ("kParamDelay", n(chorus_delay_ms(p(119)))),
                ("kParamDelay2", n(chorus_delay_ms(p(120)))),
                ("kParamFeedback", n(95.0 * p(122))),
                ("kParamFilt", n(log_hz(p(123), 50.0, 20000.0))),
            ]
        }
        4 => {
            let synced = p(127) >= 0.5;
            let (mode, whole) = menu_index(p(131), &[2.0], 3);
            if !whole {
                notes.approx(&lab("Mode"), "stored value between menu entries; nearest used");
            }
            notes.put(2091, if synced { 1.0 } else { 0.0 }, &lab("Sync"), None);
            for (k, (time, div)) in [(284u32, 2092u32), (2090, 2093)].into_iter().enumerate() {
                let side = ["Time L", "Time R"][k];
                if synced {
                    let (d, exact) = delay_division(p(129 + k));
                    let note = (!exact).then(|| "division has no equivalent; nearest used".to_string());
                    notes.put(div, d as f64, &lab(side), note);
                } else {
                    notes.put_range(time, delay_ms(p(129 + k)), 20.0, 900.0, &lab(side), "delay ms");
                }
            }
            let bw_note = changed(prm, 126).then(|| "filter width to Q law not published".to_string());
            notes.put(
                2095,
                jclamp((0.8 + 7.4 * p(126)) / 8.2, 0.0, 1.0),
                &lab("Width"),
                bw_note,
            );
            alloc::vec![
                ("kParamWet", n(pct(p(124)))),
                ("kParamFreq", n(log_hz(p(125), 40.0, 18000.0))),
                ("kParamLink", n(if p(128) >= 0.5 { 1.0 } else { 0.0 })),
                ("kParamMode", n(mode as f64)),
                ("kParamFeedback", n(pct(p(132)))),
                ("kParamOffsetL", n(0.5 + p(133))),
                ("kParamOffsetR", n(0.5 + p(134))),
            ]
        }
        5 => {
            if p(140) >= 0.5 {
                for (b, id) in [2084u32, 2083, 2082].into_iter().enumerate() {
                    let i = P_COMP_BANDS + b;
                    let db = 33.0 * fm::log10(jclamp(2.0 * p(i), 0.05, 2.0));
                    let note = changed(prm, i).then(|| "band knob law measured by render, not published".to_string());
                    notes.put(id, jclamp(db, -12.0, 12.0), &lab(["Low", "Mid", "High"][b]), note);
                }
                if changed(prm, 135) || changed(prm, 136) {
                    notes.ids.push((2170, 1.0));
                    notes.put_range(
                        2171,
                        comp_threshold_db(p(135)),
                        -60.0,
                        0.0,
                        &lab("Multiband threshold"),
                        "threshold dB",
                    );
                    notes.put(
                        2172,
                        jclamp(comp_ratio(p(136)), 1.0, 20.0),
                        &lab("Multiband ratio"),
                        Some("played by our modern multiband; the reference's upward ratio is not published".into()),
                    );
                }
                if [137, 138, 139].into_iter().any(|i| changed(prm, i)) {
                    notes.drop(
                        &lab("Multiband"),
                        "attack, release and gain have no equivalent on our multiband",
                    );
                }
                return alloc::vec![("kParamMultiband", n(1.0)), ("kParamWet", n(pct(p(P_COMP_WET))))];
            }
            notes.put_range(
                1461,
                comp_threshold_db(p(135)),
                -120.0,
                0.0,
                &lab("Threshold"),
                "threshold dB",
            );
            let r = comp_ratio(p(136));
            if p(136) * 228.0 >= 223.99 {
                notes.put(1462, 20.0, &lab("Ratio"), None);
                notes.put(
                    2167,
                    2.0,
                    &lab("Mode"),
                    Some("ratio \"Limit\" played by our limiter mode".into()),
                );
            } else if p(136) > 0.9035 {
                let note = "ratio above 10:1 read from coarse labels".to_string();
                notes.put(1462, jclamp(r, 1.0, 20.0), &lab("Ratio"), Some(note));
            } else {
                notes.put_range(1462, r, 1.0, 20.0, &lab("Ratio"), "ratio");
            }
            notes.put_range(1463, comp_attack_ms(p(137)), 0.1, 200.0, &lab("Attack"), "attack ms");
            notes.put_range(
                1464,
                comp_release_ms(p(138)),
                5.0,
                1000.0,
                &lab("Release"),
                "release ms",
            );
            notes.put_range(
                1465,
                comp_gain_db(p(139)),
                0.0,
                COMP_MAKEUP_MAX_DB as f64,
                &lab("Gain"),
                "gain dB",
            );
            notes.put(2062, p(P_COMP_WET), &lab("Mix"), None);
            Vec::new()
        }
        6 => {
            let hall = switches(blob).map_or(blob.get(REVERB_HALL_BYTE) != Some(&0), |sw| sw.reverb_hall);
            notes.put(2113, if hall { 2.0 } else { 1.0 }, &lab("Type"), None);
            let decay = 0.8 + 11.2 * p(83);
            notes.put(
                2114,
                decay,
                &lab("Decay"),
                Some("decay read-out taken as our decay time (the reference's is not a measured RT60)".into()),
            );
            let cut_note = || Some("cut knob to Hz law not published".to_string());
            notes.put(2110, p(84), &lab("Low cut"), changed(prm, 84).then(cut_note).flatten());
            notes.put(2111, p(86), &lab("High cut"), changed(prm, 86).then(cut_note).flatten());
            if changed(prm, 85) || changed(prm, 87) {
                notes.drop(&lab("Spin"), "tank modulation rate and depth have no equivalent");
            }
            alloc::vec![("kParamWet", n(pct(p(81)))), ("kParamSize", n(pct(p(82))))]
        }
        7 => {
            for (b, (freq, q, gain, ty)) in [(1472u32, 2117u32, 1471u32, 2116u32), (1477, 2119, 1476, 2118)]
                .into_iter()
                .enumerate()
            {
                let side = ["Low", "High"][b];
                let (lo, hi) = if b == 0 { (30.0, 600.0) } else { (1000.0, 16000.0) };
                notes.put_range(
                    freq,
                    log_hz(p(88 + b), 21.535, 20000.0),
                    lo,
                    hi,
                    &lab(&format!("{} freq", side)),
                    "Hz",
                );
                let q_note = changed(prm, 90 + b).then(|| "Q knob law not published".to_string());
                notes.put(
                    q,
                    jclamp(0.3 + p(90 + b) * 7.7, 0.3, 8.0),
                    &lab(&format!("{} Q", side)),
                    q_note,
                );
                notes.put_range(
                    gain,
                    (p(92 + b) - 0.5) * 48.0,
                    -18.0,
                    18.0,
                    &lab(&format!("{} gain", side)),
                    "gain dB",
                );
                let (t, whole) = menu_index(p(94 + b), &[2.0], 3);
                let t_note = (!whole).then(|| "stored value between menu entries; nearest used".to_string());
                notes.put(ty, t as f64, &lab(&format!("{} type", side)), t_note);
            }
            Vec::new()
        }
        8 => {
            let (ty, _, note) = filter_type(p(142));
            notes.put(2126, ty as f64, &lab("Type"), note);
            if changed(prm, P_FX_FILTER_PAN) {
                notes.drop(&lab("Pan"), "the effect filter has no stereo spread here");
            }
            alloc::vec![
                ("kParamWet", n(pct(p(141)))),
                ("kParamFreq", n(p(143))),
                ("kParamReso", n(pct(p(144)))),
                ("kParamDrive", n(pct(p(145)))),
                ("kParamVar", n(pct(p(146)))),
            ]
        }
        _ => {
            notes.put(2078, if p(151) >= 0.5 { 1.0 } else { 0.0 }, &lab("Retrig"), None);
            alloc::vec![
                ("kParamWet", n(pct(p(147)))),
                ("kParamRate", n(pct(p(148)))),
                ("kParamDetune", n(pct(p(149)))),
                ("kParamUnison", n(js_round(p(150) * 7.0))),
                ("kParamDimESize", n(pct(p(152)))),
                ("kParamDimEWet", n(pct(p(153)))),
            ]
        }
    }
}

fn build_fx(data: &mut Map, blob: &[u8], prm: &[f64; COUNT], notes: &mut Notes) {
    let (order, _) = fx_order(blob);
    let mut fx = Vec::new();
    for fxi in order {
        if prm[P_FX_ON + fxi] < 0.5 {
            continue;
        }
        let pp = fx_module(fxi, prm, blob, notes);
        let wets: Vec<(usize, &str)> = match fxi {
            7 => Vec::new(),
            9 => alloc::vec![(147, "Mix"), (153, "Dimension mix")],
            _ => alloc::vec![(FX_WET[fxi], "Mix")],
        };
        for &(i, what) in &wets {
            if prm[i] > 1e-6 && prm[i] < 1.0 - 1e-6 {
                notes.approx(
                    &format!("FX · {} · {}", FX_NAMES[fxi], what),
                    "mix copied straight: both ends match ours, the curve between them is not published",
                );
            }
        }
        let key = FX_KEYS[fxi];
        fx.push(Value::Map(Map::new().with(key, plain(&pp))));
        let multiband = fxi == 5 && prm[140] >= 0.5;
        if fxi == 7 {
            continue;
        }
        let li = P_FX_LEVEL + fxi;
        let m = if multiband { 2 } else { FX_MODULES[fxi] };
        let db = fx_level_db(prm[li]);
        notes.put_range(
            2016 + m,
            db,
            -24.0,
            12.0,
            &format!("FX · {} · Level", FX_NAMES[fxi]),
            "level dB",
        );
        if fxi == 9 && changed(prm, P_FX_LEVEL + 7) {
            notes.drop(
                "FX · Hyper · Dimension level",
                "the dimension stage has no level of its own here",
            );
        }
    }
    data.insert("FXRack0", Value::Map(Map::new().with("FX", Value::Arr(fx))));
}

fn map_chaos(prm: &[f64; COUNT], chaos_slots: [Option<usize>; 2], notes: &mut Notes) {
    for c in 0..2 {
        let modified = P_CHAOS[c].iter().any(|&i| (prm[i] - DEFAULTS[i]).abs() > 1e-3);
        if let Some(l) = chaos_slots[c] {
            let mode = if c == 0 {
                LfoMode::ChaosLorenz as u8 as f64
            } else {
                LfoMode::ChaosRossler as u8 as f64
            };
            notes.ids.push((lfo_param_id(l, 0), mode));
            notes.ids.push((lfo_param_id(l, 2), LfoTrig::Free as u8 as f64));
            notes.ids.push((1780 + l as u32, 0.0));
            let bpm_sync = prm[P_CHAOS[c][0]] >= 0.5;
            let rate = prm[P_CHAOS[c][1]];
            let label = format!("CHAOS {} · Rate", c + 1);
            notes.ids.push((lfo_param_id(l, 4), if bpm_sync { 1.0 } else { 0.0 }));
            if bpm_sync {
                let (div, note) = lfo_division(rate);
                if modified {
                    notes.put(lfo_param_id(l, 5), div as f64, &label, note);
                } else {
                    notes.ids.push((lfo_param_id(l, 5), div as f64));
                }
            } else {
                let hz = jclamp(lfo_hz(rate), LFO_MIN_HZ as f64, LFO_KNOB_MAX_HZ as f64);
                if modified {
                    notes.put(lfo_param_id(l, 3), hz, &label, None);
                } else {
                    notes.ids.push((lfo_param_id(l, 3), hz));
                }
            }
        } else if modified {
            notes.drop(
                &format!("CHAOS {} · Rate", c + 1),
                "no free LFO slot for chaos generator",
            );
        }
    }
}

fn map_matrix(
    rows: &[Row],
    prm: &[f64; COUNT],
    chaos_slots: [Option<usize>; 2],
    mapped: &mut Mapped,
    notes: &mut Notes,
) {
    let resolve_source = |id: u16| -> Option<(f64, &'static str)> {
        if let Some(s) = source(id) {
            return Some(s);
        }
        if let Some(c) = CHAOS_SOURCES.iter().position(|&cs| cs == id) {
            let l = chaos_slots[c]?;
            return Some((lfo_mod_source(l), if c == 0 { "CHAOS 1" } else { "CHAOS 2" }));
        }
        None
    };
    let mut ids = Vec::new();
    for r in rows {
        let label = format!("MATRIX {}", r.slot + 1);
        let Some((src, src_label)) = resolve_source(r.src) else {
            let why = if CHAOS_SOURCES.contains(&r.src) {
                format!("chaos {} has no free LFO slot", r.src - 16)
            } else {
                format!("mod source #{} is not in the reference's source menu", r.src)
            };
            notes.drop(&label, why);
            continue;
        };
        let Some(d) = (r.dest as usize)
            .lt(&COUNT)
            .then(|| dest(r.dest as usize))
            .flatten()
            .filter(|d| is_mod_dest(d.id))
        else {
            let why = if (r.dest as usize) < COUNT {
                format!("{} → parameter #{}: no modulation target here", src_label, r.dest)
            } else {
                format!(
                    "{} → parameter #{}: not a parameter of the reference",
                    src_label, r.dest
                )
            };
            notes.drop(&label, why);
            continue;
        };
        if matches!(r.dest, 129 | 130) && prm[127] >= 0.5 {
            notes.drop(
                &label,
                format!(
                    "{} → synced delay time: stepping the division has no equivalent",
                    src_label
                ),
            );
            continue;
        }
        let aux = if r.aux != 0 { resolve_source(r.aux) } else { None };
        let (amount, note) = match fx_law(r.dest as usize) {
            Some(law) => fx_amount(d.id, law, prm[r.dest as usize], r.amount),
            None => (r.amount * d.scale, d.note),
        };
        ids.push((
            src,
            aux.map_or(0.0, |a| a.0),
            d.id,
            jclamp(amount, -1.0, 1.0),
            r.bipolar,
            r.out,
        ));
        let mut why: Vec<String> = Vec::new();
        if r.aux != 0 && aux.is_none() {
            why.push(format!("aux source #{} has no equivalent", r.aux));
        }
        if let Some(n) = note {
            why.push(n.into());
        }
        if amount.abs() > 1.0 {
            why.push("amount clamped".into());
        }
        notes.counted += 1;
        if !why.is_empty() {
            notes.approx(&label, format!("{} → {}: {}", src_label, d.label, why.join("; ")));
        }
    }
    for (s, &(src, aux, dest, amount, bipolar, out)) in ids.iter().take(32).enumerate() {
        mapped.put(mod_slot_param_id(s, 0), src);
        mapped.put(mod_slot_param_id(s, 1), dest as f64);
        mapped.put(mod_slot_param_id(s, 2), amount);
        mapped.put(mod_slot_param_id(s, 3), if bipolar { 1.0 } else { 0.0 });
        mapped.put(mod_slot_param_id(s, 5), aux);
        mapped.put(MOD_SLOT_OUTPUT_BASE + s as u32, out);
    }
}

/// Parameter blob (and the optional stream of embedded tables) -> mapped preset.
pub fn map_legacy(blob: &[u8], extra: Option<&[u8]>) -> Option<Mapped> {
    let prm = read_params(blob)?;
    let rows = read_matrix(blob, &prm);
    let used_lfos = detect_used_lfos(&rows, &prm);
    let chaos_slots = allocate_chaos_slots(&rows, &prm, &used_lfos);
    let mut notes = Notes::default();
    let mut data = Map::new();
    build_oscillators(&mut data, blob, extra, &prm, &mut notes);
    build_sources(&mut data, blob, &prm, &mut notes);
    build_modulators(&mut data, blob, &prm, &mut notes);
    build_fx(&mut data, blob, &prm, &mut notes);
    map_chaos(&prm, chaos_slots, &mut notes);
    let mut mapped = map_preset(&data);
    for (o, p) in notes.pos.iter().enumerate() {
        if let Some(p) = p {
            mapped.put(osc_id(o, 6), *p);
        }
    }
    for &(id, v) in &notes.ids {
        mapped.put(id, v);
    }
    map_matrix(&rows, &prm, chaos_slots, &mut mapped, &mut notes);
    mapped.put(2000 + X2_FX_REV as u32, FX_REV as f64);
    for (l, shape) in lfo_shapes(blob).iter().enumerate() {
        let Some(g) = shape.as_ref().and_then(curve_to_points) else {
            continue;
        };
        mapped.put(1780 + l as u32, 1.0);
        notes.counted += 1;
        if g.bent || g.truncated {
            let note = if g.truncated {
                "shape cut to 64 points"
            } else {
                "segment curvature approximated"
            };
            notes.approx(&format!("LFO {} · Shape", l + 1), note);
        }
        mapped.graphs.push((l, g.points));
    }
    let rep = &mut mapped.report;
    rep.applied += notes.counted;
    rep.approximated
        .extend(notes.approx.into_iter().map(|(label, note)| Entry { label, note }));
    rep.unsupported
        .extend(notes.drop.into_iter().map(|(label, note)| Entry { label, note }));
    Some(mapped)
}

//! Display metadata for every engine parameter id: name, range, step, unit, log scale and kind.
//! Defaults are read from an engine after `init_patch`, so the table never holds a second copy of them.

use crate::envelope;
use crate::fx::{FX2, FX_EXT, FX_MODULES};
use crate::sidechain::{SC_DEFS, SC_ID_BASE, SC_MODULES, SC_STRIDE};
use crate::BassSynthEngine;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Float = 0,
    Int = 1,
    Enum = 2,
    Bool = 3,
}

pub const UNITS: [&str; 14] = [
    "", "%", "BPM", "ms", "Hz", "dB", "st", "oct", "ct", "x", "deg", "Q", "dB/oct", "s",
];

pub const FX_MODULE_NAMES: [&str; FX_MODULES] = [
    "Distortion",
    "Hyper / Dimension",
    "OTT",
    "Delay",
    "Chorus",
    "Flanger",
    "Phaser",
    "Reverb",
    "Compressor",
    "EQ",
    "Freq Shifter",
    "Filter",
    "Utility",
    "Convolve",
];

pub const MIX_CHANNEL_NAMES: [&str; 7] = ["SUB", "OSC A", "OSC B", "OSC C", "NOISE", "FILTER 1", "FILTER 2"];

#[derive(Clone, Debug, PartialEq)]
pub struct ParamMeta {
    pub id: u32,
    pub name: String,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub step: f32,
    pub unit: &'static str,
    pub log: bool,
    pub kind: Kind,
    pub taper: Taper,
}

/// How a value maps to a 0..1 control position and how it reads, beyond `log`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Taper {
    Linear = 0,
    /// Envelope times: position = (ms / max)^(1/5), the 32 s · knob⁵ law.
    Time5 = 1,
    /// Envelope levels: position = value, read as value² (dB or %), as on the ENV panel.
    Level2 = 2,
    /// LFO rates: value = min + (max - min) · position⁴, the RATE knob curve.
    Pow4 = 3,
}

/// 0..1 control position of `v` (host automation, MIDI CC, faders).
pub fn to_norm(m: &ParamMeta, v: f32) -> f32 {
    let v = v.clamp(m.min, m.max);
    match m.taper {
        Taper::Time5 => (v / m.max).powf(0.2),
        Taper::Pow4 => ((v - m.min) / (m.max - m.min)).sqrt().sqrt(),
        _ if m.log && m.min > 0.0 => (v / m.min).ln() / (m.max / m.min).ln(),
        _ => (v - m.min) / (m.max - m.min).max(1e-9),
    }
    .clamp(0.0, 1.0)
}

/// Value at control position `n`, the inverse of `to_norm`.
pub fn from_norm(m: &ParamMeta, n: f32) -> f32 {
    let n = n.clamp(0.0, 1.0);
    match m.taper {
        Taper::Time5 => m.max * n.powi(5),
        Taper::Pow4 => m.min + (m.max - m.min) * n.powi(4),
        _ if m.log && m.min > 0.0 => m.min * (m.max / m.min).powf(n),
        _ => m.min + n * (m.max - m.min),
    }
}

/// Readout for params whose taper sets the display (times, levels²); false for the others.
pub fn format_value(m: &ParamMeta, v: f32, out: &mut String) -> bool {
    match m.taper {
        Taper::Time5 => envelope::format_ms(v, out),
        Taper::Level2 => envelope::format_level(v, false, out),
        Taper::Linear | Taper::Pow4 => return false,
    }
    true
}

/// The row for `id`, from a table built once.
pub fn meta(id: u32) -> Option<&'static ParamMeta> {
    static TABLE: std::sync::OnceLock<Vec<ParamMeta>> = std::sync::OnceLock::new();
    let t = TABLE.get_or_init(param_table);
    t.binary_search_by_key(&id, |m| m.id).ok().map(|i| &t[i])
}

use Kind::{Bool, Enum, Float, Int};

/// (name, unit, log) of the extended FX params from 1440; empty names are unused ids.
const FX_EXT_INFO: [(&str, &str, bool); 45] = [
    ("Chorus On", "", false),
    ("Chorus Rate", "Hz", true),
    ("Chorus Depth", "%", false),
    ("Chorus Mix", "%", false),
    ("", "", false),
    ("Flanger On", "", false),
    ("Flanger Rate", "Hz", true),
    ("Flanger Depth", "%", false),
    ("Flanger Feedback", "%", false),
    ("Flanger Mix", "%", false),
    ("Phaser On", "", false),
    ("Phaser Rate", "Hz", true),
    ("Phaser Depth", "%", false),
    ("Phaser Feedback", "%", false),
    ("Phaser Mix", "%", false),
    ("Reverb On", "", false),
    ("Reverb Size", "%", false),
    ("Reverb Damp", "%", false),
    ("Reverb Width", "%", false),
    ("Reverb Mix", "%", false),
    ("Comp On", "", false),
    ("Comp Threshold", "dB", false),
    ("Comp Ratio", "", false),
    ("Comp Attack", "ms", true),
    ("Comp Release", "ms", true),
    ("Comp Makeup", "dB", false),
    ("", "", false),
    ("", "", false),
    ("", "", false),
    ("", "", false),
    ("FX EQ On", "", false),
    ("FX EQ Low Gain", "dB", false),
    ("FX EQ Low Freq", "Hz", true),
    ("FX EQ Mid Gain", "dB", false),
    ("FX EQ Mid Freq", "Hz", true),
    ("FX EQ Mid Q", "", false),
    ("FX EQ High Gain", "dB", false),
    ("FX EQ High Freq", "Hz", true),
    ("", "", false),
    ("", "", false),
    ("Shifter On", "", false),
    ("Shifter Hz", "Hz", false),
    ("Shifter Feedback", "%", false),
    ("Shifter Mix", "%", false),
    ("", "", false),
];

/// Rack params from 2000 past the per-module bypass / level / bus rows: (offset, name, unit, log, kind).
const FX2_INFO: &[(usize, &str, &str, bool, Kind)] = &[
    (48, "FX Slot 12", "", false, Enum),
    (49, "FX Slot 13", "", false, Enum),
    (50, "FX Slot 14", "", false, Enum),
    (53, "Filter On", "", false, Bool),
    (54, "Utility On", "", false, Bool),
    (55, "Filter Split", "", false, Enum),
    (56, "Utility Split", "", false, Enum),
    (57, "Convolve Split", "", false, Enum),
    (58, "FX Bus 1 Send", "%", false, Float),
    (59, "FX Bus 1 Level", "dB", false, Float),
    (60, "FX Bus 2 Send", "%", false, Float),
    (61, "FX Bus 2 Level", "dB", false, Float),
    (62, "Comp Mix", "%", false, Float),
    (70, "Dist Filter", "", false, Enum),
    (71, "Dist Filter Type", "%", false, Float),
    (72, "Dist Filter Freq", "Hz", true, Float),
    (73, "Dist Filter Q", "", true, Float),
    (76, "Hyper Rate", "%", false, Float),
    (77, "Hyper Unison", "", false, Int),
    (78, "Hyper Retrig", "", false, Bool),
    (80, "Multiband X-Low", "Hz", true, Float),
    (81, "Multiband X-High", "Hz", true, Float),
    (82, "Multiband Low Gain", "dB", false, Float),
    (83, "Multiband Mid Gain", "dB", false, Float),
    (84, "Multiband High Gain", "dB", false, Float),
    (86, "Delay Mode", "", false, Enum),
    (87, "Delay Link", "", false, Bool),
    (88, "Delay L Scale", "", false, Float),
    (89, "Delay R Scale", "", false, Float),
    (90, "Delay R Time", "ms", false, Float),
    (91, "Delay BPM Sync", "", false, Bool),
    (92, "Delay L Division", "", false, Enum),
    (93, "Delay R Division", "", false, Enum),
    (94, "Delay Filter Freq", "Hz", true, Float),
    (95, "Delay Filter Q", "%", false, Float),
    (98, "Chorus Delay 1", "ms", false, Float),
    (99, "Chorus Delay 2", "ms", false, Float),
    (100, "Chorus Feedback", "%", false, Float),
    (101, "Chorus LPF", "Hz", true, Float),
    (104, "Flanger Phase", "%", false, Float),
    (106, "Phaser Poles", "", false, Int),
    (107, "Phaser Freq", "Hz", true, Float),
    (108, "Phaser Phase", "%", false, Float),
    (110, "Reverb Lo Cut", "%", false, Float),
    (111, "Reverb Hi Cut", "%", false, Float),
    (112, "Reverb Pre-Delay", "ms", false, Float),
    (113, "Reverb Type", "", false, Enum),
    (114, "Reverb Decay", "s", true, Float),
    (116, "FX EQ Low Type", "", false, Enum),
    (117, "FX EQ Low Q", "", true, Float),
    (118, "FX EQ High Type", "", false, Enum),
    (119, "FX EQ High Q", "", true, Float),
    (126, "FX Filter Type", "", false, Enum),
    (127, "FX Filter Cutoff", "Hz", true, Float),
    (128, "FX Filter Res", "%", false, Float),
    (129, "FX Filter Drive", "%", false, Float),
    (130, "FX Filter Var", "%", false, Float),
    (132, "FX Filter Mix", "%", false, Float),
    (136, "Utility Invert L", "", false, Bool),
    (137, "Utility Invert R", "", false, Bool),
    (138, "Utility LPF", "Hz", true, Float),
    (139, "Utility HPF", "Hz", true, Float),
    (140, "Utility Mono Bass", "", false, Bool),
    (141, "Utility Mono Freq", "Hz", true, Float),
    (142, "Utility Width", "%", false, Float),
    (143, "Utility Pan", "", false, Float),
    (144, "Utility Mix", "%", false, Float),
    (150, "Reverb Pre-Delay Sync", "", false, Bool),
    (151, "Reverb Pre-Delay Division", "", false, Enum),
    (152, "Chorus Sync", "", false, Bool),
    (153, "Chorus Division", "", false, Enum),
    (154, "Flanger Sync", "", false, Bool),
    (155, "Flanger Division", "", false, Enum),
    (156, "Phaser Sync", "", false, Bool),
    (157, "Phaser Division", "", false, Enum),
    (158, "Chorus Swing", "%", false, Float),
    (159, "Flanger Swing", "%", false, Float),
    (160, "Phaser Swing", "%", false, Float),
    (161, "Dist Filter Key Track", "%", false, Float),
    (162, "FX Filter Key Track", "%", false, Float),
    (163, "Comp Mix Compensated", "", false, Bool),
    (164, "Bypass All MAIN", "", false, Bool),
    (165, "Bypass All BUS 1", "", false, Bool),
    (166, "Bypass All BUS 2", "", false, Bool),
    (167, "Comp Mode", "", false, Enum),
    (168, "Comp Knee", "dB", false, Float),
    (170, "Multiband Mode", "", false, Enum),
    (171, "Multiband Threshold", "dB", false, Float),
    (172, "Multiband Down Ratio", "", false, Float),
    (173, "Multiband Up Ratio", "", false, Float),
    (176, "Convolve On", "", false, Bool),
    (177, "Convolve Impulse", "", false, Int),
    (178, "Convolve Size", "%", true, Float),
    (179, "Convolve Tone", "", false, Float),
    (180, "Convolve Min Phase", "", false, Bool),
    (181, "Convolve Pre-Delay", "ms", false, Float),
    (182, "Convolve Pre-Delay Sync", "", false, Bool),
    (183, "Convolve Pre-Delay Division", "", false, Enum),
    (184, "Convolve Attack", "%", false, Float),
    (185, "Convolve Decay", "%", false, Float),
    (186, "Convolve Damp", "%", false, Float),
    (187, "Convolve IR Gain", "dB", false, Float),
    (188, "Convolve Mix", "%", false, Float),
];

/// Sidechain fields per module: (name, step, unit, log, kind); ranges come from `SC_DEFS`.
const SC_FIELDS: [(&str, f32, &str, bool, Kind); SC_STRIDE] = [
    ("Mode", 1.0, "", false, Enum),
    ("Source", 1.0, "", false, Enum),
    ("Amount", 0.01, "%", false, Float),
    ("Attack", 0.1, "ms", true, Float),
    ("Release", 1.0, "ms", true, Float),
    ("Key HP", 1.0, "Hz", true, Float),
    ("Key LP", 1.0, "Hz", true, Float),
    ("Target", 1.0, "", false, Enum),
    ("Listen", 1.0, "", false, Bool),
    ("Key Gain", 0.1, "dB", false, Float),
    ("Duration", 1.0, "", false, Enum),
    ("Shape", 1.0, "", false, Enum),
    ("Depth", 0.005, "%", false, Float),
    ("Recovery", 0.005, "%", false, Float),
    ("Smooth", 0.1, "ms", false, Float),
    ("Threshold", 0.1, "dB", false, Float),
];

const ABC: [&str; 3] = ["A", "B", "C"];
const MOD_SLOTS: usize = 64;

pub fn matrix_param(slot: usize, k: u32) -> u32 {
    (if slot < 32 {
        800 + slot * 8
    } else {
        3000 + (slot - 32) * 8
    }) as u32
        + k
}

fn matrix_output_param(slot: usize) -> u32 {
    (if slot < 32 { 1820 + slot } else { 3256 + slot - 32 }) as u32
}

fn matrix_aux_curve_param(slot: usize) -> u32 {
    (if slot < 32 { 2360 + slot } else { 3288 + slot - 32 }) as u32
}

/// Ids whose displayed default differs from the Init patch: Reset on a step clears it.
fn default_override(id: u32) -> Option<f32> {
    match id {
        1600..=1663 if id % 2 == 0 => Some(-1.0),
        1600..=1663 => Some(0.9),
        _ => None,
    }
}

struct Table(BTreeMap<u32, ParamMeta>);

impl Table {
    #[allow(clippy::too_many_arguments)]
    fn def(
        &mut self,
        id: u32,
        name: impl Into<String>,
        min: f32,
        max: f32,
        step: f32,
        unit: &'static str,
        log: bool,
        kind: Kind,
    ) {
        let name = name.into();
        let taper = Taper::Linear;
        self.0.insert(
            id,
            ParamMeta {
                id,
                name,
                min,
                max,
                default: 0.0,
                step,
                unit,
                log,
                kind,
                taper,
            },
        );
    }
    fn taper(&mut self, id: u32, taper: Taper) {
        if let Some(m) = self.0.get_mut(&id) {
            m.taper = taper;
        }
    }
    fn toggle(&mut self, id: u32, name: impl Into<String>) {
        self.def(id, name, 0.0, 1.0, 1.0, "", false, Bool);
    }
    fn choice(&mut self, id: u32, name: impl Into<String>, max: f32) {
        self.def(id, name, 0.0, max, 1.0, "", false, Enum);
    }
    fn int(&mut self, id: u32, name: impl Into<String>, min: f32, max: f32, unit: &'static str) {
        self.def(id, name, min, max, 1.0, unit, false, Int);
    }
    fn pct(&mut self, id: u32, name: impl Into<String>, step: f32) {
        self.def(id, name, 0.0, 1.0, step, "%", false, Float);
    }
}

fn global(t: &mut Table) {
    t.def(0, "Master Gain", 0.0, 1.5, 0.01, "%", false, Float);
    t.def(1, "BPM", 40.0, 240.0, 0.5, "BPM", false, Float);
    t.toggle(2, "Mono Mode");
    t.def(3, "Glide Time", 0.0, 1500.0, 1.0, "ms", false, Float);
    t.pct(1800, "Mod Wheel", 0.005);
    t.pct(1801, "Aftertouch", 0.005);
    t.def(1803, "Porta Curve", -1.0, 1.0, 0.01, "", false, Float);
    t.toggle(1804, "Porta Scaled");
    t.toggle(1805, "Note Source Follows Porta");
    for e in 0..4 {
        t.toggle(1806 + e, format!("ENV {} Legato Inverted", e + 1));
    }
    t.toggle(1852, "Disable Smoothing");
    for (o, l) in ABC.iter().enumerate() {
        t.choice(1810 + o as u32, format!("OSC {l} Unison Stack"), 8.0);
        t.toggle(1813 + o as u32, format!("OSC {l} WT Pos Smooth"));
        t.pct(1816 + o as u32, format!("OSC {l} Warp Var"), 0.01);
    }
    for s in 0..MOD_SLOTS {
        t.pct(matrix_output_param(s), format!("Matrix {} Output", s + 1), 0.01);
    }
    t.pct(2400, "Velocity > Amp", 0.01);
    t.int(2401, "Polyphony", 1.0, 16.0, "");
    t.toggle(2402, "Limit Same Note Poly");
    t.choice(2403, "Voice Steal Priority", 4.0);
    t.choice(2404, "Sub Output Route", 5.0);
    for e in 0..4u32 {
        for (k, n) in ["Attack", "Decay", "Release"].iter().enumerate() {
            t.def(
                2410 + e * 3 + k as u32,
                format!("ENV {} {n} Curve", e + 1),
                0.0,
                100.0,
                0.1,
                "",
                false,
                Float,
            );
        }
        let x = envelope::extra_id(e as usize, 0);
        t.def(x, format!("ENV {} Start", e + 1), 0.0, 1.0, 0.005, "", false, Float);
        t.def(x + 1, format!("ENV {} End", e + 1), 0.0, 1.0, 0.005, "", false, Float);
        t.taper(x, Taper::Level2);
        t.taper(x + 1, Taper::Level2);
        t.toggle(x + 2, format!("ENV {} BPM", e + 1));
        t.toggle(x + 3, format!("ENV {} Voice Steal Retrigger", e + 1));
        for (k, n) in ["Attack", "Hold", "Decay", "Release"].iter().enumerate() {
            t.choice(
                x + 4 + k as u32,
                format!("ENV {} {n} Note", e + 1),
                envelope::DIV_MAX as f32,
            );
        }
    }
    t.toggle(18, "Legato");
    t.toggle(19, "Porta Always");
    t.def(4, "Pitch Bend", -24.0, 24.0, 0.1, "st", false, Float);
    t.toggle(5, "Filter Series");
    t.toggle(8, "Pattern Play");
    t.choice(9, "Pattern Index", 4.0);
    for m in 0..8 {
        t.pct(10 + m, format!("Macro {}", m + 1), 0.005);
    }
}

fn osc_extras(t: &mut Table) {
    for (o, l) in ABC.iter().enumerate() {
        let b = 2200 + o as u32 * 12;
        let p = format!("OSC {l} Sample");
        t.pct(b, format!("{p} Start"), 0.001);
        t.pct(b + 1, format!("{p} End"), 0.001);
        t.choice(
            b + 2,
            format!("{p} Loop Mode"),
            (crate::osc::SampleLoop::COUNT - 1) as f32,
        );
        t.pct(b + 3, format!("{p} Loop Start"), 0.001);
        t.pct(b + 4, format!("{p} Loop End"), 0.001);
        t.toggle(b + 5, format!("{p} Reverse"));
        t.toggle(b + 6, format!("{p} Key Track"));
        t.int(b + 7, format!("{p} Root Note"), 0.0, 127.0, "");
        t.toggle(b + 8, format!("{p} Tempo Sync"));
        t.def(b + 9, format!("{p} Source BPM"), 0.0, 400.0, 0.1, "BPM", false, Float);
        t.int(b + 10, format!("OSC {l} Pack Wavetable"), 0.0, 999999.0, "");
        t.int(b + 11, format!("{p} Pack Item"), 0.0, 999999.0, "");
    }
    for (o, l) in ABC.iter().enumerate() {
        let b = 2500 + o as u32 * 20;
        let p = format!("OSC {l}");
        t.def(b, format!("{p} Scan"), -2.0, 2.0, 0.005, "x", false, Float);
        t.choice(b + 1, format!("{p} Unison Mode"), 4.0);
        t.def(b + 2, format!("{p} Unison Range"), 0.0, 48.0, 0.1, "st", false, Float);
        for (k, n) in ["WT Pos", "Warp 1", "Warp 2", "Start", "Span"].iter().enumerate() {
            t.pct(b + 3 + k as u32, format!("{p} Unison {n}"), 0.005);
        }
        t.def(b + 8, format!("{p} Grain Density"), 0.5, 500.0, 0.5, "Hz", true, Float);
        t.def(b + 9, format!("{p} Grain Length"), 2.0, 2000.0, 1.0, "ms", true, Float);
        for (k, n) in ["Offset", "Dir", "Pitch", "Length", "Pan", "Level"].iter().enumerate() {
            t.pct(b + 10 + k as u32, format!("{p} Grain Rand {n}"), 0.005);
        }
        t.choice(b + 16, format!("{p} Grain Window"), 9.0);
        t.pct(b + 17, format!("{p} Spectral Cut"), 0.005);
        t.choice(b + 18, format!("{p} Spectral Filter"), 4.0);
        t.pct(b + 19, format!("{p} Spectral Mix"), 0.005);
    }
    for (o, l) in ABC.iter().enumerate() {
        use crate::osc_opts as x;
        let id = |k| x::opt_id(o, k);
        let p = format!("OSC {l}");
        let n = |c: u8| (c - 1) as f32;
        t.choice(id(x::K_SRC1), format!("{p} Warp 1 Source"), n(x::NUM_XSRC as u8));
        t.choice(id(x::K_SRC2), format!("{p} Warp 2 Source"), n(x::NUM_XSRC as u8));
        t.choice(id(x::K_FM1), format!("{p} Warp 1 FM Type"), n(x::NUM_FM_LAWS));
        t.choice(id(x::K_FM2), format!("{p} Warp 2 FM Type"), n(x::NUM_FM_LAWS));
        t.choice(id(x::K_PHASE_MEM), format!("{p} Phase Memory"), n(x::NUM_PHASE_MEMORY));
        t.toggle(id(x::K_PHASE_LEGATO), format!("{p} Phase Legato"));
        t.toggle(id(x::K_PITCH_TRACK), format!("{p} Pitch Tracking"));
        t.toggle(id(x::K_BEND_TRACK), format!("{p} Pitch Bend Tracking"));
        t.choice(id(x::K_PITCH_MODE), format!("{p} Pitch Mode"), n(x::NUM_PITCH_MODES));
        t.choice(id(x::K_RATIO_SRC), format!("{p} Ratio Source"), 2.0);
        t.def(
            id(x::K_RATIO),
            format!("{p} Ratio"),
            x::RATIO_MIN,
            x::RATIO_MAX,
            0.001,
            "x",
            true,
            Float,
        );
    }
    for (i, l) in ABC.iter().enumerate() {
        t.def(
            3700 + i as u32,
            format!("OSC {l} Coarse"),
            -64.0,
            64.0,
            0.01,
            "st",
            false,
            Float,
        );
    }
    use crate::multisample::{MAX_STAGE_MS, PARAM_BASE, PARAM_STRIDE, TIMBRE_RANGE};
    for (o, l) in ABC.iter().enumerate() {
        let b = PARAM_BASE + o as u32 * PARAM_STRIDE;
        let p = format!("OSC {l} Multisample");
        t.toggle(b, format!("{p} Env Override"));
        t.toggle(b + 2, format!("{p} Delay Sync"));
        t.choice(b + 3, format!("{p} Delay Division"), crate::fx::sync::SYNC_LAST);
        for (k, n) in [(1, "Delay"), (4, "Attack"), (5, "Hold"), (6, "Decay"), (8, "Release")] {
            t.def(b + k, format!("{p} {n}"), 0.0, MAX_STAGE_MS, 0.1, "ms", false, Float);
            t.taper(b + k, Taper::Time5);
        }
        t.pct(b + 7, format!("{p} Sustain"), 0.005);
        t.pct(b + 9, format!("{p} Vel Track"), 0.005);
        t.pct(b + 10, format!("{p} Rand"), 0.005);
        t.def(
            b + 11,
            format!("{p} Timbre"),
            -TIMBRE_RANGE,
            TIMBRE_RANGE,
            0.1,
            "st",
            false,
            Float,
        );
    }
}

fn sample_play(t: &mut Table) {
    use crate::sample_play::*;
    for (o, l) in ABC.iter().enumerate() {
        let b = PARAM_BASE + o as u32 * PARAM_STRIDE;
        let p = format!("OSC {l}");
        let div = crate::fx::sync::SYNC_LAST;
        t.pct(b + K_XFADE, format!("{p} Loop Crossfade"), 0.005);
        t.def(
            b + K_EDGE_FADE,
            format!("{p} Edge Fade"),
            0.0,
            MAX_EDGE_FADE_MS,
            0.1,
            "ms",
            false,
            Float,
        );
        t.toggle(b + K_RELATIVE, format!("{p} Relative Loop"));
        t.toggle(b + K_LINK, format!("{p} Link Loop Length"));
        t.toggle(b + K_EXIT_ON_RELEASE, format!("{p} Exit Loop On Release"));
        t.choice(
            b + K_SCAN_RANGE,
            format!("{p} Scan Range"),
            (SCAN_RANGES.len() - 1) as f32,
        );
        t.toggle(b + K_SCAN_KEYTRACK, format!("{p} Scan Key Track"));
        t.toggle(b + K_LEN_TO_BPM, format!("{p} Length To BPM"));
        t.choice(b + K_LEN_BEATS, format!("{p} Length Division"), div);
        t.toggle(b + K_LOOP_GRAINS, format!("{p} Loop Grains"));
        t.toggle(b + K_REVERSE_GRAINS, format!("{p} Reverse Grains"));
        t.choice(
            b + K_DENSITY_MODE,
            format!("{p} Grain Density Mode"),
            DENSITY_GRAINS as f32,
        );
        t.choice(b + K_DENSITY_DIV, format!("{p} Grain Density Division"), div);
        t.int(
            b + K_DENSITY_GRAINS,
            format!("{p} Grain Density Count"),
            1.0,
            MAX_DENSITY_GRAINS,
            "",
        );
        t.choice(
            b + K_LENGTH_MODE,
            format!("{p} Grain Length Mode"),
            LENGTH_PERCENT as f32,
        );
        t.choice(b + K_LENGTH_DIV, format!("{p} Grain Length Division"), div);
        t.def(
            b + K_LENGTH_PCT,
            format!("{p} Grain Length Percent"),
            MIN_LENGTH_PCT,
            MAX_LENGTH_PCT,
            0.005,
            "%",
            false,
            Float,
        );
        t.toggle(b + K_JUMP_START, format!("{p} Grain Jump Start"));
        t.int(
            b + K_MAX_GRAINS,
            format!("{p} Max Grains"),
            1.0,
            MAX_GRAIN_POOL as f32,
            "",
        );
        t.choice(b + K_SPAWN, format!("{p} Grain Spawn Pattern"), SPAWN_RANDOM as f32);
        t.pct(b + K_WIN_AMOUNT, format!("{p} Grain Window Amount"), 0.005);
        t.pct(b + K_WIN_AMOUNT_RAND, format!("{p} Grain Window Amount Rand"), 0.005);
        t.def(
            b + K_WIN_SKEW,
            format!("{p} Grain Window Skew"),
            -1.0,
            1.0,
            0.005,
            "",
            false,
            Float,
        );
        t.pct(b + K_WIN_SKEW_RAND, format!("{p} Grain Window Skew Rand"), 0.005);
        t.pct(b + K_SPEC_LO, format!("{p} Spectral Freq Lo"), 0.005);
        t.pct(b + K_SPEC_HI, format!("{p} Spectral Freq Hi"), 0.005);
        t.toggle(b + K_SPEC_SMOOTH, format!("{p} Spectral Smooth Band"));
    }
}

fn mixer(t: &mut Table) {
    for (c, n) in MIX_CHANNEL_NAMES.iter().enumerate() {
        let c = c as u32;
        if c < 5 {
            t.def(
                2300 + c,
                format!("{n} Filter Balance"),
                0.0,
                1.0,
                0.01,
                "%",
                false,
                Float,
            );
        }
        t.pct(2310 + c * 2, format!("{n} Bus 1 Send"), 0.01);
        t.pct(2311 + c * 2, format!("{n} Bus 2 Send"), 0.01);
    }
    t.choice(2305, "SUB Route", 5.0);
    for f in 0..2 {
        t.def(
            2330 + f,
            format!("Filter {} Level", f + 1),
            -36.0,
            12.0,
            0.1,
            "dB",
            false,
            Float,
        );
        t.choice(2332 + f, format!("Filter {} Output", f + 1), 2.0);
        t.def(
            2340 + f,
            format!("Bus {} Level", f + 1),
            -36.0,
            12.0,
            0.1,
            "dB",
            false,
            Float,
        );
        t.choice(2342 + f, format!("Bus {} Output", f + 1), 1.0);
    }
    t.def(2344, "Main Level", -48.0, 3.0, 0.1, "dB", false, Float);
    t.def(2345, "Direct Level", -48.0, 3.0, 0.1, "dB", false, Float);
    for s in 0..MOD_SLOTS {
        t.def(
            matrix_aux_curve_param(s),
            format!("Matrix {} Aux Curve", s + 1),
            -1.0,
            1.0,
            0.01,
            "",
            false,
            Float,
        );
    }
}

fn oscillators(t: &mut Table) {
    for (i, l) in ABC.iter().enumerate() {
        let b = 100 + i as u32 * 20;
        let p = format!("OSC {l}");
        t.toggle(b, format!("{p} Enabled"));
        t.choice(b + 1, format!("{p} Mode"), 4.0);
        t.choice(b + 2, format!("{p} Bank"), 8.0);
        t.int(b + 3, format!("{p} Octave"), -4.0, 4.0, "oct");
        t.int(b + 4, format!("{p} Semitone"), -12.0, 12.0, "st");
        t.def(b + 5, format!("{p} Fine"), -100.0, 100.0, 1.0, "ct", false, Float);
        t.pct(b + 6, format!("{p} WT Pos"), 0.005);
        t.int(b + 7, format!("{p} Unison"), 1.0, 16.0, "");
        t.pct(b + 8, format!("{p} Detune"), 0.005);
        t.pct(b + 9, format!("{p} Blend"), 0.005);
        t.pct(b + 10, format!("{p} Spread"), 0.005);
        t.def(b + 11, format!("{p} Phase"), 0.0, 1.0, 0.005, "%", false, Float);
        t.pct(b + 12, format!("{p} Phase Rand"), 0.005);
        t.choice(
            b + 13,
            format!("{p} Warp 1 Mode"),
            (crate::osc::NUM_WARP_MODES - 1) as f32,
        );
        t.pct(b + 14, format!("{p} Warp 1 Amt"), 0.005);
        t.choice(
            b + 15,
            format!("{p} Warp 2 Mode"),
            (crate::osc::NUM_WARP_MODES - 1) as f32,
        );
        t.pct(b + 16, format!("{p} Warp 2 Amt"), 0.005);
        t.def(b + 17, format!("{p} Pan"), -1.0, 1.0, 0.01, "", false, Float);
        t.def(b + 18, format!("{p} Level"), 0.0, 1.25, 0.005, "%", false, Float);
        t.choice(b + 19, format!("{p} Route"), 5.0);
    }
    t.toggle(160, "Sub Enabled");
    t.choice(161, "Sub Shape", 5.0);
    t.int(162, "Sub Octave", -3.0, 2.0, "oct");
    t.def(163, "Sub Level", 0.0, 1.25, 0.005, "%", false, Float);
    t.def(164, "Sub Pan", -1.0, 1.0, 0.01, "", false, Float);
    t.toggle(165, "Sub Direct Out");
    t.toggle(170, "Noise Enabled");
    t.choice(171, "Noise Type", 5.0);
    t.pct(172, "Noise Level", 0.005);
    t.pct(173, "Noise Pitch", 0.005);
    t.toggle(174, "Noise One-Shot");
    t.choice(175, "Noise Route", 5.0);
    t.pct(176, "Noise Color", 0.005);
    t.def(177, "Noise Pan", -1.0, 1.0, 0.01, "", false, Float);
}

fn filters_envs_lfos(t: &mut Table) {
    let last_type = (crate::filter::NUM_FILTER_TYPES - 1) as f32;
    for f in 0..2u32 {
        let b = 180 + f * 10;
        let l = format!("Filter {}", f + 1);
        t.toggle(b, format!("{l} Enabled"));
        t.choice(b + 1, format!("{l} Type"), last_type);
        t.def(b + 2, format!("{l} Cutoff"), 20.0, 20000.0, 1.0, "Hz", true, Float);
        t.def(b + 3, format!("{l} Res"), 0.0, 0.98, 0.005, "%", false, Float);
        for (k, n) in ["Drive", "Fat", "Mix", "Keytrack", "Pan"].iter().enumerate() {
            t.pct(b + 4 + k as u32, format!("{l} {n}"), 0.005);
        }
        t.toggle(b + 9, format!("{l} Drive Clean"));
    }
    for e in 0..4u32 {
        let b = if e < 3 { 200 + e * 10 } else { 290 };
        let l = format!("ENV {}", e + 1);
        let time = envelope::TIME_MAX_MS;
        t.def(b, format!("{l} Attack"), 0.0, time, 0.1, "ms", false, Float);
        t.def(b + 1, format!("{l} Hold"), 0.0, time, 0.1, "ms", false, Float);
        t.def(b + 2, format!("{l} Decay"), 0.0, time, 0.1, "ms", false, Float);
        t.pct(b + 3, format!("{l} Sustain"), 0.005);
        t.def(b + 4, format!("{l} Release"), 0.0, time, 0.1, "ms", false, Float);
        t.def(
            b + 5,
            format!("{l} Delay"),
            0.0,
            envelope::DELAY_MAX_MS,
            1.0,
            "ms",
            false,
            Float,
        );
        t.def(b + 6, format!("{l} Curve Offset"), -1.0, 1.0, 0.01, "", false, Float);
        t.toggle(b + 7, format!("{l} Loop"));
        for f in [0, 1, 2, 4] {
            t.taper(b + f, Taper::Time5);
        }
        t.taper(b + 3, Taper::Level2);
    }
    for l in 0..10u32 {
        let b = if l < 4 { 230 + l * 10 } else { 1100 + (l - 4) * 10 };
        let p = format!("LFO {}", l + 1);
        t.def(b + 8, format!("{p} Delay"), 0.0, 2000.0, 1.0, "ms", false, Float);
        t.def(b + 9, format!("{p} Rise"), 0.0, 4000.0, 1.0, "ms", false, Float);
        for i in 0..16 {
            t.def(
                1200 + l * 16 + i,
                format!("{p} Point {}", i + 1),
                0.0,
                1.0,
                0.01,
                "",
                false,
                Float,
            );
        }
        t.choice(b, format!("{p} Mode"), 5.0);
        t.choice(b + 1, format!("{p} Shape"), 13.0);
        t.pct(1360 + l * 4, format!("{p} Depth"), 0.005);
        t.pct(1361 + l * 4, format!("{p} Skew"), 0.005);
        t.int(1362 + l * 4, format!("{p} Steps"), 0.0, 32.0, "");
        t.toggle(1363 + l * 4, format!("{p} Invert"));
        t.choice(b + 2, format!("{p} Trig"), 2.0);
        let m = crate::modulation::LFO_MIN_HZ;
        t.def(
            b + 3,
            format!("{p} Rate"),
            m,
            crate::modulation::LFO_KNOB_MAX_HZ,
            0.01,
            "Hz",
            false,
            Float,
        );
        t.taper(b + 3, Taper::Pow4);
        let divs = crate::modulation::LFO_TIME_DIVS.len() as f32;
        t.choice(3720 + 4 * l, format!("{p} Delay Div"), divs);
        t.choice(3721 + 4 * l, format!("{p} Rise Div"), divs);
        t.toggle(3722 + 4 * l, format!("{p} Timing Sync"));
        t.int(
            3723 + 4 * l,
            format!("{p} Loopback Point"),
            0.0,
            crate::modulation::LFO_MAX_POINTS as f32,
            "",
        );
        t.toggle(b + 4, format!("{p} BPM Sync"));
        t.choice(
            b + 5,
            format!("{p} Sync Div"),
            (crate::modulation::LFO_SYNC_DIVS - 1) as f32,
        );
        t.choice(1700 + l * 8, format!("{p} Direction"), 2.0);
        t.toggle(1701 + l * 8, format!("{p} Mono"));
        t.pct(1702 + l * 8, format!("{p} Loopback"), 0.005);
        t.choice(1703 + l * 8, format!("{p} Trip/Dot"), 2.0);
        t.toggle(1704 + l * 8, format!("{p} Host"));
        t.toggle(1705 + l * 8, format!("{p} Swing"));
        t.toggle(1706 + l * 8, format!("{p} Phase Snap"));
        t.choice(1707 + l * 8, format!("{p} S&H View"), 3.0);
        for k in 0..crate::modulation::LFO_BUSSES as u32 {
            let id = crate::modulation::LFO_BUS_PARAM_BASE + l * 8 + k;
            t.def(id, format!("{p} Bus {}", k + 1), -1.0, 1.0, 0.01, "", false, Float);
        }
        t.toggle(1780 + l, format!("{p} Graph"));
        t.int(1790 + l, format!("{p} Rate Trip/Dot Values"), 0.0, 7.0, "");
        t.pct(b + 6, format!("{p} Smooth"), 0.005);
        t.def(b + 7, format!("{p} Phase"), 0.0, 1.0, 0.005, "%", false, Float);
    }
    t.def(3710, "LFO Rate Scale", 0.125, 8.0, 0.01, "x", true, Float);
}

fn fx(t: &mut Table) {
    t.toggle(270, "Dist Enabled");
    t.choice(271, "Dist Type", 11.0);
    t.pct(272, "Dist Drive", 0.005);
    t.pct(273, "Dist Mix", 0.005);
    t.def(274, "Dist Split Hz", 20.0, 500.0, 1.0, "Hz", true, Float);
    t.toggle(275, "Hyper Enabled");
    for (k, n) in ["Hyper Mix", "Hyper Detune", "Dim Size", "Dim Mix"].iter().enumerate() {
        t.pct(276 + k as u32, *n, 0.005);
    }
    t.toggle(280, "OTT Enabled");
    t.pct(281, "OTT Depth", 0.005);
    t.pct(282, "OTT Time", 0.005);
    t.toggle(283, "Delay Enabled");
    t.def(284, "Delay Time", 20.0, 900.0, 1.0, "ms", false, Float);
    t.def(285, "Delay Feedback", 0.0, 0.85, 0.005, "%", false, Float);
    t.pct(286, "Delay Mix", 0.005);
    t.def(287, "Mono Below", 20.0, 300.0, 1.0, "Hz", true, Float);
    for i in 0..11u32 {
        t.choice(1400 + i, format!("FX Slot {}", i + 1), (FX_MODULES - 1) as f32);
        t.choice(1420 + i, format!("{} Split", FX_MODULE_NAMES[i as usize]), 4.0);
    }
    t.def(1431, "FX Split Freq", 40.0, 2000.0, 1.0, "Hz", true, Float);
    for (i, &(name, unit, log)) in FX_EXT_INFO.iter().enumerate() {
        if name.is_empty() {
            continue;
        }
        let (min, max, _, _) = FX_EXT[i];
        let step = if max - min > 50.0 { 1.0 } else { 0.005 };
        let kind = if name.ends_with(" On") { Bool } else { Float };
        t.def(1440 + i as u32, name, min, max, step, unit, log, kind);
    }
    let fx2 = |t: &mut Table, off: usize, name: String, unit: &'static str, log: bool, kind: Kind| {
        let (min, max, _) = FX2[off];
        let step = match kind {
            Float if max - min > 50.0 => 1.0,
            Float => 0.005,
            _ => 1.0,
        };
        t.def(2000 + off as u32, name, min, max, step, unit, log, kind);
    };
    for (m, n) in FX_MODULE_NAMES.iter().enumerate() {
        fx2(t, m, format!("{n} Bypass"), "", false, Bool);
        fx2(t, 16 + m, format!("{n} Level"), "dB", false, Float);
        fx2(t, 32 + m, format!("{n} Bus"), "", false, Enum);
    }
    for &(off, name, unit, log, kind) in FX2_INFO {
        fx2(t, off, name.into(), unit, log, kind);
    }
    for m in 0..SC_MODULES {
        let b = SC_ID_BASE + (m * SC_STRIDE) as u32;
        for (f, &(n, step, unit, log, kind)) in SC_FIELDS.iter().enumerate() {
            let (min, max, _) = SC_DEFS[m * SC_STRIDE + f];
            t.def(
                b + f as u32,
                format!("{} SC {n}", FX_MODULE_NAMES[m]),
                min,
                max,
                step,
                unit,
                log,
                kind,
            );
        }
    }
    for band in 0..7u32 {
        t.choice(2810 + band, format!("Band {} SC Source", band + 1), 255.0);
        t.toggle(2817 + band, format!("Band {} SC Listen", band + 1));
    }
}

/// Highest parameter id a matrix row can drive: the top of a row's DEST range.
pub fn last_mod_dest() -> u32 {
    (0..10_000)
        .rev()
        .find(|&id| crate::modulation::is_mod_dest(id))
        .unwrap_or(0)
}

fn matrix(t: &mut Table) {
    let last_src = (crate::modulation::NUM_MOD_SOURCES - 1) as f32;
    let last_dest = last_mod_dest() as f32;
    for s in 0..MOD_SLOTS {
        let p = format!("Matrix {}", s + 1);
        t.choice(matrix_param(s, 0), format!("{p} Source"), last_src);
        t.choice(matrix_param(s, 5), format!("{p} Aux"), last_src);
        t.toggle(matrix_param(s, 7), format!("{p} Aux Invert"));
        t.def(
            matrix_param(s, 6),
            format!("{p} Curve"),
            -1.0,
            1.0,
            0.01,
            "",
            false,
            Float,
        );
        t.int(matrix_param(s, 1), format!("{p} Dest"), 0.0, last_dest, "");
        t.def(
            matrix_param(s, 2),
            format!("{p} Amount"),
            -1.0,
            1.0,
            0.01,
            "%",
            false,
            Float,
        );
        t.toggle(matrix_param(s, 3), format!("{p} Bipolar"));
        t.toggle(matrix_param(s, 4), format!("{p} Bypass"));
    }
}

fn arp_clip(t: &mut Table) {
    t.toggle(1500, "Arp On");
    t.choice(1501, "Arp Mode", 4.0);
    t.choice(1502, "Arp Rate Division (Legacy)", 5.0);
    t.int(1503, "Arp Octaves", 1.0, 4.0, "");
    t.def(1504, "Arp Gate", 0.01, 2.0, 0.005, "%", false, Float);
    t.def(1505, "Arp Swing", 0.0, 0.75, 0.005, "%", false, Float);
    t.choice(
        3711,
        "Swing Division",
        (crate::modulation::SWING_DIV_BEATS.len() - 1) as f32,
    );
    t.toggle(1506, "Arp Latch");
    t.int(1507, "Keyboard Transpose", -24.0, 24.0, "st");
    t.choice(1508, "Keyboard Key", 11.0);
    t.choice(1509, "Keyboard Scale", 12.0);
    t.int(1510, "Pitch Bend Up Range", 0.0, 24.0, "st");
    t.int(1511, "Pitch Bend Down Range", 0.0, 24.0, "st");
    t.def(1512, "Pitch Wheel", -1.0, 1.0, 0.001, "", false, Float);
    t.toggle(1513, "Keyboard Hold");
    t.int(1514, "Clip Slot", 0.0, 11.0, "");
    t.choice(1515, "Clip Trigger Mode", 1.0);
    t.choice(1516, "Clip Trigger Octave", crate::seq_rack::TRIG_OCT_MAX as f32);
    t.choice(1517, "Arp Trigger Octave", crate::seq_rack::TRIG_OCT_MAX as f32);
    t.choice(1900, "Arp Shape", (crate::arp::SHAPE_COUNT - 1) as f32);
    t.toggle(1901, "Arp Rate Hz Mode");
    t.choice(1902, "Arp Rate", 6.0);
    t.def(1903, "Arp Rate Hz", 0.1, 50.0, 0.01, "Hz", true, Float);
    t.toggle(1904, "Arp Triplet");
    t.toggle(1905, "Arp Dotted");
    t.int(1906, "Arp Shift", -24.0, 24.0, "st");
    t.int(1907, "Arp Range", 0.0, 8.0, "");
    t.choice(1908, "Arp Range Shape", 17.0);
    t.toggle(1909, "Arp Thru");
    t.int(1910, "Arp Offset", -16.0, 16.0, "");
    t.int(1911, "Arp Repeats", 0.0, 16.0, "");
    t.pct(1912, "Arp Chance", 0.005);
    t.toggle(1913, "Arp Chance Pre");
    t.toggle(1914, "Arp Retrig Launch");
    t.toggle(1915, "Arp Retrig Rate On");
    t.choice(1916, "Arp Retrig Rate", 6.0);
    t.toggle(1917, "Arp Retrig Note");
    t.toggle(1918, "Arp Retrig First");
    t.toggle(1919, "Arp Velocity On");
    t.toggle(1920, "Arp Velocity Retrig");
    t.pct(1921, "Arp Velocity Decay", 0.005);
    t.pct(1922, "Arp Velocity Target", 0.005);
    t.choice(1923, "Arp Launch Quant", 7.0);
    t.int(1924, "Arp Slot", 0.0, 11.0, "");
    let bars16 = crate::clip::CLIP_MAX_SIXTEENTHS as f32;
    t.int(1925, "Clip Loop Start", 0.0, bars16 - 1.0, "");
    t.int(1926, "Clip Loop End", 0.0, bars16, "");
    t.int(1927, "Clip Offset", 0.0, bars16 - 1.0, "");
    t.choice(1928, "Clip Rate Feel", 2.0);
    t.toggle(1929, "Clip On");
    t.int(1930, "Clip Length", 1.0, bars16, "");
    t.choice(1931, "Clip KB Span", 3.0);
    t.int(1932, "Clip Transpose", -24.0, 24.0, "st");
    t.choice(1933, "Clip Mode", 8.0);
    t.choice(1934, "Clip Time", 6.0);
    t.choice(1935, "Clip Rate", 4.0);
    t.choice(1936, "Clip Launch Quant", 7.0);
    t.toggle(1937, "Clip Retrig");
    t.toggle(1938, "Clip Velo Trig");
    t.toggle(1939, "Clip Note Gate");
    for k in 0..crate::clip::CLIP_NOTES {
        let id = crate::seqbank::clip_note_param(k);
        t.int(id, format!("Clip Note {}", k + 1), 0.0, crate::clip::CLIP_NOTE_MAX, "");
    }
    t.choice(5000, "Clip Offset Quant", 5.0);
    t.int(5010, "Arp Pattern Length", 1.0, 64.0, "");
    t.choice(5011, "Arp Pattern Mode", 7.0);
    t.choice(5012, "Arp Pattern Time", 6.0);
    t.choice(5013, "Arp Step Mode", 3.0);
    t.choice(5014, "Arp Wrap", 3.0);
    t.int(5015, "Arp Wrap Pitch", 0.0, 24.0, "st");
    t.int(5016, "Arp Wrap Range", 0.0, 4.0, "");
    t.pct(5017, "Arp Accent", 0.005);
    t.int(5018, "Arp Key Low", 0.0, 127.0, "");
    t.int(5019, "Arp Key High", 0.0, 127.0, "");
    t.int(5020, "Arp Velocity Low", 1.0, 127.0, "");
    t.int(5021, "Arp Velocity High", 1.0, 127.0, "");
    for n in 0..crate::arp::PAT_NOTES as u32 {
        t.int(
            5100 + n,
            format!("Arp Pattern Note {}", n + 1),
            0.0,
            crate::arp::PAT_NOTE_MAX,
            "",
        );
    }
    for n in 0..crate::arp::PAT_STEPS as u32 {
        let (lo, hi) = (-crate::arp::PAT_AUTO_MAX, crate::arp::PAT_AUTO_MAX);
        t.int(5200 + n, format!("Arp Pattern Lane {}", n + 1), lo, hi, "");
    }
    for n in 0..crate::clip::LANE_POINTS as u32 {
        let max = crate::clip::LANE_POINT_MAX;
        t.int(5400 + n, format!("Clip Macro Point {}", n + 1), 0.0, max, "");
    }
    for k in 0..crate::arp::ARP_LANES as u32 {
        t.choice(
            5026 + k,
            format!("Arp Automation Lane {} Target", k + 1),
            (crate::arp::LANE_TARGETS - 1) as f32,
        );
    }
    for n in 0..crate::arp::PAT_STEPS as u32 {
        let max = crate::arp::PAT_LANES_MAX;
        t.int(5300 + n, format!("Arp Automation Step {}", n + 1), 0.0, max, "");
    }
    t.toggle(3500, "Arp Lane On");
    t.int(3501, "Arp Lane Length", 1.0, 32.0, "");
    for n in 0..32 {
        t.int(3504 + n, format!("Arp Lane Step {}", n + 1), 0.0, 262143.0, "");
    }
    for st in 0..32u32 {
        t.int(1600 + st * 2, format!("Clip {} Note", st + 1), -1.0, 127.0, "");
        t.def(
            1601 + st * 2,
            format!("Clip {} Velocity", st + 1),
            0.0,
            1.0,
            0.01,
            "%",
            false,
            Float,
        );
    }
    t.int(1664, "Clip Length (Legacy)", 1.0, 32.0, "");
}

fn eq(t: &mut Table) {
    t.toggle(400, "EQ Enabled");
    t.pct(401, "EQ Dry/Wet", 0.005);
    t.def(402, "EQ Shift", -24.0, 24.0, 0.1, "st", false, Float);
    t.def(403, "EQ Input Gain", -24.0, 24.0, 0.1, "dB", false, Float);
    t.def(404, "EQ Output Gain", -24.0, 24.0, 0.1, "dB", false, Float);
    t.pct(405, "EQ Saturation", 0.005);
    t.pct(406, "EQ Analog", 0.005);
    t.def(407, "EQ Smoothness", 0.0, 20.0, 0.1, "%", false, Float);
    t.pct(408, "EQ Nonlinear Gain", 0.005);
    t.toggle(409, "EQ M/S Mode");
    t.toggle(410, "EQ AGC");
    t.toggle(411, "EQ Safety Limiter");
    t.toggle(412, "EQ HP Enabled");
    t.def(413, "EQ HP Freq", 16.0, 2000.0, 1.0, "Hz", true, Float);
    t.def(414, "EQ HP Slope", 6.0, 120.0, 6.0, "dB/oct", false, Int);
    t.toggle(415, "EQ LP Enabled");
    t.def(416, "EQ LP Freq", 200.0, 20000.0, 1.0, "Hz", true, Float);
    t.def(417, "EQ LP Slope", 6.0, 120.0, 6.0, "dB/oct", false, Int);
    t.toggle(418, "Auto-Listen Active");
    t.def(419, "Auto-Listen Freq", 20.0, 20000.0, 1.0, "Hz", true, Float);
    t.def(420, "Auto-Listen Q", 0.5, 16.0, 0.1, "Q", true, Float);
    t.int(421, "Auto-EQ Max Bands", 1.0, 7.0, "");
    t.toggle(422, "Analyzer Paused");
    for band in 0..7u32 {
        let b = 500 + band * 30;
        let p = format!("Band {}", band + 1);
        t.toggle(b, format!("{p} Enabled"));
        t.choice(b + 1, format!("{p} Filter Type"), 13.0);
        t.def(b + 2, format!("{p} Frequency"), 20.0, 20000.0, 1.0, "Hz", true, Float);
        t.def(b + 3, format!("{p} Gain"), -24.0, 24.0, 0.05, "dB", false, Float);
        t.def(b + 4, format!("{p} Q"), 0.1, 16.0, 0.02, "Q", true, Float);
        t.int(b + 5, format!("{p} Slope"), 1.0, 5.0, "");
        t.choice(b + 6, format!("{p} Channel"), 2.0);
        t.toggle(b + 7, format!("{p} Dyn Enabled"));
        t.def(b + 8, format!("{p} Dynamics"), -24.0, 24.0, 0.05, "dB", false, Float);
        t.def(b + 9, format!("{p} Threshold"), -60.0, 0.0, 0.1, "dB", false, Float);
        t.def(b + 10, format!("{p} Level Gain"), -24.0, 24.0, 0.1, "dB", false, Float);
        t.def(b + 11, format!("{p} Attack"), 0.0, 500.0, 0.5, "ms", false, Float);
        t.def(b + 12, format!("{p} Release"), 0.0, 2000.0, 1.0, "ms", false, Float);
        t.pct(b + 13, format!("{p} Transient Mix"), 0.005);
        t.def(b + 14, format!("{p} RMS"), 0.0, 100.0, 0.5, "ms", false, Float);
        t.def(b + 15, format!("{p} Peak Hold"), 0.0, 200.0, 1.0, "ms", false, Float);
        t.def(b + 16, format!("{p} Det Delay"), 0.0, 50.0, 0.5, "ms", false, Float);
        t.pct(b + 17, format!("{p} Channel Link"), 0.01);
        t.choice(b + 18, format!("{p} Det Mode"), 2.0);
        t.toggle(b + 20, format!("{p} Input Tap"));
        t.choice(b + 21, format!("{p} Transfer Shape"), 2.0);
        t.toggle(b + 22, format!("{p} BP Enabled"));
        t.def(b + 23, format!("{p} BP Freq"), 20.0, 20000.0, 1.0, "Hz", true, Float);
        t.def(b + 24, format!("{p} BP Q"), 0.2, 16.0, 0.05, "Q", true, Float);
        t.def(b + 25, format!("{p} Harm Depth"), -1.0, 1.0, 0.01, "%", false, Float);
        t.toggle(b + 26, format!("{p} Harm Linear"));
        t.def(
            b + 27,
            format!("{p} Harm Semitones"),
            1.0,
            24.0,
            0.1,
            "st",
            false,
            Float,
        );
        t.int(b + 28, format!("{p} Harm Max Count"), 0.0, 6.0, "");
        t.int(b + 29, format!("{p} Harm Grid Mask"), 0.0, 63.0, "");
        t.toggle(710 + band, format!("{p} Harm Dyn By Fund"));
    }
    for m in 0..4u32 {
        let b = 720 + m * 8;
        let p = format!("EQ Mod {}", m + 1);
        t.toggle(b, format!("{p} Enabled"));
        t.choice(b + 1, format!("{p} Mode"), 4.0);
        t.int(b + 2, format!("{p} Target Band"), 0.0, 6.0, "");
        t.choice(b + 3, format!("{p} Target Param"), 3.0);
        t.def(b + 4, format!("{p} Rate"), 0.05, 25.0, 0.05, "Hz", true, Float);
        t.def(b + 5, format!("{p} Depth"), -1.0, 1.0, 0.01, "%", false, Float);
        t.def(b + 6, format!("{p} Pitch Offset"), -24.0, 36.0, 0.5, "st", false, Float);
    }
}

fn companion(t: &mut Table) {
    // Master Soft Clipper (8000..=8003)
    t.def(8000, "Soft Clip Drive", 0.0, 24.0, 0.1, "dB", false, Float);
    t.def(8001, "Soft Clip Threshold", -24.0, 0.0, 0.1, "dB", false, Float);
    t.def(8002, "Soft Clip Post", -24.0, 12.0, 0.1, "dB", false, Float);
    t.pct(8003, "Soft Clip Mix", 0.005);

    // Voice Control & Per-Note Randomizer (8010..=8038)
    t.toggle(8010, "Voice Control On");
    for i in 0..crate::voice_control::VOICE_CONTROL_SLOTS as u32 {
        let n = i + 1;
        t.def(
            8011 + i,
            format!("Voice {n} Detune"),
            -50.0,
            50.0,
            0.5,
            "ct",
            false,
            Float,
        );
        t.def(8019 + i, format!("Voice {n} Pan"), -1.0, 1.0, 0.01, "%", false, Float);
        t.def(8027 + i, format!("Voice {n} Mod"), -64.0, 64.0, 1.0, "", false, Float);
    }
    t.pct(8035, "Per-Note Rand Cutoff", 0.005);
    t.def(8036, "Per-Note Rand Tune", 0.0, 100.0, 0.5, "ct", false, Float);
    t.pct(8037, "Per-Note Rand Pan", 0.005);
    t.def(8038, "Per-Note Rand Volume", 0.0, 12.0, 0.1, "dB", false, Float);

    // Companion Mono Acid Bass (8050..=8058)
    t.choice(8050, "Acid Bass Wave", 1.0);
    t.pct(8051, "Acid Bass Cutoff", 0.005);
    t.pct(8052, "Acid Bass Resonance", 0.005);
    t.pct(8053, "Acid Bass Env Mod", 0.005);
    t.pct(8054, "Acid Bass Decay", 0.005);
    t.pct(8055, "Acid Bass Accent", 0.005);
    t.pct(8056, "Acid Bass Glide", 0.005);
    t.pct(8057, "Acid Bass Level", 0.005);
    t.choice(8058, "Acid Bass Bus", 3.0);

    // 12-Voice Procedural Drum Machine (8100..=8179)
    t.toggle(8100, "Drum Playing");
    t.int(8101, "Drum Active Pattern", 0.0, 7.0, "");
    t.toggle(8102, "Drum Chain Enabled");
    t.int(8103, "Drum Chain Length", 1.0, 8.0, "");
    t.pct(8104, "Drum Level", 0.005);
    t.choice(8105, "Drum Bus", 3.0);
    t.choice(8106, "Drum Kit", 3.0);
    for (v, &name) in crate::drum_machine::DRUM_VOICE_NAMES.iter().enumerate() {
        let base = 8108 + (v as u32) * 6;
        t.pct(base, format!("Drum {name} Trans"), 0.005);
        t.pct(base + 1, format!("Drum {name} Pitch"), 0.005);
        t.pct(base + 2, format!("Drum {name} Bend"), 0.005);
        t.pct(base + 3, format!("Drum {name} Decay"), 0.005);
        t.pct(base + 4, format!("Drum {name} Level"), 0.005);
        t.toggle(base + 5, format!("Drum {name} Mute"));
    }
}

/// Every parameter, sorted by id, with defaults read from an Init patch engine.
pub fn param_table() -> Vec<ParamMeta> {
    let mut t = Table(BTreeMap::new());
    global(&mut t);
    osc_extras(&mut t);
    sample_play(&mut t);
    mixer(&mut t);
    oscillators(&mut t);
    filters_envs_lfos(&mut t);
    fx(&mut t);
    matrix(&mut t);
    arp_clip(&mut t);
    eq(&mut t);
    companion(&mut t);
    let mut init = BassSynthEngine::new(48_000.0);
    init.init_patch();
    t.0.into_values()
        .map(|mut m| {
            m.default = default_override(m.id).unwrap_or_else(|| init.get_param(m.id));
            m
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f32, b: f32, tol: f32) -> bool {
        (a - b).abs() <= tol.max(b.abs() * 1e-5)
    }

    /// Ranges the engine does not clamp to the displayed range.
    fn allowed(m: &ParamMeta, kind: &str) -> bool {
        let dest = m.name.starts_with("Matrix ") && m.name.ends_with(" Dest");
        let pack = m.name.ends_with("Pack Wavetable") || m.name.ends_with("Sample Pack Item");
        // LFO point busses are matrix destinations only: the engine keeps no value for them
        let bus = (crate::modulation::LFO_BUS_PARAM_BASE..crate::modulation::LFO_BUS_PARAM_BASE + 80).contains(&m.id);
        (kind == "max" && dest) || (kind == "wider" && pack) || bus
    }

    #[test]
    fn ranges_match_engine_clamps() {
        let mut e = BassSynthEngine::new(48_000.0);
        e.init_patch();
        let mut bad = Vec::new();
        for m in param_table() {
            let tol = (m.step / 2.0).max(1e-3);
            let mut probe = |v: f32| {
                let was = e.get_param(m.id);
                e.set_param(m.id, v);
                let r = e.get_param(m.id);
                e.set_param(m.id, was);
                r
            };
            let w = (m.max - m.min).max(1.0);
            let checks = [
                ("min", near(probe(m.min), m.min, tol)),
                ("max", near(probe(m.max), m.max, tol)),
                (
                    "wider",
                    probe(m.min - w) >= m.min - tol && probe(m.max + w) <= m.max + tol,
                ),
            ];
            for (kind, ok) in checks {
                if !ok && !allowed(&m, kind) {
                    bad.push(format!("{} {} {kind} [{}, {}]", m.id, m.name, m.min, m.max));
                }
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    #[test]
    fn covers_patch_ids_and_defaults_fit_ranges() {
        let table = param_table();
        let ids: std::collections::BTreeSet<u32> = table.iter().map(|m| m.id).collect();
        assert!(ids.len() > 2100, "{}", ids.len());
        for m in &table {
            assert!(m.min <= m.max, "{} {}", m.id, m.name);
            assert!(!m.name.is_empty());
            assert!(UNITS.contains(&m.unit), "{} unit {}", m.id, m.unit);
            assert!(
                m.default >= m.min - 1e-3 && m.default <= m.max + 1e-3 || default_override(m.id).is_some(),
                "{} {} default {} outside [{}, {}]",
                m.id,
                m.name,
                m.default,
                m.min,
                m.max
            );
        }
        for id in [0, 106, 182, 1440, 2072, 2600, 2823, 3702] {
            assert!(ids.contains(&id), "{id}");
        }
        assert!(crate::patch::patch_param_ids().filter(|id| ids.contains(id)).count() > 2100);
    }

    #[test]
    fn phase_params_are_labelled_in_engine_units() {
        let table = param_table();
        for id in [111u32, 237, 2104, 2108] {
            let m = table.iter().find(|m| m.id == id).unwrap();
            assert_eq!((m.min, m.max), (0.0, 1.0), "{}", m.name);
            assert_eq!(m.unit, "%", "{} is consumed as a 0..1 cycle fraction", m.name);
        }
    }

    #[test]
    fn lfo_rate_follows_the_knob_curve() {
        use crate::modulation::{lfo_rate_from_knob, lfo_rate_knob};
        for id in [233u32, 263, 1103, 1153] {
            let m = meta(id).unwrap();
            assert!(m.name.ends_with(" Rate"), "{}", m.name);
            assert!(
                near(from_norm(m, 0.5), 6.259_375, 1e-3),
                "{} at half travel is {}",
                m.name,
                from_norm(m, 0.5)
            );
            for n in [0.0, 0.1, 0.37, 0.5, 0.9, 1.0] {
                assert!(near(from_norm(m, n), lfo_rate_from_knob(n), 1e-4));
                assert!(near(to_norm(m, from_norm(m, n)), n, 1e-4));
            }
            for hz in [0.01, 0.5, 6.0, 50.0, 100.0] {
                assert!(near(to_norm(m, hz), lfo_rate_knob(hz), 1e-5));
            }
        }
    }

    #[test]
    fn matrix_dest_range_reaches_and_round_trips_every_destination() {
        let table = param_table();
        let dest = meta(matrix_param(0, 1)).unwrap();
        let mut e = BassSynthEngine::new(48_000.0);
        let mut n = 0;
        for m in table.iter().filter(|m| crate::modulation::is_mod_dest(m.id)) {
            assert!(
                (m.id as f32) <= dest.max,
                "{} {} is past the DEST range {}",
                m.id,
                m.name,
                dest.max
            );
            for s in [0, 40] {
                e.set_param(matrix_param(s, 1), m.id as f32);
                assert_eq!(e.get_param(matrix_param(s, 1)), m.id as f32, "{} {}", m.id, m.name);
            }
            n += 1;
        }
        assert!(n > 500, "{n}");
        assert_eq!(dest.max as u32, last_mod_dest());
        assert!(last_mod_dest() >= crate::envelope::extra_id(3, crate::envelope::X_END));
    }

    #[test]
    fn parameter_names_are_unique() {
        let mut seen = std::collections::HashMap::new();
        for m in param_table() {
            if let Some(other) = seen.insert(m.name.to_lowercase(), m.id) {
                panic!("{} and {other} are both called {}", m.id, m.name);
            }
        }
    }

    #[test]
    fn step_clip_reset_clears_the_step() {
        let t = param_table();
        let get = |id| t.iter().find(|m| m.id == id).unwrap().default;
        assert_eq!(get(1600), -1.0);
        assert_eq!(get(1601), 0.9);
        let mut init = BassSynthEngine::new(48_000.0);
        init.init_patch();
        assert_eq!(get(0), init.get_param(0));
    }
}

//! Reference preset parameter tree -> engine parameter ids. Declarative tables first, the walker after
//! them. The file stores only values that differ from the reference synth's defaults, so every mapped
//! key carries that default and is written even when absent. Stored keys nothing consumes are reported
//! as unsupported, so the report covers the whole file.

use super::fm;
use super::fxp;
use super::report::Report;
use super::value::{jclamp, jmax, jmin, js_num, js_num3, js_round, Map, Value};
use crate::assets::{embedded_frames, wavetable::Frames};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use bass_synth_dsp::envelope;
use bass_synth_dsp::filter::FILTER_TYPE_INFO;
use bass_synth_dsp::fx::{reverb, FX_REV, X2_FX_REV};
use bass_synth_dsp::matrix::{import_source, MOD_CURVE_POINTS};
use bass_synth_dsp::modulation::{
    is_mod_dest, lfo_param_id, mod_slot_param_id, LFO_KNOB_MAX_HZ, LFO_MIN_HZ, MOD_SLOT_AUX_CURVE_BASE,
    MOD_SLOT_AUX_CURVE_BASE_HI, NUM_LFOS, NUM_MACROS, NUM_MOD_SLOTS,
};
use bass_synth_dsp::osc::WarpMode;

pub struct Sample {
    pub osc: usize,
    pub pcm: Vec<f32>,
    pub rate: f64,
}

/// One LFO graph point: x, y (0 at the bottom), curve -1..1.
pub type Point = [f64; 3];

/// A duplicate FX rack slot mapped to an independent copy (`FXS` patch line).
#[derive(Clone, Debug, PartialEq)]
pub struct FxCopy {
    pub kind: u8,
    pub bus: u8,
    pub after: u8,
    pub params: Vec<(u32, f64)>,
}

#[derive(Default)]
pub struct Mapped {
    pub params: Vec<(u32, f64)>,
    pub graphs: Vec<(usize, Vec<Point>)>,
    /// (matrix slot, aux, x/y/tension points) of a row's custom source or aux curve.
    pub curves: Vec<(usize, bool, Vec<Point>)>,
    /// Duplicate FX instances mapped to `SlotRack::copies` (`FXS` lines).
    pub fx_copies: Vec<FxCopy>,
    /// (oscillator, the table's frames at their own count, up to 256)
    pub wavetables: Vec<(usize, Frames)>,
    pub samples: Vec<Sample>,
    /// (oscillator, path) of each table the preset names that no built-in table is.
    pub missing_tables: Vec<(usize, String)>,
    pub report: Report,
}

impl Mapped {
    /// Finite values only; a later value for the same id replaces the earlier one.
    pub fn set(&mut self, id: u32, v: f64) {
        if v.is_finite() {
            self.put(id, v);
        }
    }

    pub fn put(&mut self, id: u32, v: f64) {
        match self.params.iter_mut().find(|p| p.0 == id) {
            Some(p) => p.1 = v,
            None => self.params.push((id, v)),
        }
    }

    pub fn get(&self, id: u32) -> Option<f64> {
        self.params.iter().find(|p| p.0 == id).map(|p| p.1)
    }

    fn applied(&mut self) {
        self.report.applied();
    }

    fn approx(&mut self, path: &str, note: impl Into<String>) {
        self.report.approx(path, note.into());
    }

    fn unsupported(&mut self, path: &str, note: impl Into<String>) {
        self.report.unsupported(path, note.into());
    }

    /// Patch lines (`M<C|A><slot>=...`) for the imported matrix curves, the text `import_patch` reads.
    pub fn curve_lines(&self) -> Vec<String> {
        self.curves
            .iter()
            .map(|(slot, aux, pts)| {
                let mut s = format!("M{}{}=1,0,0,0,0,0", if *aux { 'A' } else { 'C' }, slot);
                for p in pts {
                    s.push_str(&format!(";{},{},{}", p[0], p[1], p[2]));
                }
                s
            })
            .collect()
    }

    /// Patch lines (`FXS<i>=kind,bus,after,id:value,...`) for duplicate FX instances.
    pub fn fx_copy_lines(&self) -> Vec<String> {
        use bass_synth_dsp::fx::slots::{kind_ids, LINE_PREFIX};
        self.fx_copies
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let mut s = format!("{LINE_PREFIX}{i}={},{},{}", c.kind, c.bus, c.after);
                for id in kind_ids(c.kind) {
                    if let Some(&(_, v)) = c.params.iter().find(|p| p.0 == id) {
                        s.push_str(&format!(",{}:{}", id, v as f32));
                    }
                }
                s
            })
            .collect()
    }
}

// ---------- value transforms ----------

pub enum Res {
    No,
    V(f64),
    A(f64, String),
}

type Fx = fn(&Value, &Map) -> Res;

fn pct(v: &Value, _: &Map) -> Res {
    Res::V(v.num() / 100.0)
}

fn boolv(v: &Value, _: &Map) -> Res {
    Res::V(if v.num() >= 0.5 { 1.0 } else { 0.0 })
}

fn abs_pct(v: &Value, _: &Map) -> Res {
    let x = v.num();
    if x < 0.0 {
        Res::A(-x / 100.0, "negative value mirrored (our control is one-sided)".into())
    } else {
        Res::V(x / 100.0)
    }
}

fn deg(v: &Value, _: &Map) -> Res {
    Res::V((((v.num() % 360.0) + 360.0) % 360.0) / 360.0)
}

fn ct(v: f64, lo: f64, hi: f64, what: &str) -> Res {
    if v < lo - 1e-9 || v > hi + 1e-9 {
        Res::A(
            jclamp(v, lo, hi),
            format!("{} clamped to {}..{}", what, js_num(lo), js_num(hi)),
        )
    } else {
        Res::V(v)
    }
}

fn round_ct(v: &Value, lo: f64, hi: f64, what: &str) -> Res {
    ct(js_round(v.num()), lo, hi, what)
}

fn approx(v: f64, note: &str) -> Res {
    Res::A(v, note.into())
}

/// Normalised cutoff of the reference filters: 0.5 = 425 Hz, MIDI note 0 .. 22.05 kHz.
pub fn ref_cutoff_hz(x: f64) -> f64 {
    8.1758 * fm::pow(22050.0 / 8.1758, jmin(1.0, jmax(0.0, x)))
}

/// Octaves the reference normalized cutoff spans: log2(22050 / 8.1758).
/// Top of the compressor makeup param; the engine stops the compressor modes lower.
const COMP_MAKEUP_TOP_DB: f64 = bass_synth_dsp::fx::FX_EXT[bass_synth_dsp::fx::X_CMP + 5].1 as f64;
const REF_CUTOFF_OCT: f64 = 11.397_131_130_462_9;

fn level_db(v: f64, lo: f64, hi: f64) -> f64 {
    if v > 0.0 {
        jmax(lo, jmin(hi, 40.0 * fm::log10(2.0 * v)))
    } else {
        lo
    }
}

fn cutoff(v: &Value, _: &Map) -> Res {
    ct(ref_cutoff_hz(v.num()), 20.0, 20000.0, "cutoff")
}

// ---------- enum tables: (name, our value, exact) ----------

type Enum = &'static [(&'static str, f64, bool)];

fn lookup(table: Enum, v: &Value) -> Option<(f64, bool)> {
    let s = v.as_str()?;
    table.iter().find(|e| e.0 == s).map(|e| (e.1, e.2))
}

fn en(table: Enum, what: &str, v: &Value) -> Res {
    match lookup(table, v) {
        None => Res::No,
        Some((x, true)) => Res::V(x),
        Some((x, false)) => Res::A(x, format!("{} \"{}\" mapped to the nearest one", what, v.js_string())),
    }
}

/// Filter types: (reference name, our filter type index, exact).
pub const REF_FILTER_TYPES: &[(&str, u8, bool)] = &[
    ("MgL6", 87, true),
    ("MgL12", 88, true),
    ("MgL18", 89, true),
    ("MgL24", 90, true),
    ("L6", 22, true),
    ("L12", 2, true),
    ("L18", 23, true),
    ("L24", 3, true),
    ("H6", 24, true),
    ("H12", 4, true),
    ("H18", 25, true),
    ("H24", 12, true),
    ("B12", 5, true),
    ("BP12", 5, true),
    ("B24", 13, true),
    ("BP24", 13, true),
    ("N12", 6, true),
    ("N24", 26, true),
    ("P12", 7, true),
    ("P24", 27, true),
    ("LadderAcid", 83, true),
    ("LadderMg", 76, true),
    ("LadderEMS", 77, true),
    ("DirtyMg", 78, true),
    ("ZDF_A", 79, false),
    ("Scream", 85, true),
    ("Scream3BP", 72, false),
    ("Combs", 59, true),
    ("CombH6P", 46, false),
    ("CombHL6P", 49, true),
    ("FlangeHL6P", 50, true),
    ("Phase48HL6P", 51, false),
    ("LB12", 29, false),
    ("LBH12", 15, true),
    ("Formant", 84, false),
    ("RingMod", 86, false),
    ("SampHold", 17, false),
    ("Exp", 81, false),
    ("Wsp", 73, true),
    ("ADD_BASS", 64, true),
    ("CombL6P", 43, true),
    ("FlangeL6P", 44, true),
    ("PhaseL6P", 45, true),
    ("CombH6P2", 46, true),
    ("FlangeH6P", 47, true),
    ("PhaseH6P", 48, true),
    ("Phase48L6P", 45, false),
    ("Phase48H6P", 48, false),
    ("LH12", 28, true),
    ("LP12", 30, true),
    ("LN12", 31, true),
    ("HB12", 32, true),
    ("HP12", 33, true),
    ("HN12", 34, true),
    ("BP12x2", 35, true),
    ("BN12", 36, true),
    ("PP12", 37, true),
    ("PN12", 38, true),
    ("NN12", 39, true),
    ("LPH12", 40, true),
    ("LNH12", 41, true),
    ("BPN12", 42, true),
    ("LowEQ6", 52, true),
    ("LowEQ12", 53, true),
    ("BandEQ12", 54, true),
    ("HighEQ6", 55, true),
    ("HighEQ12", 56, true),
    ("RingModx2", 57, true),
    ("SampHoldNeg", 58, true),
    ("Allpasses", 60, true),
    ("Reverb", 61, true),
    ("FrenchLP", 62, true),
    ("GermanLP", 63, true),
    ("FormantII", 65, true),
    ("FormantIII", 66, true),
    ("Bandreject", 67, true),
    ("DJMixer", 74, true),
    ("Diffusor", 75, true),
    ("Comb2", 80, true),
    ("ExpBPF", 82, true),
];

fn alnum_lower(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn contains_ci(hay: &str, needles: &[&str]) -> bool {
    let h = hay.to_lowercase();
    needles.iter().any(|n| h.contains(n))
}

pub fn ref_filter_type(v: &Value) -> Res {
    let s = v.js_string();
    let hit = REF_FILTER_TYPES.iter().find(|e| v.as_str() == Some(e.0));
    if let Some(&(_, t, exact)) = hit {
        return if exact {
            Res::V(t as f64)
        } else {
            Res::A(t as f64, format!("filter type \"{}\" mapped to the nearest type", s))
        };
    }
    // Comb, flange and phase types come in pairs: P with positive feedback, N with negative.
    if let Some(base) = s.strip_suffix('N') {
        let pos = format!("{}P", base);
        if let Some(&(_, t, _)) = REF_FILTER_TYPES.iter().find(|e| e.0 == pos) {
            return Res::A(
                t as f64,
                format!("filter type \"{}\": negative feedback has no equivalent", s),
            );
        }
    }
    let key = alnum_lower(&s);
    if !key.is_empty() {
        // A name the current menu and the Legacy group share picks the current type
        let hit = FILTER_TYPE_INFO
            .iter()
            .enumerate()
            .filter(|(_, t)| alnum_lower(t.name) == key)
            .min_by_key(|(_, t)| t.group == "Legacy")
            .map(|(i, _)| i);
        if let Some(i) = hit {
            return Res::A(i as f64, format!("filter type \"{}\" matched by name", s));
        }
    }
    let slope = if s.contains("24") || s.contains("4P") {
        24
    } else if s.contains("18") {
        18
    } else if s.contains('6') {
        6
    } else {
        12
    };
    let col = match slope {
        6 => 0,
        12 => 1,
        18 => 2,
        _ => 3,
    };
    let kind = if s.starts_with(['H', 'h']) || contains_ci(&s, &["high"]) {
        [24, 4, 25, 12]
    } else if s.starts_with(['B', 'b']) || contains_ci(&s, &["band"]) {
        [5, 5, 13, 13]
    } else {
        [87, 88, 89, 90]
    };
    Res::A(
        kind[col] as f64,
        format!("unknown filter type \"{}\" mapped to the nearest slope", s),
    )
}

const REF_WARP_MODES: Enum = &[
    ("kNone", 0.0, true),
    ("kOff", 0.0, true),
    ("kSync", 1.0, true),
    ("kBendPos", 2.0, true),
    ("kBendNeg", 3.0, true),
    ("kBendPosNeg", 4.0, true),
    ("kPWM", 5.0, true),
    ("kASYMPos", 6.0, true),
    ("kASYMNeg", 7.0, true),
    ("kASYMPosNeg", 16.0, true),
    ("kFlip", 8.0, true),
    ("kMirror", 9.0, true),
    ("kQuantize", 10.0, true),
    ("kRemap1", 34.0, false),
    ("kRemap2", 35.0, false),
    ("kRemap3", 33.0, false),
    ("kRemap4", 36.0, false),
    ("kFM_OSC", 11.0, false),
    ("kFM_OSC2", 11.0, false),
    ("kFM_NOISE", 11.0, false),
    ("kFM_SUB", 11.0, false),
    ("kFM_FILT1", 11.0, false),
    ("kFM_FILT2", 11.0, false),
    ("kFMP_OSC", 11.0, false),
    ("kFMX_OSC", 11.0, false),
    ("kPD_OSC", 12.0, false),
    ("kPD_NOISE", 12.0, false),
    ("kPD_SUB", 12.0, false),
    ("kPD_FILT1", 12.0, false),
    ("kPD_FILT2", 12.0, false),
    ("kSelfPD", 12.0, false),
    ("kAM_OSC", 13.0, false),
    ("kAM_OSC2", 13.0, false),
    ("kAM_NOISE", 13.0, false),
    ("kAM_SUB", 13.0, false),
    ("kRM_OSC", 14.0, false),
    ("kRM_OSC2", 14.0, false),
    ("kRM_NOISE", 14.0, false),
    ("kRM_SUB", 14.0, false),
    ("kFilterLPF", 18.0, true),
    ("kFilterHPF", 19.0, true),
    ("kDistTube", 20.0, true),
    ("kDistSoftClip", 21.0, true),
    ("kDistHardClip", 22.0, true),
    ("kDistDiode1", 23.0, true),
    ("kDistDiode2", 24.0, true),
    ("kDistLinFold", 25.0, true),
    ("kDistSinFold", 15.0, true),
    ("kDistZeroSquare", 26.0, true),
    ("kDistAsym", 27.0, true),
    ("kDistRectify", 28.0, true),
    ("kDistSineShaper", 29.0, true),
    ("kDistStompBox", 30.0, true),
    ("kDistTapeSat", 31.0, true),
    ("kDistSoftSat", 32.0, true),
    ("kEvenOdd", 17.0, true),
];
/// Warp menu value -> our warp mode. Remap 1, 2 and 4 are our same modes, but their drawn curve is not imported.
fn warp_mode(v: &Value) -> Res {
    match lookup(REF_WARP_MODES, v) {
        Some((x, _)) if WarpMode::from_u8(x as u8).draws_remap() => Res::A(
            x,
            format!(
                "warp mode \"{}\": its drawn curve is not imported, the default curve plays",
                v.js_string()
            ),
        ),
        _ => en(REF_WARP_MODES, "warp mode", v),
    }
}

const REF_UNISON_STACKS: Enum = &[
    ("kNone", 0.0, true),
    ("kOctave1", 1.0, true),
    ("kOctave2", 2.0, true),
    ("kOctave3", 3.0, true),
    ("kOctaveFifth1", 4.0, true),
    ("kOctaveFifth2", 5.0, true),
    ("kOctaveFifth3", 6.0, true),
    ("kCenter12", 7.0, true),
    ("kCenter24", 8.0, true),
];
const REF_DETUNE_MODES: Enum = &[
    ("kDetuneLinear", 0.0, true),
    ("kDetuneSuper", 1.0, true),
    ("kDetuneExp", 2.0, true),
    ("kDetuneInv", 3.0, true),
    ("kDetuneRandom", 4.0, true),
];
const REF_SUB_SHAPES: Enum = &[
    ("kSine", 0.0, true),
    ("kTriangle", 1.0, true),
    ("kSaw", 2.0, true),
    ("kSquare", 3.0, true),
    ("kPulse", 4.0, true),
    ("kRoundRect", 5.0, true),
];
const REF_OSC_TYPES: Enum = &[
    ("kOsc_WT", 0.0, true),
    ("kOsc_Wavetable", 0.0, true),
    ("kOsc_Sample", 1.0, true),
    ("kOsc_Granular", 2.0, true),
    ("kOsc_Spectral", 3.0, true),
    ("kOsc_MultiSample", 4.0, true),
];
const REF_LOOP_MODES: Enum = &[
    ("kOneShot", 1.0, true),
    ("kForward", 2.0, true),
    ("kReverse", 3.0, true),
    ("kPingPong", 4.0, true),
    ("kTailed", 2.0, false),
];
const REF_GRAIN_WINDOWS: Enum = &[
    ("kWindowHann", 0.0, true),
    ("kWindowWelch", 1.0, true),
    ("kWindowGaussian", 2.0, true),
    ("kWindowBlackmanHarris", 3.0, true),
    ("kWindowSinc", 4.0, true),
    ("kWindowTukey", 5.0, true),
    ("kWindowTriangle", 6.0, true),
    ("kWindowTrapezoid", 7.0, true),
];
const REF_LFO_TYPES: Enum = &[
    ("Normal", 0.0, true),
    ("Lorenz", 1.0, true),
    ("Rossler", 2.0, true),
    ("RandomSH", 3.0, true),
    ("Path", 4.0, false),
];
const REF_LFO_MODES: Enum = &[
    ("Free", 0.0, true),
    ("Retrig", 1.0, true),
    ("Trig", 1.0, true),
    ("Envelope", 2.0, true),
];
const REF_DIST_MODES: Enum = &[
    ("kTube", 0.0, true),
    ("kSoftClip", 1.0, true),
    ("kHardClip", 2.0, true),
    ("kDiode1", 3.0, true),
    ("kDiode2", 3.0, false),
    ("kLinFold", 6.0, true),
    ("kSinFold", 4.0, false),
    ("kZeroSquare", 7.0, true),
    ("kDownsample", 8.0, true),
    ("kAsym", 9.0, true),
    ("kRectify", 10.0, true),
    ("kSineShaper", 11.0, true),
    ("kTapeSat", 0.0, false),
    ("kSoftSat", 1.0, false),
    ("kOverdrive", 0.0, false),
    ("kStompBox", 2.0, false),
];

// ---------- our id layout (matrix and LFO ids come from the engine) ----------

pub fn osc_id(o: usize, k: u32) -> u32 {
    100 + 20 * o as u32 + k
}
fn smp_id(o: usize, k: u32) -> u32 {
    2200 + 12 * o as u32 + k
}
fn pnl_id(o: usize, k: u32) -> u32 {
    2500 + 20 * o as u32 + k
}
fn env_id(e: usize, k: u32) -> u32 {
    (if e < 3 { 200 + 10 * e as u32 } else { 290 }) + k
}
fn lfox_id(l: usize, k: u32) -> u32 {
    1700 + 8 * l as u32 + k
}
fn mtx_aux_curve_id(s: usize) -> u32 {
    if s < 32 {
        MOD_SLOT_AUX_CURVE_BASE + s as u32
    } else {
        MOD_SLOT_AUX_CURVE_BASE_HI + (s - 32) as u32
    }
}
/// Reference routing slot (A, B, C, Noise, Sub, F1, F2) -> our mixer channel.
const MIX_CH: [u32; 7] = [1, 2, 3, 4, 0, 5, 6];

// ---------- per-module key tables ----------

#[derive(Clone, Copy)]
enum Def {
    /// Only written when the key is stored.
    No,
    N(f64),
    S(&'static str),
    /// 1 for the first oscillator, 0 for the others.
    FirstOn,
    /// One default per module index (the last one for the rest).
    PerIndex(&'static [f64]),
}

struct K {
    key: &'static str,
    id: Option<fn(usize) -> u32>,
    fx: Fx,
    def: Def,
}

const fn k(key: &'static str, id: fn(usize) -> u32, fx: Fx, def: Def) -> K {
    K {
        key,
        id: Some(id),
        fx,
        def,
    }
}

const fn k_none(key: &'static str, fx: Fx, def: Def) -> K {
    K { key, id: None, fx, def }
}

static OSC_KEYS: [K; 21] = [
    k("kParamEnable", |o| osc_id(o, 0), boolv, Def::FirstOn),
    k(
        "kParamVolume",
        |o| osc_id(o, 18),
        |v, _| ct(v.num() * v.num(), 0.0, 1.25, "level"),
        Def::N(0.75),
    ),
    k("kParamPan", |o| osc_id(o, 17), pct, Def::N(0.0)),
    k(
        "kParamOctave",
        |o| osc_id(o, 3),
        |v, _| round_ct(v, -4.0, 4.0, "octave"),
        Def::N(0.0),
    ),
    k(
        "kParamUnison",
        |o| osc_id(o, 7),
        |v, _| round_ct(v, 1.0, 16.0, "unison"),
        Def::N(1.0),
    ),
    k(
        "kParamDetune",
        |o| osc_id(o, 8),
        |v, _| ct(v.num(), 0.0, 1.0, "detune"),
        Def::N(0.25),
    ),
    k("kParamDetuneWid", |o| osc_id(o, 9), pct, Def::N(75.0)),
    k(
        "kParamUnisonStereo",
        |o| osc_id(o, 10),
        |v, _| ct(v.num() / 100.0, 0.0, 1.0, "width"),
        Def::N(100.0),
    ),
    k(
        "kParamDetuneMode",
        |o| pnl_id(o, 1),
        |v, _| en(REF_DETUNE_MODES, "", v),
        Def::S("kDetuneLinear"),
    ),
    k(
        "kParamUnisonStack",
        |o| 1810 + o as u32,
        |v, _| en(REF_UNISON_STACKS, "", v),
        Def::S("kNone"),
    ),
    k("kParamUnisonSpan", |o| pnl_id(o, 7), abs_pct, Def::N(0.0)),
    k("kParamUnisonWarp", |o| pnl_id(o, 4), abs_pct, Def::N(0.0)),
    k("kParamUnisonWarp2", |o| pnl_id(o, 5), abs_pct, Def::N(0.0)),
    k("kParamRandomStart", |o| pnl_id(o, 6), pct, Def::N(0.0)),
    k(
        "kParamScanRate",
        |o| pnl_id(o, 0),
        |v, _| ct(v.num() / 100.0, -2.0, 2.0, "scan rate"),
        Def::N(100.0),
    ),
    k("kParamStart", |o| smp_id(o, 0), pct, Def::N(0.0)),
    k("kParamEnd", |o| smp_id(o, 1), pct, Def::N(100.0)),
    k("kParamLoopStart", |o| smp_id(o, 3), pct, Def::N(0.0)),
    k("kParamLoopEnd", |o| smp_id(o, 4), pct, Def::N(100.0)),
    k(
        "kParamLoopMode",
        |o| smp_id(o, 2),
        |v, _| en(REF_LOOP_MODES, "loop mode", v),
        Def::S("kOneShot"),
    ),
    k("kParamPitchTrack", |o| smp_id(o, 6), boolv, Def::N(1.0)),
];
static WT_KEYS: [K; 7] = [
    k(
        "kParamWarp",
        |o| osc_id(o, 14),
        |v, _| ct(v.num(), 0.0, 1.0, "warp"),
        Def::N(0.0),
    ),
    k(
        "kParamWarp2",
        |o| osc_id(o, 16),
        |v, _| ct(v.num(), 0.0, 1.0, "warp 2"),
        Def::N(0.0),
    ),
    k(
        "kParamWarpMenu",
        |o| osc_id(o, 13),
        |v, _| warp_mode(v),
        Def::S("kNone"),
    ),
    k(
        "kParamWarpMenu2",
        |o| osc_id(o, 15),
        |v, _| warp_mode(v),
        Def::S("kNone"),
    ),
    k("kParamInitialPhase", |o| osc_id(o, 11), deg, Def::N(0.0)),
    k("kParamRandomPhase", |o| osc_id(o, 12), pct, Def::N(100.0)),
    k("kParamUnisonWTPos", |o| pnl_id(o, 3), abs_pct, Def::N(0.0)),
];
static GRAIN_KEYS: [K; 8] = [
    k(
        "kParamDensity",
        |o| pnl_id(o, 8),
        |v, _| ct(v.num(), 0.5, 500.0, "density"),
        Def::No,
    ),
    k(
        "kParamGrainLength",
        |o| pnl_id(o, 9),
        |v, _| ct(v.num() * 1000.0, 2.0, 2000.0, "grain length"),
        Def::No,
    ),
    k("kParamRandomOffset", |o| pnl_id(o, 10), pct, Def::N(0.0)),
    k("kParamRandomDir", |o| pnl_id(o, 11), pct, Def::N(0.0)),
    k("kParamRandomGrainLength", |o| pnl_id(o, 13), pct, Def::N(0.0)),
    k("kParamRandomPan", |o| pnl_id(o, 14), pct, Def::N(0.0)),
    k("kParamRandomGain", |o| pnl_id(o, 15), pct, Def::N(0.0)),
    k(
        "kParamWindowShape",
        |o| pnl_id(o, 16),
        |v, _| en(REF_GRAIN_WINDOWS, "", v),
        Def::S("kWindowHann"),
    ),
];
static SPECTRAL_KEYS: [K; 1] = [k("kParamSpecFltWetDry", |o| pnl_id(o, 19), pct, Def::N(100.0))];
static SUB_KEYS: [K; 4] = [
    k("kParamEnable", |_| 160, boolv, Def::N(0.0)),
    k(
        "kParamVolume",
        |_| 163,
        |v, _| ct(v.num() * v.num(), 0.0, 1.25, "level"),
        Def::N(0.75),
    ),
    k("kParamPan", |_| 164, pct, Def::N(0.0)),
    k(
        "kParamOctave",
        |_| 162,
        |v, _| round_ct(v, -3.0, 2.0, "sub octave"),
        Def::N(0.0),
    ),
];
static NOISE_KEYS: [K; 2] = [
    k("kParamEnable", |_| 170, boolv, Def::N(0.0)),
    k(
        "kParamVolume",
        |_| 172,
        |v, _| ct(v.num() * v.num(), 0.0, 1.0, "level"),
        Def::N(0.25),
    ),
];
static FILTER_KEYS: [K; 9] = [
    k("kParamEnable", |f| 180 + 10 * f as u32, boolv, Def::N(0.0)),
    k(
        "kParamType",
        |f| 181 + 10 * f as u32,
        |v, _| ref_filter_type(v),
        Def::S("MgL12"),
    ),
    k("kParamFreq", |f| 182 + 10 * f as u32, cutoff, Def::N(0.5)),
    k(
        "kParamReso",
        |f| 183 + 10 * f as u32,
        |v, _| ct(v.num() / 100.0, 0.0, 0.98, "resonance"),
        Def::N(10.0),
    ),
    k("kParamDrive", |f| 184 + 10 * f as u32, pct, Def::N(0.0)),
    k("kParamVar", |f| 185 + 10 * f as u32, pct, Def::N(0.0)),
    k("kParamWet", |f| 186 + 10 * f as u32, pct, Def::N(100.0)),
    k("kParamKeyTrack", |f| 187 + 10 * f as u32, boolv, Def::N(0.0)),
    k(
        "kParamLevelOut",
        |f| 2330 + f as u32,
        |v, _| approx(level_db(v.num(), -36.0, f64::INFINITY), LEVEL_LAW_NOTE),
        Def::N(0.5),
    ),
];

const ENV_TIME_MAX: f64 = envelope::TIME_MAX_MS as f64;
fn env_time(v: &Value, what: &str) -> Res {
    ct(v.num() * 1000.0, 0.0, ENV_TIME_MAX, what)
}

/// Envelope attack when the key is absent: the reference Init, ENV 1 1.0 ms (manual p.184), others 0.5 ms.
const ENV_ATTACK_DEFAULT: [f64; 2] = [0.001, 0.0005];
/// Tempo the stored times are read at when BPM sync is on.
const ENV_SYNC_BPM: f32 = 120.0;

/// Envelopes follow the reference model: seconds become ms on the same 0..32 s range, curves stay 0..100.
static ENV_KEYS: [K; 12] = [
    k(
        "kParamAttack",
        |e| env_id(e, 0),
        |v, _| env_time(v, "attack ms"),
        Def::PerIndex(&ENV_ATTACK_DEFAULT),
    ),
    k(
        "kParamHold",
        |e| env_id(e, 1),
        |v, _| env_time(v, "hold ms"),
        Def::N(0.0),
    ),
    k(
        "kParamDecay",
        |e| env_id(e, 2),
        |v, _| env_time(v, "decay ms"),
        Def::N(1.0),
    ),
    k(
        "kParamSustain",
        |e| env_id(e, 3),
        |v, _| ct(v.num(), 0.0, 1.0, "sustain"),
        Def::N(1.0),
    ),
    k(
        "kParamRelease",
        |e| env_id(e, 4),
        |v, _| env_time(v, "release ms"),
        Def::N(0.015),
    ),
    k(
        "kParamCurve1",
        |e| envelope::curve_id(e, 0),
        |v, _| ct(v.num(), 0.0, 100.0, "attack curve"),
        Def::N(envelope::CURVE_LINEAR as f64),
    ),
    k(
        "kParamCurve2",
        |e| envelope::curve_id(e, 1),
        |v, _| ct(v.num(), 0.0, 100.0, "decay curve"),
        Def::N(envelope::CURVE_FALL_DEFAULT as f64),
    ),
    k(
        "kParamCurve3",
        |e| envelope::curve_id(e, 2),
        |v, _| ct(v.num(), 0.0, 100.0, "release curve"),
        Def::N(envelope::CURVE_FALL_DEFAULT as f64),
    ),
    k(
        "kParamStart",
        |e| envelope::extra_id(e, envelope::X_START),
        |v, _| ct(v.num(), 0.0, 1.0, "start level"),
        Def::N(0.0),
    ),
    k(
        "kParamEnd",
        |e| envelope::extra_id(e, envelope::X_END),
        |v, _| ct(v.num(), 0.0, 1.0, "end level"),
        Def::N(0.0),
    ),
    k("kParamLegatoInverted", |e| 1806 + e as u32, boolv, Def::N(0.0)),
    k(
        "kParamVoiceStealRestart",
        |e| envelope::extra_id(e, envelope::X_STEAL),
        boolv,
        Def::N(0.0),
    ),
];
static LFO_KEYS: [K; 8] = [
    k(
        "kParamType",
        |l| lfo_param_id(l, 0),
        |v, _| en(REF_LFO_TYPES, "LFO type", v),
        Def::S("Normal"),
    ),
    k(
        "kParamMode",
        |l| lfo_param_id(l, 2),
        |v, _| en(REF_LFO_MODES, "", v),
        Def::S("Retrig"),
    ),
    k("kParamSmooth", |l| lfo_param_id(l, 6), pct, Def::N(0.0)),
    k("kParamPhase", |l| lfo_param_id(l, 7), deg, Def::N(0.0)),
    k(
        "kParamDelay",
        |l| lfo_param_id(l, 8),
        |v, _| ct(v.num() * 1000.0, 0.0, 2000.0, "LFO delay ms"),
        Def::N(0.0),
    ),
    k(
        "kParamRise",
        |l| lfo_param_id(l, 9),
        |v, _| ct(v.num() * 1000.0, 0.0, 4000.0, "LFO rise ms"),
        Def::N(0.0),
    ),
    k(
        "kParamDirection",
        |l| lfox_id(l, 0),
        |v, _| round_ct(v, 0.0, 2.0, "direction"),
        Def::N(0.0),
    ),
    k("kParamMono", |l| lfox_id(l, 1), boolv, Def::N(0.0)),
];
static GLOBAL_KEYS: [K; 9] = [
    k("kParamMonoToggle", |_| 2, boolv, Def::N(0.0)),
    k("kParamLegato", |_| 18, boolv, Def::N(0.0)),
    k("kParamPortaAlways", |_| 19, boolv, Def::N(0.0)),
    k("kParamPortaScaled", |_| 1804, boolv, Def::N(0.0)),
    k(
        "kParamPortamentoTime",
        |_| 3,
        |v, _| ct(v.num() * 1000.0, 0.0, 1500.0, "glide ms"),
        Def::N(0.0),
    ),
    k(
        "kParamPolyCount",
        |_| 2401,
        |v, _| round_ct(v, 1.0, 16.0, "polyphony"),
        Def::N(8.0),
    ),
    k("kParamLimitSameNotePolyphony", |_| 2402, boolv, Def::N(0.0)),
    k("kParamModWheel", |_| 1800, pct, Def::N(0.0)),
    // The same 0..1 knob as the older format, default 0.7 in both.
    k(
        "kParamMasterVolume",
        |_| 0,
        |v, _| Res::V(fxp::master_gain(jclamp(v.num(), 0.0, 1.0))),
        Def::N(0.7),
    ),
];

/// Keys that are UI state, quality settings, compatibility flags or caches and carry no sound of the
/// patch. LFO kParamDefaultMode is stored at 0 on all ten LFOs of every current file, used or not, and is
/// none of the LFO controls the manual lists (each of which has its own key); kParamOversampling is the
/// render quality (1x/2x/4x), which the reference lets the player lock against presets.
const IGNORED_KEYS: [&str; 21] = [
    "kParamDefaultMode",
    "kParamOversampling",
    "kParamNoteCurveApplyTuning",
    "kParamS1Compatibility",
    "lfophasor",
    "kUIParamMixOrGain",
    "kUIParamMixOrGainDimE",
    "kUIParamMixOrGainHyper",
    "presetEdited",
    "selectedPreset",
    "numChannels",
    "numFrames",
    "sampleRate",
    "flex",
    "interpolateAfterLoad",
    "detuneFactor",
    "boundary0",
    "boundary1",
    "loopback0",
    "loopback1",
    "sourceRate",
];

// ---------- matrix ----------

/// Reference source id -> (our source, confirmed) through the engine's table (`matrix::import_source`).
/// 1-38 and 49-59 were read off the source menu with one known source per matrix row; 39-48 are not in it.
fn mod_source(v: &Value) -> Option<(f64, bool)> {
    let key = match v {
        Value::Num(x) if x.fract() == 0.0 && *x >= 1.0 && *x <= 59.0 => *x as u32,
        Value::Str(s) => s.parse::<u32>().ok().filter(|n| n.to_string() == *s)?,
        _ => return None,
    };
    let src = import_source(key) as u8;
    (src != 0).then_some((src as f64, matches!(key, 1..=38 | 49..=59)))
}

struct Dest {
    id: f64,
    scale: f64,
    note: Option<&'static str>,
}

fn lin(id: f64) -> Option<Dest> {
    Some(Dest {
        id,
        scale: 1.0,
        note: None,
    })
}

fn lin_note(id: f64, note: &'static str) -> Option<Dest> {
    Some(Dest {
        id,
        scale: 1.0,
        note: Some(note),
    })
}

fn oscf(m: f64, k: u32) -> f64 {
    100.0 + 20.0 * m + k as f64
}

fn lfo_rate_id(m: f64) -> f64 {
    if m < 4.0 {
        233.0 + 10.0 * m
    } else {
        1103.0 + 10.0 * (m - 4.0)
    }
}

/// Synth destinations: `None` when the pair is unknown, `Some(None)` when it is known but has no target here.
fn synth_dest(ty: &str, p: &str, m: f64) -> Option<Option<Dest>> {
    const OUR_CUTOFF_OCT: f64 = 9.965_784_284_662_087; // log2(20000 / 20)
                                                       // Envelope stages: the reference names them like the EnvN plainParams keys (kParamAttack...);
                                                       // destModuleID is the envelope index. Our destinations are 200/210/220/290 + field.
    let env = |k: u32| -> Option<Dest> {
        if !(m >= 0.0 && m < 4.0 && m.fract() == 0.0) {
            return None;
        }
        match k {
            0 | 1 | 2 | 4 => lin_note(env_id(m as usize, k) as f64, "envelope time law differs"),
            _ => lin(env_id(m as usize, k) as f64),
        }
    };
    let warp = |p: &str| match p {
        "kParamWarp" => Some(lin(oscf(m, 14))),
        "kParamWarp2" => Some(lin(oscf(m, 16))),
        _ => None,
    };
    let lvl = "level law differs";
    Some(match (ty, p) {
        ("Oscillator", "kParamVolume") => {
            if m < 3.0 {
                lin_note(oscf(m, 18), lvl)
            } else if m == 3.0 {
                lin_note(172.0, lvl)
            } else {
                lin_note(163.0, lvl)
            }
        }
        ("Oscillator", "kParamPan") => {
            if m < 3.0 {
                lin(oscf(m, 17))
            } else if m == 4.0 {
                lin(164.0)
            } else {
                None
            }
        }
        ("Oscillator", "kParamFine") if m < 3.0 => lin(oscf(m, 5)),
        ("Oscillator", "kParamCoarsePit") if m < 3.0 => lin(3700.0 + m),
        // kParamPitch is the continuous CRS knob (manual p.29): our moddable coarse pitch, 3700+o.
        ("Oscillator", "kParamPitch") if m < 3.0 => lin_note(3700.0 + m, "pitch range differs"),
        ("Oscillator", "kParamDetune") if m < 3.0 => lin(oscf(m, 8)),
        ("Oscillator", "kParamDetuneWid") if m < 3.0 => lin(oscf(m, 9)),
        ("Oscillator", "kParamUnisonStereo") if m < 3.0 => lin(oscf(m, 10)),
        (
            "Oscillator",
            "kParamFine" | "kParamCoarsePit" | "kParamPitch" | "kParamDetune" | "kParamDetuneWid"
            | "kParamUnisonStereo",
        ) => None,
        ("Env", "kParamAttack") => env(0),
        ("Env", "kParamHold") => env(1),
        ("Env", "kParamDecay") => env(2),
        ("Env", "kParamSustain") => env(3),
        ("Env", "kParamRelease") => env(4),
        ("WTOsc", "kParamTablePos") => lin(oscf(m, 6)),
        ("WTOsc" | "GranularOsc" | "SampleOsc" | "SpectralOsc" | "MultiSampleOsc", _) => return warp(p),
        ("VoiceFilter", "kParamFreq") => Some(Dest {
            id: 182.0 + 10.0 * m,
            scale: REF_CUTOFF_OCT / OUR_CUTOFF_OCT,
            note: None,
        }),
        ("VoiceFilter", "kParamReso") => lin(183.0 + 10.0 * m),
        ("VoiceFilter", "kParamDrive") => lin(184.0 + 10.0 * m),
        ("VoiceFilter", "kParamVar") => lin(185.0 + 10.0 * m),
        ("VoiceFilter", "kParamWet") => lin(186.0 + 10.0 * m),
        ("LFO", "kParamRate") => lin(lfo_rate_id(m)),
        ("Macro", "kParamValue") => lin(10.0 + m),
        _ => return None,
    })
}

/// FX matrix targets by module type -> our id (resolved through the rack placement), with an
/// explicit amount scale per parameter: 1.0 where the reference knob and ours cover the same range.
fn fx_dest(ty: &str, p: &str) -> Option<Dest> {
    // The reference normalized cutoff covers 8.1758..22050 Hz (`ref_cutoff_hz`), our FX filter
    // cutoff 20..20000 Hz (fx::X2_DIST + 2 / X2_FLT + 1): 100% of the reference knob is more octaves.
    let cutoff_scale = REF_CUTOFF_OCT / fm::log2(20_000.0 / 20.0);
    let d = |id: u32| Dest {
        id: id as f64,
        scale: 1.0,
        note: Some("effect parameter range differs"),
    };
    // Knobs read as a plain percentage of the same range: the amount moves both alike.
    let e = |id: u32| Dest {
        id: id as f64,
        scale: 1.0,
        note: None,
    };
    let sc = |id: u32, scale: f64| Dest {
        id: id as f64,
        scale,
        note: None,
    };
    Some(match (ty, p) {
        ("FXDistortion", "kParamDrive") => e(272),
        ("FXDistortion", "kParamWet") => e(273),
        ("FXDistortion", "kParamFreq") => sc(2072, cutoff_scale),
        ("FXDistortion", "kParamLPHP") => e(2071),
        ("FXHyperD", "kParamWet") => e(276),
        ("FXHyperD", "kParamDetune") => e(277),
        ("FXHyperD", "kParamDimESize") => e(278),
        ("FXHyperD", "kParamDimEWet") => e(279),
        ("FXHyperD", "kParamRate") => e(2076),
        ("FXDelay", "kParamWet") => e(286),
        ("FXDelay", "kParamFeedback") => d(285),
        ("FXDelay", "kParamFreq") => d(2094),
        // Time: the reference knob span is not established, so the amount stays a plain fraction.
        ("FXDelay", "kParamTimeL") => d(284),
        ("FXDelay", "kParamTimeR") => d(2090),
        ("FXChorus", "kParamRate") => d(1441),
        ("FXChorus", "kParamDepth") => d(1442),
        ("FXChorus", "kParamWet") => e(1443),
        ("FXChorus", "kParamDelay") => d(2098),
        ("FXChorus", "kParamDelay2") => d(2099),
        ("FXChorus", "kParamFeedback") => d(2100),
        ("FXChorus", "kParamFilt") => d(2101),
        ("FXFlanger", "kParamRate") => d(1446),
        ("FXFlanger", "kParamDepth") => e(1447),
        ("FXFlanger", "kParamFeedback") => d(1448),
        ("FXFlanger", "kParamWet") => e(1449),
        ("FXPhaser", "kParamRate") => d(1451),
        ("FXPhaser", "kParamDepth") => e(1452),
        ("FXPhaser", "kParamFeedback") => d(1453),
        ("FXPhaser", "kParamWet") => e(1454),
        ("FXPhaser", "kParamFreq") => d(2107),
        ("FXReverb", "kParamSize") => e(1456),
        ("FXReverb", "kParamWidth") => e(1458),
        ("FXReverb", "kParamWet") => e(1459),
        ("FXReverb", "kParamPreDelay") => d(2112),
        // FXReverb kParamDelay is the DECAY knob, whose seconds follow a measured curve per type: no linear target.
        ("FXComp", "kParamThresh") => d(1461),
        ("FXComp", "kParamMakeup") => d(1465),
        ("FXComp", "kParamWet") => e(2062),
        ("FXEQ", "kParamGain1") => d(1471),
        ("FXEQ", "kParamFreq1") => d(1472),
        ("FXEQ", "kParamReso1") => d(2117),
        ("FXEQ", "kParamGain2") => d(1476),
        ("FXEQ", "kParamFreq2") => d(1477),
        ("FXEQ", "kParamReso2") => d(2119),
        ("FXBode", "kParamShift") => d(1481),
        ("FXBode", "kParamFeedback") => d(1482),
        ("FXBode", "kParamWet") => e(1483),
        ("FXFilter", "kParamFreq") => sc(2127, cutoff_scale),
        ("FXFilter", "kParamReso") => e(2128),
        ("FXFilter", "kParamDrive") => e(2129),
        ("FXFilter", "kParamVar") => e(2130),
        ("FXFilter", "kParamWet") => e(2132),
        ("FXUtils", "kParamLPF") => d(2138),
        ("FXUtils", "kParamHPF") => d(2139),
        ("FXUtils", "kParamWidth") => d(2142),
        ("FXUtils", "kParamWet") => e(2144),
        _ => return None,
    })
}

// ---------- FX rack: reference module -> our module index, enable id and params ----------

struct FxSpec {
    m: u32,
    on: u32,
    keys: &'static [K],
    fixed: &'static [(u32, f64)],
}

/// Effect LEVEL: 40 log10(2v) dB, the older format's read-out (`fxp::fx_level_db`).
fn fx_level(v: &Value, _: &Map) -> Res {
    ct(jmax(-1e3, fxp::fx_level_db(v.num())), -24.0, 12.0, "level dB")
}

const LEVEL_LAW_NOTE: &str = "level read with the effects' 40·log10(2v) dB law";

const fn lvl(m: u32) -> K {
    K {
        key: "kParamLevelOut",
        id: Some(FX_LEVEL_IDS[m as usize]),
        fx: fx_level,
        def: Def::N(0.5),
    }
}

const FX_LEVEL_IDS: [fn(usize) -> u32; 13] = [
    |_| 2016,
    |_| 2017,
    |_| 2018,
    |_| 2019,
    |_| 2020,
    |_| 2021,
    |_| 2022,
    |_| 2023,
    |_| 2024,
    |_| 2025,
    |_| 2026,
    |_| 2027,
    |_| 2028,
];

fn eq_q(v: &Value, _: &Map) -> Res {
    approx(
        jmin(8.0, jmax(0.3, 0.3 + (v.num() / 100.0) * 7.7)),
        "Q knob law not published",
    )
}

static FX_DIST: FxSpec = FxSpec {
    m: 0,
    on: 270,
    keys: &[
        k(
            "kParamMode",
            |_| 271,
            |v, _| en(REF_DIST_MODES, "distortion mode", v),
            Def::S("kTube"),
        ),
        k("kParamDrive", |_| 272, pct, Def::N(25.0)),
        k("kParamWet", |_| 273, pct, Def::N(100.0)),
        k(
            "kParamPrePost",
            |_| 2070,
            |v, _| round_ct(v, 0.0, 2.0, "filter mode"),
            Def::N(0.0),
        ),
        k("kParamLPHP", |_| 2071, pct, Def::N(0.0)),
        k("kParamFreq", |_| 2072, cutoff, Def::N(0.5)),
        k(
            "kParamBW",
            |_| 2073,
            |v, _| {
                let n = jmax(0.05, v.num());
                approx(
                    jclamp(fm::pow(2.0, n / 2.0) / (fm::pow(2.0, n) - 1.0), 0.5, 12.0),
                    "bandwidth read as octaves (Q = 2^(N/2) / (2^N - 1))",
                )
            },
            Def::No,
        ),
        lvl(0),
    ],
    fixed: &[(274, 20.0)],
};
static FX_HYPER: FxSpec = FxSpec {
    m: 1,
    on: 275,
    keys: &[
        k("kParamWet", |_| 276, pct, Def::N(50.0)),
        k("kParamDetune", |_| 277, pct, Def::N(25.0)),
        k("kParamDimESize", |_| 278, pct, Def::N(50.0)),
        k("kParamDimEWet", |_| 279, pct, Def::N(0.0)),
        k("kParamRate", |_| 2076, pct, Def::N(50.0)),
        k(
            "kParamUnison",
            |_| 2077,
            |v, _| round_ct(v, 0.0, 7.0, "unison"),
            Def::N(4.0),
        ),
        lvl(1),
    ],
    fixed: &[],
};
static FX_DELAY: FxSpec = FxSpec {
    m: 3,
    on: 283,
    keys: &[
        k("kParamWet", |_| 286, pct, Def::N(25.0)),
        k(
            "kParamFeedback",
            |_| 285,
            |v, _| ct(v.num() / 100.0, 0.0, 0.85, "feedback"),
            Def::N(40.0),
        ),
        k(
            "kParamMode",
            |_| 2086,
            |v, _| round_ct(v, 0.0, 2.0, "mode"),
            Def::N(0.0),
        ),
        k("kParamLink", |_| 2087, boolv, Def::N(0.0)),
        k(
            "kParamOffsetL",
            |_| 2088,
            |v, _| ct(v.num(), 0.5, 2.0, "offset"),
            Def::N(1.0),
        ),
        k(
            "kParamOffsetR",
            |_| 2089,
            |v, _| ct(v.num(), 0.5, 2.0, "offset"),
            Def::N(1.0),
        ),
        k(
            "kParamFreq",
            |_| 2094,
            |v, _| ct(v.num(), 40.0, 12000.0, "filter Hz"),
            Def::N(1000.0),
        ),
        // Times are seconds in the file, like envelope and pre-delay times (the BPM/MS switch is off
        // in every preset seen); our L/R base times are milliseconds. The reference knob span is
        // not established, so the value is only clamped to ours.
        k(
            "kParamTimeL",
            |_| 284,
            |v, m| {
                if m.num_or("kParamBeatSync", 0.0) >= 0.5 {
                    Res::No
                } else {
                    ct(v.num() * 1000.0, 20.0, 900.0, "delay ms")
                }
            },
            Def::No,
        ),
        k(
            "kParamTimeR",
            |_| 2090,
            |v, m| {
                if m.num_or("kParamBeatSync", 0.0) >= 0.5 {
                    Res::No
                } else {
                    ct(v.num() * 1000.0, 20.0, 900.0, "delay ms")
                }
            },
            Def::No,
        ),
        // BPM/MS switch: synced times are note divisions, which the time keys above do not read.
        k("kParamBeatSync", |_| 2091, boolv, Def::No),
        k(
            "kParamBW",
            |_| 2095,
            |v, _| approx(jclamp(v.num() / 8.2, 0.0, 1.0), "filter width to Q law not published"),
            Def::N(2.0),
        ),
        lvl(3),
    ],
    fixed: &[],
};
static FX_CHORUS: FxSpec = FxSpec {
    m: 4,
    on: 1440,
    keys: &[
        k(
            "kParamRate",
            |_| 1441,
            |v, _| ct(v.num(), 0.05, 20.0, "rate Hz"),
            Def::No,
        ),
        k(
            "kParamDepth",
            |_| 1442,
            |v, _| {
                approx(
                    jclamp(v.num() / 6.0, 0.0, 1.0),
                    &format!(
                        "{} ms read as our sweep width (0..6 ms); the reference's sweep shape is not published",
                        js_num3(v.num())
                    ),
                )
            },
            Def::No,
        ),
        k("kParamWet", |_| 1443, pct, Def::N(50.0)),
        k(
            "kParamDelay",
            |_| 2098,
            |v, _| ct(v.num(), 0.5, 30.0, "delay ms"),
            Def::No,
        ),
        k(
            "kParamDelay2",
            |_| 2099,
            |v, _| ct(v.num(), 0.5, 30.0, "delay ms"),
            Def::No,
        ),
        k(
            "kParamFeedback",
            |_| 2100,
            |v, _| ct(v.num() / 100.0, 0.0, 0.95, "feedback"),
            Def::N(0.0),
        ),
        k(
            "kParamFilt",
            |_| 2101,
            |v, _| ct(v.num(), 200.0, 20000.0, "filter Hz"),
            Def::N(20000.0),
        ),
        lvl(4),
    ],
    fixed: &[],
};
static FX_FLANGER: FxSpec = FxSpec {
    m: 5,
    on: 1445,
    keys: &[
        k(
            "kParamRate",
            |_| 1446,
            |v, _| ct(v.num(), 0.02, 20.0, "rate Hz"),
            Def::No,
        ),
        k("kParamDepth", |_| 1447, pct, Def::No),
        k(
            "kParamFeedback",
            |_| 1448,
            |v, _| ct(v.num() / 100.0, -0.95, 0.95, "feedback"),
            Def::No,
        ),
        k("kParamWet", |_| 1449, pct, Def::N(50.0)),
        k(
            "kParamWidth",
            |_| 2104,
            |v, _| ct(v.num() / 360.0, 0.0, 1.0, "phase"),
            Def::No,
        ),
        lvl(5),
    ],
    fixed: &[],
};
static FX_PHASER: FxSpec = FxSpec {
    m: 6,
    on: 1450,
    keys: &[
        k(
            "kParamRate",
            |_| 1451,
            |v, _| ct(v.num(), 0.02, 20.0, "rate Hz"),
            Def::No,
        ),
        k("kParamDepth", |_| 1452, pct, Def::No),
        k(
            "kParamFeedback",
            |_| 1453,
            |v, _| ct(v.num() / 100.0, 0.0, 0.95, "feedback"),
            Def::No,
        ),
        k("kParamWet", |_| 1454, pct, Def::N(50.0)),
        k(
            "kParamNumPoles",
            |_| 2106,
            |v, _| round_ct(v, 2.0, 12.0, "poles"),
            Def::No,
        ),
        k(
            "kParamFreq",
            |_| 2107,
            |v, _| ct(v.num(), 20.0, 2000.0, "freq Hz"),
            Def::No,
        ),
        k(
            "kParamWidth",
            |_| 2108,
            |v, _| ct(v.num() / 360.0, 0.0, 1.0, "phase"),
            Def::No,
        ),
        lvl(6),
    ],
    fixed: &[],
};
/// `x` on a piecewise linear table, held at its ends.
fn interp(x: f64, t: &[(f64, f64)]) -> f64 {
    let Some(i) = t.iter().position(|p| x < p.0) else {
        return t[t.len() - 1].1;
    };
    if i == 0 {
        return t[0].1;
    }
    let (a, b) = (t[i - 1], t[i]);
    a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0)
}

/// Reference reverb decay (RT60 s) by type from SIZE % and the DECAY knob (`kParamDelay`), measured on
/// renders of crafted presets: plate and vintage follow SIZE alone, hall (and space, not measurable)
/// a floor by SIZE overtaken by the knob, the nitrous type both.
fn ref_reverb_rt60(ty: &str, size: f64, delay: f64) -> f64 {
    const PLATE: [(f64, f64); 7] = [
        (0.0, 0.2),
        (10.0, 0.4),
        (20.0, 0.94),
        (35.0, 3.05),
        (50.0, 7.9),
        (65.0, 11.9),
        (100.0, 11.9),
    ];
    const VINTAGE: [(f64, f64); 5] = [(0.0, 0.5), (20.0, 0.9), (45.0, 1.8), (80.0, 6.3), (100.0, 9.0)];
    const HALL_FLOOR: [(f64, f64); 4] = [(0.0, 3.0), (50.0, 3.2), (80.0, 5.5), (100.0, 7.0)];
    const NITROUS: [(f64, [(f64, f64); 3]); 5] = [
        (0.0, [(0.0, 0.1), (30.0, 1.2), (100.0, 2.5)]),
        (15.0, [(0.0, 0.23), (30.0, 2.5), (100.0, 5.1)]),
        (34.0, [(0.0, 1.66), (30.0, 5.7), (100.0, 7.4)]),
        (65.0, [(0.0, 5.0), (30.0, 8.4), (100.0, 12.1)]),
        (100.0, [(0.0, 7.0), (30.0, 11.0), (100.0, 15.0)]),
    ];
    match ty {
        "kPlate" => interp(size, &PLATE),
        "kVintage" => interp(size, &VINTAGE),
        "kAbyss" => {
            let rows = NITROUS.map(|(s, row)| (s, interp(delay, &row)));
            interp(size, &rows)
        }
        _ => jmax(interp(size, &HALL_FLOOR), 3.0 * fm::exp((delay - 30.0) / 35.0)),
    }
}

/// Default of the reverb DECAY knob (the value files store when it was touched and left).
const REF_REVERB_DECAY_KNOB: f64 = 30.625;

fn reverb_type(v: &Value, _: &Map) -> Res {
    match v.as_str() {
        Some("kPlate") => Res::V(1.0),
        Some("kHall") => Res::V(2.0),
        Some("kVintage") => approx(
            2.0,
            "vintage reverb played by our hall, with the vintage's measured decay",
        ),
        Some("kAbyss") => approx(
            2.0,
            "nitrous reverb played by our hall, with the nitrous' measured decay",
        ),
        Some("kSpace") => approx(2.0, "space reverb played by our hall, with the hall's decay law"),
        _ => Res::A(2.0, format!("reverb type \"{}\" played by our hall", v.js_string())),
    }
}

fn reverb_decay(_: &Value, pp: &Map) -> Res {
    let ty = pp.get("kParamType").and_then(Value::as_str).unwrap_or("kPlate");
    let rt60 = ref_reverb_rt60(
        ty,
        pp.num_or("kParamSize", 50.0),
        pp.num_or("kParamDelay", REF_REVERB_DECAY_KNOB),
    );
    ct(rt60, reverb::DECAY_MIN_S as f64, reverb::DECAY_MAX_S as f64, "decay s")
}

/// LO CUT / HI CUT %: 0 leaves the tail alone, as our cuts at 0 do.
fn reverb_cut(v: &Value, _: &Map) -> Res {
    let x = jclamp(v.num() / 100.0, 0.0, 1.0);
    if x == 0.0 {
        Res::V(0.0)
    } else {
        approx(x, "cut knob to Hz law not published")
    }
}

static FX_REVERB: FxSpec = FxSpec {
    m: 7,
    on: 1455,
    keys: &[
        k("kParamType", |_| 2113, reverb_type, Def::S("kPlate")),
        k("kParamDelay", |_| 2114, reverb_decay, Def::N(REF_REVERB_DECAY_KNOB)),
        k("kParamSize", |_| 1456, pct, Def::N(50.0)),
        k("kParamWidth", |_| 1458, pct, Def::N(100.0)),
        k("kParamWet", |_| 1459, pct, Def::N(25.0)),
        k("kParamFreq", |_| 2110, reverb_cut, Def::N(0.0)),
        k("kParamFreqB", |_| 2111, reverb_cut, Def::N(0.0)),
        k(
            "kParamFreqC",
            |_| 1457,
            |v, _| approx(jclamp(v.num() / 100.0, 0.0, 1.0), "damping law not published"),
            Def::No,
        ),
        k(
            "kParamPreDelayBeatSync",
            |_| 2150,
            |v, _| {
                if v.num() >= 0.5 {
                    approx(1.0, "synced pre-delay: its note value is not decoded, 1/8 plays")
                } else {
                    Res::V(0.0)
                }
            },
            Def::N(0.0),
        ),
        k(
            "kParamPreDelay",
            |_| 2112,
            |v, _| ct(v.num() * 1000.0, 0.0, 250.0, "pre-delay ms"),
            Def::N(0.0),
        ),
        lvl(7),
    ],
    fixed: &[],
};
static FX_EQ: FxSpec = FxSpec {
    m: 9,
    on: 1470,
    keys: &[
        k(
            "kParamFreq1",
            |_| 1472,
            |v, _| ct(v.num(), 30.0, 600.0, "low Hz"),
            Def::No,
        ),
        k(
            "kParamGain1",
            |_| 1471,
            |v, _| ct(v.num(), -18.0, 18.0, "gain dB"),
            Def::N(0.0),
        ),
        k("kParamReso1", |_| 2117, eq_q, Def::No),
        k(
            "kParamType1",
            |_| 2116,
            |v, _| round_ct(v, 0.0, 2.0, "type"),
            Def::N(0.0),
        ),
        k(
            "kParamFreq2",
            |_| 1477,
            |v, _| ct(v.num(), 1000.0, 16000.0, "high Hz"),
            Def::No,
        ),
        k(
            "kParamGain2",
            |_| 1476,
            |v, _| ct(v.num(), -18.0, 18.0, "gain dB"),
            Def::N(0.0),
        ),
        k("kParamReso2", |_| 2119, eq_q, Def::No),
        k(
            "kParamType2",
            |_| 2118,
            |v, _| round_ct(v, 0.0, 2.0, "type"),
            Def::N(0.0),
        ),
        lvl(9),
    ],
    fixed: &[],
};
static FX_BODE: FxSpec = FxSpec {
    m: 10,
    on: 1480,
    keys: &[
        k(
            "kParamShift",
            |_| 1481,
            |v, m| {
                ct(
                    (v.num() / 100.0) * m.num_or("kParamRange", 1000.0),
                    -1000.0,
                    1000.0,
                    "shift Hz",
                )
            },
            Def::N(0.0),
        ),
        k_none("kParamRange", |_, _| Res::V(0.0), Def::No),
        k(
            "kParamFeedback",
            |_| 1482,
            |v, _| ct(v.num() / 100.0, 0.0, 0.9, "feedback"),
            Def::N(0.0),
        ),
        k("kParamWet", |_| 1483, pct, Def::N(50.0)),
        lvl(10),
    ],
    fixed: &[],
};
static FX_FILTER: FxSpec = FxSpec {
    m: 11,
    on: 2053,
    keys: &[
        k("kParamType", |_| 2126, |v, _| ref_filter_type(v), Def::S("MgL12")),
        k("kParamFreq", |_| 2127, cutoff, Def::N(0.5)),
        k("kParamReso", |_| 2128, pct, Def::N(10.0)),
        k("kParamDrive", |_| 2129, pct, Def::N(0.0)),
        k("kParamVar", |_| 2130, pct, Def::N(0.0)),
        k("kParamWet", |_| 2132, pct, Def::N(100.0)),
        lvl(11),
    ],
    fixed: &[],
};
static FX_UTILS: FxSpec = FxSpec {
    m: 12,
    on: 2054,
    keys: &[
        k("kParamPolarityL", |_| 2136, boolv, Def::N(0.0)),
        k("kParamPolarityR", |_| 2137, boolv, Def::N(0.0)),
        k(
            "kParamLPF",
            |_| 2138,
            |v, _| ct(v.num(), 200.0, 20000.0, "LPF Hz"),
            Def::N(20000.0),
        ),
        k(
            "kParamHPF",
            |_| 2139,
            |v, _| ct(v.num(), 20.0, 2000.0, "HPF Hz"),
            Def::N(20.0),
        ),
        k("kParamLFMono", |_| 2140, boolv, Def::N(0.0)),
        k(
            "kParamLFXover",
            |_| 2141,
            |v, _| ct(v.num(), 20.0, 500.0, "mono Hz"),
            Def::N(120.0),
        ),
        k(
            "kParamWidth",
            |_| 2142,
            |v, _| ct(v.num() / 100.0, 0.0, 2.0, "width"),
            Def::N(100.0),
        ),
        k("kParamWet", |_| 2144, pct, Def::N(100.0)),
        lvl(12),
    ],
    fixed: &[],
};
/// Stored ratio of the compressor's "Limit" setting (1e6 in files; anything this high is a limiter).
const COMP_LIMIT_RATIO: f64 = 1000.0;

/// Compressor: single band -> our compressor (8), multiband -> our OTT (2).
static COMP_SINGLE: FxSpec = FxSpec {
    m: 8,
    on: 1460,
    keys: &[
        k(
            "kParamThresh",
            |_| 1461,
            |v, _| {
                ct(
                    fxp::comp_threshold_db(jclamp(v.num(), 0.0, 1.0)),
                    -120.0,
                    0.0,
                    "threshold dB",
                )
            },
            Def::No,
        ),
        k(
            "kParamRatio",
            |_| 1462,
            |v, _| {
                if v.num() >= COMP_LIMIT_RATIO {
                    approx(20.0, "ratio \"Limit\" played by our limiter mode")
                } else {
                    ct(v.num(), 1.0, 20.0, "ratio")
                }
            },
            Def::N(4.0),
        ),
        k(
            "kParamAttack",
            |_| 1463,
            |v, _| ct(v.num(), 0.1, 200.0, "attack ms"),
            Def::No,
        ),
        k(
            "kParamRelease",
            |_| 1464,
            |v, _| ct(v.num(), 5.0, 1000.0, "release ms"),
            Def::No,
        ),
        k(
            "kParamMakeup",
            |_| 1465,
            |v, _| {
                let x = v.num();
                ct(
                    if x > 0.0 { 20.0 * fm::log10(x) } else { 0.0 },
                    0.0,
                    COMP_MAKEUP_TOP_DB,
                    "makeup dB",
                )
            },
            Def::N(1.0),
        ),
        k("kParamWet", |_| 2062, pct, Def::N(100.0)),
        lvl(8),
    ],
    fixed: &[],
};
static COMP_MULTI: FxSpec = FxSpec {
    m: 2,
    on: 280,
    keys: &[
        k_none("kParamMultiband", |_, _| Res::V(0.0), Def::N(0.0)),
        k("kParamWet", |_| 281, pct, Def::N(100.0)),
        k(
            "kParamXoverLow",
            |_| 2080,
            |v, _| ct(v.num(), 40.0, 1000.0, "low crossover"),
            Def::N(88.2),
        ),
        k(
            "kParamXoverHi",
            |_| 2081,
            |v, _| ct(v.num(), 1000.0, 12000.0, "high crossover"),
            Def::N(2500.0),
        ),
        k(
            "kParamGain0",
            |_| 2084,
            |v, _| ct(v.num(), -12.0, 12.0, "band gain"),
            Def::N(0.0),
        ),
        k(
            "kParamGain1",
            |_| 2083,
            |v, _| ct(v.num(), -12.0, 12.0, "band gain"),
            Def::N(0.0),
        ),
        k(
            "kParamGain2",
            |_| 2082,
            |v, _| ct(v.num(), -12.0, 12.0, "band gain"),
            Def::N(0.0),
        ),
        lvl(2),
    ],
    fixed: &[],
};
const ALL_FX_MODULES: u32 = 13;
const FX_ON_IDS: [u32; 13] = [270, 275, 280, 283, 1440, 1445, 1450, 1455, 1460, 1470, 1480, 2053, 2054];

fn fx_spec(ty: &str, pp: &Map) -> Option<&'static FxSpec> {
    Some(match ty {
        "FXDistortion" => &FX_DIST,
        "FXHyperD" => &FX_HYPER,
        "FXDelay" => &FX_DELAY,
        "FXChorus" => &FX_CHORUS,
        "FXFlanger" => &FX_FLANGER,
        "FXPhaser" => &FX_PHASER,
        "FXReverb" => &FX_REVERB,
        "FXEQ" => &FX_EQ,
        "FXBode" => &FX_BODE,
        "FXFilter" => &FX_FILTER,
        "FXUtils" => &FX_UTILS,
        "FXComp" if pp.num_or("kParamMultiband", f64::NAN) >= 0.5 => &COMP_MULTI,
        "FXComp" => &COMP_SINGLE,
        _ => return None,
    })
}

// ---------- the walker ----------

static EMPTY: Map = Map::new();

fn plain(m: Option<&Map>) -> &Map {
    m.and_then(|m| m.obj("plainParams")).unwrap_or(&EMPTY)
}

fn fmt_val(v: &Value) -> String {
    match v {
        Value::Num(x) => js_num3(*x),
        Value::Str(s) => format!("\"{}\"", s.chars().take(40).collect::<String>()),
        Value::Bool(_) => "boolean".into(),
        Value::Undef => "undefined".into(),
        _ => "object".into(),
    }
}

type Used = Vec<&'static str>;

/// Applies one key table to a module's plainParams; returns the consumed keys.
fn apply_keys(ctx: &mut Mapped, path: &str, pp: &Map, table: &'static [K], index: usize) -> Used {
    let mut used = Used::new();
    for spec in table {
        let stored = pp.get(spec.key);
        let def = match spec.def {
            Def::No => None,
            Def::N(x) => Some(Value::Num(x)),
            Def::S(s) => Some(Value::str_v(s)),
            Def::FirstOn => Some(Value::Num(if index == 0 { 1.0 } else { 0.0 })),
            Def::PerIndex(d) => d.get(index).or(d.last()).map(|&x| Value::Num(x)),
        };
        let raw = match (stored, &def) {
            (Some(v), _) => v,
            (None, Some(d)) => d,
            (None, None) => continue,
        };
        used.push(spec.key);
        let r = (spec.fx)(raw, pp);
        let kpath = format!("{}.{}", path, spec.key);
        let (v, note) = match r {
            Res::No => {
                if stored.is_some() {
                    ctx.unsupported(&kpath, format!("value {} has no equivalent", fmt_val(raw)));
                }
                continue;
            }
            Res::V(v) => (v, None),
            Res::A(v, n) => (v, Some(n)),
        };
        if let Some(id) = spec.id {
            ctx.set(id(index), v);
        }
        if stored.is_none() {
            continue;
        }
        match note {
            Some(n) => ctx.approx(&kpath, n),
            None => ctx.applied(),
        }
    }
    used
}

/// What a player loses with a stored key that has no control here, where a plain "no equivalent" says too little.
fn drop_note(key: &str) -> Option<&'static str> {
    match key {
        "kParamOutputMix" => {
            Some("the shifter's up/down output blend has no control here; both channels shift the same way")
        }
        _ => None,
    }
}

/// Every stored plainParams key not consumed becomes an unsupported entry.
fn leftovers(ctx: &mut Mapped, path: &str, pp: &Map, used: &[&str]) {
    for (k, v) in pp.iter() {
        if used.contains(&k) || IGNORED_KEYS.contains(&k) || k.starts_with("kUIParam") {
            continue;
        }
        let what = drop_note(k).unwrap_or("no equivalent control");
        ctx.unsupported(&format!("{}.{}", path, k), format!("{} ({})", what, fmt_val(v)));
    }
}

/// Reference wavetable names -> our factory banks, matched by keywords, first hit wins.
const REF_WAVETABLE_BANKS: [(&[&str], f64); 8] = [
    (&["default shapes", "basic", "sine", "saw", "square", "tri"], 0.0),
    (&["sub", "808", "kick"], 6.0),
    (&["acid", "303"], 5.0),
    (&["reese", "detun", "supersaw", "unison"], 3.0),
    (&["fm", "dx", "bell", "metal"], 4.0),
    (&["growl", "vowel", "talk", "formant", "monster"], 2.0),
    (&["digital", "harsh", "noise", "glitch", "bit"], 7.0),
    (
        &[
            "analog", "at ", "mg", "moog", "juno", "jx", "solina", "brass", "string", "organ",
        ],
        1.0,
    ),
];

/// Name of our factory bank 0 (`wavetable::build_basic_shapes`).
const OUR_BASIC_SHAPES: &str = "Basic Shapes";

fn factory_bank(name: &str) -> f64 {
    REF_WAVETABLE_BANKS
        .iter()
        .find(|(words, _)| contains_ci(name, words))
        .map_or(1.0, |b| b.1)
}

fn basename(s: &str) -> &str {
    s.rsplit('/').next().unwrap_or(s)
}

fn strip_suffix_ci<'a>(s: &'a str, suffixes: &[&str]) -> &'a str {
    for suf in suffixes {
        if s.len() >= suf.len()
            && s.is_char_boundary(s.len() - suf.len())
            && s[s.len() - suf.len()..].eq_ignore_ascii_case(suf)
        {
            return &s[..s.len() - suf.len()];
        }
    }
    s
}

fn mixdown(data: Option<&Value>) -> Option<Vec<f32>> {
    let Some(Value::Arr(list)) = data else { return None };
    let chans: Vec<Vec<f64>> = list
        .iter()
        .filter_map(Value::numbers)
        .filter(|c| !c.is_empty())
        .collect();
    let n = chans.iter().map(Vec::len).min()?;
    let k = chans.len() as f64;
    let mut out = alloc::vec![0.0_f32; n];
    for c in &chans {
        for (o, x) in out.iter_mut().zip(c) {
            *o += (if x.is_nan() { 0.0 } else { *x } / k) as f32;
        }
    }
    Some(out)
}

const SUB_NAMES: [&str; 5] = ["WTOsc", "SampleOsc", "GranularOsc", "SpectralOsc", "MultiSampleOsc"];
const SAMPLE_KEYS: [&str; 12] = [
    "embedded_audio",
    "embedded_sfz",
    "files",
    "samplePath",
    "samplePathRelative",
    "sfzPathRelative",
    "baseNote",
    "baseDetune",
    "filterTableRelativePath",
    "filterTableNumFrames",
    "filterTableNumChannels",
    "filterTableSampleRate",
];

fn map_pitch(ctx: &mut Mapped, path: &str, pp: &Map, o: usize, used: &mut Used) {
    // Integer semitones + fine cents; the continuous coarse pitch has its own control.
    let semi = pp.num0("kParamPitch");
    let fine = pp.num0("kParamFine");
    ctx.set(3700 + o as u32, jclamp(pp.num0("kParamCoarsePit"), -64.0, 64.0));
    let total = semi + fine / 100.0;
    let st = jclamp(js_round(total), -12.0, 12.0);
    let cents = jclamp((total - st) * 100.0, -100.0, 100.0);
    ctx.set(osc_id(o, 4), st);
    ctx.set(osc_id(o, 5), cents);
    for key in ["kParamPitch", "kParamFine", "kParamCoarsePit"] {
        if pp.has(key) {
            used.push(key);
            if (total - st - cents / 100.0).abs() > 1e-3 {
                ctx.approx(&format!("{}.{}", path, key), "pitch beyond ±12 semitones clamped");
            } else {
                ctx.applied();
            }
        }
    }
}

fn map_wavetable(ctx: &mut Mapped, spath: &str, sub: &Map, spp: &Map, o: usize, used: &mut Used) {
    let frames = jmax(1.0, js_round(nz(sub.num_or("numFrames", f64::NAN), 2048.0) / 2048.0));
    let pos = if spp.has("kParamTablePos") {
        spp.num_or("kParamTablePos", f64::NAN)
    } else {
        1.0
    };
    ctx.set(osc_id(o, 6), jclamp((pos - 1.0) / jmax(1.0, frames - 1.0), 0.0, 1.0));
    if spp.has("kParamTablePos") {
        used.push("kParamTablePos");
        ctx.applied();
    }
    let name = sub.first_string(&["tableDisplayName", "relativePathToWT"]);
    let embedded = sub
        .get("embeddedWTData")
        .filter(|v| v.len_like().is_some_and(|n| n >= 256));
    if let Some(pcm) = embedded.and_then(Value::numbers) {
        let len = pcm.len();
        let frame_len = if len % 2048 == 0 { 2048 } else { len };
        let n = len / frame_len;
        let src: Vec<f32> = pcm.iter().map(|&x| x as f32).collect();
        match embedded_frames(&src, frame_len) {
            Ok(f) => {
                let kept = f.count;
                ctx.wavetables.push((o, f));
                ctx.set(osc_id(o, 2), 9.0 + o as f64);
                ctx.set(smp_id(o, 10), 0.0);
                if kept < n {
                    ctx.approx(
                        &format!("{}.embeddedWTData", spath),
                        format!("embedded table of {} frames: {} kept, spread evenly", n, kept),
                    );
                } else {
                    ctx.applied();
                }
            }
            Err(e) => {
                ctx.set(osc_id(o, 2), 0.0);
                ctx.approx(
                    &format!("{}.embeddedWTData", spath),
                    format!("embedded table not kept ({}); the first built-in table plays", e),
                );
            }
        }
    } else if sub.truthy("relativePathToWT") || sub.truthy("tableDisplayName") {
        let base = basename(&name);
        let shown = strip_suffix_ci(base, &[".wav"]);
        ctx.set(osc_id(o, 2), factory_bank(base));
        let same = shown.eq_ignore_ascii_case(OUR_BASIC_SHAPES);
        if !same {
            ctx.missing_tables.push((o, name.clone()));
        }
        let note = if same {
            format!(
                "table \"{}\" played by our table of the same name (sine, triangle, saw, square, pulse); \
                 the original's frame order is not published, so positions may land on other shapes",
                shown
            )
        } else {
            format!("table \"{}\" is not bundled; closest built-in table used", shown)
        };
        ctx.approx(&format!("{}.relativePathToWT", spath), note);
    } else {
        ctx.set(osc_id(o, 2), 0.0);
    }
}

/// `x || d` for a number.
fn nz(x: f64, d: f64) -> f64 {
    if x == 0.0 || x.is_nan() {
        d
    } else {
        x
    }
}

/// Sample-based engines: the embedded audio into the user sample slot, else a built-in table.
/// Returns the oscillator mode that stays selected.
fn map_sample_engine(ctx: &mut Mapped, spath: &str, sub: &Map, ty: usize, o: usize) -> f64 {
    let ea = sub.obj("embedded_audio");
    let pcm = if ty != 4 {
        ea.and_then(|ea| mixdown(ea.get("data")))
    } else {
        None
    };
    match pcm {
        Some(pcm) if pcm.len() > 16 => {
            let ea = ea.unwrap_or(&EMPTY);
            let rate = nz(
                nz(ea.num_or("sampleRate", f64::NAN), sub.num_or("sampleRate", f64::NAN)),
                44100.0,
            );
            ctx.samples.push(Sample { osc: o, pcm, rate });
            ctx.set(osc_id(o, 2), 4.0 + o as f64);
            ctx.set(smp_id(o, 11), 0.0);
            if sub.has("baseNote") {
                ctx.set(
                    smp_id(o, 7),
                    jclamp(js_round(nz(sub.num_or("baseNote", f64::NAN), 60.0)), 0.0, 127.0),
                );
            }
            ctx.approx(
                &format!("{}.embedded_audio", spath),
                "embedded sample loaded into the user sample slot (long samples are cut)",
            );
            ty as f64
        }
        _ => {
            // No audio we can play: a plain saw table keeps the oscillator audible.
            ctx.set(osc_id(o, 2), 0.0);
            ctx.set(osc_id(o, 6), 0.66);
            let what = if ty == 4 {
                "multisample instrument".to_string()
            } else {
                let p = sub.first_string(&["samplePathRelative", "samplePath"]);
                format!("sample \"{}\"", basename(&p))
            };
            ctx.unsupported(
                &format!("{}.source", spath),
                format!("{} is not available; plays a built-in wavetable instead", what),
            );
            0.0
        }
    }
}

fn map_oscillator(ctx: &mut Mapped, data: &Map, o: usize) {
    let path = format!("Oscillator{}", o);
    let m = data.obj(&path).unwrap_or(&EMPTY);
    let pp = plain(Some(m));
    let mut used = apply_keys(ctx, &path, pp, &OSC_KEYS, o);
    map_pitch(ctx, &path, pp, o, &mut used);
    used.push("kParamType");
    let ty = match pp.get("kParamType") {
        None => 0,
        Some(v) => match lookup(REF_OSC_TYPES, v) {
            Some((t, _)) => t as usize,
            None => {
                ctx.unsupported(
                    &format!("{}.kParamType", path),
                    format!("oscillator type {}", fmt_val(v)),
                );
                0
            }
        },
    };
    let sub_key = format!("{}{}", SUB_NAMES[ty], o);
    let sub = m.obj(&sub_key).unwrap_or(&EMPTY);
    let spath = format!("{}.{}", path, sub_key);
    let spp = plain(Some(sub));
    let mode;
    let mut sub_used;
    if ty == 0 {
        sub_used = apply_keys(ctx, &spath, spp, &WT_KEYS, o);
        map_wavetable(ctx, &spath, sub, spp, o, &mut sub_used);
        mode = 0.0;
    } else {
        sub_used = apply_keys(ctx, &spath, spp, &WT_KEYS[..4], o);
        if ty == 2 {
            sub_used.extend(apply_keys(ctx, &spath, spp, &GRAIN_KEYS, o));
        }
        if ty == 3 {
            sub_used.extend(apply_keys(ctx, &spath, spp, &SPECTRAL_KEYS, o));
        }
        mode = map_sample_engine(ctx, &spath, sub, ty, o);
        sub_used.extend(SAMPLE_KEYS);
    }
    ctx.set(osc_id(o, 1), mode);
    leftovers(ctx, &path, pp, &used);
    leftovers(ctx, &spath, spp, &sub_used);
}

/// Our noise types (`osc::NoiseType`), named as the user sees them.
const NOISE_NAMES: [&str; 6] = ["white", "pink", "crackle", "sub click", "sample", "brown"];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NoiseMatch {
    /// The name says it is a noise we generate ourselves.
    Same,
    /// A recording of a kind we only approximate.
    Similar,
    /// A recording we cannot play; white noise stands in.
    Other,
}

/// A noise file or type name -> our noise type. A name containing white, pink, brown or crackle names a noise we
/// generate (the factory files are named after the colour, e.g. "White", "ARP white"); other crackle-like
/// recordings get our crackle as the closest kind.
pub fn noise_kind(name: &str) -> (usize, NoiseMatch) {
    if contains_ci(name, &["white"]) {
        (0, NoiseMatch::Same)
    } else if contains_ci(name, &["pink"]) {
        (1, NoiseMatch::Same)
    } else if contains_ci(name, &["brown"]) {
        (5, NoiseMatch::Same)
    } else if contains_ci(name, &["crackle"]) {
        (2, NoiseMatch::Same)
    } else if contains_ci(name, &["vinyl", "geiger", "rain", "hum", "crackl"]) {
        (2, NoiseMatch::Similar)
    } else {
        (0, NoiseMatch::Other)
    }
}

fn map_noise(ctx: &mut Mapped, data: &Map) {
    let m = data.obj("Oscillator3");
    let pp = plain(m);
    let used = apply_keys(ctx, "Oscillator3", pp, &NOISE_KEYS, 0);
    let n = m.and_then(|m| m.obj("NoiseOsc3")).unwrap_or(&EMPTY);
    let npp = plain(Some(n));
    let mut n_used = Used::new();
    let type_name = npp.first_string(&["kParamNoiseType"]);
    let file_path = n.first_string(&["relativePathToNoiseSample", "pathToNoiseSample"]);
    let file = basename(&file_path);
    let probe = if type_name.is_empty() { file } else { type_name.as_str() };
    let (ty, kind) = noise_kind(probe);
    ctx.set(171, ty as f64);
    if !type_name.is_empty() {
        n_used.push("kParamNoiseType");
    }
    if !file.is_empty() || !type_name.is_empty() {
        let shown = strip_suffix_ci(if file.is_empty() { &type_name } else { file }, &[".wav", ".flac"]);
        let ours = NOISE_NAMES[ty];
        match kind {
            NoiseMatch::Same => ctx.applied(),
            NoiseMatch::Similar => ctx.approx(
                "Oscillator3.NoiseOsc3.noiseSample",
                format!(
                    "noise sample \"{}\" cannot be played here yet; our {} noise, the closest kind, plays instead",
                    shown, ours
                ),
            ),
            NoiseMatch::Other => ctx.approx(
                "Oscillator3.NoiseOsc3.noiseSample",
                format!(
                    "noise sample \"{}\" cannot be played here yet; our {} noise plays instead",
                    shown, ours
                ),
            ),
        }
    }
    if npp.has("kParamOneShot") {
        n_used.push("kParamOneShot");
        ctx.set(
            174,
            if npp.num_or("kParamOneShot", f64::NAN) >= 0.5 {
                1.0
            } else {
                0.0
            },
        );
        ctx.applied();
    } else {
        ctx.set(174, 0.0);
    }
    for key in ["kParamRandomPhase", "kParamInitialPhase"] {
        if npp.has(key) {
            n_used.push(key);
            ctx.approx(
                &format!("Oscillator3.NoiseOsc3.{}", key),
                "noise start phase is not adjustable here",
            );
        }
    }
    leftovers(ctx, "Oscillator3", pp, &used);
    leftovers(ctx, "Oscillator3.NoiseOsc3", npp, &n_used);
}

fn map_sub(ctx: &mut Mapped, data: &Map) {
    let m = data.obj("Oscillator4");
    let pp = plain(m);
    let used = apply_keys(ctx, "Oscillator4", pp, &SUB_KEYS, 0);
    let spp = plain(m.and_then(|m| m.obj("SubOsc4")));
    let shape = spp.get("kParamShape").filter(|v| **v != Value::Undef);
    let hit = shape.and_then(|v| lookup(REF_SUB_SHAPES, v));
    ctx.set(161, hit.map_or(0.0, |h| h.0));
    if let Some(v) = shape {
        match hit {
            None => ctx.unsupported("Oscillator4.SubOsc4.kParamShape", format!("shape {}", fmt_val(v))),
            Some(_) => ctx.applied(),
        }
    }
    leftovers(ctx, "Oscillator4", pp, &used);
    leftovers(ctx, "Oscillator4.SubOsc4", spp, &["kParamShape"]);
}

fn map_routing(ctx: &mut Mapped, data: &Map) {
    const DEFAULT_DEST: [&str; 7] = [
        "kRoutingDestFilter",
        "kRoutingDestMain",
        "kRoutingDestMain",
        "kRoutingDestMain",
        "kRoutingDestMain",
        "kRoutingDestMain",
        "kRoutingDestMain",
    ];
    ctx.set(165, 0.0);
    for s in 0..7 {
        let path = format!("RoutingSlot{}", s);
        let pp = plain(data.obj(&path));
        let dest_v = pp
            .get("kParamRoutingDest")
            .filter(|v| !matches!(v, Value::Null | Value::Undef));
        let default = Value::str_v(DEFAULT_DEST[s]);
        let dest_v = dest_v.unwrap_or(&default);
        let dest = dest_v.as_str().unwrap_or("");
        let bal = pp.num_or("kParamFilterBalance", -100.0);
        let ch = MIX_CH[s];
        if s < 5 {
            let route = match dest {
                "kRoutingDestFilter" if bal <= -99.5 => Some(0.0),
                "kRoutingDestFilter" if bal >= 99.5 => Some(1.0),
                "kRoutingDestFilter" => Some(2.0),
                "kRoutingDestMain" | "kRoutingDestMaster" => Some(3.0),
                "kRoutingDestDirect" => Some(4.0),
                "kRoutingDestNone" => Some(5.0),
                _ => None,
            };
            let id = if s < 3 {
                osc_id(s, 19)
            } else if s == 3 {
                175
            } else {
                2305
            };
            match route {
                None => ctx.unsupported(
                    &format!("{}.kParamRoutingDest", path),
                    format!("destination {}", fmt_val(dest_v)),
                ),
                Some(r) => {
                    ctx.set(id, r);
                    if s == 4 {
                        ctx.set(2404, r);
                    }
                    ctx.set(2300 + ch, jclamp((bal + 100.0) / 200.0, 0.0, 1.0));
                    if pp.has("kParamRoutingDest") {
                        ctx.applied();
                    }
                    if pp.has("kParamFilterBalance") {
                        ctx.applied();
                    }
                }
            }
        } else {
            let out = match dest {
                "kRoutingDestDirect" => 1.0,
                "kRoutingDestNone" => 2.0,
                _ => 0.0,
            };
            ctx.set(2332 + (s as u32 - 5), out);
            if s == 5 {
                ctx.set(5, if dest == "kRoutingDestFilter" { 1.0 } else { 0.0 });
            }
            if pp.has("kParamRoutingDest") {
                if s == 6 && dest == "kRoutingDestFilter" {
                    ctx.unsupported(&format!("{}.kParamRoutingDest", path), "filter 2 into filter 1");
                } else {
                    ctx.applied();
                }
            }
            if pp.has("kParamFilterBalance") {
                ctx.unsupported(
                    &format!("{}.kParamFilterBalance", path),
                    "filter outputs have no balance here",
                );
            }
        }
        for (b, key) in ["kParamFXBus1Level", "kParamFXBus2Level"].iter().enumerate() {
            ctx.set(2310 + 2 * ch + b as u32, jclamp(pp.num_or(key, 0.0) / 100.0, 0.0, 1.0));
            if pp.has(key) {
                ctx.applied();
            }
        }
        leftovers(
            ctx,
            &path,
            pp,
            &[
                "kParamRoutingDest",
                "kParamFilterBalance",
                "kParamFXBus1Level",
                "kParamFXBus2Level",
            ],
        );
    }
}

fn map_filters(ctx: &mut Mapped, data: &Map) {
    for f in 0..2 {
        let path = format!("VoiceFilter{}", f);
        let pp = plain(data.obj(&path));
        let used = apply_keys(ctx, &path, pp, &FILTER_KEYS, f);
        leftovers(ctx, &path, pp, &used);
    }
}

fn map_envs(ctx: &mut Mapped, data: &Map) {
    for e in 0..4 {
        let path = format!("Env{}", e);
        let pp = plain(data.obj(&path));
        let mut used = apply_keys(ctx, &path, pp, &ENV_KEYS, e);
        if let Some(sync) = pp.get("kParamBeatSync") {
            used.push("kParamBeatSync");
            let on = sync.num() >= 0.5;
            ctx.set(envelope::extra_id(e, envelope::X_BPM), if on { 1.0 } else { 0.0 });
            let key = format!("{}.kParamBeatSync", path);
            if on {
                for (k, field) in envelope::STAGE_FIELDS.into_iter().enumerate() {
                    let ms = ctx.get(env_id(e, field)).unwrap_or(0.0) as f32;
                    ctx.set(
                        envelope::extra_id(e, envelope::X_DIV + k as u32),
                        envelope::nearest_division(ms, ENV_SYNC_BPM) as f64,
                    );
                }
                ctx.approx(&key, "note values: the nearest to the stored times at 120 BPM");
            } else {
                ctx.applied();
            }
        }
        leftovers(ctx, &path, pp, &used);
    }
}

/// A reference curve: x, y from the top, bend 0..1 with 0.5 straight (`numPoints + 1` entries).
pub struct Curve {
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    pub c: Option<Vec<f64>>,
}

impl Curve {
    pub fn from_map(cd: &Map) -> Option<Curve> {
        let x = cd.get("xVals")?.numbers()?;
        let y = cd.get("yVals")?.numbers()?;
        let c = cd.get("curveVals").and_then(Value::numbers);
        Some(Curve { x, y, c })
    }
}

pub struct Graph {
    pub points: Vec<Point>,
    pub bent: bool,
    pub truncated: bool,
}

/// Reference curve -> our graph points (at most 64).
pub fn curve_to_points(cd: &Curve) -> Option<Graph> {
    if cd.x.len() < 2 || cd.y.len() < cd.x.len() {
        return None;
    }
    let n = cd.x.len().min(64);
    let mut pts: Vec<Point> = Vec::with_capacity(n);
    let mut bent = false;
    for i in 0..n {
        let x = jclamp(nz(cd.x[i], 0.0), 0.0, 1.0);
        let y = jclamp(1.0 - nz(cd.y[i], 0.0), 0.0, 1.0);
        let cv = cd.c.as_ref().and_then(|c| c.get(i).copied()).unwrap_or(0.5);
        let c = if cv.is_finite() {
            jclamp((cv - 0.5) * 2.0, -1.0, 1.0)
        } else {
            0.0
        };
        if c.abs() > 1e-3 {
            bent = true;
        }
        let x = pts.last().map_or(x, |p| jmax(x, p[0]));
        pts.push([x, y, c]);
    }
    pts[0][0] = 0.0;
    pts[n - 1][0] = 1.0;
    Some(Graph {
        points: pts,
        bent,
        truncated: cd.x.len() > 64,
    })
}

/// Reference curve -> at most `MOD_CURVE_POINTS` points for our editable matrix curve. Longer curves
/// are resampled evenly in x (straight segments); the flag says that happened.
pub fn curve_to_mod_points(cd: &Curve) -> Option<(Vec<Point>, bool)> {
    let g = curve_to_points(cd)?;
    if g.points.len() <= MOD_CURVE_POINTS {
        return Some((g.points, false));
    }
    let src = &g.points;
    let at = |x: f64| {
        for w in src.windows(2) {
            let (a, b) = (w[0], w[1]);
            if x <= b[0] {
                let t = if b[0] > a[0] { (x - a[0]) / (b[0] - a[0]) } else { 1.0 };
                return a[1] + (b[1] - a[1]) * t;
            }
        }
        src[src.len() - 1][1]
    };
    let last = (MOD_CURVE_POINTS - 1) as f64;
    let pts = (0..MOD_CURVE_POINTS)
        .map(|i| {
            let x = i as f64 / last;
            [x, jclamp(at(x), 0.0, 1.0), 0.0]
        })
        .collect();
    Some((pts, true))
}

fn map_lfos(ctx: &mut Mapped, data: &Map) {
    for l in 0..NUM_LFOS {
        let path = format!("LFO{}", l);
        let m = data.obj(&path).unwrap_or(&EMPTY);
        let pp = plain(Some(m));
        let mut used = apply_keys(ctx, &path, pp, &LFO_KEYS, l);
        // Rate: synced by default. Both modes store 100 * knob^4; synced, the knob steps through the divisions
        // of the older format's BPM rate knob (`fxp::lfo_division`).
        let sync = pp.num_or("kParamBeatSync", 1.0) >= 0.5;
        let rate = pp.num_or("kParamRate", 6.25);
        let trip = pp.num_or("kParamTriplets", 0.0) >= 0.5;
        let dot = pp.num_or("kParamDotted", 0.0) >= 0.5;
        let x10 = pp.num_or("kParamRate10x", 0.0) >= 0.5;
        used.extend([
            "kParamBeatSync",
            "kParamRate",
            "kParamTriplets",
            "kParamDotted",
            "kParamRate10x",
        ]);
        ctx.set(lfo_param_id(l, 4), if sync { 1.0 } else { 0.0 });
        let opts = (trip as u8) | ((dot as u8) << 1) | ((x10 as u8) << 2);
        ctx.set(
            lfox_id(l, 3),
            if trip {
                1.0
            } else if dot {
                2.0
            } else {
                0.0
            },
        );
        let rate_path = format!("{}.kParamRate", path);
        if sync {
            let knob = jmin(1.0, fm::pow(jmax(0.0, rate) / 100.0, 0.25));
            let (div, note) = fxp::lfo_division(js_round(knob * 228.0) / 228.0);
            ctx.set(lfo_param_id(l, 5), div as f64);
            if pp.has("kParamRate") {
                match note {
                    Some(n) => ctx.approx(&rate_path, n),
                    None => ctx.applied(),
                }
            }
        } else {
            // the same knob law: 100 * knob^4 Hz, x10 as the switch
            let lo = LFO_MIN_HZ as f64;
            ctx.set(lfo_param_id(l, 3), jclamp(rate, lo, LFO_KNOB_MAX_HZ as f64));
            if pp.has("kParamRate") {
                if rate < lo {
                    ctx.approx(&rate_path, "rate below 0.01 Hz raised to 0.01 Hz");
                } else {
                    ctx.applied();
                }
            }
        }
        ctx.set(1790 + l as u32, opts as f64);
        // DELAY and RISE arrive in seconds
        ctx.set(3722 + 4 * l as u32, 0.0);
        for key in ["kParamBeatSync", "kParamTriplets", "kParamDotted", "kParamRate10x"] {
            if pp.has(key) {
                ctx.applied();
            }
        }
        let cd = m.obj("curveData");
        let lb = cd
            .filter(|cd| !cd.undef("loopbackPointNum"))
            .map(|cd| cd.num_or("loopbackPointNum", f64::NAN));
        match cd.and_then(Curve::from_map).as_ref().and_then(curve_to_points) {
            Some(g) => {
                ctx.set(1780 + l as u32, 1.0);
                // loopbackPointNum: the point the loop restarts at; the last point or past it means none
                let lp = lb.filter(|v| v.is_finite() && *v >= 0.0 && *v + 1.0 < g.points.len() as f64);
                ctx.set(3723 + 4 * l as u32, lp.map_or(0.0, |v| fm::floor(v) + 1.0));
                if lb.is_some_and(f64::is_finite) {
                    ctx.applied();
                }
                if g.bent || g.truncated {
                    let note = if g.truncated {
                        "shape cut to 64 points"
                    } else {
                        "segment curvature approximated"
                    };
                    ctx.approx(&format!("{}.curveData", path), note);
                } else {
                    ctx.applied();
                }
                ctx.graphs.push((l, g.points));
            }
            None => ctx.set(1780 + l as u32, 0.0),
        }
        if m.obj("pathData").is_some_and(|p| !p.is_empty()) {
            ctx.unsupported(&format!("{}.pathData", path), "path LFO trajectory");
        }
        leftovers(ctx, &path, pp, &used);
    }
}

fn map_macros(ctx: &mut Mapped, data: &Map) {
    for m in 0..NUM_MACROS {
        let path = format!("Macro{}", m);
        let pp = plain(data.obj(&path));
        ctx.set(10 + m as u32, jclamp(pp.num_or("kParamValue", 0.0) / 100.0, 0.0, 1.0));
        if pp.has("kParamValue") {
            ctx.applied();
        }
        leftovers(ctx, &path, pp, &["kParamValue"]);
    }
}

fn map_global(ctx: &mut Mapped, data: &Map) {
    let pp = plain(data.obj("Global0"));
    let mut used = apply_keys(ctx, "Global0", pp, &GLOBAL_KEYS, 0);
    used.extend(["kParamFXBus1Vol", "kParamFXBus2Vol"]);
    leftovers(ctx, "Global0", pp, &used);
}

/// Where an effect of the file landed: (type, position in its rack, whether it is a copy).
struct Placed {
    ty: String,
    pos: usize,
    is_copy: bool,
}

enum FxPlaced {
    Primary(u32, String),
    Copy(String),
}

fn map_fx_entry(ctx: &mut Mapped, r: usize, entry: &Map, taken: &mut Vec<u32>, last_primary: u8) -> Option<FxPlaced> {
    let ty = entry
        .iter()
        .find(|(k, v)| k.starts_with("FX") && v.as_map().is_some())
        .map(|e| e.0);
    let Some(ty) = ty else {
        let what = entry.get("type").map_or("undefined".into(), fmt_val);
        ctx.unsupported(&format!("FXRack{}.FX", r), format!("effect type {}", what));
        return None;
    };
    let path = format!("FXRack{}.{}", r, ty);
    let pp = plain(entry.obj(ty));
    let Some(spec) = fx_spec(ty, pp) else {
        ctx.unsupported(&path, "effect not available");
        return None;
    };
    if taken.contains(&spec.m) {
        let kind = spec.m as u8;
        if !bass_synth_dsp::fx::slots::copyable(kind) {
            ctx.unsupported(&path, "second instance of this effect cannot be copied");
            return None;
        }
        if ctx.fx_copies.len() >= bass_synth_dsp::fx::slots::MAX_COPIES {
            ctx.unsupported(&path, "duplicate effect exceeds maximum copy limit (8)");
            return None;
        }
        let mut sub = Mapped::default();
        let mut used = apply_keys(&mut sub, &path, pp, spec.keys, 0);
        if spec.m == 8 && pp.num_or("kParamRatio", 0.0) >= COMP_LIMIT_RATIO {
            sub.set(2167, 2.0);
        }
        for &(id, v) in spec.fixed {
            sub.set(id, v);
        }
        used.push("kParamEnable");
        let bypass = !pp.undef("kParamEnable") && pp.num_or("kParamEnable", f64::NAN) < 0.5;
        sub.set(2000 + spec.m, if bypass { 1.0 } else { 0.0 });
        sub.applied();
        leftovers(&mut sub, &path, pp, &used);
        let params: Vec<(u32, f64)> = bass_synth_dsp::fx::slots::kind_ids(kind)
            .filter_map(|id| sub.get(id).map(|v| (id, v)))
            .collect();
        ctx.fx_copies.push(FxCopy {
            kind,
            bus: r as u8,
            after: last_primary,
            params,
        });
        ctx.report.applied += sub.report.applied;
        ctx.report.approximated.extend(sub.report.approximated);
        ctx.report.unsupported.extend(sub.report.unsupported);
        return Some(FxPlaced::Copy(ty.into()));
    }
    taken.push(spec.m);
    let mut used = apply_keys(ctx, &path, pp, spec.keys, 0);
    if spec.m == 8 && pp.num_or("kParamRatio", 0.0) >= COMP_LIMIT_RATIO {
        ctx.set(2167, 2.0);
    }
    ctx.set(spec.on, 1.0);
    for &(id, v) in spec.fixed {
        ctx.set(id, v);
    }
    used.push("kParamEnable");
    let bypass = !pp.undef("kParamEnable") && pp.num_or("kParamEnable", f64::NAN) < 0.5;
    ctx.set(2000 + spec.m, if bypass { 1.0 } else { 0.0 });
    ctx.set(2032 + spec.m, r as f64);
    ctx.applied();
    leftovers(ctx, &path, pp, &used);
    Some(FxPlaced::Primary(spec.m, ty.into()))
}

/// FX racks; returns where each effect of the file landed, for matrix destinations.
fn map_fx(ctx: &mut Mapped, data: &Map) -> Vec<Placed> {
    let mut placed = Vec::new();
    let mut taken = Vec::new();
    for r in 0..3 {
        let list = match data.obj(&format!("FXRack{}", r)).and_then(|rack| rack.get("FX")) {
            Some(Value::Arr(a)) => a.as_slice(),
            _ => &[],
        };
        let mut last_primary = bass_synth_dsp::fx::slots::HEAD;
        for (pos, entry) in list.iter().enumerate() {
            let Some(entry) = entry.as_map() else { continue };
            match map_fx_entry(ctx, r, entry, &mut taken, last_primary) {
                Some(FxPlaced::Primary(m, ty)) => {
                    last_primary = m as u8;
                    placed.push(Placed {
                        ty,
                        pos,
                        is_copy: false,
                    });
                }
                Some(FxPlaced::Copy(ty)) => {
                    placed.push(Placed { ty, pos, is_copy: true });
                }
                None => {}
            }
        }
    }
    // Modules not in the file are switched off and queued after the used ones.
    for m in 0..ALL_FX_MODULES {
        if !taken.contains(&m) {
            ctx.set(FX_ON_IDS[m as usize], 0.0);
            ctx.set(2000 + m, 0.0);
            ctx.set(2032 + m, 0.0);
        }
    }
    let order = taken
        .iter()
        .copied()
        .chain((0..ALL_FX_MODULES).filter(|m| !taken.contains(m)));
    for (i, m) in order.enumerate() {
        ctx.set(
            if i < 11 {
                1400 + i as u32
            } else {
                2048 + (i as u32 - 11)
            },
            m as f64,
        );
    }
    let gp = plain(data.obj("Global0"));
    for (b, key) in ["kParamFXBus1Vol", "kParamFXBus2Vol"].iter().enumerate() {
        if gp.has(key) {
            ctx.set(2340 + b as u32, level_db(gp.num_or(key, f64::NAN), -36.0, 12.0));
            ctx.approx(&format!("Global0.{}", key), LEVEL_LAW_NOTE);
        }
    }
    placed
}

enum MatrixDest {
    Found(Dest),
    CopyTarget,
    Missing,
}

fn matrix_dest(row: &Map, placed: &[Placed]) -> MatrixDest {
    let Some(ty) = row
        .get("destModuleTypeString")
        .filter(|v| v.truthy())
        .map(Value::js_string)
    else {
        return MatrixDest::Missing;
    };
    let p = row.get("destModuleParamName").map(Value::js_string).unwrap_or_default();
    let mi = nz(row.num_or("destModuleID", f64::NAN), 0.0);
    if let Some(d) = synth_dest(&ty, &p, mi) {
        return d.map_or(MatrixDest::Missing, MatrixDest::Found);
    }
    let Some(d) = fx_dest(&ty, &p) else {
        return MatrixDest::Missing;
    };
    if placed
        .iter()
        .any(|pl| !pl.is_copy && pl.ty == ty && pl.pos as f64 == mi)
    {
        MatrixDest::Found(d)
    } else if placed.iter().any(|pl| pl.is_copy && pl.ty == ty && pl.pos as f64 == mi) {
        MatrixDest::CopyTarget
    } else {
        MatrixDest::Missing
    }
}

fn valid_dest(d: &Dest) -> Option<u32> {
    (d.id >= 0.0 && d.id.fract() == 0.0 && d.id <= u32::MAX as f64 && is_mod_dest(d.id as u32)).then_some(d.id as u32)
}

/// A matrix row's loaded curve `flex[i]`: i = 0 the main source curve, 1 the aux curve (reference
/// file-format doc: flex[0]'s points matched loaded shape files exactly; flex[1] is inferred).
fn flex_curve(row: &Map, i: usize) -> Option<Curve> {
    let Value::Arr(list) = row.get("flex")? else {
        return None;
    };
    Curve::from_map(list.get(i)?.as_map()?)
}

fn map_matrix(ctx: &mut Mapped, data: &Map, placed: &[Placed]) {
    let mut slot = 0;
    for s in 0..NUM_MOD_SLOTS {
        let path = format!("ModSlot{}", s);
        let Some(row) = data.obj(&path) else { continue };
        let Some(Value::Arr(source)) = row.get("source") else {
            continue;
        };
        let pp = plain(Some(row));
        let src_v = source.first().cloned().unwrap_or(Value::Undef);
        let aux_v = source.get(1).cloned().unwrap_or(Value::Undef);
        if !src_v.truthy() {
            continue;
        }
        let label = format!(
            "{}.{}",
            row.get("destModuleTypeString")
                .filter(|v| v.truthy())
                .map_or("?".into(), Value::js_string),
            row.get("destModuleParamName")
                .filter(|v| v.truthy())
                .map_or("?".into(), Value::js_string)
        );
        let Some(src) = mod_source(&src_v) else {
            ctx.unsupported(
                &format!("{}.source", path),
                format!("mod source #{} → {}", src_v.js_string(), label),
            );
            continue;
        };
        let dest = match matrix_dest(row, placed) {
            MatrixDest::Found(d) => Some(d),
            MatrixDest::CopyTarget => {
                ctx.unsupported(
                    &format!("{}.dest", path),
                    format!("destination {} (duplicate FX copy has no modulation target)", label),
                );
                continue;
            }
            MatrixDest::Missing => None,
        };
        let Some(id) = dest.as_ref().and_then(valid_dest) else {
            ctx.unsupported(&format!("{}.dest", path), format!("destination {}", label));
            continue;
        };
        let dest = dest.unwrap_or(Dest {
            id: 0.0,
            scale: 1.0,
            note: None,
        });
        let amt = pp.num_or("kParamAmount", 0.0) / 100.0;
        let aux = if aux_v.truthy() { mod_source(&aux_v) } else { None };
        let field = |k| mod_slot_param_id(slot, k);
        ctx.set(field(0), src.0);
        ctx.set(field(1), id as f64);
        ctx.set(field(2), jclamp(amt * dest.scale, -1.0, 1.0));
        ctx.set(
            field(3),
            if pp.num_or("kParamBipolar", 0.0) >= 0.5 {
                1.0
            } else {
                0.0
            },
        );
        ctx.set(field(4), 0.0);
        ctx.set(field(5), aux.map_or(0.0, |a| a.0));
        ctx.set(
            field(7),
            if pp.num_or("kParamAuxInverted", 0.0) >= 0.5 {
                1.0
            } else {
                0.0
            },
        );
        ctx.set(field(6), 0.0);
        let curve = if pp.has("kParamAuxCurve") {
            jclamp(pp.num_or("kParamAuxCurve", f64::NAN) / 100.0, -1.0, 1.0)
        } else {
            0.0
        };
        ctx.set(mtx_aux_curve_id(slot), curve);
        let mut notes: Vec<String> = Vec::new();
        if !src.1 {
            notes.push(format!("source #{} identity assumed", src_v.js_string()));
        }
        match aux {
            None if aux_v.truthy() => notes.push(format!("aux source #{} dropped", aux_v.js_string())),
            Some((_, false)) => notes.push(format!("aux source #{} identity assumed", aux_v.js_string())),
            _ => {}
        }
        if let Some(n) = dest.note {
            notes.push(n.into());
        }
        if (amt * dest.scale).abs() > 1.0 {
            notes.push("amount clamped".into());
        }
        if pp.has("kParamMainCurveData") {
            match flex_curve(row, 0).and_then(|c| curve_to_mod_points(&c)) {
                Some((pts, cut)) => {
                    ctx.curves.push((slot, false, pts));
                    if cut {
                        notes.push("source curve resampled to 16 points (tension lost)".into());
                    }
                }
                None => notes.push("custom source curve ignored".into()),
            }
        }
        if pp.has("kParamAuxCurveData") {
            match flex_curve(row, 1).and_then(|c| curve_to_mod_points(&c)) {
                Some((pts, cut)) => {
                    ctx.curves.push((slot, true, pts));
                    notes.push("aux curve taken from the row's second curve (layout not published)".into());
                    if cut {
                        notes.push("aux curve resampled to 16 points (tension lost)".into());
                    }
                }
                None => notes.push("aux curve data ignored".into()),
            }
        }
        if pp.has("kParamCurveIn") {
            notes.push("custom source curve ignored".into());
        }
        if pp.has("kParamAuxCurve") {
            notes.push("aux curve amount law not published".into());
        }
        if notes.is_empty() {
            ctx.applied();
        } else {
            ctx.approx(&format!("{}.dest", path), format!("{}: {}", label, notes.join("; ")));
        }
        slot += 1;
    }
    for s in slot..NUM_MOD_SLOTS {
        for k in 0..8 {
            ctx.set(mod_slot_param_id(s, k), 0.0);
        }
        ctx.set(mtx_aux_curve_id(s), 0.0);
    }
}

/// Reference arp shape names -> our shape index (the `factory_arps` name order: Up, Down, Up/Down,
/// Down/Up, Up+Down, Down+Up, ..., As Played). "Pattern" is the step editor, which we do not import.
const REF_ARP_SHAPES: Enum = &[
    ("Up", 0.0, true),
    ("Down", 1.0, true),
    ("UpDown", 2.0, true),
    ("DownUp", 3.0, true),
    ("UpAndDown", 4.0, true),
    ("DownAndUp", 5.0, true),
    ("ThumbUp", 6.0, true),
    ("ThumbUD", 7.0, true),
    ("PinkyUp", 8.0, true),
    ("PinkyUD", 9.0, true),
    ("Converge", 10.0, true),
    ("Diverge", 11.0, true),
    ("ConvAndDiv", 12.0, true),
    ("Chord", 13.0, true),
    ("Rand", 14.0, true),
    ("RandNoDup", 15.0, true),
    ("RandDrift", 16.0, true),
    ("RandOnce", 17.0, true),
    ("Played", 18.0, true),
];

fn bool01(v: f64) -> f64 {
    if v >= 0.5 {
        1.0
    } else {
        0.0
    }
}

struct ArpK {
    key: &'static str,
    id: u32,
    f: fn(f64) -> f64,
    note: Option<&'static str>,
}

/// ArpClip settings we can carry over; the reference keys keep their names (manual p.248-262).
static ARP_KEYS: [ArpK; 16] = [
    // GATE is a percentage of the step; ours is a fraction of the rate (0.01..2).
    ArpK {
        key: "kParamGate",
        id: 1504,
        f: |v| jclamp(v / 100.0, 0.01, 2.0),
        note: None,
    },
    ArpK {
        key: "kParamChance",
        id: 1912,
        f: |v| jclamp(v / 100.0, 0.0, 1.0),
        note: None,
    },
    ArpK {
        key: "kParamOffset",
        id: 1910,
        f: |v| v.round(),
        note: None,
    },
    ArpK {
        key: "kParamRepeats",
        id: 1911,
        f: |v| v.round(),
        note: None,
    },
    // SHIFT and RANGE of the transpose pane (the range shape is handled below).
    ArpK {
        key: "kParamTransposeShift",
        id: 1906,
        f: |v| v.round(),
        note: None,
    },
    ArpK {
        key: "kParamTransposeRange",
        id: 1907,
        f: |v| v.round(),
        note: None,
    },
    ArpK {
        key: "kParamThru",
        id: 1909,
        f: bool01,
        note: None,
    },
    ArpK {
        key: "kParamTriplets",
        id: 1904,
        f: bool01,
        note: None,
    },
    ArpK {
        key: "kParamDotted",
        id: 1905,
        f: bool01,
        note: None,
    },
    // Retrigger pane: LAUNCH, NOTE and FIRST are named; RATE enable is the beat retrigger flag.
    ArpK {
        key: "kParamLaunchRetrig",
        id: 1914,
        f: bool01,
        note: None,
    },
    ArpK {
        key: "kParamBeatRetrig",
        id: 1915,
        f: bool01,
        note: Some("rate retrigger taken from kParamBeatRetrig"),
    },
    ArpK {
        key: "kParamNoteRetrig",
        id: 1917,
        f: bool01,
        note: None,
    },
    ArpK {
        key: "kParamFirstNoteRetrig",
        id: 1918,
        f: bool01,
        note: None,
    },
    ArpK {
        key: "kParamVeloEnabled",
        id: 1919,
        f: bool01,
        note: None,
    },
    ArpK {
        key: "kParamVeloRetrig",
        id: 1920,
        f: bool01,
        note: None,
    },
    ArpK {
        key: "kParamVeloTarget",
        id: 1922,
        f: |v| jclamp(v / 100.0, 0.0, 1.0),
        note: None,
    },
];

/// Reference arp shape name or index -> our shape index, and whether it was an exact name.
/// The format writes bare names ("UpDown"); a "k" prefix is accepted too, and a number is taken as index.
fn arp_shape(v: &Value) -> Option<(f64, bool)> {
    match v {
        Value::Num(x) if x.fract() == 0.0 && *x >= 0.0 && *x < REF_ARP_SHAPES.len() as f64 => Some((*x, false)),
        _ => {
            let s = v.as_str()?;
            let bare = s.strip_prefix('k').unwrap_or(s);
            REF_ARP_SHAPES.iter().find(|e| e.0 == bare).map(|e| (e.1, true))
        }
    }
}

fn map_arp(ctx: &mut Mapped, data: &Map) {
    let arp0 = plain(data.obj("Arp0"));
    if arp0.num_or("kParamEnabled", 0.0) < 0.5 {
        ctx.set(1500, 0.0);
        return;
    }
    // kParamActiveClipID is the 0-based ArpClip slot index (default 0). The schema
    // documents it as an "ArpClip slot index" (default 0, max 11), and the factory presets agree:
    // ARP - Daftronic stores 1 and its only settings live in ArpClip1, not ArpClip0.
    let slot = match arp0.get("kParamActiveClipID") {
        Some(v) => (v.num().round().max(0.0) as usize).min(11),
        None => 0,
    };
    let path = format!("ArpClip{}", slot);
    let cpp = plain(data.obj(&path));
    let shape = cpp.get("kParamShape");
    match shape.and_then(arp_shape) {
        Some((x, exact)) => {
            ctx.set(1900, x);
            ctx.set(1500, 1.0);
            if exact {
                ctx.applied();
            } else {
                ctx.approx(&format!("{}.kParamShape", path), "numeric shape taken as index");
            }
        }
        None => {
            ctx.set(1500, 0.0);
            match shape {
                Some(v) => {
                    let name = v.as_str().unwrap_or("");
                    let note = if name.strip_prefix('k').unwrap_or(name) == "Pattern" {
                        "arp pattern shape not imported (arp left off)".to_string()
                    } else {
                        format!("arp shape \"{}\" has no equivalent (arp left off)", v.js_string())
                    };
                    ctx.unsupported(&format!("{}.kParamShape", path), note);
                }
                None => ctx.unsupported("Arp0.kParamEnabled", "arpeggiator pattern not imported (arp left off)"),
            }
        }
    }
    if arp0.has("kParamActiveClipID") {
        ctx.set(1924, slot as f64);
    }
    let mut used: Used = Vec::new();
    if cpp.has("kParamShape") {
        used.push("kParamShape");
    }
    for spec in &ARP_KEYS {
        let Some(v) = cpp.get(spec.key) else { continue };
        ctx.set(spec.id, (spec.f)(v.num()));
        let p = format!("{}.{}", path, spec.key);
        match spec.note {
            Some(n) => ctx.approx(&p, n),
            None => ctx.applied(),
        }
        used.push(spec.key);
    }
    // Range shape uses the same names, but our range list stops before As Played.
    if let Some(v) = cpp.get("kParamTransposeShape") {
        used.push("kParamTransposeShape");
        match arp_shape(v).filter(|s| s.0 < 18.0) {
            Some((x, _)) => {
                ctx.set(1908, x);
                ctx.applied();
            }
            None => ctx.unsupported(
                &format!("{}.kParamTransposeShape", path),
                format!("range shape \"{}\" has no equivalent", v.js_string()),
            ),
        }
    }
    leftovers(ctx, &path, cpp, &used);
    leftovers(ctx, "Arp0", arp0, &["kParamEnabled", "kParamActiveClipID"]);
}

fn map_performance(ctx: &mut Mapped, data: &Map) {
    map_arp(ctx, data);
    if plain(data.obj("ClipPlayer0")).num_or("kParamEnabled", f64::NAN) >= 0.5 {
        ctx.unsupported("ClipPlayer0.kParamEnabled", "clip player not imported");
    }
    ctx.set(1929, 0.0);
}

/// Decoded parameter tree -> engine parameters, LFO graphs, embedded tables and samples, report.
pub fn map_preset(data: &Map) -> Mapped {
    let mut ctx = Mapped::default();
    for o in 0..3 {
        map_oscillator(&mut ctx, data, o);
    }
    map_noise(&mut ctx, data);
    map_sub(&mut ctx, data);
    map_routing(&mut ctx, data);
    map_filters(&mut ctx, data);
    map_envs(&mut ctx, data);
    map_lfos(&mut ctx, data);
    map_macros(&mut ctx, data);
    map_global(&mut ctx, data);
    let placed = map_fx(&mut ctx, data);
    map_matrix(&mut ctx, data, &placed);
    map_performance(&mut ctx, data);
    ctx.put(2000 + X2_FX_REV as u32, FX_REV as f64);
    ctx
}

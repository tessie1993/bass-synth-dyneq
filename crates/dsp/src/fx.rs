//! the reference synth Bass FX Rack:
//! - Distortion (Tube, SoftClip, HardClip, Diode, Wavefold, Bitcrush) with Low/High bass-safe splitter
//! - Hyper / Dimension Stereo Chorus Widener
//! - 3-Band OTT-style Multiband Upward/Downward Compressor
//! - Stereo Ping-Pong Delay
//! - Mono-Below-X Bass Utility (keeps sub mono & phase-coherent!)
//! - the reference synth rack structure: per-module bypass, level and bus (MAIN, BUS 1, BUS 2), see `FX2`
//! - Convolve: partitioned zero-latency convolution with built-in and imported impulse responses

use crate::filter::{StereoSynthFilter, SynthFilterParams, SynthFilterType};
use crate::math::{flush_denormal, ms_to_coeff};
use std::f32::consts::{PI, TAU};

pub mod convolve;
pub mod curve;
pub mod delay_line;
pub mod dynamics;
pub mod latency;
pub mod mix;
pub mod oversample;
pub mod reverb;
pub mod slots;
pub mod sync;

pub use convolve::{X2_CONV, X2_CONV_REV, X2_IN_CONV};
use delay_line::DelayLine;
use latency::LatComp;
use mix::dry_wet;

pub const NUM_DIST_TYPES: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum DistType {
    Tube = 0,
    SoftClip = 1,
    HardClip = 2,
    Diode = 3,
    Wavefold = 4,
    Bitcrush = 5,
    LinFold = 6,
    ZeroSquare = 7,
    Downsample = 8,
    Asym = 9,
    Rectify = 10,
    SineShaper = 11,
    Diode2 = 12,
    StompBox = 13,
    TapeSat = 14,
    SoftSat = 15,
}

impl DistType {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::SoftClip,
            2 => Self::HardClip,
            3 => Self::Diode,
            4 => Self::Wavefold,
            5 => Self::Bitcrush,
            6 => Self::LinFold,
            7 => Self::ZeroSquare,
            8 => Self::Downsample,
            9 => Self::Asym,
            10 => Self::Rectify,
            11 => Self::SineShaper,
            12 => Self::Diode2,
            13 => Self::StompBox,
            14 => Self::TapeSat,
            15 => Self::SoftSat,
            _ => Self::Tube,
        }
    }

    pub fn from_index(v: usize) -> Self {
        Self::from_u8(v.min(NUM_DIST_TYPES - 1) as u8)
    }
}

pub const FX_MODULES: usize = 14;
pub const FX_EXT_LEN: usize = 45;

pub const M_DIST: u8 = 0;
pub const M_HYPER: u8 = 1;
pub const M_OTT: u8 = 2;
pub const M_DELAY: u8 = 3;
pub const M_CHORUS: u8 = 4;
pub const M_FLANGER: u8 = 5;
pub const M_PHASER: u8 = 6;
pub const M_REVERB: u8 = 7;
pub const M_COMP: u8 = 8;
pub const M_EQ: u8 = 9;
pub const M_SHIFT: u8 = 10;
pub const M_FILTER: u8 = 11;
pub const M_UTIL: u8 = 12;
pub const M_CONV: u8 = 13;

/// The convolver came last: patches from before it hold the first thirteen slots and leave the
/// fourteenth at its default, so it never displaces a stored module.
pub const DEFAULT_FX_ORDER: [u8; FX_MODULES] = [
    M_EQ, M_COMP, M_DIST, M_CHORUS, M_FLANGER, M_PHASER, M_HYPER, M_OTT, M_SHIFT, M_DELAY, M_REVERB, M_FILTER, M_UTIL,
    M_CONV,
];

/// the reference synth rack params (ids 2000 + index): (min, max, default).
pub const FX2_LEN: usize = 200;
pub const FX_SLOTS: usize = 16;
/// Ramp time of a module switched on or off.
pub const FX_SWITCH_FADE_S: f32 = 0.005;
pub const X2_BYPASS: usize = 0;
pub const X2_LEVEL: usize = 16;
pub const X2_BUS: usize = 32;
pub const X2_ORDER: usize = 48;
pub const X2_IN_FILTER: usize = 53;
pub const X2_IN_UTIL: usize = 54;
pub const X2_SPLIT: usize = 55;
pub const X2_BUS_SEND: usize = 58;
pub const X2_BUS_LEVEL: usize = 59;
pub const X2_COMP_MIX: usize = 62;
pub const X2_DIST: usize = 70;
pub const X2_HYP: usize = 76;
pub const X2_OTT: usize = 80;
pub const X2_DLY: usize = 86;
pub const X2_CHO: usize = 98;
pub const X2_FLA_PHASE: usize = 104;
pub const X2_PHA: usize = 106;
pub const X2_REV: usize = 110;
/// Reverb type (room, plate, hall), then the decay time in seconds of the plate and hall.
pub const X2_REV_TYPE: usize = 113;
pub const X2_REV_DECAY: usize = 114;
pub const X2_EQ: usize = 116;
pub const X2_FLT: usize = 126;
pub const X2_UTL: usize = 136;
/// Reverb pre-delay BPM sync, division (`sync::SYNC_BEATS`).
pub const X2_REV_SYNC: usize = 150;
/// Chorus / flanger / phaser rate BPM sync and division (`sync::SYNC_BEATS`), pairs from 152.
pub const X2_MOD_SYNC: usize = 152;
/// Chorus / flanger / phaser swing of the synced rate.
pub const X2_SWING: usize = 158;
pub const X2_DIST_KEYTRK: usize = 161;
pub const X2_FLT_KEYTRK: usize = 162;
/// Compressor wet path gets automatic makeup so MIX blends level-matched signals.
pub const X2_COMP_COMP: usize = 163;
/// Bypass every module of MAIN, BUS 1, BUS 2.
pub const X2_BUS_BYPASS: usize = 164;
/// Compressor mode (classic, modern, limiter) and the knee width in dB of the modern mode.
pub const X2_COMP_MODE: usize = 167;
pub const X2_COMP_KNEE: usize = 168;
/// Multiband mode (classic, modern), then threshold dB, downward ratio and upward ratio of the modern mode.
pub const X2_OTT_MODE: usize = 170;
pub const X2_OTT_THR: usize = 171;
pub const X2_OTT_DOWN: usize = 172;
pub const X2_OTT_UP: usize = 173;
/// Revision of the stored FX values: below 1 the mixes follow the old laws (`mix`), below 2 the
/// divisions index the old lists (`sync`), below 3 the mixer busses skip the bus racks
/// (`patch::upgrade_bus_law`). Patches without it are revision 0.
pub const X2_FX_REV: usize = 174;
pub const FX_REV: f32 = 3.0;
/// Span the matrix moves the compressor threshold by at full depth: its range before it reached -120 dB.
pub const COMP_THR_MOD_SPAN: f32 = 60.0;
/// Makeup gain the compressor modes stop at; the limiter takes the whole range.
pub const COMP_MAKEUP_MAX_DB: f32 = 30.0;
/// Span the matrix moves the makeup gain by at full depth: its range before it reached 36 dB.
pub const COMP_MAKEUP_MOD_SPAN: f32 = 24.0;

/// Makeup gain in dB of the compressor module in its current mode.
pub fn comp_makeup_db(p: &FxParams) -> f32 {
    let db = p.ext[X_CMP + 5];
    if p.x2[X2_COMP_MODE].round() >= 2.0 {
        db
    } else {
        db.min(COMP_MAKEUP_MAX_DB)
    }
}
const OTT_TARGETS: [f32; 3] = [0.22, 0.16, 0.12];
pub const PRE_DELAY_BEATS: [f32; 20] = sync::SYNC_BEATS;
pub const MOD_SYNC_BEATS: [f32; 20] = sync::SYNC_BEATS;
const REV_PRE_MAX_S: f32 = 1.0;
/// Crossfade between the old and new read heads of the delay and the room pre-delay when their time changes.
const DELAY_XFADE_S: f32 = 0.05;
/// Modules with latency one bus can hold, for the size of its compensating delay.
pub const LATENT_MODULES_PER_BUS: usize = 2 + slots::MAX_COPIES;

/// Most samples the modules of one bus delay its signal at `sr`.
fn bus_latency_cap(sr: f32) -> usize {
    module_latency_cap(sr) * LATENT_MODULES_PER_BUS
}

const ROUTE_OFF: u8 = 0;
const ROUTE_DIRECT: u8 = 1;
const ROUTE_MAIN: u8 = 2;
const ROUTE_POST: u8 = 3;

/// Index of a module that can have latency among those that do, for per-module delay lines.
#[inline(always)]
fn latent_slot(m: u8) -> Option<usize> {
    match m {
        M_DIST => Some(0),
        M_COMP => Some(1),
        _ => None,
    }
}

/// Most samples any one module delays its signal at `sr`.
pub fn module_latency_cap(sr: f32) -> usize {
    oversample::LATENCY.max(dynamics::limiter_latency(sr))
}

/// LFO phase of a tempo-synced rate locked to the song clock; `swing` 0..1 lengthens every
/// first cycle of a pair (up to 3:1) and shortens the second.
#[inline(always)]
pub fn synced_phase(beats: f64, div: f32, swing: f32) -> f32 {
    let cyc = sync::sync_beats(div) as f64;
    let pp = (beats / cyc).rem_euclid(2.0) as f32;
    let s = swing.clamp(0.0, 1.0) * 0.5;
    let ph = if pp < 1.0 + s {
        pp / (1.0 + s)
    } else {
        1.0 + (pp - 1.0 - s) / (1.0 - s)
    };
    ph.fract()
}

pub const FX2: [(f32, f32, f32); FX2_LEN] = fx2_table();

const fn fx2_table() -> [(f32, f32, f32); FX2_LEN] {
    let mut t = [(0.0, 1.0, 0.0); FX2_LEN];
    let mut i = 0;
    while i < FX_SLOTS {
        t[X2_LEVEL + i] = (-24.0, 12.0, 0.0);
        t[X2_BUS + i] = (0.0, 2.0, 0.0);
        i += 1;
    }
    let last = (FX_MODULES - 1) as f32;
    t[X2_ORDER] = (0.0, last, 11.0);
    t[X2_ORDER + 1] = (0.0, last, 12.0);
    t[X2_ORDER + 2] = (0.0, last, 13.0);
    t[X2_SPLIT] = (0.0, 4.0, 0.0);
    t[X2_SPLIT + 1] = (0.0, 4.0, 0.0);
    t[X2_SPLIT + 2] = (0.0, 4.0, 0.0);
    t[X2_BUS_LEVEL] = (-24.0, 12.0, 0.0);
    t[X2_BUS_LEVEL + 2] = (-24.0, 12.0, 0.0);
    t[X2_COMP_MIX] = (0.0, 1.0, 1.0);
    // Distortion filter: mode off/pre/post, LP>BP>HP morph, freq Hz, Q
    t[X2_DIST] = (0.0, 2.0, 0.0);
    t[X2_DIST + 1] = (0.0, 1.0, 0.0);
    t[X2_DIST + 2] = (20.0, 20000.0, 425.0);
    t[X2_DIST + 3] = (0.5, 12.0, 1.9);
    // Hyper: rate, unison voices, retrig
    t[X2_HYP] = (0.0, 1.0, 0.5);
    t[X2_HYP + 1] = (0.0, 7.0, 4.0);
    // Multiband: low/high crossover Hz, low/mid/high band gain dB
    t[X2_OTT] = (40.0, 1000.0, 160.0);
    t[X2_OTT + 1] = (1000.0, 12000.0, 2400.0);
    t[X2_OTT + 2] = (-12.0, 12.0, 0.0);
    t[X2_OTT + 3] = (-12.0, 12.0, 0.0);
    t[X2_OTT + 4] = (-12.0, 12.0, 0.0);
    // Delay: mode, link, L/R time scalars, R ms, bpm sync, L/R division, filter freq, filter width
    t[X2_DLY] = (0.0, 2.0, 1.0);
    t[X2_DLY + 1] = (0.0, 1.0, 1.0);
    t[X2_DLY + 2] = (0.5, 2.0, 1.0);
    t[X2_DLY + 3] = (0.5, 2.0, 0.75);
    t[X2_DLY + 4] = (20.0, 900.0, 250.0);
    t[X2_DLY + 6] = (0.0, sync::SYNC_LAST, sync::DIV_EIGHTH);
    t[X2_DLY + 7] = (0.0, sync::SYNC_LAST, sync::DIV_EIGHTH);
    t[X2_DLY + 8] = (40.0, 12000.0, 700.0);
    t[X2_DLY + 9] = (0.0, 1.0, 0.2);
    // Chorus: delay 1 ms, delay 2 ms, feedback, low pass Hz
    t[X2_CHO] = (0.5, 30.0, 12.0);
    t[X2_CHO + 1] = (0.5, 30.0, 17.0);
    t[X2_CHO + 2] = (0.0, 0.95, 0.0);
    t[X2_CHO + 3] = (200.0, 20000.0, 20000.0);
    t[X2_FLA_PHASE] = (0.0, 1.0, 0.25);
    // Phaser: poles, base freq Hz, stereo phase
    t[X2_PHA] = (2.0, 12.0, 6.0);
    t[X2_PHA + 1] = (20.0, 2000.0, 220.0);
    t[X2_PHA + 2] = (0.0, 1.0, 0.2);
    // Reverb: lo cut, hi cut, pre-delay ms
    t[X2_REV + 2] = (0.0, 250.0, 0.0);
    t[X2_REV_TYPE] = (0.0, 2.0, 0.0);
    t[X2_REV_DECAY] = (reverb::DECAY_MIN_S, reverb::DECAY_MAX_S, 2.0);
    // EQ: low band type (shelf/peak/high pass), low Q, high band type (shelf/peak/low pass), high Q
    t[X2_EQ] = (0.0, 2.0, 0.0);
    t[X2_EQ + 1] = (0.3, 8.0, 0.707);
    t[X2_EQ + 2] = (0.0, 2.0, 0.0);
    t[X2_EQ + 3] = (0.3, 8.0, 0.707);
    // Filter: type, cutoff Hz, res, drive, var, (pan unused), mix
    t[X2_FLT] = (0.0, (crate::filter::NUM_FILTER_TYPES - 1) as f32, 0.0);
    t[X2_FLT + 1] = (20.0, 20000.0, 1200.0);
    t[X2_FLT + 2] = (0.0, 1.0, 0.2);
    t[X2_FLT + 6] = (0.0, 1.0, 1.0);
    // Utility: invert L, invert R, low pass Hz, high pass Hz, mono bass on, mono bass Hz, width, pan, mix
    t[X2_UTL + 2] = (200.0, 20000.0, 20000.0);
    t[X2_UTL + 3] = (20.0, 2000.0, 20.0);
    t[X2_UTL + 5] = (20.0, 500.0, 120.0);
    t[X2_UTL + 6] = (0.0, 2.0, 1.0);
    t[X2_UTL + 7] = (-1.0, 1.0, 0.0);
    t[X2_UTL + 8] = (0.0, 1.0, 1.0);
    t[X2_REV_SYNC + 1] = (0.0, sync::SYNC_LAST, sync::DIV_EIGHTH);
    t[X2_COMP_MODE] = (0.0, 2.0, 0.0);
    t[X2_COMP_KNEE] = (0.0, 24.0, 6.0);
    t[X2_OTT_MODE] = (0.0, 1.0, 0.0);
    t[X2_OTT_THR] = (-60.0, 0.0, -24.0);
    t[X2_OTT_DOWN] = (1.0, 20.0, 4.0);
    t[X2_OTT_UP] = (1.0, 10.0, 2.0);
    t[X2_FX_REV] = (0.0, FX_REV, FX_REV);
    t[convolve::X2_CONV_REV] = (0.0, 1.0, 1.0);
    let mut c = 0;
    while c < convolve::CONV_PARAMS {
        t[X2_CONV + c] = convolve::CONV_RANGES[c];
        c += 1;
    }
    let mut k = 0;
    while k < 3 {
        t[X2_MOD_SYNC + 2 * k + 1] = (0.0, sync::SYNC_LAST, sync::DIV_HALF);
        k += 1;
    }
    t
}

/// FX knobs the engine ramps sample by sample (its knob smoother bank) so a move or an automation
/// step never zippers: every mix, send and level first, then drives, depths, feedbacks, gains,
/// frequencies, Q, widths and pans. Delay and pre-delay times are left out: the delay glides on
/// its own and a ramped pre-delay would pitch the reverb.
pub const SMOOTHED_KNOBS: [u32; 66] = [
    273, 276, 279, 286, 1443, 1449, 1454, 1459, 1483, 2058, 2059, 2060, 2061, 2062, 281, 2132, 2144, 2188, 2187, 2179,
    272, 277, 278, 285, 1442, 1447, 1448, 1452, 1453, 1456, 1457, 1458, 1461, 1465, 1471, 1472, 1473, 1474, 1475, 1476,
    1477, 1481, 1482, 2071, 2072, 2073, 2082, 2083, 2084, 2094, 2095, 2100, 2101, 2104, 2107, 2108, 2110, 2111, 2127,
    2128, 2129, 2130, 2138, 2139, 2142, 2143,
];

/// The smoothed knobs in Hz, which ramp in equal ratios.
pub fn smoothed_knob_is_hz(id: u32) -> bool {
    matches!(id, 1472 | 1474 | 1477 | 2072 | 2094 | 2101 | 2107 | 2127 | 2138 | 2139)
}

/// Top of the free rate of the chorus, flanger and phaser.
pub const RATE_MAX_HZ: f32 = 20.0;
/// Rate ceilings before they reached `RATE_MAX_HZ`: a full matrix offset still spans their old log range.
const RATE_MOD_TOP_HZ: [(u32, f32); 3] = [(1441, 8.0), (1446, 5.0), (1451, 8.0)];

/// Extended FX params (ids 1440 + index): (min, max, default, modulatable).
pub const FX_EXT: [(f32, f32, f32, bool); FX_EXT_LEN] = [
    // Chorus: on, rate Hz, depth, mix
    (0.0, 1.0, 0.0, false),
    (0.05, RATE_MAX_HZ, 0.8, true),
    (0.0, 1.0, 0.4, true),
    (0.0, 1.0, 0.2, true),
    (0.0, 1.0, 0.0, false),
    // Flanger: on, rate Hz, depth, feedback, mix
    (0.0, 1.0, 0.0, false),
    (0.02, RATE_MAX_HZ, 0.25, true),
    (0.0, 1.0, 0.6, true),
    (-0.95, 0.95, 0.5, true),
    (0.0, 1.0, 0.5, true),
    // Phaser: on, rate Hz, depth, feedback, mix
    (0.0, 1.0, 0.0, false),
    (0.02, RATE_MAX_HZ, 0.4, true),
    (0.0, 1.0, 0.7, true),
    (0.0, 0.95, 0.5, true),
    (0.0, 1.0, 0.25, true),
    // Reverb: on, size, damp, width, mix
    (0.0, 1.0, 0.0, false),
    (0.0, 1.0, 0.5, true),
    (0.0, 1.0, 0.4, true),
    (0.0, 1.0, 1.0, true),
    (0.0, 1.0, 0.181818, true),
    // Compressor: on, threshold dB, ratio, attack ms, release ms, makeup dB (see `comp_makeup_db`),
    // then 4 unused
    (0.0, 1.0, 0.0, false),
    (-120.0, 0.0, -18.0, true),
    (1.0, 20.0, 4.0, true),
    (0.1, 200.0, 10.0, true),
    (5.0, 1000.0, 120.0, true),
    (0.0, 36.0, 0.0, true),
    (0.0, 1.0, 0.0, false),
    (0.0, 1.0, 0.0, false),
    (0.0, 1.0, 0.0, false),
    (0.0, 1.0, 0.0, false),
    // EQ: on, low gain dB, low Hz, mid gain dB, mid Hz, mid Q, high gain dB, high Hz, then 2 unused
    (0.0, 1.0, 0.0, false),
    (-18.0, 18.0, 0.0, true),
    (30.0, 600.0, 120.0, true),
    (-18.0, 18.0, 0.0, true),
    (100.0, 8000.0, 800.0, true),
    (0.3, 8.0, 1.0, true),
    (-18.0, 18.0, 0.0, true),
    (1000.0, 16000.0, 5000.0, true),
    (0.0, 1.0, 0.0, false),
    (0.0, 1.0, 0.0, false),
    // Frequency shifter: on, shift Hz, feedback, mix, unused
    (0.0, 1.0, 0.0, false),
    (-1000.0, 1000.0, 20.0, true),
    (0.0, 0.9, 0.0, true),
    (0.0, 1.0, 0.5, true),
    (0.0, 1.0, 0.0, false),
];

/// How the matrix drives a continuous FX param: an offset of 1.0 moves it by `span`, or in log
/// space by `span` nepers (the whole range unless stated), clamped to `min..=max`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FxModSpec {
    pub min: f32,
    pub max: f32,
    pub span: f32,
    pub log: bool,
}

/// Matrix scaling for FX param `id`, or None when it is not a destination (switches, selectors, routing).
pub fn fx_mod_spec(id: u32) -> Option<FxModSpec> {
    let lin = |min: f32, max: f32| {
        Some(FxModSpec {
            min,
            max,
            span: max - min,
            log: false,
        })
    };
    let log = |min: f32, max: f32| {
        Some(FxModSpec {
            min,
            max,
            span: (max / min).ln(),
            log: true,
        })
    };
    match id {
        272 | 273 | 276..=279 | 281 | 282 | 286 => lin(0.0, 1.0),
        274 => log(20.0, 500.0),
        284 => lin(20.0, 900.0),
        285 => Some(FxModSpec {
            min: 0.0,
            max: 0.85,
            span: 1.0,
            log: false,
        }),
        287 => log(20.0, 300.0),
        1431 => log(40.0, 2000.0),
        1440..=1484 => {
            let (min, max, _, on) = FX_EXT[(id - 1440) as usize];
            match (on, id) {
                (false, _) => None,
                (_, 1461) => Some(FxModSpec {
                    min,
                    max,
                    span: COMP_THR_MOD_SPAN,
                    log: false,
                }),
                (_, 1465) => Some(FxModSpec {
                    min,
                    max,
                    span: COMP_MAKEUP_MOD_SPAN,
                    log: false,
                }),
                (_, 1441 | 1446 | 1451) => {
                    let top = RATE_MOD_TOP_HZ.iter().find(|r| r.0 == id).map_or(max, |r| r.1);
                    Some(FxModSpec {
                        min,
                        max,
                        span: (top / min).ln(),
                        log: true,
                    })
                }
                (_, 1463 | 1464 | 1472 | 1474 | 1477) => log(min, max),
                _ => lin(min, max),
            }
        }
        2600..=2823 => match crate::sidechain::mod_range(id) {
            Some((min, max, true)) => log(min, max),
            Some((min, max, false)) => lin(min, max),
            None => None,
        },
        2000..=2199 => {
            let i = (id - 2000) as usize;
            let (min, max, _) = FX2[i];
            match i {
                72 | 73 | 80 | 81 | 94 | 101 | 107 | 114 | 117 | 119 | 127 | 138 | 139 | 141 => log(min, max),
                16..=29
                | 58..=62
                | 71
                | 76
                | 82..=84
                | 88..=90
                | 95
                | 98..=100
                | 104
                | 108
                | 110..=112
                | 128..=130
                | 132
                | 142..=144
                | 158..=162
                | 168
                | 171..=173
                | 179
                | 181
                | 187
                | 188 => lin(min, max),
                _ => None,
            }
        }
        _ => None,
    }
}

/// A button or selector the matrix drives: base + offset * (max - min), then on/off or the nearest step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FxSwitch {
    pub min: f32,
    pub max: f32,
    pub toggle: bool,
    /// Module faded out while the change is applied (None: the module's own on/off fade covers it).
    pub dip: Option<u8>,
}

/// Matrix handling for FX buttons and selectors; rack order slots are not destinations.
pub fn fx_switch_spec(id: u32) -> Option<FxSwitch> {
    let on = |dip: Option<u8>| {
        Some(FxSwitch {
            min: 0.0,
            max: 1.0,
            toggle: true,
            dip,
        })
    };
    let step = |min: f32, max: f32, dip: Option<u8>| {
        Some(FxSwitch {
            min,
            max,
            toggle: false,
            dip,
        })
    };
    match id {
        270 | 275 | 280 | 283 => on(None),
        271 => step(0.0, (NUM_DIST_TYPES - 1) as f32, Some(M_DIST)),
        1420..=1430 => step(0.0, 4.0, Some((id - 1420) as u8)),
        1440..=1484 if (id - 1440) % 5 == 0 && !FX_EXT[(id - 1440) as usize].3 => on(None),
        2000..=2199 => {
            let i = (id - 2000) as usize;
            let (min, max, _) = FX2[i];
            let m = |m: u8| Some(m);
            match i {
                0..=13 | 53 | 54 | 176 | 182 => on(None),
                32..=45 => step(min, max, None),
                55 => step(min, max, m(M_FILTER)),
                56 => step(min, max, m(M_UTIL)),
                57 => step(min, max, m(M_CONV)),
                183 => step(min, max, None),
                70 => step(min, max, m(M_DIST)),
                77 => step(min, max, m(M_HYPER)),
                78 => on(m(M_HYPER)),
                86 | 92 | 93 => step(min, max, m(M_DELAY)),
                87 | 91 => on(m(M_DELAY)),
                106 => step(min, max, m(M_PHASER)),
                116 | 118 => step(min, max, m(M_EQ)),
                126 => step(min, max, m(M_FILTER)),
                136 | 137 | 140 => on(m(M_UTIL)),
                150 | 163..=166 => on(None),
                151 => step(min, max, m(M_REVERB)),
                152 | 154 | 156 => on(m([M_CHORUS, M_FLANGER, M_PHASER][(i - 152) / 2])),
                153 | 155 | 157 => step(min, max, m([M_CHORUS, M_FLANGER, M_PHASER][(i - 153) / 2])),
                _ => None,
            }
        }
        _ => None,
    }
}

/// What the mixer hands the two bus racks for one sample.
#[derive(Clone, Copy, Debug)]
pub struct BusFeed {
    /// Sum of the mixer sends into each bus.
    pub input: [[f32; 2]; 2],
    /// Mixer bus fader gains, applied after the rack.
    pub gain: [f32; 2],
    /// Bus routed to Direct instead of Main.
    pub direct: [bool; 2],
    /// A mixer send into the bus is set or driven, so its rack runs.
    pub live: [bool; 2],
}

impl Default for BusFeed {
    fn default() -> Self {
        Self {
            input: [[0.0; 2]; 2],
            gain: [1.0; 2],
            direct: [false; 2],
            live: [false; 2],
        }
    }
}

/// `FxParams::keep_alive` bits for the two bus sends.
pub const KEEP_BUS1: u16 = 1 << 13;
pub const KEEP_BUS2: u16 = 1 << 14;

pub const X_CHO: usize = 0;
pub const X_FLA: usize = 5;
pub const X_PHA: usize = 10;
pub const X_REV: usize = 15;
pub const X_CMP: usize = 20;
pub const X_EQ: usize = 30;
pub const X_SHF: usize = 40;

#[derive(Clone, Copy, Debug)]
pub struct FxParams {
    // Distortion
    pub dist_enabled: bool,
    pub dist_type: DistType,
    pub dist_drive: f32, // 0..1
    pub dist_mix: f32,   // 0..1
    /// Keep sub below this Hz clean while distorting mids/highs (20 = full-band)
    pub dist_split_hz: f32,

    // Hyper / Dimension
    pub hyper_enabled: bool,
    pub hyper_mix: f32,
    pub hyper_detune: f32,
    pub dim_size: f32,
    pub dim_mix: f32,

    // OTT Multiband Comp
    pub ott_enabled: bool,
    pub ott_depth: f32,
    pub ott_time: f32,

    // Stereo Delay
    pub delay_enabled: bool,
    pub delay_time_ms: f32,  // 20..900
    pub delay_feedback: f32, // 0..0.85
    pub delay_mix: f32,

    // Bass Mono Utility
    pub mono_below_hz: f32, // 20..300 (<=25 disables)

    /// Chorus, flanger, phaser, reverb, compressor, EQ and frequency shifter, see `FX_EXT`.
    pub ext: [f32; FX_EXT_LEN],
    /// Processing order as module ids. A module missing from the list is skipped.
    pub order: [u8; FX_MODULES],
    /// Per-module band splitter: 0 all, 1 highs only, 2 lows only, 3 mid only, 4 side only.
    pub split: [u8; FX_MODULES],
    pub split_hz: f32, // 40..2000
    /// the reference synth rack params, see `FX2`.
    pub x2: [f32; FX2_LEN],
    pub bpm: f32,
    /// Modules (bit = module id) and buses (`KEEP_BUS1/2`) that keep running at zero mix or send
    /// because the matrix drives that mix or send, so their state never goes stale.
    pub keep_alive: u16,
    /// MIDI note of the newest voice for key tracking (48 = no shift).
    pub note: f32,
    /// Modules (bit = module id) faded out while the matrix changes one of their selectors.
    pub duck: u16,
}

impl Default for FxParams {
    fn default() -> Self {
        let mut ext = [0.0; FX_EXT_LEN];
        for (e, d) in ext.iter_mut().zip(FX_EXT.iter()) {
            *e = d.2;
        }
        let mut x2 = [0.0; FX2_LEN];
        for (e, d) in x2.iter_mut().zip(FX2.iter()) {
            *e = d.2;
        }
        Self {
            x2,
            bpm: 120.0,
            keep_alive: 0,
            note: 48.0,
            duck: 0,
            dist_enabled: true,
            dist_type: DistType::Tube,
            dist_drive: 0.35,
            dist_mix: 0.65,
            dist_split_hz: 110.0,
            hyper_enabled: true,
            hyper_mix: 0.174664,
            hyper_detune: 0.35,
            dim_size: 0.3,
            dim_mix: 0.22,
            ott_enabled: true,
            ott_depth: 0.35,
            ott_time: 0.35,
            delay_enabled: false,
            delay_time_ms: 250.0,
            delay_feedback: 0.35,
            delay_mix: 0.152542,
            mono_below_hz: 120.0,
            ext,
            order: DEFAULT_FX_ORDER,
            split: [0; FX_MODULES],
            split_hz: 200.0,
        }
    }
}

impl FxParams {
    pub fn set_ext(&mut self, idx: usize, v: f32) {
        let (min, max, _, _) = FX_EXT[idx];
        self.ext[idx] = v.clamp(min, max);
    }

    pub fn set_x2(&mut self, idx: usize, v: f32) {
        let (min, max, _) = FX2[idx];
        let v = v.clamp(min, max);
        self.x2[idx] = v;
        if (X2_ORDER..X2_ORDER + FX_MODULES - 11).contains(&idx) {
            self.order[11 + idx - X2_ORDER] = v as u8;
        } else if (X2_SPLIT..X2_SPLIT + FX_MODULES - 11).contains(&idx) {
            self.split[11 + idx - X2_SPLIT] = v as u8;
        }
    }

    pub fn reset_x2(&mut self) {
        for i in 0..FX2_LEN {
            self.set_x2(i, FX2[i].2);
        }
    }

    /// Current value of a button or selector (see `fx_switch_spec`).
    pub fn switch_value(&self, id: u32) -> f32 {
        let b = |x: bool| if x { 1.0 } else { 0.0 };
        match id {
            270 => b(self.dist_enabled),
            271 => self.dist_type as u8 as f32,
            275 => b(self.hyper_enabled),
            280 => b(self.ott_enabled),
            283 => b(self.delay_enabled),
            1420..=1430 => self.split[(id - 1420) as usize] as f32,
            1440..=1484 => self.ext[(id - 1440) as usize],
            2000..=2199 => self.x2[(id - 2000) as usize],
            _ => 0.0,
        }
    }

    pub fn set_switch(&mut self, id: u32, v: f32) {
        match id {
            270 => self.dist_enabled = v >= 0.5,
            271 => self.dist_type = DistType::from_u8(v as u8),
            275 => self.hyper_enabled = v >= 0.5,
            280 => self.ott_enabled = v >= 0.5,
            283 => self.delay_enabled = v >= 0.5,
            1420..=1430 => self.split[(id - 1420) as usize] = (v.max(0.0) as u8).min(4),
            1440..=1484 => self.set_ext((id - 1440) as usize, v),
            2000..=2199 => self.set_x2((id - 2000) as usize, v),
            _ => {}
        }
    }

    /// The field the matrix drives for FX param `id` (see `fx_mod_spec`).
    pub fn mod_target(&mut self, id: u32) -> Option<&mut f32> {
        Some(match id {
            272 => &mut self.dist_drive,
            273 => &mut self.dist_mix,
            274 => &mut self.dist_split_hz,
            276 => &mut self.hyper_mix,
            277 => &mut self.hyper_detune,
            278 => &mut self.dim_size,
            279 => &mut self.dim_mix,
            281 => &mut self.ott_depth,
            282 => &mut self.ott_time,
            284 => &mut self.delay_time_ms,
            285 => &mut self.delay_feedback,
            286 => &mut self.delay_mix,
            287 => &mut self.mono_below_hz,
            1431 => &mut self.split_hz,
            1440..=1484 => &mut self.ext[(id - 1440) as usize],
            2000..=2199 => &mut self.x2[(id - 2000) as usize],
            _ => return None,
        })
    }

    /// Offset FX param `id` by `off` (1.0 = full range, see `FxModSpec`).
    #[inline]
    pub fn apply_mod(&mut self, id: u32, s: &FxModSpec, off: f32) {
        let Some(v) = self.mod_target(id) else { return };
        let base = *v;
        let mut lo = s.min;
        if matches!(id, 274 | 287) {
            // At or below 25 Hz the knob means OFF: modulation must not toggle the splitter.
            if base <= 25.0 {
                return;
            }
            lo = 26.0;
        }
        *v = if s.log {
            let t = ((base.max(s.min) / s.min).ln() + off * s.span).clamp(0.0, (s.max / s.min).ln());
            (s.min * t.exp()).max(lo)
        } else {
            (base + off * s.span).clamp(lo, s.max)
        };
    }

    /// Sets FX param `id` (270-287, 1400-1431, 1440-1484, 2000-2199); false for other ids.
    pub fn set_id(&mut self, id: u32, v: f32) -> bool {
        match id {
            270 => self.dist_enabled = v >= 0.5,
            271 => self.dist_type = DistType::from_u8(v as u8),
            272 => self.dist_drive = v.clamp(0.0, 1.0),
            273 => self.dist_mix = v.clamp(0.0, 1.0),
            274 => self.dist_split_hz = v.clamp(20.0, 500.0),
            275 => self.hyper_enabled = v >= 0.5,
            276 => self.hyper_mix = v.clamp(0.0, 1.0),
            277 => self.hyper_detune = v.clamp(0.0, 1.0),
            278 => self.dim_size = v.clamp(0.0, 1.0),
            279 => self.dim_mix = v.clamp(0.0, 1.0),
            280 => self.ott_enabled = v >= 0.5,
            281 => self.ott_depth = v.clamp(0.0, 1.0),
            282 => self.ott_time = v.clamp(0.0, 1.0),
            283 => self.delay_enabled = v >= 0.5,
            284 => self.delay_time_ms = v.clamp(20.0, 900.0),
            285 => self.delay_feedback = v.clamp(0.0, 0.85),
            286 => self.delay_mix = v.clamp(0.0, 1.0),
            287 => self.mono_below_hz = v.clamp(20.0, 300.0),
            1400..=1410 => self.order[(id - 1400) as usize] = (v.max(0.0) as usize).min(FX_MODULES - 1) as u8,
            1420..=1430 => self.split[(id - 1420) as usize] = (v.max(0.0) as u8).min(4),
            1431 => self.split_hz = v.clamp(40.0, 2000.0),
            1440..=1484 => self.set_ext((id - 1440) as usize, v),
            2000..=2199 => self.set_x2((id - 2000) as usize, v),
            _ => return false,
        }
        true
    }

    /// Value of FX param `id` as `set_id` takes it.
    pub fn get_id(&self, id: u32) -> Option<f32> {
        let b = |x: bool| if x { 1.0 } else { 0.0 };
        Some(match id {
            270 => b(self.dist_enabled),
            271 => self.dist_type as u8 as f32,
            272 => self.dist_drive,
            273 => self.dist_mix,
            274 => self.dist_split_hz,
            275 => b(self.hyper_enabled),
            276 => self.hyper_mix,
            277 => self.hyper_detune,
            278 => self.dim_size,
            279 => self.dim_mix,
            280 => b(self.ott_enabled),
            281 => self.ott_depth,
            282 => self.ott_time,
            283 => b(self.delay_enabled),
            284 => self.delay_time_ms,
            285 => self.delay_feedback,
            286 => self.delay_mix,
            287 => self.mono_below_hz,
            1400..=1410 => self.order[(id - 1400) as usize] as f32,
            1420..=1430 => self.split[(id - 1420) as usize] as f32,
            1431 => self.split_hz,
            1440..=1484 => self.ext[(id - 1440) as usize],
            2000..=2199 => self.x2[(id - 2000) as usize],
            _ => return None,
        })
    }

    /// In the rack and not bypassed.
    fn module_active(&self, m: u8) -> bool {
        self.module_enabled(m) && self.x2[X2_BYPASS + m as usize] < 0.5
    }

    #[inline(always)]
    fn kept(&self, m: u8) -> bool {
        self.keep_alive & (1 << m) != 0
    }

    fn module_enabled(&self, m: u8) -> bool {
        match m {
            // the oversampler's latency must not come and go with the mix: at zero it still delays the dry
            M_DIST => self.dist_enabled,
            M_HYPER => self.hyper_enabled && (self.hyper_mix > 1e-4 || self.dim_mix > 1e-4 || self.kept(m)),
            M_OTT => self.ott_enabled && (self.ott_depth > 1e-4 || self.kept(m)),
            M_DELAY => self.delay_enabled && (self.delay_mix > 1e-4 || self.kept(m)),
            M_CHORUS => self.ext[X_CHO] >= 0.5,
            M_FLANGER => self.ext[X_FLA] >= 0.5,
            M_PHASER => self.ext[X_PHA] >= 0.5,
            M_REVERB => self.ext[X_REV] >= 0.5,
            M_COMP => self.ext[X_CMP] >= 0.5,
            M_EQ => self.ext[X_EQ] >= 0.5,
            M_SHIFT => self.ext[X_SHF] >= 0.5,
            M_FILTER => self.x2[X2_IN_FILTER] >= 0.5,
            M_UTIL => self.x2[X2_IN_UTIL] >= 0.5,
            M_CONV => self.x2[X2_IN_CONV] >= 0.5,
            _ => false,
        }
    }
}

const HYPER_MAX_S: f32 = 0.04;
const DELAY_MAX_S: f32 = 5.9444;
const CHORUS_MAX_S: f32 = 0.04;
const FLANGER_MAX_S: f32 = 0.01;
const COMB_TUNING: [usize; 6] = [1116, 1188, 1277, 1356, 1422, 1491];
const AP_TUNING: [usize; 3] = [556, 441, 341];
const REV_STEREO_SPREAD: usize = 23;
const DIST_DC_HZ: f32 = 5.0;

/// Hilbert pair coefficients (two 4-section allpass chains, ~90 degrees apart).
const HILBERT_A: [f32; 4] = [0.479_400_86, 0.876_218_5, 0.976_597_9, 0.997_499_26];
const HILBERT_B: [f32; 4] = [0.161_758_5, 0.733_028_9, 0.945_349_7, 0.990_599_1];

#[derive(Clone, Copy, Default)]
struct Ap2 {
    x1: f32,
    x2: f32,
    y1: f32,
    y2: f32,
}

impl Ap2 {
    #[inline(always)]
    fn tick(&mut self, x: f32, c: f32) -> f32 {
        let y = flush_denormal(c * (x + self.y2) - self.x2);
        self.x2 = self.x1;
        self.x1 = x;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
}

#[derive(Clone, Copy, Default)]
struct Hilbert {
    a: [Ap2; 4],
    b: [Ap2; 4],
    a_delay: f32,
}

impl Hilbert {
    #[inline(always)]
    fn tick(&mut self, x: f32) -> (f32, f32) {
        let mut ya = x;
        let mut yb = x;
        for i in 0..4 {
            ya = self.a[i].tick(ya, HILBERT_A[i]);
            yb = self.b[i].tick(yb, HILBERT_B[i]);
        }
        let i_out = self.a_delay;
        self.a_delay = ya;
        (i_out, yb)
    }
}

/// The shifter's feedback, kept as the shifted analytic signal (re, im). It is fed back through the
/// in-phase chain of the Hilbert pair on both parts, which delays it as re-analysing the real
/// output would, but is lossless, so the loop gain is the feedback amount at every frequency.
#[derive(Clone, Copy, Default)]
struct ShiftLoop {
    re: [Ap2; 4],
    im: [Ap2; 4],
    delay: [f32; 2],
    last: [f32; 2],
}

impl ShiftLoop {
    /// Adds `fb` times the fed-back signal to the input pair `(i, q)`, rotates the sum by the shift
    /// phase `(sn, cs)` and returns its real part.
    #[inline(always)]
    fn tick(&mut self, i: f32, q: f32, fb: f32, sn: f32, cs: f32) -> f32 {
        let (mut re, mut im) = (self.last[0], self.last[1]);
        for k in 0..4 {
            re = self.re[k].tick(re, HILBERT_A[k]);
            im = self.im[k].tick(im, HILBERT_A[k]);
        }
        let [fr, fi] = self.delay;
        self.delay = [re, im];
        let (i, q) = (i + fb * fr, q + fb * fi);
        self.last = [i * cs + q * sn, q * cs - i * sn];
        self.last[0]
    }
}

#[derive(Clone, Copy, Default)]
struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z: [[f32; 2]; 2],
}

impl Biquad {
    #[inline(always)]
    fn tick(&mut self, x: f32, ch: usize) -> f32 {
        let y = self.b0 * x + self.z[ch][0];
        self.z[ch][0] = flush_denormal(self.b1 * x - self.a1 * y + self.z[ch][1]);
        self.z[ch][1] = flush_denormal(self.b2 * x - self.a2 * y);
        y
    }

    /// RBJ cookbook: kind 0 low shelf, 1 peak, 2 high shelf, 3 high pass, 4 low pass.
    fn design(&mut self, kind: u8, freq: f32, q: f32, gain_db: f32, sr: f32) {
        let a = 10.0_f32.powf(gain_db / 40.0);
        let w = TAU * (freq / sr).clamp(0.0005, 0.45);
        let (sn, cs) = w.sin_cos();
        let alpha = sn / (2.0 * q.max(0.1));
        let (b0, b1, b2, a0, a1, a2) = match kind {
            1 => (
                1.0 + alpha * a,
                -2.0 * cs,
                1.0 - alpha * a,
                1.0 + alpha / a,
                -2.0 * cs,
                1.0 - alpha / a,
            ),
            0 => {
                let k = 2.0 * a.sqrt() * alpha;
                (
                    a * ((a + 1.0) - (a - 1.0) * cs + k),
                    2.0 * a * ((a - 1.0) - (a + 1.0) * cs),
                    a * ((a + 1.0) - (a - 1.0) * cs - k),
                    (a + 1.0) + (a - 1.0) * cs + k,
                    -2.0 * ((a - 1.0) + (a + 1.0) * cs),
                    (a + 1.0) + (a - 1.0) * cs - k,
                )
            }
            3 => (
                (1.0 + cs) * 0.5,
                -(1.0 + cs),
                (1.0 + cs) * 0.5,
                1.0 + alpha,
                -2.0 * cs,
                1.0 - alpha,
            ),
            4 => (
                (1.0 - cs) * 0.5,
                1.0 - cs,
                (1.0 - cs) * 0.5,
                1.0 + alpha,
                -2.0 * cs,
                1.0 - alpha,
            ),
            _ => {
                let k = 2.0 * a.sqrt() * alpha;
                (
                    a * ((a + 1.0) + (a - 1.0) * cs + k),
                    -2.0 * a * ((a - 1.0) + (a + 1.0) * cs),
                    a * ((a + 1.0) + (a - 1.0) * cs - k),
                    (a + 1.0) - (a - 1.0) * cs + k,
                    2.0 * ((a - 1.0) - (a + 1.0) * cs),
                    (a + 1.0) - (a - 1.0) * cs - k,
                )
            }
        };
        let inv = 1.0 / a0;
        self.b0 = b0 * inv;
        self.b1 = b1 * inv;
        self.b2 = b2 * inv;
        self.a1 = a1 * inv;
        self.a2 = a2 * inv;
    }
}

struct Comb {
    buf: Vec<f32>,
    idx: usize,
    store: f32,
}

impl Comb {
    fn new(len: usize) -> Self {
        Self {
            buf: vec![0.0; len.max(8)],
            idx: 0,
            store: 0.0,
        }
    }

    #[inline(always)]
    fn tick(&mut self, x: f32, feedback: f32, damp: f32) -> f32 {
        let out = self.buf[self.idx];
        self.store = flush_denormal(out * (1.0 - damp) + self.store * damp);
        self.buf[self.idx] = x + self.store * feedback;
        self.idx = (self.idx + 1) % self.buf.len();
        out
    }
}

struct RevAp {
    buf: Vec<f32>,
    idx: usize,
}

impl RevAp {
    fn new(len: usize) -> Self {
        Self {
            buf: vec![0.0; len.max(8)],
            idx: 0,
        }
    }

    #[inline(always)]
    fn tick(&mut self, x: f32) -> f32 {
        let b = self.buf[self.idx];
        self.buf[self.idx] = flush_denormal(x + b * 0.5);
        self.idx = (self.idx + 1) % self.buf.len();
        b - x
    }
}

#[derive(Clone, Copy, Default)]
struct Svf {
    ic1: f32,
    ic2: f32,
}

impl Svf {
    #[inline(always)]
    fn tick(&mut self, x: f32, g: f32, k: f32) -> (f32, f32, f32) {
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;
        let v3 = x - self.ic2;
        let v1 = a1 * self.ic1 + a2 * v3;
        let v2 = self.ic2 + a2 * self.ic1 + a3 * v3;
        self.ic1 = flush_denormal(2.0 * v1 - self.ic1);
        self.ic2 = flush_denormal(2.0 * v2 - self.ic2);
        (v2, v1, x - k * v1 - v2)
    }
}

/// Remembers a value derived from a knob so transcendental math only runs when the knob moves.
#[derive(Clone, Copy)]
struct Cached {
    key: f32,
    val: f32,
}

impl Cached {
    const NEW: Self = Self {
        key: f32::NAN,
        val: 0.0,
    };

    #[inline(always)]
    fn get(&mut self, key: f32, f: impl FnOnce(f32) -> f32) -> f32 {
        if self.key != key {
            self.key = key;
            self.val = f(key);
        }
        self.val
    }
}

/// `Cached` keyed on two values, each compared exactly.
#[derive(Clone, Copy)]
struct Cached2 {
    key: [f32; 2],
    val: f32,
}

impl Cached2 {
    const NEW: Self = Self {
        key: [f32::NAN; 2],
        val: 0.0,
    };

    #[inline(always)]
    fn get(&mut self, a: f32, b: f32, f: impl FnOnce() -> f32) -> f32 {
        if self.key[0] != a || self.key[1] != b {
            self.key = [a, b];
            self.val = f();
        }
        self.val
    }
}

#[inline(always)]
fn lp_coeff(hz: f32, sr: f32) -> f32 {
    (1.0 - (-TAU * hz / sr).exp()).clamp(0.0005, 0.99)
}

pub const DELAY_DIV_BEATS: [f32; 20] = sync::SYNC_BEATS;
const PHASER_MAX_POLES: usize = 12;

pub struct FxRack {
    sample_rate: f32,
    split_lp_l: f32,
    split_lp_r: f32,
    hyp_dl: [DelayLine; 2],
    chorus_phase: f32,
    hyp_rate: Cached,
    ott_lo_l: f32,
    ott_lo_r: f32,
    ott_hi_l: f32,
    ott_hi_r: f32,
    ott_env: [f32; 3],
    ott_co: [Cached; 2],
    ott_gain: [f32; 3],
    del_dl: [DelayLine; 2],
    del_head: [delay_line::TwoHeads; 2],
    del_hp: [f32; 2],
    del_lp: [f32; 2],
    del_co: [Cached2; 2],
    mono_side_lp: f32,

    gains: [Cached; FX_SLOTS + 8],
    dist_svf: [Svf; 2],
    dist_g: Cached,
    ds_hold: [f32; 2],
    dist_os: [oversample::Oversampler4; 2],
    /// Delays matching the oversampler: crushed wet L/R, sub band L/R, dry L/R.
    dist_lag: [oversample::Lag; 6],
    /// DC blocker after the asymmetric shapers: last input and output per side.
    dist_dc: [[f32; 2]; 2],
    /// Last input of each channel's anti-aliased shaper, at four times the rate.
    dist_adaa: [f64; 2],
    ds_count: f32,
    band_lp: [[f32; 2]; FX_MODULES],
    cho_dl: [DelayLine; 2],
    cho_phase: f32,
    cho_lp: [f32; 2],
    cho_co: Cached,
    fla_dl: [DelayLine; 2],
    fla_phase: f32,
    pha_z: [[f32; PHASER_MAX_POLES]; 2],
    pha_fb: [f32; 2],
    pha_phase: f32,
    combs: [Vec<Comb>; 2],
    rev_aps: [Vec<RevAp>; 2],
    rev_pre: Vec<f32>,
    rev_pre_idx: usize,
    rev_pre_head: delay_line::TwoHeads,
    rev_hp: [f32; 2],
    rev_lp: [f32; 2],
    rev_co: [Cached; 2],
    rev_space: reverb::SpaceReverb,
    comp_env_db: f32,
    comp_gr_db: f32,
    comp_dyn: dynamics::Compressor,
    comp_lim: dynamics::Limiter,
    comp_lin: [Cached; 2],
    comp_mode: u8,
    mb_xo: dynamics::Crossover3,
    mb_dyn: [dynamics::BandDyn; 3],
    mb_key_xo: dynamics::Crossover3,
    mb_key_dyn: [dynamics::BandDyn; 3],
    mb_co: [Cached; 2],
    mb_mode: u8,
    eq: [Biquad; 3],
    eq_key: [f32; 11],
    hilbert: [Hilbert; 2],
    shift_phase: f32,
    shift_fb: [ShiftLoop; 2],
    flt: StereoSynthFilter,
    utl_lp: [f32; 2],
    utl_hp: [f32; 2],
    utl_side: f32,
    utl_co: [Cached; 3],
    conv: convolve::ConvModule,
    /// Per bus and module: 0 bypassed .. 1 running, ramped so switching is click-free; < 0 not yet seen.
    fade: [[f32; FX_MODULES]; 3],
    /// Per module: the band a splitter passes around it, and the dry a sidechain blends back in.
    band_lat: [LatComp; FX_MODULES],
    key_lat: [LatComp; FX_MODULES],
    /// Per bus: delay that lines its output up with the slowest path.
    bus_lat: [LatComp; 3],
    /// How BUS 1 and BUS 2 ran on the last sample (`ROUTE_*`).
    bus_route: [u8; 2],
    /// Delays of the synth into MAIN, of the clean Direct signal, and of each bus's own sends when it
    /// runs after MAIN, lining them up with the other paths.
    in_lat: LatComp,
    direct_lat: LatComp,
    feed_lat: [LatComp; 2],
    /// Per bus and module with latency (`latent_slot`): the dry side of its on/off fade.
    fade_lat: [[LatComp; 2]; 3],
    /// Per bus and module with latency: samples left while a module switched on fills.
    prime: [[u32; 2]; 3],
    /// Copies of modules beside the fourteen primaries.
    pub slots: slots::SlotRack,
    pub sc: crate::sidechain::RackSc,
}

impl FxRack {
    pub fn new(sample_rate: f32) -> Self {
        let sr = sample_rate.max(8000.0);
        let scale = sr / 44_100.0;
        let mk_combs = |spread: usize| -> Vec<Comb> {
            COMB_TUNING
                .iter()
                .map(|&n| Comb::new(((n + spread) as f32 * scale) as usize))
                .collect()
        };
        let mk_aps = |spread: usize| -> Vec<RevAp> {
            AP_TUNING
                .iter()
                .map(|&n| RevAp::new(((n + spread) as f32 * scale) as usize))
                .collect()
        };
        Self {
            sample_rate: sr,
            split_lp_l: 0.0,
            split_lp_r: 0.0,
            hyp_dl: [
                DelayLine::for_seconds(HYPER_MAX_S, sr),
                DelayLine::for_seconds(HYPER_MAX_S, sr),
            ],
            chorus_phase: 0.0,
            hyp_rate: Cached::NEW,
            ott_lo_l: 0.0,
            ott_lo_r: 0.0,
            ott_hi_l: 0.0,
            ott_hi_r: 0.0,
            ott_env: [0.05; 3],
            ott_co: [Cached::NEW; 2],
            ott_gain: [1.0; 3],
            del_dl: [
                DelayLine::for_seconds(DELAY_MAX_S, sr),
                DelayLine::for_seconds(DELAY_MAX_S, sr),
            ],
            del_head: [delay_line::TwoHeads::NEW; 2],
            del_hp: [0.0; 2],
            del_lp: [0.0; 2],
            del_co: [Cached2::NEW; 2],
            mono_side_lp: 0.0,
            gains: [Cached::NEW; FX_SLOTS + 8],
            dist_svf: [Svf::default(); 2],
            dist_g: Cached::NEW,
            ds_hold: [0.0; 2],
            dist_os: [oversample::Oversampler4::NEW; 2],
            dist_lag: [oversample::Lag::NEW; 6],
            dist_dc: [[0.0; 2]; 2],
            dist_adaa: [0.0; 2],
            ds_count: 0.0,
            band_lp: [[0.0; 2]; FX_MODULES],
            cho_dl: [
                DelayLine::for_seconds(CHORUS_MAX_S, sr),
                DelayLine::for_seconds(CHORUS_MAX_S, sr),
            ],
            cho_phase: 0.0,
            cho_lp: [0.0; 2],
            cho_co: Cached::NEW,
            fla_dl: [
                DelayLine::for_seconds(FLANGER_MAX_S, sr),
                DelayLine::for_seconds(FLANGER_MAX_S, sr),
            ],
            fla_phase: 0.0,
            pha_z: [[0.0; PHASER_MAX_POLES]; 2],
            pha_fb: [0.0; 2],
            pha_phase: 0.0,
            combs: [mk_combs(0), mk_combs(REV_STEREO_SPREAD)],
            rev_aps: [mk_aps(0), mk_aps(REV_STEREO_SPREAD)],
            rev_pre: vec![0.0; (sr * REV_PRE_MAX_S) as usize + 8],
            rev_pre_idx: 0,
            rev_pre_head: delay_line::TwoHeads::NEW,
            rev_hp: [0.0; 2],
            rev_lp: [0.0; 2],
            rev_co: [Cached::NEW; 2],
            rev_space: reverb::SpaceReverb::new(sr),
            comp_env_db: -90.0,
            comp_gr_db: 0.0,
            comp_dyn: dynamics::Compressor::NEW,
            comp_lim: dynamics::Limiter::new(sr),
            comp_lin: [Cached::NEW; 2],
            comp_mode: 0,
            mb_xo: dynamics::Crossover3::NEW,
            mb_dyn: [dynamics::BandDyn::NEW; 3],
            mb_key_xo: dynamics::Crossover3::NEW,
            mb_key_dyn: [dynamics::BandDyn::NEW; 3],
            mb_co: [Cached::NEW; 2],
            mb_mode: 0,
            eq: [Biquad::default(); 3],
            eq_key: [f32::NAN; 11],
            hilbert: [Hilbert::default(); 2],
            shift_phase: 0.0,
            shift_fb: [ShiftLoop::default(); 2],
            flt: StereoSynthFilter::new(),
            utl_lp: [0.0; 2],
            utl_hp: [0.0; 2],
            utl_side: 0.0,
            utl_co: [Cached::NEW; 3],
            conv: convolve::ConvModule::new(sr),
            fade: [[-1.0; FX_MODULES]; 3],
            band_lat: core::array::from_fn(|_| LatComp::new(module_latency_cap(sr))),
            key_lat: core::array::from_fn(|_| LatComp::new(module_latency_cap(sr))),
            bus_lat: core::array::from_fn(|_| LatComp::new(2 * bus_latency_cap(sr))),
            bus_route: [ROUTE_OFF; 2],
            in_lat: LatComp::new(bus_latency_cap(sr)),
            direct_lat: LatComp::new(2 * bus_latency_cap(sr)),
            feed_lat: core::array::from_fn(|_| LatComp::new(bus_latency_cap(sr))),
            fade_lat: core::array::from_fn(|_| core::array::from_fn(|_| LatComp::new(module_latency_cap(sr)))),
            prime: [[0; 2]; 3],
            slots: slots::SlotRack::new(),
            sc: crate::sidechain::RackSc::new(),
        }
    }

    /// Rebuilds every rate-dependent buffer for `sr`. Allocates: call it off the audio thread.
    pub fn set_sample_rate(&mut self, sr: f32) {
        if sr.max(8000.0) != self.sample_rate {
            let sc = core::mem::replace(&mut self.sc, crate::sidechain::RackSc::new());
            let mut slots = core::mem::take(&mut self.slots);
            slots.set_sample_rate(sr);
            *self = Self::new(sr);
            self.sc = sc;
            self.slots = slots;
        }
    }

    pub fn reset(&mut self) {
        for m in 0..FX_MODULES as u8 {
            self.clear_module(m);
        }
        self.mono_side_lp = 0.0;
        self.fade = [[-1.0; FX_MODULES]; 3];
        for c in self
            .bus_lat
            .iter_mut()
            .chain(self.fade_lat.iter_mut().flatten())
            .chain(&mut self.feed_lat)
            .chain([&mut self.in_lat, &mut self.direct_lat])
        {
            c.clear();
        }
        self.prime = [[0; 2]; 3];
        self.bus_route = [ROUTE_OFF; 2];
        self.slots.reset();
        self.sc.reset();
    }

    /// Zeroes the signal state of module `m`, as a module switched on again starts from silence.
    fn clear_module(&mut self, m: u8) {
        let mi = m as usize;
        self.band_lp[mi] = [0.0; 2];
        self.band_lat[mi].clear();
        self.key_lat[mi].clear();
        match m {
            M_DIST => {
                self.split_lp_l = 0.0;
                self.split_lp_r = 0.0;
                self.dist_svf = [Svf::default(); 2];
                self.ds_hold = [0.0; 2];
                self.dist_os = [oversample::Oversampler4::NEW; 2];
                self.dist_lag = [oversample::Lag::NEW; 6];
                self.dist_dc = [[0.0; 2]; 2];
                self.dist_adaa = [0.0; 2];
            }
            M_HYPER => self.hyp_dl.iter_mut().for_each(DelayLine::clear),
            M_OTT => {
                self.ott_lo_l = 0.0;
                self.ott_lo_r = 0.0;
                self.ott_hi_l = 0.0;
                self.ott_hi_r = 0.0;
                self.ott_env = [0.05; 3];
                self.ott_gain = [1.0; 3];
                self.clear_multiband();
            }
            M_DELAY => {
                self.del_dl.iter_mut().for_each(DelayLine::clear);
                self.del_head = [delay_line::TwoHeads::NEW; 2];
                self.del_hp = [0.0; 2];
                self.del_lp = [0.0; 2];
            }
            M_CHORUS => {
                self.cho_dl.iter_mut().for_each(DelayLine::clear);
                self.cho_lp = [0.0; 2];
            }
            M_FLANGER => self.fla_dl.iter_mut().for_each(DelayLine::clear),
            M_PHASER => {
                self.pha_z = [[0.0; PHASER_MAX_POLES]; 2];
                self.pha_fb = [0.0; 2];
            }
            M_REVERB => {
                for ch in 0..2 {
                    for c in &mut self.combs[ch] {
                        c.buf.fill(0.0);
                        c.store = 0.0;
                    }
                    for a in &mut self.rev_aps[ch] {
                        a.buf.fill(0.0);
                    }
                }
                self.rev_pre.fill(0.0);
                self.rev_pre_head = delay_line::TwoHeads::NEW;
                self.rev_space.clear();
                self.rev_hp = [0.0; 2];
                self.rev_lp = [0.0; 2];
            }
            M_COMP => {
                self.comp_env_db = -90.0;
                self.comp_gr_db = 0.0;
                self.comp_dyn.clear();
                self.comp_lim.clear();
            }
            M_EQ => {
                for b in &mut self.eq {
                    b.z = [[0.0; 2]; 2];
                }
            }
            M_SHIFT => {
                self.hilbert = [Hilbert::default(); 2];
                self.shift_fb = [ShiftLoop::default(); 2];
            }
            M_FILTER => self.flt.reset(),
            M_UTIL => {
                self.utl_lp = [0.0; 2];
                self.utl_hp = [0.0; 2];
                self.utl_side = 0.0;
            }
            M_CONV => self.conv.clear(),
            _ => {}
        }
    }

    /// Module `m` is fully faded out on every bus.
    pub fn module_silent(&self, m: u8) -> bool {
        self.fade.iter().all(|f| f[m as usize] <= 0.0)
    }

    /// Restart the hyper voices from a zeroed pitch offset (RETRIG).
    pub fn retrig_hyper(&mut self) {
        self.chorus_phase = 0.75;
    }

    /// (compressor gain reduction dB, multiband average gain change dB)
    pub fn meters(&self) -> (f32, f32) {
        let avg = (self.ott_gain[0] * self.ott_gain[1] * self.ott_gain[2])
            .max(1e-6)
            .cbrt();
        (self.comp_gr_db, 20.0 * avg.log10())
    }

    #[inline(always)]
    fn gain(&mut self, slot: usize, db: f32) -> f32 {
        if db == 0.0 {
            1.0
        } else {
            self.gains[slot].get(db, |d| 10.0_f32.powf(d / 20.0))
        }
    }

    /// MAIN rack alone, BUS 1 and BUS 2 fed only by the MAIN send.
    #[inline(always)]
    pub fn process_sample(&mut self, in_l: f32, in_r: f32, p: &FxParams, drive_mod: f32) -> (f32, f32) {
        self.process_routed(in_l, in_r, &BusFeed::default(), &mut [0.0; 2], p, drive_mod)
    }

    /// Whether BUS `b` (0 or 1) takes a send from MAIN, which puts its output after the MAIN rack.
    #[inline(always)]
    pub fn main_sends_to_bus(p: &FxParams, b: usize) -> bool {
        p.x2[X2_BUS_SEND + b * 2] > 1e-4 || p.keep_alive & (KEEP_BUS1 << b) != 0
    }

    /// Whole rack for one sample. Each bus rack runs on its mixer sends plus the MAIN send, then its
    /// rack level and mixer fader; a bus routed to Direct is added to `direct`, one routed to
    /// Main joins MAIN before the MAIN rack, or after it when MAIN sends into that bus. `direct`
    /// comes in holding the clean Direct signal. Every path is delayed to the slowest one: buses
    /// joining MAIN before its rack line up with the synth at its input, and the MAIN output, the
    /// buses after it, the Direct buses and the clean Direct signal line up at the output.
    #[inline(always)]
    pub fn process_routed(
        &mut self,
        in_l: f32,
        in_r: f32,
        feed: &BusFeed,
        direct: &mut [f32; 2],
        p: &FxParams,
        drive_mod: f32,
    ) -> (f32, f32) {
        let sr = self.sample_rate;
        let taps = self.sc.tap_mask & crate::sidechain::FX_TAP_MASK != 0;
        let post: [bool; 2] = core::array::from_fn(|b| Self::main_sends_to_bus(p, b));
        let route: [u8; 2] = core::array::from_fn(|b| match (post[b], feed.live[b], feed.direct[b]) {
            (true, ..) => ROUTE_POST,
            (false, false, _) => ROUTE_OFF,
            (false, true, true) => ROUTE_DIRECT,
            (false, true, false) => ROUTE_MAIN,
        });
        let lat = self.bus_latencies(p);
        let pre = (0..2)
            .filter(|&b| route[b] == ROUTE_MAIN)
            .map(|b| lat[b + 1])
            .fold(0, usize::max);
        let main_lat = pre + lat[0];
        let top = (0..2).fold(main_lat, |t, b| match route[b] {
            ROUTE_POST => t.max(pre + lat[b + 1]),
            ROUTE_DIRECT => t.max(lat[b + 1]),
            _ => t,
        });
        let step = 1.0 / (latency::XFADE_S * sr);
        for b in 0..2 {
            if route[b] != self.bus_route[b] {
                self.bus_lat[b + 1].clear();
                self.bus_route[b] = route[b];
            }
        }
        let clean = *direct;
        let (cl, cr) = self.direct_lat.tick(clean[0], clean[1], top, step);
        *direct = [cl, cr];
        let (mut in_l, mut in_r) = self.in_lat.tick(in_l, in_r, pre, step);
        for b in 0..2 {
            if post[b] {
                continue;
            }
            if taps {
                self.sc.taps[crate::sidechain::SRC_FX_BUS1 as usize + b] = feed.input[b];
            }
            if feed.live[b] {
                let (bl, br) = self.run_bus_out(b, feed.input[b], feed.gain[b], p, drive_mod);
                let to = if feed.direct[b] { top } else { pre };
                let (bl, br) = self.bus_lat[b + 1].tick(bl, br, to - lat[b + 1], step);
                if feed.direct[b] {
                    direct[0] += bl;
                    direct[1] += br;
                } else {
                    in_l += bl;
                    in_r += br;
                }
            }
        }
        if taps {
            self.sc.taps[crate::sidechain::SRC_FX_MAIN as usize] = [in_l, in_r];
        }
        let (l, r) = self.run_bus(0, in_l, in_r, p, drive_mod);
        let (mut l, mut r) = self.bus_lat[0].tick(l, r, top - main_lat, step);
        for b in 0..2 {
            if !post[b] {
                continue;
            }
            let send = p.x2[X2_BUS_SEND + b * 2];
            let own = self.feed_lat[b].tick(feed.input[b][0], feed.input[b][1], pre, step);
            let x = [in_l * send + own.0, in_r * send + own.1];
            if taps {
                self.sc.taps[crate::sidechain::SRC_FX_BUS1 as usize + b] = x;
            }
            let (bl, br) = self.run_bus_out(b, x, feed.gain[b], p, drive_mod);
            let (bl, br) = self.bus_lat[b + 1].tick(bl, br, top - pre - lat[b + 1], step);
            if feed.direct[b] {
                direct[0] += bl;
                direct[1] += br;
            } else {
                l += bl;
                r += br;
            }
        }

        // Mono-Below-X Utility (high-passes the Side channel below mono_below_hz)
        if p.mono_below_hz > 25.0 {
            let mid = 0.5 * (l + r);
            let side = 0.5 * (l - r);
            let g = (1.0 - (-TAU * p.mono_below_hz / sr).exp()).clamp(0.001, 0.5);
            self.mono_side_lp = flush_denormal(self.mono_side_lp + g * (side - self.mono_side_lp));
            let side_hp = side - self.mono_side_lp;
            l = mid + side_hp;
            r = mid - side_hp;
        }

        (l, r)
    }

    /// BUS `b` rack on `x`, then its rack level and mixer fader `fader`.
    #[inline(always)]
    fn run_bus_out(&mut self, b: usize, x: [f32; 2], fader: f32, p: &FxParams, drive_mod: f32) -> (f32, f32) {
        let (bl, br) = self.run_bus(b as u8 + 1, x[0], x[1], p, drive_mod);
        let g = self.gain(FX_SLOTS + b, p.x2[X2_BUS_LEVEL + b * 2]) * fader;
        (bl * g, br * g)
    }

    /// Samples module `m` delays what it processes.
    #[inline(always)]
    pub fn module_latency(&self, m: u8, p: &FxParams) -> usize {
        match m {
            M_DIST => oversample::LATENCY,
            M_COMP if p.x2[X2_COMP_MODE].round().clamp(0.0, 2.0) as u8 == 2 => self.comp_lim.latency(),
            _ => 0,
        }
    }

    /// Module `m` runs on `bus` (the target of its on/off fade).
    #[inline(always)]
    fn module_on(p: &FxParams, m: u8, bus: u8) -> bool {
        let mi = m as usize;
        p.x2[X2_BUS + mi] as u8 == bus
            && p.duck & (1 << mi) == 0
            && p.module_active(m)
            && p.x2[X2_BUS_BYPASS + bus as usize] < 0.5
    }

    /// Latency of each bus: the sum over the modules switched on in it or still fading out.
    #[inline(always)]
    pub fn bus_latencies(&self, p: &FxParams) -> [usize; 3] {
        let mut lat = [0usize; 3];
        for m in [M_DIST, M_COMP] {
            if !p.order.contains(&m) {
                continue;
            }
            let bus = p.x2[X2_BUS + m as usize] as u8;
            if bus < 3 && (Self::module_on(p, m, bus) || self.fade[bus as usize][m as usize] > 0.0) {
                lat[bus as usize] += self.module_latency(m, p);
            }
        }
        if !self.slots.is_empty() {
            self.copies_latency(p, &mut lat);
        }
        lat
    }

    #[inline(always)]
    fn run_bus(&mut self, bus: u8, mut l: f32, mut r: f32, p: &FxParams, drive_mod: f32) -> (f32, f32) {
        let copies = !self.slots.is_empty();
        if copies {
            (l, r) = self.run_copies(bus, slots::HEAD, l, r, p);
        }
        let mut seen = 0u32;
        for &m in &p.order {
            let mi = m as usize;
            if mi >= FX_MODULES || seen & (1 << mi) != 0 {
                continue;
            }
            seen |= 1 << mi;
            (l, r) = self.run_primary(bus, m, l, r, p, drive_mod);
            if copies {
                (l, r) = self.run_copies(bus, m, l, r, p);
            }
        }
        if copies {
            for m in 0..FX_MODULES as u8 {
                if seen & (1 << m) == 0 {
                    (l, r) = self.run_copies(bus, m, l, r, p);
                }
            }
        }
        (l, r)
    }

    /// The primary instance of module `m`, faded in or out on `bus`.
    #[inline(always)]
    fn run_primary(&mut self, bus: u8, m: u8, l: f32, r: f32, p: &FxParams, drive_mod: f32) -> (f32, f32) {
        let mi = m as usize;
        let on = Self::module_on(p, m, bus);
        let home = p.x2[X2_BUS + mi] as u8 == bus;
        let fade = self.fade[bus as usize][mi];
        let (fade, out) = self.run_switched(fade, on, home, bus, m, l, r, p, drive_mod);
        self.fade[bus as usize][mi] = fade;
        out
    }

    /// Module `m` faded from `fade` towards `on`; returns the new fade and the output. A module that
    /// is switched on again starts from cleared state. A module with latency living on `bus` (`home`)
    /// fades against a dry side delayed by that latency: switched on, the dry side first crossfades to
    /// the delay while the cleared module fills, then the module fades in; switched off, it fades out,
    /// then the dry side crossfades back to no delay.
    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn run_switched(
        &mut self,
        fade: f32,
        on: bool,
        home: bool,
        bus: u8,
        m: u8,
        l: f32,
        r: f32,
        p: &FxParams,
        drive_mod: f32,
    ) -> (f32, (f32, f32)) {
        let sr = self.sample_rate;
        let mut fade = if fade < 0.0 { f32::from(u8::from(on)) } else { fade };
        let latent = latent_slot(m).filter(|_| home);
        let (dry, wait) = match latent {
            Some(k) => {
                let b = bus as usize % 3;
                let d = if on || fade > 0.0 { self.module_latency(m, p) } else { 0 };
                let mut wait = false;
                if fade <= 0.0 && on {
                    if self.prime[b][k] == 0 {
                        self.clear_module(m);
                        self.prime[b][k] = d as u32 + 1;
                    }
                    self.prime[b][k] -= 1;
                    wait = self.prime[b][k] > 0;
                } else if !on {
                    self.prime[b][k] = 0;
                }
                let dry = self.fade_lat[b][k].tick(l, r, d, 1.0 / (latency::XFADE_S * sr));
                (dry, wait)
            }
            None => {
                if fade <= 0.0 && on {
                    self.clear_module(m);
                }
                ((l, r), false)
            }
        };
        if fade <= 0.0 && !on {
            return (fade, dry);
        }
        if wait {
            self.run_slot(m, l, r, p, drive_mod);
            return (fade, dry);
        }
        let step = 1.0 / (FX_SWITCH_FADE_S * sr);
        fade = if on {
            (fade + step).min(1.0)
        } else {
            (fade - step).max(0.0)
        };
        let (wl, wr) = self.run_slot(m, l, r, p, drive_mod);
        if fade >= 1.0 {
            (fade, (wl, wr))
        } else {
            (fade, (dry.0 + (wl - dry.0) * fade, dry.1 + (wr - dry.1) * fade))
        }
    }

    #[inline(always)]
    fn run_slot(&mut self, m: u8, mut l: f32, mut r: f32, p: &FxParams, drive_mod: f32) -> (f32, f32) {
        let sr = self.sample_rate;
        let mi = m as usize;
        {
            let level = p.x2[X2_LEVEL + mi];
            let mode = p.split[mi];
            if mode == 0 {
                (l, r) = self.run_module_sc(m, l, r, l, r, p, drive_mod);
                if level != 0.0 {
                    let g = self.gain(mi, level);
                    l *= g;
                    r *= g;
                }
                return (l, r);
            }
            // Split into the part the module sees (a) and the part that bypasses it (b)
            let (al, ar, bl, br) = match mode {
                1 | 2 => {
                    let g = (1.0 - (-TAU * p.split_hz / sr).exp()).clamp(0.001, 0.9);
                    let st = &mut self.band_lp[mi];
                    st[0] = flush_denormal(st[0] + g * (l - st[0]));
                    st[1] = flush_denormal(st[1] + g * (r - st[1]));
                    if mode == 1 {
                        (l - st[0], r - st[1], st[0], st[1])
                    } else {
                        (st[0], st[1], l - st[0], r - st[1])
                    }
                }
                3 => {
                    let mid = 0.5 * (l + r);
                    (mid, mid, l - mid, r - mid)
                }
                _ => {
                    let mid = 0.5 * (l + r);
                    (l - mid, r - mid, mid, mid)
                }
            };
            let (wl, wr) = self.run_module_sc(m, al, ar, l, r, p, drive_mod);
            let d = self.module_latency(m, p);
            let (bl, br) = self.band_lat[mi].tick(bl, br, d, 1.0 / (latency::XFADE_S * sr));
            let g = self.gain(mi, level);
            l = wl * g + bl;
            r = wr * g + br;
        }
        (l, r)
    }

    #[inline(always)]
    fn run_module(&mut self, m: u8, l: f32, r: f32, p: &FxParams, drive_mod: f32) -> (f32, f32) {
        match m {
            M_DIST => self.fx_dist(l, r, p, drive_mod),
            M_HYPER => self.fx_hyper(l, r, p),
            M_OTT => self.fx_ott(l, r, p),
            M_DELAY => self.fx_delay(l, r, p),
            M_CHORUS => self.fx_chorus(l, r, p),
            M_FLANGER => self.fx_flanger(l, r, p),
            M_PHASER => self.fx_phaser(l, r, p),
            M_REVERB => self.fx_reverb(l, r, p),
            M_COMP => self.fx_comp(l, r, p),
            M_EQ => self.fx_eq(l, r, p),
            M_SHIFT => self.fx_shift(l, r, p),
            M_FILTER => self.fx_filter(l, r, p),
            M_CONV => self.fx_conv(l, r, p),
            _ => self.fx_util(l, r, p),
        }
    }

    fn dist_filter(&mut self, l: f32, r: f32, p: &FxParams) -> (f32, f32) {
        let sr = self.sample_rate;
        let kt = p.x2[X2_DIST_KEYTRK];
        let f = if kt > 0.0 {
            (p.x2[X2_DIST + 2] * ((p.note - 48.0) * kt / 12.0).exp2()).clamp(20.0, 20_000.0)
        } else {
            p.x2[X2_DIST + 2]
        };
        let g = self.dist_g.get(f, |f| (PI * (f / sr).min(0.45)).tan());
        let k = 1.0 / p.x2[X2_DIST + 3].max(0.5);
        let t = p.x2[X2_DIST + 1];
        let mut out = [l, r];
        for (ch, o) in out.iter_mut().enumerate() {
            let (lp, bp, hp) = self.dist_svf[ch].tick(*o, g, k);
            let bp = bp * k;
            *o = if t < 0.5 {
                lp + (bp - lp) * (t * 2.0)
            } else {
                bp + (hp - bp) * (t * 2.0 - 1.0)
            };
        }
        (out[0], out[1])
    }

    fn fx_dist(&mut self, l: f32, r: f32, p: &FxParams, drive_mod: f32) -> (f32, f32) {
        let sr = self.sample_rate;
        let drive = (p.dist_drive + drive_mod).clamp(0.0, 1.0);
        let fmode = p.x2[X2_DIST] as u8;
        let (xl, xr) = if fmode == 1 { self.dist_filter(l, r, p) } else { (l, r) };
        let (low_l, hi_l, low_r, hi_r) = if p.dist_split_hz > 25.0 {
            let g = (1.0 - (-TAU * p.dist_split_hz / sr).exp()).clamp(0.001, 0.5);
            self.split_lp_l = flush_denormal(self.split_lp_l + g * (xl - self.split_lp_l));
            self.split_lp_r = flush_denormal(self.split_lp_r + g * (xr - self.split_lp_r));
            (
                self.split_lp_l,
                xl - self.split_lp_l,
                self.split_lp_r,
                xr - self.split_lp_r,
            )
        } else {
            (0.0, xl, 0.0, xr)
        };
        let kind = p.dist_type;
        let mut wet = match kind {
            DistType::Downsample => {
                let period = 1.0 + drive * 39.0;
                self.ds_count += 1.0;
                if self.ds_count >= period {
                    self.ds_count -= period;
                    self.ds_hold = [hi_l, hi_r];
                }
                [
                    self.dist_lag[0].tick(self.ds_hold[0]),
                    self.dist_lag[1].tick(self.ds_hold[1]),
                ]
            }
            // The crusher is meant to alias; it only takes the delay of the oversampled shapers.
            DistType::Bitcrush => [
                self.dist_lag[0].tick(apply_distortion(hi_l, kind, drive)),
                self.dist_lag[1].tick(apply_distortion(hi_r, kind, drive)),
            ],
            DistType::HardClip | DistType::LinFold | DistType::ZeroSquare => {
                let [a, b] = &mut self.dist_adaa;
                [
                    self.dist_os[0].process(hi_l, |v| adaa_distortion(a, v, kind, drive)),
                    self.dist_os[1].process(hi_r, |v| adaa_distortion(b, v, kind, drive)),
                ]
            }
            _ => [
                self.dist_os[0].process(hi_l, |v| apply_distortion(v, kind, drive)),
                self.dist_os[1].process(hi_r, |v| apply_distortion(v, kind, drive)),
            ],
        };
        let lopsided = matches!(
            kind,
            DistType::Tube
                | DistType::Diode
                | DistType::Asym
                | DistType::Rectify
                | DistType::Diode2
                | DistType::StompBox
        );
        let pole = 1.0 - TAU * DIST_DC_HZ / sr;
        for ch in 0..2 {
            let [x1, y1] = self.dist_dc[ch];
            let y = if lopsided {
                flush_denormal(wet[ch] - x1 + pole * y1)
            } else {
                wet[ch]
            };
            self.dist_dc[ch] = [wet[ch], y];
            wet[ch] = y;
        }
        let (low_l, low_r) = (self.dist_lag[2].tick(low_l), self.dist_lag[3].tick(low_r));
        let (dry_l, dry_r) = (self.dist_lag[4].tick(l), self.dist_lag[5].tick(r));
        let (mut wet_l, mut wet_r) = (low_l + wet[0], low_r + wet[1]);
        if fmode == 2 {
            (wet_l, wet_r) = self.dist_filter(wet_l, wet_r, p);
        }
        (dry_wet(dry_l, wet_l, p.dist_mix), dry_wet(dry_r, wet_r, p.dist_mix))
    }

    fn fx_hyper(&mut self, mut l: f32, mut r: f32, p: &FxParams) -> (f32, f32) {
        let sr = self.sample_rate;
        self.hyp_dl[0].set(l);
        self.hyp_dl[1].set(r);
        let voices = p.x2[X2_HYP + 1].round() as usize;
        if voices > 0 && p.hyper_mix > 1e-4 {
            let rate =
                (0.35 + p.hyper_detune * 2.2) * self.hyp_rate.get(p.x2[X2_HYP], |k| 2.0_f32.powf((k - 0.5) * 4.0));
            self.chorus_phase = (self.chorus_phase + rate / sr).fract();
            let depth = (2.0 + p.hyper_detune * 12.0) * (sr * 0.001);
            let base = 7.0 * (sr * 0.001);
            let (mut h_l, mut h_r) = (0.0_f32, 0.0_f32);
            for k in 0..voices {
                let ph = self.chorus_phase + k as f32 / voices as f32;
                let d = base + depth * (0.5 + 0.5 * (TAU * ph).sin());
                if voices == 1 {
                    h_l = self.hyp_dl[0].read(d as f64);
                    h_r = self.hyp_dl[1].read(d as f64);
                } else if k % 2 == 0 {
                    let s = self.hyp_dl[0].read(d as f64);
                    h_l += s;
                    h_r += s * 0.35;
                } else {
                    let s = self.hyp_dl[1].read(d as f64);
                    h_r += s;
                    h_l += s * 0.35;
                }
            }
            if voices > 1 {
                let norm = 1.0 / (voices as f32 * 0.675);
                h_l *= norm;
                h_r *= norm;
            }
            l = dry_wet(l, h_l, p.hyper_mix);
            r = dry_wet(r, h_r, p.hyper_mix);
        }

        if p.dim_mix > 1e-4 {
            let dm = (4.0 + p.dim_size * 22.0) * (sr * 0.001);
            let t1 = self.hyp_dl[0].read(dm as f64);
            let t2 = self.hyp_dl[1].read((dm * 1.37) as f64);
            let side = (t1 - t2) * 0.5 * p.dim_mix;
            l += side;
            r -= side;
        }
        self.hyp_dl[0].advance();
        self.hyp_dl[1].advance();
        (l, r)
    }

    fn fx_ott(&mut self, l: f32, r: f32, p: &FxParams) -> (f32, f32) {
        self.ott_core(l, r, p, None)
    }

    /// Multiband compressor; with a key, each band is also turned down (never up) by the key
    /// split at the same crossovers, blended in by `mix`.
    #[inline(always)]
    fn ott_core(&mut self, l: f32, r: f32, p: &FxParams, key: Option<(crate::sidechain::Key, f32)>) -> (f32, f32) {
        let mode = (p.x2[X2_OTT_MODE] >= 0.5) as u8;
        if mode != self.mb_mode {
            self.mb_mode = mode;
            self.clear_multiband();
        }
        if mode == 1 {
            return self.ott_modern(l, r, p, key);
        }
        let sr = self.sample_rate;
        let g_lo = self.ott_co[0].get(p.x2[X2_OTT], |f| lp_coeff(f, sr)).min(0.5);
        let g_hi = self.ott_co[1].get(p.x2[X2_OTT + 1], |f| lp_coeff(f, sr)).min(0.5);
        self.ott_lo_l = flush_denormal(self.ott_lo_l + g_lo * (l - self.ott_lo_l));
        self.ott_lo_r = flush_denormal(self.ott_lo_r + g_lo * (r - self.ott_lo_r));
        self.ott_hi_l = flush_denormal(self.ott_hi_l + g_hi * (l - self.ott_hi_l));
        self.ott_hi_r = flush_denormal(self.ott_hi_r + g_hi * (r - self.ott_hi_r));

        let bands_l = [self.ott_lo_l, self.ott_hi_l - self.ott_lo_l, l - self.ott_hi_l];
        let bands_r = [self.ott_lo_r, self.ott_hi_r - self.ott_lo_r, r - self.ott_hi_r];

        let att = ms_to_coeff(3.0 + p.ott_time * 35.0, sr);
        let rel = ms_to_coeff(35.0 + p.ott_time * 220.0, sr);
        let targets = OTT_TARGETS;

        let duck = match key {
            Some((k, mix)) => self.ott_key_duck(k, mix, g_lo, g_hi, att, rel, &targets),
            None => [1.0; 3],
        };

        let mut sum_l = 0.0_f32;
        let mut sum_r = 0.0_f32;
        for b in 0..3 {
            let mag = bands_l[b].abs().max(bands_r[b].abs());
            let c = if mag > self.ott_env[b] { att } else { rel };
            self.ott_env[b] = flush_denormal(mag + c * (self.ott_env[b] - mag));
            let env = self.ott_env[b].max(0.008);
            let ratio_gain = (targets[b] / env).powf(0.58).clamp(0.25, 3.4);
            self.ott_gain[b] = ratio_gain;
            let mut band_gain = ratio_gain * self.gain(FX_SLOTS + 2 + b, p.x2[X2_OTT + 2 + b]);
            if key.is_some() {
                band_gain *= duck[b];
            }
            sum_l += bands_l[b] * band_gain;
            sum_r += bands_r[b] * band_gain;
        }
        let d = p.ott_depth;
        (
            l * (1.0 - d) + (sum_l * 0.85).tanh() * d,
            r * (1.0 - d) + (sum_r * 0.85).tanh() * d,
        )
    }

    fn clear_multiband(&mut self) {
        self.mb_xo.clear();
        self.mb_key_xo.clear();
        self.mb_dyn = [dynamics::BandDyn::NEW; 3];
        self.mb_key_dyn = [dynamics::BandDyn::NEW; 3];
    }

    /// Three bands on a crossover that sums flat, each turned down above the threshold and up below
    /// it; DEPTH scales the gain change, so no dry signal with a different phase is mixed in. A key is
    /// split at the same crossovers and turns each band down (never up) by the same curve.
    #[inline(always)]
    fn ott_modern(&mut self, l: f32, r: f32, p: &FxParams, key: Option<(crate::sidechain::Key, f32)>) -> (f32, f32) {
        let sr = self.sample_rate;
        let (lo, hi) = (p.x2[X2_OTT], p.x2[X2_OTT + 1]);
        self.mb_xo.set(lo, hi, sr);
        let bands_l = self.mb_xo.split(0, l);
        let bands_r = self.mb_xo.split(1, r);
        let att = self.mb_co[0].get(p.ott_time, |t| ms_to_coeff(3.0 + t * 35.0, sr));
        let rel = self.mb_co[1].get(p.ott_time, |t| ms_to_coeff(35.0 + t * 220.0, sr));
        let c = dynamics::BandIn {
            thr: p.x2[X2_OTT_THR],
            down: p.x2[X2_OTT_DOWN],
            up: p.x2[X2_OTT_UP],
            att,
            rel,
        };
        let duck = match key {
            Some((k, mix)) => {
                let mags = match k {
                    crate::sidechain::Key::Audio(kl, kr) => {
                        self.mb_key_xo.set(lo, hi, sr);
                        let a = self.mb_key_xo.split(0, kl);
                        let b = self.mb_key_xo.split(1, kr);
                        [0, 1, 2].map(|i| a[i].abs().max(b[i].abs()))
                    }
                    crate::sidechain::Key::Level(v) => [v; 3],
                };
                let mut duck = [1.0_f32; 3];
                for (b, d) in duck.iter_mut().enumerate() {
                    let db = self.mb_key_dyn[b].tick(mags[b], &c).min(0.0);
                    *d = dynamics::from_db(db * mix);
                }
                self.sc.mb_duck = duck;
                duck
            }
            None => [1.0; 3],
        };
        let d = p.ott_depth;
        let mut sum_l = 0.0_f32;
        let mut sum_r = 0.0_f32;
        for b in 0..3 {
            let db = self.mb_dyn[b].tick(bands_l[b].abs().max(bands_r[b].abs()), &c);
            let own = if db == 0.0 { 1.0 } else { dynamics::from_db(db) };
            self.ott_gain[b] = own;
            let trim = self.gain(FX_SLOTS + 2 + b, p.x2[X2_OTT + 2 + b]);
            let g = 1.0 + d * (own * trim * duck[b] - 1.0);
            sum_l += bands_l[b] * g;
            sum_r += bands_r[b] * g;
        }
        (sum_l, sum_r)
    }

    #[allow(clippy::too_many_arguments)]
    fn ott_key_duck(
        &mut self,
        key: crate::sidechain::Key,
        mix: f32,
        g_lo: f32,
        g_hi: f32,
        att: f32,
        rel: f32,
        targets: &[f32; 3],
    ) -> [f32; 3] {
        let mags = match key {
            crate::sidechain::Key::Audio(kl, kr) => {
                let st = &mut self.sc.mb_key;
                let mut kb = [[0.0_f32; 3]; 2];
                for (ch, x) in [kl, kr].into_iter().enumerate() {
                    st[0][ch] = flush_denormal(st[0][ch] + g_lo * (x - st[0][ch]));
                    st[1][ch] = flush_denormal(st[1][ch] + g_hi * (x - st[1][ch]));
                    kb[ch] = [st[0][ch], st[1][ch] - st[0][ch], x - st[1][ch]];
                }
                [0, 1, 2].map(|b| kb[0][b].abs().max(kb[1][b].abs()))
            }
            crate::sidechain::Key::Level(v) => [v; 3],
        };
        let mut duck = [1.0_f32; 3];
        for b in 0..3 {
            let e = &mut self.sc.mb_env[b];
            let c = if mags[b] > *e { att } else { rel };
            *e = flush_denormal(mags[b] + c * (*e - mags[b]));
            let d = (targets[b] / e.max(0.008)).powf(0.58).min(1.0);
            duck[b] = 1.0 - mix * (1.0 - d);
        }
        self.sc.mb_duck = duck;
        duck
    }

    fn fx_delay(&mut self, l: f32, r: f32, p: &FxParams) -> (f32, f32) {
        let sr = self.sample_rate;
        let x = &p.x2[X2_DLY..X2_DLY + 10];
        let mode = x[0] as u8;
        let sync = x[5] >= 0.5;
        let beat_ms = sync::beat_ms(p.bpm);
        let base_l = if sync {
            sync::sync_beats(x[6]) * beat_ms
        } else {
            p.delay_time_ms
        };
        let base_r = if x[1] >= 0.5 {
            base_l
        } else if sync {
            sync::sync_beats(x[7]) * beat_ms
        } else {
            x[4]
        };
        let max = self.del_dl[0].max_delay();
        let target = [
            ((base_l * x[2]) as f64 * 0.001 * sr as f64).clamp(64.0, max),
            ((base_r * x[3]) as f64 * 0.001 * sr as f64).clamp(64.0, max),
        ];
        let width = 0.25 + x[9] * 7.0;
        let c_hp = self.del_co[0].get(x[8], x[9], || lp_coeff((x[8] * 2.0_f32.powf(-width)).max(10.0), sr));
        let c_lp = self.del_co[1].get(x[8], x[9], || lp_coeff((x[8] * 2.0_f32.powf(width)).min(sr * 0.45), sr));
        let inc = 1.0 / (DELAY_XFADE_S * sr);
        let mut tap = [
            self.del_head[0].read(&self.del_dl[0], target[0], inc),
            self.del_head[1].read(&self.del_dl[1], target[1], inc),
        ];
        for ch in 0..2 {
            self.del_hp[ch] = flush_denormal(self.del_hp[ch] + c_hp * (tap[ch] - self.del_hp[ch]));
            self.del_lp[ch] = flush_denormal(self.del_lp[ch] + c_lp * (tap[ch] - self.del_hp[ch] - self.del_lp[ch]));
            tap[ch] = self.del_lp[ch];
        }
        let fb = p.delay_feedback.clamp(0.0, 0.85);
        let (in_l, in_r, wet_l, wet_r) = match mode {
            0 => (l + tap[0] * fb, r + tap[1] * fb, tap[0], tap[1]),
            1 => (l + tap[1] * fb, r + tap[0] * fb, tap[0], tap[1]),
            _ => {
                let w = (tap[0] + tap[1]) * 0.7;
                (0.5 * (l + r), tap[0] + tap[1] * fb, w, w)
            }
        };
        self.del_dl[0].set(in_l.clamp(-4.0, 4.0));
        self.del_dl[1].set(in_r.clamp(-4.0, 4.0));
        self.del_dl[0].advance();
        self.del_dl[1].advance();
        (dry_wet(l, wet_l, p.delay_mix), dry_wet(r, wet_r, p.delay_mix))
    }

    fn fx_chorus(&mut self, l: f32, r: f32, p: &FxParams) -> (f32, f32) {
        let sr = self.sample_rate;
        let (rate, depth, mix) = (p.ext[X_CHO + 1], p.ext[X_CHO + 2], p.ext[X_CHO + 3]);
        let (d1, d2, fb, lpf) = (p.x2[X2_CHO], p.x2[X2_CHO + 1], p.x2[X2_CHO + 2], p.x2[X2_CHO + 3]);
        self.cho_phase = if p.x2[X2_MOD_SYNC] >= 0.5 {
            synced_phase(self.sc.beats, p.x2[X2_MOD_SYNC + 1], p.x2[X2_SWING])
        } else {
            (self.cho_phase + rate / sr).fract()
        };
        let ms = sr * 0.001;
        let sweep = depth * 6.0 * ms;
        let ph = self.cho_phase;
        let lfo = |o: f32| 0.5 + 0.5 * (TAU * (ph + o)).sin();
        let tap = |dl: &DelayLine, base: f32, o: f32| dl.read((base * ms + sweep * lfo(o)) as f64);
        let mut wl = 0.5 * (tap(&self.cho_dl[0], d1, 0.0) + tap(&self.cho_dl[0], d2, 0.5));
        let mut wr = 0.5 * (tap(&self.cho_dl[1], d1, 0.25) + tap(&self.cho_dl[1], d2, 0.75));
        if lpf < 19_900.0 {
            let c = self.cho_co.get(lpf, |f| lp_coeff(f, sr));
            self.cho_lp[0] = flush_denormal(self.cho_lp[0] + c * (wl - self.cho_lp[0]));
            self.cho_lp[1] = flush_denormal(self.cho_lp[1] + c * (wr - self.cho_lp[1]));
            wl = self.cho_lp[0];
            wr = self.cho_lp[1];
        } else {
            self.cho_lp = [wl, wr];
        }
        self.cho_dl[0].set((l + wl * fb).clamp(-4.0, 4.0));
        self.cho_dl[1].set((r + wr * fb).clamp(-4.0, 4.0));
        self.cho_dl[0].advance();
        self.cho_dl[1].advance();
        (dry_wet(l, wl, mix), dry_wet(r, wr, mix))
    }

    fn fx_flanger(&mut self, l: f32, r: f32, p: &FxParams) -> (f32, f32) {
        let sr = self.sample_rate;
        let (rate, depth, fb, mix) = (p.ext[X_FLA + 1], p.ext[X_FLA + 2], p.ext[X_FLA + 3], p.ext[X_FLA + 4]);
        self.fla_phase = if p.x2[X2_MOD_SYNC + 2] >= 0.5 {
            synced_phase(self.sc.beats, p.x2[X2_MOD_SYNC + 3], p.x2[X2_SWING + 1])
        } else {
            (self.fla_phase + rate / sr).fract()
        };
        let ms = sr * 0.001;
        let d_l = (0.4 + depth * 7.0 * (0.5 + 0.5 * (TAU * self.fla_phase).sin())) * ms;
        let d_r = (0.4 + depth * 7.0 * (0.5 + 0.5 * (TAU * (self.fla_phase + p.x2[X2_FLA_PHASE])).sin())) * ms;
        let wl = self.fla_dl[0].read(d_l as f64);
        let wr = self.fla_dl[1].read(d_r as f64);
        self.fla_dl[0].set((l + wl * fb).clamp(-4.0, 4.0));
        self.fla_dl[1].set((r + wr * fb).clamp(-4.0, 4.0));
        self.fla_dl[0].advance();
        self.fla_dl[1].advance();
        (dry_wet(l, wl, mix), dry_wet(r, wr, mix))
    }

    fn fx_phaser(&mut self, l: f32, r: f32, p: &FxParams) -> (f32, f32) {
        let sr = self.sample_rate;
        let (rate, depth, fb, mix) = (p.ext[X_PHA + 1], p.ext[X_PHA + 2], p.ext[X_PHA + 3], p.ext[X_PHA + 4]);
        let poles = (p.x2[X2_PHA].round() as usize).clamp(2, PHASER_MAX_POLES);
        let (base, phase) = (p.x2[X2_PHA + 1], p.x2[X2_PHA + 2]);
        self.pha_phase = if p.x2[X2_MOD_SYNC + 4] >= 0.5 {
            synced_phase(self.sc.beats, p.x2[X2_MOD_SYNC + 5], p.x2[X2_SWING + 2])
        } else {
            (self.pha_phase + rate / sr).fract()
        };
        let mut out = [l, r];
        for ch in 0..2 {
            let lfo = 0.5 + 0.5 * (TAU * (self.pha_phase + ch as f32 * phase)).sin();
            let fc = base * (1.0 + depth * 18.0 * lfo);
            let t = (PI * (fc / sr).min(0.45)).tan();
            let a = (t - 1.0) / (t + 1.0);
            let mut x = out[ch] + self.pha_fb[ch] * fb;
            for z in self.pha_z[ch][..poles].iter_mut() {
                let y = a * x + *z;
                *z = flush_denormal(x - a * y);
                x = y;
            }
            self.pha_fb[ch] = x.clamp(-4.0, 4.0);
            out[ch] = dry_wet(out[ch], x, mix);
        }
        (out[0], out[1])
    }

    /// The room type: mono-summed input into parallel combs and series allpasses per side.
    fn reverb_room(&mut self, l: f32, r: f32, size: f32, damp: f32, pre_ms: f32) -> [f32; 2] {
        let sr = self.sample_rate;
        let feedback = 0.7 + size * 0.28;
        let damp = damp * 0.6;
        let x = (l + r) * 0.03;
        let n = self.rev_pre.len();
        self.rev_pre[self.rev_pre_idx] = x;
        let target = if pre_ms > 0.5 {
            (pre_ms * 0.001 * sr).min((n - 4) as f32)
        } else {
            0.0
        };
        let (buf, w) = (&self.rev_pre, self.rev_pre_idx);
        let input = self
            .rev_pre_head
            .read_with(target as f64, 1.0 / (DELAY_XFADE_S * sr), |d| {
                if d > 0.0 {
                    read_delay(buf, w, d as f32)
                } else {
                    x
                }
            });
        self.rev_pre_idx = (self.rev_pre_idx + 1) % n;
        let mut wet = [0.0_f32; 2];
        for ch in 0..2 {
            let mut acc = 0.0;
            for c in &mut self.combs[ch] {
                acc += c.tick(input, feedback, damp);
            }
            for a in &mut self.rev_aps[ch] {
                acc = a.tick(acc);
            }
            wet[ch] = acc;
        }
        wet
    }

    fn fx_reverb(&mut self, l: f32, r: f32, p: &FxParams) -> (f32, f32) {
        let sr = self.sample_rate;
        let (size, damp, width, mix) = (p.ext[X_REV + 1], p.ext[X_REV + 2], p.ext[X_REV + 3], p.ext[X_REV + 4]);
        let (lo_cut, hi_cut, mut pre_ms) = (p.x2[X2_REV], p.x2[X2_REV + 1], p.x2[X2_REV + 2]);
        if p.x2[X2_REV_SYNC] >= 0.5 {
            let beats = sync::sync_beats(p.x2[X2_REV_SYNC + 1]);
            pre_ms = (beats * sync::beat_ms(p.bpm)).min(REV_PRE_MAX_S * 1000.0);
        }
        let mut wet = if p.x2[X2_REV_TYPE] >= 0.5 {
            let c = reverb::SpaceIn {
                pre_ms,
                size,
                decay_s: p.x2[X2_REV_DECAY],
                damp,
            };
            let (wl, wr) = self.rev_space.process(p.x2[X2_REV_TYPE] >= 1.5, l, r, &c);
            [wl, wr]
        } else {
            self.reverb_room(l, r, size, damp, pre_ms)
        };
        for ch in 0..2 {
            let mut acc = wet[ch];
            if lo_cut > 0.001 {
                let c = self.rev_co[0].get(lo_cut, |v| lp_coeff(20.0 * 2.0_f32.powf(v * 6.64), sr));
                self.rev_hp[ch] = flush_denormal(self.rev_hp[ch] + c * (acc - self.rev_hp[ch]));
                acc -= self.rev_hp[ch];
            } else {
                self.rev_hp[ch] = 0.0;
            }
            if hi_cut > 0.001 {
                let c = self.rev_co[1].get(hi_cut, |v| lp_coeff(20_000.0 * 2.0_f32.powf(-v * 6.64), sr));
                self.rev_lp[ch] = flush_denormal(self.rev_lp[ch] + c * (acc - self.rev_lp[ch]));
                acc = self.rev_lp[ch];
            } else {
                self.rev_lp[ch] = acc;
            }
            wet[ch] = acc;
        }
        let w1 = 0.5 + width * 0.5;
        let w2 = 0.5 - width * 0.5;
        (
            dry_wet(l, (wet[0] * w1 + wet[1] * w2) * 2.0, mix),
            dry_wet(r, (wet[1] * w1 + wet[0] * w2) * 2.0, mix),
        )
    }

    fn fx_comp(&mut self, l: f32, r: f32, p: &FxParams) -> (f32, f32) {
        self.comp_core(l, r, p, l.abs().max(r.abs()))
    }

    /// Compressor whose level detector reads `det` (linear peak); the limiter mode reads its own input.
    #[inline(always)]
    fn comp_core(&mut self, l: f32, r: f32, p: &FxParams, det: f32) -> (f32, f32) {
        let sr = self.sample_rate;
        let (thr, ratio, att, rel, makeup) = (
            p.ext[X_CMP + 1],
            p.ext[X_CMP + 2],
            p.ext[X_CMP + 3],
            p.ext[X_CMP + 4],
            comp_makeup_db(p),
        );
        let mode = p.x2[X2_COMP_MODE].round().clamp(0.0, 2.0) as u8;
        if mode != self.comp_mode {
            self.comp_mode = mode;
            self.comp_env_db = -90.0;
            self.comp_dyn.clear();
            self.comp_lim.clear();
        }
        if mode == 2 {
            let mix = p.x2[X2_COMP_MIX];
            let drive = self.comp_lin[0].get(makeup, dynamics::from_db);
            let ceil = self.comp_lin[1].get(thr, dynamics::from_db);
            let (dry, wet) = self.comp_lim.process(l, r, drive, ceil, rel, sr);
            self.comp_gr_db = -20.0 * self.comp_lim.gain().max(1e-6).log10();
            return (dry_wet(dry[0], wet[0], mix), dry_wet(dry[1], wet[1], mix));
        }
        if mode == 1 {
            let c = dynamics::CompIn {
                thr,
                ratio,
                knee: p.x2[X2_COMP_KNEE],
                att_ms: att,
                rel_ms: rel,
            };
            self.comp_gr_db = self.comp_dyn.tick(det, &c, sr);
        } else {
            let level_db = 20.0 * det.max(1e-5).log10();
            let c = if level_db > self.comp_env_db {
                ms_to_coeff(att, sr)
            } else {
                ms_to_coeff(rel, sr)
            };
            self.comp_env_db = level_db + c * (self.comp_env_db - level_db);
            let over = (self.comp_env_db - thr).max(0.0);
            self.comp_gr_db = over * (1.0 - 1.0 / ratio.max(1.0));
        }
        let auto = if p.x2[X2_COMP_COMP] >= 0.5 {
            -thr * (1.0 - 1.0 / ratio.max(1.0)) * 0.5
        } else {
            0.0
        };
        let g = 10.0_f32.powf((makeup + auto - self.comp_gr_db) / 20.0);
        let mix = p.x2[X2_COMP_MIX];
        (dry_wet(l, l * g, mix), dry_wet(r, r * g, mix))
    }

    fn fx_eq(&mut self, l: f32, r: f32, p: &FxParams) -> (f32, f32) {
        let key: [f32; 11] = core::array::from_fn(|i| {
            if i < 7 {
                p.ext[X_EQ + 1 + i]
            } else {
                p.x2[X2_EQ + i - 7]
            }
        });
        if key != self.eq_key {
            self.eq_key = key;
            let sr = self.sample_rate;
            self.eq[0].design([0, 1, 3][(key[7] as usize).min(2)], key[1], key[8], key[0], sr);
            self.eq[1].design(1, key[3], key[4], key[2], sr);
            self.eq[2].design([2, 1, 4][(key[9] as usize).min(2)], key[6], key[10], key[5], sr);
        }
        let mut out = [l, r];
        for (ch, o) in out.iter_mut().enumerate() {
            for b in &mut self.eq {
                *o = b.tick(*o, ch);
            }
        }
        (out[0], out[1])
    }

    fn fx_shift(&mut self, l: f32, r: f32, p: &FxParams) -> (f32, f32) {
        let sr = self.sample_rate;
        let (hz, fb, mix) = (p.ext[X_SHF + 1], p.ext[X_SHF + 2], p.ext[X_SHF + 3]);
        self.shift_phase = (self.shift_phase + hz / sr).rem_euclid(1.0);
        let (sn, cs) = (TAU * self.shift_phase).sin_cos();
        let mut out = [l, r];
        for ch in 0..2 {
            let (i, q) = self.hilbert[ch].tick(out[ch]);
            let shifted = self.shift_fb[ch].tick(i, q, fb, sn, cs);
            out[ch] = dry_wet(out[ch], shifted, mix);
        }
        (out[0], out[1])
    }

    fn fx_filter(&mut self, l: f32, r: f32, p: &FxParams) -> (f32, f32) {
        let x = &p.x2[X2_FLT..X2_FLT + 7];
        let fp = SynthFilterParams {
            enabled: true,
            kind: SynthFilterType::from_u8(x[0] as u8),
            cutoff_hz: x[1],
            resonance: x[2],
            drive: x[3],
            fat: x[4],
            mix: x[6],
            keytrack: p.x2[X2_FLT_KEYTRK],
        };
        let note = if fp.keytrack > 0.0 { p.note } else { 48.0 };
        self.flt.process_sample(l, r, &fp, 0.0, 0.0, note, self.sample_rate)
    }

    fn fx_util(&mut self, l: f32, r: f32, p: &FxParams) -> (f32, f32) {
        let sr = self.sample_rate;
        let x = &p.x2[X2_UTL..X2_UTL + 9];
        let mut w = [if x[0] >= 0.5 { -l } else { l }, if x[1] >= 0.5 { -r } else { r }];
        if x[2] < 19_900.0 {
            let c = self.utl_co[0].get(x[2], |f| lp_coeff(f, sr));
            for ch in 0..2 {
                self.utl_lp[ch] = flush_denormal(self.utl_lp[ch] + c * (w[ch] - self.utl_lp[ch]));
                w[ch] = self.utl_lp[ch];
            }
        } else {
            self.utl_lp = w;
        }
        if x[3] > 20.5 {
            let c = self.utl_co[1].get(x[3], |f| lp_coeff(f, sr));
            for ch in 0..2 {
                self.utl_hp[ch] = flush_denormal(self.utl_hp[ch] + c * (w[ch] - self.utl_hp[ch]));
                w[ch] -= self.utl_hp[ch];
            }
        } else {
            self.utl_hp = [0.0; 2];
        }
        let mid = 0.5 * (w[0] + w[1]);
        let mut side = 0.5 * (w[0] - w[1]);
        if x[4] >= 0.5 {
            let c = self.utl_co[2].get(x[5], |f| lp_coeff(f, sr)).min(0.5);
            self.utl_side = flush_denormal(self.utl_side + c * (side - self.utl_side));
            side -= self.utl_side;
        }
        side *= x[6];
        let wl = (mid + side) * (1.0 - x[7]).min(1.0);
        let wr = (mid - side) * (1.0 + x[7]).min(1.0);
        (dry_wet(l, wl, x[8]), dry_wet(r, wr, x[8]))
    }
}

/// Slope at zero and antiderivative of the hard-edged shapers of `apply_distortion`.
fn shaper_slope_and_integral(x: f64, kind: DistType, drive: f64) -> (f64, f64) {
    match kind {
        DistType::HardClip => {
            let g = 1.0 + drive * 14.0;
            let a = x.abs();
            (
                0.85 * g,
                0.85 * if a * g <= 1.0 { 0.5 * g * x * x } else { a - 0.5 / g },
            )
        }
        DistType::LinFold => {
            let s = (1.0 + drive * 8.0) * 0.25;
            let u = (x * s + 0.25).rem_euclid(1.0);
            let t = if u <= 0.5 {
                2.0 * u * u - u
            } else {
                3.0 * u - 2.0 * u * u - 1.0
            };
            (0.85 * 4.0 * s, 0.85 * t / s)
        }
        _ => {
            let t = 0.35 / (1.0 + drive * 14.0);
            (0.0, 0.6 * (x.abs() - t).max(0.0))
        }
    }
}

/// `apply_distortion` of HardClip, LinFold or ZeroSquare with first-order antiderivative
/// anti-aliasing: the mean of the curve between the last input `prev` and `x`. The part above the
/// slope at zero goes through it, so a signal the curve leaves linear passes without the half-sample
/// delay; inputs closer than the difference can resolve take the curve at their midpoint.
#[inline(always)]
fn adaa_distortion(prev: &mut f64, x: f32, kind: DistType, drive: f32) -> f32 {
    let (x0, x1, d) = (*prev, x as f64, drive as f64);
    *prev = x1;
    let (c, f1) = shaper_slope_and_integral(x1, kind, d);
    let dx = x1 - x0;
    let rest = if dx.abs() > 1e-6 {
        let (_, f0) = shaper_slope_and_integral(x0, kind, d);
        (f1 - 0.5 * c * x1 * x1 - (f0 - 0.5 * c * x0 * x0)) / dx
    } else {
        let m = 0.5 * (x0 + x1);
        apply_distortion(m as f32, kind, drive) as f64 - c * m
    };
    (rest + c * x1) as f32
}

#[inline(always)]
fn apply_distortion(x: f32, kind: DistType, drive: f32) -> f32 {
    let gain = 1.0 + drive * 14.0;
    match kind {
        DistType::Tube => {
            let g = x * (1.0 + drive * 8.0) + 0.15 * drive;
            (g.tanh() - (0.15 * drive).tanh()) / (1.0 + drive * 1.4)
        }
        DistType::SoftClip => (x * gain).tanh() / (1.0 + drive * 1.2),
        DistType::HardClip => (x * gain).clamp(-1.0, 1.0) * 0.85,
        DistType::Diode => {
            let g = x * (1.0 + drive * 10.0);
            let shaped = if g >= 0.0 {
                (g * 1.2).tanh()
            } else {
                (g * 0.55).tanh() * 0.85
            };
            shaped / (1.0 + drive * 1.1)
        }
        DistType::Wavefold => (x * (1.0 + drive * 6.0) * (PI * 0.5)).sin() * 0.85,
        DistType::Bitcrush => {
            let levels = (32.0 - drive * 28.0).clamp(2.5, 32.0);
            ((x * levels).round() / levels).clamp(-1.0, 1.0)
        }
        DistType::LinFold => {
            let t = (x * (1.0 + drive * 8.0) * 0.25 + 0.25).rem_euclid(1.0);
            (1.0 - 4.0 * (t - 0.5).abs()) * 0.85
        }
        DistType::ZeroSquare => {
            let g = x * gain;
            if g.abs() > 0.35 {
                g.signum() * 0.6
            } else {
                0.0
            }
        }
        DistType::Downsample => x,
        DistType::Asym => {
            let g = x * (1.0 + drive * 10.0);
            let shaped = if g >= 0.0 {
                1.5 * g / (1.0 + g)
            } else {
                (g * 2.0).tanh() * 0.6
            };
            shaped / (1.0 + drive * 0.8)
        }
        DistType::Rectify => {
            let g = (x * (1.0 + drive * 6.0)).tanh();
            (g + (g.abs() - g) * (0.5 + 0.5 * drive)) * 0.8
        }
        DistType::SineShaper => (PI * (x * (1.0 + drive * 8.0)).tanh()).sin() * 0.85,
        DistType::Diode2 => {
            let g = x * (1.0 + drive * 12.0);
            let shaped = if g >= 0.0 {
                let s = g * 1.4;
                (s / (1.0 + s.abs())).min(0.88)
            } else {
                let s = g * 0.75;
                (s * 1.1).tanh() * 0.95
            };
            flush_denormal(shaped / (1.0 + drive * 0.9))
        }
        DistType::StompBox => {
            let g = x * (1.0 + drive * 16.0);
            let shaped = if g >= 0.0 {
                (g * 1.35).tanh().clamp(0.0, 0.78)
            } else {
                let a = -g;
                -((a / (1.0 + 0.65 * a)).min(0.95))
            };
            flush_denormal(shaped * 0.9 / (1.0 + drive * 0.85))
        }
        DistType::TapeSat => {
            let g = x * (1.0 + drive * 6.0);
            let t = g.tanh();
            let soft = g / (1.0 + 0.35 * g * g);
            flush_denormal((0.65 * t + 0.35 * soft) / (1.0 + drive * 0.6))
        }
        DistType::SoftSat => {
            let g = x * (1.0 + drive * 5.0);
            let shaped = g / (1.0 + g.abs() * 0.85 + 0.15 * g * g);
            flush_denormal(shaped * 1.15 / (1.0 + drive * 0.45))
        }
    }
}

#[inline(always)]
fn read_delay(buf: &[f32], write_idx: usize, delay_samples: f32) -> f32 {
    let len = buf.len();
    let pos = (write_idx as f32 - delay_samples).rem_euclid(len as f32);
    let i0 = pos as usize % len;
    let i1 = (i0 + 1) % len;
    let frac = pos - pos.floor();
    buf[i0] + (buf[i1] - buf[i0]) * frac
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    fn bare() -> FxParams {
        let mut p = FxParams::default();
        p.dist_enabled = false;
        p.hyper_enabled = false;
        p.ott_enabled = false;
        p.mono_below_hz = 20.0;
        p
    }

    /// Bright, wide, decaying test signal: a saw on the left, a detuned one on the right, plus a click.
    fn input(i: usize) -> (f32, f32) {
        let t = i as f32 / SR;
        let env = (-t * 3.0).exp();
        let l = (2.0 * (t * 110.0).fract() - 1.0) * 0.4 * env;
        let r = (2.0 * (t * 111.3).fract() - 1.0) * 0.4 * env;
        (l + if i == 0 { 0.8 } else { 0.0 }, r)
    }

    fn render(p: &FxParams, n: usize) -> Vec<(f32, f32)> {
        let mut rack = FxRack::new(SR);
        (0..n)
            .map(|i| {
                let (l, r) = input(i);
                let o = rack.process_sample(l, r, p, 0.0);
                assert!(o.0.is_finite() && o.1.is_finite());
                o
            })
            .collect()
    }

    fn diff(a: &[(f32, f32)], b: &[(f32, f32)]) -> f32 {
        a.iter()
            .zip(b)
            .map(|(x, y)| (x.0 - y.0).abs() + (x.1 - y.1).abs())
            .sum::<f32>()
            / a.len() as f32
    }

    fn sine_gain(p: &FxParams, hz: f32) -> f32 {
        sine_gain_at(p, hz, 0.25)
    }

    fn sine_gain_at(p: &FxParams, hz: f32, amp: f32) -> f32 {
        let mut rack = FxRack::new(SR);
        let mut peak = 0.0_f32;
        for i in 0..24_000 {
            let x = (TAU * hz * i as f32 / SR).sin() * amp;
            let (l, _) = rack.process_sample(x, x, p, 0.0);
            if i > 12_000 {
                peak = peak.max(l.abs());
            }
        }
        peak / amp
    }

    #[test]
    fn empty_rack_passes_audio_untouched() {
        let out = render(&bare(), 2000);
        for (i, o) in out.iter().enumerate() {
            assert_eq!(*o, input(i));
        }
    }

    #[test]
    fn bypass_removes_a_module_from_the_signal_path() {
        let mut p = bare();
        p.dist_enabled = true;
        p.dist_drive = 0.9;
        p.dist_mix = 1.0;
        let wet = render(&p, 4000);
        assert!(diff(&wet, &render(&bare(), 4000)) > 0.01);
        p.x2[X2_BYPASS + M_DIST as usize] = 1.0;
        assert_eq!(diff(&render(&p, 4000), &render(&bare(), 4000)), 0.0);
    }

    #[test]
    fn module_level_is_in_decibels() {
        let mut p = bare();
        p.set_x2(X2_IN_UTIL, 1.0);
        assert!((sine_gain(&p, 440.0) - 1.0).abs() < 0.01);
        p.set_x2(X2_LEVEL + M_UTIL as usize, -6.0);
        assert!((sine_gain(&p, 440.0) - 0.501).abs() < 0.01);
        p.set_x2(X2_LEVEL + M_UTIL as usize, 6.0);
        assert!((sine_gain(&p, 440.0) - 1.995).abs() < 0.02);
    }

    #[test]
    fn bus_rack_runs_in_parallel_and_needs_a_send() {
        let mut p = bare();
        p.set_ext(X_REV, 1.0);
        p.set_ext(X_REV + 4, 1.0);
        p.set_x2(X2_BUS + M_REVERB as usize, 1.0);
        let dry = render(&bare(), 12_000);
        assert_eq!(diff(&render(&p, 12_000), &dry), 0.0, "bus 1 without send is silent");
        p.set_x2(X2_BUS_SEND, 1.0);
        let with_bus = render(&p, 12_000);
        assert!(diff(&with_bus, &dry) > 0.005);
        p.set_x2(X2_BUS_LEVEL, -24.0);
        assert!(diff(&render(&p, 12_000), &dry) < diff(&with_bus, &dry) * 0.6);
        p.set_x2(X2_BUS_SEND, 0.0);
        p.set_x2(X2_BUS + M_REVERB as usize, 2.0);
        assert_eq!(diff(&render(&p, 12_000), &dry), 0.0, "bus 2 without send is silent");
        p.set_x2(X2_BUS_SEND + 2, 1.0);
        assert!(diff(&render(&p, 12_000), &dry) > 0.005);
    }

    #[test]
    fn order_covers_every_module() {
        let mut p = bare();
        p.set_x2(X2_ORDER, 3.0);
        p.set_x2(X2_ORDER + 1, 5.0);
        assert_eq!(&p.order[11..], &[3, 5, M_CONV]);
        p.set_x2(X2_ORDER + 2, 12.0);
        assert_eq!(p.order[13], 12);
        p.reset_x2();
        assert_eq!(p.order, DEFAULT_FX_ORDER);
    }

    #[test]
    fn eq_band_types_shelf_peak_and_pass() {
        let mut p = bare();
        p.set_ext(X_EQ, 1.0);
        p.set_ext(X_EQ + 2, 200.0);
        p.set_x2(X2_EQ, 2.0);
        assert!(sine_gain(&p, 50.0) < 0.12, "low band as high pass");
        assert!((sine_gain(&p, 2000.0) - 1.0).abs() < 0.05);
        p.set_x2(X2_EQ, 1.0);
        p.set_ext(X_EQ + 1, 12.0);
        p.set_x2(X2_EQ + 1, 4.0);
        assert!(sine_gain(&p, 200.0) > 3.5, "low band as peak");
        assert!(sine_gain(&p, 40.0) < 1.3);
        p.set_x2(X2_EQ, 0.0);
        assert!(sine_gain(&p, 40.0) > 3.0, "low band as shelf");
        p.set_ext(X_EQ + 1, 0.0);
        p.set_ext(X_EQ + 7, 2000.0);
        p.set_x2(X2_EQ + 2, 2.0);
        assert!(sine_gain(&p, 12_000.0) < 0.06, "high band as low pass");
    }

    fn echo_times(p: &FxParams, n: usize) -> (Vec<usize>, Vec<usize>) {
        let mut rack = FxRack::new(SR);
        let (mut tl, mut tr) = (Vec::new(), Vec::new());
        let (mut gl, mut gr) = (0usize, 0usize);
        for i in 0..n {
            let x = if i < 48 { 0.8 } else { 0.0 };
            let (l, r) = rack.process_sample(x, 0.0, p, 0.0);
            if i > 200 && l.abs() > 0.02 && i > gl {
                tl.push(i);
                gl = i + 2000;
            }
            if i > 200 && r.abs() > 0.02 && i > gr {
                tr.push(i);
                gr = i + 2000;
            }
        }
        (tl, tr)
    }

    fn delay_params() -> FxParams {
        let mut p = bare();
        p.delay_enabled = true;
        p.delay_time_ms = 100.0;
        p.delay_feedback = 0.7;
        p.delay_mix = 0.5;
        p.set_x2(X2_DLY + 3, 1.0);
        p.set_x2(X2_DLY + 8, 2000.0);
        p.set_x2(X2_DLY + 9, 1.0);
        p
    }

    #[test]
    fn delay_modes_normal_ping_pong_and_tap() {
        let mut p = delay_params();
        p.set_x2(X2_DLY, 0.0);
        let (l, r) = echo_times(&p, 30_000);
        assert!(
            l.len() >= 3 && r.is_empty(),
            "normal keeps a left signal on the left: {l:?} {r:?}"
        );
        assert!(
            (l[0] as i32 - 4800).abs() < 80 && (l[1] as i32 - 9600).abs() < 120,
            "{l:?}"
        );
        p.set_x2(X2_DLY, 1.0);
        let (l, r) = echo_times(&p, 30_000);
        assert!(
            (l[0] as i32 - 4800).abs() < 80 && (r[0] as i32 - 9600).abs() < 120,
            "ping-pong bounces: {l:?} {r:?}"
        );
        p.set_x2(X2_DLY, 2.0);
        let (l, r) = echo_times(&p, 30_000);
        assert_eq!(l, r, "tap > delay is mono");
        assert!(l.len() >= 3);
    }

    #[test]
    fn delay_filter_width_moves_the_filter_at_any_frequency() {
        let mut p = delay_params();
        p.set_x2(X2_DLY + 8, 12_000.0);
        let mut rack = FxRack::new(SR);
        p.set_x2(X2_DLY + 9, 0.0);
        rack.fx_delay(0.0, 0.0, &p);
        p.set_x2(X2_DLY + 9, 1.0);
        rack.fx_delay(0.0, 0.0, &p);
        let mut fresh = FxRack::new(SR);
        fresh.fx_delay(0.0, 0.0, &p);
        assert_eq!(rack.del_co[0].val, fresh.del_co[0].val, "high pass follows WIDTH");
        assert_eq!(rack.del_co[1].val, fresh.del_co[1].val, "low pass follows WIDTH");
    }

    #[test]
    fn delay_time_change_crossfades_without_racing_the_read_head() {
        for sr in [48_000.0_f32, 96_000.0] {
            let mut p = delay_params();
            p.set_x2(X2_DLY, 0.0);
            p.delay_feedback = 0.0;
            p.delay_mix = 1.0;
            let mut rack = FxRack::new(sr);
            let (mut steady, mut moving, mut prev) = (0.0_f32, 0.0_f32, 0.0_f32);
            for i in 0..(1.6 * sr) as usize {
                let t = i as f32 / sr;
                if t >= 1.0 {
                    p.delay_time_ms = 400.0;
                }
                let x = 0.5 * (TAU * 440.0 * t).sin();
                let (l, _) = rack.process_sample(x, x, &p, 0.0);
                let step = (l - prev).abs();
                prev = l;
                if t > 0.5 && t < 1.0 {
                    steady = steady.max(step);
                } else if t >= 1.0 {
                    moving = moving.max(step);
                }
            }
            assert!(
                moving < steady * 1.6,
                "{sr} Hz: step {moving} while the time moves, {steady} steady"
            );
        }
    }

    #[test]
    fn room_pre_delay_change_crossfades_its_taps() {
        let mut rack = FxRack::new(SR);
        let (mut steady, mut moving, mut prev) = (0.0_f32, 0.0_f32, 0.0_f32);
        for i in 0..(2.0 * SR) as usize {
            let t = i as f32 / SR;
            let pre = if t < 1.0 { 100.0 } else { 237.0 };
            let x = 0.5 * (TAU * 100.0 * t).sin();
            let w = rack.reverb_room(x, x, 0.5, 0.5, pre)[0];
            let step = (w - prev).abs();
            prev = w;
            if t > 0.5 && t < 1.0 {
                steady = steady.max(step);
            } else if t >= 1.0 {
                moving = moving.max(step);
            }
        }
        assert!(
            moving < steady * 1.6,
            "step {moving} after the pre-delay moved, {steady} steady"
        );
    }

    #[test]
    fn delay_time_follows_tempo_scalar_and_link() {
        let mut p = delay_params();
        p.set_x2(X2_DLY, 0.0);
        p.set_x2(X2_DLY + 5, 1.0);
        p.set_x2(X2_DLY + 6, 5.0);
        p.bpm = 150.0;
        let (l, _) = echo_times(&p, 30_000);
        assert!((l[0] as i32 - 4800).abs() < 80, "1/16 at 150 bpm is 100 ms: {l:?}");
        p.set_x2(X2_DLY + 2, 1.5);
        let (l, _) = echo_times(&p, 30_000);
        assert!((l[0] as i32 - 7200).abs() < 100, "dotted: {l:?}");
        let mut p = delay_params();
        p.set_x2(X2_DLY, 0.0);
        p.set_x2(X2_DLY + 1, 0.0);
        p.set_x2(X2_DLY + 4, 200.0);
        let mut rack = FxRack::new(SR);
        let mut first_r = 0;
        for i in 0..20_000 {
            let x = if i < 48 { 0.8 } else { 0.0 };
            let (_, r) = rack.process_sample(0.0, x, &p, 0.0);
            if first_r == 0 && i > 200 && r.abs() > 0.02 {
                first_r = i;
            }
        }
        assert!((first_r as i32 - 9600).abs() < 120, "unlinked right time {first_r}");
    }

    #[test]
    fn utility_width_polarity_and_pan() {
        let mut p = bare();
        p.set_x2(X2_IN_UTIL, 1.0);
        p.set_x2(X2_UTL + 6, 0.0);
        assert!(
            render(&p, 3000).iter().all(|o| (o.0 - o.1).abs() < 1e-6),
            "width 0 is mono"
        );
        p.set_x2(X2_UTL + 6, 1.0);
        p.set_x2(X2_UTL, 1.0);
        let out = render(&p, 100);
        assert!((out[50].0 + input(50).0).abs() < 1e-6 && (out[50].1 - input(50).1).abs() < 1e-6);
        p.set_x2(X2_UTL, 0.0);
        p.set_x2(X2_UTL + 7, 1.0);
        assert!(render(&p, 3000).iter().all(|o| o.0 == 0.0), "pan right mutes the left");
        p.set_x2(X2_UTL + 7, 0.0);
        p.set_x2(X2_UTL + 3, 1000.0);
        assert!(sine_gain(&p, 60.0) < 0.1);
        p.set_x2(X2_UTL + 3, 20.0);
        p.set_x2(X2_UTL + 2, 400.0);
        assert!(sine_gain(&p, 8000.0) < 0.1);
    }

    #[test]
    fn filter_module_is_a_master_low_pass() {
        let mut p = bare();
        p.set_x2(X2_IN_FILTER, 1.0);
        p.set_x2(X2_FLT + 1, 300.0);
        assert!(sine_gain(&p, 6000.0) < 0.05);
        assert!(sine_gain(&p, 80.0) > 0.5);
        p.set_x2(X2_FLT + 6, 0.0);
        assert!((sine_gain(&p, 6000.0) - 1.0).abs() < 0.01, "mix 0 is dry");
    }

    #[test]
    fn distortion_filter_pre_and_post() {
        let mut p = bare();
        p.dist_enabled = true;
        p.dist_mix = 1.0;
        p.dist_drive = 0.0;
        p.dist_type = DistType::HardClip;
        p.dist_split_hz = 20.0;
        p.set_x2(X2_DIST + 2, 300.0);
        p.set_x2(X2_DIST + 3, 0.7);
        let open = sine_gain(&p, 5000.0);
        p.set_x2(X2_DIST, 2.0);
        assert!(sine_gain(&p, 5000.0) < open * 0.05, "low pass after the shaper");
        p.set_x2(X2_DIST + 1, 1.0);
        assert!(sine_gain(&p, 5000.0) > open * 0.8, "morphed to high pass");
        assert!(sine_gain(&p, 30.0) < 0.1);
        p.set_x2(X2_DIST, 1.0);
        assert!(sine_gain(&p, 30.0) < 0.1, "pre filter");
    }

    #[test]
    fn every_distortion_type_shapes_differently() {
        let mut outs = Vec::new();
        for t in 0..12u8 {
            let mut p = bare();
            p.dist_enabled = true;
            p.dist_mix = 1.0;
            p.dist_drive = 0.7;
            p.dist_type = DistType::from_u8(t);
            outs.push(render(&p, 6000));
        }
        let dry = render(&bare(), 6000);
        for a in 0..outs.len() {
            assert!(diff(&outs[a], &dry) > 0.003, "type {a} does nothing");
            for b in a + 1..outs.len() {
                assert!(diff(&outs[a], &outs[b]) > 0.002, "types {a} and {b} sound the same");
            }
        }
    }

    #[test]
    fn compressor_reports_gain_reduction_and_mix_blends() {
        let mut p = bare();
        p.set_ext(X_CMP, 1.0);
        p.set_ext(X_CMP + 1, -30.0);
        p.set_ext(X_CMP + 2, 8.0);
        assert!(sine_gain(&p, 200.0) < 0.4);
        let mut rack = FxRack::new(SR);
        for i in 0..12_000 {
            let x = (TAU * 200.0 * i as f32 / SR).sin() * 0.25;
            rack.process_sample(x, x, &p, 0.0);
        }
        assert!(rack.meters().0 > 6.0);
        p.set_x2(X2_COMP_MIX, 0.0);
        assert!((sine_gain(&p, 200.0) - 1.0).abs() < 0.01);
    }

    #[test]
    fn every_reference2_rack_control_changes_the_sound() {
        let on_dist = |p: &mut FxParams| {
            p.dist_enabled = true;
            p.dist_mix = 1.0;
            p.set_x2(X2_DIST, 2.0);
        };
        let on_hyper = |p: &mut FxParams| {
            p.hyper_enabled = true;
            p.hyper_mix = 0.8;
        };
        let on_ott = |p: &mut FxParams| p.ott_enabled = true;
        let on_delay = |p: &mut FxParams| {
            p.delay_enabled = true;
            p.delay_time_ms = 60.0;
            p.delay_mix = 0.5;
        };
        let on_delay_sync = |p: &mut FxParams| {
            p.delay_enabled = true;
            p.delay_mix = 0.5;
            p.set_x2(X2_DLY + 5, 1.0);
            p.set_x2(X2_DLY + 1, 0.0);
        };
        let on_delay_free = |p: &mut FxParams| {
            p.delay_enabled = true;
            p.delay_time_ms = 60.0;
            p.delay_mix = 0.5;
            p.set_x2(X2_DLY + 1, 0.0);
        };
        let on_cho = |p: &mut FxParams| p.set_ext(X_CHO, 1.0);
        let on_cho_fb = |p: &mut FxParams| {
            p.set_ext(X_CHO, 1.0);
            p.set_x2(X2_CHO + 2, 0.6);
        };
        let on_fla = |p: &mut FxParams| p.set_ext(X_FLA, 1.0);
        let on_pha = |p: &mut FxParams| p.set_ext(X_PHA, 1.0);
        let on_rev = |p: &mut FxParams| {
            p.set_ext(X_REV, 1.0);
            p.set_ext(X_REV + 4, 0.6);
        };
        let on_eq = |p: &mut FxParams| {
            p.set_ext(X_EQ, 1.0);
            p.set_ext(X_EQ + 1, 9.0);
            p.set_ext(X_EQ + 6, 9.0);
        };
        let on_flt = |p: &mut FxParams| p.set_x2(X2_IN_FILTER, 1.0);
        let on_utl = |p: &mut FxParams| p.set_x2(X2_IN_UTIL, 1.0);
        let on_utl_mono = |p: &mut FxParams| {
            p.set_x2(X2_IN_UTIL, 1.0);
            p.set_x2(X2_UTL + 4, 1.0);
        };
        let on_cmp = |p: &mut FxParams| {
            p.set_ext(X_CMP, 1.0);
            p.set_ext(X_CMP + 1, -40.0);
        };
        let cases: Vec<(usize, f32, &dyn Fn(&mut FxParams))> = vec![
            (X2_LEVEL + M_DIST as usize, -9.0, &on_dist),
            (X2_DIST, 1.0, &on_dist),
            (X2_DIST + 1, 0.8, &on_dist),
            (X2_DIST + 2, 3000.0, &on_dist),
            (X2_DIST + 3, 9.0, &on_dist),
            (X2_HYP, 1.0, &on_hyper),
            (X2_HYP + 1, 7.0, &on_hyper),
            (X2_HYP + 1, 0.0, &on_hyper),
            (X2_OTT, 600.0, &on_ott),
            (X2_OTT + 1, 6000.0, &on_ott),
            (X2_OTT + 2, -12.0, &on_ott),
            (X2_OTT + 3, 12.0, &on_ott),
            (X2_OTT + 4, 12.0, &on_ott),
            (X2_DLY, 0.0, &on_delay),
            (X2_DLY, 2.0, &on_delay),
            (X2_DLY + 1, 0.0, &on_delay),
            (X2_DLY + 2, 1.5, &on_delay),
            (X2_DLY + 3, 1.333, &on_delay),
            (X2_DLY + 4, 40.0, &on_delay_free),
            (X2_DLY + 5, 1.0, &on_delay),
            (X2_DLY + 6, 0.0, &on_delay_sync),
            (X2_DLY + 7, 0.0, &on_delay_sync),
            (X2_DLY + 8, 4000.0, &on_delay),
            (X2_DLY + 9, 1.0, &on_delay),
            (X2_CHO, 3.0, &on_cho),
            (X2_CHO + 1, 28.0, &on_cho),
            (X2_CHO + 2, 0.9, &on_cho),
            (X2_CHO + 3, 500.0, &on_cho_fb),
            (X2_FLA_PHASE, 0.5, &on_fla),
            (X2_PHA, 12.0, &on_pha),
            (X2_PHA + 1, 900.0, &on_pha),
            (X2_PHA + 2, 0.5, &on_pha),
            (X2_REV, 0.8, &on_rev),
            (X2_REV + 1, 0.8, &on_rev),
            (X2_REV + 2, 80.0, &on_rev),
            (X2_EQ, 1.0, &on_eq),
            (X2_EQ, 2.0, &on_eq),
            (X2_EQ + 1, 4.0, &on_eq),
            (X2_EQ + 2, 1.0, &on_eq),
            (X2_EQ + 2, 2.0, &on_eq),
            (X2_EQ + 3, 4.0, &on_eq),
            (X2_FLT, 4.0, &on_flt),
            (X2_FLT + 1, 200.0, &on_flt),
            (X2_FLT + 2, 0.9, &on_flt),
            (X2_FLT + 3, 1.0, &on_flt),
            (X2_FLT + 4, 1.0, &on_flt),
            (X2_FLT + 6, 0.3, &on_flt),
            (X2_UTL, 1.0, &on_utl),
            (X2_UTL + 1, 1.0, &on_utl),
            (X2_UTL + 2, 500.0, &on_utl),
            (X2_UTL + 3, 800.0, &on_utl),
            (X2_UTL + 4, 1.0, &on_utl),
            (X2_UTL + 5, 500.0, &on_utl_mono),
            (X2_UTL + 6, 2.0, &on_utl),
            (X2_UTL + 7, -0.7, &on_utl),
            (X2_COMP_MIX, 0.3, &on_cmp),
        ];
        for (idx, val, setup) in cases {
            let mut p = bare();
            setup(&mut p);
            let base = render(&p, 14_000);
            p.set_x2(idx, val);
            assert_eq!(p.x2[idx], val, "param {} rejects {val}", 2000 + idx);
            let d = diff(&render(&p, 14_000), &base);
            assert!(d > 1e-4, "param {} = {val} is inaudible (diff {d})", 2000 + idx);
        }
    }

    #[test]
    fn hyper_retrig_restarts_the_voices() {
        let mut eng = crate::BassSynthEngine::new(SR);
        eng.set_param(2078, 1.0);
        eng.set_param(275, 1.0);
        eng.set_param(276, 0.5);
        let mut buf = (vec![0.0; 4096], vec![0.0; 4096]);
        eng.note_on(40, 1.0);
        eng.process_block(&mut buf.0, &mut buf.1);
        assert!(eng.fx.chorus_phase != 0.75);
        eng.note_on(43, 1.0);
        assert_eq!(eng.fx.chorus_phase, 0.75);
    }

    #[test]
    fn sample_rate_change_rebuilds_the_delay_buffers() {
        let mut p = delay_params();
        p.delay_time_ms = 900.0;
        p.set_x2(X2_DLY + 2, 2.0);
        let mut rack = FxRack::new(44_100.0);
        rack.set_sample_rate(192_000.0);
        let mut first = None;
        for i in 0..400_000usize {
            let x = if i < 48 { 0.8 } else { 0.0 };
            let (l, _) = rack.process_sample(x, 0.0, &p, 0.0);
            assert!(l.is_finite());
            if i > 200 && l.abs() > 0.02 && first.is_none() {
                first = Some(i);
            }
        }
        let want = (1.8 * 192_000.0) as usize;
        assert!(first.is_some_and(|i| i.abs_diff(want) < 200), "{first:?}");
    }

    /// The room reverb as it stood before the plate and hall types were added, kept as the reference
    /// the room type must match bit for bit.
    #[allow(clippy::too_many_arguments)]
    fn frozen_room(
        input: &[(f32, f32)],
        size: f32,
        damp: f32,
        width: f32,
        mix: f32,
        lo_cut: f32,
        hi_cut: f32,
        pre_ms: f32,
    ) -> Vec<(f32, f32)> {
        let sr = SR;
        let scale = sr / 44_100.0;
        let bufs = |tuning: &[usize], spread: usize| -> Vec<Vec<f32>> {
            tuning
                .iter()
                .map(|&n| vec![0.0f32; (((n + spread) as f32 * scale) as usize).max(8)])
                .collect()
        };
        let mut comb = [bufs(&COMB_TUNING, 0), bufs(&COMB_TUNING, REV_STEREO_SPREAD)];
        let mut comb_idx = [[0usize; 6]; 2];
        let mut store = [[0.0f32; 6]; 2];
        let mut ap = [bufs(&AP_TUNING, 0), bufs(&AP_TUNING, REV_STEREO_SPREAD)];
        let mut ap_idx = [[0usize; 3]; 2];
        let mut pre = vec![0.0f32; (sr * REV_PRE_MAX_S) as usize + 8];
        let mut pre_idx = 0usize;
        let (mut hp, mut lp) = ([0.0f32; 2], [0.0f32; 2]);
        let feedback = 0.7 + size * 0.28;
        let damp = damp * 0.6;
        let c_lo = lp_coeff(20.0 * 2.0_f32.powf(lo_cut * 6.64), sr);
        let c_hi = lp_coeff(20_000.0 * 2.0_f32.powf(-hi_cut * 6.64), sr);
        let mut out = Vec::with_capacity(input.len());
        for &(l, r) in input {
            let mut x = (l + r) * 0.03;
            let n = pre.len();
            pre[pre_idx] = x;
            if pre_ms > 0.5 {
                let d = (pre_ms * 0.001 * sr).min((n - 4) as f32);
                let pos = (pre_idx as f32 - d).rem_euclid(n as f32);
                let i0 = pos as usize % n;
                let i1 = (i0 + 1) % n;
                let frac = pos - pos.floor();
                x = pre[i0] + (pre[i1] - pre[i0]) * frac;
            }
            pre_idx = (pre_idx + 1) % n;
            let mut wet = [0.0f32; 2];
            for ch in 0..2 {
                let mut acc = 0.0f32;
                for k in 0..6 {
                    let buf = &mut comb[ch][k];
                    let i = comb_idx[ch][k];
                    let o = buf[i];
                    store[ch][k] = flush_denormal(o * (1.0 - damp) + store[ch][k] * damp);
                    buf[i] = x + store[ch][k] * feedback;
                    comb_idx[ch][k] = (i + 1) % buf.len();
                    acc += o;
                }
                for k in 0..3 {
                    let buf = &mut ap[ch][k];
                    let i = ap_idx[ch][k];
                    let b = buf[i];
                    buf[i] = flush_denormal(acc + b * 0.5);
                    ap_idx[ch][k] = (i + 1) % buf.len();
                    acc = b - acc;
                }
                if lo_cut > 0.001 {
                    hp[ch] = flush_denormal(hp[ch] + c_lo * (acc - hp[ch]));
                    acc -= hp[ch];
                } else {
                    hp[ch] = 0.0;
                }
                if hi_cut > 0.001 {
                    lp[ch] = flush_denormal(lp[ch] + c_hi * (acc - lp[ch]));
                    acc = lp[ch];
                } else {
                    lp[ch] = acc;
                }
                wet[ch] = acc;
            }
            let w1 = 0.5 + width * 0.5;
            let w2 = 0.5 - width * 0.5;
            out.push((
                l + ((wet[0] * w1 + wet[1] * w2) * 2.0 - l) * mix,
                r + ((wet[1] * w1 + wet[0] * w2) * 2.0 - r) * mix,
            ));
        }
        out
    }

    fn reverb_params(kind: f32) -> FxParams {
        let mut p = bare();
        p.set_ext(X_REV, 1.0);
        p.set_x2(X2_REV_TYPE, kind);
        p
    }

    #[test]
    fn room_reverb_is_bit_identical_to_the_frozen_original() {
        let n = 30_000;
        let dry: Vec<(f32, f32)> = (0..n).map(input).collect();
        for (size, damp, width, mix, lo, hi, pre) in [
            (0.5, 0.4, 1.0, 0.2, 0.0, 0.0, 0.0),
            (0.9, 0.1, 0.3, 0.7, 0.3, 0.4, 37.5),
            (0.0, 1.0, 0.0, 1.0, 0.0, 0.6, 250.0),
        ] {
            let mut p = reverb_params(0.0);
            p.set_ext(X_REV + 1, size);
            p.set_ext(X_REV + 2, damp);
            p.set_ext(X_REV + 3, width);
            p.set_ext(X_REV + 4, mix);
            p.set_x2(X2_REV, lo);
            p.set_x2(X2_REV + 1, hi);
            p.set_x2(X2_REV + 2, pre);
            // The decay control belongs to the other types and must not reach the room.
            p.set_x2(X2_REV_DECAY, 9.0);
            let got = render(&p, n);
            let want = frozen_room(&dry, size, damp, width, mix, lo, hi, pre);
            for i in 0..n {
                assert_eq!(
                    (got[i].0.to_bits(), got[i].1.to_bits()),
                    (want[i].0.to_bits(), want[i].1.to_bits()),
                    "sample {i} at size {size}"
                );
            }
        }
        assert_eq!(FxParams::default().x2[X2_REV_TYPE], 0.0);
    }

    #[test]
    fn reverb_types_sound_different_and_obey_the_shared_controls() {
        let n = 48_000;
        let outs: Vec<Vec<(f32, f32)>> = (0..3)
            .map(|k| {
                let mut p = reverb_params(k as f32);
                p.set_ext(X_REV + 4, 0.5);
                render(&p, n)
            })
            .collect();
        assert!(diff(&outs[0], &outs[1]) > 1e-3);
        assert!(diff(&outs[0], &outs[2]) > 1e-3);
        assert!(diff(&outs[1], &outs[2]) > 1e-3);
        for k in 1..3 {
            let base = {
                let mut p = reverb_params(k as f32);
                p.set_ext(X_REV + 4, 1.0);
                p
            };
            let a = render(&base, n);
            // Fully wet: nothing of the click at sample 0 arrives before the first reflection.
            assert!(a[0].0.abs() < 1e-3 && a[0].1.abs() < 1e-3, "type {k}: {:?}", a[0]);
            for (idx, v) in [
                (X2_REV_DECAY, 8.0),
                (X2_REV, 0.5),
                (X2_REV + 1, 0.5),
                (X2_REV + 2, 80.0),
            ] {
                let mut p = base;
                p.set_x2(idx, v);
                assert!(diff(&a, &render(&p, n)) > 1e-4, "type {k}: x2 {idx} is dead");
            }
            for (idx, v) in [(X_REV + 1, 0.9), (X_REV + 2, 0.95), (X_REV + 3, 0.0)] {
                let mut p = base;
                p.set_ext(idx, v);
                assert!(diff(&a, &render(&p, n)) > 1e-4, "type {k}: ext {idx} is dead");
            }
            let mut mono = base;
            mono.set_ext(X_REV + 3, 0.0);
            let m = render(&mono, n);
            assert!(
                m.iter().all(|&(l, r)| (l - r).abs() < 1e-6),
                "type {k}: width 0 is not mono"
            );
        }
        let mut p = FxParams::default();
        assert!(p.set_id(2113, 7.0) && p.get_id(2113) == Some(2.0));
        assert!(p.set_id(2114, 0.0) && p.get_id(2114) == Some(reverb::DECAY_MIN_S));
    }

    /// Power below 16 kHz that is not a harmonic of a 0.8 sine on bin 107 of 4096, and power at DC,
    /// both in dB relative to the whole spectrum, measured on the twelfth window through `shape`.
    fn alias_and_dc_db(mut shape: impl FnMut(f32) -> f32) -> (f32, f32) {
        const N: usize = 4096;
        const BIN: usize = 107;
        let mut re = vec![0.0f32; N];
        let mut im = vec![0.0f32; N];
        for i in 0..N * 12 {
            let x = 0.8 * (TAU * (BIN * i % N) as f32 / N as f32).sin();
            let y = shape(x);
            if i >= N * 11 {
                let k = i - N * 11;
                re[k] = y * (0.5 - 0.5 * (TAU * k as f32 / N as f32).cos());
            }
        }
        crate::math::fft_in_place(&mut re, &mut im, false);
        let pw: Vec<f64> = (0..=N / 2)
            .map(|k| (re[k] as f64).powi(2) + (im[k] as f64).powi(2))
            .collect();
        let total: f64 = pw.iter().sum();
        let harmonic = |k: usize| k < 4 || (1..20).any(|m| k.abs_diff(BIN * m) <= 3);
        let top = (16_000.0 / SR * N as f32) as usize;
        let alias: f64 = (0..top).filter(|&k| !harmonic(k)).map(|k| pw[k]).sum();
        let dc: f64 = pw[..4].iter().sum();
        let db = |v: f64| 10.0 * (v / total).max(1e-20).log10() as f32;
        (db(alias), db(dc))
    }

    fn dist_rack(kind: DistType, drive: f32) -> impl FnMut(f32) -> f32 {
        let mut p = bare();
        p.dist_enabled = true;
        p.dist_mix = 1.0;
        p.dist_drive = drive;
        p.dist_type = kind;
        p.dist_split_hz = 20.0;
        let mut rack = FxRack::new(SR);
        move |x| rack.process_sample(x, x, &p, 0.0).0
    }

    #[test]
    fn driven_shapers_alias_far_less_than_the_bare_curve() {
        let (bare_hard, _) = alias_and_dc_db(|x| apply_distortion(x, DistType::HardClip, 0.8));
        let (hard, _) = alias_and_dc_db(dist_rack(DistType::HardClip, 0.8));
        assert!(bare_hard > -45.0, "bare hard clip aliases at {bare_hard:.1} dB");
        assert!(hard < -55.0, "hard clip aliases at {hard:.1} dB");
        assert!(hard < bare_hard - 18.0, "{hard:.1} dB against {bare_hard:.1} dB");
        let (soft, _) = alias_and_dc_db(dist_rack(DistType::SoftClip, 0.8));
        assert!(soft < -80.0, "soft clip aliases at {soft:.1} dB");
        let (asym, _) = alias_and_dc_db(dist_rack(DistType::Asym, 0.8));
        assert!(asym < -65.0, "asym aliases at {asym:.1} dB");
    }

    #[test]
    fn hard_edged_shapers_are_anti_aliased_inside_the_oversampler() {
        for (kind, most) in [
            (DistType::HardClip, -75.0),
            (DistType::LinFold, -70.0),
            (DistType::ZeroSquare, -55.0),
        ] {
            let (alias, _) = alias_and_dc_db(dist_rack(kind, 0.8));
            assert!(alias < most, "{kind:?} aliases at {alias:.1} dB");
        }
    }

    #[test]
    fn asymmetric_shapers_leave_no_dc() {
        for kind in [
            DistType::Tube,
            DistType::Diode,
            DistType::Asym,
            DistType::Rectify,
            DistType::Diode2,
            DistType::StompBox,
        ] {
            let (_, dc) = alias_and_dc_db(dist_rack(kind, 0.8));
            assert!(dc < -50.0, "{kind:?}: DC at {dc:.1} dB");
        }
        let (_, bare_dc) = alias_and_dc_db(|x| apply_distortion(x, DistType::Asym, 0.8));
        assert!(bare_dc > -20.0, "the bare asym curve has DC at {bare_dc:.1} dB");
    }

    #[test]
    fn new_distortion_modes_are_finite_distinct_and_bounded() {
        let modes = [
            DistType::Diode2,
            DistType::StompBox,
            DistType::TapeSat,
            DistType::SoftSat,
        ];
        for (idx, &kind) in modes.iter().enumerate() {
            assert_eq!(DistType::from_u8(12 + idx as u8), kind);
            assert_eq!(DistType::from_index(12 + idx), kind);
            let mut rack = FxRack::new(SR);
            let mut p = bare();
            p.dist_enabled = true;
            p.dist_type = kind;
            p.dist_drive = 0.75;
            p.dist_mix = 1.0;
            let mut energy = 0.0_f32;
            for i in 0..512 {
                let s = 0.6 * (TAU * 220.0 * i as f32 / SR).sin();
                let (l, r) = rack.process_sample(s, s, &p, 0.0);
                assert!(l.is_finite() && r.is_finite());
                assert!(l.abs() <= 1.5 && r.abs() <= 1.5);
                energy += l * l;
            }
            assert!(energy > 0.1, "{kind:?} produced silence");
        }
        // TapeSat and SoftSat are odd-symmetric; Diode2 and StompBox are asymmetric
        for &odd in &[DistType::TapeSat, DistType::SoftSat] {
            let pos = apply_distortion(0.6, odd, 0.7);
            let neg = apply_distortion(-0.6, odd, 0.7);
            assert!((pos + neg).abs() < 1e-5, "{odd:?} should be odd-symmetric");
        }
        for &asym in &[DistType::Diode2, DistType::StompBox] {
            let pos = apply_distortion(0.6, asym, 0.7);
            let neg = apply_distortion(-0.6, asym, 0.7);
            assert!((pos + neg).abs() > 1e-3, "{asym:?} should be asymmetric");
        }
    }

    #[test]
    fn distortion_keeps_dry_sub_and_wet_time_aligned() {
        let lag = oversample::LATENCY;
        let mut p = bare();
        p.dist_enabled = true;
        p.dist_type = DistType::Downsample;
        p.dist_drive = 0.0;
        p.dist_split_hz = 200.0;
        for mix in [0.0, 0.5, 1.0] {
            p.dist_mix = mix;
            let out = render(&p, 4000);
            for i in lag..4000 {
                let want = input(i - lag);
                assert!(
                    (out[i].0 - want.0).abs() < 1e-5 && (out[i].1 - want.1).abs() < 1e-5,
                    "mix {mix} sample {i}"
                );
            }
        }
        p.dist_type = DistType::HardClip;
        p.dist_mix = 0.5;
        p.dist_split_hz = 20.0;
        let mut rack = FxRack::new(SR);
        let sine = |k: f32| 0.5 * (TAU * 1000.0 * k / SR).sin();
        for i in 0..4000 {
            let (l, _) = rack.process_sample(sine(i as f32), sine(i as f32), &p, 0.0);
            if i > 200 {
                let want = 0.925 * sine((i - lag) as f32);
                assert!((l - want).abs() < 1e-3, "sample {i}: {l} against {want}");
            }
        }
    }

    #[test]
    fn rack_params_survive_a_patch_round_trip_and_old_patches_reset_them() {
        let mut eng = crate::BassSynthEngine::new(SR);
        eng.set_param(2000, 1.0);
        eng.set_param(2016 + 7, -4.5);
        eng.set_param(2032 + 7, 2.0);
        eng.set_param(2048, 3.0);
        eng.set_param(2072, 1234.0);
        eng.set_param(271, 9.0);
        let text = eng.export_patch();
        let mut other = crate::BassSynthEngine::new(SR);
        assert!(other.import_patch(&text));
        for id in [2000, 2023, 2039, 2048, 2072, 271] {
            assert_eq!(other.get_param(id), eng.get_param(id), "id {id}");
        }
        assert_eq!(other.get_param(271), 9.0);
        assert_eq!(other.params.fx_params.order[11], 3);
        let is_rack = |l: &&str| {
            l.split_once('=')
                .and_then(|(k, _)| k.parse::<u32>().ok())
                .is_some_and(|n| (2000..2200).contains(&n))
        };
        let old: String = text.lines().filter(|l| !is_rack(l)).collect::<Vec<_>>().join("\n");
        assert!(!old.contains("\n2072="));
        assert!(other.import_patch(&old));
        assert_eq!(other.get_param(2072), 425.0);
        assert_eq!(other.get_param(2000), 0.0);
        assert_eq!(other.params.fx_params.order[11], 11);
        other.set_param(2199, 5.0);
        assert_eq!(other.get_param(2199), 1.0);
    }

    fn comp_params(mode: f32) -> FxParams {
        let mut p = bare();
        p.set_ext(X_CMP, 1.0);
        p.set_ext(X_CMP + 1, -30.0);
        p.set_ext(X_CMP + 2, 4.0);
        p.set_ext(X_CMP + 3, 1.0);
        p.set_ext(X_CMP + 4, 1000.0);
        p.set_x2(X2_COMP_KNEE, 0.0);
        p.set_x2(X2_COMP_MODE, mode);
        p
    }

    #[test]
    fn modern_compressor_follows_its_static_curve_in_the_rack() {
        let p = comp_params(1.0);
        let over = 20.0 * 0.25_f32.log10() + 30.0;
        let want = 10.0_f32.powf(-over * 0.75 / 20.0);
        let g = sine_gain(&p, 200.0);
        assert!((g - want).abs() / want < 0.02, "{g} against {want}");
        let mut rack = FxRack::new(SR);
        for i in 0..24_000 {
            let x = (TAU * 200.0 * i as f32 / SR).sin() * 0.25;
            rack.process_sample(x, x, &p, 0.0);
        }
        assert!((rack.meters().0 - over * 0.75).abs() < 0.2, "{}", rack.meters().0);
    }

    #[test]
    fn limiter_mode_drives_into_the_threshold_as_a_ceiling() {
        let mut p = comp_params(2.0);
        p.set_ext(X_CMP + 1, -6.0);
        p.set_ext(X_CMP + 5, 12.0);
        let ceil = 10.0_f32.powf(-6.0 / 20.0);
        let g = sine_gain(&p, 200.0);
        assert!(g * 0.25 <= ceil + 1e-6, "{}", g * 0.25);
        assert!(g * 0.25 > ceil * 0.99, "{}", g * 0.25);
        assert!((sine_gain_at(&p, 200.0, 0.02) - 10.0_f32.powf(12.0 / 20.0)).abs() < 0.01);
    }

    // The manual: makeup gain reaches about 30 dB on the compressor and 36 dB on the limiter.
    #[test]
    fn makeup_reaches_30_db_on_the_compressor_and_36_on_the_limiter() {
        assert_eq!(FX_EXT[X_CMP + 5].1, 36.0);
        let at = |mode: f32, db: f32| {
            let mut p = comp_params(mode);
            p.set_ext(X_CMP + 1, 0.0);
            p.set_ext(X_CMP + 5, db);
            sine_gain_at(&p, 200.0, 0.001)
        };
        for (mode, top) in [(0.0, 30.0), (1.0, 30.0), (2.0, 36.0)] {
            let unity = at(mode, 0.0);
            let full = at(mode, 36.0) / unity;
            assert!(
                (full - 10.0_f32.powf(top / 20.0)).abs() / full < 0.01,
                "mode {mode}: {full}"
            );
        }
        assert_eq!(fx_mod_spec(1465).map(|s| s.span), Some(24.0));
    }

    /// Output RMS over input RMS of the left channel, once settled.
    fn sine_rms_gain(p: &FxParams, hz: f32, amp: f32) -> f32 {
        let mut rack = FxRack::new(SR);
        let (mut ei, mut eo) = (0.0_f64, 0.0_f64);
        for i in 0..36_000 {
            let x = (TAU * hz * i as f32 / SR).sin() * amp;
            let (l, _) = rack.process_sample(x, x, p, 0.0);
            if i >= 12_000 {
                ei += (x as f64).powi(2);
                eo += (l as f64).powi(2);
            }
        }
        (eo / ei).sqrt() as f32
    }

    fn multiband_params(depth: f32) -> FxParams {
        let mut p = bare();
        p.ott_enabled = true;
        p.ott_depth = depth;
        p.set_x2(X2_OTT_MODE, 1.0);
        p.set_x2(X2_OTT_THR, -24.0);
        p.set_x2(X2_OTT_DOWN, 4.0);
        p.set_x2(X2_OTT_UP, 2.0);
        p
    }

    #[test]
    fn modern_multiband_is_flat_at_zero_depth_and_compresses_both_ways() {
        let p = multiband_params(0.0);
        for hz in [60.0, 160.0, 1000.0, 2400.0, 8000.0] {
            let g = sine_rms_gain(&p, hz, 0.25);
            assert!((g - 1.0).abs() < 0.005, "{hz} Hz: {g}");
        }
        let mut p = multiband_params(1.0);
        p.set_x2(X2_OTT_UP, 1.0);
        let loud = sine_rms_gain(&p, 620.0, 0.25);
        assert!((loud - 0.364).abs() < 0.006, "{loud}");
        p.set_x2(X2_OTT_UP, 2.0);
        let quiet = sine_rms_gain(&p, 620.0, 0.01);
        assert!((quiet - 2.51).abs() < 0.03, "{quiet}");
        let wet = render(&p, 4000);
        let mut q = p;
        q.ott_enabled = false;
        assert!(diff(&wet, &render(&q, 4000)) > 1e-4);
        let mut rack = FxRack::new(SR);
        for _ in 0..4800 {
            let o = rack.process_sample(0.0, 0.0, &p, 0.0);
            assert_eq!(o, (0.0, 0.0));
        }
    }

    /// Left-channel response to an impulse of 0.25 on the left only.
    fn impulse_response(p: &FxParams, n: usize) -> Vec<(f32, f32)> {
        let mut rack = FxRack::new(SR);
        (0..n)
            .map(|i| rack.process_sample(if i == 0 { 0.25 } else { 0.0 }, 0.0, p, 0.0))
            .collect()
    }

    /// One tap of `gain` at `at` on the left and silence everywhere else: a flat sum, no comb.
    fn assert_one_tap(h: &[(f32, f32)], at: usize, gain: f32, what: &str) {
        for (i, &(l, r)) in h.iter().enumerate() {
            let want = if i == at { gain } else { 0.0 };
            assert!((l - want).abs() < 1e-6, "{what}: left {l} at {i}, want {want}");
            assert!(r.abs() < 1e-6, "{what}: right {r} at {i}");
        }
    }

    fn limiter_params() -> FxParams {
        let mut p = bare();
        p.set_ext(X_CMP, 1.0);
        p.set_x2(X2_COMP_MODE, 2.0);
        p.set_ext(X_CMP + 1, 0.0);
        p.set_ext(X_CMP + 5, 0.0);
        p
    }

    #[test]
    fn a_module_switched_back_on_starts_from_silence() {
        let mut delay = delay_params();
        delay.delay_mix = 1.0;
        let mut reverb = bare();
        reverb.set_ext(X_REV, 1.0);
        reverb.set_ext(X_REV + 4, 1.0);
        for (m, p) in [(M_COMP, limiter_params()), (M_DELAY, delay), (M_REVERB, reverb)] {
            let mut p = p;
            let mut rack = FxRack::new(SR);
            for i in 0..4800 {
                let x = 0.9 * (TAU * 220.0 * i as f32 / SR).sin();
                rack.process_sample(x, x, &p, 0.0);
            }
            p.set_x2(X2_BYPASS + m as usize, 1.0);
            for _ in 0..480 {
                rack.process_sample(0.0, 0.0, &p, 0.0);
            }
            p.set_x2(X2_BYPASS + m as usize, 0.0);
            let worst = (0..9600)
                .map(|_| rack.process_sample(0.0, 0.0, &p, 0.0))
                .fold(0.0_f32, |a, (l, r)| a.max(l.abs()).max(r.abs()));
            assert!(worst < 1e-6, "module {m} came back with {worst} of its old signal");
        }
    }

    #[test]
    fn latent_module_fades_against_a_dry_signal_on_its_own_time() {
        let lat = dynamics::limiter_latency(SR);
        let x = |i: usize| 0.25 * (TAU * 1000.0 * i as f32 / SR).sin();
        let mut p = limiter_params();
        p.set_x2(X2_BYPASS + M_COMP as usize, 1.0);
        let mut rack = FxRack::new(SR);
        let mut worst = 0.0_f32;
        for i in 0..9600 {
            if i == 2400 {
                p.set_x2(X2_BYPASS + M_COMP as usize, 0.0);
            }
            if i == 7200 {
                p.set_x2(X2_BYPASS + M_COMP as usize, 1.0);
            }
            let (l, _) = rack.process_sample(x(i), x(i), &p, 0.0);
            if (2400 + lat..2400 + lat + 240).contains(&i) || (7200..7200 + 240).contains(&i) {
                worst = worst.max((l - x(i - lat)).abs());
            }
            if i > 7200 + 240 + 260 {
                assert_eq!(l, x(i), "switched off and settled: no delay");
            }
        }
        assert!(worst < 1e-3, "fade sums a dry signal {lat} samples off: error {worst}");
    }

    #[test]
    fn parallel_bus_with_limiter_sums_without_comb() {
        let lat = dynamics::limiter_latency(SR);
        for (comp_bus, send_bus) in [(0, 1), (1, 1), (2, 2), (0, 2)] {
            let mut p = limiter_params();
            p.set_x2(X2_BUS + M_COMP as usize, comp_bus as f32);
            p.set_x2(X2_BUS_SEND + 2 * (send_bus - 1), 1.0);
            let lats = FxRack::new(SR).bus_latencies(&p);
            assert_eq!(lats[comp_bus], lat);
            let h = impulse_response(&p, lat + 200);
            let gain = if comp_bus == 0 || comp_bus == send_bus {
                0.5
            } else {
                0.25
            };
            assert_one_tap(&h, lat, gain, &format!("limiter on bus {comp_bus}, send {send_bus}"));
        }
    }

    /// Left of the MAIN output plus Direct for an impulse of 0.25 into the synth, into each bus whose
    /// route is given (`Some(true)` to Direct, `Some(false)` to Main) and, with `clean`, into Direct.
    fn routed_impulse(p: &FxParams, routes: [Option<bool>; 2], clean: bool, n: usize) -> Vec<(f32, f32)> {
        let mut rack = FxRack::new(SR);
        (0..n)
            .map(|i| {
                let x = if i == 0 { 0.25 } else { 0.0 };
                let feed = BusFeed {
                    input: routes.map(|r| [if r.is_some() { x } else { 0.0 }, 0.0]),
                    gain: [1.0; 2],
                    direct: routes.map(|r| r == Some(true)),
                    live: routes.map(|r| r.is_some()),
                };
                let mut direct = [if clean { x } else { 0.0 }, 0.0];
                let (l, r) = rack.process_routed(x, 0.0, &feed, &mut direct, p, 0.0);
                (l + direct[0], r + direct[1])
            })
            .collect()
    }

    #[test]
    fn direct_and_pre_main_buses_line_up_with_main() {
        let lat = dynamics::limiter_latency(SR);
        for (comp_bus, routes, clean, taps) in [
            (1, [Some(true), None], false, 2.0),
            (2, [None, Some(true)], true, 3.0),
            (1, [Some(false), None], false, 2.0),
            (2, [Some(true), Some(false)], true, 4.0),
            (0, [None, None], true, 2.0),
            (0, [Some(true), Some(false)], true, 4.0),
        ] {
            let mut p = limiter_params();
            p.set_x2(X2_BUS + M_COMP as usize, comp_bus as f32);
            let h = routed_impulse(&p, routes, clean, lat + 200);
            let what = format!("limiter on bus {comp_bus}, buses {routes:?}, clean direct {clean}");
            assert_one_tap(&h, lat, 0.25 * taps, &what);
        }
    }

    #[test]
    fn every_path_lines_up_with_a_latent_bus_on_each_side_of_main() {
        let lat = dynamics::limiter_latency(SR) + oversample::LATENCY;
        let mut p = limiter_params();
        p.set_x2(X2_BUS + M_COMP as usize, 1.0);
        p.dist_enabled = true;
        p.dist_mix = 0.0;
        p.dist_split_hz = 20.0;
        p.set_x2(X2_BUS + M_DIST as usize, 2.0);
        p.set_x2(X2_BUS_SEND + 2, 1.0);
        let h = routed_impulse(&p, [Some(false), Some(true)], true, lat + 200);
        assert_one_tap(
            &h,
            lat,
            0.25 * 6.0,
            "limiter on bus 1 into Main, distortion on bus 2 after it",
        );
    }

    #[test]
    fn main_plus_bus_with_distortion_sums_without_comb() {
        let mut p = bare();
        p.dist_enabled = true;
        p.dist_mix = 0.0;
        p.dist_split_hz = 20.0;
        p.set_x2(X2_BUS + M_DIST as usize, 1.0);
        p.set_x2(X2_BUS_SEND, 1.0);
        assert_eq!(FxRack::new(SR).bus_latencies(&p), [0, oversample::LATENCY, 0]);
        assert_one_tap(
            &impulse_response(&p, 200),
            oversample::LATENCY,
            0.5,
            "distortion on bus 1",
        );
    }

    #[test]
    fn split_band_with_distortion_is_time_aligned() {
        let mut p = bare();
        p.dist_enabled = true;
        p.dist_mix = 0.0;
        p.dist_split_hz = 20.0;
        for mode in 1..=4u8 {
            p.split[M_DIST as usize] = mode;
            let h = impulse_response(&p, 300);
            for (i, &(l, r)) in h.iter().enumerate() {
                let want = if i == oversample::LATENCY { 0.25 } else { 0.0 };
                assert!((l - want).abs() < 1e-6, "split mode {mode}: left {l} at {i}");
                assert!(r.abs() < 1e-6, "split mode {mode}: right {r} at {i}");
            }
        }
    }

    #[test]
    fn split_band_with_limiter_is_time_aligned() {
        let mut p = limiter_params();
        p.split[M_COMP as usize] = 2;
        let lat = dynamics::limiter_latency(SR);
        let h = impulse_response(&p, lat + 200);
        assert_one_tap(&h, lat, 0.25, "limiter on the lows");
    }

    #[test]
    fn latency_follows_the_modules_switched_on() {
        let rack = FxRack::new(SR);
        let mut p = limiter_params();
        p.dist_enabled = true;
        let both = oversample::LATENCY + dynamics::limiter_latency(SR);
        assert_eq!(rack.bus_latencies(&p), [both, 0, 0]);
        p.set_x2(X2_BYPASS + M_DIST as usize, 1.0);
        assert_eq!(rack.bus_latencies(&p)[0], dynamics::limiter_latency(SR));
        p.set_x2(X2_COMP_MODE, 1.0);
        assert_eq!(rack.bus_latencies(&p)[0], 0);
        p.set_x2(X2_BYPASS + M_DIST as usize, 0.0);
        p.set_x2(X2_BUS_BYPASS, 1.0);
        assert_eq!(rack.bus_latencies(&p)[0], 0);
    }

    #[test]
    fn dynamics_modes_default_to_the_classic_circuits() {
        let p = FxParams::default();
        assert_eq!(p.x2[X2_COMP_MODE], 0.0);
        assert_eq!(p.x2[X2_OTT_MODE], 0.0);
        let mut a = comp_params(0.0);
        a.set_ext(X_CMP + 4, 120.0);
        let mut b = a;
        b.set_x2(X2_COMP_MODE, 1.0);
        assert!(diff(&render(&a, 6000), &render(&b, 6000)) > 1e-5);
    }

    fn shifter_out(hz: f32, amp: f32, sig: &[f32]) -> Vec<f32> {
        let mut p = bare();
        p.set_ext(X_SHF, 1.0);
        p.set_ext(X_SHF + 1, hz);
        p.set_ext(X_SHF + 2, FX_EXT[X_SHF + 2].1);
        p.set_ext(X_SHF + 3, 1.0);
        let mut rack = FxRack::new(SR);
        sig.iter()
            .map(|&x| rack.process_sample(x * amp, x * amp, &p, 0.0).0)
            .collect()
    }

    // Each pass round the loop shifts the signal again. Where the shifted signal folds over 0 Hz or
    // Nyquist, a real loop gains up to 3 dB per pass, which a slow shift turns into a runaway.
    #[test]
    fn shifter_feedback_stays_linear_and_dies_away_at_full_feed() {
        let fb = FX_EXT[X_SHF + 2].1;
        let (on, n) = (SR as usize * 3 / 2, SR as usize * 7 / 2);
        let mut seed = 7u32;
        let noise: Vec<f32> = (0..n)
            .map(|i| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                if i < on {
                    (seed >> 8) as f32 / 8_388_608.0 - 1.0
                } else {
                    0.0
                }
            })
            .collect();
        let sine: Vec<f32> = (0..n)
            .map(|i| if i < on { (TAU * 5.0 * i as f32 / SR).sin() } else { 0.0 })
            .collect();
        for hz in [0.2, -0.2, -5.0, 1000.0] {
            for (name, sig) in [("5 Hz sine", &sine), ("noise", &noise)] {
                let loud = shifter_out(hz, 1.0, sig);
                let quiet = shifter_out(hz, 1.0 / 64.0, sig);
                let peak = loud.iter().fold(0.0_f32, |m, y| m.max(y.abs()));
                assert!(
                    peak.is_finite() && peak <= std::f32::consts::SQRT_2 / (1.0 - fb),
                    "{hz} Hz, {name}: peak {peak}"
                );
                let err = loud
                    .iter()
                    .zip(&quiet)
                    .fold(0.0_f32, |m, (a, b)| m.max((a - b * 64.0).abs()));
                assert!(err < 1e-3 * peak, "{hz} Hz, {name}: off linear by {err} at peak {peak}");
                let tail = loud[n - SR as usize / 10..].iter().fold(0.0_f32, |m, y| m.max(y.abs()));
                assert!(tail < 1e-4 * peak, "{hz} Hz, {name}: tail {tail} at peak {peak}");
            }
        }
    }
}

impl FxRack {
    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    fn run_module_sc(&mut self, m: u8, l: f32, r: f32, pl: f32, pr: f32, p: &FxParams, drive_mod: f32) -> (f32, f32) {
        if self.sc.active & (1 << m) == 0 {
            return self.run_module(m, l, r, p, drive_mod);
        }
        self.run_module_keyed(m, l, r, pl, pr, p, drive_mod)
    }

    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn run_module_keyed(
        &mut self,
        m: u8,
        l: f32,
        r: f32,
        pl: f32,
        pr: f32,
        p: &FxParams,
        drive_mod: f32,
    ) -> (f32, f32) {
        use crate::sidechain::*;
        let mi = m as usize;
        let sr = self.sample_rate;
        let prm = self.sc.module(mi);
        let mode = prm[F_MODE] as u8;
        let (beats, bpm) = (self.sc.beats, self.sc.bpm);
        let (key, level) = if mode == MODE_LOOP {
            (Key::Level(0.0), 0.0)
        } else {
            let raw = self.sc.key(prm[F_SRC] as u8, (l, r), (pl, pr));
            self.sc.units[mi].shape_key(raw, &prm, sr)
        };
        let unit = &mut self.sc.units[mi];
        let k = unit.tick(&prm, key, level, beats, bpm, sr);
        unit.det = false;
        if prm[F_LISTEN] >= 0.5 && mode != MODE_LOOP {
            if let Key::Audio(kl, kr) = key {
                unit.gain = 1.0;
                return (kl, kr);
            }
        }
        let a = prm[F_AMOUNT];
        if a == 0.0 {
            unit.gain = 1.0;
            return self.run_module(m, l, r, p, drive_mod);
        }
        let target = prm[F_TARGET] as u8;
        if target == TARGET_MAIN && mode == MODE_FOLLOW && keys_detector(mi) {
            unit.det = true;
            let mix = a.abs();
            return if m == M_COMP {
                let own = l.abs().max(r.abs());
                self.comp_core(l, r, p, own + (level - own) * mix)
            } else {
                self.ott_core(l, r, p, Some((key, mix)))
            };
        }
        let g = duck_gain(a, k);
        unit.gain = g;
        match target {
            TARGET_PARAM => {
                let id = PARAM_TARGET[mi];
                let Some(spec) = fx_mod_spec(id) else {
                    return self.run_module(m, l, r, p, drive_mod);
                };
                let mut q = *p;
                q.apply_mod(id, &spec, a * k);
                self.run_module(m, l, r, &q, drive_mod)
            }
            TARGET_MAIN if !keys_detector(mi) && m != M_UTIL => {
                let (ol, or) = self.run_module(m, l, r, p, drive_mod);
                let d = self.module_latency(m, p);
                let (l, r) = self.key_lat[mi].tick(l, r, d, 1.0 / (latency::XFADE_S * sr));
                (l + (ol - l) * g, r + (or - r) * g)
            }
            _ => {
                let (ol, or) = self.run_module(m, l, r, p, drive_mod);
                (ol * g, or * g)
            }
        }
    }

    /// Sidechain gain reduction (dB, <= 0 ducks) of module `m` for the telemetry.
    pub fn sc_gain_db(&self, m: usize) -> f32 {
        let u = &self.sc.units[m];
        if u.det {
            if m == M_COMP as usize {
                -self.comp_gr_db
            } else {
                let d = self.sc.mb_duck;
                20.0 * (d[0] * d[1] * d[2]).max(1e-9).cbrt().log10()
            }
        } else {
            20.0 * u.gain.abs().max(1e-6).log10()
        }
    }
}

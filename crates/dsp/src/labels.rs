//! Option labels of the enum parameters, note names and sync division labels, for the UI.

use crate::factory_arps::{RATE_NAMES, SHAPE_NAMES};
use crate::param_meta::MIX_CHANNEL_NAMES;
use crate::phone_nav as nav;
use crate::sample_play as sp;

const SX: u32 = sp::PARAM_BASE;

pub struct LabelList {
    pub key: &'static str,
    /// A parameter whose options these are (0: none); its range is `0..labels.len() - 1`.
    pub param: u32,
    pub labels: &'static [&'static str],
}

const fn list(key: &'static str, param: u32, labels: &'static [&'static str]) -> LabelList {
    LabelList { key, param, labels }
}

pub const WT_BANK: [&str; 9] = [
    "Basic Shapes", "Analog Bass", "Monster Growl", "Reese Detune", "FM Metallic", "Acid 303", "Sub Harmonic",
    "Digital Brutal", "User",
];
pub const SAMPLE_BANK: [&str; 9] = [
    "Reese Slab", "Sub Pluck 808", "Metallic Bow", "Acid Slap", "User 1", "User 2", "User 3", "User 4", "Reese Slab",
];
pub const SAMPLE_LOOP: [&str; crate::osc::SampleLoop::COUNT] = [
    "Scan Loop", "One-Shot", "Fwd Loop", "Rev Loop", "Fwd/Rwd", "Tailed",
];
/// Loop menu of Granular and Spectral: mode 0 holds the playhead where the position knob puts it.
pub const GRAIN_LOOP: [&str; crate::osc::SampleLoop::COUNT] =
    ["Manual", "One-Shot", "Fwd Loop", "Rev Loop", "Fwd/Rwd", "Tailed"];
/// Grain windows in `spectral::grain_window` order.
pub const GRAIN_WINDOW: [&str; crate::spectral::NUM_GRAIN_WINDOWS] = [
    "Hann", "Welch", "Gaussian", "Blackman-Harris", "Sinc", "Tukey", "Triangle", "Trapezoid", "Exp Dec", "Exp Dec Rev",
];
/// Spectral filter types in `spectral::filter_mask` order.
pub const SPECTRAL_FILTER: [&str; crate::spectral::NUM_SPEC_FILTERS as usize] = ["Low Pass", "High Pass", "Band Pass", "Notch", "Comb"];
pub const SCAN_RANGE: [&str; 3] = ["+/-200%", "+/-400%", "+/-800%"];
pub const GRAIN_DENSITY_MODE: [&str; 3] = ["Free", "Sync", "Grains"];
pub const GRAIN_LENGTH_MODE: [&str; 3] = ["Free", "Sync", "Percent"];
pub const GRAIN_SPAWN: [&str; 4] = ["Together", "Even", "Exp", "Random"];
pub const OSC_MODE: [&str; 5] = [
    "Wavetable", "Sample", "Granular", "Spectral", "Multisample",
];
pub const WARP_MODE: [&str; 37] = [
    "Off", "Sync", "Bend +", "Bend -", "Bend +/-", "PWM", "Asym +", "Asym -", "Flip", "Mirror", "Quantize",
    "FM (Other)", "PD (Other)", "AM (Other)", "RM (Other)", "Sine Fold", "Asym +/-", "Odd/Even", "LPF", "HPF",
    "Tube", "Soft Clip", "Hard Clip", "Diode 1", "Diode 2", "Linear Fold", "Zero-Square", "Asym", "Rectify",
    "Sine Shaper", "Stomp Box", "Tape Sat.", "Soft Sat.", "Remap 3", "Remap 1", "Remap 2", "Remap 4",
];
pub const OSC_ROUTE: [&str; 6] = [
    "Filter 1", "Filter 2", "F1 + F2", "Main FX", "Direct Out", "None (Mod)",
];
pub const SUB_SHAPE: [&str; 6] = [
    "Sine", "Triangle", "Saw", "Square", "Pulse", "RoundRect",
];
pub const NOISE_TYPE: [&str; 6] = [
    "White", "Pink", "Crackle", "SubClick", "Sample", "Brown",
];
pub const STEAL_PRIORITY: [&str; 5] = [
    "Newest", "Oldest", "Highest", "Lowest", "Velocity",
];
pub const LFO_SYNC_DIV: [&str; 15] = [
    "4 Bars", "2 Bars", "1 Bar", "1/2", "1/4", "1/8", "1/8T", "1/16", "1/16T", "1/32", "8 Bars", "1/64", "16 Bars",
    "32 Bars", "1/128",
];
pub const DIST_TYPE: [&str; 12] = [
    "Tube", "SoftClip", "HardClip", "Diode", "Wavefold", "Bitcrush", "Lin Fold", "Zero-Square", "Downsample", "Asym",
    "Rectify", "Sine Shaper",
];
pub const MOD_SOURCE: [&str; 73] = [
    "None", "ENV 1", "ENV 2", "ENV 3", "LFO 1", "LFO 2", "LFO 3", "LFO 4", "Macro 1", "Macro 2", "Macro 3",
    "Macro 4", "Velocity", "Note Pitch", "ENV 4", "LFO 5", "LFO 6", "LFO 7", "LFO 8", "LFO 9", "LFO 10", "Macro 5",
    "Macro 6", "Macro 7", "Macro 8", "Mod Wheel", "Aftertouch", "Pitch Bend", "Note-On Rand 1", "Note-On Rand 2",
    "Note-On Rand (Discrete)", "Note-On Alt 1", "Note-On Alt 2", "Release Velocity", "Fixed", "Active Voices",
    "EQ Band 1 GR", "EQ Band 2 GR", "EQ Band 3 GR", "EQ Band 4 GR", "EQ Band 5 GR", "EQ Band 6 GR", "EQ Band 7 GR",
    "EQ Band 1 Level", "EQ Band 2 Level", "EQ Band 3 Level", "EQ Band 4 Level", "EQ Band 5 Level", "EQ Band 6 Level",
    "EQ Band 7 Level", "EQ Input", "Poly Aftertouch", "MPE X", "MPE Y", "Voice Index", "OSC A", "OSC B", "OSC C",
    "Sub", "Noise", "Filter 1", "Filter 2", "LFO 1 Y", "LFO 2 Y", "LFO 3 Y", "LFO 4 Y", "LFO 5 Y", "LFO 6 Y",
    "LFO 7 Y", "LFO 8 Y", "LFO 9 Y", "LFO 10 Y", "Voice Mod",
];
pub const SC_MODE: [&str; 4] = [
    "Off", "Follow", "Loop", "Trigger",
];
pub const SC_SHAPE: [&str; 4] = [
    "Fast", "Smooth", "Round", "Late",
];
pub const SC_DURATION: [&str; 5] = [
    "1/16", "1/8", "1/4", "1/2", "1 Bar",
];
pub const SC_TARGET: [&str; 26] = [
    "Wet", "Drive", "Wet", "Detune", "Detector", "Depth", "Wet", "Feedback", "Wet", "Depth", "Wet", "Depth", "Wet",
    "Depth", "Wet", "Size", "Detector", "Threshold", "Wet", "Mid Gain", "Wet", "Shift", "Wet", "Cutoff", "Gain",
    "Width",
];
pub const SC_AUDIO_SOURCE: [&str; 13] = [
    "Own input", "Previous module", "OSC A", "OSC B", "OSC C", "Sub", "Noise", "Filter 1", "Filter 2", "Pre-FX mix",
    "Main bus in", "Bus 1 in", "Bus 2 in",
];
pub const UNISON_STACK: [&str; 9] = [
    "Stack Off", "12 (1x)", "12 (2x)", "12 (3x)", "12+7 (1x)", "12+7 (2x)", "12+7 (3x)", "Center-12", "Center-24",
];
pub const UNISON_MODE: [&str; 5] = ["Linear", "Super", "Exp", "Inv", "Random"];
/// Cross-mod sources per oscillator: its own entry is Self.
pub const XMOD_SOURCE_A: [&str; 7] = ["Self", "OSC B", "OSC C", "Noise", "Sub", "Filter 1", "Filter 2"];
pub const XMOD_SOURCE_B: [&str; 7] = ["OSC A", "Self", "OSC C", "Noise", "Sub", "Filter 1", "Filter 2"];
pub const XMOD_SOURCE_C: [&str; 7] = ["OSC A", "OSC B", "Self", "Noise", "Sub", "Filter 1", "Filter 2"];
pub const FM_TYPE: [&str; 3] = ["Linear", "Thru-Zero", "Exp"];
pub const PHASE_MEMORY: [&str; 3] = ["All Voices", "Contiguous", "Per Voice"];
pub const PITCH_MODE: [&str; 3] = ["Semitones", "Harmonics", "Ratio"];
pub const RATIO_SOURCE: [&str; 3] = ["OSC A", "OSC B", "OSC C"];
pub const FX_SPLIT: [&str; 5] = [
    "All", "Highs", "Lows", "Mid", "Side",
];
pub const EQ_FILTER_TYPE: [&str; 14] = [
    "Peak", "Low Shelf", "High Shelf", "Res Low Shelf", "Res High Shelf", "Band Shelf", "Band Shelf Steep",
    "High Pass", "Low Pass", "High Pass 1P", "Low Pass 1P", "Band Pass", "Notch", "Tilt",
];
pub const EQ_SOURCE_PROFILE: [&str; 5] = [
    "Club Sub Bass", "Neuro / DnB Bass", "Modern Trap 808", "Warm Analog Ladder", "Pink Reference (-3 dB/oct)",
];
pub const EQ_DETECTOR_MODE: [&str; 3] = [
    "Filtered Compensated", "Filtered", "Entire Spectrum",
];
pub const EQ_TRANSFER_SHAPE: [&str; 3] = [
    "Linear", "Squared", "Logarithmic",
];
pub const EQ_MOD_TYPE: [&str; 5] = [
    "Off", "LFO", "Follower", "Pitch Track", "Random",
];
pub const EQ_MOD_TARGET: [&str; 4] = [
    "Band Freq", "Band Gain", "Band Dyn Gain", "Band Q",
];
pub const EQ_BAND_CHANNEL: [&str; 3] = [
    "L+R / M+S", "Left / Mid", "Right / Side",
];
pub const SEQ_QUANT: [&str; 8] = [
    "Off", "1/16", "1/8", "1/4", "1/2", "1 bar", "2 bars", "4 bars",
];
pub const SEQ_CLIP_MODE: [&str; 9] = [
    "Normal", "Reverse", "Pendulum", "Random", "Rand.No Dup", "Rand.Start", "Rand.End", "One Shot", "Static",
];
pub const SEQ_CLIP_TIME: [&str; 7] = [
    "1/16", "1/8", "1/4", "1/2", "1 bar", "2 bars", "4 bars",
];
pub const SEQ_CLIP_RATE: [&str; 5] = [
    "1/4x", "1/2x", "1x", "2x", "4x",
];
pub const SEQ_CLIP_FEEL: [&str; 3] = [
    "Straight", "Triplet", "Dotted",
];
pub const SEQ_KB_SPAN: [&str; 4] = [
    "Off", "Mono", "Poly", "Offset",
];
pub const SEQ_OFFSET_QUANT: [&str; 6] = [
    "1/32", "1/16", "1/8", "1/4", "1/2", "1 bar",
];
pub const SEQ_PAT_MODE: [&str; 8] = [
    "Normal", "Reverse", "Pendulum", "Random", "Rand.Start", "Rand.End", "One Shot", "Static",
];
pub const SEQ_STEP_MODE: [&str; 4] = [
    "Normal", "New Only", "Chord", "Chord (new)",
];
pub const SEQ_WRAP: [&str; 4] = [
    "Normal", "Clamp", "Fold", "Mute",
];
pub const SEQ_TRIGGER_MODE: [&str; 2] = ["Mono", "Poly"];
/// MIDI Input Trigger Octave: Off, then the octave by its lowest note.
pub const SEQ_TRIG_OCTAVE: [&str; 12] = [
    "Off", "C-1", "C0", "C1", "C2", "C3", "C4", "C5", "C6", "C7", "C8", "C9",
];
pub const SEQ_ARP_LANE_TARGET: [&str; 12] = [
    "Off", "Gate", "Chance", "Pitch", "Macro 1", "Macro 2", "Macro 3", "Macro 4", "Macro 5", "Macro 6", "Macro 7",
    "Macro 8",
];
/// The divisions of every synced FX time and rate (`fx::sync::SYNC_BEATS`).
pub const FX_SYNC_DIV: [&str; 20] = [
    "1/64", "1/32T", "1/32", "1/32D", "1/16T", "1/16", "1/16D", "1/8T", "1/8", "1/8D", "1/4T", "1/4", "1/4D", "1/2T",
    "1/2", "1/2D", "1 bar", "2 bars", "4 bars", "8 bars",
];
pub const FX_REVERB_TYPE: [&str; 3] = ["Room", "Plate", "Hall"];
pub const FX_COMP_MODE: [&str; 3] = ["Classic", "Modern", "Limiter"];
pub const FX_MULTIBAND_MODE: [&str; 2] = ["Classic", "Modern"];
pub const NOTE_CLASS: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
pub const ARP_RANGE_SHAPES: usize = 18;
/// The arp shapes a transpose range can take: every shape but "As Played".
pub const SEQ_RANGE_SHAPE: [&str; ARP_RANGE_SHAPES] = range_shapes();

const fn range_shapes() -> [&'static str; ARP_RANGE_SHAPES] {
    let mut out = [""; ARP_RANGE_SHAPES];
    let mut i = 0;
    while i < ARP_RANGE_SHAPES {
        out[i] = SHAPE_NAMES[i];
        i += 1;
    }
    out
}

/// Name of MIDI note `midi` ("C-1" for 0, "A4" for 69).
pub fn note_name(midi: u8) -> String {
    format!("{}{}", NOTE_CLASS[midi as usize % 12], midi as i32 / 12 - 1)
}

/// Morphs of a wavetable kept at its own frame count, in `wavetable::WT_MORPH_*` order.
pub const WT_MORPH: [&str; crate::wavetable::WT_MORPHS as usize] = [
    "No morph frames",
    "Crossfade",
    "Spectral",
    "Spectral, fundamental phase zeroed",
    "Spectral, all phases zeroed",
];

/// Fill shapes of the harmonic editor, in `ui_law::HarmonicShape` order.
pub const HARMONIC_SHAPE: [&str; 6] = ["SAW", "SQUARE", "SINE", "ORGAN", "FORMANT", "RANDOM"];

pub const LISTS: &[LabelList] = &[
    list("WT_BANK", 102, &WT_BANK),
    list("SAMPLE_BANK", 102, &SAMPLE_BANK),
    list("SAMPLE_LOOP", 2202, &SAMPLE_LOOP),
    list("SCAN_RANGE", SX + sp::K_SCAN_RANGE, &SCAN_RANGE),
    list("SAMPLE_LENGTH_DIV", SX + sp::K_LEN_BEATS, &FX_SYNC_DIV),
    list("GRAIN_DENSITY_MODE", SX + sp::K_DENSITY_MODE, &GRAIN_DENSITY_MODE),
    list("GRAIN_DENSITY_DIV", SX + sp::K_DENSITY_DIV, &FX_SYNC_DIV),
    list("GRAIN_LENGTH_MODE", SX + sp::K_LENGTH_MODE, &GRAIN_LENGTH_MODE),
    list("GRAIN_LENGTH_DIV", SX + sp::K_LENGTH_DIV, &FX_SYNC_DIV),
    list("GRAIN_SPAWN", SX + sp::K_SPAWN, &GRAIN_SPAWN),
    list("OSC_MODE", 101, &OSC_MODE),
    list("GRAIN_LOOP", 0, &GRAIN_LOOP),
    list("GRAIN_WINDOW", 2516, &GRAIN_WINDOW),
    list("SPECTRAL_FILTER", 2518, &SPECTRAL_FILTER),
    list("WARP_MODE", 113, &WARP_MODE),
    list("OSC_ROUTE", 119, &OSC_ROUTE),
    list("SUB_SHAPE", 161, &SUB_SHAPE),
    list("NOISE_TYPE", 171, &NOISE_TYPE),
    list("STEAL_PRIORITY", 2403, &STEAL_PRIORITY),
    list("LFO_SYNC_DIV", 235, &LFO_SYNC_DIV),
    list("DIST_TYPE", 271, &DIST_TYPE),
    list("MOD_SOURCE", 800, &MOD_SOURCE),
    list("SC_MODE", 2600, &SC_MODE),
    list("SC_SHAPE", 2611, &SC_SHAPE),
    list("SC_DURATION", 2610, &SC_DURATION),
    list("SC_TARGET", 0, &SC_TARGET),
    list("SC_AUDIO_SOURCE", 0, &SC_AUDIO_SOURCE),
    list("UNISON_STACK", 1810, &UNISON_STACK),
    list("UNISON_MODE", 2501, &UNISON_MODE),
    list("OSC_ROW", 0, &crate::osc_opts::ROW_LABELS),
    list("OSC_ROW_LISTS", 0, &crate::osc_opts::ROW_LISTS),
    list("XMOD_SOURCE_A", 6200, &XMOD_SOURCE_A),
    list("XMOD_SOURCE_B", 6211, &XMOD_SOURCE_B),
    list("XMOD_SOURCE_C", 6222, &XMOD_SOURCE_C),
    list("FM_TYPE", 6202, &FM_TYPE),
    list("PHASE_MEMORY", 6204, &PHASE_MEMORY),
    list("PITCH_MODE", 6208, &PITCH_MODE),
    list("RATIO_SOURCE", 6209, &RATIO_SOURCE),
    list("FX_SPLIT", 1420, &FX_SPLIT),
    list("EQ_FILTER_TYPE", 501, &EQ_FILTER_TYPE),
    list("EQ_SOURCE_PROFILE", 0, &EQ_SOURCE_PROFILE),
    list("EQ_DETECTOR_MODE", 518, &EQ_DETECTOR_MODE),
    list("EQ_TRANSFER_SHAPE", 521, &EQ_TRANSFER_SHAPE),
    list("EQ_MOD_TYPE", 721, &EQ_MOD_TYPE),
    list("EQ_MOD_TARGET", 723, &EQ_MOD_TARGET),
    list("EQ_BAND_CHANNEL", 506, &EQ_BAND_CHANNEL),
    list("SEQ_QUANT", 1923, &SEQ_QUANT),
    list("SEQ_CLIP_MODE", 1933, &SEQ_CLIP_MODE),
    list("SEQ_CLIP_TIME", 1934, &SEQ_CLIP_TIME),
    list("SEQ_CLIP_RATE", 1935, &SEQ_CLIP_RATE),
    list("SEQ_CLIP_FEEL", 1928, &SEQ_CLIP_FEEL),
    list("SEQ_KB_SPAN", 1931, &SEQ_KB_SPAN),
    list("SEQ_OFFSET_QUANT", 5000, &SEQ_OFFSET_QUANT),
    list("SEQ_PAT_MODE", 5011, &SEQ_PAT_MODE),
    list("SEQ_PAT_TIME", 5012, &SEQ_CLIP_TIME),
    list("SEQ_STEP_MODE", 5013, &SEQ_STEP_MODE),
    list("SEQ_WRAP", 5014, &SEQ_WRAP),
    list("SEQ_TRIGGER_MODE", 1515, &SEQ_TRIGGER_MODE),
    list("SEQ_TRIG_OCTAVE", 1516, &SEQ_TRIG_OCTAVE),
    list("SEQ_ARP_LANE_TARGET", 5026, &SEQ_ARP_LANE_TARGET),
    list("FX_DELAY_DIV", 2092, &FX_SYNC_DIV),
    list("FX_PRE_DELAY_DIV", 2151, &FX_SYNC_DIV),
    list("FX_RATE_DIV", 2153, &FX_SYNC_DIV),
    list("FX_REVERB_TYPE", 2113, &FX_REVERB_TYPE),
    list("FX_COMP_MODE", 2167, &FX_COMP_MODE),
    list("FX_MULTIBAND_MODE", 2170, &FX_MULTIBAND_MODE),
    list("FX_CONV_IR", 0, &crate::fx::convolve::builtin::BUILTIN_NAMES),
    list("FX_CONV_PRE_DELAY_DIV", 2183, &FX_SYNC_DIV),
    list("MIX_CHANNEL", 0, &MIX_CHANNEL_NAMES),
    list("SEQ_SHAPE", 1900, &SHAPE_NAMES),
    list("SEQ_RANGE_SHAPE", 1908, &SEQ_RANGE_SHAPE),
    list("SEQ_RATE", 1902, &RATE_NAMES),
    list("NOTE_CLASS", 0, &NOTE_CLASS),
    list("HARMONIC_SHAPE", 0, &HARMONIC_SHAPE),
    list("WT_MORPH", 0, &WT_MORPH),
    list("WT_VIEW", 0, &crate::osc_view::WT_VIEWS),
    list("HARM_OP", 0, &crate::osc_view::HARM_OPS),
    list("HARM_FRAME", 0, &crate::osc_view::HARM_FRAME_KINDS),
    list("WTE_OP", 0, crate::osc_view::WTE_OPS),
    list("WTE_FRAME", 0, &crate::osc_view::WTE_FRAME_KINDS),
    list("NAV_PAGE", 0, &nav::PAGES),
    list("NAV_PAGE_LABEL", 0, &nav::PAGE_LABELS),
    list("NAV_PAGE_SCREEN", 0, &nav::PAGE_SCREENS),
    list("NAV_SCREEN", 0, &nav::SCREENS),
    list("NAV_GROUP", 0, &nav::GROUPS),
    list("NAV_GROUP_LABEL", 0, &nav::GROUP_LABELS),
    list("SOUND_STRIP", 0, &nav::SOUND_STRIP),
    list("SOUND_STRIP_LABEL", 0, &nav::SOUND_STRIP_LABELS),
    list("SOUND_STRIP_NAME", 0, &nav::SOUND_STRIP_NAMES),
    list("SOUND_STRIP_SCREEN", 0, &nav::SOUND_STRIP_SCREENS),
    list("VIEW_MODE", 0, &nav::VIEW_MODES),
    list("VIEW_MODE_LABEL", 0, &nav::VIEW_MODE_LABELS),
    list("VIEW_MODE_SHORT", 0, &nav::VIEW_MODE_SHORT),
    list("OSC_MENU", 0, &nav::OSC_MENU),
    list("PITCH_ROW", 0, &nav::PITCH_ROW),
    list("KB_BAR", 0, &nav::KB_BAR_LABELS),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::param_meta::param_table;

    fn labels(key: &str) -> &'static [&'static str] {
        LISTS.iter().find(|l| l.key == key).unwrap().labels
    }

    /// Beats of a division label: "1/8T", "2 Bars", "Off"; "2x" style rates read as plain ratios.
    fn label_beats(s: &str) -> f32 {
        let s = s.to_ascii_lowercase();
        if s == "off" {
            return 0.0;
        }
        let ratio = |t: &str| match t.split_once('/') {
            Some((a, b)) => a.parse::<f32>().unwrap() / b.parse::<f32>().unwrap(),
            None => t.parse::<f32>().unwrap(),
        };
        if let Some(r) = s.strip_suffix('x') {
            return ratio(r);
        }
        if let Some((n, _)) = s.split_once(" bar") {
            return 4.0 * ratio(n);
        }
        if let Some(d) = s.strip_suffix('d') {
            return 4.0 * ratio(d) * 1.5;
        }
        match s.strip_suffix('t') {
            Some(t) => 4.0 * ratio(t) * 2.0 / 3.0,
            None => 4.0 * ratio(&s),
        }
    }

    fn assert_beats(key: &str, beats: &[f32]) {
        let got: Vec<f32> = labels(key).iter().map(|l| label_beats(l)).collect();
        assert_eq!(got.len(), beats.len(), "{key}");
        for (i, (g, b)) in got.iter().zip(beats).enumerate() {
            assert!((g - b).abs() < 1e-6, "{key}[{i}] {} is {g} beats, engine {b}", labels(key)[i]);
        }
    }

    #[test]
    fn keys_are_unique_and_labels_have_no_separators() {
        let mut keys: Vec<_> = LISTS.iter().map(|l| l.key).collect();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), LISTS.len());
        for l in LISTS {
            assert!(!l.labels.is_empty(), "{}", l.key);
            assert!(l.labels.iter().all(|s| !s.is_empty() && !s.contains('\t') && !s.contains('\n')), "{}", l.key);
        }
    }

    #[test]
    fn each_list_covers_its_parameter_range() {
        let table = param_table();
        for l in LISTS.iter().filter(|l| l.param != 0) {
            let m = table.iter().find(|m| m.id == l.param).unwrap_or_else(|| panic!("{} param {}", l.key, l.param));
            assert_eq!(m.min, 0.0, "{}", l.key);
            assert_eq!(m.max as usize + 1, l.labels.len(), "{} labels vs {} range", l.key, m.name);
        }
    }

    #[test]
    fn division_labels_match_engine_beats() {
        assert_beats("LFO_SYNC_DIV", &crate::modulation::SYNC_BEATS);
        assert_beats("FX_DELAY_DIV", &crate::fx::DELAY_DIV_BEATS);
        assert_beats("FX_PRE_DELAY_DIV", &crate::fx::PRE_DELAY_BEATS);
        assert_beats("FX_RATE_DIV", &crate::fx::MOD_SYNC_BEATS);
        assert_beats("SEQ_RATE", &crate::arp::ARP_SYNC_BEATS);
        assert_beats("SEQ_QUANT", &crate::arp::LAUNCH_QUANT_BEATS);
        assert_beats("SEQ_CLIP_RATE", &crate::clip::CLIP_RATES);
        assert_beats("SC_DURATION", &crate::sidechain::DURATION_BEATS);
        let ticks: Vec<f32> = crate::clip::CLIP_SLICE_TICKS.iter().map(|&t| t as f32 / 8.0).collect();
        assert_beats("SEQ_CLIP_TIME", &ticks);
        assert_beats("SEQ_PAT_TIME", &ticks);
        let offs: Vec<f32> = crate::clip::CLIP_OFFSET_TICKS.iter().map(|&t| t as f32 / 8.0).collect();
        assert_beats("SEQ_OFFSET_QUANT", &offs);
    }

    #[test]
    fn lists_follow_engine_counts() {
        assert_eq!(labels("MOD_SOURCE").len(), crate::modulation::NUM_MOD_SOURCES);
        assert_eq!(labels("SC_TARGET").len(), 2 * crate::sidechain::SC_MODULES);
        assert_eq!(labels("SEQ_SHAPE").len(), crate::arp::SHAPE_COUNT as usize);
        assert_eq!(labels("SEQ_RANGE_SHAPE").last(), Some(&"Rnd.Once"));
        assert_eq!(labels("SEQ_PAT_MODE").len(), crate::arp::PAT_MODES.len());
        assert_eq!(labels("SEQ_STEP_MODE").len(), crate::arp::STEP_MODE_CHORD_NEW as usize + 1);
        assert_eq!(labels("SEQ_WRAP").len(), crate::arp::WRAP_MUTE as usize + 1);
        assert_eq!(labels("SEQ_KB_SPAN").len(), crate::clip::SPAN_OFFSET as usize + 1);
        assert_eq!(labels("SEQ_TRIGGER_MODE").len(), crate::seq_rack::TRIGGER_POLY as usize + 1);
        for (k, l) in labels("SEQ_TRIG_OCTAVE").iter().enumerate().skip(1) {
            assert_eq!(*l, note_name((12 * (k - 1)) as u8));
        }
        assert_eq!(labels("SEQ_ARP_LANE_TARGET").len(), crate::arp::LANE_TARGETS as usize);
        assert_eq!(labels("WT_BANK").len(), crate::osc_source::WT_FACTORY_BANKS as usize);
        assert_eq!(labels("EQ_BAND_CHANNEL").len(), 3);
        assert_eq!(labels("UNISON_MODE").len(), crate::osc::NUM_UNISON_MODES as usize);
        for (o, key) in ["XMOD_SOURCE_A", "XMOD_SOURCE_B", "XMOD_SOURCE_C"].into_iter().enumerate() {
            assert_eq!(labels(key)[o], "Self");
            assert_eq!(LISTS.iter().find(|l| l.key == key).unwrap().param, crate::osc_opts::opt_id(o, 0));
        }
    }

    #[test]
    fn note_names() {
        assert_eq!(note_name(0), "C-1");
        assert_eq!(note_name(60), "C4");
        assert_eq!(note_name(69), "A4");
        assert_eq!(note_name(127), "G9");
        assert_eq!(note_name(61), "C#4");
    }
}

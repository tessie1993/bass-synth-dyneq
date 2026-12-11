//! Complete Dynamic EQ Engine:
//! - 7 Dynamic Parametric Bands (14 MASF filter types each + Per-Band Dynamics + Harmonics Cloning)
//! - Dedicated Edge High-Pass (DC blocker) & Low-Pass filters (6 dB/oct to 120 dB/oct)
//! - Global Dry/Wet, Shift (-24..+24 st), Input/Output Gain, Soft Saturation, Analog, Nonlinear Gain
//! - Channel Modes (L+R Stereo, Left, Right, Mid, Side, M/S per-band!)
//! - Auto-Listen (band-pass solo audition)
//! - Automatic Gain Compensation (AGC) & Safety Limiter
//! - 4 Dedicated EQ Modulators (LFO, Follower, Envelope, Random, Pitch Track w/ octave/semitone offset!)
//! - Automatic Equalizer (EQUALIZE, SEPARATE, REMOVE RESONANCES)

#[cfg(test)]
mod analyser_tests;
pub mod auto_eq;
pub mod detector;
pub mod filters;
pub mod harmonics;
pub mod oversample;
#[cfg(test)]
mod tests;

use crate::dynamic_eq::auto_eq::{AutoEqAnalyzer, SPEC_BINS};
use crate::dynamic_eq::detector::{BandDetector, BandDynamicsParams};
use crate::dynamic_eq::filters::{
    design_biquad, design_edge_filter, design_masf_band, BiquadCoeffs, BiquadState, EqFilterType, FilterCascade,
    StereoCascadeState,
};
use crate::dynamic_eq::harmonics::{BandHarmonics, HarmonicsParams};
use crate::dynamic_eq::oversample::{Oversampler, MAX_OVERSAMPLING};
use crate::math::{
    db_to_lin, flush_denormal, ms_to_coeff, norm_to_freq, sanitize, semitones_to_ratio, tube_saturate, Rng,
};
use std::f32::consts::TAU;

pub const NUM_EQ_BANDS: usize = 7;
pub const NUM_EQ_MODS: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum BandChannel {
    Both = 0, // L+R or M+S
    LeftOrMid = 1,
    RightOrSide = 2,
}

impl BandChannel {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::LeftOrMid,
            2 => Self::RightOrSide,
            _ => Self::Both,
        }
    }
}

/// Slopes (dB/oct) offered for the edge high pass and low pass.
pub const EDGE_SLOPES_DB: [usize; 9] = [6, 12, 18, 24, 36, 48, 72, 96, 120];
/// Band slope n (1-based param value) is BAND_SLOPES_DB[n - 1] dB/oct.
pub const BAND_SLOPES_DB: [usize; 5] = [12, 24, 36, 48, 60];

#[derive(Clone, Copy, Debug)]
pub struct EqBandParams {
    pub enabled: bool,
    pub filter_type: EqFilterType,
    pub freq_hz: f32, // 20..20000
    pub gain_db: f32, // -24..+24
    pub q: f32,       // 0.1..16.0
    pub slope: usize, // 1..5 (12..60 dB/oct)
    pub channel: BandChannel,
    pub dynamics: BandDynamicsParams,
    pub harmonics: HarmonicsParams,
}

impl Default for EqBandParams {
    fn default() -> Self {
        Self {
            enabled: false,
            filter_type: EqFilterType::Peak,
            freq_hz: 1000.0,
            gain_db: 0.0,
            q: 1.0,
            slope: 1,
            channel: BandChannel::Both,
            dynamics: BandDynamicsParams::default(),
            harmonics: HarmonicsParams::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum EqModMode {
    Off = 0,
    Lfo = 1,
    Follower = 2,
    PitchTrack = 3,
    Random = 4,
}

impl EqModMode {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Lfo,
            2 => Self::Follower,
            3 => Self::PitchTrack,
            4 => Self::Random,
            _ => Self::Off,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum EqModTarget {
    BandFreq = 0,
    BandGain = 1,
    BandDynGain = 2,
    BandQ = 3,
}

impl EqModTarget {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::BandGain,
            2 => Self::BandDynGain,
            3 => Self::BandQ,
            _ => Self::BandFreq,
        }
    }
}

/// One of the 4 Modulators (capable of LFO, Level Follower, Random, or Pitch Tracking!)
#[derive(Clone, Copy, Debug)]
pub struct EqModulatorParams {
    pub enabled: bool,
    pub mode: EqModMode,
    pub target_band: usize, // 0..6
    pub target_param: EqModTarget,
    pub rate_hz: f32,         // LFO / Random rate
    pub depth: f32,           // -1..+1 (or for PitchTrack, 1.0 = exact 1:1 tracking)
    pub pitch_offset_st: f32, // -24..+36 semitones (e.g., +7 = track 5th, +12 = track octave!)
}

impl Default for EqModulatorParams {
    fn default() -> Self {
        Self {
            enabled: false,
            mode: EqModMode::PitchTrack,
            target_band: 0,
            target_param: EqModTarget::BandFreq,
            rate_hz: 1.5,
            depth: 1.0,
            pitch_offset_st: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct DynamicEqParams {
    pub enabled: bool,
    pub dry_wet: f32,         // 0..1
    pub shift_st: f32,        // -24..+24 semitones
    pub input_gain_db: f32,   // -24..+24 dB
    pub output_gain_db: f32,  // -24..+24 dB
    pub soft_saturation: f32, // 0..1
    pub analog: f32,          // 0..1
    pub smoothness_pct: f32,  // 0..20%
    pub nonlinear_gain: f32,  // 0..1
    pub ms_mode: bool,        // false = L/R, true = Mid/Side
    pub agc_enabled: bool,
    pub safety_limiter: bool,
    // Dedicated Edge High-Pass & Low-Pass
    pub hp_enabled: bool,
    pub hp_freq_hz: f32,
    pub hp_slope_db: usize, // EDGE_SLOPES_DB
    pub lp_enabled: bool,
    pub lp_freq_hz: f32,
    pub lp_slope_db: usize,
    // Auto-listen audition state
    pub auto_listen_active: bool,
    pub auto_listen_freq_hz: f32,
    pub auto_listen_q: f32,

    pub bands: [EqBandParams; NUM_EQ_BANDS],
    pub mods: [EqModulatorParams; NUM_EQ_MODS],
}

impl Default for DynamicEqParams {
    fn default() -> Self {
        let mut bands = [EqBandParams::default(); NUM_EQ_BANDS];
        // Sensible musical default band frequencies across the bass & full spectrum
        let default_freqs = [55.0, 120.0, 260.0, 650.0, 1600.0, 4200.0, 9500.0];
        let default_types = [
            EqFilterType::LowShelf,
            EqFilterType::Peak,
            EqFilterType::Peak,
            EqFilterType::Peak,
            EqFilterType::Peak,
            EqFilterType::Peak,
            EqFilterType::HighShelf,
        ];
        for i in 0..NUM_EQ_BANDS {
            bands[i].freq_hz = default_freqs[i];
            bands[i].filter_type = default_types[i];
            bands[i].q = if i == 0 || i == 6 { 0.7 } else { 1.2 };
        }
        // Enable 3 useful musical bands by default so the EQ is alive immediately
        bands[0].enabled = true;
        bands[0].freq_hz = 60.0;
        bands[0].gain_db = 1.5;
        bands[0].dynamics.dynamic_gain_db = -3.0;
        bands[0].dynamics.threshold_db = -20.0;

        bands[2].enabled = true;
        bands[2].freq_hz = 250.0;
        bands[2].gain_db = -1.5;
        bands[2].dynamics.dynamic_gain_db = -4.5;
        bands[2].dynamics.threshold_db = -24.0;

        bands[4].enabled = true;
        bands[4].freq_hz = 1800.0;
        bands[4].gain_db = 2.0;
        bands[4].dynamics.dynamic_gain_db = 3.5;
        bands[4].dynamics.threshold_db = -28.0;

        Self {
            enabled: true,
            dry_wet: 1.0,
            shift_st: 0.0,
            input_gain_db: 0.0,
            output_gain_db: 0.0,
            soft_saturation: 0.0,
            analog: 0.0,
            smoothness_pct: 5.0,
            nonlinear_gain: 0.0,
            ms_mode: false,
            agc_enabled: false,
            safety_limiter: true,
            hp_enabled: true,
            hp_freq_hz: 28.0,
            hp_slope_db: 12,
            lp_enabled: false,
            lp_freq_hz: 16000.0,
            lp_slope_db: 12,
            auto_listen_active: false,
            auto_listen_freq_hz: 1000.0,
            auto_listen_q: 3.0,
            bands,
            mods: [EqModulatorParams::default(); NUM_EQ_MODS],
        }
    }
}

struct BandRuntime {
    static_cascade: FilterCascade,
    live_cascade_l: FilterCascade,
    live_cascade_r: FilterCascade,
    state: StereoCascadeState,
    detector: BandDetector,
    harmonics: BandHarmonics,
    effective_dyn: BandDynamicsParams,
    smoothed_dyn_l: f32,
    smoothed_dyn_r: f32,
    ctl_dyn: (f32, f32),
    effective_freq: f32,
    effective_gain: f32,
    effective_q: f32,
}

impl BandRuntime {
    fn new() -> Self {
        Self {
            static_cascade: FilterCascade::default(),
            live_cascade_l: FilterCascade::default(),
            live_cascade_r: FilterCascade::default(),
            state: StereoCascadeState::default(),
            detector: BandDetector::new(),
            harmonics: BandHarmonics::new(),
            effective_dyn: BandDynamicsParams::default(),
            smoothed_dyn_l: 0.0,
            smoothed_dyn_r: 0.0,
            ctl_dyn: (0.0, 0.0),
            effective_freq: 1000.0,
            effective_gain: 0.0,
            effective_q: 1.0,
        }
    }

    fn reset(&mut self) {
        self.state.reset();
        self.detector.reset();
        self.harmonics.reset();
        self.smoothed_dyn_l = 0.0;
        self.smoothed_dyn_r = 0.0;
        self.ctl_dyn = (0.0, 0.0);
    }
}

pub struct DynamicEq {
    sample_rate: f32,
    pub params: DynamicEqParams,
    bands: Vec<BandRuntime>,
    hp_cascade: FilterCascade,
    lp_cascade: FilterCascade,
    hp_state: StereoCascadeState,
    lp_state: StereoCascadeState,
    // Auto-listen audition bandpass filter
    listen_coeffs: BiquadCoeffs,
    listen_l: BiquadState,
    listen_r: BiquadState,
    // Modulator runtime states
    mod_phases: [f32; NUM_EQ_MODS],
    mod_rand_vals: [f32; NUM_EQ_MODS],
    mod_follower: f32,
    rng: Rng,
    // AGC RMS trackers
    agc_in_sq: f32,
    agc_out_sq: f32,
    agc_gain: f32,
    // Control sub-block counter (updates filter coefficients every 16 samples -> zero zipper + fast!)
    ctrl_counter: usize,
    // Block-constant gains and one-pole coefficients, refreshed on the control tick
    ctl_fol_fast_c: f32,
    ctl_fol_slow_c: f32,
    ctl_dyn_smooth_c: f32,
    ctl_agc_c: f32,
    /// Edges, bands and saturation run at `os_a.factor()` times the sample rate: 4 with ANALOG on, 2 with
    /// SATURATION alone, else 1.
    os_a: Oversampler,
    os_b: Oversampler,
    // Analyzer & Automatic Equalizer
    pub analyzer: AutoEqAnalyzer,
    // Live Telemetry arrays for UI
    pub static_curve_db: [f32; SPEC_BINS],
    pub dynamic_curve_db: [f32; SPEC_BINS],
    /// Static then live curve of the right / side channel; the two above are left / mid.
    pub curve_rs_db: [f32; 2 * SPEC_BINS],
    /// Log-spaced analysis frequencies of the 128 curve bins (20 Hz..20 kHz), computed once.
    spec_freqs: [f32; SPEC_BINS],
    pub band_dyn_gain_db: [f32; NUM_EQ_BANDS],
    pub band_eff_freq_hz: [f32; NUM_EQ_BANDS],
    pub band_det_level_db: [f32; NUM_EQ_BANDS],
    pub meter_in_l: f32,
    pub meter_in_r: f32,
    pub meter_out_l: f32,
    pub meter_out_r: f32,
    pub total_gr_db: f32,
    /// Per-band sidechain key from the shared source list (0 = band input as before).
    pub sc_src: [u8; NUM_EQ_BANDS],
    pub sc_key: [[f32; 2]; NUM_EQ_BANDS],
    pub sc_level: [bool; NUM_EQ_BANDS],
    pub sc_listen: u8,
    /// Bands whose params the synth matrix drives: their filters are redesigned every sample.
    pub mod_band_mask: u8,
    /// Edge HP/LP or auto-listen driven by the matrix: redesigned every sample.
    pub mod_edges: bool,
    /// Bands whose on switch the matrix drives: they fade in and out instead of switching.
    pub mod_on_mask: u8,
    /// Compute `mod_src` every sample.
    pub mod_src_used: bool,
    /// Matrix sources, 0..1: band gain reduction (7), band detector level (7), input level.
    pub mod_src: [f32; EQ_MOD_SOURCES],
    on_fade: [f32; NUM_EQ_BANDS],
    eqm_freq_override: [Option<f32>; NUM_EQ_BANDS],
    eqm_freq_st: [f32; NUM_EQ_BANDS],
    eqm_gain_db: [f32; NUM_EQ_BANDS],
    eqm_dyn_db: [f32; NUM_EQ_BANDS],
    eqm_q_mul: [f32; NUM_EQ_BANDS],
    /// Control inputs of the last control tick, reused when params change between ticks.
    ctl_pitch_hz: f32,
    ctl_shift_st: f32,
    ctl_freq_st: [f32; NUM_EQ_BANDS],
    ctl_gain_db: [f32; NUM_EQ_BANDS],
    ctl_dyn_db: [f32; NUM_EQ_BANDS],
}

const EQ_ON_FADE_S: f32 = 0.005;
pub const AUTO_EQUALIZE: u8 = 0;
pub const AUTO_SEPARATE: u8 = 1;
pub const AUTO_REMOVE_RESONANCES: u8 = 2;
pub const EQ_MOD_SOURCES: usize = 2 * NUM_EQ_BANDS + 1;
/// Detector level source: -60 dB maps to 0, 0 dB to 1.
pub const EQ_SRC_FLOOR_DB: f32 = -60.0;

impl DynamicEq {
    pub fn new(sample_rate: f32) -> Self {
        let mut spec_freqs = [0.0_f32; SPEC_BINS];
        for (bin, f) in spec_freqs.iter_mut().enumerate() {
            *f = norm_to_freq(bin as f32 / (SPEC_BINS - 1) as f32);
        }
        let mut eq = Self {
            sample_rate: sample_rate.max(8000.0),
            params: DynamicEqParams::default(),
            bands: (0..NUM_EQ_BANDS).map(|_| BandRuntime::new()).collect(),
            hp_cascade: FilterCascade::default(),
            lp_cascade: FilterCascade::default(),
            hp_state: StereoCascadeState::default(),
            lp_state: StereoCascadeState::default(),
            listen_coeffs: BiquadCoeffs::bypass(),
            listen_l: BiquadState::default(),
            listen_r: BiquadState::default(),
            mod_phases: [0.0; NUM_EQ_MODS],
            mod_rand_vals: [0.0; NUM_EQ_MODS],
            mod_follower: 0.0,
            rng: Rng::new(0x51A7_E021),
            agc_in_sq: 1e-4,
            agc_out_sq: 1e-4,
            agc_gain: 1.0,
            sc_src: [0; NUM_EQ_BANDS],
            sc_key: [[0.0; 2]; NUM_EQ_BANDS],
            sc_level: [false; NUM_EQ_BANDS],
            sc_listen: 0,
            ctrl_counter: 0,
            ctl_fol_fast_c: 0.0,
            ctl_fol_slow_c: 0.0,
            ctl_dyn_smooth_c: 0.0,
            ctl_agc_c: 0.0,
            os_a: Oversampler::new(),
            os_b: Oversampler::new(),
            analyzer: AutoEqAnalyzer::new(sample_rate),
            static_curve_db: [0.0; SPEC_BINS],
            dynamic_curve_db: [0.0; SPEC_BINS],
            curve_rs_db: [0.0; 2 * SPEC_BINS],
            spec_freqs,
            band_dyn_gain_db: [0.0; NUM_EQ_BANDS],
            band_eff_freq_hz: [55.0, 120.0, 260.0, 650.0, 1600.0, 4200.0, 9500.0],
            band_det_level_db: [-96.0; NUM_EQ_BANDS],
            meter_in_l: 0.0,
            meter_in_r: 0.0,
            meter_out_l: 0.0,
            meter_out_r: 0.0,
            total_gr_db: 0.0,
            mod_band_mask: 0,
            mod_edges: false,
            mod_on_mask: 0,
            mod_src_used: false,
            mod_src: [0.0; EQ_MOD_SOURCES],
            on_fade: [1.0; NUM_EQ_BANDS],
            eqm_freq_override: [None; NUM_EQ_BANDS],
            eqm_freq_st: [0.0; NUM_EQ_BANDS],
            eqm_gain_db: [0.0; NUM_EQ_BANDS],
            eqm_dyn_db: [0.0; NUM_EQ_BANDS],
            eqm_q_mul: [1.0; NUM_EQ_BANDS],
            ctl_pitch_hz: 55.0,
            ctl_shift_st: 0.0,
            ctl_freq_st: [0.0; NUM_EQ_BANDS],
            ctl_gain_db: [0.0; NUM_EQ_BANDS],
            ctl_dyn_db: [0.0; NUM_EQ_BANDS],
        };
        eq.recompute_all_filters(55.0, 0.0, &[0.0; 7], &[0.0; 7], &[0.0; 7]);
        eq.update_curve_telemetry();
        eq
    }

    pub fn set_sample_rate(&mut self, sr: f32) {
        self.sample_rate = sr.max(8000.0);
        self.analyzer.set_sample_rate(self.sample_rate);
        self.update_control_rate();
    }

    pub fn reset(&mut self) {
        for b in &mut self.bands {
            b.reset();
        }
        self.hp_state.reset();
        self.lp_state.reset();
        self.listen_l.reset();
        self.listen_r.reset();
        self.os_a.reset();
        self.os_b.reset();
        self.agc_in_sq = 1e-4;
        self.agc_out_sq = 1e-4;
        self.agc_gain = 1.0;
    }

    /// Apply the Nonlinear Gain curve (emphasizes fine mastering tweaks near 0 dB).
    #[inline(always)]
    fn apply_nonlinear_gain(gain_db: f32, nl_amt: f32) -> f32 {
        if nl_amt <= 1e-4 {
            return gain_db;
        }
        let norm = (gain_db / 24.0).clamp(-1.0, 1.0);
        let curved = norm.signum() * norm.abs().powf(1.0 + nl_amt * 1.4) * 24.0;
        gain_db * (1.0 - nl_amt) + curved * nl_amt
    }

    /// Key of the competing source for SEPARATE: the first band sidechain source that is set, 0 when none is.
    pub fn separate_key(&self) -> u8 {
        self.sc_src.iter().copied().find(|&k| k != 0).unwrap_or(0)
    }

    /// Whether automatic equalizer action `action` can run (see `trigger_auto_eq`): EQUALIZE needs a source
    /// and a target, SEPARATE also a band sidechain key to hear the competing source, REMOVE RESONANCES
    /// is always ready.
    pub fn auto_eq_ready(&self, action: u8) -> bool {
        self.auto_eq_ready_keyed(action, self.separate_key())
    }

    /// `auto_eq_ready` with `key` as the competing source SEPARATE would use (0 none).
    pub fn auto_eq_ready_keyed(&self, action: u8, key: u8) -> bool {
        let a = &self.analyzer;
        match action {
            AUTO_EQUALIZE => a.source_has_data && a.target_has_data,
            AUTO_SEPARATE => a.source_has_data && a.target_has_data && key != 0,
            AUTO_REMOVE_RESONANCES => true,
            _ => false,
        }
    }

    /// Execute Automatic Equalizer actions: `AUTO_EQUALIZE` (match Target -> Source), `AUTO_SEPARATE`
    /// (unmask: dynamic cuts keyed by the competing source), `AUTO_REMOVE_RESONANCES`. An action that is
    /// not ready changes nothing; returns whether it ran.
    pub fn trigger_auto_eq(&mut self, action: u8) -> bool {
        if !self.auto_eq_ready(action) {
            return false;
        }
        let solved = match action {
            AUTO_EQUALIZE => self.analyzer.solve_equalize(),
            AUTO_SEPARATE => self.analyzer.solve_separate(),
            _ => self.analyzer.solve_remove_resonances(),
        };
        let key = self.separate_key();
        // Reset all bands cleanly, then populate solved bands
        for (i, b) in self.params.bands.iter_mut().enumerate() {
            if let Some(sb) = solved.get(i) {
                b.enabled = true;
                b.filter_type = sb.filter_type;
                b.freq_hz = sb.freq_hz;
                b.q = sb.q;
                b.gain_db = sb.gain_db;
                b.slope = 1;
                b.dynamics.enabled = true;
                b.dynamics.dynamic_gain_db = sb.dyn_gain_db;
                b.dynamics.threshold_db = sb.threshold_db;
                b.dynamics.mode = if action == AUTO_EQUALIZE {
                    detector::DetectorMode::FilteredCompensated
                } else {
                    detector::DetectorMode::Filtered
                };
                match action {
                    AUTO_SEPARATE => {
                        b.dynamics.shape = detector::TransferShape::Logarithmic;
                        b.dynamics.input_tap = false;
                        self.sc_src[i] = key;
                    }
                    AUTO_EQUALIZE => {
                        // Undo the detector configuration SEPARATE left on these bands.
                        b.dynamics.shape = detector::TransferShape::Squared;
                        b.dynamics.input_tap = false;
                        self.sc_src[i] = 0;
                    }
                    _ => self.sc_src[i] = 0,
                }
            } else {
                b.enabled = false;
                b.gain_db = 0.0;
                b.dynamics.dynamic_gain_db = 0.0;
                self.sc_src[i] = 0;
                self.sc_level[i] = false;
            }
        }
        self.refresh_eq_curves();
        true
    }

    /// Redesigns every filter from the current params with the pitch, matrix offsets, modulator
    /// positions and dynamic gains of the last control tick, then updates the curve telemetry.
    pub fn refresh_eq_curves(&mut self) {
        self.redesign_all(false);
        self.update_curve_telemetry();
    }

    /// Swap static Gain and Dynamic Gain across all bands.
    pub fn swap_all_gains(&mut self) {
        for b in &mut self.params.bands {
            std::mem::swap(&mut b.gain_db, &mut b.dynamics.dynamic_gain_db);
        }
        self.refresh_eq_curves();
    }

    /// Invert static Gain across all bands.
    pub fn invert_all_gains(&mut self) {
        for b in &mut self.params.bands {
            b.gain_db = -b.gain_db;
        }
        self.refresh_eq_curves();
    }

    /// Reset all EQ bands to neutral while preserving global EQ parameters (HP/LP/M-S/SoftSat/Analog/Modulators).
    pub fn reset_bands(&mut self) {
        self.params.bands = DynamicEqParams::default().bands;
        for b in &mut self.params.bands {
            b.enabled = false;
            b.gain_db = 0.0;
            b.dynamics.dynamic_gain_db = 0.0;
        }
        self.params.bands[0].enabled = true;
        for b in &mut self.bands {
            b.reset();
        }
        self.refresh_eq_curves();
    }

    /// Recompute biquad filter cascades every 16 samples using live dynamic gains + pitch tracking + synth mod matrix!
    #[allow(clippy::too_many_arguments)]
    fn recompute_all_filters(
        &mut self,
        tracked_pitch_hz: f32,
        synth_shift_mod_st: f32,
        synth_band_freq_st: &[f32; NUM_EQ_BANDS],
        synth_band_gain_db: &[f32; NUM_EQ_BANDS],
        synth_band_dyn_db: &[f32; NUM_EQ_BANDS],
    ) {
        self.ctl_pitch_hz = tracked_pitch_hz;
        self.ctl_shift_st = synth_shift_mod_st;
        self.ctl_freq_st = *synth_band_freq_st;
        self.ctl_gain_db = *synth_band_gain_db;
        self.ctl_dyn_db = *synth_band_dyn_db;
        self.redesign_all(true);
    }

    /// Refresh the block-constant one-pole coefficients reused by every sample.
    /// Called from the 16-sample control tick (and whenever filters are redesigned).
    /// Input/output gain and dry/wet stay per-sample: the mod matrix can reach them.
    fn update_control_rate(&mut self) {
        let sr = self.sample_rate;
        let fol_fast_c = ms_to_coeff(8.0, sr);
        let fol_slow_c = ms_to_coeff(90.0, sr);
        let dyn_smooth_c = ms_to_coeff(1.8, sr);
        let agc_c = ms_to_coeff(180.0, sr);
        self.ctl_fol_fast_c = fol_fast_c;
        self.ctl_fol_slow_c = fol_slow_c;
        self.ctl_dyn_smooth_c = dyn_smooth_c;
        self.ctl_agc_c = agc_c;
    }

    /// Rate the edge and band filters run at: the sample rate times the oversampling factor.
    pub fn processing_rate(&self) -> f32 {
        self.sample_rate * self.os_a.factor() as f32
    }

    /// Oversampling factor of the nonlinear stages: 4 with ANALOG on, 2 with SATURATION alone, else 1.
    pub fn oversampling(&self) -> usize {
        self.os_a.factor()
    }

    /// `tick`: a control tick that advances the modulators and takes the latest dynamic gains.
    fn redesign_all(&mut self, tick: bool) {
        let sr = self.sample_rate;
        let os = if self.params.analog > 1e-4 {
            4
        } else if self.params.soft_saturation > 1e-4 {
            2
        } else {
            1
        };
        self.os_a.set_factor(os);
        self.os_b.set_factor(os);
        self.update_control_rate();
        let dt = if tick { 16.0 / sr } else { 0.0 };
        let tracked_pitch_hz = self.ctl_pitch_hz;
        self.analyzer.smoothness_pct = self.params.smoothness_pct;

        // Tick the 4 dedicated modulators!
        let mut mod_freq_override = [None::<f32>; NUM_EQ_BANDS];
        let mut mod_freq_st = [0.0_f32; NUM_EQ_BANDS];
        let mut mod_gain_db = [0.0_f32; NUM_EQ_BANDS];
        let mut mod_dyn_db = [0.0_f32; NUM_EQ_BANDS];
        let mut mod_q_mul = [1.0_f32; NUM_EQ_BANDS];

        for m in 0..NUM_EQ_MODS {
            let mp = self.params.mods[m];
            if !mp.enabled || mp.mode == EqModMode::Off {
                continue;
            }
            let b_idx = mp.target_band.min(NUM_EQ_BANDS - 1);
            match mp.mode {
                EqModMode::PitchTrack => {
                    // Direct Pitch Tracking: locks target band frequency to played bass pitch + semitone offset!
                    let target_hz = (tracked_pitch_hz * semitones_to_ratio(mp.pitch_offset_st)).clamp(22.0, sr * 0.44);
                    let base_f = self.params.bands[b_idx].freq_hz;
                    if mp.target_param == EqModTarget::BandFreq {
                        let mix = mp.depth.abs().clamp(0.0, 1.0);
                        // Geometric interpolation in log-frequency space
                        let log_f = base_f.log2() * (1.0 - mix) + target_hz.log2() * mix;
                        mod_freq_override[b_idx] = Some(2.0_f32.powf(log_f));
                    } else {
                        // Key tracking: distance of the pitch from the band, full scale at two octaves.
                        let v = (0.5 * (target_hz / base_f.max(1.0)).log2()).clamp(-1.0, 1.0) * mp.depth;
                        apply_mod_target(
                            mp.target_param,
                            b_idx,
                            v,
                            &mut mod_freq_st,
                            &mut mod_gain_db,
                            &mut mod_dyn_db,
                            &mut mod_q_mul,
                        );
                    }
                }
                EqModMode::Lfo => {
                    self.mod_phases[m] = (self.mod_phases[m] + mp.rate_hz.clamp(0.05, 25.0) * dt).fract();
                    let v = (TAU * self.mod_phases[m]).sin() * mp.depth;
                    apply_mod_target(
                        mp.target_param,
                        b_idx,
                        v,
                        &mut mod_freq_st,
                        &mut mod_gain_db,
                        &mut mod_dyn_db,
                        &mut mod_q_mul,
                    );
                }
                EqModMode::Follower => {
                    let v = (self.mod_follower * 2.5).clamp(0.0, 1.0) * mp.depth;
                    apply_mod_target(
                        mp.target_param,
                        b_idx,
                        v,
                        &mut mod_freq_st,
                        &mut mod_gain_db,
                        &mut mod_dyn_db,
                        &mut mod_q_mul,
                    );
                }
                EqModMode::Random => {
                    self.mod_phases[m] += mp.rate_hz.clamp(0.1, 20.0) * dt;
                    if self.mod_phases[m] >= 1.0 {
                        self.mod_phases[m] = self.mod_phases[m].fract();
                        self.mod_rand_vals[m] = self.rng.next_bipolar();
                    }
                    let v = self.mod_rand_vals[m] * mp.depth;
                    apply_mod_target(
                        mp.target_param,
                        b_idx,
                        v,
                        &mut mod_freq_st,
                        &mut mod_gain_db,
                        &mut mod_dyn_db,
                        &mut mod_q_mul,
                    );
                }
                EqModMode::Off => {}
            }
        }

        self.eqm_freq_override = mod_freq_override;
        self.eqm_freq_st = mod_freq_st;
        self.eqm_gain_db = mod_gain_db;
        self.eqm_dyn_db = mod_dyn_db;
        self.eqm_q_mul = mod_q_mul;
        self.recompute_edges();
        let (shift, f_st, g_db, d_db) = (self.ctl_shift_st, self.ctl_freq_st, self.ctl_gain_db, self.ctl_dyn_db);
        let mut total_gr = 0.0_f32;
        for i in 0..NUM_EQ_BANDS {
            total_gr += self.recompute_band(i, shift, &f_st, &g_db, &d_db, tick);
        }
        self.total_gr_db = total_gr.clamp(-36.0, 36.0);
    }

    fn recompute_edges(&mut self) {
        let sr = self.sample_rate;
        let psr = self.processing_rate();
        self.hp_cascade = if self.params.hp_enabled {
            design_edge_filter(true, self.params.hp_freq_hz, self.params.hp_slope_db, psr)
        } else {
            FilterCascade::default()
        };
        self.lp_cascade = if self.params.lp_enabled {
            design_edge_filter(false, self.params.lp_freq_hz, self.params.lp_slope_db, psr)
        } else {
            FilterCascade::default()
        };

        // Auto-listen audition filter
        if self.params.auto_listen_active {
            self.listen_coeffs = design_biquad(
                EqFilterType::BandPass,
                self.params.auto_listen_freq_hz,
                self.params.auto_listen_q.clamp(0.5, 16.0),
                0.0,
                sr,
            );
        }
    }

    /// Redesigns band `i` from the params, the EQ's own modulators and the synth matrix; returns its dynamic gain.
    fn recompute_band(
        &mut self,
        i: usize,
        synth_shift_mod_st: f32,
        synth_band_freq_st: &[f32; NUM_EQ_BANDS],
        synth_band_gain_db: &[f32; NUM_EQ_BANDS],
        synth_band_dyn_db: &[f32; NUM_EQ_BANDS],
        fresh_dyn: bool,
    ) -> f32 {
        let sr = self.sample_rate;
        let psr = self.processing_rate();
        let global_shift_ratio = semitones_to_ratio(self.params.shift_st + synth_shift_mod_st);
        let (mod_freq_override, mod_freq_st, mod_gain_db, mod_dyn_db, mod_q_mul) = (
            &self.eqm_freq_override,
            &self.eqm_freq_st,
            &self.eqm_gain_db,
            &self.eqm_dyn_db,
            &self.eqm_q_mul,
        );
        let nl = self.params.nonlinear_gain;
        let dw = self.params.dry_wet.clamp(0.0, 1.0);
        if self.mod_on_mask & (1 << i) == 0 {
            self.on_fade[i] = if self.params.bands[i].enabled { 1.0 } else { 0.0 };
        }
        {
            let bp = self.params.bands[i];
            let rt = &mut self.bands[i];
            if !bp.enabled && self.on_fade[i] <= 0.0 {
                rt.static_cascade.stages = 0;
                rt.live_cascade_l.stages = 0;
                rt.live_cascade_r.stages = 0;
                self.band_dyn_gain_db[i] = 0.0;
                self.band_eff_freq_hz[i] = bp.freq_hz;
                self.band_det_level_db[i] = -96.0;
                return 0.0;
            }

            let base_f = mod_freq_override[i].unwrap_or(bp.freq_hz);
            let eff_f = (base_f * global_shift_ratio * semitones_to_ratio(mod_freq_st[i] + synth_band_freq_st[i]))
                .clamp(18.0, sr * 0.45);
            let eff_q = (bp.q * mod_q_mul[i]).clamp(0.1, 18.0);
            let raw_static_g = bp.gain_db + mod_gain_db[i] + synth_band_gain_db[i];
            // Dry/Wet scales Peak & Shelf gain cleanly in normal mode!
            let eff_static_g = Self::apply_nonlinear_gain(raw_static_g, nl) * dw;

            let mut eff_dyn_p = bp.dynamics;
            eff_dyn_p.dynamic_gain_db =
                (bp.dynamics.dynamic_gain_db + mod_dyn_db[i] + synth_band_dyn_db[i]).clamp(-24.0, 24.0);
            rt.effective_dyn = eff_dyn_p;

            rt.detector
                .update_filters(bp.filter_type, eff_f, eff_q, &rt.effective_dyn, sr);

            if fresh_dyn {
                rt.ctl_dyn = (rt.smoothed_dyn_l, rt.smoothed_dyn_r);
            }
            let dyn_l = rt.ctl_dyn.0 * dw;
            let dyn_r = rt.ctl_dyn.1 * dw;
            let avg_dyn = 0.5 * (dyn_l + dyn_r);

            rt.effective_freq = eff_f;
            rt.effective_gain = eff_static_g;
            rt.effective_q = eff_q;

            rt.static_cascade = design_masf_band(bp.filter_type, eff_f, eff_q, eff_static_g, bp.slope, psr);
            rt.live_cascade_l = design_masf_band(bp.filter_type, eff_f, eff_q, eff_static_g + dyn_l, bp.slope, psr);
            rt.live_cascade_r = if (dyn_l - dyn_r).abs() < 0.05 {
                rt.live_cascade_l
            } else {
                design_masf_band(bp.filter_type, eff_f, eff_q, eff_static_g + dyn_r, bp.slope, psr)
            };

            rt.harmonics.update(
                eff_f,
                eff_q,
                eff_static_g,
                avg_dyn,
                bp.filter_type,
                &bp.harmonics,
                &eff_dyn_p,
                sr,
                psr,
            );

            self.band_dyn_gain_db[i] = avg_dyn;
            self.band_eff_freq_hz[i] = eff_f;
            self.band_det_level_db[i] = rt.detector.current_level_db;
            avg_dyn
        }
    }

    /// Process a stereo sample through the full signal chain.
    #[allow(clippy::too_many_arguments)]
    #[inline(always)]
    pub fn process_sample(
        &mut self,
        in_l: f32,
        in_r: f32,
        tracked_pitch_hz: f32,
        synth_shift_mod_st: f32,
        synth_band_freq_st: &[f32; NUM_EQ_BANDS],
        synth_band_gain_db: &[f32; NUM_EQ_BANDS],
        synth_band_dyn_db: &[f32; NUM_EQ_BANDS],
    ) -> (f32, f32) {
        let sr = self.sample_rate;

        if !self.params.enabled || self.params.dry_wet <= 1e-4 {
            if self.mod_src_used {
                self.mod_src = [0.0; EQ_MOD_SOURCES];
            }
            self.analyzer.push_input(0.5 * (in_l + in_r));
            self.analyzer.push_sample(0.5 * (in_l + in_r));
            self.update_meters(in_l, in_r, in_l, in_r);
            return (in_l, in_r);
        }

        // Control-rate coefficient update (every 16 samples)
        if self.ctrl_counter == 0 {
            self.recompute_all_filters(
                tracked_pitch_hz,
                synth_shift_mod_st,
                synth_band_freq_st,
                synth_band_gain_db,
                synth_band_dyn_db,
            );
        } else if self.mod_band_mask != 0 || self.mod_edges {
            if self.mod_edges {
                self.recompute_edges();
            }
            if self.mod_band_mask != 0 {
                for i in 0..NUM_EQ_BANDS {
                    if self.mod_band_mask & (1 << i) != 0 {
                        self.recompute_band(
                            i,
                            synth_shift_mod_st,
                            synth_band_freq_st,
                            synth_band_gain_db,
                            synth_band_dyn_db,
                            true,
                        );
                    }
                }
                self.total_gr_db = self.band_dyn_gain_db.iter().sum::<f32>().clamp(-36.0, 36.0);
            }
        }
        self.ctrl_counter = (self.ctrl_counter + 1) & 15;
        if self.mod_on_mask != 0 {
            let step = 1.0 / (EQ_ON_FADE_S * sr);
            for i in 0..NUM_EQ_BANDS {
                if self.mod_on_mask & (1 << i) != 0 {
                    let f = &mut self.on_fade[i];
                    *f = if self.params.bands[i].enabled {
                        (*f + step).min(1.0)
                    } else {
                        (*f - step).max(0.0)
                    };
                }
            }
        }

        // Input gain (affects dynamics detectors)
        let in_g = db_to_lin(self.params.input_gain_db);
        let x0_l = in_l * in_g;
        let x0_r = in_r * in_g;

        // Track input level for Follower modulator & AGC
        self.analyzer.push_input(0.5 * (x0_l + x0_r));
        let mag_in = x0_l.abs().max(x0_r.abs());
        let fol_c = if mag_in > self.mod_follower {
            self.ctl_fol_fast_c
        } else {
            self.ctl_fol_slow_c
        };
        self.mod_follower = flush_denormal(mag_in + fol_c * (self.mod_follower - mag_in));

        // Auto-Listen mode: solo bandpass around cursor/dragged band!
        if self.params.auto_listen_active {
            let yl = self.listen_l.process(x0_l, &self.listen_coeffs);
            let yr = self.listen_r.process(x0_r, &self.listen_coeffs);
            self.analyzer.push_sample(0.5 * (yl + yr));
            self.update_meters(x0_l, x0_r, yl, yr);
            return (yl * 1.4, yr * 1.4);
        }

        // Encode to Mid/Side if ms_mode enabled
        let (ch_a, ch_b) = if self.params.ms_mode {
            (0.5 * (x0_l + x0_r), 0.5 * (x0_l - x0_r))
        } else {
            (x0_l, x0_r)
        };
        let orig_a = ch_a;
        let orig_b = ch_b;

        let ua = self.os_a.up(ch_a);
        let ub = self.os_b.up(ch_b);
        let (mut ya, mut yb) = ([0.0_f32; MAX_OVERSAMPLING], [0.0_f32; MAX_OVERSAMPLING]);
        let (mut listen, mut level_listen) = (None, false);
        for s in 0..self.os_a.factor() {
            let (a, b, l, lv) = self.run_chain(ua[s], ub[s], orig_a, orig_b, s == 0);
            if s == 0 {
                (listen, level_listen) = (l, lv);
            }
            (ya[s], yb[s]) = self.decode_and_saturate(a, b);
        }
        let (mut out_l, mut out_r) = (self.os_a.down(ya), self.os_b.down(yb));
        if self.mod_src_used {
            for i in 0..NUM_EQ_BANDS {
                let rt = &self.bands[i];
                let on = self.params.bands[i].enabled || self.on_fade[i] > 0.0;
                let range = rt.effective_dyn.dynamic_gain_db.abs();
                self.mod_src[i] = if on && range > 1e-3 {
                    (0.5 * (rt.smoothed_dyn_l + rt.smoothed_dyn_r)).abs().min(range) / range
                } else {
                    0.0
                };
                self.mod_src[NUM_EQ_BANDS + i] = if on && rt.effective_dyn.enabled {
                    ((rt.detector.current_level_db - EQ_SRC_FLOOR_DB) / -EQ_SRC_FLOOR_DB).clamp(0.0, 1.0)
                } else {
                    0.0
                };
            }
            let lvl = crate::math::lin_to_db(self.mod_follower);
            self.mod_src[2 * NUM_EQ_BANDS] = ((lvl - EQ_SRC_FLOOR_DB) / -EQ_SRC_FLOOR_DB).clamp(0.0, 1.0);
        }

        if let Some((a, b)) = listen {
            let (yl, yr) = if self.params.ms_mode && !level_listen {
                (a + b, a - b)
            } else {
                (a, b)
            };
            self.analyzer.push_sample(0.5 * (yl + yr));
            self.update_meters(x0_l, x0_r, yl, yr);
            return (yl, yr);
        }

        // Automatic Gain Compensation (AGC)
        if self.params.agc_enabled {
            let c = self.ctl_agc_c;
            let in_e = 0.5 * (x0_l * x0_l + x0_r * x0_r);
            let out_e = 0.5 * (out_l * out_l + out_r * out_r);
            self.agc_in_sq = flush_denormal(in_e + c * (self.agc_in_sq - in_e));
            self.agc_out_sq = flush_denormal(out_e + c * (self.agc_out_sq - out_e));
            if self.agc_out_sq > 1e-6 && self.agc_in_sq > 1e-6 {
                let target_g = (self.agc_in_sq / self.agc_out_sq).sqrt().clamp(0.25, 4.0);
                self.agc_gain += 0.0005 * (target_g - self.agc_gain);
            }
            out_l *= self.agc_gain;
            out_r *= self.agc_gain;
        }

        // Output Gain (scaled by dry/wet)
        let out_g = db_to_lin(self.params.output_gain_db * self.params.dry_wet);
        out_l = sanitize(out_l * out_g);
        out_r = sanitize(out_r * out_g);

        // Safety Limiter (prevents speaker/ear damage from extreme boosts or resonances!)
        if self.params.safety_limiter {
            out_l = soft_safety_limit(out_l);
            out_r = soft_safety_limit(out_r);
        }

        self.analyzer.push_sample(0.5 * (out_l + out_r));
        self.update_meters(x0_l, x0_r, out_l, out_r);
        (out_l, out_r)
    }

    /// Edge filters and the band chain for one sample at the processing rate. `detect`: this sample also
    /// runs the detectors (the first of the two samples when oversampled). Returns the chain output and the
    /// sidechain LISTEN signal.
    #[inline(always)]
    fn run_chain(
        &mut self,
        mut ch_a: f32,
        mut ch_b: f32,
        orig_a: f32,
        orig_b: f32,
        detect: bool,
    ) -> (f32, f32, Option<(f32, f32)>, bool) {
        let sr = self.sample_rate;
        let analog = self.params.analog;
        // Edge High-Pass (also serves as DC blocker) & Low-Pass
        if self.hp_cascade.stages > 0 {
            let (a, b) = self
                .hp_state
                .process_stereo(ch_a, ch_b, &self.hp_cascade, 0.0, true, true);
            ch_a = a;
            ch_b = b;
        }
        if self.lp_cascade.stages > 0 {
            let (a, b) = self
                .lp_state
                .process_stereo(ch_a, ch_b, &self.lp_cascade, 0.0, true, true);
            ch_a = a;
            ch_b = b;
        }

        // Process 7 Dynamic EQ bands serially!
        let dyn_smooth_c = self.ctl_dyn_smooth_c;
        let mut listen: Option<(f32, f32)> = None;
        let mut level_listen = false;
        for i in 0..NUM_EQ_BANDS {
            let bp = &self.params.bands[i];
            let fade = self.on_fade[i];
            if !bp.enabled && fade <= 0.0 {
                continue;
            }
            let (pre_a, pre_b) = (ch_a, ch_b);
            let rt = &mut self.bands[i];

            // Select detector source: Pre-EQ Input or the serial chain
            let level_key = self.sc_level[i] && self.sc_src[i] != 0;
            let (det_a, det_b) = if self.sc_src[i] != 0 {
                let [kl, kr] = self.sc_key[i];
                if self.params.ms_mode && !level_key {
                    (0.5 * (kl + kr), 0.5 * (kl - kr))
                } else {
                    (kl, kr)
                }
            } else if bp.dynamics.input_tap {
                (orig_a, orig_b)
            } else {
                (ch_a, ch_b)
            };

            if detect {
                let mut dp = rt.effective_dyn;
                if level_key {
                    dp.mode = crate::dynamic_eq::detector::DetectorMode::EntireSpectrum;
                    dp.bp_enabled = false;
                    dp.rms_ms = 0.0;
                }
                let (raw_dl, raw_dr) = rt.detector.process_sample(det_a, det_b, &dp, sr);
                if self.sc_listen & (1 << i) != 0 {
                    if !BandDetector::is_active(&dp) {
                        rt.detector.detector_input(det_a, det_b, &dp, sr);
                    }
                    listen = Some(rt.detector.last_det);
                    level_listen = level_key;
                }
                rt.smoothed_dyn_l = flush_denormal(raw_dl + dyn_smooth_c * (rt.smoothed_dyn_l - raw_dl));
                rt.smoothed_dyn_r = flush_denormal(raw_dr + dyn_smooth_c * (rt.smoothed_dyn_r - raw_dr));
            }

            let do_a = bp.channel != BandChannel::RightOrSide;
            let do_b = bp.channel != BandChannel::LeftOrMid;

            if do_a && rt.live_cascade_l.stages > 0 {
                let (next_a, _) = rt
                    .state
                    .process_stereo(ch_a, 0.0, &rt.live_cascade_l, analog, true, false);
                ch_a = next_a;
            }
            if do_b && rt.live_cascade_r.stages > 0 {
                let (_, next_b) = rt
                    .state
                    .process_stereo(0.0, ch_b, &rt.live_cascade_r, analog, false, true);
                ch_b = next_b;
            }

            // Per-band Harmonics clones!
            if BandHarmonics::is_active(&bp.harmonics) {
                let (ha, hb) = rt.harmonics.process_sample(
                    ch_a,
                    ch_b,
                    det_a,
                    det_b,
                    &bp.harmonics,
                    &rt.effective_dyn,
                    analog,
                    do_a,
                    do_b,
                    detect,
                    sr,
                );
                ch_a = ha;
                ch_b = hb;
            }
            if fade < 1.0 {
                ch_a = pre_a + (ch_a - pre_a) * fade;
                ch_b = pre_b + (ch_b - pre_b) * fade;
            }
        }
        (ch_a, ch_b, listen, level_listen)
    }

    /// Mid/Side decode and Soft Saturation, at the processing rate.
    #[inline(always)]
    fn decode_and_saturate(&self, ch_a: f32, ch_b: f32) -> (f32, f32) {
        let (mut out_l, mut out_r) = if self.params.ms_mode {
            (ch_a + ch_b, ch_a - ch_b)
        } else {
            (ch_a, ch_b)
        };
        if self.params.soft_saturation > 1e-4 {
            out_l = tube_saturate(out_l, self.params.soft_saturation);
            out_r = tube_saturate(out_r, self.params.soft_saturation);
        }
        (out_l, out_r)
    }

    #[inline(always)]
    fn update_meters(&mut self, in_l: f32, in_r: f32, out_l: f32, out_r: f32) {
        let decay = 0.9994_f32;
        self.meter_in_l = (self.meter_in_l * decay).max(in_l.abs());
        self.meter_in_r = (self.meter_in_r * decay).max(in_r.abs());
        self.meter_out_l = (self.meter_out_l * decay).max(out_l.abs());
        self.meter_out_r = (self.meter_out_r * decay).max(out_r.abs());
    }

    /// Recompute exact 128-point static & live-dynamic frequency response curves for the EQ Graph!
    /// Left / mid curves go to `static_curve_db` and `dynamic_curve_db`, right / side to `curve_rs_db`.
    pub fn update_curve_telemetry(&mut self) {
        let sr = self.processing_rate();
        for bin in 0..SPEC_BINS {
            let f = self.spec_freqs[bin];
            let mut edge = 0.0_f32;
            if self.hp_cascade.stages > 0 {
                edge += self.hp_cascade.mag_db(f, sr);
            }
            if self.lp_cascade.stages > 0 {
                edge += self.lp_cascade.mag_db(f, sr);
            }
            let (mut s_a, mut d_a, mut s_b, mut d_b) = (edge, edge, edge, edge);
            for i in 0..NUM_EQ_BANDS {
                let bp = &self.params.bands[i];
                if !bp.enabled {
                    continue;
                }
                let rt = &self.bands[i];
                let st = rt.static_cascade.mag_db(f, sr);
                let (mut h_s, mut h_d) = (0.0, 0.0);
                if BandHarmonics::is_active(&bp.harmonics) {
                    h_s = rt.harmonics.static_mag_db(f, sr);
                    h_d = rt.harmonics.mag_db(f, sr);
                }
                if bp.channel != BandChannel::RightOrSide {
                    s_a += st + h_s;
                    d_a += rt.live_cascade_l.mag_db(f, sr) + h_d;
                }
                if bp.channel != BandChannel::LeftOrMid {
                    s_b += st + h_s;
                    d_b += rt.live_cascade_r.mag_db(f, sr) + h_d;
                }
            }
            self.static_curve_db[bin] = s_a.clamp(-36.0, 36.0);
            self.dynamic_curve_db[bin] = d_a.clamp(-36.0, 36.0);
            self.curve_rs_db[bin] = s_b.clamp(-36.0, 36.0);
            self.curve_rs_db[SPEC_BINS + bin] = d_b.clamp(-36.0, 36.0);
        }
    }

    /// Fill `dst` (128 log bins, 20 Hz..20 kHz) with individual band `band_idx` static+dynamic dB curve.
    pub fn write_band_curve(&self, band_idx: usize, dst: &mut [f32]) {
        if dst.len() < SPEC_BINS {
            return;
        }
        if band_idx >= NUM_EQ_BANDS || !self.params.bands[band_idx].enabled {
            dst[..SPEC_BINS].fill(0.0);
            return;
        }
        let sr = self.processing_rate();
        let rt = &self.bands[band_idx];
        let ch = self.params.bands[band_idx].channel;
        let harm_active = BandHarmonics::is_active(&self.params.bands[band_idx].harmonics);
        let avg_lr = (rt.smoothed_dyn_l - rt.smoothed_dyn_r).abs() < 0.05;
        for (bin, slot) in dst.iter_mut().take(SPEC_BINS).enumerate() {
            let f = self.spec_freqs[bin];
            let mut db = match ch {
                BandChannel::LeftOrMid => rt.live_cascade_l.mag_db(f, sr),
                BandChannel::RightOrSide => rt.live_cascade_r.mag_db(f, sr),
                BandChannel::Both => {
                    if avg_lr {
                        rt.live_cascade_l.mag_db(f, sr)
                    } else {
                        0.5 * (rt.live_cascade_l.mag_db(f, sr) + rt.live_cascade_r.mag_db(f, sr))
                    }
                }
            };
            if harm_active {
                db += rt.harmonics.mag_db(f, sr);
            }
            *slot = db.clamp(-36.0, 36.0);
        }
    }
}

fn apply_mod_target(
    target: EqModTarget,
    band: usize,
    val: f32,
    freq_st: &mut [f32; NUM_EQ_BANDS],
    gain_db: &mut [f32; NUM_EQ_BANDS],
    dyn_db: &mut [f32; NUM_EQ_BANDS],
    q_mul: &mut [f32; NUM_EQ_BANDS],
) {
    match target {
        EqModTarget::BandFreq => freq_st[band] += val * 24.0,
        EqModTarget::BandGain => gain_db[band] += val * 18.0,
        EqModTarget::BandDynGain => dyn_db[band] += val * 18.0,
        EqModTarget::BandQ => q_mul[band] *= 2.0_f32.powf(val * 2.0),
    }
}

#[inline(always)]
fn soft_safety_limit(x: f32) -> f32 {
    if x.abs() <= 0.92 {
        x
    } else {
        let sign = x.signum();
        let excess = x.abs() - 0.92;
        sign * (0.92 + 0.075 * (excess / 0.075).tanh())
    }
}

/// How the synth matrix drives an EQ param that it reaches through `DynamicEqParams`
/// (shift, band frequency, gain and dynamic range have their own paths).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EqModSpec {
    Lin(f32, f32),
    Log(f32, f32),
    Toggle,
}

pub fn eq_mod_spec(id: u32) -> Option<EqModSpec> {
    use EqModSpec::*;
    Some(match id {
        401 | 405 | 406 | 408 => Lin(0.0, 1.0),
        403 | 404 => Lin(-24.0, 24.0),
        413 => Log(16.0, 2000.0),
        416 => Log(200.0, 20_000.0),
        419 => Log(20.0, 20_000.0),
        420 => Log(0.5, 16.0),
        410 | 411 | 412 | 415 => Toggle,
        500..=709 => match (id - 500) % 30 {
            4 => Log(0.1, 16.0),
            9 => Lin(-60.0, 0.0),
            10 => Lin(-24.0, 24.0),
            11 => Lin(0.0, 500.0),
            12 => Lin(0.0, 2000.0),
            13 | 17 => Lin(0.0, 1.0),
            14 => Lin(0.0, 100.0),
            15 => Lin(0.0, 200.0),
            16 => Lin(0.0, 50.0),
            23 => Log(20.0, 20_000.0),
            24 => Log(0.2, 16.0),
            25 => Lin(-1.0, 1.0),
            27 => Lin(1.0, 24.0),
            0 | 7 | 20 | 22 | 26 => Toggle,
            _ => return None,
        },
        720..=751 => match (id - 720) % 8 {
            4 => Log(0.05, 25.0),
            5 => Lin(-1.0, 1.0),
            6 => Lin(-24.0, 36.0),
            _ => return None,
        },
        _ => return None,
    })
}

impl DynamicEqParams {
    /// The continuous field behind EQ param `id` (see `eq_mod_spec`).
    pub fn mod_field(&mut self, id: u32) -> Option<&mut f32> {
        Some(match id {
            401 => &mut self.dry_wet,
            403 => &mut self.input_gain_db,
            404 => &mut self.output_gain_db,
            405 => &mut self.soft_saturation,
            406 => &mut self.analog,
            407 => &mut self.smoothness_pct,
            408 => &mut self.nonlinear_gain,
            413 => &mut self.hp_freq_hz,
            416 => &mut self.lp_freq_hz,
            419 => &mut self.auto_listen_freq_hz,
            420 => &mut self.auto_listen_q,
            500..=709 => {
                let b = &mut self.bands[((id - 500) / 30) as usize];
                match (id - 500) % 30 {
                    4 => &mut b.q,
                    9 => &mut b.dynamics.threshold_db,
                    10 => &mut b.dynamics.level_gain_db,
                    11 => &mut b.dynamics.attack_ms,
                    12 => &mut b.dynamics.release_ms,
                    13 => &mut b.dynamics.transient_mix,
                    14 => &mut b.dynamics.rms_ms,
                    15 => &mut b.dynamics.peak_hold_ms,
                    16 => &mut b.dynamics.detector_delay_ms,
                    17 => &mut b.dynamics.link_channels,
                    23 => &mut b.dynamics.bp_freq_hz,
                    24 => &mut b.dynamics.bp_q,
                    25 => &mut b.harmonics.depth,
                    27 => &mut b.harmonics.semitones,
                    _ => return None,
                }
            }
            720..=751 => {
                let m = &mut self.mods[((id - 720) / 8) as usize];
                match (id - 720) % 8 {
                    4 => &mut m.rate_hz,
                    5 => &mut m.depth,
                    6 => &mut m.pitch_offset_st,
                    _ => return None,
                }
            }
            _ => return None,
        })
    }

    /// The switch behind EQ param `id` (see `eq_mod_spec`).
    pub fn mod_flag(&mut self, id: u32) -> Option<&mut bool> {
        Some(match id {
            410 => &mut self.agc_enabled,
            411 => &mut self.safety_limiter,
            412 => &mut self.hp_enabled,
            415 => &mut self.lp_enabled,
            500..=709 => {
                let b = &mut self.bands[((id - 500) / 30) as usize];
                match (id - 500) % 30 {
                    0 => &mut b.enabled,
                    7 => &mut b.dynamics.enabled,
                    20 => &mut b.dynamics.input_tap,
                    22 => &mut b.dynamics.bp_enabled,
                    26 => &mut b.harmonics.linear,
                    _ => return None,
                }
            }
            _ => return None,
        })
    }

    /// Offsets param `id` by `off` (1.0 = the whole knob); a switch flips with hysteresis around its middle.
    pub fn apply_mod(&mut self, id: u32, off: f32) {
        match eq_mod_spec(id) {
            Some(EqModSpec::Lin(lo, hi)) => {
                if let Some(v) = self.mod_field(id) {
                    *v = (*v + off * (hi - lo)).clamp(lo, hi);
                }
            }
            Some(EqModSpec::Log(lo, hi)) => {
                if let Some(v) = self.mod_field(id) {
                    let r = (hi / lo).ln();
                    let t = ((v.max(lo) / lo).ln() / r + off).clamp(0.0, 1.0);
                    *v = lo * (t * r).exp();
                }
            }
            Some(EqModSpec::Toggle) | None => {}
        }
    }
}

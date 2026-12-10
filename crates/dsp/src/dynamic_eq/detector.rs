//! Per-band Dynamics Processor:
//! - Source selection: Band Signal / Pre-EQ Input
//! - Pre-filtering Mode: Filtered Compensated (pink-weighted), Filtered (raw band), Entire Spectrum
//! - Advanced Detector Band-Pass pre-filter
//! - Envelope Follower with Auto Opto-circuit or manual Attack/Release, RMS, Peak Hold, Detector Delay
//! - Transient / Sustain decoupling blend
//! - Transfer Shape: Linear / Squared / Logarithmic

use crate::dynamic_eq::filters::{design_biquad, BiquadCoeffs, BiquadState, EqFilterType};
use crate::math::{db_to_lin, flush_denormal, lin_to_db, ms_to_coeff};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum DetectorMode {
    FilteredCompensated = 0,
    Filtered = 1,
    EntireSpectrum = 2,
}

impl DetectorMode {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Filtered,
            2 => Self::EntireSpectrum,
            _ => Self::FilteredCompensated,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum TransferShape {
    Linear = 0,
    Squared = 1,
    Logarithmic = 2,
}

impl TransferShape {
    pub fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Linear,
            2 => Self::Logarithmic,
            _ => Self::Squared,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct BandDynamicsParams {
    pub enabled: bool,
    pub dynamic_gain_db: f32,   // -24..+24 dB
    pub threshold_db: f32,      // -60..0 dB
    pub level_gain_db: f32,     // -24..+24 dB (applied to level follower, balances transient mix)
    pub attack_ms: f32,         // <= 0.0 means Auto Opto! Otherwise 0.1..500 ms
    pub release_ms: f32,        // <= 0.0 means Auto Opto! Otherwise 1..2000 ms
    pub transient_mix: f32,     // 0..1 (0 = level follower, 1 = pure transient detector)
    pub rms_ms: f32,            // 0..100 ms (0 = peak detector)
    pub peak_hold_ms: f32,      // 0..200 ms
    pub detector_delay_ms: f32, // 0..50 ms
    pub link_channels: f32,     // 0..1
    pub mode: DetectorMode,
    pub input_tap: bool, // true = measure pre-EQ input, false = serial chain
    pub shape: TransferShape,
    // Advanced detector Band-Pass pre-filter
    pub bp_enabled: bool,
    pub bp_freq_hz: f32,
    pub bp_q: f32,
}

impl Default for BandDynamicsParams {
    fn default() -> Self {
        Self {
            enabled: true,
            dynamic_gain_db: 0.0,
            threshold_db: -24.0,
            level_gain_db: 0.0,
            attack_ms: 0.0,  // Auto Opto default
            release_ms: 0.0, // Auto Opto default
            transient_mix: 0.0,
            rms_ms: 10.0,
            peak_hold_ms: 0.0,
            detector_delay_ms: 0.0,
            link_channels: 1.0,
            mode: DetectorMode::FilteredCompensated,
            input_tap: false,
            shape: TransferShape::Squared,
            bp_enabled: false,
            bp_freq_hz: 200.0,
            bp_q: 1.0,
        }
    }
}

const DET_DELAY_BUF: usize = 2560; // >50ms @ 48kHz

/// Logarithmic shape: the full Dynamic Gain is reached this far above the threshold, whatever the threshold,
/// so equal level steps give equal gain steps across the whole range.
pub const TRANSFER_RANGE_DB: f32 = 24.0;
/// Auto (opto) attack.
pub const OPTO_ATTACK_MS: f32 = 10.0;
/// Auto (opto) release after a short burst, and after the band has worked for a long time.
pub const OPTO_RELEASE_FAST_MS: f32 = 60.0;
pub const OPTO_RELEASE_SLOW_MS: f32 = 1200.0;
/// The opto memory charges while the detector is over the threshold and discharges below it.
pub const OPTO_CHARGE_MS: f32 = 1500.0;
pub const OPTO_DISCHARGE_MS: f32 = 4000.0;

/// Block-constant gain-map terms of [`GainMapCoeffs::map`], cached on the control tick.
#[derive(Clone, Copy, Debug, Default)]
struct GainMapCoeffs {
    threshold_db: f32,
    /// Linear and Squared run in amplitude from the threshold to `threshold + span`, span = max(-threshold, 12):
    /// `db_to_lin(threshold_db * p)` and `db_to_lin((threshold_db + span) * p)` for p = 1 and p = 0.5.
    thr_lin: f32,
    top_lin: f32,
    thr_sq: f32,
    top_sq: f32,
}

impl GainMapCoeffs {
    fn new(threshold_db: f32) -> Self {
        let span = (-threshold_db).max(12.0);
        Self {
            threshold_db,
            thr_lin: db_to_lin(threshold_db),
            top_lin: db_to_lin(threshold_db + span),
            thr_sq: db_to_lin(threshold_db * 0.5),
            top_sq: db_to_lin((threshold_db + span) * 0.5),
        }
    }

    #[inline(always)]
    fn map(&self, level_db: f32, dynamic_gain_db: f32, shape: TransferShape) -> f32 {
        let over_db = level_db - self.threshold_db;
        if over_db <= 0.0 {
            return 0.0;
        }
        let response = match shape {
            // Linear in amplitude -> gentler near threshold, steeper near the top
            TransferShape::Linear => self.amp(level_db, 1.0, self.thr_lin, self.top_lin),
            // Squared (default compromise between linear & logarithmic)
            TransferShape::Squared => self.amp(level_db, 0.5, self.thr_sq, self.top_sq),
            // Logarithmic: dB-linear at a slope that does not depend on the threshold
            TransferShape::Logarithmic => (over_db / TRANSFER_RANGE_DB).min(1.0),
        };
        dynamic_gain_db * response
    }

    #[inline(always)]
    fn amp(&self, level_db: f32, p: f32, thr: f32, top: f32) -> f32 {
        let lvl = db_to_lin(level_db * p);
        ((lvl - thr) / (top - thr)).clamp(0.0, 1.0)
    }
}

/// Params that the cached follower coefficients were computed from.
#[derive(Clone, Copy, Debug, Default)]
struct FollowKey {
    rms_ms: f32,
    peak_hold_ms: f32,
    attack_ms: f32,
    release_ms: f32,
    level_gain_db: f32,
    transient_mix: f32,
    threshold_db: f32,
    sample_rate: f32,
}

impl FollowKey {
    fn of(p: &BandDynamicsParams, sample_rate: f32) -> Self {
        Self {
            rms_ms: p.rms_ms,
            peak_hold_ms: p.peak_hold_ms,
            attack_ms: p.attack_ms,
            release_ms: p.release_ms,
            level_gain_db: p.level_gain_db,
            transient_mix: p.transient_mix,
            threshold_db: p.threshold_db,
            sample_rate,
        }
    }

    fn matches(&self, p: &BandDynamicsParams, sample_rate: f32) -> bool {
        self.rms_ms == p.rms_ms
            && self.peak_hold_ms == p.peak_hold_ms
            && self.attack_ms == p.attack_ms
            && self.release_ms == p.release_ms
            && self.level_gain_db == p.level_gain_db
            && self.transient_mix == p.transient_mix
            && self.threshold_db == p.threshold_db
            && self.sample_rate == sample_rate
    }
}

/// Per-sample values that only depend on block-constant params, refreshed on the control tick.
#[derive(Clone, Copy, Debug, Default)]
struct FollowCoeffs {
    key: FollowKey,
    rms_c: f32,
    hold_samps: f32,
    att_c: f32,
    /// Manual release coefficient; unused when `auto_release`.
    rel_c: f32,
    auto_release: bool,
    opto_charge_c: f32,
    opto_discharge_c: f32,
    level_gain: f32,
    tr_f_att: f32,
    tr_f_rel: f32,
    tr_s_att: f32,
    tr_s_rel: f32,
    transient_mix: f32,
    gain_map: GainMapCoeffs,
}

impl FollowCoeffs {
    fn new() -> Self {
        let mut c = Self::default();
        c.refresh(&BandDynamicsParams::default(), 48_000.0);
        c
    }

    fn refresh(&mut self, p: &BandDynamicsParams, sample_rate: f32) {
        self.key = FollowKey::of(p, sample_rate);
        self.rms_c = ms_to_coeff(p.rms_ms, sample_rate);
        self.hold_samps = p.peak_hold_ms * 0.001 * sample_rate;
        let att_ms = if p.attack_ms <= 0.05 {
            OPTO_ATTACK_MS
        } else {
            p.attack_ms
        };
        self.att_c = ms_to_coeff(att_ms, sample_rate);
        self.auto_release = p.release_ms <= 0.05;
        self.rel_c = if self.auto_release {
            0.0
        } else {
            ms_to_coeff(p.release_ms, sample_rate)
        };
        self.opto_charge_c = ms_to_coeff(OPTO_CHARGE_MS, sample_rate);
        self.opto_discharge_c = ms_to_coeff(OPTO_DISCHARGE_MS, sample_rate);
        self.level_gain = db_to_lin(p.level_gain_db);
        self.tr_f_att = ms_to_coeff(1.2, sample_rate);
        self.tr_f_rel = ms_to_coeff(18.0, sample_rate);
        self.tr_s_att = ms_to_coeff(32.0, sample_rate);
        self.tr_s_rel = ms_to_coeff(140.0, sample_rate);
        self.transient_mix = p.transient_mix.clamp(0.0, 1.0);
        self.gain_map = GainMapCoeffs::new(p.threshold_db);
    }
}

#[derive(Clone)]
pub struct BandDetector {
    // Band-matching pre-filter
    pre_coeffs: BiquadCoeffs,
    pre_l: BiquadState,
    pre_r: BiquadState,
    // Advanced optional bandpass pre-filter
    bp_coeffs: BiquadCoeffs,
    bp_l: BiquadState,
    bp_r: BiquadState,
    // RMS smoothing
    rms_sq_l: f32,
    rms_sq_r: f32,
    // Envelope follower (level)
    env_l: f32,
    env_r: f32,
    /// Auto (opto) memory, 0..1: how long the band has been working.
    opto: f32,
    // Peak hold timers & held values
    hold_l: f32,
    hold_r: f32,
    hold_cnt_l: f32,
    hold_cnt_r: f32,
    // Transient detector (fast minus slow envelope)
    tr_fast_l: f32,
    tr_slow_l: f32,
    tr_fast_r: f32,
    tr_slow_r: f32,
    // Detector delay line
    delay_l: Vec<f32>,
    delay_r: Vec<f32>,
    delay_idx: usize,
    // Frequency compensation gain (for FilteredCompensated mode)
    comp_gain: f32,
    // Block-constant coefficients, refreshed on the control tick
    coeffs: FollowCoeffs,
    // Live telemetry
    pub current_level_db: f32,
    pub current_dyn_gain_db: f32,
    /// Filtered detector input of the last sample (sidechain LISTEN).
    pub last_det: (f32, f32),
}

impl BandDetector {
    pub fn new() -> Self {
        Self {
            pre_coeffs: BiquadCoeffs::bypass(),
            pre_l: BiquadState::default(),
            pre_r: BiquadState::default(),
            bp_coeffs: BiquadCoeffs::bypass(),
            bp_l: BiquadState::default(),
            bp_r: BiquadState::default(),
            rms_sq_l: 0.0,
            rms_sq_r: 0.0,
            env_l: 0.0,
            env_r: 0.0,
            opto: 0.0,
            hold_l: 0.0,
            hold_r: 0.0,
            hold_cnt_l: 0.0,
            hold_cnt_r: 0.0,
            tr_fast_l: 0.0,
            tr_slow_l: 0.0,
            tr_fast_r: 0.0,
            tr_slow_r: 0.0,
            delay_l: vec![0.0; DET_DELAY_BUF],
            delay_r: vec![0.0; DET_DELAY_BUF],
            delay_idx: 0,
            comp_gain: 1.0,
            coeffs: FollowCoeffs::new(),
            current_level_db: -120.0,
            current_dyn_gain_db: 0.0,
            last_det: (0.0, 0.0),
        }
    }

    pub fn reset(&mut self) {
        self.pre_l.reset();
        self.pre_r.reset();
        self.bp_l.reset();
        self.bp_r.reset();
        self.rms_sq_l = 0.0;
        self.rms_sq_r = 0.0;
        self.env_l = 0.0;
        self.env_r = 0.0;
        self.opto = 0.0;
        self.hold_l = 0.0;
        self.hold_r = 0.0;
        self.hold_cnt_l = 0.0;
        self.hold_cnt_r = 0.0;
        self.tr_fast_l = 0.0;
        self.tr_slow_l = 0.0;
        self.tr_fast_r = 0.0;
        self.tr_slow_r = 0.0;
        self.delay_l.fill(0.0);
        self.delay_r.fill(0.0);
        self.current_level_db = -120.0;
        self.current_dyn_gain_db = 0.0;
    }

    /// Update detector pre-filter coefficients (called every control block).
    pub fn update_filters(
        &mut self,
        band_type: EqFilterType,
        band_freq_hz: f32,
        band_q: f32,
        dyn_p: &BandDynamicsParams,
        sample_rate: f32,
    ) {
        // Choose detector filter matching the band's region of action
        let det_filter = match band_type {
            EqFilterType::LowShelf | EqFilterType::ResLowShelf | EqFilterType::LowPass | EqFilterType::LowPass1P => {
                EqFilterType::LowPass
            }
            EqFilterType::HighShelf
            | EqFilterType::ResHighShelf
            | EqFilterType::HighPass
            | EqFilterType::HighPass1P => EqFilterType::HighPass,
            _ => EqFilterType::BandPass,
        };
        let det_q = if det_filter == EqFilterType::BandPass {
            band_q.clamp(0.4, 8.0)
        } else {
            std::f32::consts::FRAC_1_SQRT_2
        };
        self.pre_coeffs = design_biquad(det_filter, band_freq_hz, det_q, 0.0, sample_rate);

        // Pink-spectrum compensation for FilteredCompensated mode:
        // narrow Q and higher/lower bands need gain compensation so 100 Hz and 10 kHz feel balanced.
        let bw_comp = if det_filter == EqFilterType::BandPass {
            (det_q * 1.4).sqrt().clamp(1.0, 4.5)
        } else if det_filter == EqFilterType::HighPass {
            (band_freq_hz / 600.0).powf(0.32).clamp(1.0, 4.0)
        } else {
            (500.0 / band_freq_hz.max(30.0)).powf(0.25).clamp(1.0, 3.0)
        };
        self.comp_gain = bw_comp;

        if dyn_p.bp_enabled {
            self.bp_coeffs = design_biquad(
                EqFilterType::BandPass,
                dyn_p.bp_freq_hz,
                dyn_p.bp_q.clamp(0.2, 16.0),
                0.0,
                sample_rate,
            );
        }

        // Refresh the per-sample values that only depend on these block-constant params.
        if !self.coeffs.key.matches(dyn_p, sample_rate) {
            self.coeffs.refresh(dyn_p, sample_rate);
        }
    }

    pub fn is_active(p: &BandDynamicsParams) -> bool {
        p.enabled && p.dynamic_gain_db.abs() >= 1e-4
    }

    /// Feed stereo detector input sample and update live envelope/transient state.
    /// Returns stereo dynamic gain offsets `(dyn_db_l, dyn_db_r)`.
    #[inline(always)]
    pub fn process_sample(&mut self, in_l: f32, in_r: f32, p: &BandDynamicsParams, sample_rate: f32) -> (f32, f32) {
        if !Self::is_active(p) {
            self.current_dyn_gain_db = 0.0;
            self.last_det = (0.0, 0.0);
            return (0.0, 0.0);
        }
        let (dl, dr) = self.detector_input(in_l, in_r, p, sample_rate);
        self.follow(dl, dr, p, sample_rate)
    }

    /// Delay and pre-filters of the detector; the result is also kept in `last_det`.
    #[inline(always)]
    pub fn detector_input(&mut self, in_l: f32, in_r: f32, p: &BandDynamicsParams, sample_rate: f32) -> (f32, f32) {
        // Optional detector delay
        let (mut dl, mut dr) = if p.detector_delay_ms > 0.1 {
            let d_samps = ((p.detector_delay_ms * 0.001 * sample_rate) as usize).clamp(1, DET_DELAY_BUF - 1);
            self.delay_l[self.delay_idx] = in_l;
            self.delay_r[self.delay_idx] = in_r;
            let r_idx = (self.delay_idx + DET_DELAY_BUF - d_samps) % DET_DELAY_BUF;
            self.delay_idx = (self.delay_idx + 1) % DET_DELAY_BUF;
            (self.delay_l[r_idx], self.delay_r[r_idx])
        } else {
            (in_l, in_r)
        };

        // Mode pre-filtering
        match p.mode {
            DetectorMode::FilteredCompensated => {
                dl = self.pre_l.process(dl, &self.pre_coeffs) * self.comp_gain;
                dr = self.pre_r.process(dr, &self.pre_coeffs) * self.comp_gain;
            }
            DetectorMode::Filtered => {
                dl = self.pre_l.process(dl, &self.pre_coeffs);
                dr = self.pre_r.process(dr, &self.pre_coeffs);
            }
            DetectorMode::EntireSpectrum => {}
        }

        // Optional Advanced Band-Pass pre-filter
        if p.bp_enabled {
            dl = self.bp_l.process(dl, &self.bp_coeffs);
            dr = self.bp_r.process(dr, &self.bp_coeffs);
        }

        self.last_det = (dl, dr);
        (dl, dr)
    }

    #[inline(always)]
    fn follow(&mut self, dl: f32, dr: f32, p: &BandDynamicsParams, sample_rate: f32) -> (f32, f32) {
        // Block-constant coefficients are cached and refreshed on the control tick.
        if !self.coeffs.key.matches(p, sample_rate) {
            self.coeffs.refresh(p, sample_rate);
        }
        let c = self.coeffs;

        // Peak vs RMS rectification
        let (rect_l, rect_r) = if p.rms_ms > 0.5 {
            self.rms_sq_l = flush_denormal(dl * dl + c.rms_c * (self.rms_sq_l - dl * dl));
            self.rms_sq_r = flush_denormal(dr * dr + c.rms_c * (self.rms_sq_r - dr * dr));
            (self.rms_sq_l.max(0.0).sqrt(), self.rms_sq_r.max(0.0).sqrt())
        } else {
            (dl.abs(), dr.abs())
        };

        // Peak hold stage
        let (held_l, held_r) = if p.peak_hold_ms > 0.5 {
            let hold_samps = c.hold_samps;
            if rect_l >= self.hold_l {
                self.hold_l = rect_l;
                self.hold_cnt_l = hold_samps;
            } else if self.hold_cnt_l > 0.0 {
                self.hold_cnt_l -= 1.0;
            } else {
                self.hold_l = rect_l;
            }
            if rect_r >= self.hold_r {
                self.hold_r = rect_r;
                self.hold_cnt_r = hold_samps;
            } else if self.hold_cnt_r > 0.0 {
                self.hold_cnt_r -= 1.0;
            } else {
                self.hold_r = rect_r;
            }
            (self.hold_l, self.hold_r)
        } else {
            (rect_l, rect_r)
        };

        // Attack & Release envelope follower. Auto = opto: the release lengthens with how long the input
        // has been over the threshold, from OPTO_RELEASE_FAST_MS after a burst to OPTO_RELEASE_SLOW_MS.
        let att_c = c.att_c;
        let rel_c = if c.auto_release {
            let working = held_l.max(held_r) * c.level_gain > c.gain_map.thr_lin;
            let (goal, k) = if working {
                (1.0, c.opto_charge_c)
            } else {
                (0.0, c.opto_discharge_c)
            };
            self.opto = flush_denormal(goal + k * (self.opto - goal));
            let ms = OPTO_RELEASE_FAST_MS + (OPTO_RELEASE_SLOW_MS - OPTO_RELEASE_FAST_MS) * self.opto;
            ms_to_coeff(ms, sample_rate)
        } else {
            c.rel_c
        };

        let c_l = if held_l > self.env_l { att_c } else { rel_c };
        let c_r = if held_r > self.env_r { att_c } else { rel_c };
        self.env_l = flush_denormal(held_l + c_l * (self.env_l - held_l));
        self.env_r = flush_denormal(held_r + c_r * (self.env_r - held_r));

        // Level gain applies to the level detector signal
        let lvl_gain = c.level_gain;
        let mut meas_l = self.env_l * lvl_gain;
        let mut meas_r = self.env_r * lvl_gain;

        // Transient detector blend (decouples attack transients from sustain body!)
        if p.transient_mix > 1e-4 {
            let (f_att, f_rel, s_att, s_rel) = (c.tr_f_att, c.tr_f_rel, c.tr_s_att, c.tr_s_rel);

            let abs_l = dl.abs();
            let abs_r = dr.abs();
            self.tr_fast_l =
                flush_denormal(abs_l + (if abs_l > self.tr_fast_l { f_att } else { f_rel }) * (self.tr_fast_l - abs_l));
            self.tr_slow_l =
                flush_denormal(abs_l + (if abs_l > self.tr_slow_l { s_att } else { s_rel }) * (self.tr_slow_l - abs_l));
            self.tr_fast_r =
                flush_denormal(abs_r + (if abs_r > self.tr_fast_r { f_att } else { f_rel }) * (self.tr_fast_r - abs_r));
            self.tr_slow_r =
                flush_denormal(abs_r + (if abs_r > self.tr_slow_r { s_att } else { s_rel }) * (self.tr_slow_r - abs_r));

            let tr_l = ((self.tr_fast_l - self.tr_slow_l) * 3.2).max(0.0);
            let tr_r = ((self.tr_fast_r - self.tr_slow_r) * 3.2).max(0.0);
            let tm = c.transient_mix;
            meas_l = meas_l * (1.0 - tm) + tr_l * tm;
            meas_r = meas_r * (1.0 - tm) + tr_r * tm;
        }

        // Channel linking (0% = independent stereo, 100% = linked average)
        let avg = 0.5 * (meas_l + meas_r);
        let link = p.link_channels.clamp(0.0, 1.0);
        let fin_l = meas_l * (1.0 - link) + avg * link;
        let fin_r = meas_r * (1.0 - link) + avg * link;

        let db_l = lin_to_db(fin_l);
        let db_r = lin_to_db(fin_r);
        self.current_level_db = 0.5 * (db_l + db_r);

        let dyn_l = c.gain_map.map(db_l, p.dynamic_gain_db, p.shape);
        let dyn_r = c.gain_map.map(db_r, p.dynamic_gain_db, p.shape);
        self.current_dyn_gain_db = 0.5 * (dyn_l + dyn_r);
        (dyn_l, dyn_r)
    }
}

/// Maps measured detector dB level above `threshold_db` into `[0, dynamic_gain_db]`
/// using the three Transfer Shapes (Linear, Squared, Logarithmic).
/// Reference path kept for tests; the audio path uses the cached [`GainMapCoeffs`].
#[cfg(test)]
#[inline(always)]
pub(crate) fn map_level_to_dynamic_gain(
    level_db: f32,
    threshold_db: f32,
    dynamic_gain_db: f32,
    shape: TransferShape,
) -> f32 {
    GainMapCoeffs::new(threshold_db).map(level_db, dynamic_gain_db, shape)
}

impl Default for BandDetector {
    fn default() -> Self {
        Self::new()
    }
}

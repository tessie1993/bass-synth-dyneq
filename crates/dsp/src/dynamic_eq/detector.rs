//! Per-band MAutoDynamicEq Dynamics Processor:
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
    pub dynamic_gain_db: f32, // -24..+24 dB
    pub threshold_db: f32,    // -60..0 dB
    pub level_gain_db: f32,   // -24..+24 dB (applied to level follower, balances transient mix)
    pub attack_ms: f32,       // <= 0.0 means Auto Opto! Otherwise 0.1..500 ms
    pub release_ms: f32,      // <= 0.0 means Auto Opto! Otherwise 1..2000 ms
    pub transient_mix: f32,   // 0..1 (0 = level follower, 1 = pure transient detector)
    pub rms_ms: f32,          // 0..100 ms (0 = peak detector)
    pub peak_hold_ms: f32,    // 0..200 ms
    pub detector_delay_ms: f32, // 0..50 ms
    pub link_channels: f32,   // 0..1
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
            attack_ms: 0.0,  // Auto Opto default just like Melda!
            release_ms: 0.0, // Auto Opto default just like Melda!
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
        // Choose detector filter matching the band's region of action (per Melda docs!)
        let det_filter = match band_type {
            EqFilterType::LowShelf | EqFilterType::ResLowShelf | EqFilterType::LowPass | EqFilterType::LowPass1P => {
                EqFilterType::LowPass
            }
            EqFilterType::HighShelf | EqFilterType::ResHighShelf | EqFilterType::HighPass | EqFilterType::HighPass1P => {
                EqFilterType::HighPass
            }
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
    }

    pub fn is_active(p: &BandDynamicsParams) -> bool {
        p.enabled && p.dynamic_gain_db.abs() >= 1e-4
    }

    /// Feed stereo detector input sample and update live envelope/transient state.
    /// Returns stereo dynamic gain offsets `(dyn_db_l, dyn_db_r)`.
    #[inline(always)]
    pub fn process_sample(
        &mut self,
        in_l: f32,
        in_r: f32,
        p: &BandDynamicsParams,
        sample_rate: f32,
    ) -> (f32, f32) {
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
            let d_samps = ((p.detector_delay_ms * 0.001 * sample_rate) as usize)
                .clamp(1, DET_DELAY_BUF - 1);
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
        // Peak vs RMS rectification
        let (rect_l, rect_r) = if p.rms_ms > 0.5 {
            let c = ms_to_coeff(p.rms_ms, sample_rate);
            self.rms_sq_l = flush_denormal(dl * dl + c * (self.rms_sq_l - dl * dl));
            self.rms_sq_r = flush_denormal(dr * dr + c * (self.rms_sq_r - dr * dr));
            (self.rms_sq_l.max(0.0).sqrt(), self.rms_sq_r.max(0.0).sqrt())
        } else {
            (dl.abs(), dr.abs())
        };

        // Peak hold stage
        let (held_l, held_r) = if p.peak_hold_ms > 0.5 {
            let hold_samps = p.peak_hold_ms * 0.001 * sample_rate;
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

        // Attack & Release envelope follower (Auto = program-dependent Opto emulation!)
        let att_ms = if p.attack_ms <= 0.05 { 10.0 } else { p.attack_ms };
        let rel_ms_base = if p.release_ms <= 0.05 {
            // Opto release: fast initial drop, smooth slower tail as level decays
            45.0 + 180.0 * (1.0 - (self.env_l.max(self.env_r) * 2.0).clamp(0.0, 1.0))
        } else {
            p.release_ms
        };
        let att_c = ms_to_coeff(att_ms, sample_rate);
        let rel_c = ms_to_coeff(rel_ms_base, sample_rate);

        let c_l = if held_l > self.env_l { att_c } else { rel_c };
        let c_r = if held_r > self.env_r { att_c } else { rel_c };
        self.env_l = flush_denormal(held_l + c_l * (self.env_l - held_l));
        self.env_r = flush_denormal(held_r + c_r * (self.env_r - held_r));

        // Level gain applies to the level detector signal (per Melda documentation!)
        let lvl_gain = db_to_lin(p.level_gain_db);
        let mut meas_l = self.env_l * lvl_gain;
        let mut meas_r = self.env_r * lvl_gain;

        // Transient detector blend (decouples attack transients from sustain body!)
        if p.transient_mix > 1e-4 {
            let f_att = ms_to_coeff(1.2, sample_rate);
            let f_rel = ms_to_coeff(18.0, sample_rate);
            let s_att = ms_to_coeff(32.0, sample_rate);
            let s_rel = ms_to_coeff(140.0, sample_rate);

            let abs_l = dl.abs();
            let abs_r = dr.abs();
            self.tr_fast_l = flush_denormal(
                abs_l + (if abs_l > self.tr_fast_l { f_att } else { f_rel }) * (self.tr_fast_l - abs_l),
            );
            self.tr_slow_l = flush_denormal(
                abs_l + (if abs_l > self.tr_slow_l { s_att } else { s_rel }) * (self.tr_slow_l - abs_l),
            );
            self.tr_fast_r = flush_denormal(
                abs_r + (if abs_r > self.tr_fast_r { f_att } else { f_rel }) * (self.tr_fast_r - abs_r),
            );
            self.tr_slow_r = flush_denormal(
                abs_r + (if abs_r > self.tr_slow_r { s_att } else { s_rel }) * (self.tr_slow_r - abs_r),
            );

            let tr_l = ((self.tr_fast_l - self.tr_slow_l) * 3.2).max(0.0);
            let tr_r = ((self.tr_fast_r - self.tr_slow_r) * 3.2).max(0.0);
            let tm = p.transient_mix.clamp(0.0, 1.0);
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

        let dyn_l = map_level_to_dynamic_gain(db_l, p.threshold_db, p.dynamic_gain_db, p.shape);
        let dyn_r = map_level_to_dynamic_gain(db_r, p.threshold_db, p.dynamic_gain_db, p.shape);
        self.current_dyn_gain_db = 0.5 * (dyn_l + dyn_r);
        (dyn_l, dyn_r)
    }
}

/// Maps measured detector dB level above `threshold_db` into `[0, dynamic_gain_db]`
/// using MAutoDynamicEq's three Transfer Shapes (Linear, Squared, Logarithmic).
#[inline(always)]
pub(crate) fn map_level_to_dynamic_gain(
    level_db: f32,
    threshold_db: f32,
    dynamic_gain_db: f32,
    shape: TransferShape,
) -> f32 {
    let over_db = level_db - threshold_db;
    if over_db <= 0.0 {
        return 0.0;
    }
    // Span from threshold up to 0 dBFS (at least 12 dB range for responsive behavior)
    let span = (-threshold_db).max(12.0);
    let norm = (over_db / span).clamp(0.0, 1.0);
    // Amplitude-domain shapes span the same range: threshold to threshold + span.
    let amp = |p: f32| {
        let lvl = db_to_lin(level_db * p);
        let thr = db_to_lin(threshold_db * p);
        let top = db_to_lin((threshold_db + span) * p);
        ((lvl - thr) / (top - thr)).clamp(0.0, 1.0)
    };
    let response = match shape {
        // Linear in amplitude -> gentler near threshold, steeper near the top
        TransferShape::Linear => amp(1.0),
        // Squared (Melda's default compromise between linear & logarithmic)
        TransferShape::Squared => amp(0.5),
        // Logarithmic (dB-linear, strongest & most physical response)
        TransferShape::Logarithmic => norm,
    };
    dynamic_gain_db * response
}

impl Default for BandDetector {
    fn default() -> Self {
        Self::new()
    }
}

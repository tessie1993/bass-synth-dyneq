//! Spectrum analyser and automatic equalizer:
//! - 128 log bins (20 Hz - 20 kHz) from two resolutions. At and above `LOW_SPLIT_HZ`: a 2048-point
//!   FFT, hop 512 (43 ms window at 48 kHz). Below: the signal decimated to about 3 kHz, a 512-sample
//!   frame (171 ms, as long as an 8192-point FFT at 48 kHz) zero-padded to 2048 points, hop 64.
//! - A display bin wider than the FFT spacing reads the mean power of the FFT bins inside it; a
//!   narrower one interpolates the spectrum at its own centre, so peaks do not snap to fixed bins.
//! - Source ("Ideal") & Target ("This") long-term spectral accumulators + built-in Bass profiles
//! - EQUALIZE, SEPARATE (dynamic cuts keyed by the competing source), REMOVE RESONANCES
//!   (narrow peaks off the played note's harmonic series)

use crate::dynamic_eq::filters::{design_edge_filter, BiquadState, EqFilterType, FilterCascade, MAX_CASCADE_STAGES};
use crate::math::{fft_in_place, hann_window, norm_to_freq};

pub const SPEC_BINS: usize = 128;
/// FFT size of the band at and above `LOW_SPLIT_HZ`.
pub const HI_FFT: usize = 2048;
const HI_HOP: usize = 512;
/// Frame length of the decimated low band, and its zero-padded FFT size.
pub const LO_FRAME: usize = 512;
const LO_FFT: usize = 2048;
const LO_HOP: usize = 64;
pub const LOW_SPLIT_HZ: f32 = 500.0;
const LO_RATE_HZ: f32 = 3000.0;
const LO_ANTI_ALIAS_HZ: f32 = 700.0;

/// Centre frequency of display bin `i`.
pub fn bin_freq(i: usize) -> f32 {
    norm_to_freq(i as f32 / (SPEC_BINS - 1) as f32)
}

/// Decimation factor of the low band at `sample_rate`.
pub fn low_band_decimation(sample_rate: f32) -> usize {
    ((sample_rate / LO_RATE_HZ).round() as usize).max(1)
}

/// One analysed stream: the two-resolution spectrum on `SPEC_BINS` log bins.
struct SpecAnalyser {
    sample_rate: f32,
    dec: usize,
    dec_phase: usize,
    anti_alias: FilterCascade,
    aa_state: [BiquadState; MAX_CASCADE_STAGES],
    hi_ring: Vec<f32>,
    hi_idx: usize,
    hi_hop: usize,
    lo_ring: Vec<f32>,
    lo_idx: usize,
    lo_hop: usize,
    hi_win: Vec<f32>,
    lo_win: Vec<f32>,
    re: Vec<f32>,
    im: Vec<f32>,
    split: usize,
    bins: [f32; SPEC_BINS],
}

impl SpecAnalyser {
    /// `phase` staggers the frames of several analysers so their FFTs land in different audio blocks.
    fn new(sample_rate: f32, phase: usize) -> Self {
        let dec = low_band_decimation(sample_rate);
        Self {
            sample_rate,
            dec,
            dec_phase: 0,
            anti_alias: design_edge_filter(false, LO_ANTI_ALIAS_HZ, 48, sample_rate),
            aa_state: [BiquadState::default(); MAX_CASCADE_STAGES],
            hi_ring: vec![0.0; HI_FFT],
            hi_idx: 0,
            hi_hop: phase % HI_HOP,
            lo_ring: vec![0.0; LO_FRAME],
            lo_idx: 0,
            lo_hop: LO_HOP - ((HI_HOP / 4 + phase) / dec).clamp(1, LO_HOP),
            hi_win: hann_window(HI_FFT),
            lo_win: hann_window(LO_FRAME),
            re: vec![0.0; LO_FFT.max(HI_FFT)],
            im: vec![0.0; LO_FFT.max(HI_FFT)],
            split: (0..SPEC_BINS)
                .find(|&i| bin_freq(i) >= LOW_SPLIT_HZ)
                .unwrap_or(SPEC_BINS),
            bins: [-96.0; SPEC_BINS],
        }
    }

    /// Samples the low band needs before its frame holds only signal.
    fn low_span(&self) -> usize {
        self.dec * LO_FRAME
    }

    /// Feeds one sample; returns true when the high band finished a frame (`bins` changed).
    #[inline(always)]
    fn push(&mut self, x: f32, compute: bool) -> bool {
        self.hi_ring[self.hi_idx] = x;
        self.hi_idx = (self.hi_idx + 1) & (HI_FFT - 1);
        let mut y = x;
        for (st, c) in self.aa_state[..self.anti_alias.stages]
            .iter_mut()
            .zip(&self.anti_alias.coeffs)
        {
            y = st.process(y, c);
        }
        self.dec_phase += 1;
        if self.dec_phase >= self.dec {
            self.dec_phase = 0;
            self.lo_ring[self.lo_idx] = y;
            self.lo_idx = (self.lo_idx + 1) & (LO_FRAME - 1);
            self.lo_hop += 1;
            if self.lo_hop >= LO_HOP {
                self.lo_hop = 0;
                if compute {
                    self.low_frame();
                }
            }
        }
        self.hi_hop += 1;
        if self.hi_hop >= HI_HOP {
            self.hi_hop = 0;
            if compute {
                self.high_frame();
                return true;
            }
        }
        false
    }

    fn high_frame(&mut self) {
        for i in 0..HI_FFT {
            self.re[i] = self.hi_ring[(self.hi_idx + i) & (HI_FFT - 1)] * self.hi_win[i];
            self.im[i] = 0.0;
        }
        fft_in_place(&mut self.re[..HI_FFT], &mut self.im[..HI_FFT], false);
        let df = self.sample_rate / HI_FFT as f32;
        let norm = 2.0 / (HI_FFT as f32 * 0.5);
        map_to_log_bins(
            &self.re,
            &self.im,
            HI_FFT,
            df,
            norm,
            self.split..SPEC_BINS,
            &mut self.bins,
        );
    }

    fn low_frame(&mut self) {
        for i in 0..LO_FRAME {
            self.re[i] = self.lo_ring[(self.lo_idx + i) & (LO_FRAME - 1)] * self.lo_win[i];
        }
        self.re[LO_FRAME..LO_FFT].fill(0.0);
        self.im[..LO_FFT].fill(0.0);
        fft_in_place(&mut self.re[..LO_FFT], &mut self.im[..LO_FFT], false);
        let df = self.sample_rate / self.dec as f32 / LO_FFT as f32;
        let norm = 2.0 / (LO_FRAME as f32 * 0.5);
        map_to_log_bins(&self.re, &self.im, LO_FFT, df, norm, 0..self.split, &mut self.bins);
    }
}

/// Writes display bins `range` from an FFT of `n` points spaced `df` Hz; `norm` scales a sine's peak to
/// its amplitude. A display bin holding FFT bins reads their mean power; one between two FFT bins reads
/// the magnitude interpolated at its centre.
fn map_to_log_bins(
    re: &[f32],
    im: &[f32],
    n: usize,
    df: f32,
    norm: f32,
    range: std::ops::Range<usize>,
    out: &mut [f32; SPEC_BINS],
) {
    let half = n / 2;
    let mag2 = |k: usize| re[k] * re[k] + im[k] * im[k];
    for i in range {
        let edge = |d: f32| norm_to_freq(((i as f32 + d) / (SPEC_BINS - 1) as f32).clamp(0.0, 1.0));
        let (f_lo, f_hi) = (edge(-0.5), edge(0.5));
        let k0 = ((f_lo / df).ceil() as usize).max(1);
        let k1 = ((f_hi / df).ceil() as usize).min(half);
        let mag = if k1 > k0 {
            let sum: f32 = (k0..k1).map(mag2).sum();
            (sum / (k1 - k0) as f32).sqrt() * norm
        } else {
            let exact = (bin_freq(i) / df).clamp(1.0, (half - 2) as f32);
            let k = exact as usize;
            let frac = exact - k as f32;
            let (m0, m1) = (mag2(k).sqrt(), mag2(k + 1).sqrt());
            (m0 + (m1 - m0) * frac) * norm
        };
        out[i] = if mag > 1e-5 {
            (20.0 * mag.log10()).clamp(-96.0, 6.0)
        } else {
            -96.0
        };
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SolvedBand {
    pub filter_type: EqFilterType,
    pub freq_hz: f32,
    pub q: f32,
    pub gain_db: f32,
    pub dyn_gain_db: f32,
    pub threshold_db: f32,
}

/// SEPARATE cuts reach their full depth at the competing source's analysed level, this far over threshold.
pub const SEPARATE_RANGE_DB: f32 = crate::dynamic_eq::detector::TRANSFER_RANGE_DB;

fn semitone_ratio(st: f32) -> f32 {
    2.0_f32.powf(st / 12.0)
}

/// Widest zone around a harmonic, as a fraction of the note's pitch.
pub const RESONANCE_ZONE_MAX: f32 = 0.4;
/// Narrowest half-width, in semitones, of the zone around each harmonic.
pub const RESONANCE_HARMONIC_ST: f32 = 0.5;
/// Peaks further than this below the local spectral envelope (partials included) are masked, not resonances.
pub const RESONANCE_ENVELOPE_DB: f32 = 20.0;
/// Peaks further than this below the loudest bin are empty bands, not resonances.
pub const RESONANCE_FLOOR_DB: f32 = 48.0;

pub struct AutoEqAnalyzer {
    sample_rate: f32,
    out_spec: SpecAnalyser,
    in_spec: SpecAnalyser,

    /// Live smoothed spectrum of the EQ output (128 log bins, in dB from -96 to +6)
    pub live_db: [f32; SPEC_BINS],
    /// Peak hold spectrum of the output
    pub peak_db: [f32; SPEC_BINS],
    /// Live spectrum of the EQ input: what the automatic equalizer analyses
    pub input_db: [f32; SPEC_BINS],
    input_peak_db: [f32; SPEC_BINS],

    /// Long-term accumulated "Ideal / Source" curve
    pub source_db: [f32; SPEC_BINS],
    pub source_has_data: bool,
    pub analyzing_source: bool,
    source_frames: u32,

    /// Long-term accumulated "This / Target" curve
    pub target_db: [f32; SPEC_BINS],
    pub target_has_data: bool,
    pub analyzing_target: bool,
    target_frames: u32,

    /// Smoothness percentage (0..20%, default 5.0%)
    pub smoothness_pct: f32,
    pub max_bands: usize,
    pub paused: bool,
    /// Pitch of the note that sounds, if one does: Remove resonances skips its harmonics.
    pub note_pitch_hz: Option<f32>,
}

impl AutoEqAnalyzer {
    pub fn new(sample_rate: f32) -> Self {
        let mut s = Self {
            sample_rate,
            out_spec: SpecAnalyser::new(sample_rate, 0),
            in_spec: SpecAnalyser::new(sample_rate, HI_HOP / 2),
            live_db: [-96.0; SPEC_BINS],
            peak_db: [-96.0; SPEC_BINS],
            input_db: [-96.0; SPEC_BINS],
            input_peak_db: [-96.0; SPEC_BINS],
            source_db: [-48.0; SPEC_BINS],
            source_has_data: false,
            analyzing_source: false,
            source_frames: 0,
            target_db: [-48.0; SPEC_BINS],
            target_has_data: false,
            analyzing_target: false,
            target_frames: 0,
            smoothness_pct: 5.0,
            max_bands: 6,
            paused: false,
            note_pitch_hz: None,
        };
        // Pre-populate a helpful default "Club Bass Reference" source curve
        s.load_source_profile(0);
        s
    }

    pub fn set_sample_rate(&mut self, sr: f32) {
        let sr = sr.max(8000.0);
        if sr != self.sample_rate {
            self.sample_rate = sr;
            self.out_spec = SpecAnalyser::new(sr, 0);
            self.in_spec = SpecAnalyser::new(sr, HI_HOP / 2);
        }
    }

    pub fn reset_analysis(&mut self) {
        self.peak_db = [-96.0; SPEC_BINS];
        self.input_peak_db = [-96.0; SPEC_BINS];
        self.target_frames = 0;
        self.target_has_data = false;
        self.analyzing_target = false;
        self.analyzing_source = false;
    }

    pub fn start_analyze_target(&mut self, enable: bool) {
        self.analyzing_target = enable;
        if enable {
            self.target_frames = 0;
            self.target_db = [-96.0; SPEC_BINS];
            self.target_has_data = false;
        }
    }

    pub fn start_analyze_source(&mut self, enable: bool) {
        self.analyzing_source = enable;
        if enable {
            self.source_frames = 0;
            self.source_db = [-96.0; SPEC_BINS];
            self.source_has_data = false;
        }
    }

    pub fn swap_source_and_target(&mut self) {
        std::mem::swap(&mut self.source_db, &mut self.target_db);
        std::mem::swap(&mut self.source_has_data, &mut self.target_has_data);
    }

    /// Load factory "Ideal / Source" reference profiles for instant EQ Matching or Masking Separation!
    /// 0 = Club Sub Bass, 1 = Neuro / DnB Bass, 2 = Modern Trap 808,
    /// 3 = Warm Analog Ladder, 4 = Pink Reference (-3 dB/oct)
    pub fn load_source_profile(&mut self, profile: u8) {
        for (i, slot) in self.source_db.iter_mut().enumerate() {
            let t = i as f32 / (SPEC_BINS - 1) as f32;
            let f = norm_to_freq(t);
            let oct = (f / 50.0).max(0.25).log2();
            let db = match profile {
                // 0: Club Sub Bass: massive clean sub 40-85 Hz, controlled 200-350 Hz pocket, crisp 1-4 kHz grit
                0 => {
                    let sub = 8.0 * (-((f.log2() - 5.9) / 0.85).powi(2)).exp();
                    let mud_dip = -4.5 * (-((f.log2() - 8.1) / 0.6).powi(2)).exp();
                    let grit = 2.5 * (-((f.log2() - 10.6) / 1.1).powi(2)).exp();
                    -22.0 - 2.8 * oct + sub + mud_dip + grit
                }
                // 1: Neuro / DnB Reese: strong sub + scooped 180 Hz + aggressive 800-3.5 kHz mid growl
                1 => {
                    let sub = 5.0 * (-((f.log2() - 5.8) / 0.7).powi(2)).exp();
                    let scoop = -5.5 * (-((f.log2() - 7.7) / 0.55).powi(2)).exp();
                    let growl = 7.0 * (-((f.log2() - 10.5) / 1.25).powi(2)).exp();
                    -24.0 - 2.1 * oct + sub + scoop + growl
                }
                // 2: Modern Trap 808: deep 35-65 Hz fundamental + warm 120-400 Hz harmonics, dark highs
                2 => {
                    let sub = 11.0 * (-((f.log2() - 5.5) / 0.75).powi(2)).exp();
                    let harm = 3.0 * (-((f.log2() - 7.5) / 0.9).powi(2)).exp();
                    -20.0 - 4.4 * oct + sub + harm
                }
                // 3: Warm Analog Bass: balanced 60-250 Hz body, smooth natural rolloff above 2 kHz
                3 => {
                    let warmth = 5.0 * (-((f.log2() - 6.8) / 1.2).powi(2)).exp();
                    let hi_roll = if f > 1800.0 { -5.0 * (f / 1800.0).log2() } else { 0.0 };
                    -21.0 - 2.6 * oct + warmth + hi_roll
                }
                // 4: Pink Reference (-3 dB/oct mastering balance)
                _ => -18.0 - 3.0 * oct,
            };
            *slot = db.clamp(-84.0, 0.0);
        }
        self.source_has_data = true;
        self.analyzing_source = false;
    }

    /// Analyze a raw external PCM slice (e.g., uploaded WAV/MP3 reference audio in the browser)
    /// into the Source ("Ideal") spectrum: the mean of every frame once the low band holds signal.
    pub fn analyze_external_source_pcm(&mut self, pcm: &[f32]) {
        if pcm.len() < HI_FFT {
            return;
        }
        let mut spec = SpecAnalyser::new(self.sample_rate, 0);
        let warm = if pcm.len() >= spec.low_span() + HI_HOP {
            spec.low_span()
        } else {
            HI_FFT
        };
        let mut accum = [0.0_f32; SPEC_BINS];
        let mut count = 0u32;
        let mut low_count = 0u32;
        for (n, &x) in pcm.iter().enumerate() {
            let low_ready = n + 1 >= spec.low_span();
            if spec.push(x, true) && n + 1 >= warm {
                for (b, (a, &v)) in accum.iter_mut().zip(&spec.bins).enumerate() {
                    // The decimated low-band ring starts at zeros. Until it holds signal, only the high
                    // frames are meaningful: averaging the early low frames reads the bass too quiet.
                    if b >= spec.split || low_ready {
                        *a += v;
                    }
                }
                count += 1;
                if low_ready {
                    low_count += 1;
                }
            }
        }
        if count > 0 {
            for b in 0..SPEC_BINS {
                if b >= spec.split {
                    self.source_db[b] = accum[b] / count as f32;
                } else if low_count > 0 {
                    self.source_db[b] = accum[b] / low_count as f32;
                }
            }
            self.source_has_data = true;
            self.analyzing_source = false;
        }
    }

    /// Output sample for the live display.
    #[inline(always)]
    pub fn push_sample(&mut self, mono: f32) {
        if self.out_spec.push(mono, !self.paused) {
            self.frame(false);
        }
    }

    /// EQ input sample for the automatic equalizer and the source / target analysis.
    #[inline(always)]
    pub fn push_input(&mut self, mono: f32) {
        if self.in_spec.push(mono, !self.paused) {
            self.frame(true);
        }
    }

    fn frame(&mut self, input: bool) {
        let raw_bins = if input { self.in_spec.bins } else { self.out_spec.bins };
        let smoothed = smooth_curve(&raw_bins, self.smoothness_pct);

        // Energy check so silence doesn't corrupt long-term average target/source!
        let max_db = raw_bins.iter().fold(-96.0_f32, |m, &v| m.max(v));

        let (live, peak) = if input {
            (&mut self.input_db, &mut self.input_peak_db)
        } else {
            (&mut self.live_db, &mut self.peak_db)
        };
        for i in 0..SPEC_BINS {
            // Smooth temporal ballistics for live display
            let prev = live[i];
            let next = smoothed[i];
            let alpha = if next > prev { 0.55 } else { 0.18 };
            live[i] = prev + alpha * (next - prev);

            // Peak hold with gentle falloff
            if live[i] > peak[i] {
                peak[i] = live[i];
            } else {
                peak[i] = (peak[i] - 0.15).max(-96.0);
            }
        }

        if input && max_db > -62.0 {
            if self.analyzing_target {
                self.target_frames = self.target_frames.saturating_add(1);
                let w = 1.0 / (self.target_frames.min(120) as f32);
                for i in 0..SPEC_BINS {
                    if self.target_frames == 1 {
                        self.target_db[i] = raw_bins[i];
                    } else {
                        self.target_db[i] += w * (raw_bins[i] - self.target_db[i]);
                    }
                }
                self.target_has_data = true;
            }
            if self.analyzing_source {
                self.source_frames = self.source_frames.saturating_add(1);
                let w = 1.0 / (self.source_frames.min(120) as f32);
                for i in 0..SPEC_BINS {
                    if self.source_frames == 1 {
                        self.source_db[i] = raw_bins[i];
                    } else {
                        self.source_db[i] += w * (raw_bins[i] - self.source_db[i]);
                    }
                }
                self.source_has_data = true;
            }
        }
    }

    /// Automatic Equalization: EQUALIZE ("to sound like" Source/Ideal).
    /// Iteratively places up to `max_bands` parametric Peak/Shelf bands to minimize residual error.
    pub fn solve_equalize(&self) -> Vec<SolvedBand> {
        let target_raw = if self.target_has_data {
            self.target_db
        } else {
            self.input_db
        };
        let smooth_target = smooth_curve(&bridged_envelope(&target_raw), self.smoothness_pct.max(3.5));
        let smooth_source = smooth_curve(&self.source_db, self.smoothness_pct.max(3.5));

        let mut residual = match_residual(&smooth_target, &smooth_source, &bridged_envelope(&target_raw));
        self.fit_bands_to_residual(&mut residual, None)
    }

    /// Automatic Frequency Masking Removal: SEPARATE ("not to sound like" Source).
    /// Cuts where both Target & Source hold strong energy. Every cut is dynamic only (no static gain):
    /// its detector hears the competing source, and the threshold sits `SEPARATE_RANGE_DB` under the
    /// source's analysed level there, so the full cut applies at that level and none in its absence.
    pub fn solve_separate(&self) -> Vec<SolvedBand> {
        let target_raw = if self.target_has_data {
            self.target_db
        } else {
            self.input_db
        };
        let smooth_target = smooth_curve(&bridged_envelope(&target_raw), self.smoothness_pct.max(4.0));
        let smooth_source = smooth_curve(&self.source_db, self.smoothness_pct.max(4.0));
        let mean_t = mean_range(&smooth_target, 8, 118);
        let mean_s = mean_range(&smooth_source, 8, 118);

        let mut residual = [0.0_f32; SPEC_BINS];
        for i in 0..SPEC_BINS {
            // Positive prominence of source & target simultaneously = masking collision!
            let s_prom = (smooth_source[i] - mean_s + 6.0).max(0.0);
            let t_prom = (smooth_target[i] - mean_t + 8.0).max(0.0);
            let collision = (s_prom * t_prom).sqrt();
            residual[i] = -(collision * 0.75).clamp(0.0, 14.0);
        }

        self.fit_bands_to_residual(&mut residual, Some(&smooth_source))
    }

    /// Half-width in Hz of a pure tone's peak in the analyser near `f`: the Hann main lobe of the band that reads it.
    pub fn tone_lobe_hz(&self, f: f32) -> f32 {
        if f < LOW_SPLIT_HZ {
            2.0 * self.sample_rate / low_band_decimation(self.sample_rate) as f32 / LO_FRAME as f32
        } else {
            2.0 * self.sample_rate / HI_FFT as f32
        }
    }

    /// True when display frequency `f` is (or cannot be told apart from) the played note's own partial: within
    /// the analyser's tone peak and its first side lobes (two main-lobe widths), or `RESONANCE_HARMONIC_ST`, of
    /// a harmonic k * f0, never wider than `RESONANCE_ZONE_MAX` of f0 so the floor between partials stays
    /// visible. Where the analyser's peaks are wider than the partial spacing every bin counts as a partial;
    /// where a display bin spans two partials or more the spectrum is continuous and none does.
    pub fn on_note_harmonic(&self, f: f32) -> bool {
        let Some(f0) = self.note_pitch_hz.filter(|&p| p > 0.0) else {
            return false;
        };
        let lobe = self.tone_lobe_hz(f);
        if f * (bin_freq(1) / bin_freq(0) - 1.0) >= 2.0 * f0 {
            return false;
        }
        if 2.0 * lobe >= f0 {
            return true;
        }
        let h = (f / f0).round().max(1.0) * f0;
        let tol = (2.0 * lobe)
            .max(h * (semitone_ratio(RESONANCE_HARMONIC_ST) - 1.0))
            .min(RESONANCE_ZONE_MAX * f0);
        (f - h).abs() <= tol
    }

    /// Automatic Resonance Removal: narrow peaks above the smoothed spectral contour ("Maximum from
    /// average") get dynamic cuts. Partials of the played note, bands more than `RESONANCE_FLOOR_DB` under
    /// the loudest bin and bands more than `RESONANCE_ENVELOPE_DB` under the local envelope are not resonances.
    pub fn solve_remove_resonances(&self) -> Vec<SolvedBand> {
        let base = if self.target_has_data {
            self.target_db
        } else {
            self.input_peak_db
        };
        // Narrow vs wide power average over the bins off the note's partials: a ringing band stands above
        // the floor between the partials, a partial is never compared with its own peak.
        let mut off = [true; SPEC_BINS];
        for (i, o) in off.iter_mut().enumerate() {
            *o = !self.on_note_harmonic(bin_freq(i));
        }
        let narrow = masked_power_average(&base, &off, 1);
        let wide = masked_power_average(&base, &off, 10);
        let envelope = masked_power_average(&base, &[true; SPEC_BINS], 10);
        let loudest = base[4..SPEC_BINS - 4].iter().fold(-96.0_f32, |m, &v| m.max(v));

        let mut prom = [0.0_f32; SPEC_BINS];
        for i in 6..(SPEC_BINS - 4) {
            let audible = base[i] > loudest - RESONANCE_FLOOR_DB && base[i] > envelope[i] - RESONANCE_ENVELOPE_DB;
            if off[i] && base[i] > -64.0 && audible {
                prom[i] = (narrow[i] - wide[i]).max(0.0);
            }
        }

        let mut bands = Vec::new();
        let max_b = self.max_bands.clamp(1, 7);
        for _ in 0..max_b {
            // Find sharpest local peak
            let mut best_i = 0usize;
            let mut best_val = 2.0_f32; // Require at least +2 dB resonance prominence
            for i in 8..(SPEC_BINS - 6) {
                if prom[i] > best_val && prom[i] >= prom[i - 1] && prom[i] >= prom[i + 1] {
                    best_val = prom[i];
                    best_i = i;
                }
            }
            if best_i == 0 {
                break;
            }
            let cut = -(best_val * 1.15).clamp(3.0, 15.0);
            bands.push(SolvedBand {
                filter_type: EqFilterType::Peak,
                freq_hz: bin_freq(best_i),
                q: 7.5,
                gain_db: 0.0, // Pure dynamic notch: only bites when resonance occurs!
                dyn_gain_db: cut,
                threshold_db: (narrow[best_i] - 10.0).clamp(-48.0, -8.0),
            });
            // Suppress neighborhood so next band finds a distinct resonance
            let lo = best_i.saturating_sub(5);
            let hi = (best_i + 5).min(SPEC_BINS - 1);
            prom[lo..=hi].fill(0.0);
        }
        bands
    }

    /// Greedy band fit of `residual`. With `separate_source`, every band is a dynamic cut whose threshold
    /// sits `SEPARATE_RANGE_DB` under the source level at the band.
    fn fit_bands_to_residual(
        &self,
        residual: &mut [f32; SPEC_BINS],
        separate_source: Option<&[f32; SPEC_BINS]>,
    ) -> Vec<SolvedBand> {
        let mut solved = Vec::new();
        let max_b = self.max_bands.clamp(1, 7);

        for _ in 0..max_b {
            let mut best_i = 0usize;
            let mut best_abs = 1.2_f32;
            for (i, &val) in residual.iter().enumerate().take(SPEC_BINS - 4).skip(4) {
                // SEPARATE only cuts.
                let a = if separate_source.is_some() { -val } else { val.abs() };
                if a > best_abs {
                    best_abs = a;
                    best_i = i;
                }
            }
            if best_i == 0 {
                break;
            }
            let peak_val = residual[best_i];
            // Estimate bandwidth at half-peak height
            let half = peak_val * 0.5;
            let mut left = best_i;
            while left > 2 && residual[left] * peak_val.signum() > half.abs() {
                left -= 1;
            }
            let mut right = best_i;
            while right < SPEC_BINS - 3 && residual[right] * peak_val.signum() > half.abs() {
                right += 1;
            }
            let width_bins = (right - left).max(3) as f32;
            let bw_oct = (width_bins / (SPEC_BINS as f32)) * 10.0; // ~10 octaves across 20..20k
            let q = (1.414 / bw_oct.max(0.18)).clamp(0.45, 8.0);
            let freq = bin_freq(best_i);

            let ftype = if best_i < 12 && width_bins > 12.0 {
                EqFilterType::LowShelf
            } else if best_i > SPEC_BINS - 14 && width_bins > 12.0 {
                EqFilterType::HighShelf
            } else {
                EqFilterType::Peak
            };

            let gain_clamped = peak_val.clamp(-14.0, 14.0);
            solved.push(SolvedBand {
                filter_type: ftype,
                freq_hz: freq,
                q,
                gain_db: if separate_source.is_some() { 0.0 } else { gain_clamped },
                dyn_gain_db: if separate_source.is_some() { gain_clamped } else { 0.0 },
                threshold_db: match separate_source {
                    Some(src) => (src[best_i] - SEPARATE_RANGE_DB).clamp(-60.0, 0.0),
                    None => -26.0,
                },
            });

            // Subtract approximated bell/shelf contribution from residual
            let sigma_bins = (width_bins * 0.65).max(2.5);
            for (k, slot) in residual.iter_mut().enumerate() {
                let dist = (k as f32 - best_i as f32) / sigma_bins;
                let contrib = match ftype {
                    EqFilterType::LowShelf => {
                        let s = 1.0 / (1.0 + (dist * 1.4).exp());
                        gain_clamped * s
                    }
                    EqFilterType::HighShelf => {
                        let s = 1.0 / (1.0 + (-dist * 1.4).exp());
                        gain_clamped * s
                    }
                    _ => gain_clamped * (-0.5 * dist * dist).exp(),
                };
                *slot -= contrib;
            }
        }

        // Sort bands nicely left-to-right by frequency
        solved.sort_by(|a, b| a.freq_hz.partial_cmp(&b.freq_hz).unwrap_or(std::cmp::Ordering::Equal));
        solved
    }
}

/// Mean power, in dB, of the bins within `radius` of each bin that `keep` marks; -96 where none is.
fn masked_power_average(input: &[f32; SPEC_BINS], keep: &[bool; SPEC_BINS], radius: usize) -> [f32; SPEC_BINS] {
    let mut out = [-96.0_f32; SPEC_BINS];
    for (i, o) in out.iter_mut().enumerate() {
        let (mut sum, mut n) = (0.0_f32, 0);
        for k in i.saturating_sub(radius)..=(i + radius).min(SPEC_BINS - 1) {
            if keep[k] {
                sum += 10.0_f32.powf(input[k] / 10.0);
                n += 1;
            }
        }
        if n > 0 {
            *o = (10.0 * (sum / n as f32).max(1e-12).log10()).max(-96.0);
        }
    }
    out
}

/// Widest gap, in bins (an octave), that `bridged_envelope` spans.
pub const ENVELOPE_BRIDGE_BINS: usize = 13;

/// Largest level step, in dB, between the two ends of a bridge: the skirt below a bass fundamental is an
/// edge of the content, not a gap.
pub const ENVELOPE_BRIDGE_STEP_DB: f32 = 24.0;

/// Spectral envelope of a line spectrum (a bass note's partials): each bin is raised to the straight line
/// in dB between any two bins at most `ENVELOPE_BRIDGE_BINS` apart on either side of it whose levels differ
/// by at most `ENVELOPE_BRIDGE_STEP_DB`, so the gaps between partials do not read as missing content. A gap
/// wider than an octave, and the empty range below the lowest partial, stay.
pub fn bridged_envelope(input: &[f32; SPEC_BINS]) -> [f32; SPEC_BINS] {
    let mut out = *input;
    for a in 0..SPEC_BINS {
        for b in a + 2..(a + ENVELOPE_BRIDGE_BINS + 1).min(SPEC_BINS) {
            let (ya, yb) = (input[a], input[b]);
            if (ya - yb).abs() > ENVELOPE_BRIDGE_STEP_DB {
                continue;
            }
            for (k, o) in out.iter_mut().enumerate().take(b).skip(a + 1) {
                let line = ya + (yb - ya) * (k - a) as f32 / (b - a) as f32;
                *o = o.max(line);
            }
        }
    }
    out
}

pub fn smooth_curve(input: &[f32; SPEC_BINS], smoothness_pct: f32) -> [f32; SPEC_BINS] {
    let radius = ((smoothness_pct.clamp(0.0, 20.0) * 0.75).round() as usize).min(18);
    if radius == 0 {
        return *input;
    }
    let mut out = [0.0_f32; SPEC_BINS];
    for (i, out_slot) in out.iter_mut().enumerate() {
        let lo = i.saturating_sub(radius);
        let hi = (i + radius).min(SPEC_BINS - 1);
        let mut sum = 0.0_f32;
        let mut w_sum = 0.0_f32;
        for (k, &val) in input.iter().enumerate().take(hi + 1).skip(lo) {
            let d = (k as f32 - i as f32) / (radius as f32 + 0.5);
            let w = 1.0 - 0.65 * d * d;
            sum += val * w;
            w_sum += w;
        }
        *out_slot = sum / w_sum.max(1e-5);
    }
    out
}

/// Reach, in bins either side, of the boost cap in `match_residual`.
const LIFT_REACH_BINS: usize = 2;

/// Correction from `target` toward `source`, matched only where the target holds content (within
/// 48 dB of its peak, full weight within 36 dB) and level-aligned on the target's energy, so the
/// loudest region (a bass fundamental) keeps its level and empty bands are not boosted.
/// Boosts are capped by how far the unsmoothed target `content` sits below its peak, at the weakest bin
/// within `LIFT_REACH_BINS`, since a band lifts its neighbours too. A silent target falls back to the
/// source shape against the mean level.
fn match_residual(
    target: &[f32; SPEC_BINS],
    source: &[f32; SPEC_BINS],
    content: &[f32; SPEC_BINS],
) -> [f32; SPEC_BINS] {
    let mut residual = [0.0_f32; SPEC_BINS];
    let peak = target[4..SPEC_BINS - 4].iter().fold(-96.0_f32, |m, &v| m.max(v));
    if peak < -80.0 {
        let mean_t = mean_range(target, 10, 118);
        let mean_s = mean_range(source, 10, 118);
        for i in 0..SPEC_BINS {
            residual[i] = ((source[i] - mean_s) - (target[i] - mean_t)).clamp(-18.0, 18.0);
        }
        return residual;
    }
    let mut weight = [0.0_f32; SPEC_BINS];
    let (mut num, mut den) = (0.0_f32, 0.0_f32);
    for i in 0..SPEC_BINS {
        weight[i] = ((target[i] - (peak - 48.0)) / 12.0).clamp(0.0, 1.0);
        let e = 10.0_f32.powf((target[i] - peak) / 10.0) * weight[i];
        num += e * (target[i] - source[i]);
        den += e;
    }
    let offset = num / den.max(1e-9);
    let content_peak = content[4..SPEC_BINS - 4].iter().fold(-96.0_f32, |m, &v| m.max(v));
    for i in 0..SPEC_BINS {
        let weakest = content[i.saturating_sub(LIFT_REACH_BINS)..=(i + LIFT_REACH_BINS).min(SPEC_BINS - 1)]
            .iter()
            .fold(content_peak, |m, &v| m.min(v));
        let lift = (12.0 - 0.375 * (content_peak - weakest - 12.0)).clamp(0.0, 12.0);
        residual[i] = ((source[i] - target[i] + offset) * weight[i]).clamp(-18.0, lift);
    }
    residual
}

fn mean_range(arr: &[f32; SPEC_BINS], lo: usize, hi: usize) -> f32 {
    let mut sum = 0.0_f32;
    let mut cnt = 0.0_f32;
    for &v in &arr[lo..hi.min(SPEC_BINS)] {
        if v > -85.0 {
            sum += v;
            cnt += 1.0;
        }
    }
    if cnt > 0.0 {
        sum / cnt
    } else {
        -48.0
    }
}

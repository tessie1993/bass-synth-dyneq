//! Automatic Equalizer
//! & Real-Time 2048-pt FFT Spectrum Analyzer / Sonogram Engine:
//! - Live FFT analyzer mapped to 128 logarithmic bins (20 Hz - 20 kHz)
//! - Fractional-octave Smoothness (0% - 20%, default 5%)
//! - Source ("Ideal") & Target ("This") long-term spectral accumulators + built-in Bass profiles
//! - EQUALIZE (auto-fit parametric bands to match Target -> Source)
//! - SEPARATE (anti-masking opposite cuts where Target & Source collide)
//! - REMOVE RESONANCES (detect narrow ringing peaks above smoothed envelope -> dynamic notches!)

use crate::dynamic_eq::filters::EqFilterType;
use crate::math::{fft_in_place, hann_window, norm_to_freq};

pub const FFT_SIZE: usize = 2048;
pub const SPEC_BINS: usize = 128;

#[derive(Clone, Copy, Debug)]
pub struct SolvedBand {
    pub filter_type: EqFilterType,
    pub freq_hz: f32,
    pub q: f32,
    pub gain_db: f32,
    pub dyn_gain_db: f32,
    pub threshold_db: f32,
}

pub struct AutoEqAnalyzer {
    sample_rate: f32,
    window: Vec<f32>,
    ring: Vec<f32>,
    ring_idx: usize,
    hop_counter: usize,
    in_ring: Vec<f32>,
    in_idx: usize,
    in_hop: usize,
    fft_re: Vec<f32>,
    fft_im: Vec<f32>,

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
}

impl AutoEqAnalyzer {
    pub fn new(sample_rate: f32) -> Self {
        let mut s = Self {
            sample_rate,
            window: hann_window(FFT_SIZE),
            ring: vec![0.0; FFT_SIZE],
            ring_idx: 0,
            hop_counter: 0,
            in_ring: vec![0.0; FFT_SIZE],
            in_idx: 0,
            in_hop: 0,
            fft_re: vec![0.0; FFT_SIZE],
            fft_im: vec![0.0; FFT_SIZE],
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
        };
        // Pre-populate a helpful default "Club Bass Reference" source curve
        s.load_source_profile(0);
        s
    }

    pub fn set_sample_rate(&mut self, sr: f32) {
        self.sample_rate = sr.max(8000.0);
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
    /// into the Source ("Ideal") spectrum!
    pub fn analyze_external_source_pcm(&mut self, pcm: &[f32]) {
        if pcm.len() < FFT_SIZE {
            return;
        }
        let mut accum = [0.0_f32; SPEC_BINS];
        let mut count = 0u32;
        let step = FFT_SIZE / 2;
        let mut offset = 0usize;
        let mut re = vec![0.0_f32; FFT_SIZE];
        let mut im = vec![0.0_f32; FFT_SIZE];

        while offset + FFT_SIZE <= pcm.len() && count < 64 {
            for i in 0..FFT_SIZE {
                re[i] = pcm[offset + i] * self.window[i];
                im[i] = 0.0;
            }
            fft_in_place(&mut re, &mut im, false);
            let bins = self.map_fft_to_log_bins(&re, &im);
            for b in 0..SPEC_BINS {
                accum[b] += bins[b];
            }
            count += 1;
            offset += step;
        }
        if count > 0 {
            let inv = 1.0 / count as f32;
            for b in 0..SPEC_BINS {
                self.source_db[b] = accum[b] * inv;
            }
            self.source_has_data = true;
            self.analyzing_source = false;
        }
    }

    /// Output sample for the live display.
    #[inline(always)]
    pub fn push_sample(&mut self, mono: f32) {
        self.ring[self.ring_idx] = mono;
        self.ring_idx = (self.ring_idx + 1) & (FFT_SIZE - 1);
        self.hop_counter += 1;
        if self.hop_counter >= 512 {
            self.hop_counter = 0;
            if !self.paused {
                self.compute_fft_frame(false);
            }
        }
    }

    /// EQ input sample for the automatic equalizer and the source / target analysis.
    #[inline(always)]
    pub fn push_input(&mut self, mono: f32) {
        self.in_ring[self.in_idx] = mono;
        self.in_idx = (self.in_idx + 1) & (FFT_SIZE - 1);
        self.in_hop += 1;
        if self.in_hop >= 512 {
            self.in_hop = 0;
            if !self.paused {
                self.compute_fft_frame(true);
            }
        }
    }

    fn compute_fft_frame(&mut self, input: bool) {
        let (ring, start) = if input {
            (&self.in_ring, self.in_idx)
        } else {
            (&self.ring, self.ring_idx)
        };
        for i in 0..FFT_SIZE {
            let idx = (start + i) & (FFT_SIZE - 1);
            self.fft_re[i] = ring[idx] * self.window[i];
            self.fft_im[i] = 0.0;
        }
        fft_in_place(&mut self.fft_re, &mut self.fft_im, false);
        let raw_bins = self.map_fft_to_log_bins(&self.fft_re, &self.fft_im);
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

    fn map_fft_to_log_bins(&self, re: &[f32], im: &[f32]) -> [f32; SPEC_BINS] {
        let mut out = [-96.0_f32; SPEC_BINS];
        let bin_hz = self.sample_rate / (FFT_SIZE as f32);
        let half = FFT_SIZE / 2;
        let norm_scale = 2.0 / (FFT_SIZE as f32 * 0.5); // Hann coherent gain compensation

        for (i, slot) in out.iter_mut().enumerate() {
            let t0 = ((i as f32 - 0.5) / (SPEC_BINS - 1) as f32).clamp(0.0, 1.0);
            let t1 = ((i as f32 + 0.5) / (SPEC_BINS - 1) as f32).clamp(0.0, 1.0);
            let f_center = norm_to_freq(i as f32 / (SPEC_BINS - 1) as f32);
            let f_lo = norm_to_freq(t0);
            let f_hi = norm_to_freq(t1);

            let b_lo = ((f_lo / bin_hz).floor() as usize).clamp(1, half - 1);
            let b_hi = ((f_hi / bin_hz).ceil() as usize).clamp(b_lo, half - 1);

            let mag = if b_lo == b_hi {
                // Super-resolution linear interpolation in low bass bins!
                let exact = (f_center / bin_hz).clamp(1.0, (half - 2) as f32);
                let k0 = exact as usize;
                let frac = exact - k0 as f32;
                let m0 = (re[k0] * re[k0] + im[k0] * im[k0]).sqrt();
                let m1 = (re[k0 + 1] * re[k0 + 1] + im[k0 + 1] * im[k0 + 1]).sqrt();
                (m0 + (m1 - m0) * frac) * norm_scale
            } else {
                let mut sum_sq = 0.0_f32;
                let mut cnt = 0.0_f32;
                for k in b_lo..=b_hi {
                    sum_sq += re[k] * re[k] + im[k] * im[k];
                    cnt += 1.0;
                }
                (sum_sq / cnt.max(1.0)).sqrt() * norm_scale
            };

            let db = if mag > 1e-5 { 20.0 * mag.log10() } else { -96.0 };
            *slot = db.clamp(-96.0, 6.0);
        }
        out
    }

    /// Automatic Equalization: EQUALIZE ("to sound like" Source/Ideal).
    /// Iteratively places up to `max_bands` parametric Peak/Shelf bands to minimize residual error.
    pub fn solve_equalize(&self) -> Vec<SolvedBand> {
        let target_raw = if self.target_has_data {
            self.target_db
        } else {
            self.input_db
        };
        let smooth_target = smooth_curve(&target_raw, self.smoothness_pct.max(3.5));
        let smooth_source = smooth_curve(&self.source_db, self.smoothness_pct.max(3.5));

        let mut residual = match_residual(&smooth_target, &smooth_source);
        self.fit_bands_to_residual(&mut residual, false)
    }

    /// Automatic Frequency Masking Removal: SEPARATE ("not to sound like" Source).
    /// Identifies regions where BOTH Target & Source have strong energy and creates dynamic unmasking cuts!
    pub fn solve_separate(&self) -> Vec<SolvedBand> {
        let target_raw = if self.target_has_data {
            self.target_db
        } else {
            self.input_db
        };
        let smooth_target = smooth_curve(&target_raw, self.smoothness_pct.max(4.0));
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

        self.fit_bands_to_residual(&mut residual, true)
    }

    /// Automatic Resonance Removal: detects narrow harsh spectral spikes above the smoothed
    /// spectral contour ("Maximum from average") and assigns surgical dynamic cuts!
    pub fn solve_remove_resonances(&self) -> Vec<SolvedBand> {
        let base = if self.target_has_data {
            self.target_db
        } else {
            self.input_peak_db
        };
        // Narrow vs wide smoothed baseline isolates ringing resonances!
        let narrow = smooth_curve(&base, 0.8);
        let wide = smooth_curve(&base, 14.0);

        let mut prom = [0.0_f32; SPEC_BINS];
        for i in 6..(SPEC_BINS - 4) {
            if narrow[i] > -64.0 {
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
            let freq = norm_to_freq(best_i as f32 / (SPEC_BINS - 1) as f32);
            let cut = -(best_val * 1.15).clamp(3.0, 15.0);
            bands.push(SolvedBand {
                filter_type: EqFilterType::Peak,
                freq_hz: freq,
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

    fn fit_bands_to_residual(&self, residual: &mut [f32; SPEC_BINS], make_dynamic: bool) -> Vec<SolvedBand> {
        let mut solved = Vec::new();
        let max_b = self.max_bands.clamp(1, 7);

        for _ in 0..max_b {
            let mut best_i = 0usize;
            let mut best_abs = 1.2_f32;
            for (i, &val) in residual.iter().enumerate().take(SPEC_BINS - 4).skip(4) {
                let a = val.abs();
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
            let freq = norm_to_freq(best_i as f32 / (SPEC_BINS - 1) as f32);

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
                gain_db: if make_dynamic {
                    gain_clamped * 0.25
                } else {
                    gain_clamped
                },
                dyn_gain_db: if make_dynamic { gain_clamped * 0.85 } else { 0.0 },
                threshold_db: -26.0,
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

/// Correction from `target` toward `source`, matched only where the target holds content (within
/// 48 dB of its peak, full weight within 36 dB) and level-aligned on the target's energy, so the
/// loudest region (a bass fundamental) keeps its level and empty bands are not boosted.
/// Boosts are capped by how far a band sits below the peak. A silent target falls back to the
/// source shape against the mean level.
fn match_residual(target: &[f32; SPEC_BINS], source: &[f32; SPEC_BINS]) -> [f32; SPEC_BINS] {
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
    for i in 0..SPEC_BINS {
        let lift = (12.0 - 0.375 * (peak - target[i] - 12.0)).clamp(0.0, 12.0);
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

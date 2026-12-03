// Ported from SoundCraft (MIT OR Apache-2.0), craft-libs crates/audio-dsp/src/loudness.rs
//! ITU-R BS.1770-4 / EBU R128 loudness metering.
//!
//! * K-weighting: the two BS.1770 stages (high-shelf "pre-filter" and the RLB high-pass) are
//!   derived from their analog prototypes (center frequency, Q, gain) through the bilinear
//!   transform, so any sample rate is supported; at 48 kHz they reproduce the coefficient table in
//!   the recommendation.
//! * Momentary (400 ms), short-term (3 s) windows are evaluated every 100 ms (75 % overlap for the
//!   400 ms gating blocks, as specified).
//! * Integrated loudness uses the two-stage gate (−70 LUFS absolute, −10 LU relative). Gating
//!   blocks are accumulated in a fixed 0.01 LU histogram that also stores exact energy sums, so the
//!   meter can run for arbitrarily long programs without allocating and the result is exact up
//!   to the placement of blocks within 0.01 LU of the relative threshold.
//! * Loudness range (EBU Tech 3342): short-term values, −70 LUFS absolute and −20 LU relative
//!   gate, LRA = 95th − 10th percentile.
//! * Sample peak and true peak (polyphase oversampling to ≥ 176.4 kHz, in the crate's internal `oversample` module).

use crate::craft::biquad::{Biquad, Coeffs};
use crate::craft::oversample::{Interpolator, PolyphaseBank, TAPS_PER_PHASE, true_peak_factor};
use crate::craft::pan::SpeakerPos;
use std::f64::consts::PI;

const HIST_MIN: f64 = -70.0;
const HIST_MAX: f64 = 20.0;
const HIST_STEP: f64 = 0.01;
const HIST_BINS: usize = ((HIST_MAX - HIST_MIN) / HIST_STEP) as usize;
/// Short-term window in 100 ms sub-blocks.
const ST_SUBBLOCKS: usize = 30;
/// Momentary window in 100 ms sub-blocks.
const M_SUBBLOCKS: usize = 4;

/// Loudness of a mean-square energy (already channel-weighted), in LUFS.
#[inline]
pub fn energy_to_lufs(e: f64) -> f64 {
    if e <= 0.0 { f64::NEG_INFINITY } else { -0.691 + 10.0 * e.log10() }
}


/// The shelf or high-pass frequency `f0`, kept below Nyquist at `sample_rate` so the digital
/// filter stays stable, and the rate made usable as [`crate::craft::sane_sample_rate`] describes.
fn usable(f0: f64, sample_rate: f64) -> (f64, f64) {
    let sr = f64::from(crate::craft::sane_sample_rate(sample_rate as f32));
    (f0.min(sr * 0.45), sr)
}

/// Stage 1 of K-weighting: the high-shelf ("head") pre-filter for `sample_rate`. Below about
/// 3.7 kHz the shelf frequency is lowered to 0.45 × the rate so the filter stays stable.
pub fn k_prefilter(sample_rate: f64) -> Coeffs {
    // Analog prototype parameters of the BS.1770 shelving stage.
    let (f0, sample_rate) = usable(1_681.974_450_955_533, sample_rate);
    let gain_db = 3.999_843_853_973_347;
    let q = 0.707_175_236_955_419_6;
    let k = (PI * f0 / sample_rate).tan();
    let vh = 10f64.powf(gain_db / 20.0);
    let vb = vh.powf(0.499_666_774_154_541_6);
    let a0 = 1.0 + k / q + k * k;
    Coeffs {
        b0: (vh + vb * k / q + k * k) / a0,
        b1: 2.0 * (k * k - vh) / a0,
        b2: (vh - vb * k / q + k * k) / a0,
        a1: 2.0 * (k * k - 1.0) / a0,
        a2: (1.0 - k / q + k * k) / a0,
    }
}

/// Stage 2 of K-weighting: the RLB high-pass for `sample_rate`.
pub fn k_rlb(sample_rate: f64) -> Coeffs {
    let (f0, sample_rate) = usable(38.135_470_876_024_44, sample_rate);
    let q = 0.500_327_037_323_877_3;
    let k = (PI * f0 / sample_rate).tan();
    let a0 = 1.0 + k / q + k * k;
    Coeffs { b0: 1.0, b1: -2.0, b2: 1.0, a1: 2.0 * (k * k - 1.0) / a0, a2: (1.0 - k / q + k * k) / a0 }
}

/// Default BS.1770 channel weights for a channel count, in the WAV channel order: 5.0 is
/// L R C Ls Rs, 5.1 is L R C LFE Ls Rs, 7.1 is L R C LFE Lb Rb Ls Rs, and 7.1.4 adds four height
/// channels. The weights are those [`channel_weights`] gives for those speaker positions. Any other
/// count weights every channel 1.0. At most [`crate::craft::MAX_CHANNELS`] weights are returned.
pub fn default_channel_weights(channels: usize) -> Vec<f64> {
    let s = |az: f32, el: f32, lfe: bool| SpeakerPos { az, el, lfe };
    let bed = [s(-30.0, 0.0, false), s(30.0, 0.0, false), s(0.0, 0.0, false)];
    let lfe = [s(0.0, 0.0, true)];
    let surround = [s(-110.0, 0.0, false), s(110.0, 0.0, false)];
    let back = [s(-150.0, 0.0, false), s(150.0, 0.0, false)];
    let side = [s(-90.0, 0.0, false), s(90.0, 0.0, false)];
    let height = [s(-45.0, 45.0, false), s(45.0, 45.0, false), s(-135.0, 45.0, false), s(135.0, 45.0, false)];
    let layout: Vec<SpeakerPos> = match channels.min(crate::craft::MAX_CHANNELS) {
        5 => [&bed[..], &surround].concat(),
        6 => [&bed[..], &lfe, &surround].concat(),
        8 => [&bed[..], &lfe, &back, &side].concat(),
        12 => [&bed[..], &lfe, &back, &side, &height].concat(),
        n => return vec![1.0; n],
    };
    channel_weights(&layout)
}

/// BS.1770-4 channel weights from speaker positions: 0 for the LFE, 1.41 (about +1.5 dB) for a
/// speaker below 30 degrees of elevation at an azimuth of 60 to 120 degrees either side, and 1.0
/// for every other speaker.
pub fn channel_weights(layout: &[SpeakerPos]) -> Vec<f64> {
    layout
        .iter()
        .map(|p| {
            if p.lfe {
                0.0
            } else if p.el.abs() < 30.0 && (60.0..=120.0).contains(&p.az.abs()) {
                1.41
            } else {
                1.0
            }
        })
        .collect()
}

/// Histogram of block loudness values with exact energy sums per bin.
#[derive(Clone, Debug)]
struct Histogram {
    count: Vec<u64>,
    energy: Vec<f64>,
}

impl Histogram {
    fn new() -> Self {
        Histogram { count: vec![0; HIST_BINS], energy: vec![0.0; HIST_BINS] }
    }
    fn clear(&mut self) {
        self.count.iter_mut().for_each(|c| *c = 0);
        self.energy.iter_mut().for_each(|e| *e = 0.0);
    }
    fn bin_of(l: f64) -> usize {
        (((l - HIST_MIN) / HIST_STEP).floor().max(0.0) as usize).min(HIST_BINS - 1)
    }
    fn bin_center(i: usize) -> f64 {
        HIST_MIN + (i as f64 + 0.5) * HIST_STEP
    }
    /// Add a block if it passes the absolute gate.
    fn add(&mut self, energy: f64) {
        let l = energy_to_lufs(energy);
        if l >= HIST_MIN {
            let b = Self::bin_of(l);
            self.count[b] += 1;
            self.energy[b] += energy;
        }
    }
    /// Power mean (energy) of bins from `from` upward; None if empty.
    fn mean_energy_from(&self, from: usize) -> Option<(f64, u64)> {
        let (mut e, mut n) = (0.0, 0u64);
        for i in from..HIST_BINS {
            e += self.energy[i];
            n += self.count[i];
        }
        (n > 0).then(|| (e / n as f64, n))
    }
    /// Relative-gate start bin for a gate of `rel` LU below the absolute-gated mean.
    fn relative_gate_bin(&self, rel: f64) -> Option<usize> {
        let (e, _) = self.mean_energy_from(0)?;
        let thr = energy_to_lufs(e) + rel;
        Some(if thr < HIST_MIN { 0 } else { Self::bin_of(thr) })
    }
}

/// Streaming BS.1770-4 / EBU R128 loudness meter for planar or interleaved f32 audio.
#[derive(Clone, Debug)]
pub struct LoudnessMeter {
    sample_rate: f64,
    channels: usize,
    weights: Vec<f64>,
    pre: Coeffs,
    rlb: Coeffs,
    filt: Vec<(Biquad, Biquad)>,
    /// Per-channel sum of squares in the current 100 ms sub-block.
    acc: Vec<f64>,
    sub_len: usize,
    sub_pos: usize,
    /// Ring of (weighted energy sum, sample count) for the last 30 sub-blocks.
    ring: [(f64, usize); ST_SUBBLOCKS],
    ring_pos: usize,
    subblocks_seen: u64,
    momentary: f64,
    short_term: f64,
    max_momentary: f64,
    max_short_term: f64,
    integrated_hist: Histogram,
    lra_hist: Histogram,
    /// The program readings, recomputed from the histograms at each 100 ms step.
    integrated: f64,
    relative_threshold: f64,
    loudness_range: f64,
    sample_peak: Vec<f32>,
    true_peak: Vec<f32>,
    bank: PolyphaseBank,
    interp: Vec<Interpolator>,
}

impl LoudnessMeter {
    /// A meter for `channels` channels at `sample_rate` Hz with default BS.1770 weights. The
    /// channel count is clamped to 1 ..= [`crate::craft::MAX_CHANNELS`], and an unusable rate is
    /// replaced as [`crate::craft::sane_sample_rate`] describes.
    pub fn new(sample_rate: f64, channels: usize) -> Self {
        let channels = crate::craft::sane_channels(channels);
        let sample_rate = f64::from(crate::craft::sane_sample_rate(sample_rate as f32));
        let sub_len = ((sample_rate * 0.1).round() as usize).max(1);
        LoudnessMeter {
            sample_rate,
            channels,
            weights: default_channel_weights(channels),
            pre: k_prefilter(sample_rate),
            rlb: k_rlb(sample_rate),
            filt: vec![(Biquad::new(), Biquad::new()); channels],
            acc: vec![0.0; channels],
            sub_len,
            sub_pos: 0,
            ring: [(0.0, 0); ST_SUBBLOCKS],
            ring_pos: 0,
            subblocks_seen: 0,
            momentary: f64::NEG_INFINITY,
            short_term: f64::NEG_INFINITY,
            max_momentary: f64::NEG_INFINITY,
            max_short_term: f64::NEG_INFINITY,
            integrated_hist: Histogram::new(),
            lra_hist: Histogram::new(),
            integrated: f64::NEG_INFINITY,
            relative_threshold: f64::NEG_INFINITY,
            loudness_range: 0.0,
            sample_peak: vec![0.0; channels],
            true_peak: vec![0.0; channels],
            bank: PolyphaseBank::new(true_peak_factor(sample_rate)),
            interp: vec![Interpolator::default(); channels],
        }
    }

    pub fn sample_rate(&self) -> f64 {
        self.sample_rate
    }
    pub fn channels(&self) -> usize {
        self.channels
    }

    /// Override the per-channel weights (missing entries are 1.0, extra ignored). A negative or
    /// non-finite weight counts as 0, which leaves that channel out.
    pub fn set_channel_weights(&mut self, weights: &[f64]) {
        for (i, w) in self.weights.iter_mut().enumerate() {
            let v = weights.get(i).copied().unwrap_or(1.0);
            *w = if v.is_finite() && v > 0.0 { v } else { 0.0 };
        }
    }

    /// Clear all measurements and filter state, for a new program that does not continue the
    /// audio fed so far.
    pub fn reset(&mut self) {
        self.filt.iter_mut().for_each(|(a, b)| {
            a.reset();
            b.reset()
        });
        self.reset_program();
    }

    /// Clear every measurement (momentary, short-term, their maximums, integrated loudness,
    /// loudness range, sample peak and true peak) but keep the K-weighting filter state, for a
    /// new program that continues a live stream: the loudness readings do not see a filter
    /// transient. The true-peak interpolator starts empty, so samples from before the reset do
    /// not count for the new program.
    pub fn reset_program(&mut self) {
        self.interp.iter_mut().for_each(Interpolator::reset);
        self.integrated_hist.clear();
        self.lra_hist.clear();
        self.integrated = f64::NEG_INFINITY;
        self.relative_threshold = f64::NEG_INFINITY;
        self.loudness_range = 0.0;
        self.acc.iter_mut().for_each(|a| *a = 0.0);
        self.sample_peak.iter_mut().for_each(|p| *p = 0.0);
        self.true_peak.iter_mut().for_each(|p| *p = 0.0);
        self.sub_pos = 0;
        self.ring = [(0.0, 0); ST_SUBBLOCKS];
        self.ring_pos = 0;
        self.subblocks_seen = 0;
        self.momentary = f64::NEG_INFINITY;
        self.short_term = f64::NEG_INFINITY;
        self.max_momentary = f64::NEG_INFINITY;
        self.max_short_term = f64::NEG_INFINITY;
    }

    /// One sample of channel `ch`. A non-finite sample is measured as silence, so one bad
    /// sample does not leave the filters and every later reading at NaN.
    #[inline(always)]
    fn feed(&mut self, ch: usize, x: f32) {
        let x = if x.is_finite() { x } else { 0.0 };
        let (pre, rlb) = &mut self.filt[ch];
        let y = rlb.tick(&self.rlb, pre.tick(&self.pre, x as f64));
        self.acc[ch] += y * y;
        let a = x.abs();
        if a > self.sample_peak[ch] {
            self.sample_peak[ch] = a;
        }
        let tp = self.interp[ch].push_peak(&self.bank, x).max(a);
        if tp > self.true_peak[ch] {
            self.true_peak[ch] = tp;
        }
    }

    /// Feed a block of planar audio (one slice per channel; extra channels are ignored, missing
    /// channels count as silence).
    pub fn process(&mut self, channels: &[&[f32]]) {
        let n = channels.iter().take(self.channels).map(|c| c.len()).min().unwrap_or(0);
        let mut pos = 0;
        while pos < n {
            let take = (n - pos).min(self.sub_len - self.sub_pos);
            for (ch, data) in channels.iter().take(self.channels).enumerate() {
                for &x in &data[pos..pos + take] {
                    self.feed(ch, x);
                }
            }
            for ch in channels.len()..self.channels {
                for _ in 0..take {
                    self.feed(ch, 0.0);
                }
            }
            pos += take;
            self.sub_pos += take;
            if self.sub_pos == self.sub_len {
                self.finish_subblock();
            }
        }
    }

    /// Feed a block of interleaved audio with `self.channels()` channels per frame.
    pub fn process_interleaved(&mut self, data: &[f32]) {
        let nch = self.channels;
        let frames = data.len() / nch;
        let mut f = 0;
        while f < frames {
            let take = (frames - f).min(self.sub_len - self.sub_pos);
            for i in f..f + take {
                for ch in 0..nch {
                    self.feed(ch, data[i * nch + ch]);
                }
            }
            f += take;
            self.sub_pos += take;
            if self.sub_pos == self.sub_len {
                self.finish_subblock();
            }
        }
    }

    fn finish_subblock(&mut self) {
        let mut e = 0.0;
        for ch in 0..self.channels {
            e += self.weights[ch] * self.acc[ch];
            self.acc[ch] = 0.0;
        }
        self.ring[self.ring_pos] = (e, self.sub_pos);
        self.ring_pos = (self.ring_pos + 1) % ST_SUBBLOCKS;
        self.sub_pos = 0;
        self.subblocks_seen += 1;

        let window = |k: usize, ring: &[(f64, usize); ST_SUBBLOCKS], pos: usize, sub_len: usize| {
            let mut s = 0.0;
            for i in 0..k {
                s += ring[(pos + ST_SUBBLOCKS - 1 - i) % ST_SUBBLOCKS].0;
            }
            s / (k * sub_len) as f64
        };
        // A window reads −∞ until it holds a full 400 ms or 3 s of audio: a reading over a
        // part-filled ring would count the empty sub-blocks as silence and read low.
        if self.subblocks_seen >= M_SUBBLOCKS as u64 {
            let em = window(M_SUBBLOCKS, &self.ring, self.ring_pos, self.sub_len);
            self.momentary = energy_to_lufs(em);
            self.integrated_hist.add(em);
            self.max_momentary = self.max_momentary.max(self.momentary);
            self.integrated = self.compute_integrated();
            self.relative_threshold = self.compute_relative_threshold();
        }
        if self.subblocks_seen >= ST_SUBBLOCKS as u64 {
            let es = window(ST_SUBBLOCKS, &self.ring, self.ring_pos, self.sub_len);
            self.short_term = energy_to_lufs(es);
            self.lra_hist.add(es);
            self.max_short_term = self.max_short_term.max(self.short_term);
            self.loudness_range = self.compute_loudness_range();
        }
    }

    /// Momentary loudness (last 400 ms), LUFS; updated every 100 ms. −∞ for silence and for the
    /// first 400 ms after the meter is made or reset.
    pub fn momentary(&self) -> f64 {
        self.momentary
    }
    /// Short-term loudness (last 3 s), LUFS; updated every 100 ms. −∞ for silence and for the
    /// first 3 s after the meter is made or reset.
    pub fn short_term(&self) -> f64 {
        self.short_term
    }
    /// Maximum momentary loudness so far.
    pub fn max_momentary(&self) -> f64 {
        self.max_momentary
    }
    /// Maximum short-term loudness so far.
    pub fn max_short_term(&self) -> f64 {
        self.max_short_term
    }

    /// Gated integrated loudness (BS.1770-4), LUFS. −∞ if nothing passed the gates. The value is
    /// computed once per 100 ms gating step, so reading it does not scan the histogram.
    pub fn integrated(&self) -> f64 {
        self.integrated
    }

    fn compute_integrated(&self) -> f64 {
        let h = &self.integrated_hist;
        match h.relative_gate_bin(-10.0).and_then(|b| h.mean_energy_from(b)) {
            Some((e, _)) => energy_to_lufs(e),
            None => f64::NEG_INFINITY,
        }
    }

    /// Relative gate threshold used for the integrated loudness (LUFS).
    pub fn relative_threshold(&self) -> f64 {
        self.relative_threshold
    }

    fn compute_relative_threshold(&self) -> f64 {
        match self.integrated_hist.mean_energy_from(0) {
            Some((e, _)) => energy_to_lufs(e) - 10.0,
            None => f64::NEG_INFINITY,
        }
    }

    /// Loudness range (EBU Tech 3342), LU. 0 when too little signal. The value is computed once
    /// per 100 ms step, so reading it does not scan the histogram.
    pub fn loudness_range(&self) -> f64 {
        self.loudness_range
    }

    fn compute_loudness_range(&self) -> f64 {
        let h = &self.lra_hist;
        let Some(start) = h.relative_gate_bin(-20.0) else { return 0.0 };
        let n: u64 = h.count[start..].iter().sum();
        if n == 0 {
            return 0.0;
        }
        let percentile = |p: f64| {
            // Nearest-rank on the sorted gated values.
            let rank = ((p * (n - 1) as f64).round() as u64).min(n - 1);
            let mut c = 0u64;
            for i in start..HIST_BINS {
                c += h.count[i];
                if c > rank {
                    return Histogram::bin_center(i);
                }
            }
            Histogram::bin_center(HIST_BINS - 1)
        };
        (percentile(0.95) - percentile(0.10)).max(0.0)
    }

    /// Maximum absolute sample value over all channels (linear).
    pub fn sample_peak(&self) -> f64 {
        self.sample_peak.iter().fold(0.0f32, |a, &b| a.max(b)) as f64
    }
    /// Per-channel sample peak (linear).
    pub fn sample_peak_channel(&self, ch: usize) -> f64 {
        self.sample_peak.get(ch).copied().unwrap_or(0.0) as f64
    }
    /// Maximum true peak over all channels (linear).
    pub fn true_peak(&self) -> f64 {
        self.true_peak.iter().fold(0.0f32, |a, &b| a.max(b)) as f64
    }
    /// Per-channel true peak (linear).
    pub fn true_peak_channel(&self, ch: usize) -> f64 {
        self.true_peak.get(ch).copied().unwrap_or(0.0) as f64
    }
    /// Maximum true peak in dBTP.
    pub fn true_peak_dbtp(&self) -> f64 {
        20.0 * self.true_peak().log10()
    }

    /// Count the inter-sample peaks the last samples make once the program has ended, as if
    /// silence followed: the interpolator lags its input by a few samples, so a peak near the end
    /// is otherwise missed. Audio fed afterwards is measured as a continuation, unaffected.
    pub fn end_program(&mut self) {
        for (ch, interp) in self.interp.iter().enumerate() {
            let mut tail = interp.clone();
            for _ in 0..TAPS_PER_PHASE {
                let tp = tail.push_peak(&self.bank, 0.0);
                if let Some(peak) = self.true_peak.get_mut(ch) {
                    *peak = peak.max(tp);
                }
            }
        }
    }

    /// Loudness range of the program as a file measurement: the short-term windows of 1.5 s of
    /// silence after the audio fed so far are counted too, as EBU Tech 3342 asks for file-based
    /// measurement, so a program of only a few seconds gets more than one window. The meter
    /// itself is unchanged: [`LoudnessMeter::loudness_range`] and audio fed afterwards do not see
    /// the silence.
    pub fn file_loudness_range(&self) -> f64 {
        let mut tail = self.clone();
        let silence = vec![0.0f32; self.sub_len];
        let mut left = (self.sub_len - self.sub_pos) + 15 * self.sub_len;
        while left > 0 {
            let take = left.min(self.sub_len);
            tail.process(&[&silence[..take]]);
            left -= take;
        }
        tail.loudness_range()
    }

    /// Snapshot of all program measurements.
    pub fn summary(&self) -> LoudnessSummary {
        LoudnessSummary {
            integrated_lufs: self.integrated(),
            loudness_range_lu: self.loudness_range(),
            max_momentary_lufs: self.max_momentary,
            max_short_term_lufs: self.max_short_term,
            sample_peak_dbfs: 20.0 * self.sample_peak().log10(),
            true_peak_dbtp: self.true_peak_dbtp(),
        }
    }
}

/// Program loudness measurements (EBU R128 set).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LoudnessSummary {
    pub integrated_lufs: f64,
    pub loudness_range_lu: f64,
    pub max_momentary_lufs: f64,
    pub max_short_term_lufs: f64,
    pub sample_peak_dbfs: f64,
    pub true_peak_dbtp: f64,
}

/// Measure a whole planar program in one call. The loudness range is the file measurement of
/// [`LoudnessMeter::file_loudness_range`].
pub fn measure(channels: &[&[f32]], sample_rate: f64) -> LoudnessSummary {
    let mut m = LoudnessMeter::new(sample_rate, channels.len());
    m.process(channels);
    m.end_program();
    LoudnessSummary { loudness_range_lu: m.file_loudness_range(), ..m.summary() }
}

/// Gain (dB) that moves a program measured at `measured_lufs` to `target_lufs`.
/// Returns 0 for silent / unmeasurable input.
pub fn normalize_gain_db(measured_lufs: f64, target_lufs: f64) -> f64 {
    if measured_lufs.is_finite() && target_lufs.is_finite() { target_lufs - measured_lufs } else { 0.0 }
}

/// Like [`normalize_gain_db`] but limited so that the resulting true peak does not exceed
/// `max_true_peak_dbtp`. A linear gain cannot lower peaks on its own, so the result falls short
/// of the loudness target when the peak limit binds.
pub fn normalize_gain_db_peak_limited(measured_lufs: f64, target_lufs: f64, true_peak_dbtp: f64, max_true_peak_dbtp: f64) -> f64 {
    let g = normalize_gain_db(measured_lufs, target_lufs);
    if true_peak_dbtp.is_finite() { g.min(max_true_peak_dbtp - true_peak_dbtp) } else { g }
}

/// Expected loudness energy weighting of a pure tone at `freq` through K-weighting (|H|², for
/// tests and analytical tooling).
pub fn k_weighting_power(freq: f64, sample_rate: f64) -> f64 {
    let a = k_prefilter(sample_rate).magnitude(freq, sample_rate);
    let b = k_rlb(sample_rate).magnitude(freq, sample_rate);
    (a * b).powi(2)
}


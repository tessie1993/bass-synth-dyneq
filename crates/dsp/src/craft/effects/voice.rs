// Ported from SoundCraft (MIT OR Apache-2.0), craft-libs crates/audio-dsp/src/effects/voice.rs
//! Effects for a live voice: a pitch shifter with 10 ms of latency and a formant shifter with
//! 10.7 ms of latency (at 48 kHz).
//!
//! The pitch shifter (`voice_pitch`) has two read taps that sweep through a short delay line and
//! crossfade (sin² and cos² gains), so the output moves by the pitch ratio with a latency of 10 ms.
//!
//! The taps sit half a sweep apart and are centered on the latency, so the delay of each one
//! stays within `latency ± spacing`. A pitch tracker (YIN, on a copy of the input low-passed and
//! decimated to about 12 kHz, over the last 42.7 ms of history) sets the spacing to a whole number
//! of periods whenever one tap passes the center, so the two taps read the same point of a
//! period and a voiced sound crossfades without beating. A period longer than the room inside the
//! latency (below about 100 Hz), and unvoiced input, use the widest spacing that fits; below
//! 100 Hz each crossfade then steps the phase of the voice, which can move its pitch by a few
//! hertz (5 Hz for 85 Hz shifted up 5 semitones). At a shift
//! of 0 the effect crossfades over 20 ms to the input delayed by the latency, so a neutral setting
//! is a plain delay.
//!
//! The formant shifter (`voice_formant`) moves the spectral envelope of the voice up or down while
//! its harmonics stay where they are. It runs a short STFT (512 points at up to 50 kHz, hop 128).
//! For each frame it fits a linear predictor (one coefficient per kHz plus 2, at most 96) to the
//! last two frame lengths of input (1,024 samples at 48 kHz), which end with the frame and add no
//! latency, and takes the
//! envelope from the predictor. It then multiplies every bin by the envelope read at
//! `bin / ratio` over the envelope at the bin, with at most 24 dB of boost. Its latency is the
//! STFT size. `voice_pitch` uses the same stage for Keep Formants: the stage moves the shifted
//! voice's envelope back by the inverse of the pitch ratio, so the pitch changes and the formants
//! stay, and the latency grows by the STFT size.

use super::stft::{Spectral, StftChannel, fft_size};
use crate::craft::biquad::{Biquad, Coeffs, FilterType};
use crate::craft::fft::Fft;
use crate::craft::{AudioEffect, ParamSpec, ParamValues, Unit, block_len, flush32, param_plumbing};
use std::f64::consts::PI;

/// Latency, and the most a tap may read either side of it.
const LATENCY_MS: f32 = 10.0;
/// Lowest and highest fundamental the tracker reports.
const MIN_HZ: f32 = 70.0;
const MAX_HZ: f32 = 1000.0;
/// Rate the tracker analyzes at, before rounding to a whole decimation factor.
const TRACK_RATE: f32 = 12_000.0;
/// YIN's threshold on the cumulative mean normalized difference.
const THRESHOLD: f32 = 0.15;
/// Length of the crossfade to and from the plain delay at a shift of 0.
const BYPASS_MS: f32 = 20.0;
/// Samples kept between a tap and the newest sample, for the cubic interpolation.
const MARGIN: f64 = 2.0;
/// Largest step of the sweep phase per sample; one step never crosses two tap boundaries.
const MAX_STEP: f64 = 0.45;
/// Analysis input is clipped to this level, so a huge sample cannot overflow the tracker.
const TRACK_CLIP: f64 = 1.0e4;
/// Fewest and most predictor coefficients of the formant envelope (one per kHz plus 2 between).
const MIN_ORDER: usize = 8;
const MAX_ORDER: usize = 96;
/// Width of the Gaussian lag window, which widens each envelope peak to about this many hertz.
const LAG_HZ: f64 = 40.0;
/// White noise added to the autocorrelation (60 dB down), so a pure tone still gives a stable
/// predictor.
const WHITE: f64 = 1.0e-6;
/// Largest boost the envelope warp gives one bin: ln 16, about 24 dB.
const MAX_BOOST: f64 = 2.772_588_722_239_781;

/// STFT size of the formant stage: 512 at up to 50 kHz (10.7 ms at 48 kHz), 1024 up to 100 kHz,
/// 2048 above.
fn formant_size(sample_rate: f32) -> usize {
    fft_size(sample_rate) / 4
}

/// Fundamental period of the recent input, from YIN (de Cheveigné and Kawahara, 2002) run on a
/// low-passed, decimated copy. Every buffer is sized at creation.
///
/// It keeps two copies: the mean of the channels, and one channel alone. A frame whose mean holds
/// less than a quarter of that channel's energy (channels of opposite polarity cancel in the
/// mean) is analyzed on that channel. The channel is the first one until another channel holds
/// over four times its energy through one hop; the tracker then moves to the loudest channel, and
/// analyzes that channel's copy only once a whole frame of it has come in.
#[derive(Clone, Debug)]
struct Tracker {
    /// Input samples per analysis sample.
    factor: usize,
    count: usize,
    coeffs: [Coeffs; 2],
    feeds: [Feed; 2],
    at: usize,
    hop: usize,
    since: usize,
    frame: Vec<f32>,
    diff: Vec<f32>,
    min_tau: usize,
    max_tau: usize,
    /// Period in input samples, or `None` when the last frame was unvoiced.
    period: Option<f64>,
    /// Channel the second copy holds.
    channel: usize,
    /// Energy of each channel's clipped input since the last analysis.
    energy: Vec<f64>,
    /// Analysis samples of `channel` in the second copy, up to the frame length.
    filled: usize,
}

impl Tracker {
    fn new(sample_rate: f32, channels: usize) -> Self {
        let factor = (sample_rate / TRACK_RATE).round().max(1.0) as usize;
        let rate = sample_rate / factor as f32;
        let max_hz = MAX_HZ.min(rate / 4.0);
        let min_tau = ((rate / max_hz).floor() as usize).max(2);
        let max_tau = (rate / MIN_HZ).ceil() as usize + 1;
        let len = (2 * max_tau + 2).next_power_of_two();
        // Fourth-order Butterworth low-pass at a quarter of the analysis rate.
        let (sr, fc) = (sample_rate as f64, rate as f64 / 4.0);
        let coeffs = [0.541_196_1, 1.306_563].map(|q| Coeffs::design(FilterType::LowPass, sr, fc, q, 0.0));
        Tracker {
            factor,
            count: 0,
            coeffs,
            feeds: [Feed::new(len), Feed::new(len)],
            at: 0,
            hop: len / 4,
            since: 0,
            frame: vec![0.0; len],
            diff: vec![0.0; max_tau + 2],
            min_tau,
            max_tau,
            period: None,
            channel: 0,
            energy: vec![0.0; channels.max(1)],
            // The zeros the copy starts with are the first channel's silence.
            filled: len,
        }
    }

    fn reset(&mut self) {
        self.count = 0;
        self.feeds.iter_mut().for_each(Feed::reset);
        self.at = 0;
        self.since = 0;
        self.period = None;
        self.channel = 0;
        self.energy.fill(0.0);
        self.filled = self.frame.len();
    }

    /// Adds one input sample of channel `c` to that channel's energy.
    fn measure(&mut self, c: usize, x: f32) {
        if let Some(e) = self.energy.get_mut(c) {
            let x = (x as f64).clamp(-TRACK_CLIP, TRACK_CLIP);
            *e += x * x;
        }
    }

    /// Takes one input sample, as the mean of the channels and the sample of the channel in
    /// `self.channel`; runs an analysis every `hop` analysis samples.
    fn push(&mut self, mean: f32, single: f32) {
        let clipped = [mean, single].map(|x| (x as f64).clamp(-TRACK_CLIP, TRACK_CLIP));
        for (feed, x) in self.feeds.iter_mut().zip(clipped) {
            feed.filter(&self.coeffs, x);
        }
        self.count += 1;
        if self.count < self.factor {
            return;
        }
        self.count = 0;
        let mask = self.frame.len() - 1;
        for feed in &mut self.feeds {
            feed.ring[self.at] = feed.last as f32;
        }
        self.at = (self.at + 1) & mask;
        self.filled = (self.filled + 1).min(self.frame.len());
        self.since += 1;
        if self.since >= self.hop {
            self.since = 0;
            self.analyze();
            self.choose_channel();
        }
    }

    /// Moves the second copy to the loudest channel when that channel held over four times the
    /// energy of the one in use since the last analysis. The first of equally loud channels wins.
    fn choose_channel(&mut self) {
        let loudest = (0..self.energy.len()).fold(0, |b, c| if self.energy[c] > self.energy[b] { c } else { b });
        if self.energy[self.channel] < 0.25 * self.energy[loudest] {
            self.channel = loudest;
            self.feeds[1].reset();
            self.filled = 0;
        }
        self.energy.fill(0.0);
    }

    fn analyze(&mut self) {
        let [mean, single] = [0, 1].map(|f| self.feeds[f].ring.iter().map(|v| v * v).sum::<f32>());
        if mean < 0.25 * single && self.filled < self.frame.len() {
            // The channel's copy holds less than a frame since the move: keep the last period.
            return;
        }
        let feed = if mean < 0.25 * single { &self.feeds[1] } else { &self.feeds[0] };
        let mask = self.frame.len() - 1;
        for (i, v) in self.frame.iter_mut().enumerate() {
            *v = feed.ring[(self.at + i) & mask];
        }
        self.period = yin(&self.frame, &mut self.diff, self.min_tau, self.max_tau).map(|t| t * self.factor as f64);
    }

    /// Tap spacing for the current period: the most whole periods that fit in `max`, or `max`
    /// itself for unvoiced input and for a period longer than `max`.
    fn spacing(&self, max: f64) -> f64 {
        match self.period {
            Some(t) if t <= max => (max / t).floor() * t,
            _ => max,
        }
    }
}

/// One low-passed, decimated copy of the input that the tracker can analyze.
#[derive(Clone, Debug)]
struct Feed {
    lowpass: [Biquad; 2],
    /// The newest low-passed sample, kept at every input sample.
    last: f64,
    ring: Vec<f32>,
}

impl Feed {
    fn new(len: usize) -> Self {
        Feed { lowpass: [Biquad::new(), Biquad::new()], last: 0.0, ring: vec![0.0; len] }
    }

    fn reset(&mut self) {
        self.lowpass.iter_mut().for_each(Biquad::reset);
        self.last = 0.0;
        self.ring.iter_mut().for_each(|v| *v = 0.0);
    }

    fn filter(&mut self, coeffs: &[Coeffs; 2], x: f64) {
        let y = self.lowpass[0].tick(&coeffs[0], x);
        self.last = self.lowpass[1].tick(&coeffs[1], y);
    }
}

/// YIN on `frame`: the lag in samples, with parabolic interpolation, or `None` when no lag in
/// `min_tau..max_tau` falls below the threshold. `diff` holds at least `max_tau + 1` values.
fn yin(frame: &[f32], diff: &mut [f32], min_tau: usize, max_tau: usize) -> Option<f64> {
    let w = frame.len().checked_sub(max_tau)?;
    if max_tau <= min_tau + 2 || diff.len() <= max_tau || w == 0 {
        return None;
    }
    difference(frame, &mut diff[..=max_tau], w);
    normalize(&mut diff[..=max_tau]);
    pick(&diff[..=max_tau], min_tau)
}

/// Squared difference of the frame with itself at every lag.
fn difference(frame: &[f32], diff: &mut [f32], w: usize) {
    diff[0] = 0.0;
    for (tau, d) in diff.iter_mut().enumerate().skip(1) {
        *d = frame[..w].iter().zip(&frame[tau..tau + w]).map(|(a, b)| (a - b) * (a - b)).sum();
    }
}

/// Cumulative mean normalized difference, in place.
fn normalize(diff: &mut [f32]) {
    diff[0] = 1.0;
    let mut running = 0.0f32;
    for (tau, d) in diff.iter_mut().enumerate().skip(1) {
        running += *d;
        *d = if running > 0.0 { *d * tau as f32 / running } else { 1.0 };
    }
}

/// The first dip below the threshold, walked to its local minimum and interpolated.
fn pick(cmnd: &[f32], min_tau: usize) -> Option<f64> {
    let last = cmnd.len() - 1;
    let mut tau = (min_tau..last).find(|&t| cmnd[t] < THRESHOLD)?;
    while tau + 1 < last && cmnd[tau + 1] < cmnd[tau] {
        tau += 1;
    }
    let (a, b, c) = (cmnd[tau - 1] as f64, cmnd[tau] as f64, cmnd[tau + 1] as f64);
    let denom = a - 2.0 * b + c;
    let shift = if denom.abs() > 1e-12 { (0.5 * (a - c) / denom).clamp(-1.0, 1.0) } else { 0.0 };
    Some(tau as f64 + shift)
}

/// Four-point cubic Hermite read of `line` at a fractional `delay` behind `pos`. `delay` is at
/// least 2 and leaves two samples in the line behind it.
#[inline]
fn read(line: &[f32], mask: usize, pos: usize, delay: f64) -> f64 {
    let i = delay as usize;
    let f = delay - i as f64;
    let at = |k: usize| line[(pos + line.len() - k) & mask] as f64;
    let (ym1, y0, y1, y2) = (at(i - 1), at(i), at(i + 1), at(i + 2));
    let c1 = 0.5 * (y1 - ym1);
    let c2 = ym1 - 2.5 * y0 + 2.0 * y1 - 0.5 * y2;
    let c3 = 0.5 * (y2 - ym1) + 1.5 * (y0 - y1);
    ((c3 * f + c2) * f + c1) * f + y0
}

/// Read positions and gains of both taps for one sample.
#[derive(Clone, Copy, Debug)]
struct Taps {
    wet: f64,
    delay_a: f64,
    gain_a: f64,
    delay_b: f64,
}

/// Pitch shifter for a live voice, 10 ms of latency (±24 semitones and ±100 cents). Keep Formants
/// (`formant_follow`) adds the formant stage's latency, 10.7 ms at 48 kHz, and `latency` reports
/// it while the switch is on.
pub struct VoicePitch {
    pv: ParamValues,
    latency: usize,
    /// Formant stage of Keep Formants, and the share of its output against the shifted voice.
    follow: Stage,
    follow_mix: f64,
    follow_on: bool,
    /// Widest tap spacing that keeps both taps inside the line, in samples.
    max_spacing: f64,
    lines: Vec<Vec<f32>>,
    mask: usize,
    pos: usize,
    tracker: Tracker,
    ratio: f64,
    /// Sweep phase in `[0, 1)`: tap A is at the latency when it is 0.5, tap B when it is 0.
    phase: f64,
    spacing: f64,
    /// Share of the shifted signal against the plain delay.
    wet: f64,
    wet_step: f64,
}

impl VoicePitch {
    pub const PARAMS: &'static [ParamSpec] = &[
        ParamSpec::new("semitones", "Pitch", -24.0, 24.0, 0.0, Unit::Semitones),
        ParamSpec::new("cents", "Fine Tune (cents)", -100.0, 100.0, 0.0, Unit::None),
        ParamSpec::new("formant_follow", "Keep Formants", 0.0, 1.0, 0.0, Unit::Toggle),
    ];

    pub fn new(sample_rate: f32, channels: usize) -> Self {
        let sample_rate = crate::craft::sane_sample_rate(sample_rate);
        let ch = crate::craft::sane_channels(channels);
        let latency = ((sample_rate * LATENCY_MS / 1000.0).round() as usize).max(4);
        let len = (2 * latency + 8).next_power_of_two();
        let mut s = VoicePitch {
            pv: ParamValues::new(Self::PARAMS),
            latency,
            follow: Stage::new(sample_rate, ch),
            follow_mix: 0.0,
            follow_on: false,
            max_spacing: latency as f64 - MARGIN,
            lines: vec![vec![0.0; len]; ch],
            mask: len - 1,
            pos: 0,
            tracker: Tracker::new(sample_rate, ch),
            ratio: 1.0,
            phase: 0.5,
            spacing: latency as f64 - MARGIN,
            wet: 0.0,
            wet_step: 1.0 / (sample_rate * BYPASS_MS / 1000.0).max(1.0) as f64,
        };
        s.apply_params(true);
        s
    }

    fn apply_params(&mut self, snap: bool) {
        let shift = self.pv.v("semitones") as f64 + self.pv.v("cents") as f64 / 100.0;
        self.ratio = 2f64.powf(shift / 12.0);
        self.follow_on = self.pv.v("formant_follow") >= 0.5;
        if snap {
            self.wet = self.target_wet();
            self.follow_mix = self.follow_target();
        }
    }

    fn follow_target(&self) -> f64 {
        if self.follow_on { 1.0 } else { 0.0 }
    }

    fn target_wet(&self) -> f64 {
        if self.ratio == 1.0 { 0.0 } else { 1.0 }
    }

    /// Moves the crossfade and the sweep by one sample and returns where the taps read.
    fn advance(&mut self) -> Taps {
        let target = self.target_wet();
        self.wet = if self.wet < target { (self.wet + self.wet_step).min(target) } else { (self.wet - self.wet_step).max(target) };
        if self.wet == 0.0 {
            // Fully on the plain delay: the next shift starts with tap A at the latency.
            self.phase = 0.5;
            self.spacing = self.max_spacing;
        } else {
            self.sweep();
        }
        let pb = if self.phase >= 0.5 { self.phase - 0.5 } else { self.phase + 0.5 };
        let (l, s) = (self.latency as f64, self.spacing);
        Taps { wet: self.wet, delay_a: l + (self.phase - 0.5) * 2.0 * s, gain_a: (PI * self.phase).sin().powi(2), delay_b: l + (pb - 0.5) * 2.0 * s }
    }

    /// Advances the sweep phase. A tap whose delay changes by `1 - ratio` per sample reads the
    /// input `ratio` times as fast.
    fn sweep(&mut self) {
        let step = ((1.0 - self.ratio) / (2.0 * self.spacing)).clamp(-MAX_STEP, MAX_STEP);
        let raw = self.phase + step;
        let wrapped = !(0.0..1.0).contains(&raw);
        let p = raw - raw.floor();
        if wrapped || (p >= 0.5) != (self.phase >= 0.5) {
            self.regrain(p, wrapped);
        } else {
            self.phase = p;
        }
    }

    /// One tap has just passed the latency and the other is silent at the end of its sweep:
    /// take the tracker's spacing, and scale the centered tap's small offset so its delay does
    /// not jump.
    fn regrain(&mut self, p: f64, wrapped: bool) {
        let new = self.tracker.spacing(self.max_spacing);
        let k = self.spacing / new;
        self.spacing = new;
        let phase = if wrapped {
            // Tap B is centered; its offset from the center is `p` (just past 0) or `p - 1`.
            let u = (if p < 0.5 { p } else { p - 1.0 }) * k;
            let u = u.clamp(-MAX_STEP, MAX_STEP);
            if u < 0.0 { u + 1.0 } else { u }
        } else {
            0.5 + ((p - 0.5) * k).clamp(-MAX_STEP, MAX_STEP)
        };
        self.phase = if phase < 1.0 { phase } else { 0.0 };
    }
}

impl AudioEffect for VoicePitch {
    param_plumbing!("voice_pitch");
    fn latency(&self) -> usize {
        self.latency + if self.follow_on { self.follow.n } else { 0 }
    }
    fn tail_samples(&self) -> usize {
        // A tap reads up to `latency + max_spacing` samples back and the cubic read two samples
        // more, which is twice the latency in all. Keep Formants spreads a frame over up to the
        // formant stage's size more. A render drains `latency() + tail_samples()` samples.
        self.latency + if self.follow_on { self.follow.n } else { 0 }
    }
    fn reset(&mut self) {
        self.lines.iter_mut().for_each(|l| l.iter_mut().for_each(|v| *v = 0.0));
        self.pos = 0;
        self.tracker.reset();
        self.phase = 0.5;
        self.spacing = self.max_spacing;
        self.wet = self.target_wet();
        self.follow.reset();
        self.follow_mix = self.follow_target();
    }
    fn process(&mut self, channels: &mut [&mut [f32]]) {
        let len = block_len(channels);
        let ch = self.lines.len();
        let dry_at = self.mask + 1 - self.latency;
        let follow_target = self.follow_target();
        // The formant stage moves the envelope by the inverse of the pitch ratio.
        let back = (1.0 / self.ratio) as f32;
        for i in 0..len {
            let mut sum = 0.0f32;
            for (c, line) in self.lines.iter_mut().enumerate() {
                // A non-finite sample is stored as silence, so it never reaches the output. A
                // channel the block leaves out is stored as silence too while its line advances,
                // so after a gap of at least `latency() + tail_samples()` samples it holds none of
                // its earlier audio; after a shorter gap, audio still in the line can sound.
                let x = channels.get(c).map_or(0.0, |io| flush32(io[i]));
                line[self.pos] = x;
                sum += x;
                self.tracker.measure(c, x);
            }
            let single = self.lines[self.tracker.channel][self.pos];
            self.tracker.push(sum / ch as f32, single);
            let t = self.advance();
            let mix = if self.follow_mix < follow_target {
                (self.follow_mix + self.wet_step).min(follow_target)
            } else {
                (self.follow_mix - self.wet_step).max(follow_target)
            };
            self.follow_mix = mix;
            // While Keep Formants is off and faded out, the stage's frames copy the shifted voice,
            // so switching it on crossfades from a delayed copy instead of from silence.
            let warp = if mix > 0.0 { back } else { 1.0 };
            // A channel the block leaves out still reads its line into the formant stage, so the
            // audio its line holds reaches the stage on time; only its output is dropped.
            for (c, line) in self.lines.iter().enumerate() {
                let dry = line[(self.pos + dry_at) & self.mask] as f64;
                let y = if t.wet == 0.0 {
                    dry
                } else {
                    let shifted =
                        t.gain_a * read(line, self.mask, self.pos, t.delay_a) + (1.0 - t.gain_a) * read(line, self.mask, self.pos, t.delay_b);
                    t.wet * shifted + (1.0 - t.wet) * dry
                };
                let y = y.clamp(-f32::MAX as f64, f32::MAX as f64);
                let z = self.follow.tick(c, y as f32, warp);
                // The stage's output is `n` samples later than `y`, so a switch fades one out
                // before the other comes in instead of mixing them.
                let out = if mix < 0.5 { (1.0 - 2.0 * mix) * y } else { (2.0 * mix - 1.0) * z as f64 };
                if let Some(io) = channels.get_mut(c) {
                    io[i] = out.clamp(-f32::MAX as f64, f32::MAX as f64) as f32;
                }
            }
            self.pos = (self.pos + 1) & self.mask;
        }
    }
}

/// Spectral envelope of the recent input from linear prediction, and the warp that moves it.
/// Every buffer is sized at creation.
#[derive(Clone, Debug)]
struct Envelope {
    fft: Fft,
    /// Hann window over the analyzed history.
    window: Vec<f64>,
    /// Gaussian lag window, one value per autocorrelation lag (`order + 1`).
    lags: Vec<f64>,
    frame: Vec<f64>,
    r: Vec<f64>,
    /// Predictor coefficients, `a[0] = 1`.
    a: Vec<f64>,
    prev: Vec<f64>,
    re: Vec<f32>,
    im: Vec<f32>,
    /// Natural log of the envelope's magnitude, bins 0..=n/2 of the STFT.
    log: Vec<f32>,
}

impl Envelope {
    /// An envelope for STFT frames of `n` points, read from the last `2 n` samples.
    fn new(n: usize, sample_rate: f32) -> Self {
        let order = ((sample_rate / 1000.0).round() as usize + 2).clamp(MIN_ORDER, MAX_ORDER);
        let w = 2 * n;
        let window = (0..w).map(|i| 0.5 - 0.5 * (2.0 * PI * (i as f64 + 0.5) / w as f64).cos()).collect();
        let lags = (0..=order)
            .map(|i| {
                let x = 2.0 * PI * LAG_HZ * i as f64 / sample_rate as f64;
                (-0.5 * x * x).exp()
            })
            .collect();
        Envelope {
            fft: Fft::new(n),
            window,
            lags,
            frame: vec![0.0; w],
            r: vec![0.0; order + 1],
            a: vec![0.0; order + 1],
            prev: vec![0.0; order + 1],
            re: vec![0.0; n],
            im: vec![0.0; n],
            log: vec![0.0; n / 2 + 1],
        }
    }

    /// Reads the envelope of the newest `2 n` samples of `history`. Returns `false` for silence,
    /// which has no envelope.
    fn measure(&mut self, history: &History) -> bool {
        let mask = history.ring.len() - 1;
        for (i, (v, w)) in self.frame.iter_mut().zip(&self.window).enumerate() {
            *v = history.ring[(history.pos + i) & mask] as f64 * w;
        }
        let len = self.frame.len();
        self.r[0] = dot(&self.frame, &self.frame) * self.lags[0];
        if !(self.r[0] > 0.0 && self.r[0].is_finite()) {
            return false;
        }
        for (lag, (r, w)) in self.r.iter_mut().zip(&self.lags).enumerate().skip(1) {
            *r = dot(&self.frame[..len - lag], &self.frame[lag..]) * w;
        }
        self.r[0] *= 1.0 + WHITE;
        levinson(&self.r, &mut self.a, &mut self.prev);
        // The envelope is 1 / |A| on the bins of the STFT.
        self.re.fill(0.0);
        self.im.fill(0.0);
        for (v, a) in self.re.iter_mut().zip(&self.a) {
            *v = *a as f32;
        }
        self.fft.forward(&mut self.re, &mut self.im);
        for (l, (re, im)) in self.log.iter_mut().zip(self.re.iter().zip(&self.im)) {
            *l = (-0.5 * (*re as f64 * *re as f64 + *im as f64 * *im as f64 + 1e-30).ln()) as f32;
        }
        true
    }

    /// Multiplies the half spectrum `re`/`im` (bins 0..=n/2) by the envelope read at `bin /
    /// ratio` over the envelope at the bin, so the envelope moves up by `ratio` and the
    /// harmonics stay. A frame with a non-finite bin is replaced with silence.
    fn warp(&self, re: &mut [f32], im: &mut [f32], ratio: f32) {
        let half = self.log.len();
        let (re, im) = (&mut re[..half], &mut im[..half]);
        if !re.iter().chain(im.iter()).fold(true, |ok, v| ok & v.is_finite()) {
            re.fill(0.0);
            im.fill(0.0);
            return;
        }
        let last = (half - 1) as f32;
        for k in 0..half {
            let src = (k as f32 / ratio).min(last);
            let i = src as usize;
            let e = match self.log.get(i + 1) {
                Some(next) => self.log[i] + (src - i as f32) * (next - self.log[i]),
                None => self.log[i],
            };
            let g = ((e - self.log[k]) as f64).min(MAX_BOOST).exp() as f32;
            re[k] *= g;
            im[k] *= g;
        }
    }
}

/// Dot product of two slices of the same length, in four running sums so it vectorizes.
fn dot(a: &[f64], b: &[f64]) -> f64 {
    let mut sums = [0.0f64; 4];
    let ((ca, ra), (cb, rb)) = (a.as_chunks::<4>(), b.as_chunks::<4>());
    for (x, y) in ca.iter().zip(cb) {
        for ((s, x), y) in sums.iter_mut().zip(x).zip(y) {
            *s += x * y;
        }
    }
    let rest: f64 = ra.iter().zip(rb).map(|(x, y)| x * y).sum();
    (sums[0] + sums[1]) + (sums[2] + sums[3]) + rest
}

/// Levinson-Durbin recursion: the predictor `a` (`a[0] = 1`) of the autocorrelation `r`. It
/// stops at the first reflection coefficient that would make the predictor unstable.
fn levinson(r: &[f64], a: &mut [f64], prev: &mut [f64]) {
    a.fill(0.0);
    a[0] = 1.0;
    let mut err = r[0];
    for i in 1..a.len() {
        let acc = r[i] + (1..i).map(|j| a[j] * r[i - j]).sum::<f64>();
        let k = -acc / err;
        // NaN (from a zero error) also stops the recursion.
        if k.is_nan() || k.abs() >= 1.0 {
            return;
        }
        prev[..i].copy_from_slice(&a[..i]);
        for j in 1..i {
            a[j] = prev[j] + k * prev[i - j];
        }
        a[i] = k;
        err *= 1.0 - k * k;
    }
}

/// The newest samples of one channel, for the envelope.
#[derive(Clone, Debug)]
struct History {
    ring: Vec<f32>,
    /// Where the next sample goes, which is also the oldest sample.
    pos: usize,
}

impl History {
    fn push(&mut self, x: f32) {
        self.ring[self.pos] = x;
        self.pos = (self.pos + 1) & (self.ring.len() - 1);
    }

    fn reset(&mut self) {
        self.ring.fill(0.0);
        self.pos = 0;
    }
}

/// STFT stage that moves each channel's envelope, fed one sample at a time: the formant
/// shifter, and the formant stage of `voice_pitch`'s Keep Formants.
#[derive(Clone, Debug)]
struct Stage {
    n: usize,
    hop: usize,
    scale: f32,
    spec: Spectral,
    stft: Vec<StftChannel>,
    history: Vec<History>,
    env: Envelope,
}

impl Stage {
    fn new(sample_rate: f32, channels: usize) -> Self {
        let n = formant_size(sample_rate);
        Stage {
            n,
            hop: n / 4,
            // √Hann on both sides is Hann, which sums to 2 at a hop of n/4; the inverse FFT is
            // unscaled.
            scale: 1.0 / (2 * n) as f32,
            spec: Spectral::new(n, true),
            stft: vec![StftChannel::new(n); channels],
            history: vec![History { ring: vec![0.0; 2 * n], pos: 0 }; channels],
            env: Envelope::new(n, sample_rate),
        }
    }

    fn reset(&mut self) {
        self.stft.iter_mut().for_each(StftChannel::reset);
        self.history.iter_mut().for_each(History::reset);
    }

    /// Pushes one sample of a channel and returns the stage's output for it, `n` samples later.
    /// A frame moves the envelope by `ratio`, which can spread a sound over the frame, so the
    /// output can go on for up to `n` samples more (the tail). At a ratio of 1, and for silence, a frame only
    /// windows and adds its input, which needs no FFT.
    fn tick(&mut self, channel: usize, x: f32, ratio: f32) -> f32 {
        let Stage { n, hop, scale, spec, stft, history, env } = self;
        let half = *n / 2 + 1;
        history[channel].push(x);
        let history = &history[channel];
        let z = stft[channel].tick(x, *hop, &mut |input, out| {
            if ratio != 1.0 && env.measure(history) {
                spec.analyze(input);
                env.warp(&mut spec.re[..half], &mut spec.im[..half], ratio);
                spec.synthesize_add(out, *scale);
            } else {
                for ((o, x), w) in out.iter_mut().zip(input).zip(&spec.window) {
                    *o += x * w * w * 0.5;
                }
            }
        });
        // A huge finite input can overflow the inverse FFT.
        flush32(z)
    }
}

/// Formant shifter for a live voice: moves the spectral envelope by -12 to +12 semitones (a ratio
/// of 0.5 to 2) and keeps the harmonics. Its latency is the STFT size, 512 samples (10.7 ms) at
/// 48 kHz.
pub struct VoiceFormant {
    pv: ParamValues,
    stage: Stage,
    ratio: f32,
}

impl VoiceFormant {
    pub const PARAMS: &'static [ParamSpec] = &[ParamSpec::new("semitones", "Formant Shift", -12.0, 12.0, 0.0, Unit::Semitones)];

    pub fn new(sample_rate: f32, channels: usize) -> Self {
        let sample_rate = crate::craft::sane_sample_rate(sample_rate);
        let mut s = VoiceFormant { pv: ParamValues::new(Self::PARAMS), stage: Stage::new(sample_rate, crate::craft::sane_channels(channels)), ratio: 1.0 };
        s.apply_params(true);
        s
    }

    fn apply_params(&mut self, _snap: bool) {
        self.ratio = 2f32.powf(self.pv.v("semitones") / 12.0);
    }
}

impl AudioEffect for VoiceFormant {
    param_plumbing!("voice_formant");
    fn latency(&self) -> usize {
        self.stage.n
    }
    fn tail_samples(&self) -> usize {
        self.stage.n
    }
    fn reset(&mut self) {
        self.stage.reset();
    }
    fn process(&mut self, channels: &mut [&mut [f32]]) {
        let len = block_len(channels);
        for i in 0..len {
            for c in 0..self.stage.stft.len() {
                // A non-finite sample is taken as silence, so it never reaches the output. A
                // channel the block leaves out is fed silence while its state advances, so after
                // a gap of at least `latency() + tail_samples()` samples it holds none of its
                // earlier audio; after a shorter gap, audio still pending can sound.
                match channels.get_mut(c) {
                    Some(io) => io[i] = self.stage.tick(c, flush32(io[i]), self.ratio),
                    None => {
                        self.stage.tick(c, 0.0, self.ratio);
                    }
                }
            }
        }
    }
}


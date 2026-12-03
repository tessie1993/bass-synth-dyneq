// Ported from SoundCraft (MIT OR Apache-2.0), craft-libs crates/audio-dsp/src/effects/suppress.rs
//! Noise suppression for a live voice (`noise_suppression`), with 256 samples (5.3 ms) of latency
//! at 48 kHz.
//!
//! The effect runs a short STFT: 256 points at up to 50 kHz (twice that for each doubling of the
//! rate above it), a hop of a quarter of the size, and square-root Hann windows. Each bin's noise
//! power is the smallest value of its smoothed power over the last 1.5 s (minimum statistics,
//! R. Martin, 2001), so the estimate follows a noise floor that changes and needs no "learn noise"
//! step. Each bin's gain is a Wiener gain on the decision-directed a priori SNR (Ephraim and Malah,
//! 1984), held at or above the floor that `reduction` sets, and averaged with its neighbors. At a
//! reduction of 0 every gain is 1 and the effect is a plain delay.
//!
//! A frame enters the noise estimate only after the next four frames have arrived. A frame of
//! digital silence (a mute or a gate) drops the frames still waiting, and the four frames after
//! it do not enter either, so no frame that shares a sample with the silence lowers the estimate
//! and lets the noise pass when the sound resumes, wherever between two hops the silence ends.
//! A mute too short to fill a frame keeps every frame that holds a sample of it out too, down to
//! a run of zeros one hop long (64 samples at 48 kHz); a shorter run of zeros counts as sound.
//! Nor does a frame more than 15 dB below the estimate, until such frames have lasted a whole
//! search window without digital silence between them (the floor has really fallen).
//! The noise power the gains are computed from falls at once and rises by at most 10 dB a
//! second, so a vowel or a note held for longer than the search window keeps its level for a few
//! seconds more, and a noise floor that rises by 12 dB is suppressed again within 3 s.
//! After a reset the gain floor moves from 0 dB toward the attenuation set by `reduction` over
//! the first search window of sound. The first noise estimate after a reset starts from the
//! median bin's power. Each bin's value is clamped between 30 dB below its own estimate and its
//! own estimate. The noise power then rises by at most 10 dB a second. A vowel held from the
//! first sample keeps its level for a few seconds, like one held after a stretch of noise, while
//! steady noise of an even spectrum is suppressed as soon as the floor allows; noise whose
//! spectrum is uneven takes up to 3 s more in the bins well above the median. Continuous voiced
//! or tonal audio present from startup can eventually enter the noise estimate and be attenuated.

use super::stft::{Pairing, Plan, Spectral, StftChannel, stream};
use crate::craft::{AudioEffect, MAX_CHANNELS, ParamSpec, ParamValues, Unit, block_len, db_to_gain, flush32, param_plumbing};

/// Length of the minimum-statistics search, and the number of sub-windows it rotates through.
const SEARCH_S: f32 = 1.5;
const SUBWINDOWS: usize = 8;
/// Time constant of the smoothing of each bin's power.
const POWER_MS: f32 = 10.0;
/// Time constant of the decision-directed a priori SNR.
const PRIORI_MS: f32 = 80.0;
/// Ratio of the mean noise power to the minimum of its smoothed power with these windows (see
/// `the_noise_estimate_follows_white_noise`).
const BIAS: f32 = 3.25;
/// Smallest noise power a bin is divided by, so digital silence keeps its gain at the floor.
const MIN_NOISE: f32 = 1.0e-30;
/// A frame whose power is below the estimated noise power by this ratio (15 dB) is quiet.
const QUIET: f32 = 1.0 / 32.0;
/// Frames that share a sample with any one frame: the hop is a quarter of the STFT size.
const OVERLAP: usize = 4;
/// Lowest the first noise power of a bin starts against the bin's own estimate (30 dB).
const SEED_SPAN: f32 = 1.0e-3;
/// Fastest rise of the noise power a bin's gain is computed from, in dB per second.
const RISE_DB_S: f32 = 10.0;

/// STFT size: 256 at up to 50 kHz (5.3 ms at 48 kHz), doubled for each doubling of the rate above
/// it, up to 8192.
fn suppress_size(sample_rate: f32) -> usize {
    let (mut n, mut top) = (256, 50_000.0);
    while sample_rate > top && n < 8192 {
        n *= 2;
        top *= 2.0;
    }
    n
}

/// Smoothing and floor shared by every frame, from the parameters and the frame rate.
#[derive(Clone, Copy, Debug)]
struct Coefs {
    /// Lowest gain a bin gets.
    floor: f32,
    /// Weight of the previous smoothed power.
    smooth: f32,
    /// Weight of the previous frame's clean power in the a priori SNR.
    priori: f32,
    /// Frames in one minimum-statistics sub-window.
    sub_frames: usize,
    /// Frames in the whole search window.
    window: usize,
    /// Largest ratio of one frame's noise power to the previous frame's (`RISE_DB_S`).
    rise: f32,
}

/// One channel's noise estimate and gains. Every buffer is sized at creation.
#[derive(Clone, Debug)]
struct Bins {
    /// Smoothed power of each bin.
    power: Vec<f32>,
    /// Smallest smoothed power in the current sub-window.
    min: Vec<f32>,
    /// Smallest smoothed power of each of the last `SUBWINDOWS` sub-windows.
    ring: Vec<f32>,
    slot: usize,
    frames: usize,
    /// Power the previous frame kept (gain² × power).
    clean: Vec<f32>,
    gains: Vec<f32>,
    /// Smallest smoothed power of the search window for each bin, for the frame being processed.
    est: Vec<f32>,
    /// Noise power of each bin that the gains are computed from: `est` times the bias, rising by
    /// at most `RISE_DB_S`.
    noise: Vec<f32>,
    /// Power of each bin of the frames waiting to enter the estimate, `OVERLAP` frames of
    /// `bins` values, the oldest at `head`.
    queue: Vec<f32>,
    /// Total power of each waiting frame, and whether it may enter the estimate.
    queue_total: [f32; OVERLAP],
    queue_ok: [bool; OVERLAP],
    /// Whether a mute began between a waiting frame and the one before it.
    queue_cut: [bool; OVERLAP],
    /// Whether a mute began since the last frame was queued.
    cut_pending: bool,
    head: usize,
    queued: usize,
    /// Whether a frame has entered the estimate since the last reset.
    started: bool,
    /// Frames that entered the estimate since the last reset, up to a search window.
    heard: usize,
    /// Frames with sound since the last frame of digital silence, up to `OVERLAP + 1`. It starts
    /// at 1: the zeros the STFT starts with end on a hop boundary, so `OVERLAP` frames clear them.
    since_zero: usize,
    /// Quiet frames in a row since the last frame of digital silence, up to a search window.
    quiet_run: usize,
    /// Whether `noise` has been set from a first estimate since the last reset.
    seeded: bool,
    /// Room to find the median bin of the first estimate.
    scratch: Vec<f32>,
    /// Zero samples in a row up to the last sample, up to a hop.
    zero_run: usize,
    /// Samples since the last sample of a mute (a run of at least a hop of zeros), or `usize::MAX`
    /// when there has been none since the last reset.
    since_mute: usize,
    /// Samples since the last frame.
    since_frame: usize,
}

impl Bins {
    fn new(bins: usize) -> Self {
        Bins {
            power: vec![0.0; bins],
            min: vec![f32::INFINITY; bins],
            ring: vec![f32::INFINITY; bins * SUBWINDOWS],
            slot: 0,
            frames: 0,
            clean: vec![0.0; bins],
            gains: vec![1.0; bins],
            est: vec![f32::INFINITY; bins],
            noise: vec![f32::INFINITY; bins],
            queue: vec![0.0; bins * OVERLAP],
            queue_total: [0.0; OVERLAP],
            queue_ok: [false; OVERLAP],
            queue_cut: [false; OVERLAP],
            cut_pending: false,
            head: 0,
            queued: 0,
            started: false,
            heard: 0,
            since_zero: 1,
            quiet_run: 0,
            seeded: false,
            scratch: vec![0.0; bins],
            zero_run: 0,
            since_mute: usize::MAX,
            since_frame: 0,
        }
    }

    fn reset(&mut self) {
        self.power.fill(0.0);
        self.min.fill(f32::INFINITY);
        self.ring.fill(f32::INFINITY);
        self.clean.fill(0.0);
        self.gains.fill(1.0);
        self.est.fill(f32::INFINITY);
        self.noise.fill(f32::INFINITY);
        self.slot = 0;
        self.frames = 0;
        self.head = 0;
        self.queued = 0;
        self.cut_pending = false;
        self.started = false;
        self.heard = 0;
        self.since_zero = 1;
        self.quiet_run = 0;
        self.seeded = false;
        self.zero_run = 0;
        self.since_mute = usize::MAX;
        self.since_frame = 0;
    }

    /// Takes one input sample before the STFT does, to find mutes too short to give a frame of
    /// digital silence. Once `hop` zeros run in a row, the frame still waiting that holds the first
    /// of them leaves the queue, and so does every later frame that holds a sample of the run.
    fn sample(&mut self, x: f32, hop: usize) {
        self.since_frame += 1;
        self.zero_run = if x == 0.0 { (self.zero_run + 1).min(hop) } else { 0 };
        if self.zero_run < hop {
            self.since_mute = self.since_mute.saturating_add(1);
            return;
        }
        if self.since_mute != 0 {
            // The run has just reached a hop. It started `hop - 1` samples ago, so of the frames
            // waiting only the newest can hold it: when it ended less than a hop ago.
            if self.queued > 0 && self.since_frame < hop {
                self.queue_ok[(self.head + self.queued - 1) % OVERLAP] = false;
            }
            self.cut_pending = true;
        }
        self.since_mute = 0;
    }

    /// Noise power of bin `k` for the frame last processed: the smallest smoothed power of the
    /// search window times the bias, rising by at most `RISE_DB_S`.
    fn noise(&self, k: usize) -> f32 {
        self.noise[k].max(MIN_NOISE)
    }

    /// Moves the oldest waiting frame into the noise estimate, unless it shares a sample with
    /// digital silence, or it is quiet and quiet frames have not yet lasted a search window.
    fn commit(&mut self, c: &Coefs) {
        let bins = self.power.len();
        let at = self.head;
        self.head = (at + 1) % OVERLAP;
        self.queued -= 1;
        if self.queue_cut[at] {
            self.quiet_run = 0;
        }
        if !self.queue_ok[at] {
            return;
        }
        let noise_total = self.est.iter().map(|e| e * BIAS).sum::<f32>();
        let quiet = noise_total.is_finite() && self.queue_total[at] < noise_total * QUIET;
        self.quiet_run = if quiet { (self.quiet_run + 1).min(c.window) } else { 0 };
        if quiet && self.quiet_run < c.window {
            return;
        }
        let a = if self.started { c.smooth } else { 0.0 };
        for k in 0..bins {
            let p = self.queue[at * bins + k];
            self.power[k] = flush32(a * self.power[k] + (1.0 - a) * p);
            self.min[k] = self.min[k].min(self.power[k]);
            self.est[k] = self.est[k].min(self.power[k]);
        }
        self.frames += 1;
        if self.frames == c.sub_frames {
            for k in 0..bins {
                self.ring[self.slot * bins + k] = self.min[k];
                self.min[k] = f32::INFINITY;
            }
            self.slot = (self.slot + 1) % SUBWINDOWS;
            self.frames = 0;
        }
        self.started = true;
        self.heard = (self.heard + 1).min(c.window);
    }

    /// Takes one frame's half spectrum, updates the noise estimate and the gains, and writes the
    /// gains averaged with their neighbors to `out`. A frame with a non-finite bin leaves the
    /// state as it is and repeats the last gains.
    fn frame(&mut self, re: &[f32], im: &[f32], c: &Coefs, out: &mut [f32]) {
        let bins = self.power.len();
        self.since_frame = 0;
        let finite = re.iter().zip(im).fold(true, |ok, (a, b)| ok & (a * a + b * b).is_finite());
        if finite {
            for k in 0..bins {
                self.est[k] = (0..SUBWINDOWS).fold(self.min[k], |m, u| m.min(self.ring[u * bins + k]));
            }
            let total = (0..bins).map(|k| re[k] * re[k] + im[k] * im[k]).sum::<f32>();
            if total == 0.0 {
                // Digital silence: the frames still waiting share a sample with it, and so do the
                // next `OVERLAP - 1` frames, or the next `OVERLAP` when the silence ends between
                // two hops. A quiet run ends here too.
                self.queued = 0;
                self.cut_pending = false;
                self.since_zero = 0;
                self.quiet_run = 0;
            } else {
                self.since_zero = (self.since_zero + 1).min(OVERLAP + 1);
                if self.queued == OVERLAP {
                    self.commit(c);
                }
                let at = (self.head + self.queued) % OVERLAP;
                for k in 0..bins {
                    self.queue[at * bins + k] = re[k] * re[k] + im[k] * im[k];
                }
                self.queue_total[at] = total;
                self.queue_cut[at] = std::mem::take(&mut self.cut_pending);
                // A frame holds the last STFT size of samples, `2 * (bins - 1)`.
                self.queue_ok[at] = self.since_zero > OVERLAP && self.since_mute >= 2 * (bins - 1);
                self.queued += 1;
            }
            if self.started && !self.seeded {
                // The first estimate: a bin well above the median bin, such as a harmonic of a
                // vowel held from the start, starts from the median and rises from there.
                self.seeded = true;
                self.scratch.copy_from_slice(&self.est);
                let median = *self.scratch.select_nth_unstable_by(bins / 2, f32::total_cmp).1 * BIAS;
                for k in 0..bins {
                    let own = self.est[k] * BIAS;
                    self.noise[k] = own.min(median.max(own * SEED_SPAN));
                }
            }
            // The floor moves from 1 to `c.floor` (in dB) over the first search window of sound.
            let floor = c.floor.powf(self.heard as f32 / c.window as f32);
            for k in 0..bins {
                let p = re[k] * re[k] + im[k] * im[k];
                // The noise power falls at once and rises by at most `c.rise` a frame, so a sound
                // held longer than the search window is not taken for the noise at once.
                self.noise[k] = (self.est[k] * BIAS).min(self.noise[k].max(MIN_NOISE) * c.rise);
                let noise = self.noise(k);
                let excess = (p / noise - 1.0).max(0.0);
                let xi = c.priori * self.clean[k] / noise + (1.0 - c.priori) * excess;
                // `1 - 1 / (1 + xi)` is `xi / (1 + xi)`, and stays 1 for an infinite `xi`.
                let g = (1.0 - 1.0 / (1.0 + xi)).max(floor);
                self.gains[k] = g;
                self.clean[k] = flush32(g * g * p);
            }
        }
        for k in 0..bins {
            let lo = self.gains[k.saturating_sub(1)];
            let hi = self.gains[(k + 1).min(bins - 1)];
            out[k] = 0.25 * lo + 0.5 * self.gains[k] + 0.25 * hi;
        }
    }
}

/// Noise suppression for a live voice: lowers steady background noise (fans, hiss, room tone) by
/// up to `reduction` dB, with no step that learns the noise first. Its latency is the STFT size,
/// 256 samples (5.3 ms) at 48 kHz. Continuous voiced or tonal audio present from startup can
/// enter the noise estimate and be attenuated after the initial search window.
pub struct NoiseSuppression {
    pv: ParamValues,
    n: usize,
    hop: usize,
    spec: Spectral,
    stft: Vec<StftChannel>,
    bins: Vec<Bins>,
    /// Gains of the frame being processed, averaged with their neighbors.
    smoothed: Vec<f32>,
    coefs: Coefs,
    sample_rate: f32,
    /// Samples since the last frame, the same in every channel.
    pos: usize,
}

impl NoiseSuppression {
    pub const PARAMS: &'static [ParamSpec] = &[ParamSpec::new("reduction", "Reduction", 0.0, 40.0, 24.0, Unit::Decibels)];

    pub fn new(sample_rate: f32, channels: usize) -> Self {
        let sample_rate = crate::craft::sane_sample_rate(sample_rate);
        let n = suppress_size(sample_rate);
        let bins = n / 2 + 1;
        let ch = crate::craft::sane_channels(channels);
        let mut s = NoiseSuppression {
            pv: ParamValues::new(Self::PARAMS),
            n,
            hop: n / OVERLAP,
            spec: Spectral::new(n, true),
            stft: vec![StftChannel::new(n); ch],
            bins: vec![Bins::new(bins); ch],
            smoothed: vec![1.0; bins],
            coefs: Coefs { floor: 1.0, smooth: 0.0, priori: 0.0, sub_frames: 1, window: SUBWINDOWS, rise: 1.0 },
            sample_rate,
            pos: 0,
        };
        s.apply_params(true);
        s
    }

    fn apply_params(&mut self, _snap: bool) {
        let frame_s = self.hop as f32 / self.sample_rate;
        let sub_frames = ((SEARCH_S / frame_s / SUBWINDOWS as f32).round() as usize).max(1);
        self.coefs = Coefs {
            floor: db_to_gain(-self.pv.v("reduction")),
            smooth: (-frame_s * 1000.0 / POWER_MS).exp(),
            priori: (-frame_s * 1000.0 / PRIORI_MS).exp(),
            sub_frames,
            window: sub_frames * SUBWINDOWS,
            // A power ratio: twice the dB of an amplitude ratio.
            rise: db_to_gain(2.0 * RISE_DB_S * frame_s),
        };
    }
}

impl AudioEffect for NoiseSuppression {
    param_plumbing!("noise_suppression");
    fn latency(&self) -> usize {
        self.n
    }
    fn tail_samples(&self) -> usize {
        self.n
    }
    fn reset(&mut self) {
        self.stft.iter_mut().for_each(StftChannel::reset);
        self.bins.iter_mut().for_each(Bins::reset);
        self.pos = 0;
    }
    fn process(&mut self, channels: &mut [&mut [f32]]) {
        let len = block_len(channels);
        let nch = channels.len().min(self.stft.len());
        // A non-finite sample is taken as silence, so it never reaches the output.
        for c in channels.iter_mut().take(nch) {
            c[..len].iter_mut().for_each(|v| *v = flush32(*v));
        }
        let (n, hop, coefs) = (self.n, self.hop, self.coefs);
        let scale = 1.0 / (n as f32 * 2.0);
        let plan = Plan { hop, scale, pairing: Pairing::SynthesisOnly };
        // The block runs in pieces that end at the next frame, so each channel's noise estimate
        // takes every sample of a frame before the STFT frames it.
        let mut start = 0;
        while start < len {
            let end = len.min(start + hop - self.pos);
            for (b, c) in self.bins.iter_mut().zip(channels.iter()).take(nch) {
                c[start..end].iter().for_each(|&x| b.sample(x, hop));
            }
            let mut piece: [&mut [f32]; MAX_CHANNELS] = std::array::from_fn(|_| <&mut [f32]>::default());
            for (p, c) in piece.iter_mut().zip(channels.iter_mut()).take(nch) {
                *p = &mut c[start..end];
            }
            let (bins, smoothed) = (&mut self.bins, &mut self.smoothed);
            stream(&mut self.stft, &mut self.spec, &mut piece[..nch], end - start, plan, &mut |ch, _, re, im| {
                bins[ch].frame(re, im, &coefs, smoothed);
                for ((r, i), g) in re.iter_mut().zip(im.iter_mut()).zip(smoothed.iter()) {
                    *r *= g;
                    *i *= g;
                }
            });
            self.pos = (self.pos + end - start) % hop;
            start = end;
        }
        // A channel the block leaves out is fed silence, so it holds none of its earlier audio
        // when it comes back.
        let half = n / 2 + 1;
        let (spec, smoothed) = (&mut self.spec, &mut self.smoothed);
        for (st, b) in self.stft.iter_mut().zip(self.bins.iter_mut()).skip(nch) {
            for _ in 0..len {
                b.sample(0.0, hop);
                st.tick(0.0, hop, &mut |input, out| {
                    spec.analyze(input);
                    b.frame(&spec.re[..half], &spec.im[..half], &coefs, smoothed);
                    for k in 0..half {
                        spec.re[k] *= smoothed[k];
                        spec.im[k] *= smoothed[k];
                    }
                    spec.synthesize_add(out, scale);
                });
            }
        }
        // A huge finite input can overflow the inverse FFT.
        for c in channels.iter_mut().take(nch) {
            c[..len].iter_mut().for_each(|v| *v = flush32(*v));
        }
    }
}


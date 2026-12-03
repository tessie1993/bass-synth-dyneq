// Ported from SoundCraft (MIT OR Apache-2.0), craft-libs crates/audio-dsp/src/resample.rs
//! Streaming sample-rate conversion for playback, when the output device runs at another rate
//! than the sequence (a 44.1 kHz device playing a 48 kHz sequence).
//!
//! Every output sample's source position comes from its absolute output frame, as an exact
//! rational (`frame × from / to`), and is linearly interpolated, so the output is identical however
//! the stream is cut into blocks: no phase jump at block boundaries. Source frames are pulled in
//! contiguous, non-overlapping spans, so whatever produces them (the mixer, with its effect state)
//! sees one continuous stream. Output lags the source by one source sample (≈21 µs at 48 kHz),
//! which is what lets each block interpolate without reading ahead.
//!
//! When the rate goes down, the source first passes an elliptic low-pass (9th order, 0.1 dB
//! ripple up to 0.42 × the output rate, 80 dB stop band) as it is pulled, so content above the
//! output's Nyquist frequency does not fold back into the audible band. The filter delays the
//! source a little more (its group delay, a few output samples in the pass band) and starts from
//! silence after a seek.

use crate::craft::biquad::Biquad;
use crate::craft::design::{Band, Family, Sections, Spec, design};

/// Converts a planar stream from `from` Hz to `to` Hz, block by block.
#[derive(Debug, Clone)]
pub struct StreamResampler {
    from: u32,
    to: u32,
    /// Source frames `[held_start, held_start + held[c].len())` kept from the last pull.
    held_start: i64,
    held: Vec<Vec<f32>>,
    /// The output frame the next block is expected to start at (contiguous playback).
    next_out: Option<i64>,
    /// The anti-aliasing low-pass when the rate goes down, and its state per channel.
    aa: Option<Sections>,
    aa_state: Vec<Vec<Biquad>>,
}

/// Maximum source frames fetched in a single resampler pull.
pub const MAX_RESAMPLE_SOURCE_SPAN: usize = 384_000 * 10;

/// Largest output position, either side of 0, that [`StreamResampler::process`] reads (about 23
/// years at 1.536 MHz); a position or block end beyond it is clamped to it. Source positions then
/// stay far inside `i64`.
pub const MAX_RESAMPLE_POSITION: i64 = 1 << 50;

/// Most output frames one [`StreamResampler::process`] call returns.
pub const MAX_RESAMPLE_BLOCK: usize = 65_536;

/// Most source samples, over all channels, the resampler holds at once (16 MiB of `f32`).
pub const MAX_RESAMPLE_HELD: usize = 1 << 22;

impl StreamResampler {
    /// Both rates are clamped to [`crate::craft::MIN_SAMPLE_RATE`] ..= [`crate::craft::MAX_SAMPLE_RATE`] (1 kHz
    /// to 1.536 MHz), so one output frame never needs more than 1,536 source frames.
    pub fn new(from: u32, to: u32) -> Self {
        let sane = |r: u32| r.clamp(crate::craft::MIN_SAMPLE_RATE as u32, crate::craft::MAX_SAMPLE_RATE as u32);
        let (from, to) = (sane(from), sane(to));
        let aa = (from > to).then(|| {
            let spec = Spec { family: Family::Elliptic, band: Band::LowPass, order: 9, f1: 0.42 * to as f64, f2: 0.0, ripple_db: 0.1, stop_db: 80.0 };
            design(&spec, from as f64)
        });
        Self { from, to, held_start: 0, held: Vec::new(), next_out: None, aa, aa_state: Vec::new() }
    }

    /// Append `want` frames of `got` to the held source, through the anti-aliasing filter when
    /// there is one. The first span after a seek sets the channel count and starts the filter
    /// from silence.
    fn append(&mut self, got: &[Vec<f32>], want: usize) {
        if self.held.is_empty() {
            let channels = crate::craft::sane_channels(got.len());
            self.held = vec![Vec::new(); channels];
            let sections = self.aa.map_or(0, |s| s.n);
            self.aa_state = vec![vec![Biquad::new(); sections]; channels];
        }
        for (c, (h, state)) in self.held.iter_mut().zip(&mut self.aa_state).enumerate() {
            let src = got.get(c).map(Vec::as_slice).unwrap_or_default();
            let raw = (0..want).map(|i| src.get(i).copied().filter(|v| v.is_finite()).unwrap_or(0.0));
            match &self.aa {
                Some(aa) => h.extend(raw.map(|x| {
                    let mut y = f64::from(x);
                    for (s, coeffs) in state.iter_mut().zip(aa.as_slice()) {
                        y = s.tick(coeffs, y);
                    }
                    y as f32
                })),
                None => h.extend(raw),
            }
        }
    }

    pub fn rates(&self) -> (u32, u32) {
        (self.from, self.to)
    }

    /// The source frame whose sample lands at (or just before) output frame `out`, and the
    /// remainder of the exact position in units of `1 / to` source frames.
    fn source_index(&self, out: i64) -> (i64, i64) {
        let p = out as i128 * self.from as i128;
        let to = self.to as i128;
        (p.div_euclid(to) as i64, p.rem_euclid(to) as i64)
    }

    /// Output frames `[out, out + n)`, planar. `pull(start, frames)` returns source frames
    /// `[start, start + frames)`, planar (missing samples read as silence). A block that does not
    /// continue the previous one (a seek) starts the stream afresh.
    ///
    /// A block longer than [`MAX_RESAMPLE_BLOCK`] frames returns its first `MAX_RESAMPLE_BLOCK`
    /// frames. The block is resampled in parts whose source span holds at most
    /// [`MAX_RESAMPLE_HELD`] samples across 64 channels, so a pull asks for at most
    /// `MAX_RESAMPLE_HELD / 64` frames.
    pub fn process(&mut self, out: i64, n: usize, mut pull: impl FnMut(i64, usize) -> Vec<Vec<f32>>) -> Vec<Vec<f32>> {
        let n = n.min(MAX_RESAMPLE_BLOCK);
        if n == 0 {
            return vec![Vec::new(); self.held.len().max(1)];
        }
        let ratio = self.from.div_ceil(self.to) as usize + 2;
        let part = (MAX_RESAMPLE_HELD / crate::craft::MAX_CHANNELS / ratio).max(1);
        let mut dst: Vec<Vec<f32>> = Vec::new();
        let mut done = 0;
        while done < n {
            let len = part.min(n - done);
            let got = self.block(out.saturating_add(done as i64), len, &mut pull);
            if dst.is_empty() {
                dst = got.iter().map(|_| Vec::with_capacity(n)).collect();
            }
            for (d, g) in dst.iter_mut().zip(&got) {
                d.extend_from_slice(g);
            }
            done += len;
        }
        dst
    }

    fn block(&mut self, out: i64, n: usize, pull: &mut impl FnMut(i64, usize) -> Vec<Vec<f32>>) -> Vec<Vec<f32>> {
        let out = out.clamp(-MAX_RESAMPLE_POSITION, MAX_RESAMPLE_POSITION);
        let end = out.saturating_add(i64::try_from(n - 1).unwrap_or(i64::MAX)).min(MAX_RESAMPLE_POSITION);
        let (first, first_rem) = self.source_index(out);
        let (last, _) = self.source_index(end);
        // interpolation reads source frames first - 1 ..= last
        if self.next_out != Some(out) || self.held.is_empty() {
            self.held_start = first - 1;
            self.held.clear();
        }
        // A block that needs more than one span pulls several, in order.
        loop {
            let held_end = self.held_start + self.held.first().map_or(0, Vec::len) as i64;
            if last < held_end {
                break;
            }
            let want = ((last + 1 - held_end) as usize).min(MAX_RESAMPLE_SOURCE_SPAN);
            let got = pull(held_end, want);
            self.append(&got, want);
        }
        let mut dst = vec![vec![0.0f32; n]; self.held.len()];
        let to = self.to as i64;
        let (step, rem_step) = ((self.from / self.to) as i64, (self.from % self.to) as i64);
        let (mut s, mut rem) = (first, first_rem);
        // Frames past `end` (the position limit) stay at its position.
        let advancing = (end - out) as usize;
        for i in 0..n {
            let frac = (rem as f64 / to as f64) as f32;
            // held starts at first - 1, so the earlier frame is always held
            let k = usize::try_from(s - self.held_start).unwrap_or(0);
            for (d, h) in dst.iter_mut().zip(&self.held) {
                let a = k.checked_sub(1).and_then(|j| h.get(j)).copied().unwrap_or(0.0);
                let b = h.get(k).copied().unwrap_or(0.0);
                if let Some(x) = d.get_mut(i) {
                    *x = a + (b - a) * frac;
                }
            }
            if i >= advancing {
                continue;
            }
            s = s.wrapping_add(step);
            rem += rem_step;
            if rem >= to {
                rem -= to;
                s = s.wrapping_add(1);
            }
        }
        // keep what the next block can still read: from its first frame - 1 on
        let (next_first, _) = self.source_index(out.saturating_add(n as i64));
        let drop = (next_first - 1 - self.held_start).clamp(0, self.held.first().map_or(0, Vec::len) as i64) as usize;
        for h in &mut self.held {
            h.drain(..drop);
        }
        self.held_start += drop as i64;
        self.next_out = Some(out.saturating_add(n as i64));
        dst
    }
}


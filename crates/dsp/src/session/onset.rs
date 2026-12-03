// Ported from SoundCraft (MIT OR Apache-2.0), crates/dsp/src/offline.rs
//! Onset detection: vibrato-suppressed spectral flux on 24 bands per octave, peaks that stand a
//! fixed amount above the flux within 0.1 s, each placed where its attack starts, with fast
//! releases rejected. `OnsetJob::step` does a bounded number of frames per call.

use super::stretch::Fft;

const MAX_CH: usize = 8;

fn sane_sr(sr: f32) -> f32 {
    if sr.is_finite() && sr >= 1000.0 {
        sr.min(1_536_000.0)
    } else {
        48_000.0
    }
}

#[inline]
fn get(c: &[f32], i: usize) -> f32 {
    match c.get(i) {
        Some(v) if v.is_finite() => *v,
        _ => 0.0,
    }
}

/// Triangular filters 24 to the octave from 30 Hz to 20 kHz over an `n`-point FFT, flattened:
/// `(bin, weight)` pairs and the end index of each band.
fn log_bands(n: usize, sr: f32) -> (Vec<(usize, f32)>, Vec<usize>) {
    let bin_hz = sr / n as f32;
    let top = 20_000.0f32.min(sr * 0.45);
    let mut centres: Vec<usize> = Vec::new();
    let mut f = 30.0f32;
    while f <= top {
        let k = (f / bin_hz).round() as usize;
        if centres.last().map_or(true, |&c| k > c) {
            centres.push(k);
        }
        f *= 2f32.powf(1.0 / 24.0);
    }
    let (mut pairs, mut ends) = (Vec::new(), Vec::new());
    for w in centres.windows(3) {
        let (lo, mid, hi) = (w[0], w[1], w[2]);
        let tri: Vec<(usize, f32)> = (lo..=hi)
            .map(|k| (k, if k <= mid { (k - lo) as f32 / (mid - lo).max(1) as f32 } else { (hi - k) as f32 / (hi - mid).max(1) as f32 }))
            .filter(|(_, v)| *v > 0.0)
            .collect();
        let sum: f32 = tri.iter().map(|(_, v)| v).sum();
        if sum > 0.0 {
            pairs.extend(tri.into_iter().map(|(k, v)| (k, v / sum)));
            ends.push(pairs.len());
        }
    }
    (pairs, ends)
}

/// Where the attack found in the frame starting at `frame` begins, and the edge contrast (log ratio).
fn attack_start(ch: &[&[f32]], frame: usize, n: usize, sr: f32) -> (usize, f64) {
    let (before, after, short) = (((sr * 0.006) as usize).max(1), ((sr * 0.003) as usize).max(1), ((sr * 0.0005) as usize).max(1));
    let (from, to) = (frame.saturating_sub(before), frame + n + n / 2 + after);
    let mut cum = vec![0.0f64; to - from + 1];
    for (j, i) in (from..to).enumerate() {
        let e: f32 = ch
            .iter()
            .map(|x| {
                let d = get(x, i) - if i > 0 { get(x, i - 1) } else { 0.0 };
                d * d
            })
            .sum();
        cum[j + 1] = cum[j] + f64::from(e);
    }
    let at = |i: usize| cum.get(i.saturating_sub(from)).copied().unwrap_or(cum[cum.len() - 1]);
    let mean = |a: usize, b: usize| (at(b) - at(a)) / b.saturating_sub(a).max(1) as f64;
    let contrast = |k: usize| ((mean(k, k + after) + 1e-12) / (mean(k.saturating_sub(before), k) + 1e-12)).ln();
    let k = (frame..frame + n + n / 2).max_by(|&a, &b| contrast(a).total_cmp(&contrast(b))).unwrap_or(frame);
    let level = (mean(k.saturating_sub(before), k) * mean(k, k + after)).sqrt();
    ((k.saturating_sub(after)..=k).find(|&i| mean(i, i + short) > level).unwrap_or(k), contrast(k))
}

/// Resumable onset detection over channels that stay the same between calls.
pub struct OnsetJob {
    sr: f32,
    sens: f32,
    n: usize,
    hop: usize,
    len: usize,
    frames: usize,
    m: usize,
    fft: Fft,
    window: Vec<f32>,
    re: Vec<f32>,
    im: Vec<f32>,
    power: Vec<f32>,
    pairs: Vec<(usize, f32)>,
    ends: Vec<usize>,
    prev: Vec<f32>,
    cur: Vec<f32>,
    flux: Vec<f32>,
    energy: Vec<f32>,
    pub onsets: Vec<usize>,
    done: bool,
}

impl OnsetJob {
    /// `len` frames of audio at `sample_rate`; `sensitivity` 0..1 (higher finds more).
    pub fn new(sample_rate: f32, len: usize, sensitivity: f32) -> Self {
        let sr = sane_sr(sample_rate);
        let sens = if sensitivity.is_finite() { sensitivity.clamp(0.0, 1.0) } else { 0.5 };
        let n = ((sr * 0.012) as usize).clamp(64, 8192).next_power_of_two().min(super::stretch::FFT_MAX);
        let hop = n / 4;
        let frames = if len >= n { (len - n) / hop + 1 } else { 0 };
        let (pairs, ends) = log_bands(n, sr);
        let nb = ends.len();
        Self {
            sr,
            sens,
            n,
            hop,
            len,
            frames,
            m: 0,
            fft: Fft::new(),
            window: (0..n).map(|i| (0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n as f64).cos()) as f32).collect(),
            re: vec![0.0; n],
            im: vec![0.0; n],
            power: vec![0.0; n / 2 + 1],
            pairs,
            ends,
            prev: vec![0.0; nb],
            cur: vec![0.0; nb],
            flux: Vec::with_capacity(frames),
            energy: Vec::with_capacity(frames),
            onsets: Vec::new(),
            done: false,
        }
    }

    pub fn progress(&self) -> f32 {
        if self.done {
            1.0
        } else {
            (0.95 * self.m as f32 / self.frames.max(1) as f32).min(0.95)
        }
    }

    pub fn done(&self) -> bool {
        self.done
    }

    fn frame(&mut self, ch: &[&[f32]]) {
        let (n, m) = (self.n, self.m);
        let nch = ch.len().clamp(1, MAX_CH) as f32;
        self.power.iter_mut().for_each(|p| *p = 0.0);
        for c in ch.iter().take(MAX_CH) {
            for i in 0..n {
                self.re[i] = get(c, m * self.hop + i) * self.window[i];
                self.im[i] = 0.0;
            }
            self.fft.run(&mut self.re, &mut self.im, n, false);
            for k in 0..=n / 2 {
                self.power[k] += (self.re[k] * self.re[k] + self.im[k] * self.im[k]) / nch;
            }
        }
        self.energy.push(self.power.iter().sum());
        let gain = 1.0e4 / (n as f32 / 4.0);
        let mut s = 0;
        for (b, &e) in self.ends.iter().enumerate() {
            let mut acc = 0.0;
            for &(k, w) in &self.pairs[s..e] {
                acc += self.power.get(k).map_or(0.0, |p| p.sqrt()) * w;
            }
            self.cur[b] = (1.0 + gain * acc).log10();
            s = e;
        }
        let nb = self.cur.len();
        let f = if m == 0 {
            0.0
        } else {
            (0..nb)
                .map(|b| {
                    let mx = self.prev[b.saturating_sub(1)..(b + 2).min(nb)].iter().copied().fold(0.0, f32::max);
                    (self.cur[b] - mx).max(0.0)
                })
                .sum()
        };
        self.flux.push(f);
        std::mem::swap(&mut self.prev, &mut self.cur);
    }

    fn pick(&mut self, ch: &[&[f32]]) {
        let (sr, hop, frames) = (self.sr, self.hop, self.frames);
        let frames_of = |secs: f32| ((secs * sr) as usize / hop).max(1);
        let (near, before, after, gap) = (frames_of(0.03), frames_of(0.1), frames_of(0.07), frames_of(0.03));
        let delta = 2.5 * 2f32.powf((0.5 - self.sens) * 4.0);
        let mut last: Option<usize> = None;
        for m in 0..frames {
            let cur = self.flux[m];
            let span = |a: usize, b: usize| &self.flux[m.saturating_sub(a)..(m + b + 1).min(frames)];
            let peak = span(near, near).iter().copied().fold(0.0, f32::max);
            let around = span(before, after);
            let mean = around.iter().sum::<f32>() / around.len().max(1) as f32;
            if cur <= 0.0 || cur < peak || cur < mean + delta || last.map_or(false, |l| m - l < gap) {
                continue;
            }
            let (at, contrast) = attack_start(ch, m * hop, self.n, sr);
            let was = if m > 0 { self.energy[m - 1] } else { 0.0 };
            let grows = self.energy[m..(m + 2).min(frames)].iter().any(|v| *v > was);
            if contrast < std::f64::consts::LN_2 && !grows {
                continue;
            }
            last = Some(m);
            if self.onsets.last().map_or(true, |&p| at > p) {
                self.onsets.push(at.min(self.len.saturating_sub(1)));
            }
        }
    }

    /// Analyses up to `budget_frames` FFT frames; returns progress 0..1 (1 when `onsets` is final).
    pub fn step(&mut self, ch: &[&[f32]], budget_frames: usize) -> f32 {
        if self.done {
            return 1.0;
        }
        let end = (self.m + budget_frames.max(1)).min(self.frames);
        while self.m < end {
            self.frame(ch);
            self.m += 1;
        }
        if self.m >= self.frames {
            if !ch.is_empty() {
                self.pick(ch);
            }
            self.done = true;
            return 1.0;
        }
        self.progress()
    }
}

/// Attack positions (samples, ascending) of planar audio in one call.
pub fn detect_transients(ch: &[&[f32]], sample_rate: f32, sensitivity: f32) -> Vec<usize> {
    let len = ch.iter().map(|c| c.len()).max().unwrap_or(0);
    let mut job = OnsetJob::new(sample_rate, len, sensitivity);
    job.step(ch, usize::MAX);
    job.onsets
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    const SR: f32 = 48_000.0;

    fn at(secs: f32) -> usize {
        (secs * SR) as usize
    }

    fn mix(len: f32, parts: &[(f32, Vec<f32>)]) -> Vec<f32> {
        let mut x = vec![0.0; at(len)];
        for (start, sig) in parts {
            let fade = at(0.03).min(sig.len());
            for (i, v) in sig.iter().enumerate() {
                let left = sig.len() - i;
                let g = if left < fade { 0.5 - 0.5 * (std::f32::consts::PI * left as f32 / fade as f32).cos() } else { 1.0 };
                if let Some(o) = x.get_mut(at(*start) + i) {
                    *o += v * g;
                }
            }
        }
        x
    }

    fn noise(seed: &mut u32) -> f32 {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 17;
        *seed ^= *seed << 5;
        *seed as f32 / u32::MAX as f32 * 2.0 - 1.0
    }

    fn hit(level: f32, decay: f32, seed: &mut u32) -> Vec<f32> {
        let mut prev = 0.0;
        (0..at(decay * 6.0))
            .map(|i| {
                let w = noise(seed);
                let hp = w - prev;
                prev = w;
                level * hp * (-(i as f32) / SR / decay).exp()
            })
            .collect()
    }

    fn note(f: f32, level: f32, secs: f32) -> Vec<f32> {
        (0..at(secs))
            .map(|i| {
                let t = i as f32 / SR;
                let s: f32 = (1..=8).map(|k| (TAU * f * k as f32 * t).sin() * (-t * (0.6 + 0.4 * k as f32)).exp() / k as f32).sum();
                level * s * (t / 0.002).min(1.0)
            })
            .collect()
    }

    fn drums(len: f32) -> (Vec<f32>, Vec<usize>) {
        let mut seed = 7;
        let mut parts = Vec::new();
        let mut onsets = Vec::new();
        let mut t = 0.3;
        while t < len - 0.5 {
            parts.push((t, hit(0.9, 0.04, &mut seed)));
            onsets.push(at(t));
            for k in 1..4 {
                parts.push((t + 0.14 * k as f32, hit(0.09, 0.03, &mut seed)));
                onsets.push(at(t + 0.14 * k as f32));
            }
            t += 0.56;
        }
        (mix(len, &parts), onsets)
    }

    fn near(found: &[usize], onsets: &[usize], tolerance: usize) -> bool {
        found.len() == onsets.len() && found.iter().zip(onsets).all(|(f, o)| f.abs_diff(*o) <= tolerance)
    }

    #[test]
    fn notes_starting_over_a_ringing_note_are_placed_on_their_attacks() {
        let starts = [0.3, 0.72, 1.14, 1.56, 1.98, 2.4];
        let freqs = [196.0, 261.6, 196.0, 329.6, 246.9, 392.0];
        let parts: Vec<(f32, Vec<f32>)> =
            starts.iter().zip(freqs).enumerate().map(|(k, (s, f))| (*s, note(f, 0.2 + 0.1 * (k % 3) as f32, 1.1))).collect();
        let x = mix(4.0, &parts);
        let found = detect_transients(&[&x], SR, 0.5);
        let onsets: Vec<usize> = starts.iter().map(|s| at(*s)).collect();
        assert!(near(&found, &onsets, at(0.003)), "{found:?} vs {onsets:?}");
    }

    #[test]
    fn quieter_hits_between_loud_ones_count() {
        let (x, onsets) = drums(6.0);
        let found = detect_transients(&[&x], SR, 0.5);
        assert!(near(&found, &onsets, at(0.001)), "{found:?} vs {onsets:?}");
    }

    #[test]
    fn a_held_chord_with_vibrato_and_chorus_has_no_transients() {
        let mut ph = [0.0f32; 6];
        let x: Vec<f32> = (0..at(6.0))
            .map(|i| {
                let t = i as f32 / SR;
                let mut s = 0.0;
                for (j, f) in [220.0f32, 277.2, 329.6].iter().enumerate() {
                    for (d, sign) in [(0, 1.0f32), (1, -1.0)] {
                        let p = &mut ph[j * 2 + d];
                        *p += TAU * f * (1.0 + sign * 0.004 * (TAU * (0.3 + 0.07 * j as f32) * t).sin()) / SR;
                        s += (1..=6).map(|k| (*p * k as f32).sin() / k as f32).sum::<f32>();
                    }
                }
                0.04 * s * (t / 0.4).min(1.0) * (1.0 + 0.3 * (TAU * 4.0 * t).sin())
            })
            .collect();
        let found: Vec<usize> = detect_transients(&[&x], SR, 0.5).into_iter().filter(|p| *p > at(0.5)).collect();
        assert!(found.is_empty(), "{found:?}");
    }

    #[test]
    fn transients_do_not_depend_on_where_the_analysed_audio_starts() {
        let (mut x, _) = drums(8.0);
        let from = at(3.3);
        x.iter_mut().skip(from - at(0.4)).for_each(|v| *v *= 0.05);
        let whole = detect_transients(&[&x], SR, 0.5);
        let part: Vec<usize> = detect_transients(&[&x[from..]], SR, 0.5).into_iter().map(|p| p + from).collect();
        let settled = |v: &[usize]| v.iter().copied().filter(|p| *p > from + at(0.25)).collect::<Vec<_>>();
        assert!(!settled(&whole).is_empty());
        assert_eq!(settled(&whole), settled(&part), "{whole:?} vs {part:?}");
    }

    #[test]
    fn a_fast_release_is_not_a_transient() {
        let starts: Vec<f32> = (0..8).map(|k| 0.3 + k as f32 * 0.5).collect();
        let note: Vec<f32> = (0..at(0.4))
            .map(|i| {
                let t = i as f32 / SR;
                let level = if t < 0.15 { (t / 0.01).min(1.0) } else { 0.001f32.powf((t - 0.15) / 0.04) };
                let saw: f32 = (1..=20).map(|k| (TAU * 659.0 * k as f32 * t).sin() / k as f32).sum();
                0.2 * level * saw
            })
            .collect();
        let parts: Vec<(f32, Vec<f32>)> = starts.iter().map(|s| (*s, note.clone())).collect();
        let x = mix(4.5, &parts);
        let found = detect_transients(&[&x], SR, 0.5);
        let onsets: Vec<usize> = starts.iter().map(|s| at(*s)).collect();
        assert!(near(&found, &onsets, at(0.002)), "{found:?} vs {onsets:?}");
    }

    #[test]
    fn channels_that_cancel_when_mixed_still_show_their_transients() {
        let (left, onsets) = drums(4.0);
        let right: Vec<f32> = left.iter().map(|v| -v).collect();
        let found = detect_transients(&[&left, &right], SR, 0.5);
        assert!(near(&found, &onsets, at(0.001)), "{found:?} vs {onsets:?}");
    }

    #[test]
    fn stepped_job_matches_single_call() {
        let (x, _) = drums(3.0);
        let whole = detect_transients(&[&x], SR, 0.5);
        let mut job = OnsetJob::new(SR, x.len(), 0.5);
        let mut calls = 0;
        while job.step(&[&x], 37) < 1.0 {
            calls += 1;
        }
        assert!(calls > 5);
        assert_eq!(job.onsets, whole);
    }

    #[test]
    fn decaying_tones_found_near_onsets() {
        let mut x = vec![0.0f32; 48_000 * 2];
        let onsets = [9_600usize, 33_600, 60_000, 81_000];
        for &o in &onsets {
            for i in 0..15000 {
                x[o + i] += 0.8 * (-(i as f32) / 1500.0).exp() * (TAU * 180.0 * i as f32 / SR).sin();
            }
        }
        let t = detect_transients(&[&x], SR, 0.5);
        assert_eq!(t.len(), onsets.len(), "{t:?}");
        for (a, b) in t.iter().zip(onsets) {
            assert!(a.abs_diff(b) < 480, "{a} vs {b}");
        }
    }

    fn warp_transients(x: &[f32]) -> Vec<usize> {
        use super::super::pool::Sample;
        use super::super::warp_analysis::Analyzer;
        let s = Sample { ch: [x.to_vec(), Vec::new()], stereo: false, rate: SR };
        let mut a = Analyzer::new(0, &s, 4);
        while a.step(&s) < 1.0 {}
        a.result.map(|r| r.transients.iter().map(|t| *t as usize).collect()).unwrap_or_default()
    }

    #[test]
    fn compared_with_warp_analysis_on_synthetic_material() {
        let (x, truth) = drums(6.0);
        let ours = detect_transients(&[&x], SR, 0.5);
        let theirs = warp_transients(&x);
        let hits = |v: &[usize], tol: usize| truth.iter().filter(|o| v.iter().any(|f| f.abs_diff(**o) <= tol)).count();
        assert_eq!(hits(&ours, at(0.001)), truth.len());
        assert!(hits(&ours, at(0.01)) >= hits(&theirs, at(0.01)), "ours {ours:?} warp {theirs:?}");
        let parts: Vec<(f32, Vec<f32>)> = [0.3f32, 0.9, 1.5, 2.1].iter().map(|s| (*s, note(110.0, 0.4, 0.5))).collect();
        let tones = mix(3.0, &parts);
        let truth: Vec<usize> = [0.3f32, 0.9, 1.5, 2.1].iter().map(|s| at(*s)).collect();
        let ours = detect_transients(&[&tones], SR, 0.5);
        let theirs = warp_transients(&tones);
        let matched = |v: &[usize]| truth.iter().filter(|o| v.iter().any(|f| f.abs_diff(**o) <= at(0.01))).count();
        assert_eq!(matched(&ours), truth.len(), "{ours:?}");
        assert!(matched(&ours) >= matched(&theirs), "ours {ours:?} warp {theirs:?}");
    }

    #[test]
    fn empty_and_short_input() {
        assert!(detect_transients(&[], SR, 0.5).is_empty());
        assert!(detect_transients(&[&[0.0; 100]], f32::NAN, f32::NAN).is_empty());
        assert!(detect_transients(&[&vec![0.0; 48_000]], SR, 0.5).is_empty());
    }
}

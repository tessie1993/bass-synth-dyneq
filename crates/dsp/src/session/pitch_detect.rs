// Ported from SoundCraft (MIT OR Apache-2.0), crates/dsp/src/pitch_detect.rs
//! Monophonic pitch tracking (YIN, de Cheveigné & Kawahara 2002) and note segmentation.
//! Scratch buffers are allocated once in `PitchTracker::new`; `MelodyJob::step` analyses a
//! bounded number of frames per call.

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DetectedNote {
    pub start: usize,
    pub end: usize,
    pub pitch: u8,
    pub velocity: u8,
}

pub const YIN_THRESHOLD: f32 = 0.15;
pub const MIN_HZ: f32 = 50.0;
pub const MAX_HZ: f32 = 1600.0;
pub const RMS_GATE: f32 = 0.01;
pub const MIN_FRAMES: usize = 3;

/// Fundamental frequency of one frame using caller-provided scratch (`d.len()` and `cmnd.len()`
/// at least `frame.len() / 2 + 1`), or None when unvoiced.
pub fn yin_with(frame: &[f32], sample_rate: f32, min_hz: f32, max_hz: f32, threshold: f32, d: &mut [f32], cmnd: &mut [f32]) -> Option<f32> {
    if !(sample_rate.is_finite() && sample_rate > 0.0) || frame.len() < 64 {
        return None;
    }
    let max_tau = ((sample_rate / min_hz.max(20.0)) as usize).min(frame.len() / 2).min(d.len().saturating_sub(1)).min(cmnd.len().saturating_sub(1));
    let min_tau = ((sample_rate / max_hz.max(min_hz + 1.0)) as usize).max(2);
    if max_tau <= min_tau.saturating_add(2) {
        return None;
    }
    let w = frame.len() - max_tau;
    d[0] = 0.0;
    for tau in 1..=max_tau {
        let mut sum = 0.0f32;
        for j in 0..w {
            let diff = frame[j] - frame[j + tau];
            sum += diff * diff;
        }
        d[tau] = sum;
    }
    cmnd[0] = 1.0;
    let mut running = 0.0f32;
    for tau in 1..=max_tau {
        let v = d[tau];
        running += v;
        cmnd[tau] = if running > 0.0 { v * tau as f32 / running } else { 1.0 };
    }
    let mut tau = min_tau;
    while tau < max_tau {
        if cmnd[tau] < threshold {
            while tau + 1 < max_tau && cmnd[tau + 1] < cmnd[tau] {
                tau += 1;
            }
            let (a, b, c) = (cmnd[tau - 1], cmnd[tau], cmnd[tau + 1]);
            let denom = a - 2.0 * b + c;
            let shift = if denom.abs() > 1e-9 { 0.5 * (a - c) / denom } else { 0.0 };
            let t = tau as f32 + shift.clamp(-1.0, 1.0);
            return (t > 0.0).then_some(sample_rate / t);
        }
        tau += 1;
    }
    None
}

/// Fundamental frequency of one frame, or None when unvoiced. `threshold` about 0.1 to 0.2.
pub fn yin(frame: &[f32], sample_rate: f32, min_hz: f32, max_hz: f32, threshold: f32) -> Option<f32> {
    let n = frame.len() / 2 + 1;
    let (mut d, mut c) = (vec![0.0f32; n], vec![1.0f32; n]);
    yin_with(frame, sample_rate, min_hz, max_hz, threshold, &mut d, &mut c)
}

pub fn hz_to_midi(hz: f32) -> f32 {
    69.0 + 12.0 * (hz / 440.0).log2()
}

/// Per-frame YIN with preallocated scratch.
pub struct PitchTracker {
    pub sample_rate: f32,
    pub win: usize,
    pub hop: usize,
    pub min_hz: f32,
    pub max_hz: f32,
    pub threshold: f32,
    pub gate: f32,
    d: Vec<f32>,
    cmnd: Vec<f32>,
}

impl PitchTracker {
    /// 46 ms window, hop a quarter of it.
    pub fn new(sample_rate: f32) -> Self {
        let sr = if sample_rate.is_finite() && sample_rate > 0.0 { sample_rate } else { 48_000.0 };
        let win = ((sr * 0.046) as usize).clamp(256, 8192);
        Self::with_window(sr, win, win / 4)
    }

    pub fn with_window(sample_rate: f32, win: usize, hop: usize) -> Self {
        let sr = if sample_rate.is_finite() && sample_rate > 0.0 { sample_rate } else { 48_000.0 };
        let win = win.clamp(64, 1 << 16);
        let n = win / 2 + 1;
        Self { sample_rate: sr, win, hop: hop.max(1), min_hz: MIN_HZ, max_hz: MAX_HZ, threshold: YIN_THRESHOLD, gate: RMS_GATE, d: vec![0.0; n], cmnd: vec![1.0; n] }
    }

    /// (frequency Hz when voiced, frame RMS) for `frame` (length `win`).
    pub fn analyse(&mut self, frame: &[f32]) -> (Option<f32>, f32) {
        let n = frame.len().max(1);
        let rms = (frame.iter().map(|x| x * x).sum::<f32>() / n as f32).sqrt();
        if !(rms > self.gate) {
            return (None, if rms.is_finite() { rms } else { 0.0 });
        }
        (yin_with(frame, self.sample_rate, self.min_hz, self.max_hz, self.threshold, &mut self.d, &mut self.cmnd), rms)
    }

    /// Rounded MIDI note of `frame`, and its RMS.
    pub fn note(&mut self, frame: &[f32]) -> (Option<u8>, f32) {
        let (f, rms) = self.analyse(frame);
        (f.map(|f| hz_to_midi(f).round().clamp(0.0, 127.0) as u8), rms)
    }
}

/// Runs of the same semitone at least `min_frames` frames long become notes.
#[derive(Debug, Clone, Copy)]
pub struct NoteSegmenter {
    pub min_frames: usize,
    run: Option<(usize, u8, usize, f32)>,
}

impl NoteSegmenter {
    pub fn new(min_frames: usize) -> Self {
        Self { min_frames: min_frames.max(1), run: None }
    }

    fn close(&mut self, end: usize) -> Option<DetectedNote> {
        let (start, pitch, frames, peak) = self.run.take()?;
        (frames >= self.min_frames).then(|| {
            let velocity = (40.0 + 87.0 * (peak / 0.5).min(1.0)) as u8;
            DetectedNote { start, end, pitch, velocity: velocity.clamp(1, 127) }
        })
    }

    /// Feed one frame starting at sample `pos`; returns a note when a run ends here.
    pub fn push(&mut self, pos: usize, pitch: Option<u8>, rms: f32) -> Option<DetectedNote> {
        match (self.run.as_mut(), pitch) {
            (Some(r), Some(p)) if r.1 == p => {
                r.2 += 1;
                r.3 = r.3.max(rms);
                None
            }
            _ => {
                let out = self.close(pos);
                if let Some(p) = pitch {
                    self.run = Some((pos, p, 1, rms));
                }
                out
            }
        }
    }

    /// Ends the open run at sample `end`.
    pub fn finish(&mut self, end: usize) -> Option<DetectedNote> {
        self.close(end)
    }
}

/// Mono audio to notes in one call.
pub fn audio_to_notes(audio: &[f32], sample_rate: f32) -> Vec<DetectedNote> {
    let mut job = MelodyJob::new(sample_rate, audio.len());
    while job.step(audio, usize::MAX) < 1.0 {}
    job.notes
}

/// Resumable melody analysis over `audio` (the same slice on every call).
pub struct MelodyJob {
    pub tracker: PitchTracker,
    pub seg: NoteSegmenter,
    pub notes: Vec<DetectedNote>,
    pos: usize,
    len: usize,
    done: bool,
}

impl MelodyJob {
    pub fn new(sample_rate: f32, len: usize) -> Self {
        Self::with_tracker(PitchTracker::new(sample_rate), len)
    }

    pub fn with_tracker(tracker: PitchTracker, len: usize) -> Self {
        Self { tracker, seg: NoteSegmenter::new(MIN_FRAMES), notes: Vec::new(), pos: 0, len, done: false }
    }

    pub fn progress(&self) -> f32 {
        if self.done || self.len == 0 {
            1.0
        } else {
            (self.pos as f32 / self.len as f32).min(0.999)
        }
    }

    /// Analyses frames covering at most `budget` input samples (at least one frame); returns progress 0..1.
    pub fn step(&mut self, audio: &[f32], budget: usize) -> f32 {
        if self.done {
            return 1.0;
        }
        let len = self.len.min(audio.len());
        let (win, hop) = (self.tracker.win, self.tracker.hop);
        let mut used = 0usize;
        while self.pos + win <= len && self.notes.len() < 1_000_000 {
            if used > 0 && used >= budget {
                return self.progress();
            }
            let (p, rms) = self.tracker.note(&audio[self.pos..self.pos + win]);
            if let Some(n) = self.seg.push(self.pos, p, rms) {
                self.notes.push(n);
            }
            self.pos += hop;
            used = used.saturating_add(hop);
        }
        if let Some(n) = self.seg.finish(len) {
            self.notes.push(n);
        }
        self.done = true;
        1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(f: f32, secs: f32, sr: f32) -> Vec<f32> {
        (0..(secs * sr) as usize).map(|i| (i as f32 * f * std::f32::consts::TAU / sr).sin() * 0.5).collect()
    }

    #[test]
    fn yin_finds_a440() {
        let t = tone(440.0, 0.1, 48_000.0);
        let f = yin(&t[..2048], 48_000.0, 50.0, 1600.0, 0.15).unwrap();
        assert!((f - 440.0).abs() < 2.0, "{f}");
    }

    #[test]
    fn yin_finds_bass_e1() {
        let t = tone(41.2, 0.3, 48_000.0);
        let mut tr = PitchTracker::with_window(48_000.0, 4096, 1024);
        tr.min_hz = 30.0;
        let f = tr.analyse(&t[..4096]).0.unwrap();
        assert!((f - 41.2).abs() < 0.5, "{f}");
    }

    #[test]
    fn melody_to_notes() {
        let sr = 48_000.0;
        let mut a = tone(261.63, 0.4, sr);
        a.extend(vec![0.0; 4800]);
        a.extend(tone(392.0, 0.4, sr));
        let n = audio_to_notes(&a, sr);
        let pitches: Vec<u8> = n.iter().map(|x| x.pitch).collect();
        assert_eq!(pitches, vec![60, 67], "{n:?}");
        assert!(n[0].end <= n[1].start);
        assert!(n[1].end <= a.len());
    }

    #[test]
    fn stepped_job_matches_single_call() {
        let sr = 44_100.0;
        let mut a = tone(220.0, 0.3, sr);
        a.extend(tone(330.0, 0.3, sr));
        a.extend(tone(247.0, 0.3, sr));
        let whole = audio_to_notes(&a, sr);
        let mut job = MelodyJob::new(sr, a.len());
        let mut calls = 0;
        while job.step(&a, 1000) < 1.0 {
            calls += 1;
        }
        assert!(calls > 10);
        assert_eq!(job.notes, whole);
        assert_eq!(whole.iter().map(|n| n.pitch).collect::<Vec<_>>(), vec![57, 64, 59]);
    }

    #[test]
    fn louder_note_gets_higher_velocity() {
        let sr = 48_000.0;
        let mut a: Vec<f32> = tone(220.0, 0.3, sr).iter().map(|x| x * 0.2).collect();
        a.extend(vec![0.0; 4800]);
        a.extend(tone(220.0, 0.3, sr));
        let n = audio_to_notes(&a, sr);
        assert_eq!(n.len(), 2, "{n:?}");
        assert!(n[1].velocity > n[0].velocity);
    }

    #[test]
    fn silence_and_garbage() {
        assert!(audio_to_notes(&vec![0.0; 48_000], 48_000.0).is_empty());
        assert!(audio_to_notes(&[], f32::NAN).is_empty());
        assert!(yin(&[0.0; 10], 48_000.0, 50.0, 1600.0, 0.15).is_none());
        let mut tr = PitchTracker::new(48_000.0);
        assert_eq!(tr.analyse(&vec![f32::NAN; tr.win]).0, None);
    }

    #[test]
    fn huge_finite_rate_is_unvoiced() {
        assert!(yin(&[0.0; 64], 1.0e30, 50.0, 1600.0, 0.15).is_none());
        assert!(yin(&[0.5; 8192], f32::MAX, 50.0, 1600.0, 0.15).is_none());
    }

    #[test]
    fn audio_to_notes_survives_huge_finite_rate() {
        assert!(audio_to_notes(&[0.5; 8192], 1.0e30).is_empty());
    }
}

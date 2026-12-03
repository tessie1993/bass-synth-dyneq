//! Audio to MIDI: drums (onsets classified by band energy), melody (monophonic pitch tracking)
//! and harmony (named chords from pitch-class energy) from a pool sample, analysed in chunks with
//! a work budget. Times follow the audio clip's warp markers when it is warped.

use super::chords;
use super::clips::{clip_name, MidiClip, Note, WarpMarker};
use super::onset::OnsetJob;
use super::pitch_detect::MelodyJob;
use super::pool::Sample;
use super::{ClipRef, InstKind, Session, PPQN};
use crate::math::fft_in_place;

pub const DRUMS: u8 = 0;
pub const MELODY: u8 = 1;
pub const HARMONY: u8 = 2;

pub const IDLE: u8 = 0;
pub const RUNNING: u8 = 1;
pub const DONE: u8 = 2;
pub const FAILED: u8 = 3;

pub const KICK: u8 = 36;
pub const SNARE: u8 = 38;
pub const HAT: u8 = 42;

const CLASS_N: usize = 1024;
const HARM_N: usize = 4096;
const HARM_HOP: usize = 1024;
const ONSET_SENS: f32 = 0.5;
/// Source frames to copy per budget unit while the region is read.
const COPY_PER_STEP: usize = 1 << 18;

#[inline]
fn mono(s: &Sample, i: usize) -> f32 {
    if i >= s.frames() {
        return 0.0;
    }
    if s.stereo && s.ch[1].len() > i {
        0.5 * (s.ch[0][i] + s.ch[1][i])
    } else {
        s.ch[0][i]
    }
}

fn hann(n: usize) -> Vec<f32> {
    (0..n).map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / n as f32).cos()).collect()
}

/// Magnitude spectrum (n/2 bins) of `x` (length n) under `win`.
fn spectrum(x: &[f32], win: &[f32], re: &mut Vec<f32>, im: &mut Vec<f32>) -> Vec<f32> {
    let n = x.len();
    re.clear();
    re.extend(x.iter().zip(win).map(|(a, w)| a * w));
    im.clear();
    im.resize(n, 0.0);
    fft_in_place(re, im, false);
    (0..n / 2).map(|k| (re[k] * re[k] + im[k] * im[k]).sqrt()).collect()
}

fn window_at(buf: &[f32], at: usize, n: usize) -> Vec<f32> {
    (0..n).map(|i| buf.get(at + i).copied().unwrap_or(0.0)).collect()
}

/// Beat at source frame `x` through warp markers (linear, extended past the ends).
pub fn marker_beat(m: &[WarpMarker], x: f64) -> f64 {
    let k = m.partition_point(|w| w.sample <= x);
    let i = k.clamp(1, m.len() - 1) - 1;
    let (a, c) = (m[i], m[i + 1]);
    if (c.sample - a.sample).abs() < 1e-9 {
        return a.beat;
    }
    a.beat + (x - a.sample) * (c.beat - a.beat) / (c.sample - a.sample)
}

/// Maps frames of a region (from its first frame) to ticks.
#[derive(Clone, Debug)]
pub struct TimeMap {
    pub f0: usize,
    pub rate: f32,
    pub bpm: f64,
    /// Warp markers in source frames, used when there are at least two.
    pub markers: Vec<WarpMarker>,
}

impl TimeMap {
    pub fn ticks(&self, rel: usize) -> f64 {
        if self.markers.len() >= 2 {
            let x = (self.f0 + rel) as f64;
            (marker_beat(&self.markers, x) - marker_beat(&self.markers, self.f0 as f64)) * PPQN
        } else {
            rel as f64 / self.rate as f64 * self.bpm / 60.0 * PPQN
        }
    }
}

/// Per hop of the harmony analysis: chroma, bass pitch (-1 none), level.
#[derive(Clone, Copy, Debug, Default)]
struct HarmFrame {
    chroma: [f32; 12],
    bass: i32,
    rms: f32,
}

enum Stage {
    Drums(Box<OnsetJob>),
    Melody(Box<MelodyJob>),
    Harmony,
}

/// A running analysis.
pub struct Job {
    sample: i32,
    mode: u8,
    f0: usize,
    f1: usize,
    rate: f32,
    map: TimeMap,
    /// Mono signal of the region read so far.
    buf: Vec<f32>,
    stage: Option<Stage>,
    hop_at: usize,
    harm: Vec<HarmFrame>,
    done: bool,
}

impl Job {
    pub fn new(s: &Sample, sample: i32, mode: u8, f0: usize, f1: usize, map: TimeMap) -> Self {
        Self { sample, mode, f0, f1, rate: s.rate.max(1.0), map, buf: Vec::with_capacity(f1 - f0), stage: None, hop_at: 0, harm: Vec::new(), done: false }
    }

    fn total(&self) -> usize {
        self.f1 - self.f0
    }

    pub fn progress(&self) -> f32 {
        if self.done {
            return 1.0;
        }
        let read = self.buf.len() as f32 / self.total().max(1) as f32;
        let ana = match &self.stage {
            Some(Stage::Drums(j)) => j.progress(),
            Some(Stage::Melody(j)) => j.progress(),
            Some(Stage::Harmony) => (self.hop_at as f32 / self.buf.len().max(1) as f32).min(1.0),
            None => 0.0,
        };
        (0.1 * read + 0.9 * ana).min(0.999)
    }

    pub fn finished(&self) -> bool {
        self.done
    }

    /// Reads the region, then analyses about `budget` frames per call.
    pub fn step(&mut self, s: &Sample, budget: usize) {
        if self.done {
            return;
        }
        if self.buf.len() < self.total() {
            let end = (self.buf.len() + COPY_PER_STEP.max(budget)).min(self.total());
            for i in self.buf.len()..end {
                self.buf.push(mono(s, self.f0 + i));
            }
            if self.buf.len() < self.total() {
                return;
            }
        }
        if self.stage.is_none() {
            let len = self.buf.len();
            self.stage = Some(match self.mode {
                DRUMS => Stage::Drums(Box::new(OnsetJob::new(self.rate, len, ONSET_SENS))),
                MELODY => Stage::Melody(Box::new(MelodyJob::new(self.rate, len))),
                _ => Stage::Harmony,
            });
        }
        let budget = budget.max(1);
        if matches!(self.stage, Some(Stage::Harmony)) {
            self.done = self.hops_harm(budget);
            return;
        }
        let buf = &self.buf;
        self.done = match self.stage.as_mut() {
            Some(Stage::Drums(j)) => {
                let ch: [&[f32]; 1] = [buf];
                j.step(&ch, (budget / 128).max(1)) >= 1.0
            }
            Some(Stage::Melody(j)) => j.step(buf, budget) >= 1.0,
            _ => false,
        };
    }

    /// Harmony hops covering about `budget` frames; true when every hop is done.
    fn hops_harm(&mut self, budget: usize) -> bool {
        let bin_hz = self.rate / HARM_N as f32;
        let win = hann(HARM_N);
        let (mut re, mut im) = (Vec::with_capacity(HARM_N), Vec::with_capacity(HARM_N));
        let mut used = 0usize;
        while self.hop_at < self.buf.len() {
            if used >= budget {
                return false;
            }
            let x = window_at(&self.buf, self.hop_at, HARM_N);
            let rms = (x.iter().map(|v| v * v).sum::<f32>() / HARM_N as f32).sqrt();
            let mag = spectrum(&x, &win, &mut re, &mut im);
            let mut f = HarmFrame { bass: -1, rms, ..Default::default() };
            let (mut bmax, mut bk) = (0.0f32, 0usize);
            for (k, &m) in mag.iter().enumerate().skip(1) {
                let hz = k as f32 * bin_hz;
                if hz > 2000.0 {
                    break;
                }
                if hz < 55.0 {
                    continue;
                }
                let midi = 69.0 + 12.0 * (hz / 440.0).log2();
                let pc = (midi.round() as i32).rem_euclid(12) as usize;
                f.chroma[pc] += m;
                if hz <= 260.0 && m > bmax {
                    bmax = m;
                    bk = k;
                }
            }
            let cmax = f.chroma.iter().fold(0.0f32, |a, &b| a.max(b));
            if cmax > 0.0 {
                for c in f.chroma.iter_mut() {
                    *c /= cmax;
                }
            }
            if bk > 0 && bmax > 0.0 && rms > 1e-3 {
                f.bass = (69.0 + 12.0 * (bk as f32 * bin_hz / 440.0).log2()).round() as i32;
            }
            self.harm.push(f);
            self.hop_at += HARM_HOP;
            used += HARM_HOP;
        }
        true
    }

    /// Notes of the finished analysis (clip-local ticks) and chord names with their start ticks.
    pub fn result(&self) -> (Vec<Note>, Vec<(f64, String)>) {
        match &self.stage {
            Some(Stage::Drums(j)) => (self.drum_notes(&j.onsets), Vec::new()),
            Some(Stage::Melody(j)) => (self.mel_notes(j), Vec::new()),
            Some(Stage::Harmony) => self.harm_notes(),
            None => (Vec::new(), Vec::new()),
        }
    }

    fn drum_notes(&self, onsets: &[usize]) -> Vec<Note> {
        let win = hann(CLASS_N);
        let (mut re, mut im) = (Vec::with_capacity(CLASS_N), Vec::with_capacity(CLASS_N));
        let bin_hz = self.rate / CLASS_N as f32;
        let span = (0.03 * self.rate) as usize;
        let lv: Vec<f32> = onsets.iter().map(|&o| self.buf.iter().skip(o).take(span.max(1)).fold(0.0f32, |m, v| m.max(v.abs()))).collect();
        let top = lv.iter().fold(1e-9f32, |m, &v| m.max(v));
        let len = PPQN / 4.0;
        onsets
            .iter()
            .zip(&lv)
            .map(|(&o, &l)| {
                let mag = spectrum(&window_at(&self.buf, o, CLASS_N), &win, &mut re, &mut im);
                let (mut lo, mut mi, mut hi) = (0.0f32, 0.0f32, 0.0f32);
                for (k, &m) in mag.iter().enumerate() {
                    let hz = k as f32 * bin_hz;
                    let e = m * m;
                    if hz < 150.0 {
                        lo += e;
                    } else if hz < 4000.0 {
                        mi += e;
                    } else {
                        hi += e;
                    }
                }
                let vel = (0.25 + 0.75 * (l / top).sqrt()).clamp(0.05, 1.0);
                Note::new(self.map.ticks(o).max(0.0), len, classify(lo, mi, hi), vel)
            })
            .collect()
    }

    fn mel_notes(&self, j: &MelodyJob) -> Vec<Note> {
        j.notes
            .iter()
            .map(|d| {
                let t0 = self.map.ticks(d.start).max(0.0);
                let t1 = self.map.ticks(d.end.max(d.start + 1));
                Note::new(t0, (t1 - t0).max(1.0), d.pitch.min(127), (d.velocity as f32 / 127.0).clamp(0.05, 1.0))
            })
            .collect()
    }

    fn harm_notes(&self) -> (Vec<Note>, Vec<(f64, String)>) {
        let n = self.harm.len();
        let top = self.harm.iter().fold(1e-9f32, |m, f| m.max(f.rms));
        let mut out = Vec::new();
        let mut names = Vec::new();
        let mut i = 0;
        while i < n {
            if self.harm[i].rms < top * 0.05 {
                i += 1;
                continue;
            }
            let start = i;
            let mut sum = self.harm[i].chroma;
            let mut basses = vec![self.harm[i].bass];
            let mut lvl = self.harm[i].rms;
            i += 1;
            while i < n && self.harm[i].rms >= top * 0.05 {
                let k = (i - start) as f32;
                let mean: Vec<f32> = sum.iter().map(|v| v / k).collect();
                if cos_dist(&mean, &self.harm[i].chroma) > 0.25 && i - start >= 4 {
                    break;
                }
                for (a, b) in sum.iter_mut().zip(self.harm[i].chroma) {
                    *a += b;
                }
                basses.push(self.harm[i].bass);
                lvl = lvl.max(self.harm[i].rms);
                i += 1;
            }
            if i - start < 2 {
                continue;
            }
            let t0 = self.map.ticks(start * HARM_HOP).max(0.0);
            let t1 = self.map.ticks(i * HARM_HOP);
            let len = (t1 - t0).max(1.0);
            let vel = (0.3 + 0.6 * (lvl / top).sqrt()).clamp(0.05, 1.0);
            let smax = sum.iter().fold(0.0f32, |a, &b| a.max(b));
            let mut w = [0.0f64; 12];
            for (k, &v) in sum.iter().enumerate() {
                if smax > 0.0 && v >= smax * 0.35 {
                    w[k] = v as f64;
                }
            }
            basses.retain(|&b| b >= 0);
            basses.sort_unstable();
            let bass_pitch = basses.get(basses.len() / 2).copied();
            let bass_pc = bass_pitch.map_or_else(|| (0..12).find(|&k| w[k] > 0.0).unwrap_or(0), |b| b.rem_euclid(12) as usize);
            match chords::chord_of(&w, bass_pc) {
                Some((root, kind, bass)) => {
                    for &iv in chords::CHORDS[kind].1 {
                        out.push(Note::new(t0, len, (60 + root + iv) as u8, vel));
                    }
                    out.push(Note::new(t0, len, (36 + bass) as u8, vel));
                    if let Some(name) = chords::chord_name(&w, bass_pc) {
                        names.push((t0, name));
                    }
                }
                None => {
                    for pc in chord_classes(&sum) {
                        out.push(Note::new(t0, len, (60 + pc) as u8, vel));
                    }
                }
            }
        }
        (out, names)
    }
}

/// Drum pitch from band energies: low -> kick, high -> hat, else snare.
pub fn classify(low: f32, mid: f32, high: f32) -> u8 {
    let tot = (low + mid + high).max(1e-12);
    if low / tot > 0.45 {
        KICK
    } else if high / tot > 0.3 && low / tot < 0.2 {
        HAT
    } else {
        SNARE
    }
}

fn cos_dist(a: &[f32], b: &[f32; 12]) -> f32 {
    let (mut d, mut na, mut nb) = (0.0, 0.0, 0.0);
    for i in 0..12 {
        d += a[i] * b[i];
        na += a[i] * a[i];
        nb += b[i] * b[i];
    }
    if na <= 0.0 || nb <= 0.0 {
        return 1.0;
    }
    1.0 - d / (na.sqrt() * nb.sqrt())
}

/// The 3..4 strongest pitch classes of a chroma sum (the 4th only within 60% of the strongest).
pub fn chord_classes(chroma: &[f32; 12]) -> Vec<i32> {
    let mut idx: Vec<usize> = (0..12).collect();
    idx.sort_by(|&a, &b| chroma[b].total_cmp(&chroma[a]));
    let top = chroma[idx[0]];
    if top <= 0.0 {
        return Vec::new();
    }
    let mut out: Vec<i32> = Vec::with_capacity(4);
    for (k, &i) in idx.iter().take(4).enumerate() {
        if chroma[i] > 0.0 && (k < 3 || chroma[i] >= top * 0.6) {
            out.push(i as i32);
        }
    }
    out.sort_unstable();
    out
}

/// Onsets of a sample region: (frame from the region start, peak level over the next 30 ms).
pub fn onsets(s: &Sample, f0: usize, f1: usize) -> Vec<(usize, f32)> {
    if f1 <= f0 {
        return Vec::new();
    }
    let buf: Vec<f32> = (f0..f1).map(|i| mono(s, i)).collect();
    let ch: [&[f32]; 1] = [&buf];
    let span = ((0.03 * s.rate) as usize).max(1);
    super::onset::detect_transients(&ch, s.rate.max(1.0), ONSET_SENS)
        .into_iter()
        .map(|o| (o, buf.iter().skip(o).take(span).fold(0.0f32, |m, v| m.max(v.abs()))))
        .collect()
}

/// Audio to MIDI job state of the song.
#[derive(Default)]
pub struct A2m {
    job: Option<Box<Job>>,
    pub result: Vec<Note>,
    /// Chord names of a HARMONY result with their start ticks.
    pub names: Vec<(f64, String)>,
    pub state: u8,
    pub progress: f32,
    pub mode: u8,
    pub length: f64,
    /// Position of the audio clip the job came from (default placement start).
    pub at: Option<f64>,
}

impl A2m {
    pub fn cancel(&mut self) {
        self.job = None;
        self.result.clear();
        self.names.clear();
        self.state = IDLE;
        self.progress = 0.0;
        self.at = None;
    }
}

impl Session {
    fn a2m_begin(&mut self, sample: i32, mode: u8, f0: f64, f1: f64, bpm: f64, markers: Vec<WarpMarker>) -> bool {
        self.e4.a2m.cancel();
        if mode > HARMONY {
            return false;
        }
        let Some(s) = self.pool.get(sample) else { return false };
        let n = s.frames();
        let a = if f0.is_finite() { (f0.max(0.0) as usize).min(n) } else { 0 };
        let b = if f1.is_finite() && f1 > f0 { (f1 as usize).min(n) } else { n };
        if b <= a {
            return false;
        }
        let bpm = if bpm > 0.0 && bpm.is_finite() { bpm } else if self.bpm > 0.0 { self.bpm } else { 120.0 };
        let map = TimeMap { f0: a, rate: s.rate.max(1.0), bpm, markers };
        let job = Job::new(s, sample, mode, a, b, map);
        let st = &mut self.e4.a2m;
        st.job = Some(Box::new(job));
        st.state = RUNNING;
        st.mode = mode;
        true
    }

    /// Starts an analysis of pool sample `sample`, frames [f0, f1) (whole when f1 <= f0).
    pub fn a2m_start(&mut self, sample: i32, mode: u8, f0: f64, f1: f64, bpm: f64) -> bool {
        self.a2m_begin(sample, mode, f0, f1, bpm, Vec::new())
    }

    /// Starts an analysis of an audio clip's region (timed by its warp markers when warped); its
    /// first placement gives the default position.
    pub fn a2m_start_clip(&mut self, clip: usize, mode: u8) -> bool {
        let Some(Some(c)) = self.audio_clips.get(clip) else { return false };
        let (sample, f0) = (c.sample, c.start.max(0.0));
        let f1 = if c.length > 0.0 { f0 + c.length } else { f64::NAN };
        let markers = if c.warp && c.markers.len() >= 2 { c.markers.clone() } else { Vec::new() };
        let at = self.tracks.iter().flat_map(|t| t.placements.iter()).find(|p| p.clip == ClipRef::Audio(clip as u32)).map(|p| p.start);
        if !self.a2m_begin(sample, mode, f0, f1, 0.0, markers) {
            return false;
        }
        self.e4.a2m.at = at;
        true
    }

    /// Analyses about `budget` frames; returns progress 0..1, or -1 without a job / on failure.
    pub fn a2m_step(&mut self, budget: usize) -> f32 {
        let st = &mut self.e4.a2m;
        match st.state {
            DONE => return 1.0,
            RUNNING => {}
            _ => return -1.0,
        }
        let Some(job) = st.job.as_mut() else {
            st.state = FAILED;
            return -1.0;
        };
        let Some(s) = self.pool.get(job.sample) else {
            st.job = None;
            st.state = FAILED;
            return -1.0;
        };
        job.step(s, budget);
        st.progress = job.progress();
        if job.finished() {
            let (mut notes, names) = job.result();
            notes.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.pitch.cmp(&b.pitch)));
            let end = notes.iter().fold(0.0f64, |m, n| m.max(n.start + n.len));
            let region = job.map.ticks(job.total());
            let bar = PPQN * 4.0;
            st.length = (end.max(region) / bar).ceil().max(1.0) * bar;
            st.result = notes;
            st.names = names;
            st.job = None;
            st.state = DONE;
            st.progress = 1.0;
        }
        st.progress
    }

    /// 0 state, 1 progress, 2 notes, 3 length ticks, 4 mode, 5 chord names.
    pub fn a2m_state(&self, field: u32) -> f64 {
        let st = &self.e4.a2m;
        match field {
            0 => st.state as f64,
            1 => st.progress as f64,
            2 => st.result.len() as f64,
            3 => st.length,
            4 => st.mode as f64,
            5 => st.names.len() as f64,
            _ => -1.0,
        }
    }

    /// Places the result as a new clip on `track` (< 0: a new MIDI track) at `start` (NaN: the
    /// source clip's position or the playhead). One undo step. Returns (placement id, track).
    pub fn a2m_place(&mut self, track: i32, start: f64) -> (i32, i32) {
        if self.e4.a2m.state != DONE || self.e4.a2m.result.is_empty() {
            return (-1, -1);
        }
        let start = if start.is_finite() { start.max(0.0) } else { self.e4.a2m.at.unwrap_or(self.pos) };
        if track >= 0 && !self.tracks.get(track as usize).is_some_and(|t| t.used && t.is_midi()) {
            return (-1, -1);
        }
        self.checkpoint(0, 0);
        let mode = self.e4.a2m.mode;
        let ti = if track >= 0 {
            track
        } else {
            let t = if mode == DRUMS {
                self.add_midi_track(InstKind::DrumKit)
            } else {
                let t = self.add_midi_track(InstKind::Synth);
                if t < 0 {
                    self.add_midi_track(InstKind::Sampler)
                } else {
                    t
                }
            };
            if t < 0 {
                return (-1, -1);
            }
            t
        };
        let name = match mode {
            DRUMS => "DRUMS",
            MELODY => "MELODY",
            _ => "HARMONY",
        };
        let length = self.e4.a2m.length;
        let mut c = MidiClip { notes: self.e4.a2m.result.clone(), length, looped: false, name: clip_name(name), ..Default::default() };
        c.sort_notes();
        c.assign_ids();
        let ci = Self::free_slot(&mut self.midi_clips, c);
        if ci < 0 {
            return (-1, ti);
        }
        let pid = self.add_placement(ti as usize, ClipRef::Midi(ci as u32), start, length, 0.0, false);
        if pid < 0 {
            self.midi_clips[ci as usize] = None;
        }
        (pid, ti)
    }
}

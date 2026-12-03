//! Audio to MIDI: drums (onsets classified by band energy), melody (monophonic pitch tracking)
//! and harmony (chroma chords) from a pool sample, analysed in chunks with a work budget.

use super::clips::{clip_name, MidiClip, Note};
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

const DRUM_N: usize = 1024;
const DRUM_HOP: usize = 256;
const HARM_N: usize = 4096;
const HARM_HOP: usize = 1024;
/// Melody analysis runs on the region decimated to about 11 kHz.
const MEL_W: usize = 1024;
const MEL_HOP: usize = 128;
const MEL_FMIN: f32 = 55.0;
const MEL_FMAX: f32 = 1100.0;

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

/// Per hop of the drum analysis: spectral flux, low / mid / high band energy.
#[derive(Clone, Copy, Debug, Default)]
struct DrumFrame {
    flux: f32,
    low: f32,
    mid: f32,
    high: f32,
}

/// Per hop of the melody analysis: frequency (0 unvoiced) and level.
#[derive(Clone, Copy, Debug, Default)]
struct MelFrame {
    midi: f32,
    rms: f32,
}

/// Per hop of the harmony analysis: chroma, bass pitch (-1 none), level.
#[derive(Clone, Copy, Debug, Default)]
struct HarmFrame {
    chroma: [f32; 12],
    bass: i32,
    rms: f32,
}

/// A running analysis.
pub struct Job {
    sample: i32,
    mode: u8,
    f0: usize,
    f1: usize,
    rate: f32,
    bpm: f64,
    /// Mono (melody: decimated mono) signal read so far.
    buf: Vec<f32>,
    /// Source frames consumed.
    read: usize,
    /// Next analysis hop start in `buf`.
    hop_at: usize,
    dec: usize,
    win: Vec<f32>,
    re: Vec<f32>,
    im: Vec<f32>,
    prev: Vec<f32>,
    drum: Vec<DrumFrame>,
    mel: Vec<MelFrame>,
    harm: Vec<HarmFrame>,
}

impl Job {
    pub fn new(s: &Sample, sample: i32, mode: u8, f0: usize, f1: usize, bpm: f64) -> Self {
        let rate = s.rate.max(1.0);
        let dec = if mode == MELODY { ((rate / 11025.0).floor() as usize).max(1) } else { 1 };
        let n = match mode {
            DRUMS => DRUM_N,
            HARMONY => HARM_N,
            _ => 0,
        };
        Self {
            sample,
            mode,
            f0,
            f1,
            rate,
            bpm,
            buf: Vec::with_capacity((f1 - f0) / dec + 1),
            read: 0,
            hop_at: 0,
            dec,
            win: hann(n),
            re: Vec::with_capacity(n),
            im: Vec::with_capacity(n),
            prev: Vec::new(),
            drum: Vec::new(),
            mel: Vec::new(),
            harm: Vec::new(),
        }
    }

    fn total(&self) -> usize {
        self.f1 - self.f0
    }

    pub fn progress(&self) -> f32 {
        if self.total() == 0 {
            1.0
        } else {
            (self.read as f32 / self.total() as f32).min(1.0)
        }
    }

    fn finished(&self) -> bool {
        self.read >= self.total()
    }

    /// Reads up to `budget` source frames and runs every hop whose window is complete.
    pub fn step(&mut self, s: &Sample, budget: usize) {
        let end = (self.read + budget.max(1)).min(self.total());
        while self.read < end {
            if self.dec == 1 {
                self.buf.push(mono(s, self.f0 + self.read));
                self.read += 1;
            } else {
                let mut acc = 0.0;
                for j in 0..self.dec {
                    acc += mono(s, self.f0 + self.read + j);
                }
                self.buf.push(acc / self.dec as f32);
                self.read += self.dec;
            }
        }
        let fin = self.finished();
        match self.mode {
            DRUMS => self.hops_drum(fin),
            MELODY => self.hops_mel(fin),
            _ => self.hops_harm(fin),
        }
    }

    fn window(&self, at: usize, n: usize) -> Vec<f32> {
        (0..n).map(|i| self.buf.get(at + i).copied().unwrap_or(0.0)).collect()
    }

    fn hops_drum(&mut self, fin: bool) {
        let bin_hz = self.rate / DRUM_N as f32;
        while self.hop_at + DRUM_N <= self.buf.len() || (fin && self.hop_at < self.buf.len()) {
            let x = self.window(self.hop_at, DRUM_N);
            let win = std::mem::take(&mut self.win);
            let mag = spectrum(&x, &win, &mut self.re, &mut self.im);
            self.win = win;
            let mut f = DrumFrame::default();
            for (k, &m) in mag.iter().enumerate() {
                let p = self.prev.get(k).copied().unwrap_or(0.0);
                f.flux += (m - p).max(0.0);
                let hz = k as f32 * bin_hz;
                let e = m * m;
                if hz < 150.0 {
                    f.low += e;
                } else if hz < 4000.0 {
                    f.mid += e;
                } else {
                    f.high += e;
                }
            }
            self.prev = mag;
            self.drum.push(f);
            self.hop_at += DRUM_HOP;
        }
    }

    fn hops_mel(&mut self, fin: bool) {
        let sr = self.rate / self.dec as f32;
        while self.hop_at + MEL_W <= self.buf.len() || (fin && self.hop_at < self.buf.len()) {
            let x = self.window(self.hop_at, MEL_W);
            let rms = (x.iter().map(|v| v * v).sum::<f32>() / MEL_W as f32).sqrt();
            let (hz, ok) = yin(&x, sr, MEL_FMIN, MEL_FMAX);
            let midi = if ok && hz > 0.0 && rms > 1e-3 { 69.0 + 12.0 * (hz / 440.0).log2() } else { 0.0 };
            self.mel.push(MelFrame { midi, rms });
            self.hop_at += MEL_HOP;
        }
    }

    fn hops_harm(&mut self, fin: bool) {
        let bin_hz = self.rate / HARM_N as f32;
        while self.hop_at + HARM_N <= self.buf.len() || (fin && self.hop_at < self.buf.len()) {
            let x = self.window(self.hop_at, HARM_N);
            let rms = (x.iter().map(|v| v * v).sum::<f32>() / HARM_N as f32).sqrt();
            let win = std::mem::take(&mut self.win);
            let mag = spectrum(&x, &win, &mut self.re, &mut self.im);
            self.win = win;
            let mut f = HarmFrame { bass: -1, rms, ..Default::default() };
            let (mut bmax, mut bk) = (0.0f32, 0usize);
            for (k, &m) in mag.iter().enumerate().skip(1) {
                let hz = k as f32 * bin_hz;
                if !(55.0..=2000.0).contains(&hz) {
                    if hz > 2000.0 {
                        break;
                    }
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
        }
    }

    fn ticks(&self, sec: f64) -> f64 {
        sec * self.bpm / 60.0 * PPQN
    }

    /// Notes of the finished analysis (clip-local ticks from the region start).
    pub fn notes(&self) -> Vec<Note> {
        match self.mode {
            DRUMS => self.drum_notes(),
            MELODY => self.mel_notes(),
            _ => self.harm_notes(),
        }
    }

    fn drum_onsets(&self) -> Vec<(usize, f32)> {
        drum_peaks(&self.drum, self.rate, DRUM_HOP)
    }

    fn drum_notes(&self) -> Vec<Note> {
        let on = self.drum_onsets();
        let top = on.iter().fold(1e-9f32, |m, o| m.max(o.1));
        let hop_s = DRUM_HOP as f64 / self.rate as f64;
        let len = (PPQN / 4.0).max(1.0);
        on.iter()
            .map(|&(h, lvl)| {
                let (mut lo, mut mi, mut hi) = (0.0, 0.0, 0.0);
                for f in self.drum.iter().skip(h).take(3) {
                    lo += f.low;
                    mi += f.mid;
                    hi += f.high;
                }
                let pitch = classify(lo, mi, hi);
                let vel = (0.25 + 0.75 * (lvl / top).sqrt()).clamp(0.05, 1.0);
                Note::new(self.ticks(h as f64 * hop_s).max(0.0), len, pitch, vel)
            })
            .collect()
    }

    fn mel_notes(&self) -> Vec<Note> {
        let sr = self.rate as f64 / self.dec as f64;
        let hop_s = MEL_HOP as f64 / sr;
        let n = self.mel.len();
        let mut sm: Vec<f32> = vec![0.0; n];
        for i in 0..n {
            let mut v: Vec<f32> = (i.saturating_sub(1)..(i + 2).min(n)).map(|j| self.mel[j].midi).collect();
            v.sort_by(f32::total_cmp);
            sm[i] = v[v.len() / 2];
        }
        let top = self.mel.iter().fold(1e-9f32, |m, f| m.max(f.rms));
        let min_frames = ((0.06 / hop_s).ceil() as usize).max(1);
        let mut out = Vec::new();
        let mut i = 0;
        while i < n {
            if sm[i] <= 0.0 {
                i += 1;
                continue;
            }
            let start = i;
            let mut ps = vec![sm[i]];
            let mut lvl = self.mel[i].rms;
            i += 1;
            while i < n && sm[i] > 0.0 {
                let mut sorted = ps.clone();
                sorted.sort_by(f32::total_cmp);
                let med = sorted[sorted.len() / 2];
                if (sm[i] - med).abs() > 0.6 {
                    break;
                }
                ps.push(sm[i]);
                lvl = lvl.max(self.mel[i].rms);
                i += 1;
            }
            if i - start >= min_frames {
                ps.sort_by(f32::total_cmp);
                let p = ps[ps.len() / 2].round().clamp(0.0, 127.0) as u8;
                let t0 = self.ticks(start as f64 * hop_s);
                let t1 = self.ticks(i as f64 * hop_s);
                out.push(Note::new(t0, (t1 - t0).max(1.0), p, (0.3 + 0.7 * (lvl / top).sqrt()).clamp(0.05, 1.0)));
            }
        }
        out
    }

    fn harm_notes(&self) -> Vec<Note> {
        let hop_s = HARM_HOP as f64 / self.rate as f64;
        let n = self.harm.len();
        let top = self.harm.iter().fold(1e-9f32, |m, f| m.max(f.rms));
        let mut out = Vec::new();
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
            let t0 = self.ticks(start as f64 * hop_s);
            let t1 = self.ticks(i as f64 * hop_s);
            let vel = (0.3 + 0.6 * (lvl / top).sqrt()).clamp(0.05, 1.0);
            for pc in chord_classes(&sum) {
                out.push(Note::new(t0, (t1 - t0).max(1.0), (60 + pc) as u8, vel));
            }
            basses.retain(|&b| b >= 0);
            if !basses.is_empty() {
                basses.sort_unstable();
                let b = basses[basses.len() / 2];
                let pc = b.rem_euclid(12);
                let bass = if b < 36 { 36 + pc } else if b >= 60 { 48 + pc } else { b };
                out.push(Note::new(t0, (t1 - t0).max(1.0), bass as u8, vel));
            }
        }
        out
    }
}

/// Onset hops of a drum analysis: local flux peaks over an adaptive threshold, 50 ms apart.
fn drum_peaks(fr: &[DrumFrame], rate: f32, hop: usize) -> Vec<(usize, f32)> {
    let n = fr.len();
    let gap = ((0.05 * rate / hop as f32).ceil() as usize).max(1);
    let fmax = fr.iter().fold(0.0f32, |m, f| m.max(f.flux));
    let mut out: Vec<(usize, f32)> = Vec::new();
    for i in 0..n {
        let a = i.saturating_sub(8);
        let b = (i + 9).min(n);
        let mean = fr[a..b].iter().map(|f| f.flux).sum::<f32>() / (b - a) as f32;
        let f = fr[i].flux;
        let left = if i > 0 { fr[i - 1].flux } else { 0.0 };
        let right = if i + 1 < n { fr[i + 1].flux } else { 0.0 };
        if f > mean * 1.5 && f > fmax * 0.05 && f >= left && f > right {
            let last = out.last().copied();
            match last {
                Some((j, lf)) if i - j < gap => {
                    if f > lf {
                        out.pop();
                        out.push((i, f));
                    }
                }
                _ => out.push((i, f)),
            }
        }
    }
    out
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

/// The 3..4 strongest pitch classes of a chroma sum (those within 60% of the strongest).
pub fn chord_classes(chroma: &[f32; 12]) -> Vec<i32> {
    let mut idx: Vec<usize> = (0..12).collect();
    idx.sort_by(|&a, &b| chroma[b].total_cmp(&chroma[a]));
    let top = chroma[idx[0]];
    if top <= 0.0 {
        return Vec::new();
    }
    let mut out: Vec<i32> = Vec::with_capacity(4);
    for (k, &i) in idx.iter().take(4).enumerate() {
        if k < 3 || chroma[i] >= top * 0.6 {
            out.push(i as i32);
        }
    }
    out.sort_unstable();
    out
}

/// YIN fundamental estimate of `x` at rate `sr`: (Hz, confident).
pub fn yin(x: &[f32], sr: f32, fmin: f32, fmax: f32) -> (f32, bool) {
    let w = x.len() / 2;
    let tmin = ((sr / fmax).floor() as usize).max(2);
    let tmax = ((sr / fmin).ceil() as usize).min(w.saturating_sub(1));
    if tmax <= tmin + 2 {
        return (0.0, false);
    }
    let mut d = vec![0.0f32; tmax + 1];
    for (tau, dv) in d.iter_mut().enumerate().skip(1) {
        let mut s = 0.0;
        for j in 0..w {
            let e = x[j] - x[j + tau];
            s += e * e;
        }
        *dv = s;
    }
    let mut run = 0.0;
    let mut cm = vec![1.0f32; tmax + 1];
    for tau in 1..=tmax {
        run += d[tau];
        cm[tau] = if run > 0.0 { d[tau] * tau as f32 / run } else { 1.0 };
    }
    let mut best = None;
    let mut tau = tmin;
    while tau < tmax {
        if cm[tau] < 0.15 {
            while tau + 1 < tmax && cm[tau + 1] < cm[tau] {
                tau += 1;
            }
            best = Some(tau);
            break;
        }
        tau += 1;
    }
    let conf_tau = match best {
        Some(t) => t,
        None => {
            let (t, v) = (tmin..tmax).map(|t| (t, cm[t])).fold((tmin, f32::MAX), |a, b| if b.1 < a.1 { b } else { a });
            if v > 0.35 {
                return (0.0, false);
            }
            t
        }
    };
    let t = conf_tau as f32;
    let (a, b, c) = (cm[conf_tau - 1], cm[conf_tau], cm[(conf_tau + 1).min(tmax)]);
    let den = a - 2.0 * b + c;
    let shift = if den.abs() > 1e-9 { (0.5 * (a - c) / den).clamp(-1.0, 1.0) } else { 0.0 };
    (sr / (t + shift), true)
}

/// Onsets of a sample region (seconds from the region start, level), for groove extraction.
pub fn onsets(s: &Sample, f0: usize, f1: usize) -> Vec<(f64, f32)> {
    if f1 <= f0 {
        return Vec::new();
    }
    let mut j = Job::new(s, -1, DRUMS, f0, f1, 120.0);
    while !j.finished() {
        j.step(s, 1 << 16);
    }
    j.step(s, 1);
    let hop_s = DRUM_HOP as f64 / j.rate as f64;
    j.drum_onsets().into_iter().map(|(h, l)| (h as f64 * hop_s, l)).collect()
}

/// Audio to MIDI job state of the song.
#[derive(Default)]
pub struct A2m {
    job: Option<Box<Job>>,
    pub result: Vec<Note>,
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
        self.state = IDLE;
        self.progress = 0.0;
        self.at = None;
    }
}

impl Session {
    /// Starts an analysis of pool sample `sample`, frames [f0, f1) (whole when f1 <= f0).
    pub fn a2m_start(&mut self, sample: i32, mode: u8, f0: f64, f1: f64, bpm: f64) -> bool {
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
        let job = Job::new(s, sample, mode, a, b, bpm);
        let st = &mut self.e4.a2m;
        st.job = Some(Box::new(job));
        st.state = RUNNING;
        st.mode = mode;
        true
    }

    /// Starts an analysis of an audio clip's region; its first placement gives the default position.
    pub fn a2m_start_clip(&mut self, clip: usize, mode: u8) -> bool {
        let Some(Some(c)) = self.audio_clips.get(clip) else { return false };
        let (sample, f0) = (c.sample, c.start.max(0.0));
        let f1 = if c.length > 0.0 { f0 + c.length } else { f64::NAN };
        let at = self.tracks.iter().flat_map(|t| t.placements.iter()).find(|p| p.clip == ClipRef::Audio(clip as u32)).map(|p| p.start);
        if !self.a2m_start(sample, mode, f0, f1, 0.0) {
            return false;
        }
        self.e4.a2m.at = at;
        true
    }

    /// Analyses up to `budget` frames; returns progress 0..1, or -1 without a job / on failure.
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
            let mut notes = job.notes();
            notes.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.pitch.cmp(&b.pitch)));
            let end = notes.iter().fold(0.0f64, |m, n| m.max(n.start + n.len));
            let region = job.ticks(job.total() as f64 / job.rate as f64);
            let bar = PPQN * 4.0;
            st.length = (end.max(region) / bar).ceil().max(1.0) * bar;
            st.result = notes;
            st.job = None;
            st.state = DONE;
            st.progress = 1.0;
        }
        st.progress
    }

    /// 0 state, 1 progress, 2 notes, 3 length ticks, 4 mode.
    pub fn a2m_state(&self, field: u32) -> f64 {
        let st = &self.e4.a2m;
        match field {
            0 => st.state as f64,
            1 => st.progress as f64,
            2 => st.result.len() as f64,
            3 => st.length,
            4 => st.mode as f64,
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

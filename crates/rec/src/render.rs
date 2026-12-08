//! The offline job of the REC worker: song, loop and stem export, bounce, send to sample, exact
//! peak, loudness and waveform columns. It runs the worklet's own Mixer and Master on blocks fed
//! into a small cache, in bounded steps, so the worker stays responsive and a job can be dropped
//! between any two steps. Output is float; the WAV bridge quantises it (formats::wav).

use crate::master::{Master, MASTER_PARAMS, MASTER_PARAM_COUNT};
use crate::meter::{Meter, TELE_LEN, TELE_TRUE_PEAK_L, TELE_TRUE_PEAK_R};
use crate::mixer::Mixer;
use crate::model::{blocks_for, Project, Track};
use crate::persist::{put_f32, put_f64, put_i64, put_u32, Reader};
use crate::playlist::{segments, validate};
use crate::pool::{Pool, MAX_SOURCE_BLOCKS, SLAB_BLOCKS, STAT_FREE};
use crate::{Segment, BLOCK_FRAMES, MAX_CLIPS, MAX_SECONDS, MAX_TRACKS, SEG_BYTES};

/// Frames rendered per step at most.
pub const RENDER_CHUNK: usize = 4_096;
/// Stereo blocks the cache holds (mono blocks count half).
pub const CACHE_BLOCKS: usize = 16;
pub const CACHE_SLOTS: usize = 2 * CACHE_BLOCKS;
pub const TAIL_SECONDS: f64 = 1.0;
/// The tail after a master export is judged in windows of this many frames; it ends before the
/// first window in which every sample is below SILENT_BELOW.
pub const TAIL_WINDOW: usize = 1_024;
/// Half an LSB at 24 bits.
pub const SILENT_BELOW: f32 = 1.0 / 16_777_216.0;
pub const MAX_COLUMNS: u32 = 65_536;
pub const DITHER_SEED: u32 = 0x2545_f491;

/// Output formats; the codes are those of formats::wav::SampleFormat::from_code.
pub const FORMAT_PLANAR: u32 = 0;
pub const FORMAT_FLOAT: u32 = 3;
pub const FORMAT_I16: u32 = 16;
pub const FORMAT_I24: u32 = 24;

pub const JOB_MAGIC: [u8; 4] = *b"RJOB";
pub const JOB_VERSION: u32 = 1;

const FLAG_MASTER: u32 = 1;
const FLAG_DITHER: u32 = 2;
const FLAG_MONO: u32 = 4;
const TRACK_MUTE: u32 = 1;
const TRACK_SOLO: u32 = 2;
const RATE_MIN: f64 = 1_000.0;
const RATE_MAX: f64 = 768_000.0;
const MAX_SOURCE_FRAMES: i64 = MAX_SOURCE_BLOCKS as i64 * BLOCK_FRAMES as i64;
const SOURCE_BYTES: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobKind {
    Song = 0,
    Loop = 1,
    Track = 2,
    Selection = 3,
    Peak = 4,
    Columns = 5,
}

impl JobKind {
    pub fn from_code(code: u32) -> Option<JobKind> {
        [
            JobKind::Song,
            JobKind::Loop,
            JobKind::Track,
            JobKind::Selection,
            JobKind::Peak,
            JobKind::Columns,
        ]
        .get(code as usize)
        .copied()
    }

    pub fn code(self) -> u32 {
        self as u32
    }

    /// Peak and columns only measure.
    pub fn makes_audio(self) -> bool {
        !matches!(self, JobKind::Peak | JobKind::Columns)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JobSource {
    pub id: u32,
    pub channels: u32,
    pub frames: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct JobTrack {
    pub gain_db: f32,
    pub pan: f32,
    pub mute: bool,
    pub solo: bool,
    pub segments: Vec<Segment>,
}

/// Everything the worker needs: timeline range [start, start + len), tracks as playlists, master
/// values, the sources the playlists read, and the output format.
#[derive(Clone, Debug, PartialEq)]
pub struct Job {
    pub kind: JobKind,
    pub rate: f64,
    pub start: i64,
    pub len: i64,
    pub master: bool,
    pub dither: bool,
    /// Mixed to one channel, (L + R) / 2 (send to an oscillator).
    pub mono: bool,
    pub format: u32,
    pub seed: u32,
    pub columns: u32,
    pub master_params: [f32; MASTER_PARAM_COUNT],
    pub sources: Vec<JobSource>,
    pub tracks: Vec<JobTrack>,
}

pub fn default_master() -> [f32; MASTER_PARAM_COUNT] {
    let mut m = [0.0; MASTER_PARAM_COUNT];
    for (v, p) in m.iter_mut().zip(MASTER_PARAMS) {
        *v = p.4;
    }
    m
}

fn playlist_bytes(segs: &[Segment]) -> Vec<u8> {
    let mut out = vec![0u8; segs.len() * SEG_BYTES];
    for (s, chunk) in segs.iter().zip(out.chunks_exact_mut(SEG_BYTES)) {
        s.write(chunk);
    }
    out
}

impl Job {
    /// Byte layout, little endian: "RJOB", u32 version, u32 kind, f64 rate, i64 start, i64 len,
    /// u32 flags (1 master, 2 dither, 4 mono), u32 format, u32 seed, u32 columns,
    /// 24 x f32 master values, u32 source count, per source (u32 id, u32 channels, i64 frames),
    /// u32 track count, per track (f32 gain dB, f32 pan, u32 flags (1 mute, 2 solo),
    /// u32 segment count, 44 bytes per segment).
    pub fn encode(&self) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(&JOB_MAGIC);
        put_u32(&mut b, JOB_VERSION);
        put_u32(&mut b, self.kind.code());
        put_f64(&mut b, self.rate);
        put_i64(&mut b, self.start);
        put_i64(&mut b, self.len);
        let mut flags = 0;
        if self.master {
            flags |= FLAG_MASTER;
        }
        if self.dither {
            flags |= FLAG_DITHER;
        }
        if self.mono {
            flags |= FLAG_MONO;
        }
        put_u32(&mut b, flags);
        put_u32(&mut b, self.format);
        put_u32(&mut b, self.seed);
        put_u32(&mut b, self.columns);
        for v in self.master_params {
            put_f32(&mut b, v);
        }
        put_u32(&mut b, self.sources.len() as u32);
        for s in &self.sources {
            put_u32(&mut b, s.id);
            put_u32(&mut b, s.channels);
            put_i64(&mut b, s.frames);
        }
        put_u32(&mut b, self.tracks.len() as u32);
        for t in &self.tracks {
            put_f32(&mut b, t.gain_db);
            put_f32(&mut b, t.pan);
            let mut tf = 0;
            if t.mute {
                tf |= TRACK_MUTE;
            }
            if t.solo {
                tf |= TRACK_SOLO;
            }
            put_u32(&mut b, tf);
            put_u32(&mut b, t.segments.len() as u32);
            b.extend_from_slice(&playlist_bytes(&t.segments));
        }
        b
    }

    /// None for anything malformed; a decoded job is safe to run.
    pub fn decode(b: &[u8]) -> Option<Job> {
        let mut r = Reader::new(b);
        if r.take(4)? != &JOB_MAGIC[..] || r.u32()? != JOB_VERSION {
            return None;
        }
        let kind = JobKind::from_code(r.u32()?)?;
        let rate = r.f64()?;
        if !(RATE_MIN..=RATE_MAX).contains(&rate) {
            return None;
        }
        let start = r.i64()?;
        let len = r.i64()?;
        let max = (MAX_SECONDS as f64 * rate).round() as i64;
        if start < 0 || len < 0 || start > max || len > max - start {
            return None;
        }
        let flags = r.u32()?;
        let format = r.u32()?;
        let seed = r.u32()?;
        let columns = r.u32()?;
        if flags & !(FLAG_MASTER | FLAG_DITHER | FLAG_MONO) != 0
            || ![FORMAT_PLANAR, FORMAT_FLOAT, FORMAT_I16, FORMAT_I24].contains(&format)
            || columns > MAX_COLUMNS
            || (kind == JobKind::Columns && columns == 0)
        {
            return None;
        }
        let mut master_params = [0.0f32; MASTER_PARAM_COUNT];
        for v in master_params.iter_mut() {
            *v = r.f32()?;
            if !v.is_finite() {
                return None;
            }
        }
        let ns = r.u32()? as usize;
        if ns > r.left() / SOURCE_BYTES {
            return None;
        }
        let mut sources: Vec<JobSource> = Vec::with_capacity(ns);
        for _ in 0..ns {
            let s = JobSource {
                id: r.u32()?,
                channels: r.u32()?,
                frames: r.i64()?,
            };
            if !(s.channels == 1 || s.channels == 2)
                || s.frames <= 0
                || s.frames > MAX_SOURCE_FRAMES
                || sources.iter().any(|x| x.id == s.id)
            {
                return None;
            }
            sources.push(s);
        }
        let nt = r.u32()? as usize;
        if nt > MAX_TRACKS {
            return None;
        }
        let mut tracks = Vec::with_capacity(nt);
        for _ in 0..nt {
            let gain_db = r.f32()?;
            let pan = r.f32()?;
            let tf = r.u32()?;
            let n = r.u32()? as usize;
            if !gain_db.is_finite() || !pan.is_finite() || tf & !(TRACK_MUTE | TRACK_SOLO) != 0 || n > MAX_CLIPS {
                return None;
            }
            let bytes = r.take(n * SEG_BYTES)?;
            if !validate(bytes) {
                return None;
            }
            let segs: Vec<Segment> = bytes.chunks_exact(SEG_BYTES).map(Segment::read).collect();
            for s in &segs {
                let src = sources.iter().find(|x| x.id == s.source)?;
                if s.len > src.frames - s.src_off {
                    return None;
                }
            }
            tracks.push(JobTrack {
                gain_db,
                pan,
                mute: tf & TRACK_MUTE != 0,
                solo: tf & TRACK_SOLO != 0,
                segments: segs,
            });
        }
        if !r.done() {
            return None;
        }
        Some(Job {
            kind,
            rate,
            start,
            len,
            master: flags & FLAG_MASTER != 0,
            dither: flags & FLAG_DITHER != 0,
            mono: flags & FLAG_MONO != 0,
            format,
            seed,
            columns,
            master_params,
            sources,
            tracks,
        })
    }
}

/// What the page asks for; build_job turns it into a Job against the current document.
#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub kind: JobKind,
    /// Range for Track (len 0: the whole track), Selection, Peak and Columns; Song and Loop take
    /// theirs from the document.
    pub start: i64,
    pub len: i64,
    /// Track bits for Track, Selection, Peak and Columns; Song and Loop use every track.
    pub tracks: u32,
    /// When not empty only these clips sound.
    pub clips: Vec<u32>,
    pub master: bool,
    pub format: u32,
    pub dither: bool,
    pub mono: bool,
    pub columns: u32,
    pub seed: u32,
}

impl Request {
    /// The spec's defaults: song and loop through the master as 16-bit with dither, a track stem
    /// before the master as 16-bit, everything else planar float before the master.
    pub fn new(kind: JobKind) -> Request {
        let file = matches!(kind, JobKind::Song | JobKind::Loop | JobKind::Track);
        Request {
            kind,
            start: 0,
            len: 0,
            tracks: u32::MAX,
            clips: Vec::new(),
            master: matches!(kind, JobKind::Song | JobKind::Loop),
            format: if file { FORMAT_I16 } else { FORMAT_PLANAR },
            dither: file,
            mono: false,
            columns: 0,
            seed: DITHER_SEED,
        }
    }
}

/// Song and loop export play every track with mute and solo as set; the other kinds play the
/// requested tracks alone. Peak and columns read the window at unity: no gains, pan or fades.
pub fn build_job(p: &Project, master: &[f32], req: &Request) -> Job {
    let whole = matches!(req.kind, JobKind::Song | JobKind::Loop);
    let neutral = !req.kind.makes_audio();
    let mut master_params = default_master();
    for (v, x) in master_params.iter_mut().zip(master) {
        if x.is_finite() {
            *v = *x;
        }
    }
    let mut sources: Vec<JobSource> = Vec::new();
    let mut tracks = Vec::new();
    let mut end = 0;
    for (ti, track) in p.tracks.iter().enumerate() {
        if !whole && (ti >= 32 || req.tracks & (1u32 << ti) == 0) {
            continue;
        }
        let mut t: Track = (**track).clone();
        if !req.clips.is_empty() {
            t.clips.retain(|c| req.clips.contains(&c.id));
        }
        for c in t.clips() {
            if !sources.iter().any(|s| s.id == c.source.id) {
                sources.push(JobSource {
                    id: c.source.id,
                    channels: c.source.channels,
                    frames: c.source.frames,
                });
            }
        }
        end = end.max(t.end());
        let mut segs = segments(&t);
        if neutral {
            for s in segs.iter_mut() {
                s.gain = 1.0;
                s.fade_in = 0;
                s.fade_out = 0;
            }
        }
        tracks.push(JobTrack {
            gain_db: if neutral { 0.0 } else { t.gain_db },
            pan: if neutral { 0.0 } else { t.pan },
            mute: whole && t.mute,
            solo: whole && t.solo,
            segments: segs,
        });
    }
    sources.sort_by_key(|s| s.id);
    let (start, len) = match req.kind {
        JobKind::Song => (0, p.end()),
        JobKind::Loop => (p.loop_region.start, p.loop_region.len),
        JobKind::Track if req.len <= 0 => (0, end),
        _ => (req.start, req.len),
    };
    Job {
        kind: req.kind,
        rate: p.rate,
        start: start.max(0),
        len: len.max(0),
        master: req.master && !neutral,
        dither: req.dither,
        mono: req.mono,
        format: req.format,
        seed: req.seed,
        columns: req.columns,
        master_params,
        sources,
        tracks,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Cached {
    source: u32,
    index: u32,
    used: u64,
}

#[derive(Clone, Debug)]
struct Plan {
    n: usize,
    blocks: Vec<(u32, u32)>,
}

/// Columns k of n cover frames [k * len / n, (k + 1) * len / n); channels folded together like
/// the pool's summaries: min of both, max of both, RMS over both.
#[derive(Clone, Debug, Default)]
struct Columns {
    n: u64,
    len: u64,
    k: u64,
    end: u64,
    f: u64,
    min: f32,
    max: f32,
    sq: f64,
    count: u64,
    out: Vec<f32>,
}

impl Columns {
    fn new(n: u32, len: u64) -> Columns {
        let mut c = Columns {
            n: n as u64,
            len,
            min: f32::INFINITY,
            max: f32::NEG_INFINITY,
            out: Vec::with_capacity(3 * n as usize),
            ..Columns::default()
        };
        c.end = c.bound(1);
        c
    }

    fn bound(&self, k: u64) -> u64 {
        if self.n == 0 {
            return self.len;
        }
        (k as u128 * self.len as u128 / self.n as u128) as u64
    }

    fn close(&mut self) {
        if self.count == 0 {
            self.out.extend_from_slice(&[0.0; 3]);
        } else {
            self.out.push(self.min);
            self.out.push(self.max);
            self.out.push((self.sq / self.count as f64).sqrt() as f32);
        }
        self.min = f32::INFINITY;
        self.max = f32::NEG_INFINITY;
        self.sq = 0.0;
        self.count = 0;
        self.k += 1;
        self.end = self.bound(self.k + 1);
    }

    fn push(&mut self, x: f32, y: f32) {
        if self.n == 0 {
            return;
        }
        while self.f >= self.end && self.k < self.n {
            self.close();
        }
        if self.k < self.n {
            self.min = self.min.min(x).min(y);
            self.max = self.max.max(x).max(y);
            self.sq += x as f64 * x as f64 + y as f64 * y as f64;
            self.count += 2;
        }
        self.f += 1;
    }

    fn finish(&mut self) {
        while self.k < self.n {
            self.close();
        }
    }
}

/// One job at a time. The worker's loop: need() -> put the listed blocks -> step(), until
/// finished(). Blocks that never arrive play as silence, as in the worklet.
pub struct Renderer {
    pool: Pool,
    cached: Vec<Cached>,
    tick: u64,
    sources: Vec<JobSource>,
    /// Playlists of the audible tracks, for planning reads.
    reads: Vec<Vec<Segment>>,
    mixer: Mixer,
    master: Master,
    meter: Meter,
    kind: JobKind,
    start: i64,
    len: u64,
    through_master: bool,
    latency: u64,
    tail_max: u64,
    tail_done: u64,
    channels: usize,
    mono_mix: bool,
    fed: u64,
    emitted: u64,
    done: bool,
    plan: Option<Plan>,
    missing: Vec<(u32, u32)>,
    wl: Vec<f32>,
    wr: Vec<f32>,
    pend_l: Vec<f32>,
    pend_r: Vec<f32>,
    pend_at: usize,
    peak: f32,
    loudness: f32,
    true_peak_db: f32,
    cols: Columns,
}

impl Default for Renderer {
    fn default() -> Self {
        Self::new()
    }
}

impl Renderer {
    /// Allocates the block cache once; jobs reuse it.
    pub fn new() -> Renderer {
        let mut pool = Pool::new(CACHE_SLOTS);
        for _ in 0..CACHE_SLOTS.div_ceil(SLAB_BLOCKS) {
            pool.reserve(CACHE_SLOTS);
        }
        let rate = 48_000.0;
        Renderer {
            pool,
            cached: Vec::with_capacity(CACHE_SLOTS),
            tick: 0,
            sources: Vec::new(),
            reads: Vec::new(),
            mixer: Mixer::new(rate),
            master: Master::new(rate as f32),
            meter: Meter::new(rate as f32),
            kind: JobKind::Song,
            start: 0,
            len: 0,
            through_master: false,
            latency: 0,
            tail_max: 0,
            tail_done: 0,
            channels: 2,
            mono_mix: false,
            fed: 0,
            emitted: 0,
            done: true,
            plan: None,
            missing: Vec::new(),
            wl: vec![0.0; RENDER_CHUNK],
            wr: vec![0.0; RENDER_CHUNK],
            pend_l: Vec::with_capacity(RENDER_CHUNK),
            pend_r: Vec::with_capacity(RENDER_CHUNK),
            pend_at: 0,
            peak: 0.0,
            loudness: f32::NEG_INFINITY,
            true_peak_db: f32::NEG_INFINITY,
            cols: Columns::default(),
        }
    }

    /// Drops the previous job and its cached blocks. False (and nothing to render) when the job
    /// does not fit the mixer or the cache.
    pub fn begin(&mut self, job: &Job) -> bool {
        for s in &self.sources {
            self.pool.source_free(s.id);
        }
        self.sources.clear();
        self.cached.clear();
        self.reads.clear();
        self.plan = None;
        self.missing.clear();
        self.pend_l.clear();
        self.pend_r.clear();
        self.pend_at = 0;
        self.fed = 0;
        self.emitted = 0;
        self.tail_done = 0;
        self.peak = 0.0;
        self.loudness = f32::NEG_INFINITY;
        self.true_peak_db = f32::NEG_INFINITY;
        self.done = true;
        self.len = 0;
        self.latency = 0;
        self.tail_max = 0;
        self.cols = Columns::default();
        if job.tracks.len() > MAX_TRACKS {
            return false;
        }
        for s in &job.sources {
            if !self.pool.source_new(s.id, s.channels, blocks_for(s.frames)) {
                return false;
            }
            self.sources.push(*s);
        }

        let mut mixer = Mixer::new(job.rate);
        for (i, t) in job.tracks.iter().enumerate() {
            if !mixer.set_playlist(i, &playlist_bytes(&t.segments)) {
                return false;
            }
            mixer.set_gain_db(i, t.gain_db);
            mixer.set_pan(i, t.pan);
            mixer.set_mute(i, t.mute);
            mixer.set_solo(i, t.solo);
        }
        // Clips cut by the end of a range fade out before it, as at a loop wrap.
        if job.kind != JobKind::Song && job.len > 0 {
            mixer.set_loop(job.start, job.start + job.len);
        }
        mixer.start(job.start);
        self.mixer = mixer;

        let rate = job.rate as f32;
        self.master = Master::new(rate);
        for (id, v) in job.master_params.iter().enumerate() {
            self.master.set(id as u32, *v);
        }
        self.master.reset();
        self.meter = Meter::new(rate);

        let any_solo = job.tracks.iter().any(|t| t.solo);
        self.reads = job
            .tracks
            .iter()
            .filter(|t| !t.mute && (!any_solo || t.solo))
            .map(|t| t.segments.clone())
            .collect();
        self.kind = job.kind;
        self.start = job.start;
        self.len = job.len as u64;
        self.through_master = job.master && job.kind.makes_audio();
        self.latency = if self.through_master {
            self.master.latency() as u64
        } else {
            0
        };
        self.tail_max = if self.through_master {
            (TAIL_SECONDS * job.rate).round() as u64
        } else {
            0
        };
        self.mono_mix = job.mono;
        let mono_audio = job.kind == JobKind::Track
            && !job.sources.is_empty()
            && job.sources.iter().all(|s| s.channels == 1)
            && job.tracks.iter().all(|t| t.pan == 0.0);
        self.channels = if job.mono || mono_audio { 1 } else { 2 };
        self.cols = Columns::new(if job.kind == JobKind::Columns { job.columns } else { 0 }, self.len);
        self.done = false;
        true
    }

    /// Output channels: 1 for a mono mix-down or a stem whose audio is all mono, else 2.
    pub fn channels(&self) -> usize {
        self.channels
    }

    pub fn kind(&self) -> JobKind {
        self.kind
    }

    /// Frames of output at most (the range plus the whole tail); the tail may end earlier.
    pub fn planned_frames(&self) -> u64 {
        if self.kind.makes_audio() {
            self.len + self.tail_max
        } else {
            0
        }
    }

    pub fn emitted(&self) -> u64 {
        self.emitted
    }

    /// (frames processed, frames to process at most), for a progress bar.
    pub fn progress(&self) -> (u64, u64) {
        (self.fed, self.len + self.latency + self.tail_max)
    }

    /// Sample peak of the output (of the window, for a peak job).
    pub fn peak(&self) -> f32 {
        self.peak
    }

    /// Loudest short-term (3 s) loudness of the output, LUFS.
    pub fn loudness(&self) -> f32 {
        self.loudness
    }

    /// True peak of the output, dBTP; known once finished.
    pub fn true_peak_db(&self) -> f32 {
        self.true_peak_db
    }

    /// (min, max, rms) per column; complete once finished.
    pub fn columns(&self) -> &[f32] {
        &self.cols.out
    }

    pub fn column_count(&self) -> u32 {
        self.cols.n as u32
    }

    pub fn finished(&self) -> bool {
        self.done && self.pend_at >= self.pend_l.len()
    }

    fn source(&self, id: u32) -> Option<JobSource> {
        self.sources.iter().find(|s| s.id == id).copied()
    }

    // Blocks timeline frames [at, at + n) of the job read, and the cache slots they take.
    fn reads_of(&self, at: u64, n: usize, out: &mut Vec<(u32, u32)>) -> usize {
        let a = self.start + at as i64;
        let b = a + n as i64;
        let bf = BLOCK_FRAMES as i64;
        let mut slots = 0;
        for segs in &self.reads {
            let from = segs.partition_point(|s| s.end() <= a);
            for s in &segs[from..] {
                if s.start >= b {
                    break;
                }
                let Some(src) = self.source(s.source) else {
                    continue;
                };
                let x = s.source_frame(a.max(s.start) - s.start);
                let y = s.source_frame(b.min(s.end()) - s.start - 1);
                let last_block = blocks_for(src.frames) as i64 - 1;
                let first = (x.min(y) / bf).max(0);
                let last = (x.max(y) / bf).min(last_block);
                for i in first..=last {
                    let key = (s.source, i as u32);
                    if !out.contains(&key) {
                        out.push(key);
                        slots += src.channels as usize;
                    }
                }
            }
        }
        slots
    }

    // The next chunk: at most RENDER_CHUNK frames, not crossing the end of the range, halved
    // until the blocks it reads fit the cache together.
    fn plan_next(&mut self) {
        if self.plan.is_some() || self.done {
            return;
        }
        let body_end = self.len + self.latency;
        if self.fed >= body_end {
            return;
        }
        let mut n = (body_end - self.fed).min(RENDER_CHUNK as u64);
        if self.fed < self.len {
            n = n.min(self.len - self.fed);
        }
        let mut n = n as usize;
        let mut blocks = Vec::new();
        if self.fed < self.len {
            loop {
                blocks.clear();
                let slots = self.reads_of(self.fed, n, &mut blocks);
                if slots <= CACHE_SLOTS || n == 1 {
                    break;
                }
                n = (n / 2).max(1);
            }
        }
        self.plan = Some(Plan { n, blocks });
    }

    fn planned(&self, source: u32, index: u32) -> bool {
        self.plan.as_ref().is_some_and(|p| p.blocks.contains(&(source, index)))
    }

    /// (source, block) pairs the next step reads that are not cached yet.
    pub fn need(&mut self) -> &[(u32, u32)] {
        self.plan_next();
        self.missing.clear();
        if let Some(p) = &self.plan {
            for &(s, i) in &p.blocks {
                if !self.cached.iter().any(|c| c.source == s && c.index == i) {
                    self.missing.push((s, i));
                }
            }
        }
        &self.missing
    }

    fn evict(&mut self) -> bool {
        let victim = self
            .cached
            .iter()
            .enumerate()
            .filter(|(_, c)| !self.planned(c.source, c.index))
            .min_by_key(|(_, c)| c.used)
            .map(|(i, _)| i);
        match victim {
            Some(i) => {
                let c = self.cached.remove(i);
                self.pool.blocks_free(c.source, c.index as usize, c.index as usize + 1);
                true
            }
            None => false,
        }
    }

    /// One block from storage or the worklet: planar, `frames` per channel; ch_mask 1 one
    /// channel, 3 two. The least recently used block the next step does not read makes room.
    pub fn put_block(&mut self, source: u32, index: usize, ch_mask: u32, frames: usize, planar: &[f32]) -> bool {
        let Some(src) = self.source(source) else {
            return false;
        };
        if index >= blocks_for(src.frames) {
            return false;
        }
        if let Some(i) = self
            .cached
            .iter()
            .position(|c| c.source == source && c.index as usize == index)
        {
            self.cached.remove(i);
            self.pool.blocks_free(source, index, index + 1);
        }
        let need = if ch_mask == 3 { 2 } else { 1 };
        while (self.pool.stat(STAT_FREE) as usize) < need {
            if !self.evict() {
                return false;
            }
        }
        if !self.pool.block_load(source, index, ch_mask, frames, planar) {
            return false;
        }
        self.tick += 1;
        self.cached.push(Cached {
            source,
            index: index as u32,
            used: self.tick,
        });
        true
    }

    fn mark_done(&mut self) {
        if self.done {
            return;
        }
        self.done = true;
        self.cols.finish();
        let mut tele = [0.0f32; TELE_LEN];
        self.meter.write_tele(&mut tele);
        self.true_peak_db = tele[TELE_TRUE_PEAK_L].max(tele[TELE_TRUE_PEAK_R]);
    }

    fn emit(&mut self, from: usize, to: usize) {
        let stereo = self.channels == 2;
        for i in from..to {
            let (mut x, mut y) = (self.wl[i], self.wr[i]);
            if self.mono_mix {
                let m = (x + y) * 0.5;
                x = m;
                y = m;
            }
            let a = if stereo { x.abs().max(y.abs()) } else { x.abs() };
            if a > self.peak {
                self.peak = a;
            }
            match self.kind {
                JobKind::Columns => self.cols.push(x, y),
                JobKind::Peak => {}
                _ => {
                    self.pend_l.push(x);
                    if stereo {
                        self.pend_r.push(y);
                    }
                }
            }
            if self.kind != JobKind::Columns {
                self.meter.tick(x, if stereo { y } else { x });
                self.loudness = self.loudness.max(self.meter.short_term_lufs());
            }
        }
    }

    // One chunk of the range (or of the latency flush), or one window of the tail.
    fn produce(&mut self) {
        if self.done {
            return;
        }
        let body_end = self.len + self.latency;
        if self.fed < body_end {
            self.plan_next();
            let Some(plan) = self.plan.take() else {
                self.mark_done();
                return;
            };
            let n = plan.n.min(RENDER_CHUNK);
            self.tick += 1;
            for c in self.cached.iter_mut() {
                if plan.blocks.contains(&(c.source, c.index)) {
                    c.used = self.tick;
                }
            }
            self.wl[..n].fill(0.0);
            self.wr[..n].fill(0.0);
            if self.fed < self.len {
                let pos = self.start + self.fed as i64;
                self.mixer
                    .render(&self.pool, pos, n, &mut self.wl[..n], &mut self.wr[..n]);
            }
            if self.through_master {
                self.master.process(&mut self.wl[..n], &mut self.wr[..n]);
            }
            // The master's first `latency` outputs precede frame 0 of the range.
            let skip = self.latency.saturating_sub(self.fed).min(n as u64) as usize;
            self.fed += n as u64;
            self.emit(skip, n);
            if self.fed >= body_end && self.tail_max == 0 {
                self.mark_done();
            }
        } else if self.tail_done < self.tail_max {
            let n = (self.tail_max - self.tail_done).min(TAIL_WINDOW as u64) as usize;
            self.wl[..n].fill(0.0);
            self.wr[..n].fill(0.0);
            self.master.process(&mut self.wl[..n], &mut self.wr[..n]);
            self.tail_done += n as u64;
            self.fed += n as u64;
            let loud = self.wl[..n]
                .iter()
                .chain(self.wr[..n].iter())
                .any(|v| v.abs() >= SILENT_BELOW);
            if loud {
                self.emit(0, n);
            }
            if !loud || self.tail_done >= self.tail_max {
                self.mark_done();
            }
        } else {
            self.mark_done();
        }
    }

    /// Renders at most one chunk and appends at most `max_frames` output frames to `l` (and to
    /// `r` when stereo); returns how many. Zero frames while not finished is normal (latency,
    /// a measuring job).
    pub fn step(&mut self, max_frames: usize, l: &mut Vec<f32>, r: &mut Vec<f32>) -> usize {
        if self.pend_at >= self.pend_l.len() {
            self.pend_l.clear();
            self.pend_r.clear();
            self.pend_at = 0;
            self.produce();
        }
        let a = self.pend_at;
        let n = (self.pend_l.len() - a).min(max_frames);
        l.extend_from_slice(&self.pend_l[a..a + n]);
        if self.channels == 2 {
            r.extend_from_slice(&self.pend_r[a..a + n]);
        }
        self.pend_at += n;
        self.emitted += n as u64;
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::master::{P_COMP_ON, P_COMP_THRESHOLD, P_HP_FREQ, P_HP_ON, P_LEVEL, P_LOW_GAIN};
    use crate::model::{next_id, Clip, LoopRegion, BLOCK};
    use crate::playlist::compile;
    use std::rc::Rc;

    const RATE: f64 = 48_000.0;

    fn wave(n: usize, period: f64, amp: f32, phase: f64) -> Vec<f32> {
        (0..n)
            .map(|i| amp * (std::f64::consts::TAU * (i as f64 / period + phase)).sin() as f32)
            .collect()
    }

    fn disk(blocks: usize) -> Pool {
        let mut p = Pool::new(blocks);
        for _ in 0..blocks.div_ceil(SLAB_BLOCKS) {
            p.reserve(blocks);
        }
        p
    }

    fn load(pool: &mut Pool, id: u32, l: &[f32], r: Option<&[f32]>) {
        let blocks = l.len().div_ceil(BLOCK_FRAMES);
        let (channels, mask) = if r.is_some() { (2, 3) } else { (1, 1) };
        assert!(pool.source_new(id, channels, blocks));
        for b in 0..blocks {
            let a = b * BLOCK_FRAMES;
            let e = (a + BLOCK_FRAMES).min(l.len());
            let mut planar = l[a..e].to_vec();
            if let Some(r) = r {
                planar.extend_from_slice(&r[a..e]);
            }
            assert!(pool.block_load(id, b, mask, e - a, &planar));
        }
    }

    fn same_bits(a: &[f32], b: &[f32]) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.to_bits() == y.to_bits())
    }

    /// Three tracks: two clips (one reversed) with gains and fades, a mono clip panned on a
    /// quieter track, and a muted track. The song ends at 35,000.
    fn fixture(amp: f32) -> (Project, Pool) {
        let mut p = Project::new(RATE, 120.0);
        p.add_track().unwrap();
        p.add_track().unwrap();
        let sa = Rc::new(p.new_source(2, 40_000));
        let sb = Rc::new(p.new_source(1, 30_000));
        let mut d = disk(16);
        let al = wave(40_000, 441.3, amp, 0.0);
        let ar = wave(40_000, 170.0, amp * 0.7, 0.2);
        load(&mut d, sa.id, &al, Some(&ar[..]));
        load(&mut d, sb.id, &wave(30_000, 97.0, amp, 0.1), None);
        let mut ids = p.next_clip;
        let mut c1 = Clip::window(next_id(&mut ids), Rc::clone(&sa), 1_000, 0, 20_000);
        c1.set_gain_db(-2.0);
        c1.fade_in = 64;
        c1.fade_out = 500;
        let mut c2 = Clip::window(next_id(&mut ids), Rc::clone(&sa), 25_000, 5_000, 10_000);
        c2.reverse = true;
        c2.set_gain_db(3.0);
        c2.fade_in = 300;
        c2.fade_out = 64;
        let c3 = Clip::window(next_id(&mut ids), Rc::clone(&sb), 3_000, 2_000, 25_000);
        let c4 = Clip::window(next_id(&mut ids), Rc::clone(&sa), 0, 0, 30_000);
        {
            let t = p.track_mut(0).unwrap();
            assert!(t.place(c1, &mut ids));
            assert!(t.place(c2, &mut ids));
        }
        {
            let t = p.track_mut(1).unwrap();
            assert!(t.place(c3, &mut ids));
            t.set_gain_db(-3.0);
            t.set_pan(-0.4);
        }
        {
            let t = p.track_mut(2).unwrap();
            assert!(t.place(c4, &mut ids));
            t.mute = true;
        }
        p.next_clip = ids;
        assert!(p.check());
        assert_eq!(p.end(), 35_000);
        (p, d)
    }

    fn busy_master() -> [f32; MASTER_PARAM_COUNT] {
        let mut m = default_master();
        m[P_LOW_GAIN as usize] = 4.0;
        m[P_COMP_ON as usize] = 1.0;
        m[P_COMP_THRESHOLD as usize] = -20.0;
        m[P_LEVEL as usize] = 3.0;
        m
    }

    /// What the worklet does: the document's playlists and track values sent to a Mixer, the
    /// master values to a Master, rendered in `block`-frame calls from `start`.
    fn realtime(
        p: &Project,
        master: Option<&[f32]>,
        disk: &Pool,
        range: Option<(i64, i64)>,
        block: usize,
        frames: usize,
    ) -> (Vec<f32>, Vec<f32>) {
        let mut m = Mixer::new(p.rate);
        for (i, t) in p.tracks.iter().enumerate() {
            assert!(m.set_playlist(i, &compile(t)));
            m.set_gain_db(i, t.gain_db);
            m.set_pan(i, t.pan);
            m.set_mute(i, t.mute);
            m.set_solo(i, t.solo);
        }
        let start = match range {
            Some((s, len)) => {
                m.set_loop(s, s + len);
                s
            }
            None => 0,
        };
        let mut chain = Master::new(p.rate as f32);
        if let Some(v) = master {
            for (id, x) in v.iter().enumerate() {
                chain.set(id as u32, *x);
            }
        }
        chain.reset();
        m.start(start);
        let mut l = vec![0.0; frames];
        let mut r = vec![0.0; frames];
        let mut done = 0;
        while done < frames {
            let n = block.min(frames - done);
            let (bl, br) = (&mut l[done..done + n], &mut r[done..done + n]);
            m.render(disk, start + done as i64, n, bl, br);
            if master.is_some() {
                chain.process(bl, br);
            }
            done += n;
        }
        (l, r)
    }

    struct Run {
        r: Renderer,
        l: Vec<f32>,
        rr: Vec<f32>,
        max_need: usize,
    }

    /// The worker's loop over a "disk" that holds every block.
    fn offline(job: &Job, disk: &Pool, slice: usize) -> Run {
        let job = Job::decode(&job.encode()).expect("job survives the wire");
        let mut r = Renderer::new();
        assert!(r.begin(&job));
        let (mut l, mut rr) = (Vec::new(), Vec::new());
        let mut buf = vec![0.0f32; 2 * BLOCK_FRAMES];
        let (mut steps, mut max_need) = (0, 0);
        while !r.finished() {
            let need = r.need().to_vec();
            max_need = max_need.max(need.len());
            for (s, i) in need {
                if let Some((frames, mask)) = disk.block_read(s, i as usize, &mut buf) {
                    let n = if mask == 3 { 2 * frames } else { frames };
                    assert!(r.put_block(s, i as usize, mask, frames, &buf[..n]));
                }
            }
            r.step(slice, &mut l, &mut rr);
            steps += 1;
            assert!(steps < 1_000_000, "the job does not end");
        }
        Run { r, l, rr, max_need }
    }

    #[test]
    fn a_job_survives_the_wire_and_damaged_bytes_are_refused() {
        let (p, _) = fixture(0.5);
        let job = build_job(&p, &busy_master(), &Request::new(JobKind::Song));
        let bytes = job.encode();
        assert_eq!(Job::decode(&bytes), Some(job.clone()));
        assert_eq!(job.tracks.len(), 3);
        assert_eq!(job.sources.len(), 2);
        assert!(job.master && job.dither && job.tracks[2].mute);
        assert_eq!((job.start, job.len, job.format), (0, 35_000, FORMAT_I16));
        for n in 0..bytes.len() {
            assert!(Job::decode(&bytes[..n]).is_none(), "length {n}");
        }
        let mut r = Renderer::new();
        for i in 0..bytes.len() {
            for x in [0x01u8, 0x80, 0xff] {
                let mut bad = bytes.clone();
                bad[i] ^= x;
                if let Some(j) = Job::decode(&bad) {
                    if r.begin(&j) {
                        let mut steps = 0;
                        while !r.finished() && steps < 64 {
                            r.need();
                            r.step(RENDER_CHUNK, &mut Vec::new(), &mut Vec::new());
                            steps += 1;
                        }
                    }
                }
            }
        }
        let mut orphan = job.clone();
        orphan.sources.remove(0);
        assert!(Job::decode(&orphan.encode()).is_none());
    }

    #[test]
    fn offline_export_equals_the_realtime_mixer_and_master_sample_for_sample() {
        let (p, d) = fixture(0.8);
        let master = busy_master();
        let job = build_job(&p, &master, &Request::new(JobKind::Song));
        let lat = Master::new(RATE as f32).latency();
        let total = 35_000 + lat + RATE as usize;
        let (tl, tr) = realtime(&p, Some(&master[..]), &d, None, 128, total);
        assert!(tl[10_000..30_000].iter().any(|v| v.abs() > 0.05));
        for slice in [1usize, 441, RENDER_CHUNK, 100_000] {
            let run = offline(&job, &d, slice);
            assert_eq!(run.r.channels(), 2);
            assert!(run.l.len() >= 35_000 && run.l.len() <= 35_000 + RATE as usize);
            assert!(same_bits(&run.l, &tl[lat..lat + run.l.len()]), "left, slice {slice}");
            assert!(same_bits(&run.rr, &tr[lat..lat + run.l.len()]), "right, slice {slice}");
            assert_eq!(run.r.emitted(), run.l.len() as u64);
            let peak = run.l.iter().chain(&run.rr).fold(0.0f32, |m, v| m.max(v.abs()));
            assert_eq!(run.r.peak(), peak);
            assert!(run.r.true_peak_db() < 0.0);
            assert!(run.r.loudness() > -60.0 && run.r.loudness() < 0.0);
        }
    }

    #[test]
    fn an_export_starts_on_frame_zero_and_ends_on_the_last_clip_frame() {
        let (mut p, d) = fixture(0.2);
        let flat = default_master();
        let job = build_job(&p, &flat, &Request::new(JobKind::Song));
        assert!(job.master);
        let run = offline(&job, &d, RENDER_CHUNK);
        assert_eq!(run.l.len(), 35_000);
        // a flat master below its ceiling is a pure delay; compensated, the file is the mix itself
        let (ml, mr) = realtime(&p, None, &d, None, 128, 35_000);
        assert!(ml.iter().any(|v| *v != 0.0));
        assert!(same_bits(&run.l, &ml) && same_bits(&run.rr, &mr));

        p.loop_region = LoopRegion {
            start: 5_000,
            len: 12_345,
            beats: None,
        };
        let job = build_job(&p, &flat, &Request::new(JobKind::Loop));
        assert_eq!((job.start, job.len), (5_000, 12_345));
        let run = offline(&job, &d, 777);
        assert_eq!(run.l.len(), 12_345);
        let (ml, mr) = realtime(&p, None, &d, Some((5_000, 12_345)), 128, 12_345);
        assert!(same_bits(&run.l, &ml) && same_bits(&run.rr, &mr));
        assert!(run.l[12_344].abs() < 1e-3, "clips cut by the range end fade out");

        let mut req = Request::new(JobKind::Selection);
        req.tracks = 0b11;
        req.start = 2_000;
        req.len = 777;
        let run = offline(&build_job(&p, &flat, &req), &d, 100);
        assert_eq!((run.l.len(), run.rr.len()), (777, 777));

        let mut empty = Request::new(JobKind::Song);
        empty.master = false;
        let blank = Project::new(RATE, 120.0);
        let run = offline(&build_job(&blank, &flat, &empty), &d, 100);
        assert!(run.l.is_empty() && run.r.finished());
    }

    #[test]
    fn a_ringing_master_gets_a_tail_that_ends_only_at_silence() {
        let (p, d) = fixture(0.8);
        let mut master = default_master();
        master[P_HP_ON as usize] = 1.0;
        master[P_HP_FREQ as usize] = 200.0;
        master[P_LOW_GAIN as usize] = 12.0;
        let job = build_job(&p, &master, &Request::new(JobKind::Song));
        let lat = Master::new(RATE as f32).latency();
        let tail_max = RATE as usize;
        let (tl, tr) = realtime(&p, Some(&master[..]), &d, None, 128, 35_000 + lat + tail_max);
        let run = offline(&job, &d, 1_000);
        let n = run.l.len();
        assert!(n > 35_000 && n <= 35_000 + tail_max, "length {n}");
        assert!(same_bits(&run.l, &tl[lat..lat + n]) && same_bits(&run.rr, &tr[lat..lat + n]));
        if n < 35_000 + tail_max {
            assert_eq!((n - 35_000) % TAIL_WINDOW, 0);
            let next = lat + n..(lat + n + TAIL_WINDOW).min(tl.len());
            assert!(tl[next.clone()].iter().chain(&tr[next]).all(|v| v.abs() < SILENT_BELOW));
        }
        let last = n - TAIL_WINDOW.min(n - 35_000);
        assert!(run.l[last..]
            .iter()
            .chain(&run.rr[last..])
            .any(|v| v.abs() >= SILENT_BELOW));
        assert_eq!(run.r.planned_frames(), (35_000 + tail_max) as u64);
    }

    #[test]
    fn a_chunk_that_reads_more_blocks_than_the_cache_holds_is_cut_until_it_fits() {
        let mut p = Project::new(RATE, 120.0);
        let frames = 20 * BLOCK as usize;
        let src = Rc::new(p.new_source(2, frames as i64));
        let mut d = disk(48);
        load(
            &mut d,
            src.id,
            &wave(frames, 333.3, 0.6, 0.0),
            Some(&wave(frames, 123.4, 0.5, 0.3)[..]),
        );
        let mut ids = p.next_clip;
        for i in 0..300i64 {
            let off = ((i * 7) % 20) * BLOCK + 50;
            let c = Clip::window(next_id(&mut ids), Rc::clone(&src), i * 100, off, 100);
            assert!(p.track_mut(0).unwrap().place(c, &mut ids));
        }
        p.next_clip = ids;
        let mut master = default_master();
        master[P_COMP_ON as usize] = 1.0;
        let job = build_job(&p, &master, &Request::new(JobKind::Song));
        let run = offline(&job, &d, RENDER_CHUNK);
        assert!(
            run.max_need > 2 && run.max_need <= CACHE_BLOCKS,
            "need {}",
            run.max_need
        );
        let lat = Master::new(RATE as f32).latency();
        let (tl, tr) = realtime(&p, Some(&master[..]), &d, None, 128, 30_000 + lat + RATE as usize);
        let n = run.l.len();
        assert!(n >= 30_000);
        assert!(same_bits(&run.l, &tl[lat..lat + n]) && same_bits(&run.rr, &tr[lat..lat + n]));
    }

    #[test]
    fn a_stem_ignores_mute_and_solo_and_is_mono_when_its_audio_is() {
        let (mut p, d) = fixture(0.5);
        let mut req = Request::new(JobKind::Track);
        req.tracks = 1 << 2;
        let job = build_job(&p, &default_master(), &req);
        assert!(!job.master && !job.tracks[0].mute);
        let run = offline(&job, &d, RENDER_CHUNK);
        assert_eq!((run.r.channels(), run.l.len()), (2, 30_000));
        assert!(run.l.iter().any(|v| *v != 0.0));

        p.track_mut(1).unwrap().set_pan(0.0);
        p.track_mut(0).unwrap().solo = true;
        req.tracks = 1 << 1;
        let job = build_job(&p, &default_master(), &req);
        let run = offline(&job, &d, 999);
        assert_eq!((run.r.channels(), run.l.len()), (1, 28_000));
        assert!(run.rr.is_empty());
        let mut alone = Project::new(RATE, 120.0);
        alone.tracks = vec![Rc::clone(&p.tracks[1])];
        let (ml, mr) = realtime(&alone, None, &d, Some((0, 28_000)), 128, 28_000);
        assert!(same_bits(&run.l, &ml) && same_bits(&ml, &mr));

        // send to sample: the selection mixed to one channel
        let mut req = Request::new(JobKind::Selection);
        req.tracks = 1;
        req.start = 1_000;
        req.len = 20_000;
        req.mono = true;
        let run = offline(&build_job(&p, &default_master(), &req), &d, RENDER_CHUNK);
        assert_eq!((run.r.channels(), run.l.len()), (1, 20_000));
        let mut first = Project::new(RATE, 120.0);
        first.tracks = vec![Rc::clone(&p.tracks[0])];
        let (ml, mr) = realtime(&first, None, &d, Some((1_000, 20_000)), 128, 20_000);
        let mixed: Vec<f32> = ml.iter().zip(&mr).map(|(a, b)| (a + b) * 0.5).collect();
        assert!(same_bits(&run.l, &mixed));
    }

    #[test]
    fn peak_and_columns_read_the_window_at_unity() {
        let (p, d) = fixture(0.9);
        let raw = wave(30_000, 97.0, 0.9, 0.1);
        let window = &raw[2_000..27_000];
        let clip = p.tracks[1].clips()[0].id;
        let mut req = Request::new(JobKind::Peak);
        req.tracks = 1 << 1;
        req.clips = vec![clip];
        req.start = 3_000;
        req.len = 25_000;
        let run = offline(&build_job(&p, &default_master(), &req), &d, RENDER_CHUNK);
        assert!(run.l.is_empty());
        let want = window.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert_eq!(run.r.peak(), want);

        req.kind = JobKind::Columns;
        req.columns = 100;
        let run = offline(&build_job(&p, &default_master(), &req), &d, RENDER_CHUNK);
        assert_eq!(run.r.column_count(), 100);
        let cols = run.r.columns();
        assert_eq!(cols.len(), 300);
        for k in 0..100 {
            let part = &window[k * 250..(k + 1) * 250];
            let min = part.iter().fold(f32::INFINITY, |m, v| m.min(*v));
            let max = part.iter().fold(f32::NEG_INFINITY, |m, v| m.max(*v));
            let rms = (part.iter().map(|v| *v as f64 * *v as f64).sum::<f64>() / 250.0).sqrt();
            assert_eq!((cols[3 * k], cols[3 * k + 1]), (min, max), "column {k}");
            assert!((cols[3 * k + 2] as f64 - rms).abs() < 1e-6);
        }

        req.columns = 7;
        req.len = 3;
        let run = offline(&build_job(&p, &default_master(), &req), &d, RENDER_CHUNK);
        let cols = run.r.columns();
        assert_eq!(cols.len(), 21);
        let empty: Vec<bool> = cols.chunks_exact(3).map(|c| c == [0.0; 3]).collect();
        assert_eq!(empty, [true, true, false, true, false, true, false]);
    }
}

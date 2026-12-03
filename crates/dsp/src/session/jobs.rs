//! Offline renders (bounce, freeze) as resumable jobs. A job owns a private engine loaded from a
//! copy of the session document; its sample pool shares the live pool's sample data
//! (copy-on-write), so starting, stepping or cancelling a job never changes the live session.

use super::pool::MAX_SAMPLE_FRAMES;
use super::{Frozen, PPQN};
use crate::BassSynthEngine;

pub const JOB_BLOCK: usize = 128;
pub const MAX_JOBS: usize = 4;
pub const JOB_BOUNCE: u32 = 0;
pub const JOB_FREEZE: u32 = 1;

pub struct RenderJob {
    id: u32,
    kind: u32,
    track: i32,
    bpm: f64,
    sr: f32,
    end_tick: f64,
    frames: usize,
    done: usize,
    off: Box<BassSynthEngine>,
    out: [Vec<f32>; 2],
}

#[derive(Default)]
pub struct RenderJobs {
    list: Vec<RenderJob>,
    next: u32,
}

impl RenderJob {
    pub fn finished(&self) -> bool {
        self.done >= self.frames
    }

    pub fn progress(&self) -> f64 {
        self.done as f64 / self.frames as f64
    }

    /// Renders whole blocks until at least `max_frames` more frames are done or the job ends.
    pub fn step(&mut self, max_frames: usize) -> f64 {
        let (mut l, mut r) = ([0.0_f32; JOB_BLOCK], [0.0_f32; JOB_BLOCK]);
        let mut budget = 0;
        while budget < max_frames && self.done < self.frames {
            let n = JOB_BLOCK.min(self.frames - self.done);
            self.off.process_block(&mut l[..n], &mut r[..n]);
            self.out[0].extend_from_slice(&l[..n]);
            self.out[1].extend_from_slice(&r[..n]);
            self.done += n;
            budget += n;
            let s = &mut self.off.session;
            if s.playing() && s.position() >= self.end_tick {
                s.stop();
            }
        }
        self.progress()
    }
}

impl BassSynthEngine {
    fn render_job(&mut self, kind: u32, track: i32, start: f64, end: f64, tail_s: f64) -> Option<RenderJob> {
        if !(start.is_finite() && end.is_finite() && end > start && tail_s.is_finite()) {
            return None;
        }
        if track >= 0 && self.session.tracks.get(track as usize).map_or(true, |t| !t.used) {
            return None;
        }
        let sr = self.sample_rate;
        let bpm = self.bpm as f64;
        let secs = (end - start) / PPQN * 60.0 / bpm + tail_s.clamp(0.0, 60.0);
        let frames = ((secs * sr as f64).ceil() as usize).min(MAX_SAMPLE_FRAMES);
        if frames == 0 {
            return None;
        }
        let mut off = Box::new(BassSynthEngine::new(sr));
        off.import_patch(&self.export_patch());
        off.bpm = self.bpm;
        off.voice_only = track >= 0;
        let doc = self.session.save();
        off.session.pool = self.session.pool.share();
        if !off.session.load(&doc) {
            return None;
        }
        let s = &mut off.session;
        if track > 0 {
            if let Some(t) = s.tracks.get_mut(track as usize) {
                t.frozen = None;
            }
        }
        s.loop_on = false;
        s.seek(start);
        s.play();
        if track >= 0 {
            s.capture = Some((track as usize, Vec::with_capacity(frames * 2 + 2)));
        }
        Some(RenderJob { id: 0, kind, track, bpm, sr, end_tick: end, frames, done: 0, off, out: [Vec::with_capacity(frames), Vec::with_capacity(frames)] })
    }

    fn freeze_job(&mut self, track: usize, tail_s: f64) -> Option<RenderJob> {
        if track == 0 || self.session.tracks.get(track).map_or(true, |t| !t.used || t.frozen.is_some()) {
            return None;
        }
        let end = self.session.arrangement_end(Some(track)).max(PPQN);
        self.render_job(JOB_FREEZE, track as i32, 0.0, end, tail_s)
    }

    /// Places a finished job's audio in a new stereo pool sample; a freeze job also freezes its
    /// track with it. Returns the sample id or -1.
    fn commit_job(&mut self, mut job: RenderJob) -> i32 {
        if !job.finished() {
            return -1;
        }
        if job.kind == JOB_FREEZE {
            let t = job.track as usize;
            if self.session.tracks.get(t).map_or(true, |t| !t.used || t.frozen.is_some()) {
                return -1;
            }
        }
        let frames = job.frames;
        if let Some((_, buf)) = job.off.session.capture.take() {
            for (i, pair) in buf.chunks_exact(2).enumerate().take(frames) {
                job.out[0][i] = pair[0];
                job.out[1][i] = pair[1];
            }
        }
        let id = self.session.pool.alloc(frames, 2, job.sr);
        if id < 0 {
            return -1;
        }
        self.session.pool.write(id as usize, 0, 0, &job.out[0]);
        self.session.pool.write(id as usize, 1, 0, &job.out[1]);
        if job.kind == JOB_FREEZE {
            let t = &mut self.session.tracks[job.track as usize];
            t.frozen = Some(Frozen { sample: id, bpm: job.bpm });
            t.inst_panic();
            if let Some(e) = &mut t.synth {
                e.all_notes_off();
            }
            t.n_active = 0;
            self.session.touch();
        }
        id
    }

    /// Starts a render job: `kind` JOB_BOUNCE renders [start, end) ticks plus `tail_s` (track -1 the
    /// whole arrangement through the master stage, else that track after its inserts, before its
    /// fader); JOB_FREEZE renders track 1..=7 from tick 0 to its last placement plus `tail_s`.
    /// Returns the job id (> 0) or -1.
    pub fn job_start(&mut self, kind: u32, track: i32, start: f64, end: f64, tail_s: f64) -> i32 {
        if self.jobs.list.len() >= MAX_JOBS {
            return -1;
        }
        let job = match kind {
            JOB_BOUNCE => self.render_job(JOB_BOUNCE, track, start, end, tail_s),
            JOB_FREEZE if track >= 0 => self.freeze_job(track as usize, tail_s),
            _ => None,
        };
        let Some(mut job) = job else { return -1 };
        self.jobs.next = (self.jobs.next % i32::MAX as u32) + 1;
        job.id = self.jobs.next;
        self.jobs.list.push(job);
        self.jobs.next as i32
    }

    fn job_mut(&mut self, id: u32) -> Option<&mut RenderJob> {
        self.jobs.list.iter_mut().find(|j| j.id == id)
    }

    /// Renders up to `max_frames` more frames (whole blocks) of a job; returns its progress 0..1 or -1.
    pub fn job_step(&mut self, id: u32, max_frames: usize) -> f64 {
        self.job_mut(id).map_or(-1.0, |j| j.step(max_frames))
    }

    pub fn job_progress(&self, id: u32) -> f64 {
        self.jobs.list.iter().find(|j| j.id == id).map_or(-1.0, |j| j.progress())
    }

    /// -1 no such job, 0 rendering, 1 rendered (ready to take).
    pub fn job_state(&self, id: u32) -> i32 {
        self.jobs.list.iter().find(|j| j.id == id).map_or(-1, |j| j.finished() as i32)
    }

    /// Kind of a job (JOB_BOUNCE, JOB_FREEZE) or -1.
    pub fn job_kind(&self, id: u32) -> i32 {
        self.jobs.list.iter().find(|j| j.id == id).map_or(-1, |j| j.kind as i32)
    }

    pub fn job_cancel(&mut self, id: u32) -> bool {
        let n = self.jobs.list.len();
        self.jobs.list.retain(|j| j.id != id);
        self.jobs.list.len() != n
    }

    /// Commits a rendered job (see `commit_job`) and ends it. An unfinished job is kept; -1.
    pub fn job_take(&mut self, id: u32) -> i32 {
        let Some(i) = self.jobs.list.iter().position(|j| j.id == id && j.finished()) else { return -1 };
        let job = self.jobs.list.remove(i);
        self.commit_job(job)
    }

    /// Renders [start, end) ticks plus `tail_s` seconds offline into a new stereo pool sample
    /// (a bounce job run to completion). Returns the sample id.
    pub fn bounce(&mut self, track: i32, start: f64, end: f64, tail_s: f64) -> i32 {
        let Some(mut job) = self.render_job(JOB_BOUNCE, track, start, end, tail_s) else { return -1 };
        job.step(usize::MAX);
        self.commit_job(job)
    }

    /// Freezes track 1..=7: bounces it from tick 0 to its last placement plus `tail_s`, then
    /// plays that bounce while its instrument and inserts sleep. Returns the bounce sample id.
    pub fn freeze_track(&mut self, track: usize, tail_s: f64) -> i32 {
        let Some(mut job) = self.freeze_job(track, tail_s) else { return -1 };
        job.step(usize::MAX);
        self.commit_job(job)
    }
}

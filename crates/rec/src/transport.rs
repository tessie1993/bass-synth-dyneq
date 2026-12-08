//! The real-time half of the recorder: transport state machine, sample-accurate loop wrap, takes
//! written into the pool, live clips for loop passes, metronome and count-in. It drives the mixer
//! and the master; message handlers may allocate, process() and the event calls never do.

use crate::master::Master;
use crate::meter::TELE_LEN;
use crate::mixer::Mixer;
use crate::pool::{Pool, TakeStop, TakeWriter, MAX_SOURCE_BLOCKS, STAT_CAP, STAT_FREE, STAT_TOTAL, SUM_LEN};
use crate::{beat_frame, fade_gain, Segment, BLOCK_FRAMES, MAX_SECONDS, MAX_TRACKS};

pub const MAX_FRAMES: usize = 2_048;
pub const TELE_FLOATS: usize = 64;
pub const EVENT_FIELDS: usize = 8;
pub const EVENT_CAP: usize = 64;
pub const POOL_LOW: usize = 32;

pub const OUT_AUDIO: u32 = 1;
pub const OUT_EVENTS: u32 = 2;

/// Event kinds of `event_take`, with their fields (`event_field`):
///   EV_BLOCK   source, index, frames, ch_mask; PCM at `event_pcm`, summary at `event_sum`
///   EV_PASS    source, track, start, offset, length, pass
///   EV_STOPPED source, frames, reason (STOP_*), start, first target, passes sent
///   EV_LOW     free blocks, total blocks, cap
///   EV_NONE    while recording: source, block index, frames in that block; its provisional
///              summary at `event_sum`
pub const EV_NONE: u32 = 0;
pub const EV_BLOCK: u32 = 1;
pub const EV_PASS: u32 = 2;
pub const EV_STOPPED: u32 = 3;
pub const EV_LOW: u32 = 4;

pub const STOP_USER: u32 = 0;
pub const STOP_POOL: u32 = 1;
pub const STOP_TIMELINE: u32 = 2;
pub const STOP_TARGETS: u32 = 3;
pub const STOP_SOURCE: u32 = 4;

/// Track fields beyond the mixer's 0..3 (gain, pan, mute, solo).
pub const FIELD_INPUT: u32 = 4;
pub const FIELD_MONITOR: u32 = 5;
pub const INPUT_SYNTH: u8 = 0;
pub const INPUT_AUDIO: u8 = 1;

pub const OPT_MASTER: u32 = 0;
pub const OPT_SYNC: u32 = 1;
pub const OPT_METRONOME: u32 = 2;
pub const OPT_CLICK_LEVEL: u32 = 3;
pub const OPT_INPUT_LATENCY: u32 = 4;

pub const STATE_IDLE: u32 = 0;
pub const STATE_COUNT_IN: u32 = 1;
pub const STATE_PLAYING: u32 = 2;
pub const STATE_RECORDING: u32 = 3;
pub const STATE_STOPPING: u32 = 4;

/// Telemetry slots of `write_tele`: positions in frames, track peaks linear, then the master
/// meter block in meter::TELE_SLOTS order.
pub const T_STATE: usize = 0;
pub const T_POS: usize = 1;
pub const T_TAKE_SOURCE: usize = 2;
pub const T_TAKE_FRAMES: usize = 3;
pub const T_PASS: usize = 4;
pub const T_LOOP_PASS: usize = 5;
pub const T_LOOP_END: usize = 6;
pub const T_COUNT_IN: usize = 7;
pub const T_RUNS: usize = 8;
pub const T_POOL_TOTAL: usize = 9;
pub const T_POOL_FREE: usize = 10;
pub const T_POOL_CAP: usize = 11;
pub const T_MASTER: usize = 12;
pub const T_DROPPED: usize = 13;
pub const T_LIVE: usize = 14;
pub const T_INPUT_LATENCY: usize = 15;
pub const T_TRACK_PEAK: usize = 16;
pub const T_METER: usize = T_TRACK_PEAK + MAX_TRACKS;

pub const BEATS_PER_BAR: i64 = 4;
const CLICK_SECONDS: f64 = 0.025;
const CLICK_ATTACK: usize = 8;
const CLICK_HI_HZ: f64 = 1_760.0;
const CLICK_LO_HZ: f64 = 880.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Idle,
    CountIn,
    Rolling,
    Stopping,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Event {
    pub kind: u32,
    pub f: [f64; EVENT_FIELDS],
}

const NO_EVENT: Event = Event {
    kind: EV_NONE,
    f: [0.0; EVENT_FIELDS],
};

#[derive(Clone, Debug)]
struct Take {
    writer: TakeWriter,
    start: i64,
    targets: [usize; MAX_TRACKS],
    n_targets: usize,
    pass: usize,
    pass_start: i64,
    pass_off: i64,
    looped: bool,
    passes: u32,
    from_input: bool,
}

/// Record targets: track numbers 0..7, four bits each, lowest nibble first. Targets only ever
/// ascend, so the list ends at the first nibble that is not a higher track (0 or F padding).
pub fn parse_targets(targets: u32) -> ([usize; MAX_TRACKS], usize) {
    let mut list = [0usize; MAX_TRACKS];
    let mut n = 0;
    for i in 0..MAX_TRACKS {
        let t = ((targets >> (4 * i)) & 0xF) as usize;
        if t >= MAX_TRACKS || (n > 0 && t <= list[n - 1]) {
            break;
        }
        list[n] = t;
        n += 1;
    }
    (list, n)
}

/// A frame position from the ABI's f64.
pub fn frame_of(v: f64) -> i64 {
    if v.is_finite() {
        v.round().clamp(0.0, 1e15) as i64
    } else {
        0
    }
}

fn live_segment(source: u32, start: i64, off: i64, len: i64) -> Segment {
    Segment {
        start,
        len,
        src_off: off,
        source,
        gain: 1.0,
        fade_in: 0,
        fade_out: 0,
        flags: 0,
    }
}

fn click_table(rate: f64, hz: f64) -> Vec<f32> {
    let n = ((CLICK_SECONDS * rate).round() as usize).max(CLICK_ATTACK + 1);
    (0..n)
        .map(|k| {
            let attack = if k < CLICK_ATTACK {
                fade_gain(k as i64, CLICK_ATTACK as i64) as f64
            } else {
                1.0
            };
            let decay = (1.0 - k as f64 / n as f64).powi(3);
            ((std::f64::consts::TAU * hz * k as f64 / rate).sin() * attack * decay) as f32
        })
        .collect()
}

pub struct Transport {
    rate: f64,
    bpm: f64,
    synth_running: bool,
    synth_started: bool,
    synth_cmd: Option<bool>,
    pool: Pool,
    mixer: Mixer,
    master: Master,
    state: State,
    pos: i64,
    stop_pos: i64,
    timeline_end: i64,
    loop_start: f64,
    loop_len: f64,
    pass_k: u64,
    take: Option<Take>,
    count_total: i64,
    count_done: i64,
    trim: Option<u32>,
    input: [u8; MAX_TRACKS],
    monitor: [bool; MAX_TRACKS],
    sync: bool,
    metronome: bool,
    click_level: f32,
    input_latency: f32,
    master_on: bool,
    master_mix: f32,
    click_hi: Vec<f32>,
    click_lo: Vec<f32>,
    click: Option<(bool, usize)>,
    out_l: Vec<f32>,
    out_r: Vec<f32>,
    wet_l: Vec<f32>,
    wet_r: Vec<f32>,
    click_buf: Vec<f32>,
    events: [Event; EVENT_CAP],
    ev_head: usize,
    ev_len: usize,
    dropped: u32,
    taken: Event,
    ev_frames: usize,
    ev_two: bool,
    ev_pcm: Vec<f32>,
    ev_sum: Vec<i16>,
    low_sent: bool,
    runs: u64,
}

impl Transport {
    pub fn new(rate: f64, cap_blocks: usize) -> Transport {
        let rate = if rate.is_finite() && rate >= 1_000.0 {
            rate
        } else {
            48_000.0
        };
        Transport {
            rate,
            bpm: 120.0,
            synth_running: false,
            synth_started: false,
            synth_cmd: None,
            pool: Pool::new(cap_blocks),
            mixer: Mixer::new(rate),
            master: Master::new(rate as f32),
            state: State::Idle,
            pos: 0,
            stop_pos: 0,
            timeline_end: (MAX_SECONDS as f64 * rate).round() as i64,
            loop_start: 0.0,
            loop_len: 0.0,
            pass_k: 0,
            take: None,
            count_total: 0,
            count_done: 0,
            trim: None,
            input: [INPUT_SYNTH; MAX_TRACKS],
            monitor: [false; MAX_TRACKS],
            sync: true,
            metronome: false,
            click_level: 0.5,
            input_latency: 0.0,
            master_on: false,
            master_mix: 0.0,
            click_hi: click_table(rate, CLICK_HI_HZ),
            click_lo: click_table(rate, CLICK_LO_HZ),
            click: None,
            out_l: vec![0.0; MAX_FRAMES],
            out_r: vec![0.0; MAX_FRAMES],
            wet_l: vec![0.0; MAX_FRAMES],
            wet_r: vec![0.0; MAX_FRAMES],
            click_buf: vec![0.0; MAX_FRAMES],
            events: [NO_EVENT; EVENT_CAP],
            ev_head: 0,
            ev_len: 0,
            dropped: 0,
            taken: NO_EVENT,
            ev_frames: 0,
            ev_two: false,
            ev_pcm: vec![0.0; 2 * BLOCK_FRAMES],
            ev_sum: vec![0; SUM_LEN],
            low_sent: false,
            runs: 0,
        }
    }

    pub fn rate(&self) -> f64 {
        self.rate
    }

    pub fn state(&self) -> State {
        self.state
    }

    pub fn state_code(&self) -> u32 {
        match self.state {
            State::Idle => STATE_IDLE,
            State::CountIn => STATE_COUNT_IN,
            State::Rolling if self.take.is_some() => STATE_RECORDING,
            State::Rolling => STATE_PLAYING,
            State::Stopping => STATE_STOPPING,
        }
    }

    pub fn recording(&self) -> bool {
        self.take.is_some()
    }

    /// The playhead; while the stop fade runs it stays where stop was pressed.
    pub fn pos(&self) -> i64 {
        if self.state == State::Stopping {
            self.stop_pos
        } else {
            self.pos
        }
    }

    pub fn loop_pass(&self) -> u64 {
        self.pass_k
    }

    pub fn pool(&self) -> &Pool {
        &self.pool
    }

    pub fn pool_mut(&mut self) -> &mut Pool {
        &mut self.pool
    }

    pub fn mixer(&self) -> &Mixer {
        &self.mixer
    }

    pub fn master(&self) -> &Master {
        &self.master
    }

    pub fn out(&self, ch: usize) -> &[f32] {
        if ch == 0 {
            &self.out_l
        } else {
            &self.out_r
        }
    }

    /// The synth's tempo and whether its pattern transport runs, given before each call.
    pub fn set_synth(&mut self, bpm: f64, running: bool) {
        if bpm.is_finite() {
            self.bpm = bpm.clamp(20.0, 999.0);
        }
        self.synth_running = running;
    }

    /// Some(on) once when the synth's pattern transport must be started or stopped now.
    pub fn take_synth_cmd(&mut self) -> Option<bool> {
        self.synth_cmd.take()
    }

    /// True while process() must be called.
    pub fn live(&self) -> bool {
        self.ev_len > 0 || self.makes_audio()
    }

    fn makes_audio(&self) -> bool {
        self.state != State::Idle || self.master_on || self.master_mix > 0.0 || self.click.is_some()
    }

    pub fn set_playlist(&mut self, track: usize, bytes: &[u8]) -> bool {
        self.housekeep();
        let ok = self.mixer.set_playlist(track, bytes);
        if ok && self.take.is_none() {
            self.mixer.set_suppress(track, None);
        }
        ok
    }

    pub fn set_track(&mut self, track: usize, field: u32, value: f32) -> bool {
        if track >= MAX_TRACKS || !value.is_finite() {
            return false;
        }
        match field {
            FIELD_INPUT => {
                self.input[track] = if value >= 0.5 { INPUT_AUDIO } else { INPUT_SYNTH };
                true
            }
            FIELD_MONITOR => {
                self.monitor[track] = value >= 0.5;
                true
            }
            _ => self.mixer.set_track(track, field, value),
        }
    }

    pub fn set_master(&mut self, id: u32, value: f32) {
        self.master.set(id, value);
    }

    pub fn set_option(&mut self, id: u32, value: f32) -> bool {
        if !value.is_finite() {
            return false;
        }
        match id {
            OPT_MASTER => {
                let on = value >= 0.5;
                if on && !self.master_on && self.master_mix == 0.0 {
                    self.master.reset();
                }
                self.master_on = on;
            }
            OPT_SYNC => self.sync = value >= 0.5,
            OPT_METRONOME => self.metronome = value >= 0.5,
            OPT_CLICK_LEVEL => self.click_level = value.clamp(0.0, 1.0),
            OPT_INPUT_LATENCY => self.input_latency = value.max(0.0),
            _ => return false,
        }
        true
    }

    /// Loop region in frames; a length below one frame turns it off. Ignored while a take runs.
    pub fn set_loop(&mut self, start: f64, len: f64) {
        if self.take.is_some() {
            return;
        }
        let ok = start.is_finite()
            && len.is_finite()
            && start >= 0.0
            && len >= 1.0
            && start + len <= self.timeline_end as f64;
        if ok {
            self.loop_start = start;
            self.loop_len = len;
        } else {
            self.loop_start = 0.0;
            self.loop_len = 0.0;
        }
        self.pass_k = 0;
        self.sync_loop();
    }

    fn loop_s(&self) -> i64 {
        self.loop_start.round() as i64
    }

    /// End of the current loop pass. Pass k is round(start + (k+1) len) - round(start + k len)
    /// frames long, so the loop never drifts against the synth's clock.
    pub fn pass_end(&self) -> Option<i64> {
        if self.loop_len <= 0.0 {
            return None;
        }
        let k = self.pass_k as f64;
        let a = (self.loop_start + k * self.loop_len).round();
        let b = (self.loop_start + (k + 1.0) * self.loop_len).round();
        Some(self.loop_s() + (b - a) as i64)
    }

    fn sync_loop(&mut self) {
        match self.pass_end() {
            Some(e) => self.mixer.set_loop(self.loop_s(), e),
            None => self.mixer.set_loop(0, 0),
        }
    }

    fn start_synth(&mut self) {
        if self.sync && !self.synth_running && !self.synth_started {
            self.synth_cmd = Some(true);
            self.synth_started = true;
            self.synth_running = true;
        }
    }

    fn stop_synth(&mut self) {
        if self.synth_started {
            self.synth_cmd = Some(false);
            self.synth_started = false;
            self.synth_running = false;
        }
    }

    // What a take that ended inside process() leaves for the next message handler.
    fn housekeep(&mut self) {
        if let Some(id) = self.trim.take() {
            let empty = self.pool.source(id).is_some_and(|s| s.frames() == 0);
            if empty {
                self.pool.source_free(id);
            } else {
                self.pool.source_trim(id);
            }
        }
    }

    pub fn pool_reserve(&mut self, blocks: usize) -> usize {
        self.housekeep();
        self.low_sent = false;
        self.pool.reserve(blocks)
    }

    pub fn play(&mut self, pos: i64) {
        self.housekeep();
        let pos = pos.clamp(0, self.timeline_end);
        match self.state {
            State::CountIn => {}
            State::Rolling => self.seek(pos),
            State::Idle | State::Stopping => {
                self.pos = pos;
                self.begin_roll();
            }
        }
    }

    fn begin_roll(&mut self) {
        self.pass_k = 0;
        self.sync_loop();
        self.mixer.start(self.pos);
        self.state = State::Rolling;
        self.start_synth();
    }

    /// A jump while playing: the mixer fades the old position out and the new one in.
    pub fn seek(&mut self, pos: i64) {
        if self.take.is_some() {
            return;
        }
        let pos = pos.clamp(0, self.timeline_end);
        match self.state {
            State::Rolling => {
                self.pos = pos;
                self.pass_k = 0;
                self.sync_loop();
            }
            State::Stopping => self.stop_pos = pos,
            State::Idle | State::CountIn => self.pos = pos,
        }
    }

    pub fn stop(&mut self) {
        match self.state {
            State::Idle | State::Stopping => {}
            State::CountIn => {
                self.end_take(STOP_USER);
                self.state = State::Idle;
                self.stop_synth();
            }
            State::Rolling => {
                self.end_take(STOP_USER);
                self.begin_stop();
            }
        }
        self.housekeep();
    }

    fn begin_stop(&mut self) {
        self.stop_pos = self.pos;
        self.mixer.stop();
        self.state = State::Stopping;
        self.stop_synth();
    }

    /// Starts a take into pool source `source` on `targets` (see parse_targets). While playing
    /// the take starts with the next block at the current position, and `pos` and the count-in
    /// are ignored. Returns false when nothing was started.
    pub fn record(&mut self, pos: i64, source: u32, count_in_beats: f64, targets: u32) -> bool {
        self.housekeep();
        if self.take.is_some() || self.state == State::CountIn {
            return false;
        }
        let (list, n) = parse_targets(targets);
        if n == 0 {
            return false;
        }
        let rolling = self.state == State::Rolling;
        let start = if rolling {
            self.pos
        } else {
            pos.clamp(0, self.timeline_end)
        };
        if start >= self.timeline_end {
            return false;
        }
        if !rolling {
            self.pos = start;
            self.pass_k = 0;
            self.sync_loop();
        }
        let end = self.pass_end();
        let looped = end.is_some_and(|e| start < e);
        // the block table covers every frame the take can reach
        let span = match end {
            Some(e) if looped => (e - start) + (n as i64 - 1) * (self.loop_len.ceil() as i64 + 1),
            _ => self.timeline_end - start,
        };
        let cap = (self.pool.stat(STAT_CAP) as usize).max(1);
        let blocks = (span.max(1) as usize)
            .div_ceil(BLOCK_FRAMES)
            .min(MAX_SOURCE_BLOCKS)
            .min(cap);
        if !self.pool.source_new(source, 2, blocks) {
            return false;
        }
        let count = if rolling || count_in_beats.is_nan() || count_in_beats <= 0.0 {
            0
        } else {
            beat_frame(count_in_beats.min(64.0), self.bpm, self.rate).max(0)
        };
        self.take = Some(Take {
            writer: TakeWriter::new(source),
            start,
            targets: list,
            n_targets: n,
            pass: 0,
            pass_start: start,
            pass_off: 0,
            looped,
            passes: 0,
            from_input: self.input[list[0]] == INPUT_AUDIO,
        });
        self.mixer.set_suppress(list[0], Some(start));
        self.low_sent = false;
        if !rolling {
            if count > 0 {
                if self.state == State::Stopping {
                    self.mixer.halt();
                }
                self.count_total = count;
                self.count_done = 0;
                self.state = State::CountIn;
            } else {
                self.begin_roll();
            }
        }
        true
    }

    /// Drops the live clips; once no take runs, also the silencing under the first target.
    pub fn live_clear(&mut self) {
        self.housekeep();
        self.mixer.live_clear();
        if self.take.is_none() {
            for t in 0..MAX_TRACKS {
                self.mixer.set_suppress(t, None);
            }
        }
    }

    fn push_event(&mut self, kind: u32, f: [f64; EVENT_FIELDS]) {
        if self.ev_len >= EVENT_CAP {
            self.dropped = self.dropped.saturating_add(1);
            return;
        }
        let i = (self.ev_head + self.ev_len) % EVENT_CAP;
        self.events[i] = Event { kind, f };
        self.ev_len += 1;
    }

    fn push_block(&mut self, source: u32, index: usize) {
        self.push_event(EV_BLOCK, [source as f64, index as f64, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
    }

    fn push_pass(&mut self, source: u32, track: usize, start: i64, off: i64, len: i64, pass: usize) {
        self.mixer.live_add(track, live_segment(source, start, off, len));
        let f = [
            source as f64,
            track as f64,
            start as f64,
            off as f64,
            len as f64,
            pass as f64,
            0.0,
            0.0,
        ];
        self.push_event(EV_PASS, f);
    }

    fn end_take(&mut self, reason: u32) {
        let Some(mut t) = self.take.take() else {
            return;
        };
        let source = t.writer.source();
        let frames = t.writer.frames();
        if t.looped && t.pass < t.n_targets {
            let len = frames - t.pass_off;
            if len > 0 {
                self.push_pass(source, t.targets[t.pass], t.pass_start, t.pass_off, len, t.pass);
                t.passes += 1;
            }
        }
        if let Some(index) = t.writer.finish(&mut self.pool) {
            self.push_block(source, index);
        }
        let f = [
            source as f64,
            frames as f64,
            reason as f64,
            t.start as f64,
            t.targets[0] as f64,
            t.passes as f64,
            0.0,
            0.0,
        ];
        self.push_event(EV_STOPPED, f);
        self.trim = Some(source);
    }

    // At a wrap the finished pass becomes a live clip on its target; the take runs on into the
    // next target, or ends when there is none.
    fn pass_done(&mut self) {
        let s = self.loop_s();
        let (source, track, start, off, len, pass, exhausted) = match self.take.as_mut() {
            Some(t) if t.looped => {
                let frames = t.writer.frames();
                let done = (
                    t.writer.source(),
                    t.targets[t.pass.min(MAX_TRACKS - 1)],
                    t.pass_start,
                    t.pass_off,
                    frames - t.pass_off,
                    t.pass,
                );
                if done.4 > 0 {
                    t.passes += 1;
                }
                t.pass += 1;
                t.pass_start = s;
                t.pass_off = frames;
                (done.0, done.1, done.2, done.3, done.4, done.5, t.pass >= t.n_targets)
            }
            _ => return,
        };
        if len > 0 {
            self.push_pass(source, track, start, off, len, pass);
        }
        if exhausted {
            self.end_take(STOP_TARGETS);
        }
    }

    fn wrap(&mut self) {
        let s = self.loop_s();
        // A zero-frame call lets the mixer see the wrap against the bounds of the pass that just
        // ended; the next pass may be a frame longer or shorter.
        self.mixer.render(&self.pool, s, 0, &mut [], &mut []);
        self.pass_done();
        self.pass_k += 1;
        self.pos = s;
        self.sync_loop();
    }

    fn record_segment(&mut self, l: &[f32], r: &[f32]) {
        let (rep, source) = match self.take.as_mut() {
            Some(t) => (t.writer.write_planar(&mut self.pool, l, r), t.writer.source()),
            None => return,
        };
        for i in 0..rep.done_count {
            self.push_block(source, rep.done_from + i);
        }
        let free = self.pool.stat(STAT_FREE) as usize;
        if free < POOL_LOW {
            if !self.low_sent {
                self.low_sent = true;
                let total = self.pool.stat(STAT_TOTAL) as f64;
                let cap = self.pool.stat(STAT_CAP) as f64;
                self.push_event(EV_LOW, [free as f64, total, cap, 0.0, 0.0, 0.0, 0.0, 0.0]);
            }
        } else {
            self.low_sent = false;
        }
        if let Some(stop) = rep.stop {
            let reason = match stop {
                TakeStop::PoolEmpty => STOP_POOL,
                TakeStop::TableFull => STOP_TIMELINE,
                TakeStop::NoSource => STOP_SOURCE,
                TakeStop::Ended => STOP_USER,
            };
            self.end_take(reason);
        }
    }

    fn take_from_input(&self) -> bool {
        self.take.as_ref().is_some_and(|t| t.from_input)
    }

    fn monitoring(&self) -> bool {
        (0..MAX_TRACKS).any(|t| self.monitor[t] && self.input[t] == INPUT_AUDIO)
    }

    fn event_flag(&self) -> u32 {
        if self.ev_len > 0 {
            OUT_EVENTS
        } else {
            0
        }
    }

    /// One block, called after the engine's: `synth` is its output, `input` the audio input when
    /// connected. Returns OUT_AUDIO when out() holds the block to play, OUT_EVENTS when events
    /// wait.
    pub fn process(&mut self, synth_l: &[f32], synth_r: &[f32], input: Option<(&[f32], &[f32])>, frames: usize) -> u32 {
        self.runs = self.runs.wrapping_add(1);
        let n = frames.min(MAX_FRAMES).min(synth_l.len()).min(synth_r.len());
        if n == 0 || !self.makes_audio() {
            return self.event_flag();
        }
        let synth_l = &synth_l[..n];
        let synth_r = &synth_r[..n];
        let input = match input {
            Some((a, b)) if a.len() >= n && b.len() >= n => Some((&a[..n], &b[..n])),
            _ => None,
        };
        self.out_l[..n].fill(0.0);
        self.out_r[..n].fill(0.0);
        self.click_buf[..n].fill(0.0);
        match self.state {
            State::Idle => self.click_render(0, n),
            State::CountIn => self.count_in_block(n),
            State::Rolling | State::Stopping => self.roll_block(synth_l, synth_r, input, n),
        }
        self.finish_block(synth_l, synth_r, input, n);
        OUT_AUDIO | self.event_flag()
    }

    // Splits the block at a loop wrap and at the timeline end; records, mixes and clicks each part.
    fn roll_block(&mut self, synth_l: &[f32], synth_r: &[f32], input: Option<(&[f32], &[f32])>, n: usize) {
        let mut done = 0;
        while done < n {
            let rolling = self.state == State::Rolling;
            let mut m = n - done;
            if rolling {
                if self.pos >= self.timeline_end {
                    self.end_take(STOP_TIMELINE);
                    self.begin_stop();
                    continue;
                }
                m = m.min((self.timeline_end - self.pos) as usize);
                if let Some(e) = self.pass_end() {
                    if self.pos < e {
                        m = m.min((e - self.pos) as usize);
                    }
                }
                if self.take.is_some() {
                    let (l, r) = match (input, self.take_from_input()) {
                        (Some((a, b)), true) => (&a[done..done + m], &b[done..done + m]),
                        _ => (&synth_l[done..done + m], &synth_r[done..done + m]),
                    };
                    self.record_segment(l, r);
                }
            }
            let p = self.pos;
            self.mixer.render(
                &self.pool,
                p,
                m,
                &mut self.out_l[done..done + m],
                &mut self.out_r[done..done + m],
            );
            if rolling {
                self.click_beats(p, done, m);
            } else {
                self.click_render(done, done + m);
            }
            self.pos = p + m as i64;
            done += m;
            if rolling && self.state == State::Rolling && self.pass_end() == Some(self.pos) {
                self.wrap();
            }
            if self.state == State::Stopping && !self.mixer.running() {
                self.state = State::Idle;
                self.pos = self.stop_pos;
                self.click_render(done, n);
                break;
            }
        }
    }

    // The count-in is lengthened to the end of the block it ends in, so the take and the synth's
    // pattern both start on the next block boundary.
    fn count_in_block(&mut self, n: usize) {
        let done = self.count_done;
        let total = self.count_total;
        let end = done + n as i64;
        let mut cur = 0;
        let mut b = self.first_beat(done);
        loop {
            let f = beat_frame(b as f64, self.bpm, self.rate);
            if f >= total || f >= end {
                break;
            }
            let at = (f - done) as usize;
            self.click_render(cur, at);
            self.click = Some((b % BEATS_PER_BAR == 0, 0));
            cur = at;
            b += 1;
        }
        self.click_render(cur, n);
        self.count_done = end;
        if total <= end {
            self.begin_roll();
        }
    }

    fn first_beat(&self, from: i64) -> i64 {
        let mut b = (from as f64 * self.bpm / (60.0 * self.rate)).floor().max(0.0) as i64;
        while beat_frame(b as f64, self.bpm, self.rate) < from {
            b += 1;
        }
        b
    }

    fn click_beats(&mut self, p: i64, off: usize, m: usize) {
        let mut cur = off;
        if self.metronome {
            let end = p + m as i64;
            let mut b = self.first_beat(p);
            loop {
                let f = beat_frame(b as f64, self.bpm, self.rate);
                if f >= end {
                    break;
                }
                let at = off + (f - p) as usize;
                self.click_render(cur, at);
                self.click = Some((b % BEATS_PER_BAR == 0, 0));
                cur = at;
                b += 1;
            }
        }
        self.click_render(cur, off + m);
    }

    fn click_render(&mut self, from: usize, to: usize) {
        let Some((hi, mut k)) = self.click else {
            return;
        };
        let tab = if hi { &self.click_hi } else { &self.click_lo };
        let level = self.click_level;
        let to = to.min(self.click_buf.len());
        for i in from..to {
            match tab.get(k) {
                Some(v) => {
                    self.click_buf[i] += *v * level;
                    k += 1;
                }
                None => break,
            }
        }
        self.click = if k < tab.len() { Some((hi, k)) } else { None };
    }

    // Synth (and monitored input) onto the mix, the master when active, then the clicks, which
    // are never recorded.
    fn finish_block(&mut self, synth_l: &[f32], synth_r: &[f32], input: Option<(&[f32], &[f32])>, n: usize) {
        for i in 0..n {
            self.out_l[i] += synth_l[i];
            self.out_r[i] += synth_r[i];
        }
        if self.monitoring() {
            if let Some((a, b)) = input {
                for i in 0..n {
                    self.out_l[i] += a[i];
                    self.out_r[i] += b[i];
                }
            }
        }
        let target = if self.master_on { 1.0 } else { 0.0 };
        let from = self.master_mix;
        if from > 0.0 || target > 0.0 {
            self.wet_l[..n].copy_from_slice(&self.out_l[..n]);
            self.wet_r[..n].copy_from_slice(&self.out_r[..n]);
            self.master.process(&mut self.wet_l[..n], &mut self.wet_r[..n]);
            if from == target {
                self.out_l[..n].copy_from_slice(&self.wet_l[..n]);
                self.out_r[..n].copy_from_slice(&self.wet_r[..n]);
            } else {
                // switching the master either way is a one-block cross-fade
                let step = (target - from) / n as f32;
                for i in 0..n {
                    let g = if i + 1 == n {
                        target
                    } else {
                        from + step * (i + 1) as f32
                    };
                    self.out_l[i] += (self.wet_l[i] - self.out_l[i]) * g;
                    self.out_r[i] += (self.wet_r[i] - self.out_r[i]) * g;
                }
            }
            self.master_mix = target;
        }
        for i in 0..n {
            let c = self.click_buf[i];
            self.out_l[i] += c;
            self.out_r[i] += c;
        }
    }

    /// Takes the oldest event and returns its kind; see EV_* for the fields.
    pub fn event_take(&mut self) -> u32 {
        self.ev_frames = 0;
        self.ev_two = false;
        if self.ev_len == 0 {
            self.taken = NO_EVENT;
            let live = self
                .take
                .as_ref()
                .map(|t| (t.writer.source(), t.writer.frames().max(0) as usize));
            match live {
                Some((source, frames)) => {
                    let index = frames / BLOCK_FRAMES;
                    self.taken.f[0] = source as f64;
                    self.taken.f[1] = index as f64;
                    self.taken.f[2] = (frames % BLOCK_FRAMES) as f64;
                    self.copy_summary(source, index);
                }
                None => self.ev_sum.fill(0),
            }
            return EV_NONE;
        }
        let ev = self.events[self.ev_head];
        self.ev_head = (self.ev_head + 1) % EVENT_CAP;
        self.ev_len -= 1;
        self.taken = ev;
        if ev.kind == EV_BLOCK {
            let source = ev.f[0] as u32;
            let index = ev.f[1] as usize;
            match self.pool.block_read(source, index, &mut self.ev_pcm) {
                Some((n, mask)) => {
                    self.ev_frames = n;
                    self.ev_two = mask == 3;
                    self.taken.f[2] = n as f64;
                    self.taken.f[3] = mask as f64;
                }
                None => {
                    self.taken.f[2] = 0.0;
                    self.taken.f[3] = 0.0;
                }
            }
            self.copy_summary(source, index);
        }
        ev.kind
    }

    fn copy_summary(&mut self, source: u32, index: usize) {
        match self.pool.summary(source, index) {
            Some(s) if s.len() == self.ev_sum.len() => self.ev_sum.copy_from_slice(s),
            _ => self.ev_sum.fill(0),
        }
    }

    pub fn event_field(&self, i: usize) -> f64 {
        self.taken.f.get(i).copied().unwrap_or(0.0)
    }

    /// Channel `ch` of the taken block; a block stored once serves both channels.
    pub fn event_pcm(&self, ch: usize) -> &[f32] {
        let n = self.ev_frames;
        if ch == 1 && self.ev_two {
            &self.ev_pcm[n..2 * n]
        } else {
            &self.ev_pcm[..n]
        }
    }

    pub fn event_sum(&self) -> &[i16] {
        &self.ev_sum
    }

    /// Fills `out` in T_* slot order (as many as fit) and starts new peak intervals.
    pub fn write_tele(&mut self, out: &mut [f32]) {
        let mut v = [0.0f32; TELE_FLOATS];
        v[T_STATE] = self.state_code() as f32;
        v[T_POS] = self.pos() as f32;
        v[T_TAKE_SOURCE] = -1.0;
        if let Some(t) = &self.take {
            v[T_TAKE_SOURCE] = t.writer.source() as f32;
            v[T_TAKE_FRAMES] = t.writer.frames() as f32;
            v[T_PASS] = t.pass as f32;
        }
        v[T_LOOP_PASS] = self.pass_k as f32;
        v[T_LOOP_END] = self.pass_end().map_or(-1.0, |e| e as f32);
        if self.state == State::CountIn {
            v[T_COUNT_IN] = (self.count_total - self.count_done).max(0) as f32;
        }
        v[T_RUNS] = self.runs as f32;
        v[T_POOL_TOTAL] = self.pool.stat(STAT_TOTAL) as f32;
        v[T_POOL_FREE] = self.pool.stat(STAT_FREE) as f32;
        v[T_POOL_CAP] = self.pool.stat(STAT_CAP) as f32;
        v[T_MASTER] = self.master_mix;
        v[T_DROPPED] = self.dropped as f32;
        v[T_LIVE] = self.mixer.live_count() as f32;
        v[T_INPUT_LATENCY] = self.input_latency;
        for t in 0..MAX_TRACKS {
            v[T_TRACK_PEAK + t] = self.mixer.peak(t);
        }
        self.mixer.reset_peaks();
        self.master.write_tele(&mut v[T_METER..T_METER + TELE_LEN]);
        for (o, x) in out.iter_mut().zip(v.iter()) {
            *o = *x;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pool::SLAB_BLOCKS;
    use crate::{EDGE_FADE, SEG_BYTES, STOP_RAMP};
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::cell::Cell;

    thread_local! {
        static ALLOCS: Cell<usize> = const { Cell::new(0) };
    }

    fn count() {
        let _ = ALLOCS.try_with(|c| c.set(c.get() + 1));
    }

    fn allocs() -> usize {
        ALLOCS.with(|c| c.get())
    }

    struct Counting;

    unsafe impl GlobalAlloc for Counting {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            count();
            unsafe { System.alloc(layout) }
        }

        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            unsafe { System.dealloc(ptr, layout) }
        }

        unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
            count();
            unsafe { System.alloc_zeroed(layout) }
        }

        unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
            count();
            unsafe { System.realloc(ptr, layout, new_size) }
        }
    }

    // Counts per thread, so the other tests of this binary running alongside do not disturb it.
    #[global_allocator]
    static GLOBAL: Counting = Counting;

    fn transport(rate: f64, blocks: usize) -> Transport {
        let mut t = Transport::new(rate, blocks);
        for _ in 0..blocks.div_ceil(SLAB_BLOCKS) {
            t.pool_reserve(blocks);
        }
        t.set_option(OPT_SYNC, 0.0);
        t
    }

    fn seg(start: i64, len: i64, src_off: i64, source: u32) -> Segment {
        live_segment(source, start, src_off, len)
    }

    fn bytes(segs: &[Segment]) -> Vec<u8> {
        let mut b = vec![0u8; segs.len() * SEG_BYTES];
        for (s, out) in segs.iter().zip(b.chunks_exact_mut(SEG_BYTES)) {
            s.write(out);
        }
        b
    }

    fn load_mono(t: &mut Transport, id: u32, x: &[f32]) {
        let blocks = x.len().div_ceil(BLOCK_FRAMES);
        assert!(t.pool_mut().source_new(id, 1, blocks));
        for b in 0..blocks {
            let a = b * BLOCK_FRAMES;
            let e = (a + BLOCK_FRAMES).min(x.len());
            assert!(t.pool_mut().block_load(id, b, 1, e - a, &x[a..e]));
        }
    }

    fn wave(n: usize, period: f64, amp: f32) -> Vec<f32> {
        (0..n)
            .map(|i| amp * (std::f64::consts::TAU * i as f64 / period).sin() as f32)
            .collect()
    }

    // Plays l / r as the synth through the transport in calls of `block` frames.
    fn run(t: &mut Transport, l: &[f32], r: &[f32], block: usize) -> (Vec<f32>, Vec<f32>) {
        let mut out_l = Vec::with_capacity(l.len());
        let mut out_r = Vec::with_capacity(l.len());
        for (a, b) in l.chunks(block).zip(r.chunks(block)) {
            if t.process(a, b, None, a.len()) & OUT_AUDIO != 0 {
                out_l.extend_from_slice(&t.out(0)[..a.len()]);
                out_r.extend_from_slice(&t.out(1)[..a.len()]);
            } else {
                out_l.extend_from_slice(a);
                out_r.extend_from_slice(b);
            }
        }
        (out_l, out_r)
    }

    fn drain(t: &mut Transport) -> Vec<Event> {
        let mut out = Vec::new();
        while t.event_take() != EV_NONE {
            out.push(t.taken);
        }
        out
    }

    fn settle(t: &mut Transport) {
        let z = [0.0f32; 128];
        for _ in 0..64 {
            if t.state() == State::Idle {
                break;
            }
            t.process(&z, &z, None, 128);
        }
        assert_eq!(t.state(), State::Idle);
    }

    fn same_bits(a: &[f32], b: &[f32]) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.to_bits() == y.to_bits())
    }

    fn max_step(x: &[f32]) -> f32 {
        x.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max)
    }

    fn max_second_diff(x: &[f32]) -> f32 {
        x.windows(3)
            .map(|w| (w[2] - 2.0 * w[1] + w[0]).abs())
            .fold(0.0, f32::max)
    }

    #[test]
    fn targets_are_read_low_nibble_first_and_end_at_the_first_track_that_does_not_ascend() {
        let list = |v: u32| {
            let (l, n) = parse_targets(v);
            l[..n].to_vec()
        };
        assert_eq!(list(0xFFFF_F520), vec![0, 2, 5]);
        assert_eq!(list(0x0000_0031), vec![1, 3]);
        assert_eq!(list(0x7654_3210), vec![0, 1, 2, 3, 4, 5, 6, 7]);
        assert_eq!(list(0), vec![0]);
        assert_eq!(list(0xF), Vec::<usize>::new());

        let mut t = transport(48_000.0, 16);
        assert!(!t.record(0, 1, 0.0, 0xF));
        assert!(t.record(0, 1, 0.0, 0x1));
        assert!(!t.record(0, 2, 0.0, 0x1), "one take at a time");
        assert!(!t.record(0, 3, 0.0, 0x2) && t.recording());
    }

    #[test]
    fn a_fractional_loop_wraps_a_hundred_times_without_drift_gap_or_repeated_frame() {
        // one beat at 128 BPM and 44.1 kHz
        let rate = 44_100.0;
        let len = 60.0 / 128.0 * rate;
        assert_eq!(len, 20_671.875);
        let s = 3_000i64;
        let clip = 20_671usize;
        // every frame of the clip is distinct, so a skipped or repeated frame shows
        let x: Vec<f32> = (0..clip).map(|i| (i + 1) as f32 * 1e-5).collect();
        let mut t = transport(rate, 32);
        load_mono(&mut t, 1, &x);
        assert!(t.set_playlist(0, &bytes(&[seg(s, clip as i64, 0, 1)])));
        t.set_loop(s as f64, len);

        let mut expect = Vec::new();
        let mut total = 0i64;
        for k in 0..100 {
            let a = (s as f64 + k as f64 * len).round() as i64;
            let b = (s as f64 + (k + 1) as f64 * len).round() as i64;
            assert!(b - a == 20_671 || b - a == 20_672);
            expect.extend((0..(b - a) as usize).map(|i| x.get(i).copied().unwrap_or(0.0)));
            total += b - a;
        }
        assert!(
            (total as f64 - 100.0 * len).abs() <= 0.5,
            "{total} frames in 100 passes"
        );
        expect.extend_from_slice(&x[..1_000]);

        let z = vec![0.0f32; expect.len()];
        t.play(s);
        let (l, r) = run(&mut t, &z, &z, 128);
        assert_eq!(t.loop_pass(), 100);
        assert_eq!(t.pos(), s + 1_000);
        if let Some(i) = (0..expect.len()).find(|&i| l[i] != expect[i]) {
            panic!("frame {i}: {} instead of {}", l[i], expect[i]);
        }
        assert!(l == r);
    }

    #[test]
    fn a_loop_of_whole_sine_periods_wraps_a_hundred_times_without_a_seam() {
        let n = 9_600usize;
        let sig = wave(n, 480.0, 0.5);
        let mut t = transport(48_000.0, 16);
        load_mono(&mut t, 1, &sig);
        let s = 4_800i64;
        assert!(t.set_playlist(0, &bytes(&[seg(s, n as i64, 0, 1)])));
        t.set_loop(s as f64, n as f64);
        t.play(s);
        let z = vec![0.0f32; 100 * n + 50];
        let (l, _) = run(&mut t, &z, &z, 441);
        assert_eq!(t.loop_pass(), 100);
        for (i, v) in l.iter().enumerate() {
            assert_eq!(*v, sig[i % n], "frame {i}");
        }
        let sine = max_second_diff(&sig);
        let at_wraps = (1..=100)
            .map(|k| max_second_diff(&l[k * n - 2..k * n + 2]))
            .fold(0.0, f32::max);
        assert!(at_wraps <= sine + 1e-6, "{at_wraps} against {sine}");
    }

    #[test]
    fn a_recorded_take_is_bit_identical_across_block_and_slab_boundaries_and_plays_back_exact() {
        let n = 9 * BLOCK_FRAMES + 1_000;
        let l: Vec<f32> = (0..n).map(|i| ((i as f64 * 0.013).sin() * 0.7) as f32).collect();
        let r: Vec<f32> = (0..n).map(|i| (i % 997) as f32 / 997.0 - 0.5).collect();
        let z = vec![0.0f32; n];
        let start = 5_000i64;
        for &block in &[128usize, 441, 2_048, 1] {
            let mut t = transport(48_000.0, 64);
            assert!(t.record(start, 7, 0.0, 0xFFFF_FFF0));
            assert_eq!(t.state_code(), STATE_RECORDING);
            run(&mut t, &l, &r, block);
            t.stop();
            let mut blocks = Vec::new();
            let mut stopped = None;
            loop {
                match t.event_take() {
                    EV_NONE => break,
                    EV_BLOCK => {
                        let i = t.event_field(1) as usize;
                        let f = t.event_field(2) as usize;
                        let a = i * BLOCK_FRAMES;
                        assert_eq!(t.event_field(3), 3.0);
                        assert!(same_bits(t.event_pcm(0), &l[a..a + f]), "block {i} left");
                        assert!(same_bits(t.event_pcm(1), &r[a..a + f]), "block {i} right");
                        blocks.push(i);
                    }
                    EV_STOPPED => stopped = Some(t.taken),
                    _ => {}
                }
            }
            assert_eq!(blocks, (0..10).collect::<Vec<usize>>(), "block size {block}");
            let st = stopped.expect("a stopped event");
            assert_eq!(st.f[..5], [7.0, n as f64, STOP_USER as f64, start as f64, 0.0]);
            // ten stereo blocks hold twenty slots: more than the sixteen of one slab
            let used = (t.pool().stat(STAT_TOTAL) - t.pool().stat(STAT_FREE)) as usize;
            assert_eq!(used, 20);
            assert!(used > SLAB_BLOCKS);
            for i in 0..n {
                let (a, b) = (t.pool().read_frame(7, i as i64, 0), t.pool().read_frame(7, i as i64, 1));
                assert!(
                    a.to_bits() == l[i].to_bits() && b.to_bits() == r[i].to_bits(),
                    "frame {i}"
                );
            }

            settle(&mut t);
            assert!(t.set_playlist(0, &bytes(&[seg(start, n as i64, 0, 7)])));
            t.play(start);
            let (pl, pr) = run(&mut t, &z, &z, block);
            assert!(pl == l, "left differs at block size {block}");
            assert!(pr == r, "right differs at block size {block}");
        }
    }

    #[test]
    fn recording_while_playing_starts_on_the_next_block_and_silences_the_first_target() {
        let block = 441;
        let mut t = transport(48_000.0, 32);
        load_mono(&mut t, 1, &vec![0.5; 40_000]);
        assert!(t.set_playlist(0, &bytes(&[seg(0, 40_000, 0, 1)])));
        let total = 30 * block;
        let x: Vec<f32> = (0..total).map(|i| (i + 1) as f32 / 65_536.0).collect();
        t.play(0);
        let mut out = Vec::new();
        for (k, c) in x.chunks(block).enumerate() {
            if k == 10 {
                // position and count-in do not apply while playing
                assert!(t.record(999_999, 3, 4.0, 0xF0));
                assert_eq!(t.state(), State::Rolling);
            }
            assert_eq!(t.process(c, c, None, c.len()) & OUT_AUDIO, OUT_AUDIO);
            out.extend_from_slice(&t.out(0)[..c.len()]);
        }
        t.stop();
        let ev = drain(&mut t);
        let st = ev.iter().find(|e| e.kind == EV_STOPPED).expect("a stopped event");
        let at = 10 * block;
        assert_eq!(st.f[..5], [3.0, (20 * block) as f64, STOP_USER as f64, at as f64, 0.0]);
        for i in 0..20 * block {
            let v = t.pool().read_frame(3, i as i64, 0);
            assert_eq!(v.to_bits(), x[at + i].to_bits(), "take frame {i}");
        }
        for i in 0..at {
            assert_eq!(out[i], 0.5 + x[i], "frame {i}");
        }
        // the clip under the first target fades out over EDGE_FADE from the take's first frame
        for i in at + EDGE_FADE as usize..total {
            assert_eq!(out[i], x[i], "frame {i}");
        }
        assert!(out[at - 1] > out[at + EDGE_FADE as usize]);
    }

    #[test]
    fn a_count_in_clicks_each_beat_then_starts_take_and_synth_on_the_next_block() {
        let (rate, bpm, block) = (48_000.0, 120.0, 441usize);
        let mut t = transport(rate, 32);
        t.set_option(OPT_SYNC, 1.0);
        t.set_synth(bpm, false);
        let count = beat_frame(4.0, bpm, rate) as usize;
        assert_eq!(count, 96_000);
        let blocks_in = count.div_ceil(block);
        let lengthened = blocks_in * block;
        assert!(lengthened > count && lengthened - count < block);
        let total = lengthened + 10 * block;
        let x: Vec<f32> = (0..total).map(|i| (i + 1) as f32 / 1_048_576.0).collect();

        assert!(t.record(1_000, 5, 4.0, 0xFFFF_FFF1));
        assert_eq!(t.state(), State::CountIn);
        assert_eq!(t.take_synth_cmd(), None);
        let mut out = Vec::new();
        let mut started = None;
        for (k, c) in x.chunks(block).enumerate() {
            t.set_synth(bpm, started.is_some());
            t.process(c, c, None, c.len());
            out.extend_from_slice(&t.out(0)[..c.len()]);
            if let Some(on) = t.take_synth_cmd() {
                assert!(on && started.is_none());
                started = Some(k);
            }
        }
        // the synth is started at the end of the last count-in block, the take on the next one
        assert_eq!(started, Some(blocks_in - 1));
        t.stop();
        assert_eq!(t.take_synth_cmd(), Some(false));
        let ev = drain(&mut t);
        let st = ev.iter().find(|e| e.kind == EV_STOPPED).expect("a stopped event");
        assert_eq!(st.f[..5], [5.0, (10 * block) as f64, STOP_USER as f64, 1_000.0, 1.0]);
        for i in 0..10 * block {
            let v = t.pool().read_frame(5, i as i64, 0);
            assert_eq!(v.to_bits(), x[lengthened + i].to_bits(), "take frame {i}");
        }

        let mut click = vec![0.0f32; lengthened];
        for b in 0..4 {
            let at = beat_frame(b as f64, bpm, rate) as usize;
            let tab = if b == 0 { &t.click_hi } else { &t.click_lo };
            for (k, v) in tab.iter().enumerate() {
                click[at + k] += *v * t.click_level;
            }
        }
        assert!(click.iter().any(|v| *v != 0.0));
        for i in 0..total {
            let want = if i < lengthened { x[i] + click[i] } else { x[i] };
            assert_eq!(out[i], want, "frame {i}");
        }
    }

    #[test]
    fn a_seek_crossfades_the_old_and_new_position_over_the_edge_fade() {
        let mut t = transport(48_000.0, 16);
        load_mono(&mut t, 1, &vec![0.5; 20_000]);
        load_mono(&mut t, 2, &vec![-0.3; 20_000]);
        assert!(t.set_playlist(0, &bytes(&[seg(0, 20_000, 0, 1), seg(30_000, 20_000, 0, 2)])));
        let z = [0.0f32; 128];
        let mut out = Vec::new();
        t.play(1_000);
        for _ in 0..20 {
            t.process(&z, &z, None, 128);
            out.extend_from_slice(&t.out(0)[..128]);
        }
        assert_eq!(out[out.len() - 1], 0.5);
        let at = out.len();
        t.seek(35_000);
        for _ in 0..10 {
            t.process(&z, &z, None, 128);
            out.extend_from_slice(&t.out(0)[..128]);
        }
        assert_eq!(t.pos(), 35_000 + 10 * 128);
        for k in 0..EDGE_FADE {
            let want = 0.5 * fade_gain(EDGE_FADE - 1 - k, EDGE_FADE) - 0.3 * fade_gain(k, EDGE_FADE);
            let v = out[at + k as usize];
            assert!((v - want).abs() < 1e-6, "fade frame {k}: {v} instead of {want}");
        }
        assert!(out[at + EDGE_FADE as usize..].iter().all(|v| *v == -0.3));
        let bound = 0.8 * std::f32::consts::PI / (2.0 * EDGE_FADE as f32) + 1e-6;
        assert!(max_step(&out) <= bound);
    }

    #[test]
    fn stop_ramps_the_tracks_out_and_leaves_the_playhead_where_it_stopped() {
        let mut t = transport(48_000.0, 16);
        load_mono(&mut t, 1, &vec![0.5; 40_000]);
        assert!(t.set_playlist(0, &bytes(&[seg(0, 40_000, 0, 1)])));
        let z = vec![0.0f32; 10 * 128];
        t.play(0);
        let (mut out, _) = run(&mut t, &z, &z, 128);
        t.stop();
        assert_eq!(t.state_code(), STATE_STOPPING);
        assert_eq!(t.pos(), 1_280);
        let at = out.len();
        let (more, _) = run(&mut t, &z[..512], &z[..512], 128);
        out.extend_from_slice(&more);
        assert_eq!(t.state(), State::Idle);
        assert_eq!(t.pos(), 1_280);
        assert!(!t.live());
        assert_eq!(out[at - 1], 0.5);
        assert_eq!(out[at + STOP_RAMP - 1], 0.0);
        assert!(out[at + STOP_RAMP..].iter().all(|v| *v == 0.0));
        assert!(max_step(&out[at - 1..]) <= 0.5 / STOP_RAMP as f32 + 1e-6);
    }

    #[test]
    fn loop_record_puts_each_pass_on_the_next_target_and_live_clips_sound_like_placed_ones() {
        let mut t = transport(48_000.0, 64);
        let (s, len) = (1_000i64, 5_000.5);
        t.set_loop(s as f64, len);
        let lens: Vec<i64> = (0..4)
            .map(|k| ((s as f64 + (k + 1) as f64 * len).round() - (s as f64 + k as f64 * len).round()) as i64)
            .collect();
        assert_eq!(lens, vec![5_001, 5_000, 5_001, 5_000]);
        let total = lens.iter().sum::<i64>() as usize;
        let n = total + 3_000;
        let l = wave(n, 123.4, 0.6);
        let r: Vec<f32> = (0..n).map(|i| (i % 641) as f32 / 641.0 - 0.5).collect();

        assert!(t.record(s, 9, 0.0, 0xFFFF_6420));
        run(&mut t, &l, &r, 128);
        // four targets, four passes: recording ends at the fourth wrap and playback goes on
        assert!(!t.recording());
        assert_eq!(t.state(), State::Rolling);
        assert_eq!(t.mixer().live_count(), 4);
        let ev = drain(&mut t);
        let passes: Vec<Event> = ev.iter().filter(|e| e.kind == EV_PASS).copied().collect();
        assert_eq!(passes.len(), 4);
        let mut off = 0;
        for (k, p) in passes.iter().enumerate() {
            let want = [9.0, (2 * k) as f64, s as f64, off as f64, lens[k] as f64, k as f64];
            assert_eq!(p.f[..6], want, "pass {k}");
            off += lens[k];
        }
        let st = ev.iter().find(|e| e.kind == EV_STOPPED).expect("a stopped event");
        assert_eq!(st.f[..6], [9.0, total as f64, STOP_TARGETS as f64, s as f64, 0.0, 4.0]);
        for i in 0..total {
            let (a, b) = (t.pool().read_frame(9, i as i64, 0), t.pool().read_frame(9, i as i64, 1));
            assert!(
                a.to_bits() == l[i].to_bits() && b.to_bits() == r[i].to_bits(),
                "take frame {i}"
            );
        }

        t.stop();
        settle(&mut t);
        let z = vec![0.0f32; lens[0] as usize];
        t.play(s);
        let (al, ar) = run(&mut t, &z, &z, 128);
        t.stop();
        settle(&mut t);
        for p in &passes {
            let clip = seg(p.f[2] as i64, p.f[4] as i64, p.f[3] as i64, 9);
            assert!(t.set_playlist(p.f[1] as usize, &bytes(&[clip])));
        }
        t.live_clear();
        assert_eq!(t.mixer().live_count(), 0);
        t.play(s);
        let (bl, br) = run(&mut t, &z, &z, 128);
        assert!(same_bits(&al, &bl) && same_bits(&ar, &br));
        assert!(al.iter().any(|v| *v != 0.0));
    }

    #[test]
    fn an_exhausted_pool_ends_the_take_with_its_reason_and_playback_goes_on() {
        let mut t = transport(48_000.0, 3);
        let n = 3 * BLOCK_FRAMES;
        let l = wave(n, 100.0, 0.5);
        let r = wave(n, 77.0, 0.4);
        assert!(t.record(0, 2, 0.0, 0xFFFF_FFF0));
        run(&mut t, &l, &r, 128);
        assert!(!t.recording());
        assert_eq!(t.state(), State::Rolling);
        assert_eq!(t.pos(), n as i64);
        let ev = drain(&mut t);
        let kinds: Vec<u32> = ev.iter().map(|e| e.kind).collect();
        assert_eq!(kinds, vec![EV_LOW, EV_BLOCK, EV_STOPPED]);
        assert_eq!(ev[0].f[..3], [1.0, 3.0, 3.0]);
        assert_eq!(ev[1].f[..4], [2.0, 0.0, BLOCK_FRAMES as f64, 3.0]);
        assert_eq!(ev[2].f[..3], [2.0, BLOCK_FRAMES as f64, STOP_POOL as f64]);
        for i in 0..BLOCK_FRAMES {
            let (a, b) = (t.pool().read_frame(2, i as i64, 0), t.pool().read_frame(2, i as i64, 1));
            assert!(
                a.to_bits() == l[i].to_bits() && b.to_bits() == r[i].to_bits(),
                "frame {i}"
            );
        }
        assert_eq!(t.pool().read_frame(2, BLOCK_FRAMES as i64, 0), 0.0);
    }

    #[test]
    fn nothing_on_the_audio_path_allocates_across_record_play_wrap_and_stop() {
        let mut t = transport(48_000.0, 64);
        load_mono(&mut t, 1, &vec![0.25; 30_000]);
        assert!(t.set_playlist(1, &bytes(&[seg(0, 30_000, 0, 1)])));
        t.set_loop(2_000.0, 6_000.5);
        t.set_option(OPT_MASTER, 1.0);
        t.set_option(OPT_METRONOME, 1.0);
        let x = wave(128, 37.0, 0.5);
        let block = |t: &mut Transport| -> usize {
            let before = allocs();
            t.process(&x, &x, None, 128);
            while t.event_take() != EV_NONE {}
            let seen = t.event_pcm(1).len() + t.event_sum().len();
            let used = allocs() - before;
            assert!(seen >= SUM_LEN);
            used
        };
        let mut used = 0;
        assert!(t.record(2_000, 4, 1.0, 0xFFFF_F210));
        for _ in 0..800 {
            used += block(&mut t);
        }
        assert!(!t.recording());
        assert_eq!(t.mixer().live_count(), 3);
        assert!(t.loop_pass() > 3);
        t.seek(500);
        for _ in 0..100 {
            used += block(&mut t);
        }
        t.stop();
        for _ in 0..10 {
            used += block(&mut t);
        }
        assert_eq!(t.state(), State::Idle);
        t.play(0);
        for _ in 0..50 {
            used += block(&mut t);
        }
        t.stop();
        for _ in 0..10 {
            used += block(&mut t);
        }
        assert_eq!(used, 0);
    }
}

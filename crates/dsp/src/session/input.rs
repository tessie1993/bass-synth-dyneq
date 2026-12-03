//! Live input to track instruments (on-screen keyboard, pads, external MIDI), arm / select, MIDI
//! recording into growing takes (count-in, overdub, loop layering, punch, record quantise with the
//! played timing kept), the capture buffer, step input, controller recording, and the per-track
//! instrument read-back.

use super::clips::{CtlPoint, MidiClip, Note, CTL_BEND, CTL_MOD, MAX_CTL_POINTS};
use super::{ClipRef, InstKind, NoteEvent, Session, Sink, TrackKind, MAX_TRACKS, PPQN, REASON_TRACK};

pub const MAX_INPUT: usize = 64;
pub const MAX_REC_NOTES: usize = 8192;
pub const REC_OFF: u8 = 0;
pub const REC_COUNT_IN: u8 = 1;
pub const REC_ON: u8 = 2;
/// Recording armed, waiting for the playhead to reach the punch-in point.
pub const REC_WAIT: u8 = 3;
pub const MAX_COUNT_IN_BARS: u8 = 4;
/// Record quantise grids in ticks: off, 1/4, 1/4T, 1/8, 1/8T, 1/16, 1/16T, 1/32, 1/32T.
pub const REC_QUANT: [f64; 9] = [0.0, 960.0, 640.0, 480.0, 320.0, 240.0, 160.0, 120.0, 80.0];
/// Controller lane of recorded aftertouch (next to pitch bend and mod wheel).
pub const CTL_PRESSURE: u8 = 2;
/// Takes start on this grid.
pub const TAKE_GRID: f64 = 240.0;
pub const MIN_REC_LEN: f64 = 10.0;
pub const CAPTURE_MAX: usize = 1024;
/// A pause this long (beats) separates the captured phrase from what was played before.
pub const CAPTURE_GAP_BEATS: f64 = 4.0;
pub const MAX_ORIG: usize = 65536;

pub const INST_STATE_HEAD: usize = 16;
pub const INST_STATE_PADS: usize = 128;
pub const INST_STATE_VOICES: usize = 32;
pub const INST_STATE_LEN: usize = INST_STATE_HEAD + INST_STATE_PADS + INST_STATE_VOICES;

/// A note of the current take, in absolute ticks (start after record quantise).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RecNote {
    pub track: u8,
    pub pitch: u8,
    pub vel: f32,
    pub start: f64,
    /// Length in ticks; negative while the key is held.
    pub len: f64,
    pub rel: f32,
    /// Clip and note id it was written to.
    pub clip: u32,
    pub id: u32,
    /// Played start (absolute ticks).
    pub orig: f64,
}

/// A take on one track: the placement it grows (or overdubs into) and its clip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Take {
    pub track: u8,
    pub placement: u32,
    pub clip: u32,
    /// The take made its own clip (else it overdubs into an existing one).
    pub new_clip: bool,
    pub start: f64,
}

/// A note in the capture buffer: beats of the free-running input clock, and the transport tick
/// when the transport was running (NaN otherwise).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CapNote {
    pub track: u8,
    pub pitch: u8,
    pub vel: f32,
    pub on: f64,
    pub off: f64,
    pub tick: f64,
}

pub struct Recorder {
    pub state: u8,
    pub count_in_bars: u8,
    pub quant: u8,
    pub start_tick: f64,
    /// Samples left in the count-in and samples per count-in beat.
    count_left: u64,
    beat_len: u64,
    beat_pos: u64,
    beat_i: u32,
    pub notes: Vec<RecNote>,
    pub overdub: bool,
    pub punch_in: bool,
    pub punch_out: bool,
    pub pass: u32,
    pub takes: Vec<Take>,
    takes_made: bool,
    last_tick: f64,
    /// Bumped on every recorded change.
    pub rev: u32,
    /// Notes written ahead of the playhead stay muted until it passes them: (clip, id, tick).
    unmute: Vec<(u32, u32, f64)>,
    /// Played content start of recorded notes: (clip, note id, start).
    pub orig: Vec<(u32, u32, f64)>,
    /// Release velocity of the next note-off per key.
    rel: [f32; 128],
    pub step_on: bool,
    pub step_pos: f64,
    pub step_len: f64,
    pub step_clip: i32,
    step_keys: u128,
    pub capture: Vec<CapNote>,
    /// Free-running input clock in beats (advances at the tempo, stopped or playing).
    pub clock: f64,
    /// Controller values for the main synth from live input this sample.
    ctl_main: [Option<f32>; 2],
    sustain: bool,
    sustained: u128,
    /// Velocity of each key last pressed through the input.
    held_vel: [f32; 128],
    /// Loop recording keeps each finished pass as a take lane and starts the next one empty.
    pub lanes: bool,
}

impl Recorder {
    pub fn new() -> Self {
        Self {
            state: REC_OFF,
            count_in_bars: 0,
            quant: 0,
            start_tick: 0.0,
            count_left: 0,
            beat_len: 1,
            beat_pos: 0,
            beat_i: 0,
            notes: Vec::with_capacity(256),
            overdub: false,
            punch_in: false,
            punch_out: false,
            pass: 0,
            takes: Vec::new(),
            takes_made: false,
            last_tick: 0.0,
            rev: 0,
            unmute: Vec::new(),
            orig: Vec::new(),
            rel: [0.5; 128],
            step_on: false,
            step_pos: 0.0,
            step_len: 240.0,
            step_clip: -1,
            step_keys: 0,
            capture: Vec::with_capacity(CAPTURE_MAX),
            clock: 0.0,
            ctl_main: [None; 2],
            sustain: false,
            sustained: 0,
            held_vel: [0.8; 128],
            lanes: false,
        }
    }

    pub fn count_in_beats_left(&self) -> f32 {
        if self.state != REC_COUNT_IN {
            return 0.0;
        }
        (self.count_left as f64 / self.beat_len.max(1) as f64).ceil() as f32
    }

    pub fn grid(&self) -> f64 {
        REC_QUANT.get(self.quant as usize).copied().unwrap_or(0.0)
    }

    /// Notes were played recently: the input clock keeps running for the capture buffer.
    pub fn capture_live(&self) -> bool {
        self.capture.last().is_some_and(|n| self.clock - n.on.max(if n.off.is_nan() { n.on } else { n.off }) < 2.0 * CAPTURE_GAP_BEATS) || self.capture.iter().rev().take(16).any(|n| n.off.is_nan())
    }

    fn take_of(&self, track: usize) -> Option<Take> {
        self.takes.iter().copied().find(|t| t.track as usize == track)
    }
}

impl Default for Recorder {
    fn default() -> Self {
        Self::new()
    }
}

impl Session {
    // ---- select / arm ----

    pub fn select_track(&mut self, track: i32) {
        self.selected = if track >= 0 && (track as usize) < MAX_TRACKS && self.tracks[track as usize].used { track } else { -1 };
    }

    pub fn arm_track(&mut self, track: usize, on: bool) -> bool {
        let Some(t) = self.tracks.get_mut(track).filter(|t| t.used && t.is_midi()) else { return false };
        t.armed = on;
        true
    }

    /// Tracks that hear the input: every armed MIDI track, else the selected track.
    pub fn input_targets(&self) -> u32 {
        let mut m = 0u32;
        let mut armed = 0u32;
        for (i, t) in self.tracks.iter().enumerate() {
            if t.used && t.armed && t.is_midi() {
                armed |= 1 << i;
            }
            if t.used && t.is_midi() && (t.armed || t.strip.monitor == super::console::MON_IN) {
                m |= 1 << i;
            }
        }
        if armed == 0 && self.selected >= 0 {
            let i = self.selected as usize;
            if self.tracks.get(i).is_some_and(|t| t.used && t.is_midi()) {
                m |= 1 << i;
            }
        }
        m
    }

    // ---- input notes ----

    fn queue(&mut self, track: usize, e: NoteEvent) -> bool {
        if self.n_input >= MAX_INPUT {
            return false;
        }
        self.input[self.n_input] = (track as u8, e);
        self.n_input += 1;
        true
    }

    /// A keyboard note (vel 0 = off) for the input targets; it sounds and is time-stamped on the
    /// next sample. Returns the number of tracks reached.
    pub fn input_note(&mut self, note: u8, vel: f32) -> usize {
        let note = note & 0x7F;
        let mask = if vel > 0.0 { self.input_targets() } else { self.input_held[note as usize] };
        self.input_mask(mask, note, vel)
    }

    /// Note-off with a release velocity.
    pub fn input_note_rel(&mut self, note: u8, rel: f32) -> usize {
        let note = note & 0x7F;
        self.rec.rel[note as usize] = if rel.is_finite() { rel.clamp(0.0, 1.0) } else { 0.5 };
        self.input_note(note, 0.0)
    }

    /// An input note for one track (a pad grid or keyboard shown for that track).
    pub fn input_note_track(&mut self, track: usize, note: u8, vel: f32) -> bool {
        if track >= MAX_TRACKS || !self.tracks.get(track).is_some_and(|t| t.used && t.is_midi()) {
            return false;
        }
        let note = note & 0x7F;
        let mask = if vel > 0.0 { 1u32 << track } else { self.input_held[note as usize] & (1u32 << track) };
        self.input_mask(mask, note, vel) > 0
    }

    /// Tracks whose MIDI channel filter accepts channel `ch` (0..15).
    pub fn channel_mask(&self, ch: u8) -> u32 {
        let mut m = 0u32;
        for (i, t) in self.tracks.iter().enumerate() {
            if t.strip.midi_ch == 0 || t.strip.midi_ch == ch + 1 {
                m |= 1 << i;
            }
        }
        m
    }

    fn input_mask(&mut self, mask: u32, note: u8, vel: f32) -> usize {
        let on = vel > 0.0;
        let mut n = 0;
        for i in 0..MAX_TRACKS {
            if mask & (1 << i) == 0 {
                continue;
            }
            if self.queue(i, NoteEvent { on, note, vel: vel.clamp(0.0, 1.0) }) {
                n += 1;
                if on {
                    self.rec.held_vel[note as usize] = vel.clamp(0.0, 1.0);
                    self.input_held[note as usize] |= 1 << i;
                } else {
                    self.input_held[note as usize] &= !(1 << i);
                }
            }
        }
        n
    }

    /// Releases every note held through the input.
    pub fn input_all_off(&mut self) {
        self.rec.sustain = false;
        self.rec.sustained = 0;
        for note in 0..128u8 {
            let m = self.input_held[note as usize];
            if m != 0 {
                self.input_mask(m, note, 0.0);
            }
        }
    }

    /// Plays the track's instrument directly (auditioning; never recorded).
    pub fn inst_note(&mut self, track: usize, note: u8, vel: f32) -> bool {
        if track == 0 && self.tracks[0].inst == InstKind::Synth {
            return false;
        }
        let bpm = if self.bpm > 0.0 { self.bpm as f32 } else { 120.0 };
        let Self { tracks, pool, events, n_events, .. } = self;
        let Some(t) = tracks.get_mut(track).filter(|t| t.used && t.is_midi()) else { return false };
        let mut sink = Sink { ev: events, n_ev: n_events, to_synth: false, bpm };
        let e = NoteEvent { on: vel > 0.0, note: note & 0x7F, vel: vel.clamp(0.0, 1.0) };
        Self::emit_inst(t, &mut sink, pool, e);
        true
    }

    /// Delivers queued input to the instruments, the recorder, step input and capture.
    pub(super) fn process_input(&mut self) {
        let bpm = if self.bpm > 0.0 { self.bpm as f32 } else { 120.0 };
        let tick = self.current_tick();
        let recording = self.rec.state == REC_ON && self.playing;
        let n = self.n_input;
        self.n_input = 0;
        for k in 0..n {
            let (ti, e) = self.input[k];
            let ti = ti as usize;
            {
                let Self { tracks, pool, events, n_events, .. } = self;
                let Some(t) = tracks.get_mut(ti).filter(|t| t.used) else { continue };
                if t.frozen.is_some() {
                    continue;
                }
                if t.strip.monitor != super::console::MON_OFF || !e.on {
                    let mut sink = Sink { ev: events, n_ev: n_events, to_synth: ti == 0 && t.inst == InstKind::Synth, bpm };
                    Self::emit(t, &mut sink, pool, e);
                }
            }
            self.capture_event(ti, e, tick);
            if self.rec.step_on && self.rec.step_clip >= 0 {
                self.step_event(e);
                continue;
            }
            if recording && self.tracks[ti].armed {
                self.record_event(ti, e, tick);
            }
        }
        for r in self.rec.rel.iter_mut() {
            *r = 0.5;
        }
    }

    // ---- controllers and external MIDI ----

    /// Live controller for the input targets: lane 0 pitch bend -1..1, 1 mod wheel 0..1,
    /// 2 aftertouch 0..1. Recorded into the takes. Returns tracks reached.
    pub fn input_ctl(&mut self, lane: u8, v: f32) -> usize {
        if !v.is_finite() || lane > CTL_PRESSURE {
            return 0;
        }
        let v = if lane == CTL_BEND { v.clamp(-1.0, 1.0) } else { v.clamp(0.0, 1.0) };
        let mask = self.input_targets();
        let tick = self.current_tick();
        let recording = self.rec.state == REC_ON && self.playing;
        let mut n = 0;
        for ti in 0..MAX_TRACKS {
            if mask & (1 << ti) == 0 {
                continue;
            }
            n += 1;
            let t = &mut self.tracks[ti];
            if lane < 2 {
                if ti == 0 && t.inst == InstKind::Synth {
                    self.rec.ctl_main[lane as usize] = Some(if lane == CTL_BEND { v * super::clips::CLIP_BEND_ST } else { v });
                } else if let Some(p) = t.poly.as_deref_mut().filter(|_| lane == CTL_BEND) {
                    p.set_bend(v * super::clips::CLIP_BEND_ST);
                } else if let Some(syn) = t.synth.as_deref_mut().filter(|_| t.inst == InstKind::Synth) {
                    if lane == CTL_BEND {
                        syn.pitch_bend_st = v * super::clips::CLIP_BEND_ST;
                    } else {
                        syn.mod_wheel = v;
                    }
                }
            }
            if recording && self.tracks[ti].armed {
                self.record_ctl(ti, lane, v, tick);
            }
        }
        n
    }

    /// Live controller values for the main synth since the last call (pitch bend in semitones,
    /// mod wheel).
    pub fn take_input_ctl0(&mut self) -> [Option<f32>; 2] {
        core::mem::take(&mut self.rec.ctl_main)
    }

    /// Raw MIDI bytes from an external device. Returns 1 when the message was understood.
    pub fn midi_in(&mut self, status: u8, d1: u8, d2: u8) -> bool {
        let (d1, d2) = (d1 & 0x7F, d2 & 0x7F);
        match status & 0xF0 {
            0x90 if d2 > 0 => {
                if self.rec.sustained & (1u128 << d1) != 0 {
                    self.rec.sustained &= !(1u128 << d1);
                    self.input_note(d1, 0.0);
                }
                let ch = status & 0x0F;
                let mask = self.input_targets() & self.channel_mask(ch);
                self.input_mask(mask, d1, d2 as f32 / 127.0);
            }
            0x80 | 0x90 => {
                if self.rec.sustain {
                    self.rec.sustained |= 1u128 << d1;
                } else {
                    self.input_note_rel(d1, if status & 0xF0 == 0x80 { d2 as f32 / 127.0 } else { 0.5 });
                }
            }
            0xE0 => {
                let v = ((d2 as i32) << 7 | d1 as i32) - 8192;
                self.input_ctl(CTL_BEND, v as f32 / 8192.0);
            }
            0xB0 => match d1 {
                1 => {
                    self.input_ctl(CTL_MOD, d2 as f32 / 127.0);
                }
                64 => {
                    self.rec.sustain = d2 >= 64;
                    if !self.rec.sustain {
                        let held = core::mem::take(&mut self.rec.sustained);
                        for k in 0..128u8 {
                            if held & (1u128 << k) != 0 {
                                self.input_note(k, 0.0);
                            }
                        }
                    }
                }
                120 | 123 => self.input_all_off(),
                _ => return false,
            },
            0xD0 => {
                self.input_ctl(CTL_PRESSURE, d1 as f32 / 127.0);
            }
            0xA0 => {
                self.input_ctl(CTL_PRESSURE, d2 as f32 / 127.0);
            }
            _ => return false,
        }
        true
    }

    // ---- recording ----

    fn quantise(&self, tick: f64) -> f64 {
        let g = self.rec.grid();
        if g > 0.0 {
            (tick / g).round() * g
        } else {
            tick
        }
    }

    /// Content tick of take `tk`'s clip that sounds at absolute tick `tick`.
    fn take_content(&self, tk: &Take, tick: f64) -> Option<f64> {
        let (_, p) = self.placement(tk.placement)?;
        let c = self.midi_clips.get(tk.clip as usize)?.as_ref()?;
        let local = tick - (p.start - p.offset);
        let looped = (p.looped || c.looped) && c.length > 0.0;
        Some(c.content_at(looped, local).unwrap_or(local + c.start_mark.max(0.0)).max(0.0))
    }

    fn record_event(&mut self, track: usize, e: NoteEvent, tick: f64) {
        let Some(tk) = self.rec.take_of(track) else { return };
        if e.on {
            if self.rec.notes.len() >= MAX_REC_NOTES {
                return;
            }
            if let Some(i) = self.rec.notes.iter().rposition(|n| n.track as usize == track && n.pitch == e.note && n.len < 0.0) {
                self.close_rec(i, tick, 0.5);
            }
            let q = self.quantise(tick);
            let Some(start) = self.take_content(&tk, q) else { return };
            let ahead = q > tick + 0.5;
            let mut n = Note::new(start, MIN_REC_LEN, e.note, e.vel);
            n.mute = ahead;
            let Some(c) = self.midi_clips.get_mut(tk.clip as usize).and_then(|c| c.as_mut()) else { return };
            let Some(&id) = c.add_notes(&[n]).first() else { return };
            if ahead {
                self.rec.unmute.push((tk.clip, id, q));
            }
            if self.rec.orig.len() < MAX_ORIG {
                self.rec.orig.push((tk.clip, id, start + (tick - q)));
            }
            self.rec.notes.push(RecNote { track: track as u8, pitch: e.note, vel: e.vel, start: q, len: -1.0, rel: 0.5, clip: tk.clip, id, orig: tick });
            self.rec.rev = self.rec.rev.wrapping_add(1);
        } else {
            let rel = self.rec.rel[e.note as usize];
            let Some(i) = self.rec.notes.iter().rposition(|n| n.track as usize == track && n.pitch == e.note && n.len < 0.0) else { return };
            self.close_rec(i, tick, rel);
        }
    }

    /// Ends recorded note `i` at absolute tick `tick` with release velocity `rel`.
    fn close_rec(&mut self, i: usize, tick: f64, rel: f32) {
        let r = self.rec.notes[i];
        let len = Self::span(r.start, tick, self.loop_on, self.loop_start, self.loop_end).max(MIN_REC_LEN);
        self.rec.notes[i].len = len;
        self.rec.notes[i].rel = rel;
        if let Some(c) = self.midi_clips.get_mut(r.clip as usize).and_then(|c| c.as_mut()) {
            if let Some(k) = c.note_index(r.id) {
                c.notes[k].len = len;
                c.notes[k].rel = rel;
                c.rev = c.rev.wrapping_add(1);
            }
        }
        self.rec.rev = self.rec.rev.wrapping_add(1);
    }

    /// Opens a note on every take for each key still held through the input at `at`.
    fn record_held(&mut self, at: f64) {
        for k in 0..self.rec.takes.len() {
            let tr = self.rec.takes[k].track as usize;
            for note in 0..128u8 {
                if self.input_held[note as usize] & (1u32 << tr) != 0 {
                    let vel = self.rec.held_vel[note as usize];
                    self.record_event(tr, NoteEvent { on: true, note, vel }, at);
                }
            }
        }
    }

    fn record_ctl(&mut self, track: usize, lane: u8, v: f32, tick: f64) {
        let Some(tk) = self.rec.take_of(track) else { return };
        let Some(at) = self.take_content(&tk, tick) else { return };
        let Some(c) = self.midi_clips.get_mut(tk.clip as usize).and_then(|c| c.as_mut()) else { return };
        if c.ctl.len() >= MAX_CTL_POINTS {
            return;
        }
        // Points closer than a 1/128 note on one lane replace each other.
        let i = c.ctl.partition_point(|p| p.tick <= at);
        if i > 0 && c.ctl[i - 1].lane == lane && at - c.ctl[i - 1].tick < PPQN / 32.0 && (c.ctl[i - 1].val - v).abs() < 0.02 {
            return;
        }
        c.ctl.insert(i, CtlPoint { tick: at, lane, val: v });
        c.rev = c.rev.wrapping_add(1);
        self.rec.rev = self.rec.rev.wrapping_add(1);
    }

    /// Ticks from `a` to `b`, across one loop wrap when `b` is before `a`.
    fn span(a: f64, b: f64, loop_on: bool, ls: f64, le: f64) -> f64 {
        let d = if b >= a { b - a } else if loop_on { (le - a) + (b - ls) } else { 0.0 };
        d.max(1.0)
    }

    /// The punch range when punching is on: [loop start, loop end).
    fn punch_range(&self) -> Option<(f64, f64)> {
        (self.loop_end > self.loop_start).then_some((self.loop_start, self.loop_end))
    }

    /// Starts recording. A stopped transport starts after `count_in_bars` bars of metronome; a
    /// running one records at once (or at the punch-in point). With no armed track the selected
    /// MIDI track is armed.
    pub fn record_start(&mut self, count_in_bars: u8, quant: u8) {
        self.rec.count_in_bars = count_in_bars.min(MAX_COUNT_IN_BARS);
        self.rec.quant = quant.min(REC_QUANT.len() as u8 - 1);
        if !self.tracks.iter().any(|t| t.used && t.armed && t.is_midi()) && self.selected >= 0 {
            let s = self.selected as usize;
            self.arm_track(s, true);
        }
        self.rec.notes.clear();
        self.rec.takes.clear();
        self.rec.takes_made = false;
        self.rec.pass = 0;
        if self.playing {
            self.begin_take();
            return;
        }
        let bpm = if self.bpm > 0.0 { self.bpm } else { 120.0 };
        let (bpb, qpb) = self.console.count_in_meter(self.current_tick(), self.metronome.beats_per_bar);
        let beats = self.rec.count_in_bars as u64 * bpb as u64;
        if beats == 0 {
            self.begin_take();
            return;
        }
        self.rec.beat_len = ((60.0 / bpm) * qpb * self.sr as f64).round().max(1.0) as u64;
        self.rec.count_left = beats * self.rec.beat_len;
        self.rec.beat_pos = 0;
        self.rec.beat_i = 0;
        self.rec.state = REC_COUNT_IN;
    }

    fn begin_take(&mut self) {
        self.rec.start_tick = self.current_tick();
        self.rec.last_tick = self.rec.start_tick;
        self.rec.state = if self.rec.punch_in && self.punch_range().is_some() { REC_WAIT } else { REC_ON };
        self.play();
        if self.rec.state == REC_ON {
            let at = self.rec.start_tick;
            self.start_takes(at);
        }
    }

    /// One sample of the count-in: a click on every beat, then the transport starts.
    pub(super) fn tick_count_in(&mut self) {
        if self.rec.count_left == 0 {
            self.begin_take();
            return;
        }
        if self.rec.beat_pos == 0 {
            let bpb = self.console.count_in_meter(self.current_tick(), self.metronome.beats_per_bar).0;
            self.metronome.trigger(self.rec.beat_i % bpb == 0, self.sr);
            self.rec.beat_i += 1;
        }
        self.rec.beat_pos += 1;
        if self.rec.beat_pos >= self.rec.beat_len {
            self.rec.beat_pos = 0;
        }
        self.rec.count_left -= 1;
    }

    /// Opens a take on every armed MIDI track at `at` (one undo step for the take).
    fn start_takes(&mut self, at: f64) {
        if self.rec.takes_made {
            return;
        }
        self.rec.takes_made = true;
        self.checkpoint(0, 0);
        let looping = self.loop_on && self.loop_end > self.loop_start && at >= self.loop_start - 1.0 && at < self.loop_end;
        let start = if looping {
            self.loop_start
        } else if self.rec.punch_in && self.punch_range().is_some() {
            self.loop_start.min(at)
        } else {
            (at / TAKE_GRID).floor() * TAKE_GRID
        }
        .max(0.0);
        self.rec.start_tick = start;
        let first_len = if looping { self.loop_end - self.loop_start } else { (at - start).max(TAKE_GRID) };
        for ti in 0..MAX_TRACKS {
            let t = &self.tracks[ti];
            if !(t.used && t.armed && t.is_midi() && t.frozen.is_none()) {
                continue;
            }
            if self.rec.overdub {
                let found = t.placements.iter().find(|p| matches!(p.clip, ClipRef::Midi(_)) && p.start <= at + 1e-6 && at < p.end()).copied();
                if let Some(p) = found {
                    let ClipRef::Midi(ci) = p.clip else { continue };
                    self.rec.takes.push(Take { track: ti as u8, placement: p.id, clip: ci, new_clip: false, start: p.start });
                    continue;
                }
            }
            let ci = Self::free_slot(&mut self.midi_clips, MidiClip { length: first_len, looped: false, ..Default::default() });
            if ci < 0 {
                continue;
            }
            let pid = self.add_placement(ti, ClipRef::Midi(ci as u32), start, first_len, 0.0, false);
            if pid < 0 {
                self.midi_clips[ci as usize] = None;
                continue;
            }
            self.rec.takes.push(Take { track: ti as u8, placement: pid as u32, clip: ci as u32, new_clip: true, start });
        }
        self.record_held(at);
        self.rec.rev = self.rec.rev.wrapping_add(1);
    }

    /// Ends the notes still held in the take at absolute tick `at`.
    fn close_held(&mut self, at: f64) {
        let (lo, ls, le) = (self.loop_on, self.loop_start, self.loop_end);
        for i in 0..self.rec.notes.len() {
            let r = self.rec.notes[i];
            if r.len >= 0.0 {
                continue;
            }
            let len = Self::span(r.start, at, lo, ls, le).max(MIN_REC_LEN);
            self.rec.notes[i].len = len;
            if let Some(c) = self.midi_clips.get_mut(r.clip as usize).and_then(|c| c.as_mut()) {
                if let Some(k) = c.note_index(r.id) {
                    c.notes[k].len = len;
                }
            }
        }
    }

    fn flush_unmute(&mut self, all: bool, tick: f64) {
        let mut i = 0;
        while i < self.rec.unmute.len() {
            let (ci, id, at) = self.rec.unmute[i];
            if all || tick > at + 1.0 {
                if let Some(c) = self.midi_clips.get_mut(ci as usize).and_then(|c| c.as_mut()) {
                    if let Some(k) = c.note_index(id) {
                        c.notes[k].mute = false;
                    }
                }
                self.rec.unmute.swap_remove(i);
            } else {
                i += 1;
            }
        }
    }

    /// Grows placement `pid` (and its clip when the take made it) to reach absolute tick `to`.
    fn grow_take(&mut self, tk: Take, to: f64) {
        let Some((ti, pi)) = self.find_placement(tk.placement) else { return };
        let t = &mut self.tracks[ti];
        let p = &mut t.placements[pi];
        let want = to - p.start;
        if want <= p.length {
            return;
        }
        p.length = want;
        t.max_len = t.max_len.max(want);
        if let Some(c) = self.midi_clips.get_mut(tk.clip as usize).and_then(|c| c.as_mut()) {
            let local = want + p.offset;
            if tk.new_clip || (!c.looped && !p.looped && c.length < local) {
                if c.loop_len <= 0.0 || (c.loop_start <= 0.0 && (c.loop_len - c.length).abs() < 1e-6) {
                    c.loop_len = 0.0;
                }
                c.length = c.length.max(local);
            }
        }
    }

    /// Per-sample recording work: punch in / out, loop passes, growing takes, held notes.
    pub(super) fn rec_tick(&mut self) {
        let bpm = if self.bpm > 0.0 { self.bpm } else { 120.0 };
        self.rec.clock += bpm / 60.0 / self.sr as f64;
        if !(self.rec.state == REC_ON || self.rec.state == REC_WAIT) || !self.playing {
            return;
        }
        let tick = self.current_tick();
        let wrapped = tick < self.rec.last_tick - 1.0;
        self.rec.last_tick = tick;
        let punch = self.punch_range();
        if self.rec.state == REC_WAIT {
            match punch {
                Some((a, b)) if tick >= a - 0.5 && tick < b => {
                    self.rec.state = REC_ON;
                    self.start_takes(tick);
                }
                None => {
                    self.rec.state = REC_ON;
                    self.start_takes(tick);
                }
                _ => return,
            }
        }
        if self.rec.punch_out && !self.loop_on {
            if let Some((_, b)) = punch {
                if tick >= b && self.rec.takes_made {
                    self.commit_recording(b);
                    return;
                }
            }
        }
        if wrapped && self.rec.takes_made {
            // A new loop pass: notes held across the seam end there, and the pass is its own undo step.
            let (ls, le) = (self.loop_start, self.loop_end);
            self.close_held(le);
            self.flush_unmute(true, tick);
            if self.rec.lanes {
                for k in 0..self.rec.takes.len() {
                    let tk = self.rec.takes[k];
                    if tk.new_clip {
                        self.takes_keep_pass(tk.track as usize, tk.placement, tk.clip);
                    }
                }
                self.rec.notes.clear();
            }
            self.rec.pass += 1;
            self.last_edit = (u32::MAX, u32::MAX);
            self.checkpoint(0, 0);
            // Keys held across the loop point go on from the loop start.
            self.record_held(ls);
        }
        if !self.rec.takes_made {
            self.start_takes(tick);
        }
        for i in 0..self.rec.takes.len() {
            let tk = self.rec.takes[i];
            self.grow_take(tk, tick);
        }
        if !self.rec.unmute.is_empty() {
            self.flush_unmute(false, tick);
        }
        let (lo, ls, le) = (self.loop_on, self.loop_start, self.loop_end);
        for i in 0..self.rec.notes.len() {
            let r = self.rec.notes[i];
            if r.len >= 0.0 {
                continue;
            }
            let len = Self::span(r.start, tick, lo, ls, le).max(MIN_REC_LEN);
            if let Some(c) = self.midi_clips.get_mut(r.clip as usize).and_then(|c| c.as_mut()) {
                if let Some(k) = c.note_index(r.id) {
                    c.notes[k].len = len;
                }
            }
        }
        self.rec.rev = self.rec.rev.wrapping_add(1);
    }

    /// Stops recording (the transport keeps running) and writes the take.
    pub fn record_stop(&mut self) {
        match self.rec.state {
            REC_ON | REC_WAIT => {
                let at = self.current_tick();
                self.commit_recording(at);
            }
            REC_COUNT_IN => self.rec.state = REC_OFF,
            _ => {}
        }
    }

    /// Ends the takes at absolute tick `at`: held notes end, new take clips end on whole bars,
    /// empty new takes are removed and (without overdub) the material under a take is cut away.
    /// Returns the number of takes holding notes.
    pub fn commit_recording(&mut self, at: f64) -> usize {
        self.rec.state = REC_OFF;
        self.close_held(at);
        self.flush_unmute(true, at);
        let bar = PPQN * self.metronome.beats_per_bar.max(1) as f64;
        let takes = core::mem::take(&mut self.rec.takes);
        let mut made = 0;
        for tk in takes {
            let has = self.midi_clips.get(tk.clip as usize).and_then(|c| c.as_ref()).is_some_and(|c| !c.notes.is_empty() || !c.ctl.is_empty());
            let Some((ti, p)) = self.placement(tk.placement) else { continue };
            if !tk.new_clip {
                made += has as usize;
                continue;
            }
            if !has {
                self.remove_placement(tk.placement);
                if let Some(c) = self.midi_clips.get_mut(tk.clip as usize) {
                    *c = None;
                }
                continue;
            }
            made += 1;
            let end_notes = self.midi_clips[tk.clip as usize].as_ref().map_or(0.0, |c| c.notes.iter().map(|n| n.start + n.len).fold(0.0, f64::max));
            let length = (p.length.max(end_notes) / bar).ceil().max(1.0) * bar;
            if let Some(c) = self.midi_clips.get_mut(tk.clip as usize).and_then(|c| c.as_mut()) {
                c.length = length;
                c.loop_len = 0.0;
                c.loop_start = 0.0;
                c.rev = c.rev.wrapping_add(1);
            }
            self.trim_placement(tk.placement, p.start, length, 0.0, false);
            if !self.rec.overdub {
                self.cut_under(ti, tk.placement, p.start, p.start + length);
            }
        }
        self.rec.notes.clear();
        self.rec.takes_made = false;
        self.rec.rev = self.rec.rev.wrapping_add(1);
        self.jump = true;
        made
    }

    /// Cuts [a, b) out of every placement on `track` except `keep`.
    fn cut_under(&mut self, track: usize, keep: u32, a: f64, b: f64) {
        let ps: Vec<super::Placement> = self.tracks[track].placements.iter().copied().filter(|p| p.id != keep && p.start < b && p.end() > a).collect();
        for p in ps {
            if p.start >= a && p.end() <= b {
                self.remove_placement(p.id);
            } else if p.start < a && p.end() > b {
                self.trim_placement(p.id, p.start, a - p.start, p.offset, p.looped);
                self.add_placement(track, p.clip, b, p.end() - b, p.offset + (b - p.start), p.looped);
            } else if p.start < a {
                self.trim_placement(p.id, p.start, a - p.start, p.offset, p.looped);
            } else {
                let cut = b - p.start;
                self.trim_placement(p.id, b, p.length - cut, p.offset + cut, p.looped);
            }
        }
    }

    /// Notes of `track`'s current take: (absolute start, length so far, pitch, vel, release vel).
    pub fn record_notes(&self, track: usize, out: &mut [f32]) -> usize {
        let at = self.current_tick();
        let mut n = 0;
        for r in self.rec.notes.iter().filter(|r| r.track as usize == track) {
            let Some(o) = out.get_mut(n * 5..n * 5 + 5) else { break };
            let len = if r.len < 0.0 { Self::span(r.start, at, self.loop_on, self.loop_start, self.loop_end) } else { r.len };
            o.copy_from_slice(&[r.start as f32, len as f32, r.pitch as f32, r.vel, r.rel]);
            n += 1;
        }
        n
    }

    /// Placement of the take on `track`, if one is recording.
    pub fn record_take(&self, track: usize) -> Option<u32> {
        self.rec.take_of(track).map(|t| t.placement)
    }

    /// Re-quantises the recorded notes of `clip` from their played timing (`quant` 0 = played
    /// timing). One undo step; returns the notes moved.
    pub fn record_requantise(&mut self, clip: u32, quant: u8) -> usize {
        let g = REC_QUANT.get(quant as usize).copied().unwrap_or(0.0);
        let orig: Vec<(u32, f64)> = self.rec.orig.iter().filter(|o| o.0 == clip).map(|o| (o.1, o.2)).collect();
        if orig.is_empty() || !matches!(self.midi_clips.get(clip as usize), Some(Some(_))) {
            return 0;
        }
        self.checkpoint(0, 0);
        let Some(c) = self.midi_clips.get_mut(clip as usize).and_then(|c| c.as_mut()) else { return 0 };
        let mut n = 0;
        for (id, start) in orig {
            let Some(k) = c.note_index(id) else { continue };
            let s = if g > 0.0 { (start / g).round() * g } else { start }.max(0.0);
            if (c.notes[k].start - s).abs() > 1e-9 {
                c.notes[k].start = s;
                n += 1;
            }
        }
        c.sort_notes();
        c.rev = c.rev.wrapping_add(1);
        self.jump = true;
        n
    }

    // ---- capture ----

    fn capture_event(&mut self, track: usize, e: NoteEvent, tick: f64) {
        let clock = self.rec.clock;
        let cap = &mut self.rec.capture;
        if e.on {
            if cap.len() >= CAPTURE_MAX {
                cap.remove(0);
            }
            let t = if self.playing { tick } else { f64::NAN };
            cap.push(CapNote { track: track as u8, pitch: e.note, vel: e.vel, on: clock, off: f64::NAN, tick: t });
        } else if let Some(n) = cap.iter_mut().rev().find(|n| n.track as usize == track && n.pitch == e.note && n.off.is_nan()) {
            n.off = clock;
        }
    }

    /// Notes of the last phrase played into `track` (after the last pause of `CAPTURE_GAP_BEATS`).
    pub fn capture_phrase(&self, track: usize) -> Vec<CapNote> {
        let mine: Vec<CapNote> = self.rec.capture.iter().copied().filter(|n| n.track as usize == track).collect();
        let Some(last) = mine.last() else { return Vec::new() };
        let mut from = mine.len() - 1;
        let mut reach = if last.off.is_nan() { self.rec.clock } else { last.off }.max(last.on);
        let mut lo = last.on;
        for i in (0..mine.len()).rev() {
            let n = mine[i];
            let end = if n.off.is_nan() { self.rec.clock } else { n.off };
            if end + CAPTURE_GAP_BEATS < lo && n.on + CAPTURE_GAP_BEATS < lo {
                break;
            }
            lo = lo.min(n.on);
            reach = reach.max(end);
            from = i;
        }
        let _ = reach;
        mine[from..].to_vec()
    }

    /// CAPTURE: the last phrase played into `track` (None = the first armed or the selected track)
    /// as a new clip at tick `at` (NaN = playhead); while it was played with the transport running
    /// it keeps its bar position. Returns the placement id or -1.
    pub fn capture(&mut self, track: Option<usize>, at: f64) -> i32 {
        let track = match track {
            Some(t) => t,
            None => {
                let m = self.input_targets();
                if m == 0 {
                    return -1;
                }
                m.trailing_zeros() as usize
            }
        };
        if !self.tracks.get(track).is_some_and(|t| t.used && t.is_midi()) {
            return -1;
        }
        let ph = self.capture_phrase(track);
        let Some(first) = ph.first().copied() else { return -1 };
        let bar = PPQN * self.metronome.beats_per_bar.max(1) as f64;
        let timed = ph.iter().all(|n| n.tick.is_finite());
        let (start, lead) = if timed {
            let s = (first.tick / bar).floor() * bar;
            (s.max(0.0), first.tick - s.max(0.0))
        } else {
            let a = if at.is_finite() { at.max(0.0) } else { self.current_tick() };
            (a, 0.0)
        };
        let clock = self.rec.clock;
        let notes: Vec<Note> = ph
            .iter()
            .map(|n| {
                let s = lead + (n.on - first.on) * PPQN;
                let off = if n.off.is_nan() { clock } else { n.off };
                Note::new(s.max(0.0), ((off - n.on) * PPQN).max(MIN_REC_LEN), n.pitch, n.vel)
            })
            .collect();
        let end = notes.iter().map(|n| n.start + n.len).fold(0.0, f64::max);
        let length = (end / bar).ceil().max(1.0) * bar;
        self.checkpoint(0, 0);
        let mut c = MidiClip { length, looped: true, ..Default::default() };
        c.add_notes(&notes);
        let ci = Self::free_slot(&mut self.midi_clips, c);
        if ci < 0 {
            return -1;
        }
        let pid = self.add_placement(track, ClipRef::Midi(ci as u32), start, length, 0.0, false);
        if pid < 0 {
            self.midi_clips[ci as usize] = None;
        }
        pid
    }

    /// Notes available to CAPTURE on the input target.
    pub fn capture_count(&self) -> usize {
        let m = self.input_targets();
        if m == 0 {
            return 0;
        }
        self.capture_phrase(m.trailing_zeros() as usize).len()
    }

    // ---- step input ----

    fn step_event(&mut self, e: NoteEvent) {
        let bit = 1u128 << e.note;
        if e.on {
            if self.rec.step_keys & bit != 0 {
                return;
            }
            if self.rec.step_keys == 0 {
                self.last_edit = (u32::MAX, u32::MAX);
                self.checkpoint(0, 0);
            }
            self.rec.step_keys |= bit;
            let (pos, len) = (self.rec.step_pos.max(0.0), self.rec.step_len.max(MIN_REC_LEN));
            let Some(c) = self.midi_clips.get_mut(self.rec.step_clip as usize).and_then(|c| c.as_mut()) else { return };
            if c.notes.iter().any(|n| n.pitch == e.note && (n.start - pos).abs() < 1e-6) {
                return;
            }
            c.add_notes(&[Note::new(pos, len, e.note, e.vel)]);
            if !c.looped && c.length < pos + len {
                c.length = pos + len;
            }
            self.rec.rev = self.rec.rev.wrapping_add(1);
        } else if self.rec.step_keys & bit != 0 {
            self.rec.step_keys &= !bit;
            if self.rec.step_keys == 0 {
                self.rec.step_pos += self.rec.step_len.max(MIN_REC_LEN);
                self.rec.rev = self.rec.rev.wrapping_add(1);
            }
        }
    }

    // ---- settings ----

    /// Recording field `field` (see the contract).
    pub fn record_field_set(&mut self, field: u32, v: f32) -> bool {
        if !v.is_finite() {
            return false;
        }
        let r = &mut self.rec;
        match field {
            0 => r.count_in_bars = v.clamp(0.0, MAX_COUNT_IN_BARS as f32) as u8,
            1 => r.quant = v.clamp(0.0, (REC_QUANT.len() - 1) as f32) as u8,
            6 => r.overdub = v >= 0.5,
            7 => r.punch_in = v >= 0.5,
            8 => r.punch_out = v >= 0.5,
            10 => {
                r.step_on = v >= 0.5;
                r.step_keys = 0;
            }
            11 => r.step_pos = (v as f64).max(0.0),
            12 => r.step_len = (v as f64).max(MIN_REC_LEN),
            13 => {
                r.step_clip = if v >= 0.0 { v as i32 } else { -1 };
                r.step_keys = 0;
            }
            _ => return false,
        }
        true
    }

    pub fn record_field(&self, field: u32) -> f32 {
        let r = &self.rec;
        match field {
            0 => r.count_in_bars as f32,
            1 => r.quant as f32,
            2 => r.state as f32,
            3 => r.count_in_beats_left(),
            4 => r.start_tick as f32,
            5 => r.notes.len() as f32,
            6 => r.overdub as u8 as f32,
            7 => r.punch_in as u8 as f32,
            8 => r.punch_out as u8 as f32,
            9 => r.pass as f32,
            10 => r.step_on as u8 as f32,
            11 => r.step_pos as f32,
            12 => r.step_len as f32,
            13 => r.step_clip as f32,
            14 => self.capture_count() as f32,
            15 => r.rev as f32,
            _ => 0.0,
        }
    }

    // ---- read-back ----

    /// Instrument state of `track` (see the contract): kind, arm, select, recording, kit pad
    /// activity (clears the hit latches) and sampler voice positions.
    pub fn write_inst_state(&mut self, track: usize, out: &mut [f32]) -> usize {
        if out.len() < INST_STATE_LEN {
            return 0;
        }
        out[..INST_STATE_LEN].fill(0.0);
        for v in &mut out[INST_STATE_HEAD + INST_STATE_PADS..INST_STATE_LEN] {
            *v = -1.0;
        }
        let selected = self.selected;
        let rec_state = self.rec.state;
        let beats_left = self.rec.count_in_beats_left();
        let pending = self.rec.notes.iter().filter(|r| r.track as usize == track).count();
        let synth_ok = if track < MAX_TRACKS && self.tracks[track].kind == TrackKind::Midi { self.instrument_available(track, InstKind::Synth) } else { REASON_TRACK };
        let Some(t) = self.tracks.get_mut(track).filter(|t| t.used) else {
            out[0] = -1.0;
            return INST_STATE_LEN;
        };
        out[0] = match t.kind {
            TrackKind::Audio => -1.0,
            TrackKind::Synth => 1.0,
            _ => t.inst as u8 as f32,
        };
        out[1] = t.armed as u8 as f32;
        out[2] = (selected == track as i32) as u8 as f32;
        out[3] = rec_state as f32;
        out[4] = beats_left;
        out[5] = pending as f32;
        out[6] = t.inst_voices() as f32;
        out[7] = synth_ok as f32;
        if let Some(k) = t.kit.as_deref_mut().filter(|_| t.inst == InstKind::DrumKit) {
            out[8] = k.get(super::inst_drumkit::kf::BANK);
            out[9] = k.get(super::inst_drumkit::kf::PAD);
            out[10] = k.pads_used().count() as f32;
            out[11] = k.inserts.len() as f32;
            out[12] = k.pads.iter().any(|p| p.get(super::inst_drumkit::pf::SOLO) >= 0.5) as u8 as f32;
            k.activity(&mut out[INST_STATE_HEAD..INST_STATE_HEAD + INST_STATE_PADS]);
        }
        if let Some(s) = t.smp.as_deref().filter(|_| t.inst == InstKind::Sampler) {
            let n = s.voice_positions(&mut out[INST_STATE_HEAD + INST_STATE_PADS..INST_STATE_LEN]);
            out[13] = n as f32;
        }
        if let Some(s) = t.ssmp.as_deref().filter(|_| t.inst == InstKind::SimpleSampler) {
            let n = s.voice_positions(&mut out[INST_STATE_HEAD + INST_STATE_PADS..INST_STATE_LEN]);
            out[13] = n as f32;
        }
        INST_STATE_LEN
    }
}

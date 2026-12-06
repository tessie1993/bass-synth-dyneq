//! Live input to track instruments (on-screen keyboard, pads), arm / select, MIDI recording with
//! count-in and record quantise, and the per-track instrument read-back.

use super::clips::{MidiClip, Note};
use super::{ClipRef, InstKind, NoteEvent, Session, Sink, TrackKind, MAX_TRACKS, PPQN, REASON_TRACK};

pub const MAX_INPUT: usize = 64;
pub const MAX_REC_NOTES: usize = 8192;
pub const REC_OFF: u8 = 0;
pub const REC_COUNT_IN: u8 = 1;
pub const REC_ON: u8 = 2;
pub const MAX_COUNT_IN_BARS: u8 = 4;
/// Record quantise grids in ticks: off, 1/4, 1/4T, 1/8, 1/8T, 1/16, 1/16T.
pub const REC_QUANT: [f64; 7] = [0.0, 960.0, 640.0, 480.0, 320.0, 240.0, 160.0];

pub const INST_STATE_HEAD: usize = 16;
pub const INST_STATE_PADS: usize = 128;
pub const INST_STATE_VOICES: usize = 32;
pub const INST_STATE_LEN: usize = INST_STATE_HEAD + INST_STATE_PADS + INST_STATE_VOICES;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RecNote {
    pub track: u8,
    pub pitch: u8,
    pub vel: f32,
    pub start: f64,
    /// Length in ticks; negative while the key is held.
    pub len: f64,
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
            notes: Vec::with_capacity(MAX_REC_NOTES),
        }
    }

    pub fn count_in_beats_left(&self) -> f32 {
        if self.state != REC_COUNT_IN {
            return 0.0;
        }
        (self.count_left as f64 / self.beat_len.max(1) as f64).ceil() as f32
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
        self.selected = if track >= 0 && (track as usize) < MAX_TRACKS && self.tracks[track as usize].used {
            track
        } else {
            -1
        };
    }

    pub fn arm_track(&mut self, track: usize, on: bool) -> bool {
        let Some(t) = self.tracks.get_mut(track).filter(|t| t.used && t.is_midi()) else {
            return false;
        };
        t.armed = on;
        true
    }

    /// Tracks that hear the input: every armed MIDI track, else the selected track.
    pub fn input_targets(&self) -> u8 {
        let mut m = 0u8;
        for (i, t) in self.tracks.iter().enumerate() {
            if t.used && t.armed && t.is_midi() {
                m |= 1 << i;
            }
        }
        if m == 0 && self.selected >= 0 {
            let i = self.selected as usize;
            if self.tracks.get(i).is_some_and(|t| t.used && t.is_midi()) {
                m = 1 << i;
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
        let mask = if vel > 0.0 {
            self.input_targets()
        } else {
            self.input_held[note as usize]
        };
        self.input_mask(mask, note, vel)
    }

    /// An input note for one track (a pad grid or keyboard shown for that track).
    pub fn input_note_track(&mut self, track: usize, note: u8, vel: f32) -> bool {
        if !self.tracks.get(track).is_some_and(|t| t.used && t.is_midi()) {
            return false;
        }
        let note = note & 0x7F;
        let mask = if vel > 0.0 {
            1u8 << track
        } else {
            self.input_held[note as usize] & (1u8 << track)
        };
        self.input_mask(mask, note, vel) > 0
    }

    fn input_mask(&mut self, mask: u8, note: u8, vel: f32) -> usize {
        let on = vel > 0.0;
        let mut n = 0;
        for i in 0..MAX_TRACKS {
            if mask & (1 << i) == 0 {
                continue;
            }
            if self.queue(
                i,
                NoteEvent {
                    on,
                    note,
                    vel: vel.clamp(0.0, 1.0),
                },
            ) {
                n += 1;
                if on {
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
        for note in 0..128u8 {
            let m = self.input_held[note as usize];
            if m != 0 {
                self.input_mask(m, note, 0.0);
            }
        }
    }

    /// Plays the track's instrument directly (auditioning; never recorded).
    pub fn inst_note(&mut self, track: usize, note: u8, vel: f32) -> bool {
        if track == 0 {
            return false;
        }
        let bpm = if self.bpm > 0.0 { self.bpm as f32 } else { 120.0 };
        let Self {
            tracks,
            pool,
            events,
            n_events,
            ..
        } = self;
        let Some(t) = tracks.get_mut(track).filter(|t| t.used && t.is_midi()) else {
            return false;
        };
        let mut sink = Sink {
            ev: events,
            n_ev: n_events,
            to_synth: false,
            bpm,
        };
        let e = NoteEvent {
            on: vel > 0.0,
            note: note & 0x7F,
            vel: vel.clamp(0.0, 1.0),
        };
        Self::emit(t, &mut sink, pool, e);
        true
    }

    /// Delivers queued input to the instruments and the recorder (start of a sample).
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
                let Self {
                    tracks,
                    pool,
                    events,
                    n_events,
                    ..
                } = self;
                let Some(t) = tracks.get_mut(ti).filter(|t| t.used) else {
                    continue;
                };
                if t.frozen.is_some() {
                    continue;
                }
                let mut sink = Sink {
                    ev: events,
                    n_ev: n_events,
                    to_synth: ti == 0,
                    bpm,
                };
                Self::emit(t, &mut sink, pool, e);
            }
            if recording && self.tracks[ti].armed {
                self.record_event(ti, e, tick);
            }
        }
    }

    // ---- recording ----

    fn record_event(&mut self, track: usize, e: NoteEvent, tick: f64) {
        let notes = &mut self.rec.notes;
        if e.on {
            if notes.len() < MAX_REC_NOTES {
                notes.push(RecNote {
                    track: track as u8,
                    pitch: e.note,
                    vel: e.vel,
                    start: tick,
                    len: -1.0,
                });
            }
        } else if let Some(n) = notes
            .iter_mut()
            .rev()
            .find(|n| n.track as usize == track && n.pitch == e.note && n.len < 0.0)
        {
            n.len = Self::span(n.start, tick, self.loop_on, self.loop_start, self.loop_end);
        }
    }

    /// Ticks from `a` to `b`, across one loop wrap when `b` is before `a`.
    fn span(a: f64, b: f64, loop_on: bool, ls: f64, le: f64) -> f64 {
        let d = if b >= a {
            b - a
        } else if loop_on {
            (le - a) + (b - ls)
        } else {
            0.0
        };
        d.max(1.0)
    }

    /// Starts recording. A stopped transport starts after `count_in_bars` bars of metronome; a
    /// running one records at once. With no armed track the selected MIDI track is armed.
    pub fn record_start(&mut self, count_in_bars: u8, quant: u8) {
        self.rec.count_in_bars = count_in_bars.min(MAX_COUNT_IN_BARS);
        self.rec.quant = quant.min(REC_QUANT.len() as u8 - 1);
        if !self.tracks.iter().any(|t| t.used && t.armed && t.is_midi()) && self.selected >= 0 {
            let s = self.selected as usize;
            self.arm_track(s, true);
        }
        self.rec.notes.clear();
        if self.playing {
            self.rec.state = REC_ON;
            self.rec.start_tick = self.current_tick();
            return;
        }
        let bpm = if self.bpm > 0.0 { self.bpm } else { 120.0 };
        let beats = self.rec.count_in_bars as u64 * self.metronome.beats_per_bar.max(1) as u64;
        if beats == 0 {
            self.begin_take();
            return;
        }
        self.rec.beat_len = ((60.0 / bpm) * self.sr as f64).round().max(1.0) as u64;
        self.rec.count_left = beats * self.rec.beat_len;
        self.rec.beat_pos = 0;
        self.rec.beat_i = 0;
        self.rec.state = REC_COUNT_IN;
    }

    fn begin_take(&mut self) {
        self.rec.state = REC_ON;
        self.rec.start_tick = self.current_tick();
        self.play();
    }

    /// One sample of the count-in: a click on every beat, then the transport starts.
    pub(super) fn tick_count_in(&mut self) {
        if self.rec.count_left == 0 {
            self.begin_take();
            return;
        }
        if self.rec.beat_pos == 0 {
            let bpb = self.metronome.beats_per_bar.max(1);
            self.metronome.trigger(self.rec.beat_i % bpb == 0, self.sr);
            self.rec.beat_i += 1;
        }
        self.rec.beat_pos += 1;
        if self.rec.beat_pos >= self.rec.beat_len {
            self.rec.beat_pos = 0;
        }
        self.rec.count_left -= 1;
    }

    /// Stops recording (the transport keeps running) and writes the take.
    pub fn record_stop(&mut self) {
        match self.rec.state {
            REC_ON => {
                let at = self.current_tick();
                self.commit_recording(at);
            }
            REC_COUNT_IN => self.rec.state = REC_OFF,
            _ => {}
        }
    }

    /// Writes the recorded notes of each track into a new MIDI clip placed at the take start;
    /// returns the number of clips made.
    pub fn commit_recording(&mut self, at: f64) -> usize {
        self.rec.state = REC_OFF;
        if self.rec.notes.is_empty() {
            return 0;
        }
        let (lo_on, ls, le) = (self.loop_on, self.loop_start, self.loop_end);
        let mut notes = core::mem::take(&mut self.rec.notes);
        for n in &mut notes {
            if n.len < 0.0 {
                n.len = Self::span(n.start, at, lo_on, ls, le);
            }
        }
        let grid = REC_QUANT[self.rec.quant as usize];
        let bar = PPQN * self.metronome.beats_per_bar.max(1) as f64;
        self.checkpoint(0, 0);
        let mut made = 0;
        for ti in 0..MAX_TRACKS {
            let mine: Vec<RecNote> = notes.iter().copied().filter(|n| n.track as usize == ti).collect();
            if mine.is_empty() || !self.tracks[ti].used || !self.tracks[ti].is_midi() {
                continue;
            }
            let q = |x: f64| if grid > 0.0 { (x / grid).round() * grid } else { x };
            let first = mine.iter().map(|n| q(n.start)).fold(f64::INFINITY, f64::min);
            let start = self.rec.start_tick.min((first / PPQN).floor() * PPQN).max(0.0);
            let mut out = Vec::with_capacity(mine.len());
            let mut end: f64 = 0.0;
            for n in &mine {
                let s = (q(n.start) - start).max(0.0);
                out.push(Note {
                    start: s,
                    len: n.len,
                    pitch: n.pitch,
                    vel: n.vel,
                    mute: false,
                    chance: 1.0,
                });
                end = end.max(s + n.len);
            }
            out.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.pitch.cmp(&b.pitch)));
            let length = ((end / bar).ceil().max(1.0)) * bar;
            let ci = Self::free_slot(
                &mut self.midi_clips,
                MidiClip {
                    notes: out,
                    length,
                    looped: false,
                    ..Default::default()
                },
            );
            if ci < 0 {
                continue;
            }
            if self.add_placement(ti, ClipRef::Midi(ci as u32), start, length, 0.0, false) >= 0 {
                made += 1;
            } else {
                self.midi_clips[ci as usize] = None;
            }
        }
        notes.clear();
        self.rec.notes = notes;
        made
    }

    /// Recorded notes of `track` not yet written: (start, length so far, pitch, vel, 0) records.
    pub fn record_notes(&self, track: usize, out: &mut [f32]) -> usize {
        let at = self.current_tick();
        let mut n = 0;
        for r in self.rec.notes.iter().filter(|r| r.track as usize == track) {
            let Some(o) = out.get_mut(n * 5..n * 5 + 5) else { break };
            let len = if r.len < 0.0 {
                Self::span(r.start, at, self.loop_on, self.loop_start, self.loop_end)
            } else {
                r.len
            };
            o.copy_from_slice(&[r.start as f32, len as f32, r.pitch as f32, r.vel, 0.0]);
            n += 1;
        }
        n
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
        let synth_ok = if track < MAX_TRACKS && self.tracks[track].kind == TrackKind::Midi {
            self.instrument_available(track, InstKind::Synth)
        } else {
            REASON_TRACK
        };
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
        INST_STATE_LEN
    }
}

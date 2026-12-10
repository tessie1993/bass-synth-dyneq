//! Recording into the selected clip slot from the keys and MIDI input. The engine times each note against
//! the clip's playhead, snaps it to the record grid and writes it into the clip's notes, with a metronome and
//! a one-bar count-in. OVERDUB loops the clip and merges each pass; EXTEND grows the clip a bar at a time
//! while the playhead reaches its end, up to 16 bars. On the main thread a take is the notes recorded since
//! REC or the last KEEP: KEEP makes them one undo step, UNDO TAKE drops them.

use crate::clip::{ClipNote, CLIP_MAX_SIXTEENTHS, CLIP_RATES};
use crate::seqbank::SeqBanks;
use crate::BassSynthEngine;

pub const REC_OVERDUB: u8 = 0;
pub const REC_EXTEND: u8 = 1;

/// Phases the engine reports (telemetry `clipRec`).
pub const PHASE_OFF: u8 = 0;
pub const PHASE_COUNT_IN: u8 = 1;
pub const PHASE_REC: u8 = 2;

/// Beats of the count-in: one bar.
pub const COUNT_IN_BEATS: u32 = 4;
/// Notes held at once that a recording follows.
const HELD_MAX: usize = 16;
/// Longest recorded note in ticks, as the piano roll allows.
const LEN_MAX: f32 = crate::miditools::MAX_LEN as f32;
const TICKS_PER_BEAT: i32 = 8;
const TICKS_PER_BAR: i32 = 32;

/// `SeqBanks::rec_op` ops: the per-frame sync with the engine's phase, then the record controls.
pub const OP_SYNC: u32 = 0;
pub const OP_REC: u32 = 1;
pub const OP_KEEP: u32 = 2;
pub const OP_UNDO: u32 = 3;
pub const OP_MODE: u32 = 4;
pub const OP_METRO: u32 = 5;
pub const OP_COUNT_IN: u32 = 6;

/// What the page does after `SeqBanks::rec_op`, in this order: take an undo step of the engine, send the
/// engine command, write the slot's notes to the engine, redraw the record controls.
pub const FX_PUSH_UNDO: u32 = 1;
pub const FX_ENGINE: u32 = 2;
pub const FX_NOTES: u32 = 4;
pub const FX_VIEW: u32 = 8;

/// The engine command `BassSynthEngine::clip_rec_set` takes: [on, mode, grid in ticks, metronome, count-in].
pub const REC_CMD_N: usize = 5;

/// Record controls of the clip page, in `SeqBanks::rec_view` order.
pub const CTL_REC: usize = 0;
pub const CTL_MODE: usize = 1;
pub const CTL_METRO: usize = 2;
pub const CTL_COUNT_IN: usize = 3;
pub const CTL_KEEP: usize = 4;
pub const CTL_UNDO: usize = 5;
pub const CTL_N: usize = 6;

/// Record mode, metronome and count-in, kept with the banks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecSettings {
    pub mode: u8,
    pub metro: bool,
    pub count_in: bool,
}

impl Default for RecSettings {
    fn default() -> Self {
        Self {
            mode: REC_OVERDUB,
            metro: true,
            count_in: true,
        }
    }
}

impl RecSettings {
    pub fn to_bytes(self) -> [u8; 3] {
        [self.mode, self.metro as u8, self.count_in as u8]
    }

    pub fn from_bytes(b: [u8; 3]) -> Self {
        Self {
            mode: b[0].min(REC_EXTEND),
            metro: b[1] != 0,
            count_in: b[2] != 0,
        }
    }
}

/// The main thread's side of a recording.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Take {
    pub on: bool,
    /// REC was pressed and the engine has not reported a phase yet.
    pub waiting: bool,
    /// STOP was pressed: the take is kept once the engine reports it stopped, after the notes it recorded
    /// last have arrived.
    pub stopping: bool,
    /// The engine phase last seen.
    pub phase: u8,
}

/// A record control as the page draws it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecControl {
    pub label: &'static str,
    pub title: &'static str,
    pub pressed: bool,
    pub enabled: bool,
}

/// Start tick of a note played at fractional tick `raw`: the nearest grid line, and a note just before the end
/// of a clip of `len_t` ticks starts the next pass.
pub fn quantise_start(raw: f32, grid: f32, len_t: i32) -> u16 {
    let g = grid.max(1.0);
    let mut t = ((raw.max(0.0) / g).round() * g).round() as i32;
    if t >= len_t {
        t -= len_t;
    }
    t.clamp(0, CLIP_MAX_SIXTEENTHS as i32 * 2 - 1) as u16
}

/// Length of a note held from `raw_start` to `raw_end`: whole grid steps, at least one, at most `LEN_MAX`
/// ticks. An end before the start went round a loop of `span` ticks.
pub fn quantise_len(raw_start: f32, raw_end: f32, grid: f32, span: f32) -> u8 {
    let g = grid.max(1.0);
    let mut d = raw_end - raw_start;
    if d < 0.0 {
        d += span;
    }
    let l = ((d / g).round() * g).round().max(g.round()).max(1.0);
    l.min(LEN_MAX) as u8
}

/// Puts a recorded note into the clip: it replaces a note of the same pitch and start (a pass played again),
/// else takes the first empty slot. Returns the slot, or None when the clip is full.
pub fn place(notes: &mut [ClipNote], n: ClipNote) -> Option<usize> {
    let k = notes
        .iter()
        .position(|o| o.len > 0 && o.start == n.start && o.pitch == n.pitch)
        .or_else(|| notes.iter().position(|o| o.len == 0))?;
    notes[k] = n;
    Some(k)
}

/// The metronome's click: a short decaying sine, higher on the bar.
#[derive(Clone, Copy, Debug, Default)]
pub struct Click {
    left: u32,
    phase: f32,
    inc: f32,
    amp: f32,
    decay: f32,
}

impl Click {
    pub fn start(&mut self, accent: bool, sr: f32) {
        let sr = sr.max(1.0);
        *self = Self {
            left: (0.03 * sr) as u32,
            phase: 0.0,
            inc: if accent { 1760.0 } else { 1320.0 } / sr,
            amp: if accent { 0.35 } else { 0.25 },
            decay: (-1.0 / (0.008 * sr)).exp(),
        };
    }

    pub fn next(&mut self) -> f32 {
        if self.left == 0 {
            return 0.0;
        }
        self.left -= 1;
        let s = (core::f32::consts::TAU * self.phase).sin() * self.amp;
        self.phase = (self.phase + self.inc).fract();
        self.amp *= self.decay;
        s
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Held {
    on: bool,
    pitch: u8,
    slot: u16,
    start: u16,
    raw: f32,
}

/// The engine's recorder.
#[derive(Clone, Copy, Debug)]
pub struct ClipRec {
    pub phase: u8,
    pub mode: u8,
    /// Record grid in ticks.
    pub grid: f32,
    pub metro: bool,
    beats_left: u32,
    to_beat: f32,
    last_pos: f32,
    since: f32,
    held: [Held; HELD_MAX],
    click: Click,
}

impl Default for ClipRec {
    fn default() -> Self {
        Self {
            phase: PHASE_OFF,
            mode: REC_OVERDUB,
            grid: 2.0,
            metro: true,
            beats_left: 0,
            to_beat: 0.0,
            last_pos: -1.0,
            since: 0.0,
            held: [Held::default(); HELD_MAX],
            click: Click::default(),
        }
    }
}

impl BassSynthEngine {
    /// The page's record command. On starts a recording: at once while the selected clip plays, else after a
    /// bar of count-in clicks (`count_in`) the clip launches and recording starts. Off stops it and the clip
    /// plays on. While recording, the mode, grid and metronome follow the command.
    pub fn clip_rec_set(&mut self, on: bool, mode: u8, grid: f32, metro: bool, count_in: bool) {
        let r = &mut self.clip_rec;
        r.mode = mode.min(REC_EXTEND);
        r.grid = if grid.is_finite() { grid.clamp(1.0, 32.0) } else { 2.0 };
        r.metro = metro;
        if !on {
            self.rec_stop();
            return;
        }
        if r.phase != PHASE_OFF {
            return;
        }
        if self.clip.is_active() {
            self.rec_begin();
        } else if count_in {
            let r = &mut self.clip_rec;
            r.phase = PHASE_COUNT_IN;
            r.beats_left = COUNT_IN_BEATS;
            r.to_beat = 0.0;
        } else {
            self.rec_launch();
        }
    }

    /// The recorder's phase (`PHASE_*`).
    pub fn clip_rec_phase(&self) -> u8 {
        self.clip_rec.phase
    }

    fn rec_begin(&mut self) {
        let r = &mut self.clip_rec;
        r.phase = PHASE_REC;
        r.last_pos = self.clip.position;
        r.since = 0.0;
        r.held = [Held::default(); HELD_MAX];
    }

    fn rec_launch(&mut self) {
        let a = self.params.clip_slot as usize;
        if !self.clip.is_active() {
            self.clip_slot_play(a);
        }
        self.rec_begin();
    }

    pub(crate) fn rec_stop(&mut self) {
        if self.clip_rec.phase == PHASE_REC {
            for k in 0..HELD_MAX {
                if self.clip_rec.held[k].on {
                    let p = self.clip_rec.held[k].pitch;
                    self.rec_note_off(p);
                }
            }
        }
        self.clip_rec.phase = PHASE_OFF;
    }

    /// Samples per clip tick at the current tempo, RATE and feel.
    fn rec_tick_samples(&self) -> f32 {
        let p = &self.params.clip_params;
        let rate = CLIP_RATES[(p.rate as usize).min(CLIP_RATES.len() - 1)];
        self.sample_rate * 60.0 * p.feel_mul() / (self.params.bpm.clamp(40.0, 240.0) * 8.0 * rate)
    }

    /// Where the playhead is, in fractional ticks, or None while the clip is not playing.
    fn rec_pos(&self) -> Option<f32> {
        let pos = self.clip.position;
        (pos >= 0.0).then(|| pos + (self.clip_rec.since / self.rec_tick_samples().max(1.0)).min(0.999))
    }

    /// One sample of the recorder after the clip players: count-in, metronome, EXTEND growth. Returns the
    /// click to add to the output.
    pub(crate) fn rec_step(&mut self) -> f32 {
        let sr = self.sample_rate;
        match self.clip_rec.phase {
            PHASE_COUNT_IN => {
                let beat = sr * 60.0 / self.params.bpm.clamp(40.0, 240.0);
                let r = &mut self.clip_rec;
                if r.to_beat <= 0.0 {
                    if r.beats_left == 0 {
                        self.rec_launch();
                    } else {
                        r.click.start(r.beats_left == COUNT_IN_BEATS, sr);
                        r.beats_left -= 1;
                        r.to_beat += beat;
                    }
                }
                self.clip_rec.to_beat -= 1.0;
            }
            PHASE_REC => {
                if !self.clip.is_active() {
                    self.rec_stop();
                    return self.clip_rec.click.next();
                }
                let pos = self.clip.position;
                let r = &mut self.clip_rec;
                if pos != r.last_pos {
                    r.last_pos = pos;
                    r.since = 0.0;
                    let t = pos as i32;
                    if pos >= 0.0 && r.metro && t % TICKS_PER_BEAT == 0 {
                        r.click.start(t % TICKS_PER_BAR == 0, sr);
                    }
                } else {
                    r.since += 1.0;
                }
                if r.mode == REC_EXTEND && pos >= 0.0 {
                    let p = &mut self.params.clip_params;
                    let len_t = p.length as i32 * 2;
                    // grow before the last tick plays, so the playhead runs on instead of looping
                    if p.loop_ticks(len_t).1 == len_t && pos as i32 + 2 >= len_t && p.length < CLIP_MAX_SIXTEENTHS {
                        p.length = (p.length + 16).min(CLIP_MAX_SIXTEENTHS);
                    }
                }
            }
            _ => {}
        }
        self.clip_rec.click.next()
    }

    /// A key that sounds while recording: a note on the grid at the playhead, as long as one grid step until
    /// its release.
    pub(crate) fn rec_note_on(&mut self, pitch: u8, vel: f32) {
        if self.clip_rec.phase != PHASE_REC {
            return;
        }
        let Some(raw) = self.rec_pos() else { return };
        self.rec_note_off(pitch);
        let Some(h) = self.clip_rec.held.iter().position(|h| !h.on) else {
            return;
        };
        let grid = self.clip_rec.grid;
        let start = quantise_start(raw, grid, self.params.clip_params.length as i32 * 2);
        let len = quantise_len(0.0, 0.0, grid, 0.0);
        let Some(slot) = place(
            &mut self.params.clip_pattern.notes,
            ClipNote::at(start, len, pitch, vel),
        ) else {
            return;
        };
        self.clip_rec.held[h] = Held {
            on: true,
            pitch,
            slot: slot as u16,
            start,
            raw,
        };
    }

    /// The key is released: its note gets its length, unless the note was edited away meanwhile.
    pub(crate) fn rec_note_off(&mut self, pitch: u8) {
        let Some(h) = self.clip_rec.held.iter().position(|h| h.on && h.pitch == pitch) else {
            return;
        };
        let held = self.clip_rec.held[h];
        self.clip_rec.held[h].on = false;
        let Some(raw_end) = self.rec_pos() else { return };
        let len_t = self.params.clip_params.length as i32 * 2;
        let (lo, hi) = self.params.clip_params.loop_ticks(len_t);
        let len = quantise_len(held.raw, raw_end, self.clip_rec.grid, (hi - lo) as f32);
        let n = &mut self.params.clip_pattern.notes[held.slot as usize];
        if n.len > 0 && n.start == held.start && n.pitch == pitch {
            n.len = len;
        }
    }
}

impl SeqBanks {
    /// A record control pressed (`OP_*`), or the per-frame sync with the engine's `phase`. `grid` is the piano
    /// roll's snap in ticks. Returns the `FX_*` flags and the engine command.
    pub fn rec_op(&mut self, op: u32, phase: u8, grid: f32) -> (u32, [f32; REC_CMD_N]) {
        let mut fx = 0;
        let mut on = self.take.on && !self.take.stopping;
        match op {
            OP_SYNC => {
                if self.take.on {
                    if self.take.waiting && !self.take.stopping {
                        self.take.waiting = phase == PHASE_OFF;
                    } else if phase == PHASE_OFF {
                        self.commit();
                        self.take = Take {
                            phase,
                            ..Take::default()
                        };
                        fx |= FX_VIEW;
                    }
                } else if phase != PHASE_OFF {
                    on = false;
                    fx |= FX_ENGINE;
                }
                if phase != self.take.phase {
                    self.take.phase = phase;
                    fx |= FX_VIEW;
                }
            }
            OP_REC => {
                if on {
                    self.take.stopping = true;
                    on = false;
                } else {
                    self.commit();
                    self.take = Take {
                        on: true,
                        waiting: true,
                        stopping: false,
                        phase: self.take.phase,
                    };
                    on = true;
                    fx |= FX_PUSH_UNDO;
                }
                fx |= FX_ENGINE | FX_VIEW;
            }
            OP_KEEP => {
                if self.take.on && self.commit() {
                    fx |= FX_VIEW;
                }
            }
            OP_UNDO => {
                if self.take.on && self.active_clip().notes != self.hist.base {
                    self.revert();
                    self.clip.modified = true;
                    fx |= FX_NOTES | FX_VIEW;
                }
            }
            OP_MODE | OP_METRO | OP_COUNT_IN => {
                match op {
                    OP_MODE => self.rec.mode = REC_EXTEND - self.rec.mode.min(REC_EXTEND),
                    OP_METRO => self.rec.metro = !self.rec.metro,
                    _ => self.rec.count_in = !self.rec.count_in,
                }
                fx |= FX_VIEW;
                if self.take.on {
                    fx |= FX_ENGINE;
                }
            }
            _ => {}
        }
        let s = self.rec;
        let cmd = [
            on as u8 as f32,
            s.mode as f32,
            grid.max(1.0),
            s.metro as u8 as f32,
            s.count_in as u8 as f32,
        ];
        (fx, cmd)
    }

    /// The record controls in `CTL_*` order.
    pub fn rec_view(&self) -> [RecControl; CTL_N] {
        let take = self.take.on && !self.take.stopping;
        let pending = self.take.on && self.active_clip().notes != self.hist.base;
        let (label, title) = match (take, self.take.phase) {
            (false, _) => ("REC", "Record the keys and MIDI input into this clip"),
            (true, PHASE_COUNT_IN) => ("COUNT-IN", "Counting in; press to cancel"),
            _ => ("STOP", "Stop recording; the clip plays on and keeps the notes"),
        };
        let extend = self.rec.mode == REC_EXTEND;
        let c = |label, title, pressed, enabled| RecControl {
            label,
            title,
            pressed,
            enabled,
        };
        [
            c(label, title, take, true),
            if extend {
                c(
                    "EXTEND",
                    "Extend: the clip grows while recording, up to 16 bars",
                    true,
                    true,
                )
            } else {
                c(
                    "OVERDUB",
                    "Overdub: the clip loops and each pass adds its notes",
                    false,
                    true,
                )
            },
            c("METRO", "Metronome while recording", self.rec.metro, true),
            c(
                "COUNT-IN",
                "One bar of clicks before a stopped clip starts recording",
                self.rec.count_in,
                true,
            ),
            c("KEEP", "Keep the notes of this take as one undo step", false, pending),
            c(
                "UNDO TAKE",
                "Drop the notes recorded since REC or the last KEEP",
                false,
                pending,
            ),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clip::{CLIP_NOTES, CLIP_NOTE_MAX};
    use crate::seqbank::{clip_note_param, SlotNote, KIND_ARP, KIND_CLIP};

    const SR: f32 = 48_000.0;
    /// A 1/32 tick at 120 bpm.
    const TICK: usize = 3000;

    fn render(e: &mut BassSynthEngine, samples: usize) -> f32 {
        let (mut l, mut r) = ([0.0_f32; 128], [0.0_f32; 128]);
        let (mut done, mut peak) = (0, 0.0_f32);
        while done < samples {
            let n = (samples - done).min(128);
            e.process_block(&mut l[..n], &mut r[..n]);
            peak = l[..n].iter().fold(peak, |m, x| m.max(x.abs()));
            done += n;
        }
        peak
    }

    /// An engine with an empty one-bar clip at 120 bpm, stopped.
    fn engine() -> BassSynthEngine {
        let mut e = BassSynthEngine::new(SR);
        e.set_param(1, 120.0);
        e.set_param(1930, 16.0);
        for k in 0..CLIP_NOTES {
            e.set_param(clip_note_param(k), 0.0);
        }
        e
    }

    fn notes(e: &BassSynthEngine) -> Vec<(u16, u8, u8)> {
        let mut v: Vec<_> = e
            .params
            .clip_pattern
            .notes
            .iter()
            .filter(|n| n.len > 0)
            .map(|n| (n.start, n.len, n.pitch))
            .collect();
        v.sort();
        v
    }

    #[test]
    fn starts_snap_to_the_grid_and_wrap_at_the_clip_end() {
        assert_eq!(quantise_start(4.33, 4.0, 32), 4);
        assert_eq!(quantise_start(5.9, 4.0, 32), 4);
        assert_eq!(quantise_start(6.1, 4.0, 32), 8);
        assert_eq!(
            quantise_start(30.4, 4.0, 32),
            0,
            "a note just before the end opens the next pass"
        );
        assert_eq!(quantise_start(7.6, 1.0, 32), 8);
        assert_eq!(
            quantise_start(9.0, 16.0 / 3.0, 64),
            11,
            "1/8T: the triplet line at 10.67"
        );
        assert_eq!(quantise_start(500.2, 2.0, 512), 500);
        assert_eq!(quantise_len(4.33, 7.33, 4.0, 32.0), 4);
        assert_eq!(quantise_len(4.33, 4.5, 4.0, 32.0), 4, "at least one grid step");
        assert_eq!(quantise_len(30.0, 2.0, 2.0, 32.0), 4, "held across the loop end");
        assert_eq!(quantise_len(0.0, 300.0, 2.0, 512.0), 64);
        assert_eq!(quantise_len(0.0, 2.6, 1.0, 32.0), 3);
    }

    #[test]
    fn a_pass_played_again_replaces_its_note_and_a_full_clip_takes_no_more() {
        let mut ns = [ClipNote::default(); 3];
        assert_eq!(place(&mut ns, ClipNote::at(4, 2, 60, 1.0)), Some(0));
        assert_eq!(place(&mut ns, ClipNote::at(4, 4, 60, 0.5)), Some(0));
        assert_eq!(ns[0].len, 4);
        assert_eq!(place(&mut ns, ClipNote::at(4, 2, 62, 1.0)), Some(1));
        assert_eq!(place(&mut ns, ClipNote::at(8, 2, 60, 1.0)), Some(2));
        assert_eq!(place(&mut ns, ClipNote::at(12, 2, 60, 1.0)), None);
    }

    #[test]
    fn notes_past_four_bars_pack_exactly_and_old_values_read_as_before() {
        let cases = [
            ClipNote::at(0, 1, 0, 0.07),
            ClipNote::at(127, 64, 127, 1.0),
            ClipNote::at(128, 1, 0, 0.07),
            ClipNote::at(200, 7, 41, 0.6),
            ClipNote::at(383, 33, 99, 0.3),
            ClipNote::at(511, 64, 127, 1.0),
        ];
        for n in cases {
            let v = n.pack();
            assert_eq!(ClipNote::unpack(v), n, "{n:?}");
            assert_eq!(
                ClipNote::unpack(format!("{v}").parse::<f32>().unwrap()),
                n,
                "{n:?} as text"
            );
            assert!(v >= 1.0 && v <= CLIP_NOTE_MAX);
            assert_eq!(v > 16_777_216.0, n.start >= 128, "{n:?}");
        }
        assert_eq!(ClipNote::at(511, 64, 127, 1.0).pack(), CLIP_NOTE_MAX);
        assert_eq!(ClipNote::at(600, 1, 0, 1.0).start, 511);
        for v in [20_000_000.0, CLIP_NOTE_MAX * 2.0, -5.0, f32::NAN] {
            assert_eq!(ClipNote::unpack(v).len, 0, "{v}");
        }
        // every old value is the note it always was
        for x in [0u32, 1, 127, 1 << 7, 63 << 7, 77 << 13, 15 << 20, (1 << 24) - 1] {
            let n = ClipNote::unpack((x + 1) as f32);
            let old = (x & 127, ((x >> 7) & 63) + 1, (x >> 13) & 127, (x >> 20) & 15);
            assert_eq!((n.start as u32, n.len as u32, n.pitch as u32, n.vel as u32), old);
            assert_eq!(n.pack(), (x + 1) as f32);
        }
    }

    #[test]
    fn notes_played_while_recording_land_on_the_grid() {
        let mut e = engine();
        e.clip_rec_set(true, REC_OVERDUB, 4.0, false, false);
        assert_eq!(e.clip_rec_phase(), PHASE_REC);
        assert!(e.clip.is_active(), "REC on a stopped clip without count-in launches it");
        render(&mut e, TICK * 4 + 1000);
        e.note_on(60, 1.0);
        render(&mut e, TICK * 3);
        e.note_off(60);
        // played at tick 4.33, released at 7.33: the 1/8 grid puts it on tick 4, one grid step long
        assert_eq!(notes(&e), [(4, 4, 60)]);
        render(&mut e, TICK * 3 + 500);
        e.note_on(64, 1.0);
        render(&mut e, TICK * 13);
        e.note_off(64);
        // at 10.5 the grid line is 12; held 13 ticks: 12 ticks
        assert_eq!(notes(&e), [(4, 4, 60), (12, 12, 64)]);
        let n = ClipNote::unpack(e.get_param(clip_note_param(1)));
        assert_eq!((n.start, n.pitch), (12, 64), "the notes are the clip note parameters");
        e.clip_rec_set(false, REC_OVERDUB, 4.0, false, false);
        assert_eq!(e.clip_rec_phase(), PHASE_OFF);
        assert!(e.clip.is_active(), "the clip plays on");
        e.note_on(67, 1.0);
        render(&mut e, TICK);
        e.note_off(67);
        assert_eq!(notes(&e).len(), 2, "no recording after stop");
    }

    #[test]
    fn overdub_loops_and_merges_while_extend_grows_the_clip_up_to_the_cap() {
        let mut e = engine();
        e.set_param(clip_note_param(0), ClipNote::at(0, 2, 40, 1.0).pack());
        e.clip_rec_set(true, REC_OVERDUB, 2.0, false, false);
        render(&mut e, TICK * 8 + 100);
        e.note_on(48, 1.0);
        render(&mut e, TICK * 2);
        e.note_off(48);
        render(&mut e, TICK * 40);
        assert_eq!(e.get_param(1930), 16.0, "overdub keeps the length");
        assert!(e.clip.position < 32.0, "and loops");
        assert_eq!(notes(&e), [(0, 2, 40), (8, 2, 48)], "the new note joins the old");

        let mut e = engine();
        e.set_param(clip_note_param(0), ClipNote::at(0, 2, 40, 1.0).pack());
        e.clip_rec_set(true, REC_EXTEND, 2.0, false, false);
        render(&mut e, TICK * 40 + 100);
        assert_eq!(e.get_param(1930), 32.0, "extend added a bar at the end of the first");
        assert!(e.clip.position >= 40.0, "the playhead ran on into it");
        e.note_on(50, 1.0);
        render(&mut e, TICK * 2);
        e.note_off(50);
        assert_eq!(notes(&e), [(0, 2, 40), (40, 2, 50)]);
        e.clip_rec_set(true, REC_OVERDUB, 2.0, false, false);
        render(&mut e, TICK * 40);
        assert_eq!(e.get_param(1930), 32.0, "switched to overdub: the clip loops");

        let mut e = engine();
        e.set_param(1930, 240.0);
        e.clip_rec_set(true, REC_EXTEND, 2.0, false, false);
        render(&mut e, TICK * 520);
        assert_eq!(e.get_param(1930), CLIP_MAX_SIXTEENTHS as f32, "16 bars at most");
        assert!(e.clip.position < 512.0);
    }

    #[test]
    fn count_in_clicks_a_bar_then_launches_the_clip_and_records() {
        let beat = 24_000;
        let mut e = engine();
        e.clip_rec_set(true, REC_OVERDUB, 2.0, false, true);
        assert_eq!(e.clip_rec_phase(), PHASE_COUNT_IN);
        assert!(!e.clip.is_active());
        assert!(render(&mut e, 2000) > 0.2, "the first click");
        assert!(render(&mut e, beat - 4000) < 1e-3, "silence between clicks");
        assert!(render(&mut e, 4000) > 0.1, "the second click");
        render(&mut e, 2 * beat - 4000);
        e.note_on(60, 1.0);
        e.note_off(60);
        assert_eq!(e.clip_rec_phase(), PHASE_COUNT_IN);
        assert!(notes(&e).is_empty(), "nothing records during the count-in");
        render(&mut e, beat + 4000);
        assert_eq!(e.clip_rec_phase(), PHASE_REC);
        assert!(e.clip.is_active(), "the clip starts after one bar");
        let mut t = vec![0.0; crate::TELEMETRY_LEN];
        e.write_telemetry(&mut t);
        assert_eq!(t[crate::telemetry::CLIP_REC], PHASE_REC as f32);

        let mut e = engine();
        e.clip_rec_set(true, REC_OVERDUB, 2.0, false, true);
        e.clip_rec_set(false, REC_OVERDUB, 2.0, false, true);
        assert_eq!(e.clip_rec_phase(), PHASE_OFF, "a count-in can be cancelled");
        render(&mut e, 5 * beat);
        assert!(!e.clip.is_active());

        let mut e = engine();
        e.set_param(8, 1.0);
        render(&mut e, 100);
        e.clip_rec_set(true, REC_OVERDUB, 2.0, true, true);
        assert_eq!(e.clip_rec_phase(), PHASE_REC, "a playing clip records at once");
        assert!(render(&mut e, TICK * 8) > 0.1, "the metronome clicks on the beat");
        let mut e = engine();
        e.set_param(8, 1.0);
        render(&mut e, 100);
        e.clip_rec_set(true, REC_OVERDUB, 2.0, false, true);
        assert!(render(&mut e, TICK * 40) < 1e-3, "no metronome when it is off");
    }

    /// The engine's note parameters as `SeqBanks::pull` reads them.
    fn pull_from(b: &mut SeqBanks, e: &BassSynthEngine) -> bool {
        b.pull(|id| e.get_param(id))
    }

    fn engine_with(b: &SeqBanks) -> BassSynthEngine {
        let mut e = BassSynthEngine::new(SR);
        for (id, v) in b.slot_pairs(KIND_ARP).into_iter().chain(b.slot_pairs(KIND_CLIP)) {
            e.set_param(id, v);
        }
        e
    }

    #[test]
    fn a_take_is_kept_or_undone_as_one_undo_step() {
        let n = |s: i32, p: i32| SlotNote::new(s, 2, p, 12, false);
        let mut b = SeqBanks::default();
        b.init_bank(KIND_CLIP);
        b.live_notes(&[n(0, 40), SlotNote { m: true, ..n(6, 30) }]);
        b.commit();
        let depth = b.hist.depth().0;
        let mut e = engine_with(&b);

        let (fx, cmd) = b.rec_op(OP_REC, PHASE_OFF, 4.0);
        assert_eq!(fx, FX_PUSH_UNDO | FX_ENGINE | FX_VIEW);
        assert_eq!(cmd, [1.0, REC_OVERDUB as f32, 4.0, 1.0, 1.0]);
        assert_eq!(
            b.rec_op(OP_SYNC, PHASE_OFF, 4.0).0 & FX_ENGINE,
            0,
            "the engine has not started yet"
        );
        assert!(b.take.on);
        b.rec_op(OP_SYNC, PHASE_REC, 4.0);
        assert!(!b.rec_view()[CTL_KEEP].enabled, "nothing to keep yet");

        // the engine records two notes; the bank takes them over as an edit not yet kept
        e.set_param(clip_note_param(1), ClipNote::at(8, 2, 43, 0.8).pack());
        e.set_param(clip_note_param(2), ClipNote::at(300, 4, 45, 0.8).pack());
        assert!(pull_from(&mut b, &e));
        assert_eq!(b.active_clip().notes.len(), 4, "the muted note stays");
        assert_eq!(b.hist.depth().0, depth);
        assert!(b.rec_view()[CTL_KEEP].enabled && b.rec_view()[CTL_UNDO].enabled);
        assert_eq!(b.rec_op(OP_KEEP, PHASE_REC, 4.0).0, FX_VIEW);
        assert_eq!(b.hist.depth().0, depth + 1, "KEEP: one undo step for the take");
        let kept = b.active_clip().notes.clone();

        // the next take is undone: the notes go back to the kept ones and to the engine
        e.set_param(clip_note_param(3), ClipNote::at(16, 2, 47, 0.8).pack());
        pull_from(&mut b, &e);
        assert_eq!(b.active_clip().notes.len(), 5);
        let (fx, _) = b.rec_op(OP_UNDO, PHASE_REC, 4.0);
        assert_eq!(fx, FX_NOTES | FX_VIEW);
        assert_eq!(b.active_clip().notes, kept);
        assert_eq!(
            b.rec_op(OP_UNDO, PHASE_REC, 4.0).0,
            0,
            "nothing left to undo in this take"
        );

        // STOP: notes the engine recorded last still arrive until it reports it stopped, then the take is kept
        let (fx, cmd) = b.rec_op(OP_REC, PHASE_REC, 4.0);
        assert_eq!(fx, FX_ENGINE | FX_VIEW);
        assert_eq!(cmd[0], 0.0);
        assert_eq!(b.rec_view()[CTL_REC].label, "REC");
        assert_eq!(b.rec_op(OP_SYNC, PHASE_REC, 4.0).0, 0, "the engine has not stopped yet");
        e.set_param(clip_note_param(3), ClipNote::at(24, 2, 48, 0.8).pack());
        pull_from(&mut b, &e);
        assert_eq!(b.hist.depth().0, depth + 1, "a late note is part of the take");
        assert_eq!(b.rec_op(OP_SYNC, PHASE_OFF, 4.0).0, FX_VIEW);
        assert!(!b.take.on);
        assert_eq!(b.hist.depth().0, depth + 2);
        assert!(b.step_history(false));
        assert_eq!(b.active_clip().notes, kept);
        // the history steps back over the first take in one undo
        assert!(b.step_history(false));
        assert_eq!(b.active_clip().notes.len(), 2);
        assert_eq!(b.hist.depth().0, depth);
    }

    #[test]
    fn the_take_ends_when_the_engine_stops_and_settings_toggle() {
        let mut b = SeqBanks::default();
        b.rec_op(OP_REC, PHASE_OFF, 2.0);
        b.rec_op(OP_SYNC, PHASE_COUNT_IN, 2.0);
        assert_eq!(b.rec_view()[CTL_REC].label, "COUNT-IN");
        b.rec_op(OP_SYNC, PHASE_REC, 2.0);
        assert_eq!(b.rec_view()[CTL_REC].label, "STOP");
        let (fx, _) = b.rec_op(OP_SYNC, PHASE_OFF, 2.0);
        assert_eq!(fx, FX_VIEW, "the clip stopped: the take closes");
        assert!(!b.take.on);
        let (fx, cmd) = b.rec_op(OP_SYNC, PHASE_REC, 2.0);
        assert_eq!(
            (fx & FX_ENGINE, cmd[0]),
            (FX_ENGINE, 0.0),
            "an engine recording without a take stops"
        );
        assert_eq!(
            b.rec_op(OP_SYNC, PHASE_REC, 2.0).0,
            FX_ENGINE,
            "no redraw for the same phase"
        );

        let (fx, cmd) = b.rec_op(OP_MODE, PHASE_OFF, 2.0);
        assert_eq!((fx, cmd[1]), (FX_VIEW, REC_EXTEND as f32));
        assert_eq!(b.rec_view()[CTL_MODE].label, "EXTEND");
        b.rec_op(OP_METRO, PHASE_OFF, 2.0);
        b.rec_op(OP_COUNT_IN, PHASE_OFF, 2.0);
        assert_eq!(
            b.rec,
            RecSettings {
                mode: REC_EXTEND,
                metro: false,
                count_in: false
            }
        );
        b.rec_op(OP_REC, PHASE_OFF, 2.0);
        assert_eq!(
            b.rec_op(OP_MODE, PHASE_REC, 2.0).0,
            FX_VIEW | FX_ENGINE,
            "a mode change reaches the engine"
        );
        b.select(KIND_CLIP, 3);
        assert!(!b.take.on, "another slot ends the take");
        let c = SeqBanks::from_blob(&b.to_blob()).unwrap();
        assert_eq!(c.rec, RecSettings::from_bytes([REC_OVERDUB, 0, 0]));
    }
}

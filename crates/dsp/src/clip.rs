//! Clip player: a piano-roll note sequence launched from the transport or from held keys (KB SPAN),
//! with play modes, rate, launch quantise and transpose.

use crate::arp::LAUNCH_QUANT_BEATS;
use crate::math::Rng;

pub const CLIP_NOTES: usize = 1024;
/// Time unit is a 1/32 note; a clip is at most 16 bars.
pub const CLIP_MAX_SIXTEENTHS: u16 = 256;
/// Largest packed note: start 511, length 64, pitch 127, velocity 15.
pub const CLIP_NOTE_MAX: f32 = 2_147_483_520.0;
pub const CLIP_POLY: usize = 16;
pub const CLIP_KEYS: usize = 8;
/// Key that plays a clip untransposed when KB SPAN is on (C3 on the on-screen keyboard).
pub const CLIP_ROOT_KEY: i32 = 48;
/// Clip RATE multipliers: 1/4x, 1/2x, 1x, 2x, 4x.
pub const CLIP_RATES: [f32; 5] = [0.25, 0.5, 1.0, 2.0, 4.0];
/// TIME slice lengths in 1/32 ticks: 1/16, 1/8, 1/4, 1/2, 1 bar, 2 bars, 4 bars.
pub const CLIP_SLICE_TICKS: [i32; 7] = [2, 4, 8, 16, 32, 64, 128];

pub const MODE_NORMAL: u8 = 0;
pub const MODE_REVERSE: u8 = 1;
pub const MODE_PENDULUM: u8 = 2;
pub const MODE_RANDOM: u8 = 3;
pub const MODE_RAND_NODUP: u8 = 4;
pub const MODE_RAND_START: u8 = 5;
pub const MODE_RAND_END: u8 = 6;
pub const MODE_ONE_SHOT: u8 = 7;
pub const MODE_STATIC: u8 = 8;

pub const SPAN_OFF: u8 = 0;
pub const SPAN_MONO: u8 = 1;
pub const SPAN_POLY: u8 = 2;
pub const SPAN_OFFSET: u8 = 3;
/// KB SPAN Offset step per key in 1/32 ticks: 1/32, 1/16, 1/8, 1/4, 1/2, 1 bar.
pub const CLIP_OFFSET_TICKS: [i32; 6] = [1, 2, 4, 8, 16, 32];

/// Breakpoints a clip's macro lanes share, the lanes (MACRO 1-8) and the top of a point's value.
pub const LANE_POINTS: usize = 64;
pub const LANE_MACROS: usize = 8;
pub const LANE_VALUE_MAX: u8 = 127;
/// Largest packed lane point.
pub const LANE_POINT_MAX: f32 = 262_144.0;

/// A breakpoint of a clip's macro lanes: MACRO `lane + 1` at `value` / 127 on 1/32 tick `tick`. A lane ramps
/// from point to point and holds its first value before the first point and its last after the last.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LanePoint {
    pub tick: u8,
    pub lane: u8,
    pub value: u8,
    /// false marks an empty slot.
    pub on: bool,
}

/// Launch grid line the song position is on. The song position sums single-precision steps, so it can sit
/// two units in the last place short of a line the clip's own counter has reached; the slack covers that.
fn grid_line(song_beats: f64, q: f64) -> i64 {
    (song_beats * (1.0 + 2.0 * f32::EPSILON as f64) / q).floor() as i64
}

impl LanePoint {
    pub fn new(tick: i32, lane: i32, value: i32) -> Self {
        Self {
            tick: tick.clamp(0, 255) as u8,
            lane: lane.clamp(0, LANE_MACROS as i32 - 1) as u8,
            value: value.clamp(0, LANE_VALUE_MAX as i32) as u8,
            on: true,
        }
    }

    /// 0 = empty, otherwise 1 + tick | lane<<8 | value<<11; the largest is 2^18, exact in an f32.
    pub fn pack(&self) -> f32 {
        if !self.on {
            return 0.0;
        }
        let v = self.tick as u32
            | ((self.lane.min(LANE_MACROS as u8 - 1) as u32) << 8)
            | ((self.value.min(LANE_VALUE_MAX) as u32) << 11);
        (v + 1) as f32
    }

    pub fn unpack(v: f32) -> Self {
        if !(v >= 1.0) || v > LANE_POINT_MAX {
            return Self::default();
        }
        let v = v as u32 - 1;
        Self {
            tick: (v & 255) as u8,
            lane: ((v >> 8) & 7) as u8,
            value: ((v >> 11) & 127) as u8,
            on: true,
        }
    }
}

/// Value (0..=1) of macro lane `lane` at tick `t`, or None when the lane has no points. Of two points on one
/// tick the later in the list wins.
pub fn lane_value(points: &[LanePoint], lane: u8, t: f32) -> Option<f32> {
    let mut before: Option<LanePoint> = None;
    let mut after: Option<LanePoint> = None;
    for p in points.iter().filter(|p| p.on && p.lane == lane) {
        if p.tick as f32 <= t {
            if before.map_or(true, |b| p.tick >= b.tick) {
                before = Some(*p);
            }
        } else if after.map_or(true, |a| p.tick < a.tick) {
            after = Some(*p);
        }
    }
    let v = match (before, after) {
        (Some(b), Some(a)) => {
            let k = (t - b.tick as f32) / (a.tick as f32 - b.tick as f32);
            b.value as f32 + (a.value as f32 - b.value as f32) * k
        }
        (Some(b), None) => b.value as f32,
        (None, Some(a)) => a.value as f32,
        (None, None) => return None,
    };
    Some(v / LANE_VALUE_MAX as f32)
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ClipNote {
    /// Start in 1/32 notes from the clip start (0..=511).
    pub start: u16,
    /// Length in 1/32 notes (1..=64); 0 marks an empty slot.
    pub len: u8,
    pub pitch: u8,
    /// 0..=15, played as (vel + 1) / 16.
    pub vel: u8,
}

impl ClipNote {
    pub fn new(start: u8, len: u8, pitch: u8, velocity: f32) -> Self {
        Self::at(start as u16, len, pitch, velocity)
    }

    pub fn at(start: u16, len: u8, pitch: u8, velocity: f32) -> Self {
        Self {
            start: start.min(CLIP_MAX_SIXTEENTHS * 2 - 1),
            len: len.clamp(1, 64),
            pitch: pitch.min(127),
            vel: ((velocity * 16.0).round() as i32 - 1).clamp(0, 15) as u8,
        }
    }

    pub fn velocity(&self) -> f32 {
        (self.vel as f32 + 1.0) / 16.0
    }

    /// One note per parameter: 0 = empty, otherwise 1 + x for x = start % 128 | (len-1)<<7 | pitch<<13 | vel<<20
    /// | (start / 128)<<24. A note in the first 4 bars packs as an integer up to 2^24, exact in an f32; a later
    /// start needs 26 bits, so x is written as the float (2^23 + x % 2^23) * 2^(x >> 23), from 2^25 to
    /// `CLIP_NOTE_MAX`, which f32 also holds exactly.
    pub fn pack(&self) -> f32 {
        if self.len == 0 {
            return 0.0;
        }
        let x = (self.start as u32 & 127)
            | ((self.len as u32 - 1) << 7)
            | ((self.pitch as u32) << 13)
            | ((self.vel as u32) << 20)
            | ((self.start as u32 >> 7) << 24);
        if x < 1 << 24 {
            return (x + 1) as f32;
        }
        ((1 << 23) | (x & 0x7F_FFFF)) as f32 * (1u32 << (x >> 23)) as f32
    }

    pub fn unpack(v: f32) -> Self {
        if !(v >= 1.0) || v > CLIP_NOTE_MAX {
            return Self::default();
        }
        let x = if v <= 16_777_216.0 {
            v as u32 - 1
        } else {
            let b = v.to_bits();
            let e = ((b >> 23) & 0xFF) as i32 - 127 - 23;
            if !(2..=7).contains(&e) {
                return Self::default();
            }
            ((e as u32) << 23) | (b & 0x7F_FFFF)
        };
        Self {
            start: ((x & 127) | ((x >> 24) << 7)) as u16,
            len: ((x >> 7) & 63) as u8 + 1,
            pitch: ((x >> 13) & 127) as u8,
            vel: ((x >> 20) & 15) as u8,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ClipParams {
    pub enabled: bool,
    /// Clip length in 16th notes (1..=256).
    pub length: u16,
    /// Off, Mono (keys launch the clip transposed relative to C3), Poly (every held key plays its own
    /// transposed copy) or Offset (keys launch the clip from a later position, untransposed).
    pub kb_span: u8,
    /// Index into `CLIP_OFFSET_TICKS`: how far each key above C3 moves the start with KB SPAN Offset.
    pub offset_quant: u8,
    pub trans: i8,
    pub mode: u8,
    pub time: u8,
    pub rate: u8,
    pub launch_quant: u8,
    pub retrig: bool,
    pub velo_trig: bool,
    pub note_gate: bool,
    pub swing: f32,
    pub swing_div: f32, // beats: swing lengthens the first of each pair
    /// Loop markers in 16ths; `loop_end` 0 is the clip end. Normal, Reverse and Pendulum loop between them.
    pub loop_start: u8,
    pub loop_end: u16,
    /// Where playback starts on launch, in 16ths.
    pub offset: u8,
    /// RATE feel: 0 straight, 1 triplet, 2 dotted.
    pub feel: u8,
}

impl ClipParams {
    /// Loop region in 1/32 ticks within a clip of `len_t` ticks.
    pub fn loop_ticks(&self, len_t: i32) -> (i32, i32) {
        let lo = self.loop_start as i32 * 2;
        let hi = if self.loop_end == 0 {
            len_t
        } else {
            (self.loop_end as i32 * 2).min(len_t)
        };
        if lo < hi {
            (lo, hi)
        } else {
            (0, len_t)
        }
    }

    pub(crate) fn feel_mul(&self) -> f32 {
        match self.feel {
            1 => 2.0 / 3.0,
            2 => 1.5,
            _ => 1.0,
        }
    }
}

impl Default for ClipParams {
    fn default() -> Self {
        Self {
            enabled: true,
            length: 16,
            kb_span: SPAN_OFF,
            offset_quant: 3,
            trans: 0,
            mode: MODE_NORMAL,
            time: 2,
            rate: 2,
            launch_quant: 1,
            retrig: false,
            velo_trig: false,
            note_gate: true,
            swing: 0.0,
            swing_div: 0.25,
            loop_start: 0,
            loop_end: 0,
            offset: 0,
            feel: 0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ClipOut {
    pub offs: [u8; CLIP_POLY],
    pub n_off: usize,
    pub ons: [(u8, f32); CLIP_POLY],
    pub n_on: usize,
    /// Macros the lanes moved on this tick (bit per MACRO) and their values.
    pub macro_mask: u8,
    pub macros: [f32; LANE_MACROS],
}

impl Default for ClipOut {
    fn default() -> Self {
        Self {
            offs: [0; CLIP_POLY],
            n_off: 0,
            ons: [(0, 0.0); CLIP_POLY],
            n_on: 0,
            macro_mask: 0,
            macros: [0.0; LANE_MACROS],
        }
    }
}

impl ClipOut {
    fn off(&mut self, n: u8) {
        if self.n_off < CLIP_POLY {
            self.offs[self.n_off] = n;
            self.n_off += 1;
        }
    }
}

/// Loop geometry shared by the clip player and the arp pattern, in 1/32 ticks. `lo` is the clip start: the
/// random modes cut `lo..len_t` into `count` slices.
#[derive(Clone, Copy, Debug)]
pub struct PlayGrid {
    pub len_t: i32,
    pub lo: i32,
    pub hi: i32,
    pub slice: i32,
    pub count: i32,
}

impl PlayGrid {
    pub fn new(len_t: i32, lo: i32, hi: i32, time: u8) -> Self {
        let len_t = len_t.max(1);
        let (lo, hi) = if lo >= 0 && lo < hi && hi <= len_t {
            (lo, hi)
        } else {
            (0, len_t)
        };
        let slice = CLIP_SLICE_TICKS[(time as usize).min(CLIP_SLICE_TICKS.len() - 1)].min(len_t - lo);
        Self {
            len_t,
            lo,
            hi,
            slice,
            count: (len_t - lo + slice - 1) / slice,
        }
    }
}

/// A position walking a `PlayGrid` in one of the play modes.
#[derive(Clone, Copy, Debug)]
pub struct Playhead {
    pub tick: i32,
    dir: i32,
    slices_left: i32,
    pub(crate) played_ticks: i32,
}

impl Default for Playhead {
    fn default() -> Self {
        Self {
            tick: 0,
            dir: 1,
            slices_left: 0,
            played_ticks: 0,
        }
    }
}

impl Playhead {
    fn pick_slices(g: &PlayGrid, rng: &mut Rng) -> i32 {
        1 + ((rng.next_f32() * g.count as f32) as i32).min(g.count - 1)
    }

    pub fn restart(&mut self, mode: u8, g: &PlayGrid, start: i32, rng: &mut Rng) {
        self.dir = if mode == MODE_REVERSE { -1 } else { 1 };
        self.tick = match mode {
            MODE_REVERSE => (g.hi - 1 - start).max(g.lo),
            MODE_NORMAL | MODE_PENDULUM | MODE_ONE_SHOT => start,
            _ => g.lo,
        };
        self.played_ticks = 0;
        self.slices_left = Self::pick_slices(g, rng);
    }

    /// Move one tick on. Returns false when a one-shot pass has ended.
    pub fn advance(&mut self, mode: u8, g: &PlayGrid, rng: &mut Rng) -> bool {
        let (slice, count, len_t, start) = (g.slice, g.count, g.len_t, g.lo);
        let jump = |rng: &mut Rng, avoid: i32| -> i32 {
            if count <= 1 {
                return start;
            }
            if avoid >= 0 {
                let k = ((rng.next_f32() * (count - 1) as f32) as i32).min(count - 2);
                start + (if k >= avoid { k + 1 } else { k }) * slice
            } else {
                start + ((rng.next_f32() * count as f32) as i32).min(count - 1) * slice
            }
        };
        self.played_ticks += 1;
        let (lo, hi) = (g.lo, g.hi);
        match mode {
            MODE_REVERSE => {
                self.tick -= 1;
                if self.tick < lo {
                    self.tick = hi - 1;
                }
            }
            MODE_PENDULUM => {
                if hi - lo > 1 {
                    if self.tick + self.dir >= hi || self.tick + self.dir < lo {
                        self.dir = -self.dir;
                    }
                    self.tick += self.dir;
                }
            }
            MODE_RANDOM | MODE_RAND_NODUP => {
                let cur = (self.tick - start).div_euclid(slice);
                self.tick += 1;
                if self.tick >= len_t || (self.tick - start).rem_euclid(slice) == 0 {
                    self.tick = jump(rng, if mode == MODE_RAND_NODUP { cur } else { -1 });
                }
            }
            MODE_RAND_START => {
                self.tick += 1;
                if self.tick >= len_t {
                    self.tick = jump(rng, -1);
                }
            }
            MODE_RAND_END => {
                self.tick += 1;
                if self.tick >= len_t || self.played_ticks >= self.slices_left * slice {
                    self.tick = start;
                    self.played_ticks = 0;
                    self.slices_left = Self::pick_slices(g, rng);
                }
            }
            MODE_ONE_SHOT => {
                self.tick += 1;
                if self.tick >= len_t {
                    return false;
                }
            }
            _ => {
                self.tick += 1;
                if self.tick >= hi {
                    self.tick = lo;
                }
            }
        }
        true
    }
}

/// One running copy of the clip: the transport's, or one per held key with KB SPAN Poly.
#[derive(Clone, Copy, Debug)]
struct Head {
    on: bool,
    stop: bool,
    /// Trigger key, or -1 for the transport and the single Mono / Offset player.
    key: i16,
    trans: i32,
    vel: f32,
    /// Launch position added by KB SPAN Offset, in ticks.
    start: i32,
    restart_pending: bool,
    waiting: bool,
    launch_grid: Option<i64>,
    /// Already playing: a quantised relaunch keeps the old pass going until its grid line.
    started: bool,
    frac: f32,
    ph: Playhead,
}

impl Default for Head {
    fn default() -> Self {
        Self {
            on: false,
            stop: false,
            key: -1,
            trans: 0,
            vel: 1.0,
            start: 0,
            restart_pending: false,
            waiting: false,
            launch_grid: None,
            started: false,
            frac: 0.0,
            ph: Playhead::default(),
        }
    }
}

/// A clip's notes and macro lane points: the selected slot's are params (1940.., 7000.., 5400..), stored in
/// `Params::clip_pattern`.
#[derive(Clone, Copy, Debug)]
pub struct ClipPattern {
    pub notes: [ClipNote; CLIP_NOTES],
    /// Macro lane breakpoints; the lead copy of the clip plays them.
    pub lanes: [LanePoint; LANE_POINTS],
}

impl Default for ClipPattern {
    fn default() -> Self {
        Self {
            notes: [ClipNote::default(); CLIP_NOTES],
            lanes: [LanePoint::default(); LANE_POINTS],
        }
    }
}

impl ClipPattern {
    pub fn clear_notes(&mut self) {
        self.notes = [ClipNote::default(); CLIP_NOTES];
    }

    pub fn clear_lanes(&mut self) {
        self.lanes = [LanePoint::default(); LANE_POINTS];
    }

    /// Build notes from the old 16th-step format: note < 0 is a rest, velocity 0 ties the previous note.
    pub fn set_from_steps(&mut self, steps: &[(i8, f32)]) {
        self.clear_notes();
        let mut slot = 0;
        let mut i = 0;
        while i < steps.len() && i < CLIP_MAX_SIXTEENTHS as usize && slot < CLIP_NOTES {
            let (n, vel) = steps[i];
            let mut j = i + 1;
            if n >= 0 && vel > 0.0 {
                while j < steps.len() && steps[j].0 >= 0 && steps[j].1 <= 0.0 {
                    j += 1;
                }
                self.notes[slot] = ClipNote::at((i * 2) as u16, ((j - i) * 2) as u8, n as u8, vel);
                slot += 1;
            }
            i = j;
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Clip {
    /// Value each lane last sent, -1 before the first.
    lane_sent: [f32; LANE_MACROS],
    heads: [Head; CLIP_KEYS],
    lead: usize,
    transport: bool,
    stop_pending: bool,
    keys: [(u8, f32); CLIP_KEYS],
    n_keys: usize,
    playing: [(u8, f32); CLIP_POLY],
    play_head: [u8; CLIP_POLY],
    n_play: usize,
    /// Playhead in 1/32 ticks, or -1 when stopped.
    pub position: f32,
    /// Most recent pitch started by the clip, or -1.
    pub last_note: i32,
    /// Trigger note that launched the clip (MIDI input trigger octave), or -1.
    gate_key: i16,
}

impl Default for Clip {
    fn default() -> Self {
        Self {
            lane_sent: [-1.0; LANE_MACROS],
            heads: [Head::default(); CLIP_KEYS],
            lead: 0,
            transport: false,
            stop_pending: false,
            keys: [(0, 0.0); CLIP_KEYS],
            n_keys: 0,
            playing: [(0, 0.0); CLIP_POLY],
            play_head: [0; CLIP_POLY],
            n_play: 0,
            position: -1.0,
            last_note: -1,
            gate_key: -1,
        }
    }
}

impl Clip {
    pub fn is_active(&self) -> bool {
        self.heads.iter().any(|h| h.on)
    }

    pub fn transport_on(&self) -> bool {
        self.transport
    }

    pub fn needs_tick(&self) -> bool {
        self.is_active() || self.stop_pending || self.n_play > 0
    }

    pub fn is_sounding(&self) -> bool {
        self.n_play > 0
    }

    /// Copies of the clip playing at once (more than one only with KB SPAN Poly).
    pub fn players(&self) -> usize {
        self.heads.iter().filter(|h| h.on).count()
    }

    /// Forget sounding notes and trigger keys without touching the note data.
    pub fn panic(&mut self) {
        self.n_play = 0;
        self.n_keys = 0;
    }

    /// Lane values at tick `t` that differ from what the lanes last sent.
    fn send_lanes(&mut self, pat: &ClipPattern, t: i32, out: &mut ClipOut) {
        if !pat.lanes.iter().any(|p| p.on) {
            return;
        }
        for lane in 0..LANE_MACROS {
            if let Some(v) = lane_value(&pat.lanes, lane as u8, t as f32) {
                if v != self.lane_sent[lane] {
                    self.lane_sent[lane] = v;
                    out.macro_mask |= 1u8 << lane;
                    out.macros[lane] = v;
                }
            }
        }
    }

    fn launch_head(&mut self, h: usize, p: &ClipParams, quantise: bool, force: bool) {
        if self.stop_pending {
            // a stop asked for in this same block: everything else still stops, this launch starts afresh
            self.stop_pending = false;
            for hd in &mut self.heads {
                hd.on = false;
                hd.stop = false;
            }
        }
        let head = &mut self.heads[h];
        if head.on && !head.stop && !p.retrig && !force {
            return;
        }
        head.started = head.started && head.on && !head.stop;
        head.on = true;
        head.stop = false;
        head.restart_pending = true;
        head.waiting = quantise && p.launch_quant > 0;
        head.launch_grid = None;
        self.lead = h;
    }

    fn transport_head(&self, p: &ClipParams) -> usize {
        if p.kb_span != SPAN_POLY {
            return 0;
        }
        self.heads
            .iter()
            .position(|hd| hd.on && hd.key < 0)
            .or_else(|| self.heads.iter().position(|hd| !hd.on))
            .unwrap_or(0)
    }

    /// Transport play/stop. `quantise` is true when another clock-synced source is already running.
    pub fn set_transport(&mut self, on: bool, p: &ClipParams, quantise: bool) {
        if on == self.transport {
            return;
        }
        self.transport = on;
        if on {
            let h = self.transport_head(p);
            if p.kb_span == SPAN_POLY {
                let taken = self.heads[h].on && self.heads[h].key >= 0;
                self.heads[h].started = self.heads[h].started && !taken;
                self.heads[h].key = -1;
                self.heads[h].trans = 0;
                self.heads[h].vel = 1.0;
                self.heads[h].start = 0;
                self.launch_head(h, p, quantise, taken);
            } else {
                self.heads[h].start = 0;
                self.launch_head(h, p, quantise, false);
            }
        } else if p.kb_span == SPAN_POLY && self.n_keys > 0 {
            for hd in &mut self.heads {
                if hd.on && hd.key < 0 {
                    hd.stop = true;
                }
            }
        } else if self.n_keys == 0 || p.kb_span == SPAN_OFF {
            self.stop();
        }
    }

    pub fn stop(&mut self) {
        self.stop_pending = true;
        self.n_keys = 0;
    }

    /// A slot launch (play button or trigger note): starts the clip as the transport does; a clip already
    /// running restarts only with RETRIG. `gate_key` is the trigger note, or -1.
    pub fn launch(&mut self, p: &ClipParams, quantise: bool, gate_key: i16) {
        if self.transport {
            let h = self.transport_head(p);
            self.launch_head(h, p, quantise, false);
        } else {
            self.set_transport(true, p, quantise);
        }
        self.gate_key = gate_key;
    }

    /// A launch of the clip lands on the coming tick (its LAUNCH QUANT grid line has come).
    pub fn lands(&self, p: &ClipParams, song_beats: f64) -> bool {
        let q = LAUNCH_QUANT_BEATS[(p.launch_quant as usize).min(LAUNCH_QUANT_BEATS.len() - 1)] as f64;
        self.heads.iter().any(|hd| {
            hd.on
                && !hd.stop
                && hd.restart_pending
                && (!hd.waiting || q <= 0.0 || hd.launch_grid.is_some_and(|g| g != grid_line(song_beats, q)))
        })
    }

    /// Stops the clip whichever way it was launched.
    pub fn halt(&mut self, p: &ClipParams) {
        self.set_transport(false, p, false);
        if self.is_active() {
            self.stop();
        }
    }

    /// The clip stops taking keys: copies the held keys launched end as their release would end them.
    pub fn drop_keys(&mut self, p: &ClipParams) {
        let (keys, n) = (self.keys, self.n_keys);
        for &(k, _) in &keys[..n] {
            self.key_up(k, p);
        }
    }

    /// Trigger note `key` released: with NOTE GATE the clip it launched stops. Returns true for that note.
    pub fn release_gate(&mut self, key: u8, p: &ClipParams) -> bool {
        if self.gate_key != key as i16 {
            return false;
        }
        self.gate_key = -1;
        if p.note_gate {
            self.set_transport(false, p, false);
        }
        true
    }

    /// Returns true when the key was taken as a clip trigger (KB SPAN) and must not sound itself.
    pub fn key_down(&mut self, note: u8, vel: f32, p: &ClipParams, quantise: bool) -> bool {
        if !p.enabled || p.kb_span == SPAN_OFF {
            return false;
        }
        let quantise = quantise || self.is_active();
        // a key pressed again while held moves to the top instead of counting twice
        if let Some(pos) = self.keys[..self.n_keys].iter().position(|k| k.0 == note) {
            self.keys.copy_within(pos + 1..self.n_keys, pos);
            self.n_keys -= 1;
        }
        let mut dropped = -1_i16;
        if self.n_keys == CLIP_KEYS {
            dropped = self.keys[0].0 as i16;
            self.keys.copy_within(1..CLIP_KEYS, 0);
            self.n_keys -= 1;
        }
        self.keys[self.n_keys] = (note, vel);
        self.n_keys += 1;
        let key = note as i16;
        match p.kb_span {
            SPAN_POLY => {
                let h = self
                    .heads
                    .iter()
                    .position(|hd| hd.on && hd.key == key)
                    .or_else(|| self.heads.iter().position(|hd| !hd.on))
                    .or_else(|| self.heads.iter().position(|hd| hd.key == dropped))
                    .unwrap_or(0);
                let same = self.heads[h].on && self.heads[h].key == key;
                self.heads[h].started = self.heads[h].started && same;
                self.heads[h].key = key;
                self.heads[h].trans = note as i32 - CLIP_ROOT_KEY;
                self.heads[h].vel = vel;
                self.heads[h].start = 0;
                self.launch_head(h, p, quantise, !same);
            }
            SPAN_OFFSET => {
                let q = CLIP_OFFSET_TICKS[(p.offset_quant as usize).min(CLIP_OFFSET_TICKS.len() - 1)];
                self.heads[0].start = (note as i32 - CLIP_ROOT_KEY) * q;
                self.heads[0].vel = vel;
                self.launch_head(0, p, quantise, true);
            }
            _ => {
                self.heads[0].trans = note as i32 - CLIP_ROOT_KEY;
                self.heads[0].vel = vel;
                self.heads[0].start = 0;
                self.launch_head(0, p, quantise, false);
            }
        }
        true
    }

    pub fn key_up(&mut self, note: u8, p: &ClipParams) -> bool {
        let Some(pos) = self.keys[..self.n_keys].iter().position(|k| k.0 == note) else {
            return false;
        };
        self.keys.copy_within(pos + 1..self.n_keys, pos);
        self.n_keys -= 1;
        if p.kb_span == SPAN_POLY {
            let still_down = self.keys[..self.n_keys].iter().any(|k| k.0 == note);
            if p.note_gate && !still_down {
                for hd in &mut self.heads {
                    if hd.on && hd.key == note as i16 {
                        hd.stop = true;
                    }
                }
            }
        } else if self.n_keys > 0 {
            if p.kb_span != SPAN_OFFSET {
                let (n, v) = self.keys[self.n_keys - 1];
                self.heads[0].trans = n as i32 - CLIP_ROOT_KEY;
                self.heads[0].vel = v;
            }
        } else if p.note_gate && !self.transport {
            self.stop_pending = true;
        }
        true
    }

    fn drop_playing(&mut self, i: usize) {
        self.n_play -= 1;
        self.playing[i] = self.playing[self.n_play];
        self.play_head[i] = self.play_head[self.n_play];
    }

    fn release_all(&mut self, out: &mut ClipOut) {
        for pl in &self.playing[..self.n_play] {
            out.off(pl.0);
        }
        self.n_play = 0;
    }

    fn release_head(&mut self, h: usize, out: &mut ClipOut) {
        let mut i = 0;
        while i < self.n_play {
            if self.play_head[i] as usize == h {
                out.off(self.playing[i].0);
                self.drop_playing(i);
            } else {
                i += 1;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn fire(
        &mut self,
        p: &ClipParams,
        pat: &ClipPattern,
        h: usize,
        tick: i32,
        len_t: i32,
        tick_samples: f32,
        hold: bool,
        out: &mut ClipOut,
    ) {
        let (key_trans, key_vel) = (self.heads[h].trans, self.heads[h].vel);
        let keyed = p.kb_span == SPAN_MONO || p.kb_span == SPAN_POLY;
        for i in 0..CLIP_NOTES {
            let n = pat.notes[i];
            if n.len == 0 || n.start as i32 != tick || n.start as i32 >= len_t {
                continue;
            }
            let trans = p.trans as i32 + if keyed { key_trans } else { 0 };
            let pitch = (n.pitch as i32 + trans).clamp(0, 127) as u8;
            let vel = if p.velo_trig && p.kb_span != SPAN_OFF {
                n.velocity() * key_vel
            } else {
                n.velocity()
            };
            let gate = if hold {
                f32::INFINITY
            } else {
                n.len as f32 * tick_samples
            };
            if let Some(j) = self.playing[..self.n_play].iter().position(|pl| pl.0 == pitch) {
                out.off(pitch);
                self.playing[j].1 = gate;
                self.play_head[j] = h as u8;
            } else if self.n_play < CLIP_POLY {
                self.playing[self.n_play] = (pitch, gate);
                self.play_head[self.n_play] = h as u8;
                self.n_play += 1;
            } else {
                continue;
            }
            if out.n_on < CLIP_POLY {
                out.ons[out.n_on] = (pitch, vel.clamp(0.02, 1.0));
                out.n_on += 1;
                self.last_note = pitch as i32;
            }
        }
    }

    /// Advance one sample.
    pub fn tick(
        &mut self,
        p: &ClipParams,
        pat: &ClipPattern,
        bpm: f32,
        sr: f32,
        song_beats: f64,
        rng: &mut Rng,
        out: &mut ClipOut,
    ) {
        out.n_off = 0;
        out.n_on = 0;
        out.macro_mask = 0;
        let mut i = 0;
        while i < self.n_play {
            self.playing[i].1 -= 1.0;
            let held_by_nobody = self.playing[i].1.is_infinite()
                && (p.mode != MODE_STATIC || !self.heads[self.play_head[i] as usize].on);
            if self.playing[i].1 <= 0.0 || held_by_nobody {
                out.off(self.playing[i].0);
                self.drop_playing(i);
            } else {
                i += 1;
            }
        }
        let active = self.is_active();
        if self.stop_pending || (active && !p.enabled) {
            self.stop_pending = false;
            for hd in &mut self.heads {
                hd.on = false;
                hd.stop = false;
            }
            self.transport = self.transport && p.enabled;
            self.position = -1.0;
            self.release_all(out);
            return;
        }
        if !active {
            return;
        }
        let len_t = p.length.clamp(1, CLIP_MAX_SIXTEENTHS) as i32 * 2;
        let (lo, hi) = p.loop_ticks(len_t);
        let grid = PlayGrid::new(len_t, lo, hi, p.time);
        let rate = CLIP_RATES[(p.rate as usize).min(CLIP_RATES.len() - 1)];
        let base = sr * 60.0 * p.feel_mul() / (bpm.clamp(40.0, 240.0) * 8.0 * rate);
        let q = LAUNCH_QUANT_BEATS[(p.launch_quant as usize).min(LAUNCH_QUANT_BEATS.len() - 1)] as f64;
        for h in 0..CLIP_KEYS {
            if !self.heads[h].on {
                continue;
            }
            if self.heads[h].stop {
                self.heads[h].stop = false;
                self.heads[h].on = false;
                self.release_head(h, out);
                continue;
            }
            if self.heads[h].waiting {
                if q <= 0.0 {
                    self.heads[h].waiting = false;
                } else {
                    let now = grid_line(song_beats, q);
                    match self.heads[h].launch_grid {
                        Some(g) if g != now => self.heads[h].waiting = false,
                        Some(_) => {}
                        None => self.heads[h].launch_grid = Some(now),
                    }
                    if self.heads[h].waiting && !self.heads[h].started {
                        continue;
                    }
                }
            }
            if self.heads[h].restart_pending && !self.heads[h].waiting {
                self.heads[h].restart_pending = false;
                self.heads[h].started = true;
                if h == self.lead {
                    self.lane_sent = [-1.0; LANE_MACROS];
                }
                self.release_head(h, out);
                let mut start = (p.offset as i32 * 2).min(len_t - 1);
                if self.heads[h].start != 0 {
                    // KB SPAN Offset steps wrap inside the clip's start..end
                    start = grid.lo + (start - grid.lo + self.heads[h].start).rem_euclid(len_t - grid.lo);
                }
                self.heads[h].ph.restart(p.mode, &grid, start, rng);
                self.heads[h].frac = 0.0;
            }
            if self.heads[h].ph.tick >= len_t {
                self.heads[h].ph.tick = 0;
            }
            if self.heads[h].frac <= 0.0 {
                let t = self.heads[h].ph.tick;
                // a tick is a 32nd: swing pairs of the swing division, in ticks
                let w = |t: i32| crate::modulation::swing_time(t as f64, p.swing, 8.0 * p.swing_div);
                let tick_len = base * (w(t + 1) - w(t)) as f32;
                if p.mode == MODE_STATIC {
                    if self.heads[h].ph.played_ticks == 0 {
                        self.fire(p, pat, h, 0, len_t, base, true, out);
                        if h == self.lead {
                            self.send_lanes(pat, 0, out);
                        }
                        self.heads[h].ph.played_ticks = 1;
                    }
                    if h == self.lead {
                        self.position = 0.0;
                    }
                    self.heads[h].frac = 1.0;
                } else {
                    if h == self.lead {
                        self.position = t as f32;
                        self.send_lanes(pat, t, out);
                    }
                    self.fire(p, pat, h, t, len_t, base, false, out);
                    self.heads[h].frac += tick_len;
                    if !self.heads[h].ph.advance(p.mode, &grid, rng) {
                        // a one-shot that ended with a quantised relaunch queued waits for its grid line
                        self.heads[h].started = false;
                        self.heads[h].on = self.heads[h].restart_pending;
                    }
                }
            }
            self.heads[h].frac -= 1.0;
        }
        if !self.is_active() {
            self.transport = false;
            self.position = -1.0;
        } else if !self.heads[self.lead].on {
            self.lead = self.heads.iter().position(|hd| hd.on).unwrap_or(0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;
    const TICK: usize = 3000; // 1/32 at 120 bpm

    /// A clip player with the pattern it plays.
    struct Pc {
        c: Clip,
        pat: ClipPattern,
    }

    impl core::ops::Deref for Pc {
        type Target = Clip;
        fn deref(&self) -> &Clip {
            &self.c
        }
    }

    impl core::ops::DerefMut for Pc {
        fn deref_mut(&mut self) -> &mut Clip {
            &mut self.c
        }
    }

    impl Pc {
        fn tick(&mut self, p: &ClipParams, bpm: f32, sr: f32, beats: f64, rng: &mut Rng, out: &mut ClipOut) {
            self.c.tick(p, &self.pat, bpm, sr, beats, rng, out);
        }
    }

    fn clip(notes: &[(u8, u8, u8)]) -> Pc {
        let mut pat = ClipPattern::default();
        for (i, &(start, len, pitch)) in notes.iter().enumerate() {
            pat.notes[i] = ClipNote::new(start, len, pitch, 1.0);
        }
        Pc {
            c: Clip::default(),
            pat,
        }
    }

    fn run(c: &mut Pc, p: &ClipParams, samples: usize) -> (Vec<(usize, u8)>, Vec<(usize, u8)>) {
        let mut rng = Rng::new(3);
        let mut out = ClipOut::default();
        let (mut ons, mut offs) = (Vec::new(), Vec::new());
        for s in 0..samples {
            c.tick(p, 120.0, SR, s as f64 / 24_000.0, &mut rng, &mut out);
            for &n in &out.offs[..out.n_off] {
                offs.push((s, n));
            }
            for &(n, _) in &out.ons[..out.n_on] {
                ons.push((s, n));
            }
        }
        (ons, offs)
    }

    fn params(length: u8) -> ClipParams {
        ClipParams {
            length: length as u16,
            launch_quant: 0,
            ..Default::default()
        }
    }

    #[test]
    fn note_packs_into_one_exact_f32() {
        for n in [
            ClipNote::new(0, 1, 0, 0.07),
            ClipNote::new(127, 64, 127, 1.0),
            ClipNote::new(34, 7, 41, 0.6),
        ] {
            assert_eq!(ClipNote::unpack(n.pack()), n);
            assert_eq!(ClipNote::unpack(format!("{}", n.pack()).parse::<f32>().unwrap()), n);
        }
        assert_eq!(ClipNote::new(127, 64, 127, 1.0).pack(), 16_777_216.0);
        assert_eq!(ClipNote::unpack(0.0).len, 0);
        assert_eq!(ClipNote::default().pack(), 0.0);
    }

    #[test]
    fn lane_points_pack_exactly_and_ramp_between_points() {
        for p in [
            LanePoint::new(0, 0, 0),
            LanePoint::new(255, 7, 127),
            LanePoint::new(37, 3, 64),
        ] {
            assert_eq!(LanePoint::unpack(p.pack()), p);
        }
        assert_eq!(LanePoint::new(255, 7, 127).pack(), LANE_POINT_MAX);
        assert!(!LanePoint::unpack(0.0).on);
        assert!(!LanePoint::unpack(LANE_POINT_MAX + 1.0).on);
        let pts = [
            LanePoint::new(4, 1, 0),
            LanePoint::new(12, 1, 127),
            LanePoint::new(0, 2, 50),
        ];
        assert_eq!(lane_value(&pts, 1, 0.0), Some(0.0), "held before the first point");
        assert_eq!(lane_value(&pts, 1, 8.0), Some(0.5));
        assert_eq!(lane_value(&pts, 1, 20.0), Some(1.0), "held after the last point");
        assert_eq!(lane_value(&pts, 2, 99.0), Some(50.0 / 127.0));
        assert_eq!(lane_value(&pts, 0, 3.0), None);
    }

    #[test]
    fn plays_notes_and_loops() {
        let mut c = clip(&[(0, 2, 36), (4, 4, 43)]);
        let p = params(4);
        c.set_transport(true, &p, false);
        let (ons, offs) = run(&mut c, &p, TICK * 17);
        assert_eq!(
            ons,
            [
                (0, 36),
                (TICK * 4, 43),
                (TICK * 8, 36),
                (TICK * 12, 43),
                (TICK * 16, 36)
            ]
        );
        assert_eq!(offs, [(TICK * 2, 36), (TICK * 8, 43), (TICK * 10, 36), (TICK * 16, 43)]);
        c.set_transport(false, &p, false);
        let (ons, offs) = run(&mut c, &p, TICK * 8);
        assert!(ons.is_empty());
        assert_eq!(offs, [(0, 36)]);
        assert!(!c.is_active());
    }

    #[test]
    fn polyphonic_notes_start_together() {
        let mut c = clip(&[(0, 4, 36), (0, 4, 43), (0, 4, 48)]);
        let p = params(4);
        c.set_transport(true, &p, false);
        let (ons, _) = run(&mut c, &p, 10);
        assert_eq!(ons, [(0, 36), (0, 43), (0, 48)]);
    }

    #[test]
    fn length_trans_and_rate() {
        let mut c = clip(&[(0, 1, 36), (6, 1, 40)]);
        let mut p = params(2);
        p.trans = 5;
        p.rate = 3;
        c.set_transport(true, &p, false);
        let (ons, _) = run(&mut c, &p, TICK * 5);
        // the note at tick 6 lies past the 2/16 length; 2x rate loops every 2 ticks of real time
        assert_eq!(ons, [(0, 41), (TICK * 2, 41), (TICK * 4, 41)]);
    }

    #[test]
    fn keys_launch_the_clip_transposed() {
        let mut c = clip(&[(0, 2, 36), (4, 2, 38)]);
        let mut p = params(4);
        assert!(!c.key_down(55, 1.0, &p, false));
        p.kb_span = 1;
        p.velo_trig = true;
        assert!(c.key_down(55, 0.5, &p, false));
        let mut rng = Rng::new(1);
        let mut out = ClipOut::default();
        c.tick(&p, 120.0, SR, 0.0, &mut rng, &mut out);
        assert_eq!(out.ons[0].0, 36 + 7);
        assert!((out.ons[0].1 - 0.5).abs() < 1e-5);
        assert!(c.key_down(48, 1.0, &p, false));
        let (ons, _) = run(&mut c, &p, TICK * 5);
        assert_eq!(ons, [(TICK * 4 - 1, 38)]);
        assert!(c.key_up(48, &p));
        let (ons, _) = run(&mut c, &p, TICK * 4);
        assert_eq!(ons, [(TICK * 3 - 1, 43)]);
        assert!(c.key_up(55, &p));
        let (ons, offs) = run(&mut c, &p, TICK * 8);
        assert!(ons.is_empty() && !c.is_active());
        assert_eq!(offs.len(), 1);
    }

    #[test]
    fn retrig_restarts_and_note_gate_off_keeps_playing() {
        let mut c = clip(&[(0, 1, 36), (4, 1, 38)]);
        let mut p = params(4);
        p.kb_span = 1;
        p.retrig = true;
        p.note_gate = false;
        c.key_down(48, 1.0, &p, false);
        run(&mut c, &p, TICK * 2);
        c.key_up(48, &p);
        c.key_down(50, 1.0, &p, false);
        let (ons, _) = run(&mut c, &p, TICK * 5);
        assert_eq!(ons, [(0, 38), (TICK * 4, 40)]);
        c.key_up(50, &p);
        let (ons, _) = run(&mut c, &p, TICK * 8);
        assert_eq!(ons.len(), 2);
        c.stop();
        run(&mut c, &p, 4);
        assert!(!c.is_active());
    }

    #[test]
    fn play_modes_move_the_playhead() {
        let notes = [(0, 1, 40), (2, 1, 41), (4, 1, 42), (6, 1, 43)];
        let seq = |mode: u8, ticks: usize| -> Vec<u8> {
            let mut c = clip(&notes);
            let mut p = params(4);
            p.mode = mode;
            p.time = 0;
            c.set_transport(true, &p, false);
            run(&mut c, &p, TICK * ticks).0.iter().map(|e| e.1).collect()
        };
        assert_eq!(seq(MODE_NORMAL, 10), [40, 41, 42, 43, 40]);
        assert_eq!(seq(MODE_REVERSE, 10), [43, 42, 41, 40, 43]);
        assert_eq!(seq(MODE_PENDULUM, 18), [40, 41, 42, 43, 43, 42, 41, 40, 41]);
        assert_eq!(seq(MODE_ONE_SHOT, 40), [40, 41, 42, 43]);
        let r = seq(MODE_RANDOM, 200);
        assert_eq!(r.len(), 100);
        assert!((40..=43).all(|n| r.contains(&n)));
        let r = seq(MODE_RAND_NODUP, 200);
        assert!(r.windows(2).all(|w| w[0] != w[1]));
        let r = seq(MODE_RAND_START, 200);
        assert_eq!(&r[..4], [40, 41, 42, 43]);
        assert!(r.windows(2).all(|w| w[1] == w[0] + 1 || w[0] == 43));
        let r = seq(MODE_RAND_END, 200);
        assert!(r.windows(2).all(|w| w[1] == w[0] + 1 || w[1] == 40));
        assert!(r.windows(2).any(|w| w[0] != 43 && w[1] == 40));
    }

    #[test]
    fn offset_starts_late_and_loop_markers_bound_the_repeat() {
        let notes = [(0, 1, 40), (2, 1, 41), (4, 1, 42), (6, 1, 43)];
        let seq = |mode: u8, offset: u8, lo: u8, hi: u8, ticks: usize| -> Vec<u8> {
            let mut c = clip(&notes);
            let mut p = params(4);
            p.mode = mode;
            p.offset = offset;
            p.loop_start = lo;
            p.loop_end = hi as u16;
            c.set_transport(true, &p, false);
            run(&mut c, &p, TICK * ticks).0.iter().map(|e| e.1).collect()
        };
        assert_eq!(seq(MODE_NORMAL, 3, 0, 0, 8), [43, 40, 41, 42]);
        assert_eq!(seq(MODE_NORMAL, 0, 1, 3, 10), [40, 41, 42, 41, 42]);
        assert_eq!(seq(MODE_REVERSE, 0, 1, 3, 8), [42, 41, 42, 41]);
        assert_eq!(seq(MODE_NORMAL, 0, 3, 1, 8), [40, 41, 42, 43]);
    }

    // One note per tick over a 4/16 clip, pitch 40 + tick; the start flag (loop start) at 2/16 = tick 4.
    fn start_flag_run(mode: u8, kb_key: Option<u8>) -> Vec<u8> {
        let notes: Vec<(u8, u8, u8)> = (0..8).map(|t| (t, 1, 40 + t)).collect();
        let mut c = clip(&notes);
        let mut p = params(4);
        p.mode = mode;
        p.time = 0;
        p.loop_start = 2;
        p.offset = 2;
        match kb_key {
            Some(k) => {
                p.kb_span = SPAN_OFFSET;
                p.offset_quant = 0;
                c.key_down(k, 1.0, &p, false);
            }
            None => c.set_transport(true, &p, false),
        }
        run(&mut c, &p, TICK * 64).0.iter().map(|e| e.1).collect()
    }

    #[test]
    fn the_start_flag_bounds_every_moving_mode() {
        for mode in [
            MODE_NORMAL,
            MODE_REVERSE,
            MODE_PENDULUM,
            MODE_RANDOM,
            MODE_RAND_NODUP,
            MODE_RAND_START,
            MODE_RAND_END,
            MODE_ONE_SHOT,
        ] {
            let ons = start_flag_run(mode, None);
            assert!(!ons.is_empty(), "mode {mode}");
            assert!(
                ons.iter().all(|&p| p >= 44),
                "mode {mode} played before the start: {ons:?}"
            );
        }
        let ons = start_flag_run(MODE_RANDOM, None);
        assert!(
            (44..48).all(|p| ons.contains(&p)),
            "every slice of start..end plays: {ons:?}"
        );
        assert_eq!(
            &start_flag_run(MODE_RAND_END, None)[..1],
            [44],
            "Rand.End begins at the start"
        );
    }

    #[test]
    fn kb_span_offset_steps_wrap_inside_start_and_end() {
        assert_eq!(
            &start_flag_run(MODE_NORMAL, Some(CLIP_ROOT_KEY as u8 + 5))[..5],
            [45, 46, 47, 44, 45]
        );
        assert_eq!(
            &start_flag_run(MODE_NORMAL, Some(CLIP_ROOT_KEY as u8 + 2))[..2],
            [46, 47]
        );
    }

    #[test]
    fn a_clip_starting_at_zero_plays_the_random_modes_as_before() {
        let g = PlayGrid::new(16, 0, 16, 0);
        assert_eq!((g.lo, g.slice, g.count), (0, 2, 8));
        let g = PlayGrid::new(16, 4, 16, 0);
        assert_eq!((g.lo, g.slice, g.count), (4, 2, 6));
        let g = PlayGrid::new(16, 12, 16, 6);
        assert_eq!((g.slice, g.count), (4, 1), "a slice is never longer than start..end");
    }

    #[test]
    fn triplet_and_dotted_feel_scale_the_tick() {
        let mut c = clip(&[(0, 1, 40), (2, 1, 41)]);
        let mut p = params(2);
        p.feel = 1;
        c.set_transport(true, &p, false);
        let (ons, _) = run(&mut c, &p, TICK * 3);
        assert_eq!(ons, [(0, 40), (TICK * 4 / 3, 41), (TICK * 8 / 3, 40)]);
        p.feel = 2;
        let mut c = clip(&[(0, 1, 40), (2, 1, 41)]);
        c.set_transport(true, &p, false);
        let (ons, _) = run(&mut c, &p, TICK * 4);
        assert_eq!(ons, [(0, 40), (TICK * 3, 41)]);
    }

    #[test]
    fn static_mode_holds_the_first_events() {
        let mut c = clip(&[(0, 1, 40), (0, 1, 47), (2, 1, 41)]);
        let mut p = params(4);
        p.mode = MODE_STATIC;
        c.set_transport(true, &p, false);
        let (ons, offs) = run(&mut c, &p, TICK * 20);
        assert_eq!(ons, [(0, 40), (0, 47)]);
        assert!(offs.is_empty());
        c.set_transport(false, &p, false);
        let (_, offs) = run(&mut c, &p, 10);
        assert_eq!(offs.len(), 2);
    }

    #[test]
    fn swing_delays_offbeat_sixteenths() {
        let mut c = clip(&[(0, 1, 40), (2, 1, 41), (4, 1, 42)]);
        let mut p = params(4);
        p.swing = 0.5;
        c.set_transport(true, &p, false);
        let (ons, _) = run(&mut c, &p, TICK * 5);
        assert_eq!(ons, [(0, 40), (TICK * 3, 41), (TICK * 4, 42)]);
    }

    #[test]
    fn swing_division_sets_the_swung_pair() {
        let mut c = clip(&[(0, 1, 40), (2, 1, 41), (4, 1, 42)]);
        let mut p = params(4);
        p.swing = 0.5;
        p.swing_div = 0.5;
        c.set_transport(true, &p, false);
        let (ons, _) = run(&mut c, &p, TICK * 7);
        assert_eq!(
            ons,
            [(0, 40), (TICK * 3, 41), (TICK * 6, 42)],
            "1/8 swing moves the off-beat eighth"
        );
    }

    #[test]
    fn launch_quant_waits_for_the_next_grid_line() {
        let mut c = clip(&[(0, 1, 40)]);
        let mut p = params(4);
        p.launch_quant = 3;
        c.set_transport(true, &p, true);
        let mut rng = Rng::new(1);
        let mut out = ClipOut::default();
        let mut first = None;
        for s in 0..48_000usize {
            c.tick(&p, 120.0, SR, 0.25 + s as f64 / 24_000.0, &mut rng, &mut out);
            if out.n_on > 0 && first.is_none() {
                first = Some(s);
            }
        }
        assert!((first.unwrap() as i64 - 18_000).abs() < 3);
    }

    #[test]
    fn old_step_clips_become_notes_with_ties() {
        let mut c = ClipPattern::default();
        c.set_from_steps(&[
            (26, 1.0),
            (26, 0.0),
            (26, 0.0),
            (-1, 0.0),
            (29, 0.5),
            (31, 0.9),
            (-1, 0.0),
            (33, 0.0),
        ]);
        let got: Vec<(u16, u8, u8)> = c
            .notes
            .iter()
            .filter(|n| n.len > 0)
            .map(|n| (n.start, n.len, n.pitch))
            .collect();
        assert_eq!(got, [(0, 6, 26), (8, 2, 29), (10, 2, 31)]);
        assert!((c.notes[1].velocity() - 0.5).abs() < 0.04);
    }
}

//! Arpeggiator modelled on the the reference synth ARP module: SHAPE over the held notes, TRANSPOSE shift/range
//! with its own range shape, PLAYBACK (latch, offset, repeats, gate, chance), RETRIGGER and VELOCITY.

use crate::clip::{PlayGrid, Playhead};
use crate::math::Rng;

pub const ARP_MAX_NOTES: usize = 16;
pub const ARP_POLY: usize = 16;
/// Step length in beats for the synced RATE values 1/1 .. 1/64.
pub const ARP_SYNC_BEATS: [f32; 7] = [4.0, 2.0, 1.0, 0.5, 0.25, 0.125, 0.0625];
/// LAUNCH QUANT values in beats: Off, 1/16, 1/8, 1/4, 1/2, 1 bar, 2 bars, 4 bars.
pub const LAUNCH_QUANT_BEATS: [f32; 8] = [0.0, 0.25, 0.5, 1.0, 2.0, 4.0, 8.0, 16.0];

pub const SHAPE_UP: u8 = 0;
pub const SHAPE_DOWN: u8 = 1;
pub const SHAPE_UP_DOWN: u8 = 2;
pub const SHAPE_DOWN_UP: u8 = 3;
pub const SHAPE_UP_PLUS_DOWN: u8 = 4;
pub const SHAPE_DOWN_PLUS_UP: u8 = 5;
pub const SHAPE_THUMB_UP: u8 = 6;
pub const SHAPE_THUMB_UD: u8 = 7;
pub const SHAPE_PINKY_UP: u8 = 8;
pub const SHAPE_PINKY_UD: u8 = 9;
pub const SHAPE_CONVERGE: u8 = 10;
pub const SHAPE_DIVERGE: u8 = 11;
pub const SHAPE_CON_DIVERGE: u8 = 12;
pub const SHAPE_CHORD: u8 = 13;
pub const SHAPE_RANDOM: u8 = 14;
pub const SHAPE_RND_NODUP: u8 = 15;
pub const SHAPE_RND_DRIFT: u8 = 16;
pub const SHAPE_RND_ONCE: u8 = 17;
pub const SHAPE_AS_PLAYED: u8 = 18;
/// Plays the pattern editor's note events instead of a fixed order.
pub const SHAPE_PATTERN: u8 = 19;
pub const SHAPE_COUNT: u8 = 20;
/// Last shape a transpose range can take.
pub const RANGE_SHAPE_MAX: u8 = SHAPE_RND_ONCE;

pub const PAT_NOTES: usize = 64;
pub const PAT_MAX_SIXTEENTHS: u8 = 64;
pub const PAT_STEPS: usize = PAT_MAX_SIXTEENTHS as usize;
/// Pattern rows are step numbers: 1 is the lowest held note, numbers outside the held notes WRAP.
pub const PAT_ROW_MIN: i8 = -12;
pub const PAT_ROW_MAX: i8 = 24;
/// Pattern MODE menu in clip play-mode terms: Normal, Reverse, Pendulum, Random, Rand Start, Rand End,
/// One Shot, Static.
pub const PAT_MODES: [u8; 8] = [
    crate::clip::MODE_NORMAL,
    crate::clip::MODE_REVERSE,
    crate::clip::MODE_PENDULUM,
    crate::clip::MODE_RANDOM,
    crate::clip::MODE_RAND_START,
    crate::clip::MODE_RAND_END,
    crate::clip::MODE_ONE_SHOT,
    crate::clip::MODE_STATIC,
];
pub const STEP_MODE_NORMAL: u8 = 0;
pub const STEP_MODE_NEW: u8 = 1;
pub const STEP_MODE_CHORD: u8 = 2;
pub const STEP_MODE_CHORD_NEW: u8 = 3;
pub const WRAP_NORMAL: u8 = 0;
pub const WRAP_CLAMP: u8 = 1;
pub const WRAP_FOLD: u8 = 2;
pub const WRAP_MUTE: u8 = 3;
pub const STRUM_MAX: i8 = 8;
/// STEP MODE New: a note counts as arriving with a step when it came at most this long before it.
pub const NEW_NOTE_WINDOW_S: f32 = 0.01;

/// One note event of the arp pattern: a step number played for a length of time.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PatNote {
    /// Start in pattern ticks (half a RATE step) from the pattern start, 0..=127.
    pub start: u8,
    /// Length in pattern ticks (1..=64); 0 marks an empty slot.
    pub len: u8,
    pub row: i8,
    pub accent: bool,
}

impl PatNote {
    pub fn new(start: u8, len: u8, row: i8, accent: bool) -> Self {
        Self {
            start: start.min(127),
            len: len.clamp(1, 64),
            row: row.clamp(PAT_ROW_MIN, PAT_ROW_MAX),
            accent,
        }
    }

    /// 0 = empty, otherwise 1 + start | (len-1)<<7 | (row - PAT_ROW_MIN)<<13 | accent<<19.
    pub fn pack(&self) -> f32 {
        if self.len == 0 {
            return 0.0;
        }
        let row = (self.row.clamp(PAT_ROW_MIN, PAT_ROW_MAX) - PAT_ROW_MIN) as u32;
        let v = self.start as u32 | ((self.len as u32 - 1) << 7) | (row << 13) | ((self.accent as u32) << 19);
        (v + 1) as f32
    }

    pub fn unpack(v: f32) -> Self {
        if !(v >= 1.0) || v > PAT_NOTE_MAX {
            return Self::default();
        }
        let v = v as u32 - 1;
        Self {
            start: (v & 127) as u8,
            len: ((v >> 7) & 63) as u8 + 1,
            row: (((v >> 13) & 63) as i32 + PAT_ROW_MIN as i32).min(PAT_ROW_MAX as i32) as i8,
            accent: (v >> 19) & 1 == 1,
        }
    }
}

/// Largest packed pattern note.
pub const PAT_NOTE_MAX: f32 = 827_392.0;
/// Range of a packed pattern lane step.
pub const PAT_AUTO_MAX: f32 = 2148.0;

/// Lanes under the pattern, one value per 16th: note velocity in percent and chord strum.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PatAuto {
    /// 0..=200 percent of the note's velocity.
    pub vel: u8,
    /// -8..=8: chord notes starting in this step are spread low to high (positive) or high to low.
    pub strum: i8,
}

impl Default for PatAuto {
    fn default() -> Self {
        Self { vel: 100, strum: 0 }
    }
}

impl PatAuto {
    pub fn new(vel: i32, strum: i32) -> Self {
        Self {
            vel: vel.clamp(0, 200) as u8,
            strum: strum.clamp(-(STRUM_MAX as i32), STRUM_MAX as i32) as i8,
        }
    }

    /// (vel - 100) + 256 * strum, so 0 is the neutral step.
    pub fn pack(&self) -> f32 {
        (self.vel as i32 - 100 + 256 * self.strum as i32) as f32
    }

    pub fn unpack(v: f32) -> Self {
        if !v.is_finite() {
            return Self::default();
        }
        let v = v.round().clamp(-PAT_AUTO_MAX, PAT_AUTO_MAX) as i32;
        let strum = (v + 128).div_euclid(256);
        Self::new(v - 256 * strum + 100, strum)
    }
}

/// Automation lanes under the pattern; each drives the target it is set to, one value per 16th.
pub const ARP_LANES: usize = 3;
pub const LANE_TARGET_OFF: u8 = 0;
/// Step value: percent of GATE, 0..=200.
pub const LANE_TARGET_GATE: u8 = 1;
/// Step value: percent of CHANCE, 0..=100.
pub const LANE_TARGET_CHANCE: u8 = 2;
/// Step value: 100 + semitones, 76..=124.
pub const LANE_TARGET_PITCH: u8 = 3;
/// MACRO 1..8 follow; step value: percent of the macro's travel, 0..=100.
pub const LANE_TARGET_MACRO: u8 = 4;
pub const LANE_TARGETS: u8 = LANE_TARGET_MACRO + 8;
pub const LANE_TARGET_DEFAULTS: [u8; ARP_LANES] = [LANE_TARGET_GATE, LANE_TARGET_CHANCE, LANE_TARGET_PITCH];
pub const LANE_STEP_MAX: u8 = 200;
/// Largest packed automation step: every lane at `LANE_STEP_MAX`.
pub const PAT_LANES_MAX: f32 = 13_224_393.0;

/// One 16th of the automation lanes: a value per lane, or none (the lane leaves the step to the knob).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PatLaneStep {
    pub v: [Option<u8>; ARP_LANES],
}

impl PatLaneStep {
    /// Lane k's value + 1 in byte k, 0 for none; below 2^24, exact in an f32.
    pub fn pack(&self) -> f32 {
        let mut x = 0u32;
        for (k, v) in self.v.iter().enumerate() {
            if let Some(v) = *v {
                x |= (v.min(LANE_STEP_MAX) as u32 + 1) << (8 * k);
            }
        }
        x as f32
    }

    pub fn unpack(v: f32) -> Self {
        let mut s = Self::default();
        if !(v >= 0.0) || v > PAT_LANES_MAX {
            return s;
        }
        let x = v as u32;
        for (k, o) in s.v.iter_mut().enumerate() {
            let b = (x >> (8 * k)) & 255;
            if b > 0 {
                *o = Some((b - 1).min(LANE_STEP_MAX as u32) as u8);
            }
        }
        s
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ArpPattern {
    /// Pattern length in 16ths (1..=64).
    pub length: u8,
    /// Index into `PAT_MODES`.
    pub mode: u8,
    /// Slice length for the random modes, as the clip TIME menu.
    pub time: u8,
    pub step_mode: u8,
    pub wrap: u8,
    /// Semitones a wrapped step is transposed by, 0..=24.
    pub pitch: u8,
    /// Most wraps that still transpose (0 = no limit).
    pub range: u8,
    /// How far an accented note is pushed towards full velocity.
    pub accent: f32,
    pub notes: [PatNote; PAT_NOTES],
    pub auto: [PatAuto; PAT_STEPS],
    pub lane_target: [u8; ARP_LANES],
    pub lanes: [PatLaneStep; PAT_STEPS],
}

impl Default for ArpPattern {
    fn default() -> Self {
        let mut notes = [PatNote::default(); PAT_NOTES];
        for (i, n) in notes.iter_mut().take(16).enumerate() {
            *n = PatNote::new(i as u8 * 2, 2, (i % 4) as i8 + 1, i % 4 == 0);
        }
        Self {
            length: 16,
            mode: 0,
            time: 4,
            step_mode: STEP_MODE_NORMAL,
            wrap: WRAP_NORMAL,
            pitch: 12,
            range: 0,
            accent: 0.5,
            notes,
            auto: [PatAuto::default(); PAT_STEPS],
            lane_target: LANE_TARGET_DEFAULTS,
            lanes: [PatLaneStep::default(); PAT_STEPS],
        }
    }
}

impl ArpPattern {
    /// Value the automation lanes give `target` on 16th `step`: the first lane set to it with a value there.
    pub fn lane_value(&self, step: usize, target: u8) -> Option<u8> {
        let s = self.lanes[step.min(PAT_STEPS - 1)];
        (0..ARP_LANES)
            .filter(|&k| self.lane_target[k] == target)
            .find_map(|k| s.v[k])
    }

    /// Held note (index into the sorted held notes) and semitone offset step `k` (0 = lowest) plays with
    /// `n` notes held, or None when WRAP mutes it.
    pub fn resolve(&self, k: i32, n: usize) -> Option<(usize, i32)> {
        let n = n.max(1) as i32;
        if (0..n).contains(&k) {
            return Some((k as usize, 0));
        }
        match self.wrap {
            WRAP_CLAMP => Some((k.clamp(0, n - 1) as usize, 0)),
            WRAP_FOLD => {
                let span = (2 * (n - 1)).max(1);
                let m = k.rem_euclid(span);
                Some(((if m < n { m } else { span - m }) as usize, 0))
            }
            WRAP_MUTE => None,
            _ => {
                let mut wraps = k.div_euclid(n);
                if self.range > 0 {
                    wraps = wraps.clamp(-(self.range as i32), self.range as i32);
                }
                Some((k.rem_euclid(n) as usize, wraps * self.pitch.min(24) as i32))
            }
        }
    }
}

pub const LANE_MAX: usize = 32;
pub const STEP_ON: u8 = 0;
pub const STEP_TIE: u8 = 1;
pub const STEP_REST: u8 = 2;

/// One step of the arp step lane. The all-default step packs to 0.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ArpStep {
    pub kind: u8,
    /// 0..=15, scales the note velocity by (vel + 1) / 16.
    pub vel: u8,
    /// 0 follows GATE, 1..=15 is gate / 8 of the step.
    pub gate: u8,
    pub trans: i8,
    /// 1..=4 hits per step.
    pub ratchet: u8,
}

impl ArpStep {
    pub fn new(kind: u8, vel: u8, gate: u8, trans: i8, ratchet: u8) -> Self {
        Self {
            kind: kind.min(STEP_REST),
            vel: vel.min(15),
            gate: gate.min(15),
            trans: trans.clamp(-24, 24),
            ratchet: ratchet.clamp(1, 4),
        }
    }

    pub fn pack(&self) -> f32 {
        let v = (self.kind.min(3) as u32)
            | (15 - self.vel.min(15) as u32) << 2
            | (self.gate.min(15) as u32) << 6
            | ((self.trans.clamp(-24, 24) as i32 as u32) & 63) << 10
            | (self.ratchet.clamp(1, 4) as u32 - 1) << 16;
        v as f32
    }

    pub fn unpack(v: f32) -> Self {
        if !(v >= 0.0) || v >= 262_144.0 {
            return Self::new(STEP_ON, 15, 0, 0, 1);
        }
        let v = v as u32;
        let t = ((v >> 10) & 63) as i32;
        Self::new(
            (v & 3) as u8,
            15 - ((v >> 2) & 15) as u8,
            ((v >> 6) & 15) as u8,
            (if t >= 32 { t - 64 } else { t }) as i8,
            ((v >> 16) & 3) as u8 + 1,
        )
    }

    fn vel_mul(&self) -> f32 {
        (self.vel as f32 + 1.0) / 16.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArpLane {
    pub on: bool,
    pub len: u8,
    pub steps: [ArpStep; LANE_MAX],
}

impl Default for ArpLane {
    fn default() -> Self {
        Self {
            on: false,
            len: 16,
            steps: [ArpStep::new(STEP_ON, 15, 0, 0, 1); LANE_MAX],
        }
    }
}

impl ArpLane {
    fn step(&self, i: usize) -> ArpStep {
        self.steps[i % (self.len.clamp(1, LANE_MAX as u8) as usize)]
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ArpParams {
    pub enabled: bool,
    pub shape: u8,
    pub rate_hz_mode: bool,
    pub rate_idx: u8,
    pub rate_hz: f32,
    pub trip: bool,
    pub dot: bool,
    pub shift: i8,
    pub range: u8,
    pub range_shape: u8,
    pub latch: bool,
    pub thru: bool,
    pub offset: i8,
    /// 0 = infinite
    pub repeats: u8,
    pub gate: f32,
    pub chance: f32,
    pub chance_pre: bool,
    pub retrig_launch: bool,
    pub retrig_rate_on: bool,
    pub retrig_rate_idx: u8,
    pub retrig_note: bool,
    pub retrig_first: bool,
    pub vel_on: bool,
    pub vel_retrig: bool,
    pub vel_decay: f32,
    pub vel_target: f32,
    pub launch_quant: u8,
    pub swing: f32,
    pub swing_div: f32, // beats: swing lengthens the first of each pair
    // Pre-the reference synth controls kept so factory presets and old patches still load
    pub mode: u8,
    pub rate_div: u8,
    pub octaves: u8,
    pub lane: ArpLane,
    pub pat: ArpPattern,
    /// Notes and velocities (MIDI 1..=127) the arp takes; anything outside plays straight through.
    pub key_lo: u8,
    pub key_hi: u8,
    pub vel_lo: u8,
    pub vel_hi: u8,
}

impl Default for ArpParams {
    fn default() -> Self {
        Self {
            enabled: false,
            shape: SHAPE_UP,
            rate_hz_mode: false,
            rate_idx: 4,
            rate_hz: 8.0,
            trip: false,
            dot: false,
            shift: 0,
            range: 0,
            range_shape: SHAPE_UP,
            latch: false,
            thru: false,
            offset: 0,
            repeats: 0,
            gate: 1.0,
            chance: 1.0,
            chance_pre: false,
            retrig_launch: true,
            retrig_rate_on: false,
            retrig_rate_idx: 0,
            retrig_note: false,
            retrig_first: true,
            vel_on: false,
            vel_retrig: false,
            vel_decay: 0.0,
            vel_target: 0.5,
            launch_quant: 1,
            swing: 0.0,
            swing_div: 0.25,
            mode: 0,
            rate_div: 3,
            octaves: 1,
            lane: ArpLane::default(),
            pat: ArpPattern::default(),
            key_lo: 0,
            key_hi: 127,
            vel_lo: 1,
            vel_hi: 127,
        }
    }
}

impl ArpParams {
    /// True when the arp takes this input note; false sends it straight to the voices.
    pub fn takes(&self, note: u8, vel: f32) -> bool {
        let v = (vel.clamp(0.0, 1.0) * 127.0).round() as u8;
        (self.key_lo..=self.key_hi).contains(&note) && (self.vel_lo..=self.vel_hi).contains(&v.max(1))
    }

    /// Takes the settings an arp slot does not hold (on/off, latch, swing, launch quantise, key and velocity
    /// ranges, the old pre-slot controls) from `g`.
    pub fn copy_globals(&mut self, g: &ArpParams) {
        self.enabled = g.enabled;
        self.latch = g.latch;
        self.swing = g.swing;
        self.swing_div = g.swing_div;
        self.launch_quant = g.launch_quant;
        self.mode = g.mode;
        self.rate_div = g.rate_div;
        self.octaves = g.octaves;
        self.key_lo = g.key_lo;
        self.key_hi = g.key_hi;
        self.vel_lo = g.vel_lo;
        self.vel_hi = g.vel_hi;
    }

    /// Beats per step in BPM mode.
    pub fn step_beats(&self) -> f32 {
        let mut b = ARP_SYNC_BEATS[(self.rate_idx as usize).min(ARP_SYNC_BEATS.len() - 1)];
        if self.trip {
            b *= 2.0 / 3.0;
        }
        if self.dot {
            b *= 1.5;
        }
        b
    }

    fn step_samples(&self, bpm: f32, sr: f32) -> f32 {
        if self.rate_hz_mode {
            sr / self.rate_hz.clamp(0.1, 50.0)
        } else {
            (60.0 / bpm.clamp(40.0, 240.0)) * self.step_beats() * sr
        }
    }

    /// Translate the old mode / rate / octaves trio into SHAPE, RATE and TRANSPOSE.
    pub fn apply_legacy(&mut self) {
        self.shape = match self.mode {
            1 => SHAPE_DOWN,
            2 => SHAPE_UP_DOWN,
            3 => SHAPE_RANDOM,
            4 => SHAPE_AS_PLAYED,
            _ => SHAPE_UP,
        };
        self.range_shape = match self.mode {
            1 => SHAPE_DOWN,
            3 => SHAPE_RANDOM,
            _ => SHAPE_UP,
        };
        let (idx, trip) = match self.rate_div {
            0 => (2, false),
            1 => (3, false),
            2 => (3, true),
            4 => (4, true),
            5 => (5, false),
            _ => (4, false),
        };
        self.rate_idx = idx;
        self.trip = trip;
        self.dot = false;
        self.rate_hz_mode = false;
        self.shift = 12;
        self.range = self.octaves.clamp(1, 4) - 1;
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ArpOut {
    pub offs: [u8; ARP_POLY],
    pub n_off: usize,
    pub ons: [(u8, f32); ARP_POLY],
    pub n_on: usize,
    /// Macros the pattern's automation lanes set on this tick (bit per MACRO) and their values.
    pub macro_mask: u8,
    pub macros: [f32; crate::clip::LANE_MACROS],
}

impl Default for ArpOut {
    fn default() -> Self {
        Self {
            offs: [0; ARP_POLY],
            n_off: 0,
            ons: [(0, 0.0); ARP_POLY],
            n_on: 0,
            macro_mask: 0,
            macros: [0.0; crate::clip::LANE_MACROS],
        }
    }
}

impl ArpOut {
    fn off(&mut self, n: u8) {
        if self.n_off < ARP_POLY {
            self.offs[self.n_off] = n;
            self.n_off += 1;
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct RandState {
    last: u8,
    perm: [u8; ARP_MAX_NOTES],
    perm_n: u8,
}

fn up_down(pos: usize, n: usize) -> usize {
    if n <= 1 {
        return 0;
    }
    let t = n - 1;
    let k = pos % (2 * t);
    if k <= t {
        k
    } else {
        2 * t - k
    }
}

fn converge(pos: usize, n: usize) -> usize {
    let k = pos % n;
    if k % 2 == 0 {
        k / 2
    } else {
        n - 1 - k / 2
    }
}

/// Steps in one pass of `shape` over `n` items.
pub fn shape_len(shape: u8, n: usize) -> usize {
    let n = n.max(1);
    let t = n - 1;
    match shape {
        SHAPE_UP_DOWN | SHAPE_DOWN_UP | SHAPE_THUMB_UP | SHAPE_PINKY_UP | SHAPE_CON_DIVERGE => (2 * t).max(1),
        SHAPE_UP_PLUS_DOWN | SHAPE_DOWN_PLUS_UP => 2 * n,
        SHAPE_THUMB_UD | SHAPE_PINKY_UD => (4 * t.saturating_sub(1)).max(2 * t).max(1),
        SHAPE_CHORD => 1,
        _ => n,
    }
}

/// Index (0 = lowest) played at `pos` of a deterministic shape.
pub fn shape_index(shape: u8, n: usize, pos: usize) -> usize {
    let n = n.max(1);
    let t = n - 1;
    let pos = pos % shape_len(shape, n);
    match shape {
        SHAPE_DOWN => t - pos,
        SHAPE_UP_DOWN => up_down(pos, n),
        SHAPE_DOWN_UP => t - up_down(pos, n),
        SHAPE_UP_PLUS_DOWN => {
            if pos < n {
                pos
            } else {
                2 * n - 1 - pos
            }
        }
        SHAPE_DOWN_PLUS_UP => t - if pos < n { pos } else { 2 * n - 1 - pos },
        SHAPE_THUMB_UP => {
            if pos % 2 == 0 || t == 0 {
                0
            } else {
                (pos + 1) / 2
            }
        }
        SHAPE_THUMB_UD => {
            if pos % 2 == 0 || t == 0 {
                0
            } else {
                1 + up_down(pos / 2, t)
            }
        }
        SHAPE_PINKY_UP => {
            if pos % 2 == 0 {
                pos / 2
            } else {
                t
            }
        }
        SHAPE_PINKY_UD => {
            if pos % 2 == 0 {
                up_down(pos / 2, t)
            } else {
                t
            }
        }
        SHAPE_CONVERGE => converge(pos, n),
        SHAPE_DIVERGE => converge(t - pos, n),
        SHAPE_CON_DIVERGE => {
            if pos < n {
                converge(pos, n)
            } else {
                converge(2 * t - pos, n)
            }
        }
        _ => pos.min(t),
    }
}

fn pick(shape: u8, n: usize, pos: usize, st: &mut RandState, rng: &mut Rng) -> usize {
    let n = n.clamp(1, ARP_MAX_NOTES);
    let rnd = |rng: &mut Rng, m: usize| ((rng.next_f32() * m as f32) as usize).min(m - 1);
    let idx = match shape {
        SHAPE_RANDOM => rnd(rng, n),
        SHAPE_RND_NODUP => {
            if n == 1 {
                0
            } else {
                let k = rnd(rng, n - 1);
                if k >= (st.last as usize).min(n - 1) {
                    k + 1
                } else {
                    k
                }
            }
        }
        SHAPE_RND_DRIFT => {
            let last = (st.last as usize).min(n - 1);
            if n == 1 {
                0
            } else if last == 0 {
                1
            } else if last == n - 1 {
                n - 2
            } else if rng.next_f32() < 0.5 {
                last + 1
            } else {
                last - 1
            }
        }
        SHAPE_RND_ONCE => {
            if st.perm_n as usize != n {
                for (i, p) in st.perm.iter_mut().enumerate() {
                    *p = i as u8;
                }
                for i in (1..n).rev() {
                    st.perm.swap(i, rnd(rng, i + 1));
                }
                st.perm_n = n as u8;
            }
            st.perm[pos % n] as usize
        }
        _ => shape_index(shape, n, pos),
    };
    st.last = idx as u8;
    idx
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Arp {
    held: [(u8, f32); ARP_MAX_NOTES],
    len: usize,
    keys_down: usize,
    step: usize,
    clock_step: usize,
    vel_step: u32,
    accum: f32,
    retrig_accum: f32,
    playing: [(u8, f32); ARP_POLY],
    n_play: usize,
    launch_pending: bool,
    /// RATE step length the step in progress was timed with.
    last_step_len: f32,
    launch_grid: Option<i64>,
    cur_pass: Option<usize>,
    cur_trans: usize,
    rs_note: RandState,
    rs_trans: RandState,
    lane_pos: usize,
    ratchet_left: u8,
    ratchet_cd: f32,
    ratchet_iv: f32,
    ratchet_gate: f32,
    ratchet_hold: bool,
    fired: [(u8, f32); ARP_POLY],
    n_fired: usize,
    pat_ph: Playhead,
    pat_live: bool,
    pat_restart: bool,
    pat_done: bool,
    pat_ticks: i32,
    /// Notes that arrived together with the coming step (STEP MODE New), one bit per MIDI note.
    fresh: [u64; 2],
    /// Samples since the newest of them arrived.
    fresh_age: u32,
    /// Strummed notes waiting for their turn: note, velocity, gate, samples left.
    pend: [(u8, f32, f32, f32); ARP_POLY],
    n_pend: usize,
}

impl Arp {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn held_len(&self) -> usize {
        self.len
    }

    /// Notes currently sounding from the arp.
    pub fn playing(&self) -> impl Iterator<Item = u8> + '_ {
        self.playing[..self.n_play].iter().map(|p| p.0)
    }

    /// Restart the shape and transpose range from their first step.
    pub fn retrigger(&mut self, p: &ArpParams) {
        self.step = 0;
        self.lane_pos = 0;
        self.cur_pass = None;
        self.pat_restart = true;
        if self.accum >= 2.0 {
            self.accum = 0.0;
            self.clock_step = 0;
        }
        if p.vel_retrig {
            self.vel_step = 0;
        }
    }

    pub fn key_down(&mut self, note: u8, vel: f32, p: &ArpParams) {
        if p.latch && self.keys_down == 0 {
            self.len = 0;
        }
        let was_empty = self.len == 0;
        self.keys_down += 1;
        if !self.held[..self.len].iter().any(|h| h.0 == note) {
            if self.len == ARP_MAX_NOTES {
                self.held.copy_within(1..ARP_MAX_NOTES, 0);
                self.len -= 1;
            }
            self.held[self.len] = (note, vel);
            self.len += 1;
        }
        self.fresh[(note as usize >> 6) & 1] |= 1 << (note & 63);
        self.fresh_age = 0;
        if was_empty {
            self.accum = 0.0;
            self.clock_step = 0;
            self.retrig_accum = 0.0;
            self.vel_step = 0;
            self.lane_pos = 0;
            self.ratchet_left = 0;
            self.launch_pending = false;
            self.n_pend = 0;
            if p.retrig_first || p.retrig_note {
                self.step = 0;
                self.cur_pass = None;
                self.pat_restart = true;
            }
        } else if p.retrig_note {
            self.retrigger(p);
        }
    }

    /// A slot was launched: the arp plays on and restarts (RETRIGGER LAUNCH) on the next LAUNCH QUANT grid
    /// line of the running clock, or at once without one.
    pub fn launch(&mut self) {
        if self.len == 0 {
            return;
        }
        self.launch_pending = true;
        self.launch_grid = None;
    }

    pub fn key_up(&mut self, note: u8, p: &ArpParams) {
        self.keys_down = self.keys_down.saturating_sub(1);
        if p.latch {
            return;
        }
        if let Some(pos) = self.held[..self.len].iter().position(|h| h.0 == note) {
            self.held.copy_within(pos + 1..self.len, pos);
            self.len -= 1;
        }
    }

    /// Drop latched notes whose keys are no longer down (LATCH switched off).
    pub fn unlatch(&mut self) {
        if self.keys_down == 0 {
            self.len = 0;
        }
    }

    fn start_note(&mut self, note: u8, vel: f32, gate: f32, out: &mut ArpOut) {
        if let Some(i) = self.playing[..self.n_play].iter().position(|pl| pl.0 == note) {
            out.off(note);
            self.playing[i].1 = gate;
        } else if self.n_play < ARP_POLY {
            self.playing[self.n_play] = (note, gate);
            self.n_play += 1;
        } else {
            return;
        }
        if out.n_on < ARP_POLY {
            out.ons[out.n_on] = (note, vel);
            out.n_on += 1;
        }
    }

    /// Advance one sample. `song_beats` is the transport position when a clock is running,
    /// which LAUNCH QUANT waits on.
    pub fn tick(&mut self, p: &ArpParams, bpm: f32, sr: f32, song_beats: Option<f64>, rng: &mut Rng, out: &mut ArpOut) {
        out.n_off = 0;
        out.n_on = 0;
        out.macro_mask = 0;
        if self.fresh != [0, 0] {
            self.fresh_age += 1;
            if self.fresh_age as f32 > NEW_NOTE_WINDOW_S * sr {
                self.fresh = [0, 0];
            }
        }
        let mut i = 0;
        while i < self.n_play {
            self.playing[i].1 -= 1.0;
            if self.playing[i].1 <= 0.0 || self.len == 0 {
                out.off(self.playing[i].0);
                self.n_play -= 1;
                self.playing[i] = self.playing[self.n_play];
            } else {
                i += 1;
            }
        }
        let mut i = 0;
        while i < self.n_pend {
            self.pend[i].3 -= 1.0;
            if self.pend[i].3 <= 0.0 {
                let (note, vel, gate, _) = self.pend[i];
                self.n_pend -= 1;
                self.pend[i] = self.pend[self.n_pend];
                if self.len > 0 {
                    self.start_note(note, vel, gate, out);
                }
            } else {
                i += 1;
            }
        }
        if self.len == 0 {
            self.n_pend = 0;
            return;
        }
        if self.launch_pending {
            let q = LAUNCH_QUANT_BEATS[(p.launch_quant as usize).min(LAUNCH_QUANT_BEATS.len() - 1)] as f64;
            let land = match song_beats {
                Some(b) if q > 0.0 => {
                    let grid = (b / q).floor() as i64;
                    match self.launch_grid {
                        Some(g) => g != grid,
                        None => {
                            self.launch_grid = Some(grid);
                            false
                        }
                    }
                }
                _ => true,
            };
            if land {
                self.launch_pending = false;
                if p.retrig_launch {
                    self.retrigger(p);
                }
            }
        }
        // a rate change (knob, matrix, tempo) stretches the step in progress instead of waiting for its end
        let step_len = p.step_samples(bpm, sr);
        if self.last_step_len > 0.0 && step_len != self.last_step_len && self.accum > 0.0 {
            self.accum *= step_len / self.last_step_len;
        }
        self.last_step_len = step_len;
        if p.retrig_rate_on {
            if self.retrig_accum <= 0.0 {
                self.retrigger(p);
                let beats = ARP_SYNC_BEATS[(p.retrig_rate_idx as usize).min(ARP_SYNC_BEATS.len() - 1)];
                self.retrig_accum += (60.0 / bpm.clamp(40.0, 240.0)) * beats * sr;
            }
            self.retrig_accum -= 1.0;
        }
        if self.ratchet_left > 0 && self.ratchet_cd <= 0.0 {
            self.ratchet_left -= 1;
            self.ratchet_cd += self.ratchet_iv;
            let g = if self.ratchet_left == 0 && self.ratchet_hold {
                f32::INFINITY
            } else {
                self.ratchet_gate
            };
            for k in 0..self.n_fired {
                let (nn, vv) = self.fired[k];
                self.start_note(nn, vv, g, out);
            }
        }
        if p.shape == SHAPE_PATTERN {
            self.tick_pattern(p, bpm, sr, rng, out);
            return;
        }
        if self.accum <= 0.0 {
            let base = p.step_samples(bpm, sr);
            let step_len = if p.swing > 0.0 {
                // steps fall on the swung grid of the swing division
                let sb = (base / ((60.0 / bpm.clamp(40.0, 240.0)) * sr)) as f64;
                let w = |m: f64| crate::modulation::swing_time(m, p.swing, p.swing_div);
                let k = self.clock_step as f64;
                (base as f64 * (w((k + 1.0) * sb) - w(k * sb)) / sb) as f32
            } else {
                base
            };
            self.accum += step_len;
            self.clock_step += 1;
            let lane = if p.lane.on {
                Some(p.lane.step(self.lane_pos))
            } else {
                None
            };
            let tie_next = p.lane.on && p.lane.step(self.lane_pos + 1).kind == STEP_TIE;
            let gate = match lane {
                Some(st) if st.gate > 0 => st.gate as f32 / 8.0,
                _ => p.gate.clamp(0.01, 2.0),
            };
            if lane.is_some() {
                self.lane_pos += 1;
                self.ratchet_left = 0;
            }
            if lane.is_some_and(|st| st.kind == STEP_TIE) {
                let end = if tie_next {
                    f32::INFINITY
                } else {
                    (gate * step_len).max(1.0)
                };
                for pl in &mut self.playing[..self.n_play] {
                    if pl.1.is_infinite() {
                        pl.1 = end;
                    }
                }
                self.accum -= 1.0;
                return;
            }
            if gate <= 1.0 {
                for pl in &self.playing[..self.n_play] {
                    out.off(pl.0);
                }
                self.n_play = 0;
            } else if lane.is_some() {
                let mut i = 0;
                while i < self.n_play {
                    if self.playing[i].1.is_infinite() {
                        out.off(self.playing[i].0);
                        self.n_play -= 1;
                        self.playing[i] = self.playing[self.n_play];
                    } else {
                        i += 1;
                    }
                }
            }
            if lane.is_some_and(|st| st.kind == STEP_REST) {
                self.accum -= 1.0;
                return;
            }

            let n = self.len;
            let range = (p.range as usize).min(ARP_MAX_NOTES - 1);
            let ln = shape_len(p.shape, n);
            let lt = shape_len(p.range_shape, range + 1);
            let finished = p.repeats > 0 && self.step >= p.repeats as usize * ln * lt;
            if !finished {
                let chance = p.chance.clamp(0.0, 1.0);
                let play = chance >= 1.0 || rng.next_f32() < chance;
                if play || !p.chance_pre {
                    let mut notes = self.held;
                    if p.shape != SHAPE_AS_PLAYED {
                        notes[..n].sort_unstable_by_key(|h| h.0);
                    }
                    let pos = (self.step as i64 + p.offset as i64).rem_euclid(ln as i64) as usize;
                    let pass = self.step / ln;
                    let idx = if p.shape == SHAPE_CHORD {
                        0
                    } else {
                        pick(p.shape, n, pos, &mut self.rs_note, rng)
                    };
                    if self.cur_pass != Some(pass) {
                        self.cur_pass = Some(pass);
                        self.cur_trans = pick(p.range_shape, range + 1, pass % lt, &mut self.rs_trans, rng);
                    }
                    if play {
                        let mut gate_len = (gate * step_len).max(1.0);
                        if let Some(st) = lane {
                            let r = st.ratchet.clamp(1, 4);
                            let iv = step_len / r as f32;
                            gate_len = (gate * iv).max(1.0).min(iv);
                            self.n_fired = 0;
                            if r > 1 {
                                self.ratchet_left = r - 1;
                                self.ratchet_iv = iv;
                                self.ratchet_cd = iv;
                                self.ratchet_gate = gate_len;
                                self.ratchet_hold = tie_next;
                            } else if tie_next {
                                gate_len = f32::INFINITY;
                            }
                        }
                        let (n0, n1) = if p.shape == SHAPE_CHORD { (0, n) } else { (idx, idx + 1) };
                        let (t0, t1) = if p.range_shape == SHAPE_CHORD {
                            (0, range + 1)
                        } else {
                            (self.cur_trans, self.cur_trans + 1)
                        };
                        for ti in t0..t1 {
                            for &(base_note, vel_in) in &notes[n0..n1] {
                                let mut note = (base_note as i32 + ti as i32 * p.shift as i32).clamp(0, 127) as u8;
                                let mut vel = if p.vel_on {
                                    let k = (1.0 - p.vel_decay.clamp(0.0, 1.0)).powi(self.vel_step as i32);
                                    (p.vel_target + (vel_in - p.vel_target) * k).clamp(0.02, 1.0)
                                } else {
                                    vel_in
                                };
                                if let Some(st) = lane {
                                    note = (note as i32 + st.trans as i32).clamp(0, 127) as u8;
                                    vel = (vel * st.vel_mul()).clamp(0.02, 1.0);
                                    if self.n_fired < ARP_POLY {
                                        self.fired[self.n_fired] = (note, vel);
                                        self.n_fired += 1;
                                    }
                                }
                                self.start_note(note, vel, gate_len, out);
                            }
                        }
                        self.vel_step = self.vel_step.saturating_add(1);
                    }
                    self.step += 1;
                }
            }
            self.fresh = [0; 2];
        }
        if self.ratchet_left > 0 {
            self.ratchet_cd -= 1.0;
        }
        self.accum -= 1.0;
    }

    fn is_fresh(&self, note: u8) -> bool {
        self.fresh[(note as usize >> 6) & 1] & (1 << (note & 63)) != 0
    }

    /// One sample of the Pattern shape: the pattern's note events pick held notes by step number.
    fn tick_pattern(&mut self, p: &ArpParams, bpm: f32, sr: f32, rng: &mut Rng, out: &mut ArpOut) {
        if self.accum <= 0.0 {
            let len_t = p.pat.length.clamp(1, PAT_MAX_SIXTEENTHS) as i32 * 2;
            let grid = PlayGrid::new(len_t, 0, len_t, p.pat.time);
            let mode = PAT_MODES[(p.pat.mode as usize).min(PAT_MODES.len() - 1)];
            // a pattern tick is half a RATE step
            let base = p.step_samples(bpm, sr) * 0.5;
            let tick_len = if p.swing > 0.0 {
                let sb = (base / ((60.0 / bpm.clamp(40.0, 240.0)) * sr)) as f64;
                let w = |m: f64| crate::modulation::swing_time(m, p.swing, p.swing_div);
                let k = self.clock_step as f64;
                (base as f64 * (w((k + 1.0) * sb) - w(k * sb)) / sb) as f32
            } else {
                base
            };
            self.accum += tick_len;
            self.clock_step += 1;
            self.ratchet_left = 0;
            if self.pat_restart || !self.pat_live {
                self.pat_restart = false;
                self.pat_live = true;
                self.pat_done = false;
                self.pat_ticks = 0;
                self.cur_pass = None;
                let start = (p.offset as i32 * 2).rem_euclid(len_t);
                self.pat_ph.restart(mode, &grid, start, rng);
            }
            if self.pat_ph.tick >= len_t {
                self.pat_ph.tick = 0;
            }
            if mode != crate::clip::MODE_STATIC {
                let mut i = 0;
                while i < self.n_play {
                    if self.playing[i].1.is_infinite() {
                        out.off(self.playing[i].0);
                        self.n_play -= 1;
                        self.playing[i] = self.playing[self.n_play];
                    } else {
                        i += 1;
                    }
                }
            }
            let range = (p.range as usize).min(ARP_MAX_NOTES - 1);
            let lt = shape_len(p.range_shape, range + 1);
            let pass = (self.pat_ticks / len_t) as usize;
            let finished = self.pat_done || (p.repeats > 0 && pass >= p.repeats as usize * lt);
            let hold = mode == crate::clip::MODE_STATIC;
            let t = if hold { 0 } else { self.pat_ph.tick };
            let step = ((t / 2).max(0) as usize).min(PAT_STEPS - 1);
            let has_notes = !finished
                && (!hold || self.pat_ph.played_ticks == 0)
                && p.pat
                    .notes
                    .iter()
                    .any(|e| e.len > 0 && e.start as i32 == t && (e.start as i32) < len_t);
            if !finished {
                if t % 2 == 0 && (!hold || self.pat_ph.played_ticks == 0) {
                    pattern_macros(p, step, out);
                }
                let lane_k = p
                    .pat
                    .lane_value(step, LANE_TARGET_CHANCE)
                    .map_or(1.0, |v| v.min(100) as f32 / 100.0);
                let chance = (p.chance * lane_k).clamp(0.0, 1.0);
                let play = !has_notes || chance >= 1.0 || rng.next_f32() < chance;
                if play || !p.chance_pre {
                    if self.cur_pass != Some(pass) {
                        self.cur_pass = Some(pass);
                        self.cur_trans = pick(p.range_shape, range + 1, pass % lt, &mut self.rs_trans, rng);
                    }
                    if has_notes && play {
                        self.fire_pattern(p, t, len_t, base, hold, out);
                    }
                    if hold {
                        self.pat_ph.played_ticks = 1;
                    } else {
                        if !self.pat_ph.advance(mode, &grid, rng) {
                            self.pat_done = true;
                        }
                        self.pat_ticks += 1;
                    }
                }
            }
            if has_notes {
                self.fresh = [0; 2];
            }
        }
        self.accum -= 1.0;
    }

    fn fire_pattern(&mut self, p: &ArpParams, t: i32, len_t: i32, tick_samples: f32, hold: bool, out: &mut ArpOut) {
        let n = self.len;
        let mut held = self.held;
        held[..n].sort_unstable_by_key(|h| h.0);
        let range = (p.range as usize).min(ARP_MAX_NOTES - 1);
        let (t0, t1) = if p.range_shape == SHAPE_CHORD {
            (0, range + 1)
        } else {
            (self.cur_trans, self.cur_trans + 1)
        };
        let step = ((t / 2).max(0) as usize).min(PAT_STEPS - 1);
        let auto = p.pat.auto[step];
        let gate_k = p
            .pat
            .lane_value(step, LANE_TARGET_GATE)
            .map_or(1.0, |v| v as f32 / 100.0);
        let lane_semis = p
            .pat
            .lane_value(step, LANE_TARGET_PITCH)
            .map_or(0, |v| v.clamp(76, 124) as i32 - 100);
        let any_fresh = self.fresh != [0, 0];
        let vel_k = (1.0 - p.vel_decay.clamp(0.0, 1.0)).powi(self.vel_step as i32);
        let mut batch = [(0u8, 0.0_f32, 0.0_f32); ARP_POLY];
        let mut nb = 0;
        for &ev in &p.pat.notes {
            if ev.len == 0 || ev.start as i32 != t || ev.start as i32 >= len_t {
                continue;
            }
            let k = ev.row as i32 - 1;
            let chord = p.pat.step_mode == STEP_MODE_CHORD || p.pat.step_mode == STEP_MODE_CHORD_NEW;
            if p.pat.step_mode == STEP_MODE_CHORD_NEW && !any_fresh {
                continue;
            }
            let voices = if chord { n } else { 1 };
            for j in 0..voices {
                let Some((idx, semis)) = p.pat.resolve(k + j as i32, n) else {
                    continue;
                };
                let (base_note, vel_in) = held[idx.min(n - 1)];
                if p.pat.step_mode == STEP_MODE_NEW && !self.is_fresh(base_note) {
                    continue;
                }
                let mut vel = if p.vel_on {
                    (p.vel_target + (vel_in - p.vel_target) * vel_k).clamp(0.02, 1.0)
                } else {
                    vel_in
                };
                if ev.accent {
                    vel += (1.0 - vel) * p.pat.accent.clamp(0.0, 1.0);
                }
                vel = (vel * auto.vel as f32 / 100.0).clamp(0.02, 1.0);
                let gate = if hold {
                    f32::INFINITY
                } else {
                    (ev.len as f32 * tick_samples * p.gate.clamp(0.01, 2.0) * gate_k).max(1.0)
                };
                for ti in t0..t1 {
                    let note = (base_note as i32 + semis + lane_semis + ti as i32 * p.shift as i32).clamp(0, 127) as u8;
                    if nb < ARP_POLY && !batch[..nb].iter().any(|b| b.0 == note) {
                        batch[nb] = (note, vel, gate);
                        nb += 1;
                    }
                }
            }
        }
        if nb == 0 {
            return;
        }
        self.vel_step = self.vel_step.saturating_add(1);
        batch[..nb].sort_unstable_by_key(|b| b.0);
        let spread = auto.strum.unsigned_abs() as f32 / STRUM_MAX as f32 * tick_samples * 0.5;
        for (rank, &(note, vel, gate)) in batch[..nb].iter().enumerate() {
            let order = if auto.strum < 0 { nb - 1 - rank } else { rank };
            let delay = spread * order as f32;
            if delay < 1.0 {
                self.start_note(note, vel, gate, out);
            } else if self.n_pend < ARP_POLY {
                self.pend[self.n_pend] = (note, vel, gate, delay);
                self.n_pend += 1;
            }
        }
    }
}

/// Macro values the automation lanes hold on 16th `step`.
fn pattern_macros(p: &ArpParams, step: usize, out: &mut ArpOut) {
    for m in 0..crate::clip::LANE_MACROS {
        if let Some(v) = p.pat.lane_value(step, LANE_TARGET_MACRO + m as u8) {
            out.macro_mask |= 1u8 << m;
            out.macros[m] = v.min(100) as f32 / 100.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    #[test]
    fn lane_steps_pack_exactly() {
        let full = PatLaneStep { v: [Some(200); 3] };
        for s in [
            PatLaneStep::default(),
            PatLaneStep {
                v: [Some(0), None, Some(124)],
            },
            full,
        ] {
            assert_eq!(PatLaneStep::unpack(s.pack()), s);
        }
        assert_eq!(full.pack(), PAT_LANES_MAX);
        assert_eq!(PatLaneStep::unpack(-1.0), PatLaneStep::default());
        assert_eq!(PatLaneStep::unpack(PAT_LANES_MAX + 1.0), PatLaneStep::default());
    }

    fn run(arp: &mut Arp, p: &ArpParams, samples: usize) -> (Vec<(usize, u8, f32)>, Vec<(usize, u8)>) {
        let mut rng = Rng::new(7);
        let mut out = ArpOut::default();
        let (mut ons, mut offs) = (Vec::new(), Vec::new());
        for s in 0..samples {
            arp.tick(p, 120.0, SR, None, &mut rng, &mut out);
            for &n in &out.offs[..out.n_off] {
                offs.push((s, n));
            }
            for &(n, v) in &out.ons[..out.n_on] {
                ons.push((s, n, v));
            }
        }
        (ons, offs)
    }

    fn notes(arp: &mut Arp, p: &ArpParams, count: usize) -> Vec<u8> {
        let step = (60.0 / 120.0 * p.step_beats() * SR) as usize;
        run(arp, p, step * count - 10).0.iter().map(|e| e.1).collect()
    }

    fn held(p: &ArpParams, keys: &[u8]) -> Arp {
        let mut arp = Arp::default();
        for &k in keys {
            arp.key_down(k, 1.0, p);
        }
        arp
    }

    fn shape(s: u8) -> ArpParams {
        ArpParams {
            enabled: true,
            shape: s,
            launch_quant: 0,
            ..Default::default()
        }
    }

    #[test]
    fn shapes_order_three_held_notes() {
        let keys = [52, 48, 55];
        let cases: [(u8, &[u8]); 12] = [
            (SHAPE_UP, &[48, 52, 55, 48]),
            (SHAPE_DOWN, &[55, 52, 48, 55]),
            (SHAPE_UP_DOWN, &[48, 52, 55, 52, 48, 52]),
            (SHAPE_DOWN_UP, &[55, 52, 48, 52, 55]),
            (SHAPE_UP_PLUS_DOWN, &[48, 52, 55, 55, 52, 48, 48]),
            (SHAPE_DOWN_PLUS_UP, &[55, 52, 48, 48, 52, 55, 55]),
            (SHAPE_THUMB_UP, &[48, 52, 48, 55, 48, 52]),
            (SHAPE_PINKY_UP, &[48, 55, 52, 55, 48]),
            (SHAPE_CONVERGE, &[48, 55, 52, 48]),
            (SHAPE_DIVERGE, &[52, 55, 48, 52]),
            (SHAPE_CON_DIVERGE, &[48, 55, 52, 55, 48]),
            (SHAPE_AS_PLAYED, &[52, 48, 55, 52]),
        ];
        for (s, want) in cases {
            let p = shape(s);
            let got = notes(&mut held(&p, &keys), &p, want.len());
            assert_eq!(got, want, "shape {s}");
        }
    }

    #[test]
    fn four_note_thumb_and_pinky_up_down() {
        let keys = [40, 43, 47, 52];
        let p = shape(SHAPE_THUMB_UD);
        assert_eq!(notes(&mut held(&p, &keys), &p, 9), [40, 43, 40, 47, 40, 52, 40, 47, 40]);
        let p = shape(SHAPE_PINKY_UD);
        assert_eq!(notes(&mut held(&p, &keys), &p, 9), [40, 52, 43, 52, 47, 52, 43, 52, 40]);
    }

    #[test]
    fn transpose_range_walks_octaves() {
        let mut p = shape(SHAPE_UP);
        p.shift = 12;
        p.range = 2;
        let keys = [36, 43];
        assert_eq!(notes(&mut held(&p, &keys), &p, 7), [36, 43, 48, 55, 60, 67, 36]);
        p.range_shape = SHAPE_DOWN;
        assert_eq!(notes(&mut held(&p, &keys), &p, 7), [60, 67, 48, 55, 36, 43, 60]);
        p.range_shape = SHAPE_UP_DOWN;
        assert_eq!(notes(&mut held(&p, &keys), &p, 9), [36, 43, 48, 55, 60, 67, 48, 55, 36]);
        p.range_shape = SHAPE_UP;
        p.shape = SHAPE_DOWN;
        p.shift = -5;
        p.range = 1;
        assert_eq!(notes(&mut held(&p, &keys), &p, 5), [43, 36, 38, 31, 43]);
    }

    #[test]
    fn chord_shapes_play_notes_together() {
        let p = shape(SHAPE_CHORD);
        let (ons, _) = run(&mut held(&p, &[48, 52, 55]), &p, 100);
        assert_eq!(
            ons.iter().map(|e| (e.0, e.1)).collect::<Vec<_>>(),
            [(0, 48), (0, 52), (0, 55)]
        );
        let mut p = shape(SHAPE_UP);
        p.shift = 7;
        p.range = 1;
        p.range_shape = SHAPE_CHORD;
        let (ons, _) = run(&mut held(&p, &[48, 52]), &p, 6100);
        assert_eq!(
            ons.iter().map(|e| (e.0, e.1)).collect::<Vec<_>>(),
            [(0, 48), (0, 55), (6000, 52), (6000, 59)]
        );
    }

    #[test]
    fn rate_sync_triplet_dotted_and_hz() {
        let mut p = shape(SHAPE_UP);
        let times = |p: &ArpParams| -> Vec<usize> {
            run(&mut held(p, &[48]), p, 48_000)
                .0
                .iter()
                .map(|e| e.0)
                .take(3)
                .collect()
        };
        p.rate_idx = 3;
        assert_eq!(times(&p), [0, 12_000, 24_000]);
        p.trip = true;
        assert_eq!(times(&p), [0, 8_000, 16_000]);
        p.trip = false;
        p.dot = true;
        assert_eq!(times(&p), [0, 18_000, 36_000]);
        p.dot = false;
        p.rate_hz_mode = true;
        p.rate_hz = 10.0;
        assert_eq!(times(&p), [0, 4_800, 9_600]);
    }

    #[test]
    fn gate_sets_note_length() {
        let mut p = shape(SHAPE_UP);
        p.gate = 0.5;
        let (ons, offs) = run(&mut held(&p, &[48, 50]), &p, 13_000);
        assert_eq!(ons.iter().map(|e| e.0).collect::<Vec<_>>(), [0, 6000, 12_000]);
        assert_eq!(&offs[..2], [(3000, 48), (9000, 50)]);
        p.gate = 1.5;
        let (_, offs) = run(&mut held(&p, &[48, 50]), &p, 13_000);
        assert_eq!(offs[0], (9000, 48));
        p.gate = 1.0;
        let (ons, offs) = run(&mut held(&p, &[48, 50]), &p, 13_000);
        assert_eq!(offs.len(), 2);
        assert!(offs[0].0 <= ons[1].0 && ons[1].0 - offs[0].0 <= 1);
    }

    #[test]
    fn swing_delays_every_second_step() {
        let mut p = shape(SHAPE_UP);
        p.swing = 0.5;
        let (ons, _) = run(&mut held(&p, &[48]), &p, 25_000);
        assert_eq!(
            ons.iter().map(|e| e.0).collect::<Vec<_>>(),
            [0, 9000, 12_000, 21_000, 24_000]
        );
    }

    #[test]
    fn swing_division_sets_the_swung_pair() {
        let mut p = shape(SHAPE_UP);
        p.swing = 0.5;
        p.swing_div = 0.5;
        let (ons, _) = run(&mut held(&p, &[48]), &p, 25_000);
        assert_eq!(
            ons.iter().map(|e| e.0).collect::<Vec<_>>(),
            [0, 9000, 18_000, 21_000, 24_000],
            "1/8 swing on 1/16 steps"
        );
    }

    #[test]
    fn latch_keeps_notes_until_next_chord() {
        let mut p = shape(SHAPE_UP);
        p.latch = true;
        let mut arp = held(&p, &[48, 52]);
        arp.key_up(48, &p);
        arp.key_up(52, &p);
        assert_eq!(arp.held_len(), 2);
        assert_eq!(notes(&mut arp, &p, 3), [48, 52, 48]);
        arp.key_down(60, 1.0, &p);
        assert_eq!(arp.held_len(), 1);
        arp.key_down(64, 1.0, &p);
        assert_eq!(arp.held_len(), 2);
        p.latch = false;
        arp.key_up(60, &p);
        arp.key_up(64, &p);
        assert_eq!(arp.held_len(), 0);
        let (ons, _) = run(&mut arp, &p, 20_000);
        assert!(ons.is_empty());
    }

    #[test]
    fn offset_repeats_and_chance() {
        let mut p = shape(SHAPE_UP);
        p.offset = 1;
        assert_eq!(notes(&mut held(&p, &[48, 52, 55]), &p, 4), [52, 55, 48, 52]);
        p.offset = 0;
        p.repeats = 2;
        assert_eq!(notes(&mut held(&p, &[48, 52]), &p, 10), [48, 52, 48, 52]);
        p.repeats = 0;
        p.chance = 0.0;
        assert!(notes(&mut held(&p, &[48, 52]), &p, 10).is_empty());
        p.chance = 0.5;
        let n = notes(&mut held(&p, &[48, 52]), &p, 400).len();
        assert!((150..250).contains(&n), "{n}");
        p.chance_pre = true;
        let seq = notes(&mut held(&p, &[48, 52, 55]), &p, 200);
        assert!(seq.len() > 60 && seq.len() < 140);
        for (i, n) in seq.iter().enumerate() {
            assert_eq!(*n, [48, 52, 55][i % 3]);
        }
    }

    #[test]
    fn random_shapes_stay_in_set() {
        for s in [SHAPE_RANDOM, SHAPE_RND_NODUP, SHAPE_RND_DRIFT, SHAPE_RND_ONCE] {
            let p = shape(s);
            let seq = notes(&mut held(&p, &[48, 52, 55, 59]), &p, 64);
            assert_eq!(seq.len(), 64);
            assert!(seq.iter().all(|n| [48, 52, 55, 59].contains(n)));
            assert!(seq.iter().any(|&n| n != seq[0]), "shape {s}");
            if s == SHAPE_RND_NODUP || s == SHAPE_RND_DRIFT {
                assert!(seq.windows(2).all(|w| w[0] != w[1]));
            }
            if s == SHAPE_RND_ONCE {
                assert_eq!(&seq[..4], &seq[4..8]);
                let mut first = seq[..4].to_vec();
                first.sort_unstable();
                assert_eq!(first, [48, 52, 55, 59]);
            }
        }
    }

    #[test]
    fn retrigger_modes() {
        let mut p = shape(SHAPE_UP);
        p.retrig_first = false;
        p.retrig_note = true;
        let mut arp = held(&p, &[48, 52, 55]);
        assert_eq!(notes(&mut arp, &p, 2), [48, 52]);
        arp.key_down(60, 1.0, &p);
        let seq: Vec<u8> = run(&mut arp, &p, 12_000).0.iter().map(|e| e.1).collect();
        assert_eq!(seq[0], 48);

        let mut p = shape(SHAPE_UP);
        p.retrig_first = false;
        let mut arp = held(&p, &[48, 52, 55]);
        assert_eq!(notes(&mut arp, &p, 2), [48, 52]);
        for k in [48, 52, 55] {
            arp.key_up(k, &p);
        }
        run(&mut arp, &p, 100);
        for k in [48, 52, 55] {
            arp.key_down(k, 1.0, &p);
        }
        assert_eq!(notes(&mut arp, &p, 1), [55]);

        let mut p = shape(SHAPE_UP);
        p.retrig_rate_on = true;
        p.retrig_rate_idx = 3;
        assert_eq!(notes(&mut held(&p, &[48, 52, 55]), &p, 6), [48, 52, 48, 52, 48, 52]);
    }

    #[test]
    fn velocity_decays_towards_target() {
        let mut p = shape(SHAPE_UP);
        p.vel_on = true;
        p.vel_decay = 0.5;
        p.vel_target = 0.2;
        let (ons, _) = run(&mut held(&p, &[48]), &p, 20_000);
        let v: Vec<f32> = ons.iter().map(|e| e.2).collect();
        assert!(
            (v[0] - 1.0).abs() < 1e-4 && (v[1] - 0.6).abs() < 1e-4 && (v[2] - 0.4).abs() < 1e-4,
            "{v:?}"
        );
    }

    #[test]
    fn a_launch_plays_on_and_restarts_on_the_next_grid_line() {
        let mut p = shape(SHAPE_UP);
        p.launch_quant = 3;
        let mut arp = held(&p, &[48, 52, 55]);
        let mut rng = Rng::new(1);
        let mut out = ArpOut::default();
        let mut ons = Vec::new();
        let mut beats = 0.3_f64;
        for s in 0..30_000usize {
            if s == 100 {
                arp.launch();
            }
            arp.tick(&p, 120.0, SR, Some(beats), &mut rng, &mut out);
            for &(n, _) in &out.ons[..out.n_on] {
                ons.push((s, n));
            }
            beats += 2.0 / 48_000.0;
        }
        assert_eq!(ons[..3], [(0, 48), (6000, 52), (12_000, 55)], "the old pass plays on");
        let (at, note) = ons[3];
        assert_eq!(note, 48, "the launch restarts the shape");
        assert!((at as f32 - 0.7 * 24_000.0).abs() < 4.0, "on the beat: {at}");
        assert_eq!(ons[4], (at + 6000, 52));

        p.retrig_launch = false;
        let mut arp = held(&p, &[48, 52, 55]);
        let mut ons = Vec::new();
        let mut beats = 0.3_f64;
        for s in 0..30_000usize {
            if s == 100 {
                arp.launch();
            }
            arp.tick(&p, 120.0, SR, Some(beats), &mut rng, &mut out);
            for &(n, _) in &out.ons[..out.n_on] {
                ons.push((s, n));
            }
            beats += 2.0 / 48_000.0;
        }
        assert_eq!(ons[3], (18_000, 48), "RETRIGGER LAUNCH off: the launch changes nothing");

        p.retrig_launch = true;
        let mut arp = held(&p, &[48, 52]);
        arp.tick(&p, 120.0, SR, None, &mut rng, &mut out);
        for _ in 0..3000 {
            arp.tick(&p, 120.0, SR, None, &mut rng, &mut out);
        }
        arp.launch();
        arp.tick(&p, 120.0, SR, None, &mut rng, &mut out);
        assert_eq!(
            out.ons[..out.n_on],
            [(48, 1.0)],
            "without a clock the launch restarts at once"
        );
        let mut arp = held(&p, &[48]);
        arp.tick(&p, 120.0, SR, Some(0.3), &mut rng, &mut out);
        assert_eq!(out.n_on, 1, "held keys are not quantised");
    }

    #[test]
    fn a_rate_change_stretches_the_step_in_progress() {
        let mut p = shape(SHAPE_UP);
        let mut arp = held(&p, &[48, 52]);
        let mut rng = Rng::new(1);
        let mut out = ArpOut::default();
        let mut ons = Vec::new();
        for s in 0..9000usize {
            if s == 1500 {
                p.rate_idx = 6;
            }
            arp.tick(&p, 120.0, SR, None, &mut rng, &mut out);
            for &(n, _) in &out.ons[..out.n_on] {
                ons.push((s, n));
            }
        }
        assert_eq!(
            ons[..3],
            [(0, 48), (2625, 52), (4125, 48)],
            "a quarter of the step was left: 1125 samples"
        );
    }

    #[test]
    fn legacy_fields_map_to_reference_controls() {
        let mut p = ArpParams {
            mode: 1,
            rate_div: 2,
            octaves: 3,
            ..Default::default()
        };
        p.apply_legacy();
        assert_eq!(
            (p.shape, p.range_shape, p.shift, p.range),
            (SHAPE_DOWN, SHAPE_DOWN, 12, 2)
        );
        assert_eq!((p.rate_idx, p.trip), (3, true));
    }

    fn lane(text: &[(u8, u8, u8, i8, u8)]) -> ArpLane {
        let mut l = ArpLane {
            on: true,
            len: text.len() as u8,
            ..ArpLane::default()
        };
        for (k, &(kind, vel, gate, trans, rat)) in text.iter().enumerate() {
            l.steps[k] = ArpStep::new(kind, vel, gate, trans, rat);
        }
        l
    }

    const ON: (u8, u8, u8, i8, u8) = (STEP_ON, 15, 0, 0, 1);
    const TIE: (u8, u8, u8, i8, u8) = (STEP_TIE, 15, 0, 0, 1);
    const REST: (u8, u8, u8, i8, u8) = (STEP_REST, 15, 0, 0, 1);

    #[test]
    fn lane_step_packs_into_one_f32() {
        for st in [
            ArpStep::new(STEP_ON, 15, 0, 0, 1),
            ArpStep::new(STEP_TIE, 0, 15, -24, 4),
            ArpStep::new(STEP_REST, 7, 3, 24, 2),
            ArpStep::new(STEP_ON, 3, 8, -1, 3),
        ] {
            assert_eq!(ArpStep::unpack(st.pack()), st);
        }
        assert_eq!(ArpStep::new(STEP_ON, 15, 0, 0, 1).pack(), 0.0);
        assert_eq!(ArpStep::unpack(-3.0), ArpStep::new(STEP_ON, 15, 0, 0, 1));
    }

    #[test]
    fn lane_off_ignores_lane_data() {
        let mut p = shape(SHAPE_UP_DOWN);
        p.gate = 0.7;
        p.swing = 0.2;
        p.chance = 0.6;
        let a = run(&mut held(&p, &[48, 52, 55]), &p, 60_000);
        p.lane = lane(&[(STEP_REST, 2, 3, 5, 4), TIE, (STEP_ON, 1, 9, -7, 3)]);
        p.lane.on = false;
        let b = run(&mut held(&p, &[48, 52, 55]), &p, 60_000);
        assert_eq!(a, b);
    }

    #[test]
    fn lane_rest_skips_time_but_not_notes() {
        let mut p = shape(SHAPE_UP);
        p.lane = lane(&[ON, REST, ON, ON]);
        let (ons, _) = run(&mut held(&p, &[48, 52, 55]), &p, 6000 * 6 - 10);
        assert_eq!(
            ons.iter().map(|e| (e.0, e.1)).collect::<Vec<_>>(),
            [(0, 48), (12_000, 52), (18_000, 55), (24_000, 48)]
        );
    }

    #[test]
    fn lane_tie_holds_the_note_through_the_next_step() {
        let mut p = shape(SHAPE_UP);
        p.gate = 0.5;
        p.lane = lane(&[ON, TIE, TIE, ON]);
        let (ons, offs) = run(&mut held(&p, &[48, 52]), &p, 6000 * 4 + 5000);
        assert_eq!(
            ons.iter().map(|e| (e.0, e.1)).collect::<Vec<_>>(),
            [(0, 48), (18_000, 52), (24_000, 48)]
        );
        assert_eq!(offs, [(15_000, 48), (21_000, 52)]);
        p.lane = lane(&[REST, TIE, ON, ON]);
        let (ons, _) = run(&mut held(&p, &[48, 52]), &p, 6000 * 4 - 10);
        assert_eq!(ons.iter().map(|e| e.0).collect::<Vec<_>>(), [12_000, 18_000]);
    }

    #[test]
    fn lane_ratchet_splits_the_step_evenly() {
        let mut p = shape(SHAPE_UP);
        p.gate = 0.5;
        p.lane = lane(&[(STEP_ON, 15, 0, 0, 3), ON]);
        let (ons, offs) = run(&mut held(&p, &[48, 52]), &p, 12_000 - 10);
        assert_eq!(
            ons.iter().map(|e| (e.0, e.1)).collect::<Vec<_>>(),
            [(0, 48), (2000, 48), (4000, 48), (6000, 52)]
        );
        assert_eq!(offs, [(1000, 48), (3000, 48), (5000, 48), (9000, 52)]);
        p.lane = lane(&[(STEP_ON, 15, 0, 0, 4), TIE, ON]);
        let (ons, offs) = run(&mut held(&p, &[48, 52]), &p, 18_000 - 10);
        assert_eq!(
            ons.iter().map(|e| e.0).collect::<Vec<_>>(),
            [0, 1500, 3000, 4500, 12_000]
        );
        assert_eq!(
            offs.iter().map(|e| e.0).collect::<Vec<_>>(),
            [750, 2250, 3750, 9000, 15_000]
        );
    }

    #[test]
    fn lane_transpose_velocity_and_gate() {
        let mut p = shape(SHAPE_UP);
        p.lane = lane(&[(STEP_ON, 15, 2, 12, 1), (STEP_ON, 6, 12, -5, 1)]);
        let (ons, offs) = run(&mut held(&p, &[48, 52]), &p, 14_000);
        assert_eq!(ons.iter().map(|e| e.1).collect::<Vec<_>>(), [60, 47, 60]);
        assert!((ons[0].2 - 1.0).abs() < 1e-6 && (ons[1].2 - 7.0 / 16.0).abs() < 1e-6);
        assert_eq!(offs, [(1500, 60), (12_000, 47), (13_500, 60)]);
    }
}

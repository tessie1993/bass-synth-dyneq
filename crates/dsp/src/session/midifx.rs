//! MIDI effect devices and the per-track chain they form in front of the instrument: ARP, CHORD,
//! NOTE LENGTH, PITCH, RANDOM, SCALE and VELOCITY. Every note-on the chain sends to the
//! instrument is tracked so that its note-off always follows.

use super::{NoteEvent, Session, Sink, Track, PPQN};

pub const MAX_DEVICES: usize = 8;
pub const MAX_FIELDS: usize = 20;
pub const BUF_LEN: usize = 128;
const MAX_HELD: usize = 32;
const MAX_SOUNDING: usize = 32;

pub const ARP: u8 = 1;
pub const CHORD: u8 = 2;
pub const NOTE_LENGTH: u8 = 3;
pub const PITCH: u8 = 4;
pub const RANDOM: u8 = 5;
pub const SCALE: u8 = 6;
pub const VELOCITY: u8 = 7;
pub const STEP_SEQ: u8 = 8;
pub const STEP_ARP: u8 = 9;
pub const RHYTHM: u8 = 10;
pub const BOUNCY: u8 = 11;
pub const NUM_KINDS: u8 = 11;
/// Step data: lanes per device and steps per lane.
pub const MAX_LANES: usize = 12;
pub const MAX_STEPS: usize = 64;
const SCHED_LEN: usize = 128;
const MAX_BALLS: usize = 16;

/// Undo merge kind for field drags.
pub const UNDO_KIND_FIELD: u32 = 60;
/// Undo merge kind for step strokes on one lane.
pub const UNDO_KIND_STEP: u32 = 61;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FieldDef {
    pub min: f32,
    pub max: f32,
    pub def: f32,
    pub int: bool,
}

const fn fi(min: f32, max: f32, def: f32) -> FieldDef {
    FieldDef { min, max, def, int: true }
}

const fn fr(min: f32, max: f32, def: f32) -> FieldDef {
    FieldDef { min, max, def, int: false }
}

pub mod arp {
    pub const STYLE: usize = 0;
    pub const SYNC: usize = 1;
    pub const RATE: usize = 2;
    pub const TIME: usize = 3;
    pub const GATE: usize = 4;
    pub const STEPS: usize = 5;
    pub const DISTANCE: usize = 6;
    pub const REPEATS: usize = 7;
    pub const OFFSET: usize = 8;
    pub const GROOVE: usize = 9;
    pub const HOLD: usize = 10;
    pub const RETRIGGER: usize = 11;
    pub const RETRIG_BEATS: usize = 12;
    pub const VEL_DECAY_ON: usize = 13;
    pub const VEL_DECAY: usize = 14;
    pub const VEL_TARGET: usize = 15;
    pub const VEL_RETRIG: usize = 16;
    /// 0: DISTANCE in semitones, 1: in steps of the song scale.
    pub const DIST_MODE: usize = 17;

    pub const UP: i32 = 0;
    pub const DOWN: i32 = 1;
    pub const UP_DOWN: i32 = 2;
    pub const DOWN_UP: i32 = 3;
    pub const CONVERGE: i32 = 4;
    pub const DIVERGE: i32 = 5;
    pub const PINKY: i32 = 6;
    pub const THUMB: i32 = 7;
    pub const RANDOM: i32 = 8;
    pub const ORDER: i32 = 9;
    pub const CHORD: i32 = 10;
}

pub mod chord {
    pub const SHIFT: usize = 0;
    pub const VEL: usize = 6;
}

pub mod nl {
    pub const TRIGGER: usize = 0;
    pub const SYNC: usize = 1;
    pub const RATE: usize = 2;
    pub const TIME: usize = 3;
    pub const GATE: usize = 4;
    pub const RELEASE_VEL: usize = 5;
    pub const DECAY: usize = 6;
    pub const KEY_SCALE: usize = 7;
}

pub mod pitch {
    pub const TRANSPOSE: usize = 0;
    pub const LOWEST: usize = 1;
    pub const RANGE: usize = 2;
    pub const MODE: usize = 3;
}

pub mod rnd {
    pub const CHANCE: usize = 0;
    pub const CHOICES: usize = 1;
    pub const INTERVAL: usize = 2;
    pub const SIGN: usize = 3;
    pub const MODE: usize = 4;
}

pub mod scale {
    pub const ROOT: usize = 0;
    pub const TYPE: usize = 1;
    pub const TRANSPOSE: usize = 2;
    pub const FOLD: usize = 3;
    pub const LOWEST: usize = 4;
    pub const RANGE: usize = 5;
}

pub mod vel {
    pub const OPERATION: usize = 0;
    pub const MODE: usize = 1;
    pub const DRIVE: usize = 2;
    pub const COMPAND: usize = 3;
    pub const RANDOM: usize = 4;
    pub const OUT_HI: usize = 5;
    pub const OUT_LOW: usize = 6;
    pub const RANGE: usize = 7;
    pub const LOWEST: usize = 8;
}

pub const ARP_FIELDS: [FieldDef; 18] = [
    fi(0.0, 10.0, 0.0),
    fi(0.0, 1.0, 1.0),
    fi(0.0, 10.0, 7.0),
    fr(1.0, 2000.0, 125.0),
    fr(1.0, 200.0, 50.0),
    fi(0.0, 8.0, 0.0),
    fi(-24.0, 24.0, 12.0),
    fi(0.0, 16.0, 0.0),
    fi(0.0, 16.0, 0.0),
    fr(0.0, 100.0, 0.0),
    fi(0.0, 1.0, 0.0),
    fi(0.0, 2.0, 0.0),
    fi(1.0, 16.0, 4.0),
    fi(0.0, 1.0, 0.0),
    fr(0.0, 10000.0, 1000.0),
    fi(0.0, 127.0, 0.0),
    fi(0.0, 1.0, 1.0),
    fi(0.0, 1.0, 0.0),
];

pub const CHORD_FIELDS: [FieldDef; 12] = [
    fi(-36.0, 36.0, 0.0),
    fi(-36.0, 36.0, 0.0),
    fi(-36.0, 36.0, 0.0),
    fi(-36.0, 36.0, 0.0),
    fi(-36.0, 36.0, 0.0),
    fi(-36.0, 36.0, 0.0),
    fr(1.0, 200.0, 100.0),
    fr(1.0, 200.0, 100.0),
    fr(1.0, 200.0, 100.0),
    fr(1.0, 200.0, 100.0),
    fr(1.0, 200.0, 100.0),
    fr(1.0, 200.0, 100.0),
];

pub const NOTE_LENGTH_FIELDS: [FieldDef; 8] = [
    fi(0.0, 1.0, 0.0),
    fi(0.0, 1.0, 0.0),
    fi(0.0, 10.0, 3.0),
    fr(1.0, 10000.0, 250.0),
    fr(1.0, 1000.0, 100.0),
    fr(0.0, 100.0, 0.0),
    fr(0.0, 60000.0, 0.0),
    fr(-100.0, 100.0, 0.0),
];

pub const PITCH_FIELDS: [FieldDef; 4] = [fi(-48.0, 48.0, 0.0), fi(0.0, 127.0, 0.0), fi(0.0, 127.0, 127.0), fi(0.0, 2.0, 0.0)];

pub const RANDOM_FIELDS: [FieldDef; 5] = [fr(0.0, 100.0, 50.0), fi(1.0, 24.0, 1.0), fi(1.0, 24.0, 12.0), fi(0.0, 2.0, 0.0), fi(0.0, 1.0, 0.0)];

pub const SCALE_FIELDS: [FieldDef; 6] = [fi(0.0, 11.0, 0.0), fi(0.0, 15.0, 0.0), fi(-36.0, 36.0, 0.0), fi(0.0, 1.0, 0.0), fi(0.0, 127.0, 0.0), fi(0.0, 127.0, 127.0)];

pub const VELOCITY_FIELDS: [FieldDef; 9] = [
    fi(0.0, 2.0, 0.0),
    fi(0.0, 2.0, 0.0),
    fr(-64.0, 64.0, 0.0),
    fr(-64.0, 64.0, 0.0),
    fr(0.0, 64.0, 0.0),
    fi(1.0, 127.0, 127.0),
    fi(1.0, 127.0, 1.0),
    fi(0.0, 127.0, 127.0),
    fi(0.0, 127.0, 0.0),
];

pub mod seq {
    pub const RATE: usize = 0;
    pub const MODE: usize = 1;
    pub const ROOT: usize = 2;
    pub const SWING: usize = 3;
    /// Lane lengths, one field per lane (7).
    pub const LEN: usize = 4;
    /// Lane directions, one field per lane (7): 0 forward, 1 backward, 2 ping-pong, 3 random.
    pub const DIR: usize = 11;

    pub const L_PITCH: usize = 0;
    pub const L_VEL: usize = 1;
    pub const L_GATE: usize = 2;
    pub const L_CHANCE: usize = 3;
    pub const L_RATCHET: usize = 4;
    pub const L_SLIDE: usize = 5;
    pub const L_ON: usize = 6;
}

pub mod sarp {
    pub const RATE: usize = 0;
    pub const HOLD: usize = 1;
    pub const SWING: usize = 2;
    pub const LEN: usize = 3;
    pub const DIR: usize = 10;

    pub const L_NOTE: usize = 0;
    pub const L_OCT: usize = 1;
    pub const L_VEL: usize = 2;
    pub const L_GATE: usize = 3;
    pub const L_CHANCE: usize = 4;
    pub const L_RATCHET: usize = 5;
    pub const L_ON: usize = 6;
}

pub mod rhy {
    pub const RATE: usize = 0;
    pub const MODE: usize = 1;
    pub const SWING: usize = 2;
    pub const GATE: usize = 3;
    /// Voice pitches (4).
    pub const PITCH: usize = 4;
    /// Voice lengths in steps (4).
    pub const LEN: usize = 8;

    /// Lanes per voice: chance, velocity, slide (voice v uses lanes 3v..3v+2).
    pub const L_CHANCE: usize = 0;
    pub const L_VEL: usize = 1;
    pub const L_SLIDE: usize = 2;
}

pub mod bnc {
    pub const SYNC: usize = 0;
    pub const RATE: usize = 1;
    pub const TIME: usize = 2;
    pub const BOUNCE: usize = 3;
    pub const FRICTION: usize = 4;
    pub const MASS: usize = 5;
    pub const GRAVITY: usize = 6;
    pub const MAX_BOUNCES: usize = 7;
    pub const MIN_INTERVAL: usize = 8;
    pub const GATE: usize = 9;
    pub const PITCH_STEP: usize = 10;
    pub const PASS: usize = 11;
}

const LEN16: FieldDef = fi(1.0, 64.0, 16.0);
const LEN8: FieldDef = fi(1.0, 64.0, 8.0);
const DIRF: FieldDef = fi(0.0, 3.0, 0.0);

pub const STEP_SEQ_FIELDS: [FieldDef; 18] = [
    fi(0.0, 10.0, 7.0),
    fi(0.0, 2.0, 0.0),
    fi(0.0, 127.0, 60.0),
    fr(0.0, 100.0, 0.0),
    LEN16,
    LEN16,
    LEN16,
    LEN16,
    LEN16,
    LEN16,
    LEN16,
    DIRF,
    DIRF,
    DIRF,
    DIRF,
    DIRF,
    DIRF,
    DIRF,
];

pub const STEP_ARP_FIELDS: [FieldDef; 17] = [
    fi(0.0, 10.0, 7.0),
    fi(0.0, 1.0, 0.0),
    fr(0.0, 100.0, 0.0),
    LEN8,
    LEN8,
    LEN8,
    LEN8,
    LEN8,
    LEN8,
    LEN8,
    DIRF,
    DIRF,
    DIRF,
    DIRF,
    DIRF,
    DIRF,
    DIRF,
];

pub const RHYTHM_FIELDS: [FieldDef; 12] = [
    fi(0.0, 10.0, 7.0),
    fi(0.0, 1.0, 0.0),
    fr(0.0, 100.0, 0.0),
    fr(1.0, 100.0, 50.0),
    fi(0.0, 127.0, 36.0),
    fi(0.0, 127.0, 38.0),
    fi(0.0, 127.0, 42.0),
    fi(0.0, 127.0, 46.0),
    LEN16,
    LEN16,
    LEN16,
    LEN16,
];

pub const BOUNCY_FIELDS: [FieldDef; 12] = [
    fi(0.0, 1.0, 1.0),
    fi(0.0, 10.0, 3.0),
    fr(10.0, 4000.0, 500.0),
    fr(10.0, 99.0, 70.0),
    fr(0.0, 50.0, 0.0),
    fr(0.1, 10.0, 1.0),
    fr(0.1, 4.0, 1.0),
    fi(1.0, 64.0, 16.0),
    fr(5.0, 200.0, 20.0),
    fr(1.0, 100.0, 50.0),
    fi(-12.0, 12.0, 0.0),
    fi(0.0, 1.0, 1.0),
];

/// Range and default of a step lane. `ramp`: the default of step i is i modulo (max + 1);
/// `every` > 0: steps with i % every == phase default to `alt`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LaneDef {
    pub min: f32,
    pub max: f32,
    pub def: f32,
    pub int: bool,
    pub ramp: bool,
    pub every: u8,
    pub phase: u8,
    pub alt: f32,
}

const fn ln(min: f32, max: f32, def: f32, int: bool) -> LaneDef {
    LaneDef { min, max, def, int, ramp: false, every: 0, phase: 0, alt: 0.0 }
}

const fn pat(every: u8, phase: u8) -> LaneDef {
    LaneDef { min: 0.0, max: 100.0, def: 0.0, int: false, ramp: false, every, phase, alt: 100.0 }
}

const LVEL: LaneDef = ln(1.0, 127.0, 100.0, true);
const LSLIDE: LaneDef = ln(0.0, 1.0, 0.0, true);

pub const STEP_SEQ_LANES: [LaneDef; 7] = [ln(-24.0, 24.0, 0.0, true), LVEL, ln(1.0, 200.0, 50.0, false), ln(0.0, 100.0, 100.0, false), ln(1.0, 8.0, 1.0, true), LSLIDE, ln(0.0, 1.0, 1.0, true)];

pub const STEP_ARP_LANES: [LaneDef; 7] = [
    LaneDef { ramp: true, ..ln(0.0, 7.0, 0.0, true) },
    ln(-3.0, 3.0, 0.0, true),
    LVEL,
    ln(1.0, 200.0, 50.0, false),
    ln(0.0, 100.0, 100.0, false),
    ln(1.0, 8.0, 1.0, true),
    ln(0.0, 1.0, 1.0, true),
];

pub const RHYTHM_LANES: [LaneDef; 12] = [pat(4, 0), LVEL, LSLIDE, pat(8, 4), LVEL, LSLIDE, pat(2, 0), LVEL, LSLIDE, pat(0, 0), LVEL, LSLIDE];

/// Step lanes of a device kind (empty for devices without steps).
pub fn lanes(kind: u8) -> &'static [LaneDef] {
    match kind {
        STEP_SEQ => &STEP_SEQ_LANES,
        STEP_ARP => &STEP_ARP_LANES,
        RHYTHM => &RHYTHM_LANES,
        _ => &[],
    }
}

/// Default value of step `step` of `lane`.
pub fn lane_default(kind: u8, lane: usize, step: usize) -> f32 {
    let Some(d) = lanes(kind).get(lane) else { return 0.0 };
    if d.ramp {
        return (step % (d.max as usize + 1)) as f32;
    }
    if d.every > 0 && step % d.every as usize == d.phase as usize {
        return d.alt;
    }
    d.def
}

/// `v` clamped to the lane's range; None for a bad lane or value.
pub fn clamp_lane(kind: u8, lane: usize, v: f32) -> Option<f32> {
    let d = lanes(kind).get(lane)?;
    if !v.is_finite() {
        return None;
    }
    let v = v.clamp(d.min, d.max);
    Some(if d.int { v.round() } else { v })
}

/// Step of a lane of length `len` for song step `g`: 0 forward, 1 backward, 2 ping-pong, 3 random.
fn lane_idx(g: i64, len: usize, dir: i32, rng: &mut u32) -> usize {
    let l = len.clamp(1, MAX_STEPS) as i64;
    match dir {
        1 => (l - 1 - g.rem_euclid(l)) as usize,
        2 => {
            if l < 2 {
                0
            } else {
                let p = 2 * l - 2;
                let k = g.rem_euclid(p);
                (if k < l { k } else { p - k }) as usize
            }
        }
        3 => ((rand01(rng) * l as f32) as usize).min(l as usize - 1),
        _ => g.rem_euclid(l) as usize,
    }
}

/// Timed note pairs of the step devices and bouncing balls. Each pair carries an id so a
/// note-off only ends the note-on it belongs to.
#[derive(Clone, Copy)]
struct Sched {
    ev: [(u64, NoteEvent, u32); SCHED_LEN],
    n: usize,
    snd: u128,
    snd_id: [u32; 128],
    next_id: u32,
}

impl Sched {
    fn new() -> Self {
        Self { ev: [(0, NoteEvent { on: false, note: 0, vel: 0.0 }, 0); SCHED_LEN], n: 0, snd: 0, snd_id: [0; 128], next_id: 0 }
    }

    fn pair(&mut self, on_at: u64, off_at: u64, note: i32, vel: f32) {
        if !(0..128).contains(&note) || self.n + 2 > SCHED_LEN {
            return;
        }
        self.next_id = self.next_id.wrapping_add(1).max(1);
        let id = self.next_id;
        let nn = note as u8;
        self.ev[self.n] = (on_at, NoteEvent { on: true, note: nn, vel: vel.clamp(1.0 / 127.0, 1.0) }, id);
        self.ev[self.n + 1] = (off_at.max(on_at + 1), off(nn, 0.0), id);
        self.n += 2;
    }

    fn has_on(&self, id: u32) -> bool {
        self.ev[..self.n].iter().any(|x| x.1.on && x.2 == id)
    }

    fn pop_due(&mut self, now: u64, out: &mut Buf) {
        let mut i = 0;
        while i < self.n {
            let (t, e, id) = self.ev[i];
            if t <= now && !e.on && !self.has_on(id) {
                self.n -= 1;
                self.ev[i] = self.ev[self.n];
                let b = 1u128 << e.note;
                if self.snd & b != 0 && self.snd_id[e.note as usize] == id {
                    self.snd &= !b;
                    out.push(e);
                }
            } else {
                i += 1;
            }
        }
        let mut i = 0;
        while i < self.n {
            let (t, e, id) = self.ev[i];
            if t <= now && e.on {
                self.n -= 1;
                self.ev[i] = self.ev[self.n];
                let b = 1u128 << e.note;
                if self.snd & b != 0 {
                    out.push(off(e.note, 0.0));
                }
                self.snd |= b;
                self.snd_id[e.note as usize] = id;
                out.push(e);
            } else {
                i += 1;
            }
        }
    }

    /// Forgets queued note-ons; queued note-offs still end what sounds.
    fn drop_ons(&mut self) {
        let mut k = 0;
        for i in 0..self.n {
            if !self.ev[i].1.on {
                self.ev[k] = self.ev[i];
                k += 1;
            }
        }
        self.n = k;
    }
}

#[allow(clippy::too_many_arguments)]
fn sched_hit(s: &mut Sched, at: u64, note: i32, vel: f32, ratchet: u32, step_n: f64, gate: f64, slide: bool) {
    let r = ratchet.clamp(1, 8);
    let sub = step_n / r as f64;
    for k in 0..r {
        let on_at = at + (k as f64 * sub) as u64;
        let mut len = (sub * gate).max(1.0);
        if slide && k == r - 1 {
            len = len.max(sub * 1.5 + 2.0);
        }
        s.pair(on_at, on_at + len as u64, note, vel);
    }
}

/// Step clock: song grid while the transport plays, free running from the start otherwise.
#[derive(Clone, Copy)]
struct Clock {
    last_g: i64,
    free_g: i64,
    next_at: u64,
    running: bool,
    fresh: bool,
}

impl Clock {
    fn new() -> Self {
        Self { last_g: i64::MIN, free_g: 0, next_at: 0, running: false, fresh: false }
    }

    fn step(&mut self, c: &Ctx, now: u64, rb: f64, step_n: f64) -> Option<i64> {
        if c.playing {
            let g = (c.beat / rb).floor() as i64;
            if self.fresh || g != self.last_g {
                self.fresh = false;
                self.last_g = g;
                return Some(g);
            }
            return None;
        }
        if self.fresh {
            self.fresh = false;
            self.free_g = 0;
            self.next_at = now;
        }
        if now >= self.next_at {
            let g = self.free_g;
            self.free_g += 1;
            self.next_at = now + step_n.max(1.0) as u64;
            return Some(g);
        }
        None
    }
}

#[derive(Clone, Copy, Default)]
struct Ball {
    note: u8,
    vel: f32,
    next_at: u64,
    /// Samples from the coming hit to the one after it.
    interval: f64,
    k: u32,
}

impl Arp {
    /// A key goes down; true when the held set was empty (or a latched set is replaced).
    fn key_on(&mut self, n: u8, vel: f32, latch: bool) -> bool {
        let fresh = self.n == 0 || (latch && self.phys == 0);
        if latch && self.phys == 0 {
            self.n = 0;
        }
        self.phys |= 1u128 << n;
        if let Some(i) = self.notes[..self.n].iter().position(|x| x.0 == n) {
            self.notes[i].1 = vel;
        } else if self.n < MAX_HELD {
            self.order = self.order.wrapping_add(1);
            self.notes[self.n] = (n, vel, self.order);
            self.n += 1;
        }
        fresh
    }

    fn key_off(&mut self, n: u8, latch: bool) {
        self.phys &= !(1u128 << n);
        if !latch {
            self.unlatch();
        }
    }

    /// Keeps only the keys that are down.
    fn unlatch(&mut self) {
        let phys = self.phys;
        let mut k = 0;
        for j in 0..self.n {
            if phys & (1u128 << self.notes[j].0) != 0 {
                self.notes[k] = self.notes[j];
                k += 1;
            }
        }
        self.n = k;
    }

    /// The most recent held key.
    fn last_key(&self) -> Option<(u8, f32)> {
        self.notes[..self.n].iter().max_by_key(|x| x.2).map(|x| (x.0, x.1))
    }

    /// Held pitches, lowest first.
    fn sorted(&self, out: &mut [u8; MAX_HELD]) -> usize {
        for (o, x) in out.iter_mut().zip(&self.notes[..self.n]) {
            *o = x.0;
        }
        out[..self.n].sort_unstable();
        self.n
    }
}

/// Field table of a device kind (empty for an unknown kind).
pub fn fields(kind: u8) -> &'static [FieldDef] {
    match kind {
        ARP => &ARP_FIELDS,
        CHORD => &CHORD_FIELDS,
        NOTE_LENGTH => &NOTE_LENGTH_FIELDS,
        PITCH => &PITCH_FIELDS,
        RANDOM => &RANDOM_FIELDS,
        SCALE => &SCALE_FIELDS,
        VELOCITY => &VELOCITY_FIELDS,
        STEP_SEQ => &STEP_SEQ_FIELDS,
        STEP_ARP => &STEP_ARP_FIELDS,
        RHYTHM => &RHYTHM_FIELDS,
        BOUNCY => &BOUNCY_FIELDS,
        _ => &[],
    }
}

/// `v` clamped to the field's range (integer fields rounded); None for a bad field or value.
pub fn clamp_field(kind: u8, field: usize, v: f32) -> Option<f32> {
    let d = fields(kind).get(field)?;
    if !v.is_finite() {
        return None;
    }
    let v = v.clamp(d.min, d.max);
    Some(if d.int { v.round() } else { v })
}

/// Synced note values in beats: 1/1, 1/2, 1/2T, 1/4, 1/4T, 1/8, 1/8T, 1/16, 1/16T, 1/32, 1/32T.
pub const RATES: [f64; 11] = [4.0, 2.0, 4.0 / 3.0, 1.0, 2.0 / 3.0, 0.5, 1.0 / 3.0, 0.25, 1.0 / 6.0, 0.125, 1.0 / 12.0];

fn rate_beats(v: f32) -> f64 {
    RATES[(v.max(0.0) as usize).min(RATES.len() - 1)]
}

const fn mask(d: &[u8]) -> u16 {
    let mut m = 0u16;
    let mut i = 0;
    while i < d.len() {
        m |= 1u16 << d[i];
        i += 1;
    }
    m
}

/// Scale types as 12-bit masks (bit 0 = root): major, minor, dorian, phrygian, lydian,
/// mixolydian, locrian, harmonic minor, melodic minor, major pentatonic, minor pentatonic, blues,
/// whole tone, chromatic, diminished, phrygian dominant.
pub const SCALES: [u16; 16] = [
    mask(&[0, 2, 4, 5, 7, 9, 11]),
    mask(&[0, 2, 3, 5, 7, 8, 10]),
    mask(&[0, 2, 3, 5, 7, 9, 10]),
    mask(&[0, 1, 3, 5, 7, 8, 10]),
    mask(&[0, 2, 4, 6, 7, 9, 11]),
    mask(&[0, 2, 4, 5, 7, 9, 10]),
    mask(&[0, 1, 3, 5, 6, 8, 10]),
    mask(&[0, 2, 3, 5, 7, 8, 11]),
    mask(&[0, 2, 3, 5, 7, 9, 11]),
    mask(&[0, 2, 4, 7, 9]),
    mask(&[0, 3, 5, 7, 10]),
    mask(&[0, 3, 5, 6, 7, 10]),
    mask(&[0, 2, 4, 6, 8, 10]),
    mask(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]),
    mask(&[0, 1, 3, 4, 6, 7, 9, 10]),
    mask(&[0, 1, 4, 5, 7, 8, 10]),
];

/// `note` snapped to the scale and moved by `steps` scale steps.
pub fn scale_shift(note: i32, steps: i32, root: i32, m: u16) -> i32 {
    if m & 0xFFF == 0 {
        return note + steps;
    }
    let ok = |x: i32| ((m >> (x - root).rem_euclid(12)) & 1) != 0;
    let mut x = snap_to_scale(note, root, m);
    let d = steps.signum();
    for _ in 0..steps.abs() {
        x += d;
        while !ok(x) {
            x += d;
        }
    }
    x
}

/// The scale note nearest to `note` (ties go down).
pub fn snap_to_scale(note: i32, root: i32, m: u16) -> i32 {
    if m & 0xFFF == 0 {
        return note;
    }
    let ok = |x: i32| ((m >> (x - root).rem_euclid(12)) & 1) != 0;
    for d in 0..=6 {
        if ok(note - d) {
            return note - d;
        }
        if ok(note + d) {
            return note + d;
        }
    }
    note
}

#[inline]
fn rand01(s: &mut u32) -> f32 {
    *s ^= *s << 13;
    *s ^= *s >> 17;
    *s ^= *s << 5;
    (*s >> 8) as f32 / 16_777_216.0
}

#[inline]
fn off(note: u8, vel: f32) -> NoteEvent {
    NoteEvent { on: false, note, vel }
}

/// Fixed-size event list passed between devices.
#[derive(Clone, Copy)]
pub struct Buf {
    ev: [NoteEvent; BUF_LEN],
    n: usize,
}

impl Default for Buf {
    fn default() -> Self {
        Self::new()
    }
}

impl Buf {
    pub fn new() -> Self {
        Self { ev: [NoteEvent { on: false, note: 0, vel: 0.0 }; BUF_LEN], n: 0 }
    }

    #[inline]
    pub fn push(&mut self, e: NoteEvent) {
        if self.n < BUF_LEN {
            self.ev[self.n] = e;
            self.n += 1;
        }
    }

    #[inline]
    pub fn as_slice(&self) -> &[NoteEvent] {
        &self.ev[..self.n]
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.n
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.n == 0
    }

    #[inline]
    pub fn clear(&mut self) {
        self.n = 0;
    }
}

/// Timing context of the current sample.
#[derive(Clone, Copy, Debug)]
pub struct Ctx {
    pub sr: f32,
    pub bpm: f64,
    pub playing: bool,
    /// Song position in beats.
    pub beat: f64,
    /// Song scale (root, 12-bit mask) when the song scale is on.
    pub scale: Option<(i32, u16)>,
}

impl Default for Ctx {
    fn default() -> Self {
        Self { sr: 48_000.0, bpm: 120.0, playing: false, beat: 0.0, scale: None }
    }
}

#[derive(Clone, Copy)]
struct Arp {
    /// Held notes: pitch, velocity, order of arrival.
    notes: [(u8, f32, u32); MAX_HELD],
    n: usize,
    /// Keys physically down.
    phys: u128,
    order: u32,
    step: u32,
    pass: u32,
    cycles: u32,
    fired: u32,
    running: bool,
    done: bool,
    fresh: bool,
    sounding: [(u8, u64); MAX_SOUNDING],
    n_snd: usize,
    next_at: u64,
    due: Option<u64>,
    last_grid: i64,
    last_rt: i64,
    rt_at: u64,
    vel_t0: u64,
}

impl Arp {
    fn new() -> Self {
        Self {
            notes: [(0, 0.0, 0); MAX_HELD],
            n: 0,
            phys: 0,
            order: 0,
            step: 0,
            pass: 0,
            cycles: 0,
            fired: 0,
            running: false,
            done: false,
            fresh: false,
            sounding: [(0, 0); MAX_SOUNDING],
            n_snd: 0,
            next_at: 0,
            due: None,
            last_grid: i64::MIN,
            last_rt: i64::MIN,
            rt_at: 0,
            vel_t0: 0,
        }
    }

    fn restart(&mut self) {
        self.step = 0;
        self.pass = 0;
        self.cycles = 0;
        self.done = false;
    }

    fn stop(&mut self, out: &mut Buf) {
        for i in 0..self.n_snd {
            out.push(off(self.sounding[i].0, 0.0));
        }
        self.n_snd = 0;
        self.running = false;
        self.fresh = false;
        self.done = false;
        self.due = None;
    }
}

#[derive(Clone)]
struct State {
    /// Per input note: the output notes it started.
    map: [u128; 128],
    rng: u32,
    alt: u32,
    due: [u64; 128],
    timers: u128,
    held_at: [u64; 128],
    held_vel: [f32; 128],
    held: u128,
    arp: Arp,
    sched: Sched,
    clk: Clock,
    balls: [Ball; MAX_BALLS],
    n_balls: usize,
    /// Step each lane played last (-1 idle).
    pos: [i16; MAX_LANES],
}

impl State {
    fn boxed() -> Box<Self> {
        Box::new(Self { map: [0; 128], rng: 0x1234_5678, alt: 0, due: [0; 128], timers: 0, held_at: [0; 128], held_vel: [0.0; 128], held: 0, arp: Arp::new(), sched: Sched::new(), clk: Clock::new(), balls: [Ball::default(); MAX_BALLS], n_balls: 0, pos: [-1; MAX_LANES] })
    }

    fn reset(&mut self) {
        self.map = [0; 128];
        self.alt = 0;
        self.timers = 0;
        self.held = 0;
        self.arp = Arp::new();
        self.sched = Sched::new();
        self.clk = Clock::new();
        self.n_balls = 0;
        self.pos = [-1; MAX_LANES];
    }

    fn map_on(&mut self, input: u8, note: i32, vel: f32, out: &mut Buf) {
        if !(0..128).contains(&note) {
            return;
        }
        let bit = 1u128 << note;
        let m = &mut self.map[input as usize & 0x7F];
        if *m & bit != 0 {
            return;
        }
        *m |= bit;
        out.push(NoteEvent { on: true, note: note as u8, vel: vel.clamp(1.0 / 127.0, 1.0) });
    }

    fn map_off(&mut self, input: u8, vel: f32, out: &mut Buf) {
        let mut m = core::mem::take(&mut self.map[input as usize & 0x7F]);
        while m != 0 {
            let k = m.trailing_zeros() as u8;
            m &= m - 1;
            out.push(off(k, vel));
        }
    }

    fn sounding(&self) -> u128 {
        let mut m = self.map.iter().fold(0u128, |a, &b| a | b);
        for i in 0..self.arp.n_snd {
            m |= 1u128 << self.arp.sounding[i].0;
        }
        m | self.sched.snd
    }
}

/// One MIDI effect device: kind, on/off and field values.
pub struct Device {
    pub kind: u8,
    pub on: bool,
    pub p: [f32; MAX_FIELDS],
    /// Per-lane step values of the step devices.
    pub steps: Option<Box<[[f32; MAX_STEPS]; MAX_LANES]>>,
    st: Box<State>,
}

impl Clone for Device {
    fn clone(&self) -> Self {
        Self { kind: self.kind, on: self.on, p: self.p, steps: self.steps.clone(), st: State::boxed() }
    }
}

impl Device {
    pub fn new(kind: u8) -> Option<Self> {
        let f = fields(kind);
        if f.is_empty() {
            return None;
        }
        let mut p = [0.0; MAX_FIELDS];
        for (i, d) in f.iter().enumerate() {
            p[i] = d.def;
        }
        let steps = (!lanes(kind).is_empty()).then(|| {
            let mut s = Box::new([[0.0; MAX_STEPS]; MAX_LANES]);
            for (l, row) in s.iter_mut().enumerate().take(lanes(kind).len()) {
                for (i, v) in row.iter_mut().enumerate() {
                    *v = lane_default(kind, l, i);
                }
            }
            s
        });
        Some(Self { kind, on: true, p, steps, st: State::boxed() })
    }

    #[inline]
    fn gi(&self, i: usize) -> i32 {
        self.p[i] as i32
    }

    fn reset(&mut self) {
        self.st.reset();
    }

    /// Notes this device holds sounding.
    pub fn holding(&self) -> u32 {
        self.st.sounding().count_ones()
    }

    fn needs_tick(&self) -> bool {
        match self.kind {
            ARP => {
                let a = &self.st.arp;
                a.running || a.n_snd > 0 || a.fresh
            }
            NOTE_LENGTH => self.st.timers != 0,
            STEP_SEQ | STEP_ARP | RHYTHM => true,
            BOUNCY => self.st.n_balls > 0 || self.st.sched.n > 0,
            _ => false,
        }
    }

    fn process(&mut self, e: NoteEvent, c: &Ctx, now: u64, out: &mut Buf) {
        let n = e.note & 0x7F;
        match self.kind {
            ARP => self.arp_event(e, now, out),
            NOTE_LENGTH => self.nl_event(e, c, now, out),
            STEP_SEQ => {
                let mode = self.gi(seq::MODE);
                self.keys_event(e, mode == 2, mode == 1, out);
            }
            STEP_ARP => {
                let hold = self.gi(sarp::HOLD) == 1;
                self.keys_event(e, hold, false, out);
            }
            RHYTHM => {
                let pass = self.gi(rhy::MODE) == 0;
                self.keys_event(e, false, pass, out);
            }
            BOUNCY => self.bounce_event(e, c, now, out),
            _ => {
                if !e.on {
                    let v = if self.kind == VELOCITY && self.gi(vel::OPERATION) >= 1 { self.vel_map(e.vel, false).unwrap_or(e.vel) } else { e.vel };
                    self.st.map_off(n, v, out);
                    return;
                }
                self.st.map_off(n, 0.0, out);
                let x = n as i32;
                match self.kind {
                    CHORD => {
                        self.st.map_on(n, x, e.vel, out);
                        for k in 0..6 {
                            let s = self.gi(chord::SHIFT + k);
                            if s != 0 {
                                let v = e.vel * self.p[chord::VEL + k] / 100.0;
                                self.st.map_on(n, x + s, v, out);
                            }
                        }
                    }
                    PITCH => {
                        let lo = self.gi(pitch::LOWEST);
                        let hi = (lo + self.gi(pitch::RANGE)).min(127);
                        let mut y = x;
                        if x < lo || x > hi {
                            match self.gi(pitch::MODE) {
                                0 => return,
                                1 => y = fold_into(x, lo, hi),
                                _ => {
                                    self.st.map_on(n, x, e.vel, out);
                                    return;
                                }
                            }
                        }
                        let t = self.gi(pitch::TRANSPOSE);
                        self.st.map_on(n, y + t, e.vel, out);
                    }
                    RANDOM => {
                        let mut y = x;
                        let chance = self.p[rnd::CHANCE];
                        let choices = self.gi(rnd::CHOICES).max(1) as u32;
                        let interval = self.gi(rnd::INTERVAL);
                        let sign_mode = self.gi(rnd::SIGN);
                        let alt = self.gi(rnd::MODE) == 1;
                        let st = &mut *self.st;
                        if rand01(&mut st.rng) * 100.0 < chance {
                            let k = if alt {
                                st.alt = st.alt % choices + 1;
                                st.alt
                            } else {
                                1 + ((rand01(&mut st.rng) * choices as f32) as u32).min(choices - 1)
                            };
                            let sign = match sign_mode {
                                0 => 1,
                                1 => -1,
                                _ => {
                                    if rand01(&mut st.rng) < 0.5 {
                                        -1
                                    } else {
                                        1
                                    }
                                }
                            };
                            let z = x + sign * k as i32 * interval;
                            if (0..128).contains(&z) {
                                y = z;
                            }
                        }
                        st.map_on(n, y, e.vel, out);
                    }
                    SCALE => {
                        let lo = self.gi(scale::LOWEST);
                        let hi = (lo + self.gi(scale::RANGE)).min(127);
                        if x < lo || x > hi {
                            self.st.map_on(n, x, e.vel, out);
                            return;
                        }
                        let mut t = self.gi(scale::TRANSPOSE);
                        if self.gi(scale::FOLD) == 1 {
                            while t > 6 {
                                t -= 12;
                            }
                            while t < -6 {
                                t += 12;
                            }
                        }
                        let m = SCALES[(self.gi(scale::TYPE).max(0) as usize).min(SCALES.len() - 1)];
                        let mut y = snap_to_scale(x + t, self.gi(scale::ROOT), m);
                        while y > 127 {
                            y -= 12;
                        }
                        while y < 0 {
                            y += 12;
                        }
                        let y = snap_to_scale(y, self.gi(scale::ROOT), m).clamp(0, 127);
                        self.st.map_on(n, y, e.vel, out);
                    }
                    VELOCITY => {
                        if self.gi(vel::OPERATION) == 1 {
                            self.st.map_on(n, x, e.vel, out);
                            return;
                        }
                        if let Some(v) = self.vel_map(e.vel, true) {
                            self.st.map_on(n, x, v, out);
                        }
                    }
                    _ => self.st.map_on(n, x, e.vel, out),
                }
            }
        }
    }

    /// Velocity 0..1 through the VELOCITY device; None when the gate drops the note.
    fn vel_map(&mut self, v: f32, gate: bool) -> Option<f32> {
        let raw = v * 127.0;
        let lo = self.p[vel::LOWEST];
        let hi = (lo + self.p[vel::RANGE]).min(127.0);
        let mode = self.gi(vel::MODE);
        if mode == 2 {
            return Some(self.p[vel::OUT_HI] / 127.0);
        }
        if gate && mode == 1 && (raw < lo || raw > hi) {
            return None;
        }
        let mut t = if hi > lo { ((raw - lo) / (hi - lo)).clamp(0.0, 1.0) } else { 1.0 };
        let d = self.p[vel::DRIVE] / 64.0;
        if d != 0.0 {
            t = t.powf(2f32.powf(-2.0 * d));
        }
        let k = self.p[vel::COMPAND] / 64.0;
        if k != 0.0 {
            let u = t * 2.0 - 1.0;
            let u = if k > 0.0 { u * (1.0 - k) } else { u.signum() * u.abs().powf(1.0 / (1.0 - k)) };
            t = (u + 1.0) * 0.5;
        }
        let (ol, oh) = (self.p[vel::OUT_LOW], self.p[vel::OUT_HI]);
        let mut y = ol + t * (oh - ol);
        let r = self.p[vel::RANDOM];
        if r > 0.0 {
            y += (rand01(&mut self.st.rng) * 2.0 - 1.0) * r;
        }
        Some(y.clamp(1.0, 127.0) / 127.0)
    }

    fn nl_len(&self, c: &Ctx, pitch: u8) -> u64 {
        let secs = if self.gi(nl::SYNC) == 1 { rate_beats(self.p[nl::RATE]) * 60.0 / c.bpm.max(1.0) } else { self.p[nl::TIME] as f64 / 1000.0 };
        let ks = self.p[nl::KEY_SCALE] as f64 / 100.0;
        let f = 2f64.powf(-ks * (pitch as f64 - 60.0) / 12.0);
        ((secs * self.p[nl::GATE] as f64 / 100.0 * f * c.sr as f64).round() as u64).max(1)
    }

    fn nl_start(&mut self, n: u8, v: f32, c: &Ctx, now: u64, out: &mut Buf) {
        let len = self.nl_len(c, n);
        self.st.map_off(n, 0.0, out);
        self.st.map_on(n, n as i32, v, out);
        self.st.due[n as usize] = now + len;
        self.st.timers |= 1u128 << n;
    }

    fn nl_event(&mut self, e: NoteEvent, c: &Ctx, now: u64, out: &mut Buf) {
        let n = e.note & 0x7F;
        let bit = 1u128 << n;
        if self.gi(nl::TRIGGER) == 0 {
            if e.on {
                self.nl_start(n, e.vel, c, now, out);
            }
            return;
        }
        if e.on {
            self.st.held |= bit;
            self.st.held_at[n as usize] = now;
            self.st.held_vel[n as usize] = e.vel;
            return;
        }
        if self.st.held & bit == 0 {
            return;
        }
        self.st.held &= !bit;
        let rv = self.p[nl::RELEASE_VEL] / 100.0;
        let mut v = self.st.held_vel[n as usize] * (1.0 - rv) + e.vel * rv;
        let dms = self.p[nl::DECAY];
        if dms > 0.0 {
            let held_ms = now.saturating_sub(self.st.held_at[n as usize]) as f32 / c.sr.max(1.0) * 1000.0;
            v *= (-held_ms / dms).exp();
        }
        self.nl_start(n, v, c, now, out);
    }

    fn arp_event(&mut self, e: NoteEvent, now: u64, out: &mut Buf) {
        let n = e.note & 0x7F;
        let bit = 1u128 << n;
        let hold = self.gi(arp::HOLD) == 1;
        let retrig_note = self.gi(arp::RETRIGGER) == 1;
        let vel_retrig = self.gi(arp::VEL_RETRIG) == 1;
        let a = &mut self.st.arp;
        if e.on {
            if hold && a.phys == 0 {
                a.n = 0;
            }
            a.phys |= bit;
            if let Some(i) = a.notes[..a.n].iter().position(|x| x.0 == n) {
                a.notes[i].1 = e.vel;
            } else if a.n < MAX_HELD {
                a.order = a.order.wrapping_add(1);
                a.notes[a.n] = (n, e.vel, a.order);
                a.n += 1;
            }
            if !a.running || a.done {
                a.restart();
                a.running = true;
                a.fresh = true;
                a.fired = 0;
                a.vel_t0 = now;
            } else if retrig_note {
                a.restart();
                if vel_retrig {
                    a.vel_t0 = now;
                }
            }
        } else {
            a.phys &= !bit;
            if !hold {
                if let Some(i) = a.notes[..a.n].iter().position(|x| x.0 == n) {
                    for j in i..a.n - 1 {
                        a.notes[j] = a.notes[j + 1];
                    }
                    a.n -= 1;
                }
                if a.n == 0 {
                    a.stop(out);
                }
            }
        }
    }

    fn arp_tick(&mut self, c: &Ctx, now: u64, out: &mut Buf) {
        let sync = self.gi(arp::SYNC) == 1;
        let rb = rate_beats(self.p[arp::RATE]);
        let step_s = if sync { rb * 60.0 / c.bpm.max(1.0) } else { self.p[arp::TIME] as f64 / 1000.0 };
        let step_n = (step_s * c.sr as f64).max(1.0);
        let groove = (self.p[arp::GROOVE] / 100.0) as f64;
        let hold = self.gi(arp::HOLD) == 1;
        let retrig = self.gi(arp::RETRIGGER);
        let rt_beats = self.p[arp::RETRIG_BEATS].max(1.0) as f64;
        let vel_retrig = self.gi(arp::VEL_RETRIG) == 1;
        {
            let a = &mut self.st.arp;
            let mut i = 0;
            while i < a.n_snd {
                if now >= a.sounding[i].1 {
                    out.push(off(a.sounding[i].0, 0.0));
                    a.sounding[i] = a.sounding[a.n_snd - 1];
                    a.n_snd -= 1;
                } else {
                    i += 1;
                }
            }
            if !hold && a.n > 0 {
                let phys = a.phys;
                let mut k = 0;
                for j in 0..a.n {
                    if phys & (1u128 << a.notes[j].0) != 0 {
                        a.notes[k] = a.notes[j];
                        k += 1;
                    }
                }
                a.n = k;
            }
            if a.n == 0 {
                if a.running {
                    a.stop(out);
                }
                return;
            }
            if !a.running || a.done {
                return;
            }
            if retrig == 2 {
                if c.playing && sync {
                    let g = (c.beat / rt_beats).floor() as i64;
                    if g != a.last_rt {
                        if a.last_rt != i64::MIN {
                            a.restart();
                            if vel_retrig {
                                a.vel_t0 = now;
                            }
                        }
                        a.last_rt = g;
                    }
                } else if now >= a.rt_at {
                    if a.rt_at != 0 {
                        a.restart();
                        if vel_retrig {
                            a.vel_t0 = now;
                        }
                    }
                    a.rt_at = now + (rt_beats * 60.0 / c.bpm.max(1.0) * c.sr as f64).max(1.0) as u64;
                }
            }
        }
        let a = &mut self.st.arp;
        let grid = sync && c.playing;
        let mut fire = false;
        if a.fresh {
            a.fresh = false;
            fire = true;
            a.due = None;
            a.last_grid = if grid { (c.beat / rb).floor() as i64 } else { i64::MIN };
        } else if grid {
            let g = (c.beat / rb).floor() as i64;
            if g != a.last_grid {
                a.last_grid = g;
                if groove > 0.0 && g.rem_euclid(2) == 1 {
                    a.due = Some(now + (groove * 0.5 * step_n) as u64);
                } else {
                    fire = true;
                }
            }
            if let Some(d) = a.due {
                if now >= d {
                    a.due = None;
                    fire = true;
                }
            }
        } else if now >= a.next_at {
            fire = true;
        }
        if fire {
            let long = a.fired % 2 == 0;
            let k = if long { 1.0 + groove * 0.5 } else { 1.0 - groove * 0.5 };
            a.next_at = now + (step_n * k).max(1.0) as u64;
            a.fired = a.fired.wrapping_add(1);
            self.arp_fire(c, now, step_n, out);
        }
    }

    fn arp_fire(&mut self, c: &Ctx, now: u64, step_n: f64, out: &mut Buf) {
        let style = self.gi(arp::STYLE);
        let dist_mode = self.gi(arp::DIST_MODE);
        let steps = self.gi(arp::STEPS).max(0) as u32;
        let dist = self.gi(arp::DISTANCE);
        let repeats = self.gi(arp::REPEATS).max(0) as u32;
        let offset = self.gi(arp::OFFSET).max(0) as usize;
        let gate = self.p[arp::GATE] as f64 / 100.0;
        let decay = if self.gi(arp::VEL_DECAY_ON) == 1 { Some((self.p[arp::VEL_DECAY], self.p[arp::VEL_TARGET] / 127.0)) } else { None };
        let st = &mut *self.st;
        let a = &mut st.arp;
        let n = a.n;
        if n == 0 {
            return;
        }
        let mut idx = [0usize; MAX_HELD];
        for (i, x) in idx[..n].iter_mut().enumerate() {
            *x = i;
        }
        {
            let notes = &a.notes;
            if style == arp::ORDER {
                idx[..n].sort_unstable_by_key(|&i| notes[i].2);
            } else {
                idx[..n].sort_unstable_by_key(|&i| notes[i].0);
            }
        }
        let mut seq = [0usize; 2 * MAX_HELD];
        let mut len = 0;
        let mut push = |v: usize, seq: &mut [usize; 2 * MAX_HELD]| {
            if len < seq.len() {
                seq[len] = v;
                len += 1;
            }
        };
        match style {
            arp::DOWN => (0..n).rev().for_each(|i| push(i, &mut seq)),
            arp::UP_DOWN => {
                (0..n).for_each(|i| push(i, &mut seq));
                if n > 2 {
                    (1..n - 1).rev().for_each(|i| push(i, &mut seq));
                }
            }
            arp::DOWN_UP => {
                (0..n).rev().for_each(|i| push(i, &mut seq));
                if n > 2 {
                    (1..n - 1).for_each(|i| push(i, &mut seq));
                }
            }
            arp::CONVERGE | arp::DIVERGE => {
                let mut tmp = [0usize; MAX_HELD];
                let mut m = 0;
                let (mut lo, mut hi) = (0usize, n - 1);
                while lo <= hi {
                    tmp[m] = lo;
                    m += 1;
                    if lo != hi {
                        tmp[m] = hi;
                        m += 1;
                    }
                    if hi == 0 {
                        break;
                    }
                    lo += 1;
                    hi -= 1;
                }
                if style == arp::DIVERGE {
                    tmp[..m].reverse();
                }
                tmp[..m].iter().for_each(|&i| push(i, &mut seq));
            }
            arp::PINKY => {
                if n < 2 {
                    push(0, &mut seq);
                } else {
                    for i in 0..n - 1 {
                        push(i, &mut seq);
                        push(n - 1, &mut seq);
                    }
                }
            }
            arp::THUMB => {
                if n < 2 {
                    push(0, &mut seq);
                } else {
                    for i in 1..n {
                        push(0, &mut seq);
                        push(i, &mut seq);
                    }
                }
            }
            _ => (0..n).for_each(|i| push(i, &mut seq)),
        }
        if len == 0 {
            return;
        }
        if a.step as usize >= len {
            a.step = 0;
            a.pass += 1;
            if a.pass > steps {
                a.pass = 0;
                a.cycles += 1;
                if repeats > 0 && a.cycles >= repeats {
                    a.done = true;
                    return;
                }
            }
        }
        let tr = a.pass as i32 * dist;
        let degree_scale = if dist_mode == 1 { c.scale } else { None };
        let k = match decay {
            Some((ms, target)) => {
                let el = now.saturating_sub(a.vel_t0) as f32 / c.sr.max(1.0) * 1000.0;
                Some(((if ms > 0.0 { (el / ms).min(1.0) } else { 1.0 }), target))
            }
            None => None,
        };
        let off_at = now + (step_n * gate).max(1.0) as u64;
        let mut play = [0usize; MAX_HELD];
        let n_play;
        if style == arp::CHORD {
            for (i, &x) in idx[..n].iter().enumerate() {
                play[i] = x;
            }
            n_play = n;
        } else {
            let pos = if style == arp::RANDOM { ((rand01(&mut st.rng) * n as f32) as usize).min(n - 1) } else { seq[(a.step as usize + offset) % len] };
            play[0] = idx[pos];
            n_play = 1;
        }
        for &j in &play[..n_play] {
            let (p, v0, _) = a.notes[j];
            let pitch = match degree_scale {
                Some((root, m)) => scale_shift(p as i32, tr, root, m),
                None => p as i32 + tr,
            };
            if !(0..128).contains(&pitch) {
                continue;
            }
            let pitch = pitch as u8;
            let v = match k {
                Some((t, target)) => v0 + (target - v0) * t,
                None => v0,
            };
            if let Some(i) = a.sounding[..a.n_snd].iter().position(|s| s.0 == pitch) {
                out.push(off(pitch, 0.0));
                a.sounding[i] = a.sounding[a.n_snd - 1];
                a.n_snd -= 1;
            }
            if a.n_snd >= MAX_SOUNDING {
                continue;
            }
            a.sounding[a.n_snd] = (pitch, off_at);
            a.n_snd += 1;
            out.push(NoteEvent { on: true, note: pitch, vel: v.clamp(1.0 / 127.0, 1.0) });
        }
        a.step += 1;
    }

    fn tick(&mut self, c: &Ctx, now: u64, out: &mut Buf) {
        match self.kind {
            ARP => self.arp_tick(c, now, out),
            NOTE_LENGTH => {
                let mut m = self.st.timers;
                while m != 0 {
                    let k = m.trailing_zeros() as u8;
                    m &= m - 1;
                    if now >= self.st.due[k as usize] {
                        self.st.timers &= !(1u128 << k);
                        self.st.map_off(k, 0.0, out);
                    }
                }
            }
            STEP_SEQ | STEP_ARP | RHYTHM => self.step_tick(c, now, out),
            BOUNCY => self.bounce_tick(c, now, out),
            _ => {}
        }
    }
}

impl Device {
    /// Sets the step data from a saved list (missing or bad values take the lane default).
    fn load_steps(&mut self, v: &[f32]) {
        let kind = self.kind;
        let nl = lanes(kind).len();
        let Some(s) = self.steps.as_mut() else { return };
        for (l, row) in s.iter_mut().enumerate().take(nl) {
            for (i, x) in row.iter_mut().enumerate() {
                *x = v.get(l * MAX_STEPS + i).and_then(|&y| clamp_lane(kind, l, y)).unwrap_or_else(|| lane_default(kind, l, i));
            }
        }
    }

    pub fn step(&self, lane: usize, step: usize) -> Option<f32> {
        if lane >= lanes(self.kind).len() || step >= MAX_STEPS {
            return None;
        }
        self.steps.as_ref().map(|s| s[lane][step])
    }

    pub fn set_step(&mut self, lane: usize, step: usize, v: f32) -> bool {
        if step >= MAX_STEPS {
            return false;
        }
        let Some(v) = clamp_lane(self.kind, lane, v) else { return false };
        let Some(s) = self.steps.as_mut() else { return false };
        s[lane][step] = v;
        true
    }

    /// Step a lane played last (-1 while idle).
    pub fn step_pos(&self, lane: usize) -> i32 {
        self.st.pos.get(lane).map_or(-1, |&p| p as i32)
    }

    /// Keys for the step devices; `pass` also sends the input on unchanged.
    fn keys_event(&mut self, e: NoteEvent, latch: bool, pass: bool, out: &mut Buf) {
        let n = e.note & 0x7F;
        let st = &mut *self.st;
        if e.on {
            if st.arp.key_on(n, e.vel, latch) {
                st.clk.fresh = true;
            }
            if pass {
                st.map_off(n, 0.0, out);
                st.map_on(n, n as i32, e.vel, out);
            }
        } else {
            st.arp.key_off(n, latch);
            st.map_off(n, e.vel, out);
        }
    }

    fn step_tick(&mut self, c: &Ctx, now: u64, out: &mut Buf) {
        let kind = self.kind;
        let rb = rate_beats(self.p[0]);
        let step_n = (rb * 60.0 / c.bpm.max(1.0) * c.sr as f64).max(1.0);
        let (swing, latch, pass) = match kind {
            STEP_SEQ => (self.p[seq::SWING], self.gi(seq::MODE) == 2, self.gi(seq::MODE) == 1),
            STEP_ARP => (self.p[sarp::SWING], self.gi(sarp::HOLD) == 1, false),
            _ => (self.p[rhy::SWING], false, self.gi(rhy::MODE) == 0),
        };
        if !latch {
            self.st.arp.unlatch();
        }
        let running = if pass { c.playing } else { self.st.arp.n > 0 };
        if !running {
            let st = &mut *self.st;
            if st.clk.running {
                st.clk.running = false;
                st.clk.last_g = i64::MIN;
                st.sched.drop_ons();
                st.pos = [-1; MAX_LANES];
            }
        } else {
            if !self.st.clk.running {
                self.st.clk.running = true;
                self.st.clk.fresh = true;
            }
            if let Some(g) = self.st.clk.step(c, now, rb, step_n) {
                let delay = if g.rem_euclid(2) == 1 { (swing as f64 / 100.0 * 0.5 * step_n) as u64 } else { 0 };
                self.play_step(g, now + delay, step_n);
            }
        }
        self.st.sched.pop_due(now, out);
    }

    fn play_step(&mut self, g: i64, at: u64, step_n: f64) {
        let kind = self.kind;
        let p = self.p;
        let Some(steps) = self.steps.as_deref() else { return };
        let st = &mut *self.st;
        match kind {
            STEP_SEQ | STEP_ARP => {
                let (len0, dir0) = if kind == STEP_SEQ { (seq::LEN, seq::DIR) } else { (sarp::LEN, sarp::DIR) };
                let mut idx = [0usize; 7];
                for (l, x) in idx.iter_mut().enumerate() {
                    *x = lane_idx(g, p[len0 + l] as usize, p[dir0 + l] as i32, &mut st.rng);
                    st.pos[l] = *x as i16;
                }
                let v = |l: usize| steps[l][idx[l]];
                if kind == STEP_SEQ {
                    if v(seq::L_ON) < 0.5 || rand01(&mut st.rng) * 100.0 >= v(seq::L_CHANCE) {
                        return;
                    }
                    let base = if p[seq::MODE] as i32 == 1 {
                        p[seq::ROOT] as i32
                    } else {
                        match st.arp.last_key() {
                            Some(k) => k.0 as i32,
                            None => return,
                        }
                    };
                    let note = base + v(seq::L_PITCH) as i32;
                    sched_hit(&mut st.sched, at, note, v(seq::L_VEL) / 127.0, v(seq::L_RATCHET) as u32, step_n, v(seq::L_GATE) as f64 / 100.0, v(seq::L_SLIDE) >= 0.5);
                } else {
                    if v(sarp::L_ON) < 0.5 || rand01(&mut st.rng) * 100.0 >= v(sarp::L_CHANCE) {
                        return;
                    }
                    let mut keys = [0u8; MAX_HELD];
                    let n = st.arp.sorted(&mut keys);
                    if n == 0 {
                        return;
                    }
                    let note = keys[(v(sarp::L_NOTE).max(0.0) as usize) % n] as i32 + 12 * v(sarp::L_OCT) as i32;
                    sched_hit(&mut st.sched, at, note, v(sarp::L_VEL) / 127.0, v(sarp::L_RATCHET) as u32, step_n, v(sarp::L_GATE) as f64 / 100.0, false);
                }
            }
            _ => {
                let key = if p[rhy::MODE] as i32 == 1 { st.arp.last_key().map_or(0, |k| k.0 as i32 - 60) } else { 0 };
                for voice in 0..4 {
                    let len = (p[rhy::LEN + voice] as usize).clamp(1, MAX_STEPS);
                    let i = g.rem_euclid(len as i64) as usize;
                    for k in 0..3 {
                        st.pos[3 * voice + k] = i as i16;
                    }
                    let ch = steps[3 * voice + rhy::L_CHANCE][i];
                    if ch <= 0.0 || rand01(&mut st.rng) * 100.0 >= ch {
                        continue;
                    }
                    let note = p[rhy::PITCH + voice] as i32 + key;
                    let vel = steps[3 * voice + rhy::L_VEL][i] / 127.0;
                    let slide = steps[3 * voice + rhy::L_SLIDE][i] >= 0.5;
                    sched_hit(&mut st.sched, at, note, vel, 1, step_n, p[rhy::GATE] as f64 / 100.0, slide);
                }
            }
        }
    }

    /// Samples from a drop to its first hit.
    fn bounce_t0(&self, c: &Ctx) -> f64 {
        let secs = if self.gi(bnc::SYNC) == 1 { rate_beats(self.p[bnc::RATE]) * 60.0 / c.bpm.max(1.0) } else { self.p[bnc::TIME] as f64 / 1000.0 };
        (secs / (self.p[bnc::GRAVITY] as f64).max(0.01).sqrt() * c.sr as f64).max(1.0)
    }

    /// Share of speed a ball keeps per bounce.
    fn restitution(&self) -> f64 {
        (self.p[bnc::BOUNCE] as f64 / 100.0) * (1.0 - self.p[bnc::FRICTION] as f64 / 100.0)
    }

    fn bounce_event(&mut self, e: NoteEvent, c: &Ctx, now: u64, out: &mut Buf) {
        if !e.on {
            return;
        }
        let n = e.note & 0x7F;
        let t0 = self.bounce_t0(c);
        let r = self.restitution();
        let gate = self.p[bnc::GATE] as f64 / 100.0;
        let pass = self.gi(bnc::PASS) == 1;
        let st = &mut *self.st;
        if pass {
            st.sched.pair(now, now + (t0 * gate).max(1.0) as u64, n as i32, e.vel);
            st.sched.pop_due(now, out);
        }
        let b = Ball { note: n, vel: e.vel, next_at: now + t0 as u64, interval: 2.0 * r * t0, k: 0 };
        if st.n_balls < MAX_BALLS {
            st.balls[st.n_balls] = b;
            st.n_balls += 1;
        } else {
            st.balls.copy_within(1.., 0);
            st.balls[MAX_BALLS - 1] = b;
        }
    }

    fn bounce_tick(&mut self, c: &Ctx, now: u64, out: &mut Buf) {
        let r = self.restitution();
        let mass = self.p[bnc::MASS].max(0.1);
        let gate = self.p[bnc::GATE] as f64 / 100.0;
        let max_b = self.gi(bnc::MAX_BOUNCES).max(1) as u32;
        let min_n = self.p[bnc::MIN_INTERVAL] as f64 / 1000.0 * c.sr as f64;
        let ps = self.gi(bnc::PITCH_STEP);
        let st = &mut *self.st;
        let mut i = 0;
        while i < st.n_balls {
            let b = &mut st.balls[i];
            if now < b.next_at {
                i += 1;
                continue;
            }
            let v = b.vel * (r.powi(b.k as i32) as f32).powf(1.0 / mass);
            let note = b.note as i32 + b.k as i32 * ps;
            let len = (b.interval * gate).max(1.0);
            st.sched.pair(now, now + len as u64, note, v);
            b.k += 1;
            b.next_at = now + b.interval.max(1.0) as u64;
            b.interval *= r;
            let gone = b.k >= max_b || b.interval < min_n || b.interval < 1.0;
            if gone {
                st.n_balls -= 1;
                st.balls[i] = st.balls[st.n_balls];
            } else {
                i += 1;
            }
        }
        st.sched.pop_due(now, out);
    }
}

fn fold_into(x: i32, lo: i32, hi: i32) -> i32 {
    if hi - lo < 11 {
        return x.clamp(lo, hi);
    }
    let mut y = x;
    while y < lo {
        y += 12;
    }
    while y > hi {
        y -= 12;
    }
    y
}

/// Saved form of one device.
#[derive(Clone, Debug, PartialEq)]
pub struct DevDoc {
    pub kind: u8,
    pub on: bool,
    pub p: [f32; MAX_FIELDS],
    /// Step values, lane after lane, `MAX_STEPS` per lane (empty for devices without steps).
    pub steps: Vec<f32>,
}

/// A track's MIDI effect chain, in front of its instrument.
pub struct MidiFxChain {
    pub devs: Vec<Device>,
    /// Notes the chain holds on at the instrument, and those whose note-off is still to be sent.
    out_on: u128,
    pend_off: u128,
    ctx: Ctx,
    now: u64,
    /// Song scale for the devices that use it.
    scale: Option<(i32, u16)>,
}

impl Default for MidiFxChain {
    fn default() -> Self {
        Self::new()
    }
}

impl MidiFxChain {
    pub fn new() -> Self {
        Self { devs: Vec::with_capacity(MAX_DEVICES), out_on: 0, pend_off: 0, ctx: Ctx::default(), now: 0, scale: None }
    }

    /// Song scale (root, 12-bit mask) or None when it is off.
    pub fn set_scale(&mut self, s: Option<(i32, u16)>) {
        self.scale = s;
        self.ctx.scale = s;
    }

    pub fn scale(&self) -> Option<(i32, u16)> {
        self.scale
    }

    /// True when notes go straight to the instrument.
    #[inline]
    pub fn bypassed(&self) -> bool {
        self.devs.is_empty() && self.out_on == 0 && self.pend_off == 0
    }

    /// True when the chain wants a tick every sample.
    #[inline]
    pub fn active(&self) -> bool {
        !self.devs.is_empty() || self.pend_off != 0
    }

    /// True while the chain makes notes on its own (arp steps, timed note-offs, pending releases).
    pub fn busy(&self) -> bool {
        self.pend_off != 0 || self.devs.iter().any(|d| d.on && d.needs_tick())
    }

    /// Notes the chain holds on at the instrument.
    pub fn sounding(&self) -> u32 {
        self.out_on.count_ones()
    }

    pub fn len(&self) -> usize {
        self.devs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.devs.is_empty()
    }

    /// One input event through every enabled device; instrument events land in `out`.
    pub fn process(&mut self, e: NoteEvent, out: &mut Buf) {
        let mut b = Buf::new();
        b.push(NoteEvent { note: e.note & 0x7F, ..e });
        self.run_from(0, b, out);
    }

    fn run_from(&mut self, start: usize, mut a: Buf, out: &mut Buf) {
        let (c, now) = (self.ctx, self.now);
        let mut b = Buf::new();
        for d in self.devs.iter_mut().skip(start) {
            if !d.on {
                continue;
            }
            b.clear();
            for &e in a.as_slice() {
                d.process(e, &c, now, &mut b);
            }
            core::mem::swap(&mut a, &mut b);
        }
        self.finish(&a, out);
    }

    fn finish(&mut self, a: &Buf, out: &mut Buf) {
        for &e in a.as_slice() {
            let bit = 1u128 << (e.note & 0x7F);
            if e.on {
                if self.out_on & bit != 0 {
                    out.push(off(e.note, 0.0));
                }
                self.pend_off &= !bit;
                self.out_on |= bit;
                out.push(e);
            } else if self.out_on & bit != 0 {
                self.out_on &= !bit;
                out.push(e);
            }
        }
    }

    fn drain(&mut self, out: &mut Buf) {
        let mut m = core::mem::take(&mut self.pend_off);
        while m != 0 {
            let k = m.trailing_zeros() as u8;
            m &= m - 1;
            out.push(off(k, 0.0));
        }
    }

    /// One sample of time: pending releases, then arp steps and timed note-offs.
    pub fn tick(&mut self, ctx: Ctx, out: &mut Buf) {
        self.ctx = Ctx { scale: ctx.scale.or(self.scale), ..ctx };
        self.now += 1;
        self.drain(out);
        for i in 0..self.devs.len() {
            if !self.devs[i].on || !self.devs[i].needs_tick() {
                continue;
            }
            let mut g = Buf::new();
            let (c, now) = (self.ctx, self.now);
            self.devs[i].tick(&c, now, &mut g);
            if !g.is_empty() {
                self.run_from(i + 1, g, out);
            }
        }
    }

    /// Resets every device and queues a note-off for every note the chain holds on.
    pub fn flush(&mut self) {
        for d in &mut self.devs {
            d.reset();
        }
        self.pend_off |= self.out_on;
        self.out_on = 0;
    }

    /// `flush` with the note-offs sent now.
    pub fn flush_into(&mut self, out: &mut Buf) {
        self.flush();
        self.drain(out);
    }

    /// Resets every device and forgets sounding notes (the instrument was silenced).
    pub fn forget(&mut self) {
        for d in &mut self.devs {
            d.reset();
        }
        self.out_on = 0;
        self.pend_off = 0;
    }

    /// Removes every device; queued note-offs stay.
    pub fn clear(&mut self) {
        self.flush();
        self.devs.clear();
    }

    pub fn add(&mut self, kind: u8, at: Option<usize>) -> Option<usize> {
        let d = Device::new(kind)?;
        self.insert(d, at)
    }

    pub fn insert(&mut self, d: Device, at: Option<usize>) -> Option<usize> {
        if self.devs.len() >= MAX_DEVICES {
            return None;
        }
        self.flush();
        let i = at.filter(|&i| i < self.devs.len()).unwrap_or(self.devs.len());
        self.devs.insert(i, d);
        Some(i)
    }

    pub fn remove(&mut self, slot: usize) -> bool {
        if slot >= self.devs.len() {
            return false;
        }
        self.flush();
        self.devs.remove(slot);
        true
    }

    pub fn move_dev(&mut self, from: usize, to: usize) -> bool {
        let n = self.devs.len();
        if from >= n || to >= n {
            return false;
        }
        if from != to {
            self.flush();
            let d = self.devs.remove(from);
            self.devs.insert(to, d);
        }
        true
    }

    pub fn set_on(&mut self, slot: usize, on: bool) -> bool {
        let Some(d) = self.devs.get_mut(slot) else { return false };
        let changed = d.on != on;
        d.on = on;
        if changed {
            self.flush();
        }
        true
    }

    pub fn set(&mut self, slot: usize, field: usize, v: f32) -> bool {
        let Some(d) = self.devs.get_mut(slot) else { return false };
        let Some(v) = clamp_field(d.kind, field, v) else { return false };
        d.p[field] = v;
        true
    }

    pub fn get(&self, slot: usize, field: usize) -> Option<f32> {
        let d = self.devs.get(slot)?;
        if field >= fields(d.kind).len() {
            return None;
        }
        Some(d.p[field])
    }

    pub fn step(&self, slot: usize, lane: usize, step: usize) -> Option<f32> {
        self.devs.get(slot)?.step(lane, step)
    }

    pub fn set_step(&mut self, slot: usize, lane: usize, step: usize, v: f32) -> bool {
        self.devs.get_mut(slot).is_some_and(|d| d.set_step(lane, step, v))
    }

    pub fn step_pos(&self, slot: usize, lane: usize) -> i32 {
        self.devs.get(slot).map_or(-1, |d| d.step_pos(lane))
    }

    pub fn to_doc(&self) -> Vec<DevDoc> {
        self.devs
            .iter()
            .map(|d| DevDoc {
                kind: d.kind,
                on: d.on,
                p: d.p,
                steps: d.steps.as_ref().map_or_else(Vec::new, |s| s[..lanes(d.kind).len()].iter().flat_map(|r| r.iter().copied()).collect()),
            })
            .collect()
    }

    /// Sets the chain to `docs`. Field changes alone keep the running notes; any other change
    /// releases them.
    pub fn assign(&mut self, docs: &[DevDoc]) {
        let same_shape = docs.len() == self.devs.len() && docs.iter().zip(&self.devs).all(|(a, b)| a.kind == b.kind && a.on == b.on);
        if same_shape {
            for (d, doc) in self.devs.iter_mut().zip(docs) {
                d.p = doc.p;
                d.load_steps(&doc.steps);
            }
            return;
        }
        self.flush();
        self.devs.clear();
        for doc in docs.iter().take(MAX_DEVICES) {
            if let Some(mut d) = Device::new(doc.kind) {
                d.on = doc.on;
                let f = fields(doc.kind);
                for (i, fd) in f.iter().enumerate() {
                    d.p[i] = clamp_field(doc.kind, i, doc.p[i]).unwrap_or(fd.def);
                }
                d.load_steps(&doc.steps);
                self.devs.push(d);
            }
        }
    }

    /// Copies the devices of `other` (a duplicated track).
    pub fn copy_from(&mut self, other: &MidiFxChain) {
        self.assign(&other.to_doc());
    }
}

// ---- document section ----

pub const SECTION_TAG: &[u8; 4] = b"MFX2";
/// Earlier section without step data; still read.
pub const SECTION_TAG_V1: &[u8; 4] = b"MFX1";

/// Appends the MIDI effect chains of the used tracks: tag, body length, body.
pub fn write_section(dst: &mut Vec<u8>, tracks: &[Track]) {
    let mut body = Vec::new();
    let out = &mut body;
    let list: Vec<(usize, &MidiFxChain)> = tracks.iter().enumerate().filter(|(_, t)| t.used && !t.mfx.devs.is_empty()).map(|(i, t)| (i, &t.mfx)).collect();
    out.extend_from_slice(&(list.len() as u32).to_le_bytes());
    for (ti, c) in list {
        out.extend_from_slice(&(ti as u32).to_le_bytes());
        out.push(c.devs.len() as u8);
        for d in &c.devs {
            out.push(d.kind);
            out.push(d.on as u8);
            let nf = fields(d.kind).len();
            out.push(nf as u8);
            for v in &d.p[..nf] {
                out.extend_from_slice(&v.to_le_bytes());
            }
            let nl = lanes(d.kind).len();
            out.push(nl as u8);
            if let Some(st) = &d.steps {
                for row in &st[..nl] {
                    for v in row {
                        out.extend_from_slice(&v.to_le_bytes());
                    }
                }
            } else {
                for l in 0..nl {
                    for i in 0..MAX_STEPS {
                        out.extend_from_slice(&lane_default(d.kind, l, i).to_le_bytes());
                    }
                }
            }
        }
    }
    dst.extend_from_slice(SECTION_TAG);
    dst.extend_from_slice(&(body.len() as u32).to_le_bytes());
    dst.extend_from_slice(&body);
}

/// Reads the section at `*at`; leaves `*at` unchanged and returns None when it is not there.
pub fn read_section(b: &[u8], at: &mut usize) -> Option<Vec<(usize, Vec<DevDoc>)>> {
    let tag = b.get(*at..*at + 4)?;
    let v2 = tag == SECTION_TAG;
    if !v2 && tag != SECTION_TAG_V1 {
        return None;
    }
    fn u8_at(b: &[u8], i: &mut usize) -> Option<u8> {
        let v = *b.get(*i)?;
        *i += 1;
        Some(v)
    }
    fn u32_at(b: &[u8], i: &mut usize) -> Option<u32> {
        let s = b.get(*i..*i + 4)?;
        *i += 4;
        Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }
    let mut h = *at + 4;
    let len = u32_at(b, &mut h)? as usize;
    let end = h.checked_add(len)?;
    let b = b.get(..end)?;
    let mut i = h;
    let n = u32_at(b, &mut i)? as usize;
    if n > 256 {
        return None;
    }
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        let ti = u32_at(b, &mut i)? as usize;
        let nd = u8_at(b, &mut i)? as usize;
        if nd > MAX_DEVICES {
            return None;
        }
        let mut devs = Vec::with_capacity(nd);
        for _ in 0..nd {
            let kind = u8_at(b, &mut i)?;
            let on = u8_at(b, &mut i)? != 0;
            let nf = u8_at(b, &mut i)? as usize;
            let defs = fields(kind);
            let mut p = [0.0; MAX_FIELDS];
            for (k, d) in defs.iter().enumerate() {
                p[k] = d.def;
            }
            for k in 0..nf {
                let v = f32::from_bits(u32_at(b, &mut i)?);
                if k < defs.len() {
                    p[k] = clamp_field(kind, k, v).unwrap_or(defs[k].def);
                }
            }
            let mut steps = Vec::new();
            if v2 {
                let nl = u8_at(b, &mut i)? as usize;
                if nl > MAX_LANES {
                    return None;
                }
                steps.reserve(nl * MAX_STEPS);
                for _ in 0..nl * MAX_STEPS {
                    steps.push(f32::from_bits(u32_at(b, &mut i)?));
                }
            }
            if !defs.is_empty() {
                devs.push(DevDoc { kind, on, p, steps });
            }
        }
        out.push((ti, devs));
    }
    *at = end;
    Some(out)
}

/// Sets every track's chain from a document (tracks it does not list get an empty chain).
pub fn apply_docs(tracks: &mut [Track], docs: &[(usize, Vec<DevDoc>)]) {
    for (ti, t) in tracks.iter_mut().enumerate() {
        let want = docs.iter().find(|d| d.0 == ti).map_or(&[][..], |d| &d.1[..]);
        if !t.used || !t.is_midi() {
            if !t.mfx.devs.is_empty() {
                t.mfx.clear();
            }
            continue;
        }
        t.mfx.assign(want);
    }
}

// ---- session ----

impl Session {
    /// Sends an event to the track's instrument through its MIDI effect chain.
    pub(super) fn emit_fx(t: &mut Track, sink: &mut Sink, pool: &super::pool::SamplePool, e: NoteEvent) {
        if t.mfx.bypassed() {
            Self::emit_inst(t, sink, pool, e);
            return;
        }
        let mut out = Buf::new();
        t.mfx.process(e, &mut out);
        for &e in out.as_slice() {
            Self::emit_inst(t, sink, pool, e);
        }
    }

    /// Releases every note the track's chain holds, at once.
    pub(super) fn midifx_flush_now(t: &mut Track, sink: &mut Sink, pool: &super::pool::SamplePool) {
        if t.mfx.bypassed() {
            return;
        }
        let mut out = Buf::new();
        t.mfx.flush_into(&mut out);
        for &e in out.as_slice() {
            Self::emit_inst(t, sink, pool, e);
        }
    }

    /// One sample of every chain (start of the sample, before input and clips).
    pub(super) fn midifx_tick(&mut self) {
        let bpm = if self.bpm > 0.0 { self.bpm } else { 120.0 };
        let ctx = Ctx { sr: self.sr, bpm, playing: self.playing, beat: self.current_tick() / PPQN, scale: None };
        let Self { tracks, pool, events, n_events, .. } = self;
        for (ti, t) in tracks.iter_mut().enumerate() {
            if !t.used || !t.mfx.active() {
                continue;
            }
            let mut out = Buf::new();
            t.mfx.tick(ctx, &mut out);
            if out.is_empty() || t.frozen.is_some() {
                continue;
            }
            let mut sink = Sink { ev: events, n_ev: n_events, to_synth: ti == 0, bpm: bpm as f32 };
            for &e in out.as_slice() {
                Self::emit_inst(t, &mut sink, pool, e);
            }
        }
    }

    /// The song scale changed (or a song was loaded): every chain follows it. `mask` is 12-bit, bit 0 = root.
    pub fn midifx_set_song_scale(&mut self, on: bool, root: i32, mask: u16) {
        let s = (on && mask & 0xFFF != 0).then_some((root.rem_euclid(12), mask & 0xFFF));
        for t in &mut self.tracks {
            t.mfx.set_scale(s);
        }
    }

    /// True while any chain makes notes on its own.
    pub fn midifx_busy(&self) -> bool {
        self.tracks.iter().any(|t| t.used && t.mfx.busy())
    }

    fn mfx_ref(&self, track: usize) -> Option<&MidiFxChain> {
        self.tracks.get(track).filter(|t| t.used && t.is_midi()).map(|t| &t.mfx)
    }

    fn mfx_track(&mut self, track: usize) -> Option<&mut MidiFxChain> {
        self.tracks.get_mut(track).filter(|t| t.used && t.is_midi()).map(|t| &mut t.mfx)
    }

    /// Adds a device of `kind` at slot `at` (None or past the end: appended); returns its slot.
    pub fn midifx_add(&mut self, track: usize, kind: u8, at: Option<usize>) -> Option<usize> {
        let n = self.mfx_ref(track)?.len();
        if n >= MAX_DEVICES || fields(kind).is_empty() {
            return None;
        }
        self.checkpoint(0, 0);
        self.mfx_track(track)?.add(kind, at)
    }

    /// Copies device `slot` of `track` to `dst` at `at`; returns the new slot.
    pub fn midifx_copy(&mut self, track: usize, slot: usize, dst: usize, at: Option<usize>) -> Option<usize> {
        let d = self.mfx_ref(track)?.devs.get(slot)?.clone();
        if self.mfx_ref(dst)?.len() >= MAX_DEVICES {
            return None;
        }
        self.checkpoint(0, 0);
        self.mfx_track(dst)?.insert(d, at)
    }

    pub fn midifx_remove(&mut self, track: usize, slot: usize) -> bool {
        if self.mfx_ref(track).map_or(true, |c| slot >= c.len()) {
            return false;
        }
        self.checkpoint(0, 0);
        self.mfx_track(track).is_some_and(|c| c.remove(slot))
    }

    pub fn midifx_move(&mut self, track: usize, from: usize, to: usize) -> bool {
        let Some(n) = self.mfx_ref(track).map(|c| c.len()) else { return false };
        if from >= n || to >= n {
            return false;
        }
        if from != to {
            self.checkpoint(0, 0);
        }
        self.mfx_track(track).is_some_and(|c| c.move_dev(from, to))
    }

    pub fn midifx_clear(&mut self, track: usize) -> bool {
        if self.mfx_ref(track).map_or(true, |c| c.is_empty()) {
            return false;
        }
        self.checkpoint(0, 0);
        if let Some(c) = self.mfx_track(track) {
            c.clear();
        }
        true
    }

    pub fn midifx_set_on(&mut self, track: usize, slot: usize, on: bool) -> bool {
        let Some(cur) = self.mfx_ref(track).and_then(|c| c.devs.get(slot)).map(|d| d.on) else { return false };
        if cur != on {
            self.checkpoint(0, 0);
        }
        self.mfx_track(track).is_some_and(|c| c.set_on(slot, on))
    }

    /// Sets a field (clamped to its range); drags on one field merge into one undo step.
    pub fn midifx_set(&mut self, track: usize, slot: usize, field: usize, v: f32) -> bool {
        let Some(kind) = self.mfx_ref(track).and_then(|c| c.devs.get(slot)).map(|d| d.kind) else { return false };
        if clamp_field(kind, field, v).is_none() {
            return false;
        }
        self.checkpoint(UNDO_KIND_FIELD, (track as u32) << 16 | (slot as u32) << 8 | field as u32);
        self.mfx_track(track).is_some_and(|c| c.set(slot, field, v))
    }

    pub fn midifx_get(&self, track: usize, slot: usize, field: usize) -> Option<f32> {
        self.tracks.get(track).filter(|t| t.used)?.mfx.get(slot, field)
    }

    pub fn midifx_count(&self, track: usize) -> usize {
        self.tracks.get(track).filter(|t| t.used).map_or(0, |t| t.mfx.len())
    }

    /// Kind of device `slot` (0 when there is none).
    pub fn midifx_kind(&self, track: usize, slot: usize) -> u8 {
        self.tracks.get(track).filter(|t| t.used).and_then(|t| t.mfx.devs.get(slot)).map_or(0, |d| d.kind)
    }

    pub fn midifx_is_on(&self, track: usize, slot: usize) -> Option<bool> {
        self.tracks.get(track).filter(|t| t.used).and_then(|t| t.mfx.devs.get(slot)).map(|d| d.on)
    }

    /// Releases the notes of one chain (or of all with None) on the next sample and resets arps.
    pub fn midifx_panic(&mut self, track: Option<usize>) {
        for (i, t) in self.tracks.iter_mut().enumerate() {
            if track.map_or(true, |k| k == i) {
                t.mfx.flush();
            }
        }
    }

    /// Step value of a step device lane (None when there is no such device, lane or step).
    pub fn midifx_step_get(&self, track: usize, slot: usize, lane: usize, step: usize) -> Option<f32> {
        self.mfx_ref(track)?.step(slot, lane, step)
    }

    /// Sets one step (clamped to the lane range); strokes on one lane merge into one undo step.
    pub fn midifx_step_set(&mut self, track: usize, slot: usize, lane: usize, step: usize, v: f32) -> bool {
        let Some(kind) = self.mfx_ref(track).and_then(|c| c.devs.get(slot)).map(|d| d.kind) else { return false };
        if step >= MAX_STEPS || clamp_lane(kind, lane, v).is_none() {
            return false;
        }
        self.checkpoint(UNDO_KIND_STEP, (track as u32) << 16 | (slot as u32) << 8 | lane as u32);
        self.mfx_track(track).is_some_and(|c| c.set_step(slot, lane, step, v))
    }

    /// Copies the `MAX_STEPS` values of a lane into `out`; returns how many were written.
    pub fn midifx_steps_read(&self, track: usize, slot: usize, lane: usize, out: &mut [f32]) -> usize {
        let Some(d) = self.mfx_ref(track).and_then(|c| c.devs.get(slot)) else { return 0 };
        let mut n = 0;
        for (i, o) in out.iter_mut().enumerate().take(MAX_STEPS) {
            let Some(v) = d.step(lane, i) else { break };
            *o = v;
            n += 1;
        }
        n
    }

    /// Writes the first `v.len()` steps of a lane as one undo step; returns the steps written.
    pub fn midifx_steps_write(&mut self, track: usize, slot: usize, lane: usize, v: &[f32]) -> usize {
        let Some(kind) = self.mfx_ref(track).and_then(|c| c.devs.get(slot)).map(|d| d.kind) else { return 0 };
        if lane >= lanes(kind).len() || v.is_empty() {
            return 0;
        }
        self.checkpoint(0, 0);
        let Some(c) = self.mfx_track(track) else { return 0 };
        v.iter().take(MAX_STEPS).enumerate().filter(|&(i, &x)| c.set_step(slot, lane, i, x)).count()
    }

    /// Step a lane of a step device played last (-1 while idle).
    pub fn midifx_step_pos(&self, track: usize, slot: usize, lane: usize) -> i32 {
        self.mfx_ref(track).map_or(-1, |c| c.step_pos(slot, lane))
    }

    /// Writes kind, on and held-note count per device; returns the device count.
    pub fn midifx_list(&self, track: usize, out: &mut [f32]) -> usize {
        let Some(t) = self.tracks.get(track).filter(|t| t.used) else { return 0 };
        let mut n = 0;
        for d in &t.mfx.devs {
            let Some(o) = out.get_mut(n * 3..n * 3 + 3) else { break };
            o[0] = d.kind as f32;
            o[1] = d.on as u8 as f32;
            o[2] = d.holding() as f32;
            n += 1;
        }
        n
    }
}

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
pub const NUM_KINDS: u8 = 7;

/// Undo merge kind for field drags.
pub const UNDO_KIND_FIELD: u32 = 60;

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

pub const ARP_FIELDS: [FieldDef; 17] = [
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
}

impl Default for Ctx {
    fn default() -> Self {
        Self { sr: 48_000.0, bpm: 120.0, playing: false, beat: 0.0 }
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
}

impl State {
    fn boxed() -> Box<Self> {
        Box::new(Self { map: [0; 128], rng: 0x1234_5678, alt: 0, due: [0; 128], timers: 0, held_at: [0; 128], held_vel: [0.0; 128], held: 0, arp: Arp::new() })
    }

    fn reset(&mut self) {
        self.map = [0; 128];
        self.alt = 0;
        self.timers = 0;
        self.held = 0;
        self.arp = Arp::new();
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
        m
    }
}

/// One MIDI effect device: kind, on/off and field values.
pub struct Device {
    pub kind: u8,
    pub on: bool,
    pub p: [f32; MAX_FIELDS],
    st: Box<State>,
}

impl Clone for Device {
    fn clone(&self) -> Self {
        Self { kind: self.kind, on: self.on, p: self.p, st: State::boxed() }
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
        Some(Self { kind, on: true, p, st: State::boxed() })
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
            _ => false,
        }
    }

    fn process(&mut self, e: NoteEvent, c: &Ctx, now: u64, out: &mut Buf) {
        let n = e.note & 0x7F;
        match self.kind {
            ARP => self.arp_event(e, now, out),
            NOTE_LENGTH => self.nl_event(e, c, now, out),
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
            let pitch = p as i32 + tr;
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
            _ => {}
        }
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
}

/// A track's MIDI effect chain, in front of its instrument.
pub struct MidiFxChain {
    pub devs: Vec<Device>,
    /// Notes the chain holds on at the instrument, and those whose note-off is still to be sent.
    out_on: u128,
    pend_off: u128,
    ctx: Ctx,
    now: u64,
}

impl Default for MidiFxChain {
    fn default() -> Self {
        Self::new()
    }
}

impl MidiFxChain {
    pub fn new() -> Self {
        Self { devs: Vec::with_capacity(MAX_DEVICES), out_on: 0, pend_off: 0, ctx: Ctx::default(), now: 0 }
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
        self.ctx = ctx;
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

    pub fn to_doc(&self) -> Vec<DevDoc> {
        self.devs.iter().map(|d| DevDoc { kind: d.kind, on: d.on, p: d.p }).collect()
    }

    /// Sets the chain to `docs`. Field changes alone keep the running notes; any other change
    /// releases them.
    pub fn assign(&mut self, docs: &[DevDoc]) {
        let same_shape = docs.len() == self.devs.len() && docs.iter().zip(&self.devs).all(|(a, b)| a.kind == b.kind && a.on == b.on);
        if same_shape {
            for (d, doc) in self.devs.iter_mut().zip(docs) {
                d.p = doc.p;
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

pub const SECTION_TAG: &[u8; 4] = b"MFX1";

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
        }
    }
    dst.extend_from_slice(SECTION_TAG);
    dst.extend_from_slice(&(body.len() as u32).to_le_bytes());
    dst.extend_from_slice(&body);
}

/// Reads the section at `*at`; leaves `*at` unchanged and returns None when it is not there.
pub fn read_section(b: &[u8], at: &mut usize) -> Option<Vec<(usize, Vec<DevDoc>)>> {
    if b.get(*at..*at + 4)? != SECTION_TAG {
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
            if !defs.is_empty() {
                devs.push(DevDoc { kind, on, p });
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
        let ctx = Ctx { sr: self.sr, bpm, playing: self.playing, beat: self.current_tick() / PPQN };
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

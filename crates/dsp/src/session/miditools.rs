//! MIDI tools: note generators and transformations of a clip, computed into a preview list that
//! can be drawn before it is applied. Same parameters and seed always give the same notes.

use std::collections::{HashMap, HashSet};

use super::clips::{MidiClip, Note};
use super::midifx::{snap_to_scale, SCALES};
use super::{Session, EPS, PPQN};

pub const NUM_TOOLS: usize = 14;
pub const MAX_PARAMS: usize = 24;
pub const MAX_CURVE: usize = 64;
pub const MAX_STEPS: usize = 16;
pub const MAX_PREVIEW: usize = 32768;

pub const RHYTHM: usize = 0;
pub const SEED: usize = 1;
pub const SHAPE: usize = 2;
pub const STACKS: usize = 3;
pub const EUCLID: usize = 4;
pub const ARPEGGIATE: usize = 5;
pub const CONNECT: usize = 6;
pub const ORNAMENT: usize = 7;
pub const QUANTIZE: usize = 8;
pub const RECOMBINE: usize = 9;
pub const SPAN: usize = 10;
pub const STRUM: usize = 11;
pub const TIME_WARP: usize = 12;
pub const VEL_SHAPER: usize = 13;

pub const TOOL_NAMES: [&str; NUM_TOOLS] = [
    "RHYTHM", "SEED", "SHAPE", "STACKS", "EUCLIDEAN", "ARPEGGIATE", "CONNECT", "ORNAMENT", "QUANTIZE", "RECOMBINE", "SPAN", "STRUM", "TIME WARP", "VELOCITY SHAPER",
];

pub fn is_generator(tool: usize) -> bool {
    tool <= EUCLID
}

#[derive(Clone, Copy, Debug)]
pub struct Param {
    pub name: &'static str,
    pub min: f32,
    pub max: f32,
    pub def: f32,
    pub int: bool,
}

const fn pi(name: &'static str, min: f32, max: f32, def: f32) -> Param {
    Param { name, min, max, def, int: true }
}

const fn pf(name: &'static str, min: f32, max: f32, def: f32) -> Param {
    Param { name, min, max, def, int: false }
}

const RHYTHM_P: [Param; 10] = [
    pi("PITCH", 0.0, 127.0, 36.0),
    pi("STEPS", 1.0, 64.0, 16.0),
    pi("RATE", 0.0, 10.0, 7.0),
    pi("PATTERN", 0.0, 63.0, 0.0),
    pf("DENSITY", 0.0, 1.0, 0.5),
    pf("SPLIT", 0.0, 1.0, 0.0),
    pi("ACCENT EVERY", 0.0, 16.0, 4.0),
    pf("ACCENT VEL", 0.0, 1.0, 1.0),
    pf("VELOCITY", 0.0, 1.0, 0.7),
    pf("GATE", 0.05, 1.0, 0.5),
];

const SEED_P: [Param; 10] = [
    pi("LOW", 0.0, 127.0, 48.0),
    pi("HIGH", 0.0, 127.0, 72.0),
    pf("DENSITY", 0.0, 1.0, 0.5),
    pi("RATE", 0.0, 10.0, 7.0),
    pf("LENGTH VAR", 0.0, 1.0, 0.3),
    pi("VOICES", 1.0, 8.0, 1.0),
    pf("VEL LOW", 0.0, 1.0, 0.5),
    pf("VEL HIGH", 0.0, 1.0, 0.9),
    pi("USE SCALE", 0.0, 1.0, 1.0),
    pi("LENGTH", 1.0, 16.0, 1.0),
];

const SHAPE_P: [Param; 8] = [
    pi("LOW", 0.0, 127.0, 48.0),
    pi("HIGH", 0.0, 127.0, 72.0),
    pi("RATE", 0.0, 10.0, 7.0),
    pf("DENSITY", 0.0, 1.0, 1.0),
    pf("TIE", 0.0, 1.0, 0.0),
    pi("PRESET", 0.0, 5.0, 1.0),
    pf("VELOCITY", 0.0, 1.0, 0.8),
    pi("USE SCALE", 0.0, 1.0, 1.0),
];

const STACKS_P: [Param; 10] = [
    pi("ROOT PITCH", 24.0, 96.0, 48.0),
    pi("STEPS", 1.0, 16.0, 4.0),
    pi("RATE", 0.0, 10.0, 0.0),
    pi("CHORD", 0.0, 16.0, 0.0),
    pi("INVERSION", 0.0, 3.0, 0.0),
    pi("VOICING", 0.0, 3.0, 0.0),
    pf("VELOCITY", 0.0, 1.0, 0.75),
    pi("PROGRESSION", 0.0, 7.0, 1.0),
    pi("DIATONIC", 0.0, 1.0, 1.0),
    pi("SIZE", 3.0, 5.0, 3.0),
];

const EUCLID_P: [Param; 23] = [
    pi("RATE", 0.0, 10.0, 7.0),
    pf("VELOCITY", 0.0, 1.0, 0.8),
    pf("GATE", 0.05, 1.0, 0.5),
    pi("ON 1", 0.0, 1.0, 1.0),
    pi("STEPS 1", 1.0, 32.0, 16.0),
    pi("PULSES 1", 0.0, 32.0, 4.0),
    pi("ROTATION 1", 0.0, 31.0, 0.0),
    pi("PITCH 1", 0.0, 127.0, 36.0),
    pi("ON 2", 0.0, 1.0, 1.0),
    pi("STEPS 2", 1.0, 32.0, 16.0),
    pi("PULSES 2", 0.0, 32.0, 2.0),
    pi("ROTATION 2", 0.0, 31.0, 4.0),
    pi("PITCH 2", 0.0, 127.0, 38.0),
    pi("ON 3", 0.0, 1.0, 0.0),
    pi("STEPS 3", 1.0, 32.0, 16.0),
    pi("PULSES 3", 0.0, 32.0, 7.0),
    pi("ROTATION 3", 0.0, 31.0, 0.0),
    pi("PITCH 3", 0.0, 127.0, 42.0),
    pi("ON 4", 0.0, 1.0, 0.0),
    pi("STEPS 4", 1.0, 32.0, 16.0),
    pi("PULSES 4", 0.0, 32.0, 3.0),
    pi("ROTATION 4", 0.0, 31.0, 2.0),
    pi("PITCH 4", 0.0, 127.0, 46.0),
];

const ARP_P: [Param; 6] = [
    pi("STYLE", 0.0, 10.0, 0.0),
    pi("RATE", 0.0, 10.0, 7.0),
    pf("GATE", 0.05, 2.0, 0.5),
    pi("STEPS", 0.0, 8.0, 0.0),
    pi("DISTANCE", -24.0, 24.0, 12.0),
    pf("VEL DECAY", 0.0, 1.0, 0.0),
];

const CONNECT_P: [Param; 5] = [pi("RATE", 0.0, 10.0, 7.0), pf("DENSITY", 0.0, 1.0, 1.0), pi("SPREAD", 0.0, 12.0, 0.0), pf("TIE", 0.0, 1.0, 0.0), pi("USE SCALE", 0.0, 1.0, 1.0)];

const ORNAMENT_P: [Param; 6] = [
    pi("MODE", 0.0, 1.0, 0.0),
    pf("AMOUNT", 0.0, 1.0, 1.0),
    pi("POSITION", 10.0, 480.0, 60.0),
    pf("VELOCITY", 0.0, 1.0, 0.6),
    pi("INTERVAL", -3.0, 3.0, 1.0),
    pi("COUNT", 1.0, 4.0, 1.0),
];

const QUANTIZE_P: [Param; 5] = [pi("GRID", 0.0, 10.0, 7.0), pf("AMOUNT", 0.0, 1.0, 1.0), pi("STARTS", 0.0, 1.0, 1.0), pi("ENDS", 0.0, 1.0, 0.0), pf("SWING", 0.0, 1.0, 0.0)];

const RECOMBINE_P: [Param; 3] = [pi("DIMENSION", 0.0, 3.0, 0.0), pi("MODE", 0.0, 2.0, 0.0), pi("ROTATE", -16.0, 16.0, 1.0)];

const SPAN_P: [Param; 4] = [pi("MODE", 0.0, 2.0, 0.0), pi("OFFSET", -480.0, 480.0, 0.0), pf("VARIATION", 0.0, 1.0, 0.0), pf("RATIO", 0.05, 1.0, 0.25)];

const STRUM_P: [Param; 4] = [pi("DIRECTION", 0.0, 2.0, 0.0), pi("TIME", 0.0, 960.0, 120.0), pf("TENSION", -1.0, 1.0, 0.0), pi("KEEP ENDS", 0.0, 1.0, 1.0)];

const WARP_P: [Param; 5] = [pi("PRESET", 0.0, 3.0, 1.0), pf("AMOUNT", 0.0, 1.0, 0.5), pi("SEGMENTS", 1.0, 16.0, 4.0), pi("PRESERVE SPAN", 0.0, 1.0, 1.0), pi("WARP LENGTHS", 0.0, 1.0, 1.0)];

const VSHAPE_P: [Param; 5] = [pi("PRESET", 0.0, 5.0, 1.0), pi("DIVISION", 1.0, 16.0, 1.0), pf("LOW", 0.0, 1.0, 0.2), pf("HIGH", 0.0, 1.0, 1.0), pf("MIX", 0.0, 1.0, 1.0)];

/// Parameter table of a tool (empty for an unknown tool).
pub fn params(tool: usize) -> &'static [Param] {
    match tool {
        RHYTHM => &RHYTHM_P,
        SEED => &SEED_P,
        SHAPE => &SHAPE_P,
        STACKS => &STACKS_P,
        EUCLID => &EUCLID_P,
        ARPEGGIATE => &ARP_P,
        CONNECT => &CONNECT_P,
        ORNAMENT => &ORNAMENT_P,
        QUANTIZE => &QUANTIZE_P,
        RECOMBINE => &RECOMBINE_P,
        SPAN => &SPAN_P,
        STRUM => &STRUM_P,
        TIME_WARP => &WARP_P,
        VEL_SHAPER => &VSHAPE_P,
        _ => &[],
    }
}

/// Chord table of STACKS (semitones above the root).
pub const CHORDS: [&[i32]; 17] = [
    &[0, 4, 7],
    &[0, 3, 7],
    &[0, 3, 6],
    &[0, 4, 8],
    &[0, 2, 7],
    &[0, 5, 7],
    &[0, 4, 7, 11],
    &[0, 3, 7, 10],
    &[0, 4, 7, 10],
    &[0, 3, 6, 10],
    &[0, 3, 6, 9],
    &[0, 4, 7, 14],
    &[0, 4, 7, 11, 14],
    &[0, 3, 7, 10, 14],
    &[0, 4, 7, 9],
    &[0, 3, 7, 9],
    &[0, 7, 12],
];

/// Progressions of STACKS as scale degrees (index 0 = the custom steps).
const PROGRESSIONS: [&[i32]; 8] = [&[], &[1, 5, 6, 4], &[2, 5, 1, 1], &[1, 6, 3, 7], &[1, 4, 5, 4], &[6, 4, 1, 5], &[1, 4, 5, 1], &[1, 6, 4, 5]];

/// Note value of a rate code (the MIDI effect rate table) in ticks.
pub fn rate_ticks(code: i32) -> f64 {
    const R: [f64; 11] = [4.0, 2.0, 4.0 / 3.0, 1.0, 2.0 / 3.0, 0.5, 1.0 / 3.0, 0.25, 1.0 / 6.0, 0.125, 1.0 / 12.0];
    R[code.clamp(0, 10) as usize] * PPQN
}

/// A key: root 0..11 and a 12-bit scale mask (bit 0 = root).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Key {
    pub root: i32,
    pub mask: u16,
}

impl Key {
    pub const CHROMATIC: Key = Key { root: 0, mask: 0xFFF };

    pub fn new(root: i32, scale: usize) -> Self {
        Key { root: root.rem_euclid(12), mask: SCALES[scale.min(SCALES.len() - 1)] }
    }

    pub fn contains(&self, p: i32) -> bool {
        (self.mask >> (p - self.root).rem_euclid(12)) & 1 != 0
    }

    /// Nearest in-key pitch (ties go down).
    pub fn snap(&self, p: i32) -> i32 {
        snap_to_scale(p, self.root, self.mask).clamp(0, 127)
    }

    /// In-key pitches 0..=127, ascending.
    pub fn pitches(&self) -> Vec<i32> {
        (0..128).filter(|&p| self.contains(p)).collect()
    }

    /// Seven-note version for degree arithmetic (major when chromatic).
    pub fn diatonic(&self) -> Key {
        if self.mask.count_ones() > 7 {
            Key { root: self.root, mask: SCALES[0] }
        } else {
            *self
        }
    }

    /// `p` snapped, then moved by `steps` key steps.
    pub fn step(&self, p: i32, steps: i32) -> i32 {
        let sp = self.pitches();
        if sp.is_empty() {
            return p;
        }
        let s = self.snap(p);
        let i = sp.iter().position(|&x| x >= s).unwrap_or(sp.len() - 1) as i32;
        sp[(i + steps).clamp(0, sp.len() as i32 - 1) as usize]
    }
}

/// Deterministic random source of the tools.
#[derive(Clone, Debug)]
pub struct Rng(u32);

impl Rng {
    pub fn new(seed: u32) -> Self {
        let s = seed ^ 0x9E37_79B9;
        let mut r = Rng(if s == 0 { 0x1234_5679 } else { s });
        r.next();
        r
    }

    /// 0..1
    pub fn next(&mut self) -> f32 {
        let mut s = self.0;
        s ^= s << 13;
        s ^= s >> 17;
        s ^= s << 5;
        self.0 = s;
        (s >> 8) as f32 / 16_777_216.0
    }

    /// -1..1
    pub fn bi(&mut self) -> f32 {
        self.next() * 2.0 - 1.0
    }

    pub fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            return 0;
        }
        ((self.next() * n as f32) as usize).min(n - 1)
    }
}

/// Linear interpolation over evenly spaced curve points (x 0..1); identity when empty.
pub fn curve_at(curve: &[f32], x: f64) -> f64 {
    match curve.len() {
        0 => x.clamp(0.0, 1.0),
        1 => curve[0] as f64,
        n => {
            let p = x.clamp(0.0, 1.0) * (n - 1) as f64;
            let i = (p.floor() as usize).min(n - 2);
            let f = p - i as f64;
            curve[i] as f64 * (1.0 - f) + curve[i + 1] as f64 * f
        }
    }
}

/// Inputs of one tool run.
pub struct Ctx<'a> {
    pub v: &'a [f32],
    pub curve: &'a [f32],
    pub steps: &'a [(i32, i32)],
    pub key: Key,
    pub span: (f64, f64),
    pub seed: u32,
}

impl Ctx<'_> {
    fn g(&self, k: usize) -> f32 {
        self.v.get(k).copied().unwrap_or(0.0)
    }

    fn gi(&self, k: usize) -> i32 {
        self.g(k).round() as i32
    }
}

fn nn(start: f64, len: f64, pitch: i32, vel: f32) -> Note {
    Note::new(start, len, pitch.clamp(0, 127) as u8, vel.clamp(0.01, 1.0))
}

fn clean(mut n: Note) -> Option<Note> {
    if !(n.start.is_finite() && n.len.is_finite()) {
        return None;
    }
    n.start = n.start.max(0.0);
    n.len = n.len.max(1.0);
    n.vel = if n.vel.is_finite() { n.vel.clamp(0.01, 1.0) } else { 0.8 };
    Some(n)
}

fn by_time(a: &Note, b: &Note) -> std::cmp::Ordering {
    a.start.total_cmp(&b.start).then(a.pitch.cmp(&b.pitch)).then(a.id.cmp(&b.id))
}

/// Evenly spread hits: step `i` of `steps` holds one of `pulses` hits.
pub fn euclid_hit(steps: usize, pulses: usize, i: usize) -> bool {
    steps > 0 && pulses > 0 && (i * pulses) % steps < pulses
}

/// Runs `tool` on `notes`: the flagged ones are its target, the rest are kept. Output notes keep
/// the id of the note they came from (one copy per id); new notes have id 0. Sorted by time.
pub fn compute(tool: usize, c: &Ctx, notes: &[Note], target: &[bool]) -> Vec<Note> {
    let mut rng = Rng::new(c.seed.wrapping_add((tool as u32).wrapping_mul(7919)));
    let flag = |i: usize| target.get(i).copied().unwrap_or(false);
    let tgt: Vec<Note> = notes.iter().enumerate().filter(|(i, _)| flag(*i)).map(|(_, n)| *n).collect();
    let mut out: Vec<Note> = notes.iter().enumerate().filter(|(i, _)| !flag(*i)).map(|(_, n)| *n).collect();
    let made = match tool {
        RHYTHM => rhythm(c, &mut rng),
        SEED => seed(c, &mut rng),
        SHAPE => shape(c, &mut rng),
        STACKS => stacks(c),
        EUCLID => euclid(c),
        ARPEGGIATE => arpeggiate(c, &tgt, &mut rng),
        CONNECT => connect(c, &tgt, &mut rng),
        ORNAMENT => ornament(c, &tgt, &mut rng),
        QUANTIZE => quantize(c, &tgt),
        RECOMBINE => recombine(c, &tgt, &mut rng),
        SPAN => span(c, &tgt, &mut rng),
        STRUM => strum(c, &tgt),
        TIME_WARP => time_warp(c, &tgt),
        VEL_SHAPER => vel_shaper(c, &tgt),
        _ => tgt,
    };
    out.extend(made.into_iter().filter_map(clean));
    out.truncate(MAX_PREVIEW);
    let mut seen = HashSet::with_capacity(out.len());
    for n in out.iter_mut() {
        if n.id != 0 && !seen.insert(n.id) {
            n.id = 0;
        }
    }
    out.sort_by(by_time);
    out
}

fn rhythm(c: &Ctx, rng: &mut Rng) -> Vec<Note> {
    let (s0, s1) = c.span;
    let step = rate_ticks(c.gi(2));
    let n = c.gi(1).max(1) as usize;
    let k = ((c.g(4) as f64 * n as f64).round() as usize).min(n);
    let v = c.gi(3).max(0) as usize;
    let rot = v % n;
    let mirror = (v / n) % 2 == 1;
    let pat: Vec<bool> = (0..n)
        .map(|i| {
            let j = (i + rot) % n;
            euclid_hit(n, k, if mirror { n - 1 - j } else { j })
        })
        .collect();
    let gate = c.g(9).clamp(0.05, 1.0) as f64;
    let acc = c.gi(6).max(0) as usize;
    let pitch = c.gi(0);
    let mut out = Vec::new();
    let mut hit = 0usize;
    let mut i = 0usize;
    loop {
        let t = s0 + i as f64 * step;
        if t >= s1 - EPS || out.len() >= MAX_PREVIEW {
            break;
        }
        if pat[i % n] {
            let vel = if acc > 0 && hit % acc == 0 { c.g(7) } else { c.g(8) };
            if rng.next() < c.g(5) {
                let h = step * 0.5;
                out.push(nn(t, h * gate, pitch, vel));
                out.push(nn(t + h, h * gate, pitch, vel * 0.85));
            } else {
                out.push(nn(t, step * gate, pitch, vel));
            }
            hit += 1;
        }
        i += 1;
    }
    out
}

fn seed(c: &Ctx, rng: &mut Rng) -> Vec<Note> {
    let (s0, s1) = c.span;
    let step = rate_ticks(c.gi(3));
    let (lo, hi) = (c.gi(0).min(c.gi(1)), c.gi(0).max(c.gi(1)));
    let voices = c.gi(5).clamp(1, 8);
    let base = step * c.gi(9).max(1) as f64;
    let mut out = Vec::new();
    let mut t = s0;
    while t < s1 - EPS && out.len() < MAX_PREVIEW {
        let mut used: Vec<i32> = Vec::new();
        for _ in 0..voices {
            if rng.next() >= c.g(2) {
                continue;
            }
            let mut p = lo + rng.below((hi - lo + 1) as usize) as i32;
            if c.gi(8) != 0 {
                p = c.key.snap(p);
            }
            if used.contains(&p) {
                continue;
            }
            used.push(p);
            let len = (base * (1.0 + c.g(4) as f64 * rng.bi() as f64)).max(step * 0.25).min(s1 - t);
            let vel = c.g(6) + (c.g(7) - c.g(6)) * rng.next();
            out.push(nn(t, len, p, vel));
        }
        t += step;
    }
    out
}

fn shape_val(preset: i32, curve: &[f32], x: f64) -> f64 {
    use std::f64::consts::PI;
    match preset {
        0 => curve_at(curve, x),
        1 => x,
        2 => 1.0 - x,
        3 => (PI * x).sin(),
        4 => 1.0 - (PI * x).sin(),
        _ => 0.5 + 0.5 * (4.0 * PI * x).sin(),
    }
}

fn shape(c: &Ctx, rng: &mut Rng) -> Vec<Note> {
    let (s0, s1) = c.span;
    let l = s1 - s0;
    if !(l > 0.0) {
        return Vec::new();
    }
    let step = rate_ticks(c.gi(2));
    let (lo, hi) = (c.gi(0).min(c.gi(1)), c.gi(0).max(c.gi(1)));
    let mut out: Vec<Note> = Vec::new();
    let mut t = s0;
    while t < s1 - EPS && out.len() < MAX_PREVIEW {
        let x = (t - s0) / l;
        let v = shape_val(c.gi(5), c.curve, x).clamp(0.0, 1.0);
        let mut p = lo + (v * (hi - lo) as f64).round() as i32;
        if c.gi(7) != 0 {
            p = c.key.snap(p);
        }
        if rng.next() < c.g(3) {
            let tied = match out.last_mut() {
                Some(last) if last.pitch as i32 == p && last.start + last.len >= t - EPS => {
                    if rng.next() < c.g(4) {
                        last.len += step.min(s1 - t);
                        true
                    } else {
                        false
                    }
                }
                _ => false,
            };
            if !tied {
                out.push(nn(t, step.min(s1 - t), p, c.g(6)));
            }
        }
        t += step;
    }
    out
}

fn voice(ps: &mut Vec<i32>, inv: i32, voicing: i32) {
    ps.sort_unstable();
    let n = ps.len();
    if n == 0 {
        return;
    }
    for _ in 0..inv.clamp(0, 3) {
        let lo = ps.remove(0);
        ps.push(lo + 12);
    }
    match voicing {
        1 if n >= 3 => ps[1] += 12,
        2 if n >= 2 => ps[n - 2] -= 12,
        3 => {
            for j in (1..n).step_by(2) {
                ps[j] += 12;
            }
        }
        _ => {}
    }
    ps.sort_unstable();
}

fn stacks(c: &Ctx) -> Vec<Note> {
    let (s0, s1) = c.span;
    let k = c.key.diatonic();
    let sp = k.pitches();
    if sp.is_empty() {
        return Vec::new();
    }
    let rp = c.gi(0);
    let tonic = rp - (rp - k.root).rem_euclid(12);
    let ti = sp.iter().position(|&x| x >= tonic).unwrap_or(0) as i32;
    let steps = c.gi(1).max(1) as usize;
    let len = rate_ticks(c.gi(2));
    let prog: Vec<(i32, i32)> = match c.gi(7) {
        0 => c.steps.to_vec(),
        p => PROGRESSIONS[p.clamp(1, 7) as usize].iter().map(|&d| (d, -1)).collect(),
    };
    if prog.is_empty() {
        return Vec::new();
    }
    let last = sp.len() as i32 - 1;
    let mut out = Vec::new();
    let mut t = s0;
    let mut i = 0usize;
    while t < s1 - EPS && out.len() < MAX_PREVIEW {
        let (deg, ct) = prog[(i % steps) % prog.len()];
        if deg > 0 {
            let di = ti + deg - 1;
            let root_p = sp[di.clamp(0, last) as usize];
            let mut ps: Vec<i32> = if c.gi(8) != 0 && ct < 0 {
                (0..c.gi(9).clamp(3, 5)).map(|j| sp[(di + 2 * j).clamp(0, last) as usize]).collect()
            } else {
                let ch = CHORDS[(if ct >= 0 { ct } else { c.gi(3) }).clamp(0, 16) as usize];
                ch.iter().map(|&x| root_p + x).collect()
            };
            voice(&mut ps, c.gi(4), c.gi(5));
            ps.dedup();
            let dur = len.min(s1 - t);
            for p in ps {
                out.push(nn(t, dur, p, c.g(6)));
            }
        }
        t += len;
        i += 1;
    }
    out
}

fn euclid(c: &Ctx) -> Vec<Note> {
    let (s0, s1) = c.span;
    let step = rate_ticks(c.gi(0));
    let gate = c.g(2).clamp(0.05, 1.0) as f64;
    let mut out = Vec::new();
    for v in 0..4 {
        let b = 3 + v * 5;
        if c.gi(b) == 0 {
            continue;
        }
        let n = c.gi(b + 1).max(1) as usize;
        let k = c.gi(b + 2).clamp(0, n as i32) as usize;
        let rot = c.gi(b + 3).max(0) as usize % n;
        let p = c.gi(b + 4);
        let mut i = 0usize;
        loop {
            let t = s0 + i as f64 * step;
            if t >= s1 - EPS || out.len() >= MAX_PREVIEW {
                break;
            }
            if euclid_hit(n, k, (i % n + n - rot) % n) {
                out.push(nn(t, step * gate, p, c.g(1)));
            }
            i += 1;
        }
    }
    out
}

/// Notes grouped by overlap (a note joins the group while it starts before the group ends).
fn overlap_groups(notes: &[Note]) -> Vec<Vec<Note>> {
    let mut v = notes.to_vec();
    v.sort_by(by_time);
    let mut out: Vec<Vec<Note>> = Vec::new();
    let mut end = f64::NEG_INFINITY;
    for n in v {
        match out.last_mut() {
            Some(g) if n.start < end - EPS => {
                end = end.max(n.start + n.len);
                g.push(n);
            }
            _ => {
                end = n.start + n.len;
                out.push(vec![n]);
            }
        }
    }
    out
}

/// Notes grouped by start (within `tol` ticks of the group's first note).
fn start_groups(notes: &[Note], tol: f64) -> Vec<Vec<Note>> {
    let mut v = notes.to_vec();
    v.sort_by(by_time);
    let mut out: Vec<Vec<Note>> = Vec::new();
    for n in v {
        match out.last_mut() {
            Some(g) if n.start - g[0].start <= tol => g.push(n),
            _ => out.push(vec![n]),
        }
    }
    out
}

/// One pass of an arpeggio style over pitches sorted upward (`order` = as played).
pub fn arp_pattern(style: i32, up: &[i32], order: &[i32]) -> Vec<i32> {
    let n = up.len();
    if n == 0 {
        return Vec::new();
    }
    let down: Vec<i32> = up.iter().rev().copied().collect();
    match style {
        1 => down,
        2 => {
            let mut v = up.to_vec();
            if n > 2 {
                v.extend_from_slice(&down[1..n - 1]);
            }
            v
        }
        3 => {
            let mut v = down.clone();
            if n > 2 {
                v.extend_from_slice(&up[1..n - 1]);
            }
            v
        }
        4 | 5 => {
            let mut v = Vec::with_capacity(n);
            let (mut a, mut b) = (0usize, n - 1);
            while a <= b {
                v.push(up[a]);
                if a != b {
                    v.push(up[b]);
                }
                a += 1;
                if b == 0 {
                    break;
                }
                b -= 1;
            }
            if style == 5 {
                v.reverse();
            }
            v
        }
        6 => {
            if n == 1 {
                return up.to_vec();
            }
            let top = up[n - 1];
            up[..n - 1].iter().flat_map(|&p| [p, top]).collect()
        }
        7 => {
            if n == 1 {
                return up.to_vec();
            }
            let bot = up[0];
            up[1..].iter().flat_map(|&p| [bot, p]).collect()
        }
        9 => order.to_vec(),
        _ => up.to_vec(),
    }
}

fn arpeggiate(c: &Ctx, tgt: &[Note], rng: &mut Rng) -> Vec<Note> {
    let style = c.gi(0);
    let step = rate_ticks(c.gi(1));
    let gate = c.g(2).clamp(0.05, 2.0) as f64;
    let passes = c.gi(3).max(0) as usize + 1;
    let dist = c.gi(4);
    let decay = c.g(5);
    let mut out = Vec::new();
    for g in overlap_groups(tgt) {
        let gs = g[0].start;
        let ge = g.iter().fold(gs, |m, n| m.max(n.start + n.len));
        let mut up: Vec<i32> = g.iter().map(|n| n.pitch as i32).collect();
        up.sort_unstable();
        up.dedup();
        let mut order: Vec<i32> = Vec::new();
        for n in &g {
            if !order.contains(&(n.pitch as i32)) {
                order.push(n.pitch as i32);
            }
        }
        let vmax = g.iter().fold(0.0f32, |m, n| m.max(n.vel));
        let base = arp_pattern(style, &up, &order);
        let total = ((ge - gs) / step).ceil().max(1.0) as usize;
        for i in 0..total {
            let t = gs + i as f64 * step;
            if t >= ge - EPS || out.len() >= MAX_PREVIEW {
                break;
            }
            let len = (step * gate).min(ge - t);
            let vel = vmax * (1.0 - decay * i as f32 / total as f32);
            if style == 10 {
                let s = (i % passes) as i32;
                for &p in &up {
                    out.push(nn(t, len, p + s * dist, vel));
                }
            } else if style == 8 {
                let p = up[rng.below(up.len())] + rng.below(passes) as i32 * dist;
                out.push(nn(t, len, p, vel));
            } else {
                let j = i % (base.len() * passes);
                let p = base[j % base.len()] + (j / base.len()) as i32 * dist;
                out.push(nn(t, len, p, vel));
            }
        }
    }
    out
}

fn connect(c: &Ctx, tgt: &[Note], rng: &mut Rng) -> Vec<Note> {
    let step = rate_ticks(c.gi(0));
    let spread = c.gi(2).max(0);
    let line: Vec<Note> = start_groups(tgt, EPS).into_iter().filter_map(|g| g.into_iter().max_by_key(|n| n.pitch)).collect();
    let mut out = tgt.to_vec();
    for w in line.windows(2) {
        let (a, b) = (w[0], w[1]);
        let e = a.start + a.len;
        let gap = b.start - e;
        let m = (gap / step + EPS).floor() as usize;
        if m == 0 {
            continue;
        }
        let mut last: Option<usize> = None;
        for j in 0..m {
            let t = e + j as f64 * step;
            let f = (j + 1) as f64 / (m + 1) as f64;
            let mut p = a.pitch as i32 + ((b.pitch as i32 - a.pitch as i32) as f64 * f).round() as i32;
            if spread > 0 {
                p += rng.below((2 * spread + 1) as usize) as i32 - spread;
            }
            if c.gi(4) != 0 {
                p = c.key.snap(p);
            }
            let vel = a.vel + (b.vel - a.vel) * f as f32;
            if rng.next() >= c.g(1) {
                last = None;
                continue;
            }
            if let Some(li) = last {
                if out[li].pitch as i32 == p && rng.next() < c.g(3) {
                    out[li].len += step.min(b.start - t);
                    continue;
                }
            }
            out.push(nn(t, step.min(b.start - t), p, vel));
            last = Some(out.len() - 1);
        }
    }
    out
}

fn ornament(c: &Ctx, tgt: &[Note], rng: &mut Rng) -> Vec<Note> {
    let pos = c.g(2).max(1.0) as f64;
    let mut out = tgt.to_vec();
    for n in tgt {
        if rng.next() >= c.g(1) {
            continue;
        }
        let vel = n.vel * c.g(3);
        if c.gi(0) == 0 {
            let s = n.start - pos;
            if s >= 0.0 {
                out.push(nn(s, (pos * 0.8).max(1.0), n.pitch as i32, vel));
            }
        } else {
            let cnt = c.gi(5).clamp(1, 4);
            let each = pos / cnt as f64;
            for j in 0..cnt {
                let s = n.start - pos + j as f64 * each;
                if s < 0.0 {
                    continue;
                }
                let p = c.key.step(n.pitch as i32, c.gi(4) * (cnt - j));
                out.push(nn(s, (each * 0.9).max(1.0), p, vel));
            }
        }
    }
    out
}

fn quantize(c: &Ctx, tgt: &[Note]) -> Vec<Note> {
    let g = rate_ticks(c.gi(0));
    let amt = c.g(1).clamp(0.0, 1.0) as f64;
    let sw = c.g(4).clamp(0.0, 1.0) as f64;
    let q = |x: f64| {
        let k = (x / g).round();
        let mut y = k * g;
        if (k as i64).rem_euclid(2) == 1 {
            y += sw * g * 0.5;
        }
        y
    };
    tgt.iter()
        .map(|n| {
            let mut m = *n;
            let e0 = n.start + n.len;
            if c.gi(2) != 0 {
                m.start = n.start + (q(n.start) - n.start) * amt;
            }
            let e = if c.gi(3) != 0 { e0 + (q(e0) - e0) * amt } else { e0 + (m.start - n.start) };
            m.len = (e - m.start).max(if c.gi(3) != 0 { g * amt } else { 1.0 }).max(1.0);
            m
        })
        .collect()
}

fn recombine(c: &Ctx, tgt: &[Note], rng: &mut Rng) -> Vec<Note> {
    let mut v = tgt.to_vec();
    v.sort_by(by_time);
    let n = v.len();
    if n < 2 {
        return v;
    }
    let perm: Vec<usize> = match c.gi(1) {
        0 => (0..n).map(|i| (i as i64 + c.gi(2) as i64).rem_euclid(n as i64) as usize).collect(),
        1 => (0..n).rev().collect(),
        _ => {
            let mut p: Vec<usize> = (0..n).collect();
            for i in (1..n).rev() {
                let j = rng.below(i + 1);
                p.swap(i, j);
            }
            p
        }
    };
    let src = v.clone();
    let dim = c.gi(0);
    for (i, m) in v.iter_mut().enumerate() {
        let s = &src[perm[i]];
        if dim == 0 || dim == 3 {
            m.pitch = s.pitch;
        }
        if dim == 1 || dim == 3 {
            m.len = s.len;
        }
        if dim == 2 || dim == 3 {
            m.vel = s.vel;
        }
    }
    v
}

fn span(c: &Ctx, tgt: &[Note], rng: &mut Rng) -> Vec<Note> {
    let mut starts: Vec<f64> = tgt.iter().map(|n| n.start).collect();
    starts.sort_by(f64::total_cmp);
    let end = c.span.1;
    let mut v = tgt.to_vec();
    v.sort_by(by_time);
    for m in v.iter_mut() {
        let next = starts.iter().copied().find(|&s| s > m.start + EPS).unwrap_or(end.max(m.start + m.len));
        let mut len = match c.gi(0) {
            0 => next - m.start,
            1 => (next - m.start) * 0.9,
            _ => m.len * c.g(3).clamp(0.05, 1.0) as f64,
        } + c.g(1) as f64;
        if c.g(2) > 0.0 {
            len *= 1.0 + c.g(2) as f64 * 0.5 * rng.bi() as f64;
        }
        m.len = len.max(1.0);
    }
    v
}

fn strum(c: &Ctx, tgt: &[Note]) -> Vec<Note> {
    let time = c.g(1).max(0.0) as f64;
    let tension = c.g(2).clamp(-1.0, 1.0) as f64;
    let mut out = Vec::with_capacity(tgt.len());
    let mut chord = 0usize;
    for mut g in start_groups(tgt, 10.0) {
        if g.len() < 2 {
            out.extend(g);
            continue;
        }
        let up = match c.gi(0) {
            0 => true,
            1 => false,
            _ => chord % 2 == 0,
        };
        chord += 1;
        let base = g[0].start;
        g.sort_by(|a, b| if up { a.pitch.cmp(&b.pitch) } else { b.pitch.cmp(&a.pitch) });
        let k = g.len();
        for (i, n) in g.iter().enumerate() {
            let x = i as f64 / (k - 1) as f64;
            let off = time * x.powf(2f64.powf(-3.0 * tension));
            let mut m = *n;
            let e = n.start + n.len;
            m.start = base + off;
            m.len = if c.gi(3) != 0 { (e - m.start).max(1.0) } else { n.len };
            out.push(m);
        }
    }
    out
}

/// Time map of TIME WARP: old position 0..1 in the span -> new position (1 at the end when the
/// span is preserved).
fn warp_map(c: &Ctx) -> Vec<f64> {
    use std::f64::consts::PI;
    let amt = c.g(1).clamp(0.0, 1.0) as f64;
    let preset = c.gi(0);
    let speed = |u: f64| -> f64 {
        let e = match preset {
            0 => 2.0 * curve_at(c.curve, u) - 1.0,
            1 => 2.0 * u - 1.0,
            2 => 1.0 - 2.0 * u,
            _ => 2.0 * (PI * u).sin() - 1.0,
        };
        2f64.powf(2.0 * amt * e)
    };
    let segs = c.gi(2).clamp(1, 16) as usize;
    const SUB: usize = 64;
    let mut w = vec![0.0; segs + 1];
    let mut acc = 0.0;
    for s in 0..segs {
        for j in 0..SUB {
            let u = (s as f64 + (j as f64 + 0.5) / SUB as f64) / segs as f64;
            acc += 1.0 / speed(u) / (segs * SUB) as f64;
        }
        w[s + 1] = acc;
    }
    if c.gi(3) != 0 && acc > 0.0 {
        for x in w.iter_mut() {
            *x /= acc;
        }
    }
    w
}

fn warp_at(w: &[f64], u: f64) -> f64 {
    let segs = w.len() - 1;
    if u >= 1.0 {
        return w[segs] + (u - 1.0);
    }
    if u <= 0.0 {
        return u;
    }
    let p = u * segs as f64;
    let i = (p.floor() as usize).min(segs - 1);
    let f = p - i as f64;
    w[i] + (w[i + 1] - w[i]) * f
}

fn time_warp(c: &Ctx, tgt: &[Note]) -> Vec<Note> {
    let (s0, s1) = c.span;
    let l = s1 - s0;
    if !(l > 0.0) {
        return tgt.to_vec();
    }
    let w = warp_map(c);
    let map = |t: f64| s0 + warp_at(&w, (t - s0) / l) * l;
    tgt.iter()
        .map(|n| {
            let mut m = *n;
            m.start = map(n.start);
            if c.gi(4) != 0 {
                m.len = (map(n.start + n.len) - m.start).max(1.0);
            }
            m
        })
        .collect()
}

fn vel_shaper(c: &Ctx, tgt: &[Note]) -> Vec<Note> {
    use std::f64::consts::PI;
    let (s0, s1) = c.span;
    let l = (s1 - s0).max(1.0);
    let div = c.gi(1).max(1) as f64;
    let (lo, hi) = (c.g(2), c.g(3));
    let mix = c.g(4).clamp(0.0, 1.0);
    tgt.iter()
        .map(|n| {
            let u = ((n.start - s0) / l).clamp(0.0, 1.0);
            let x = u * div;
            let ph = if x >= div { 1.0 } else { x.fract() };
            let v = match c.gi(0) {
                0 => curve_at(c.curve, ph),
                1 => ph,
                2 => 1.0 - ph,
                3 => 1.0 - (2.0 * ph - 1.0).abs(),
                4 => 0.5 - 0.5 * (2.0 * PI * ph).cos(),
                _ => (ph * 2.0).fract(),
            } as f32;
            let target = lo + (hi - lo) * v.clamp(0.0, 1.0);
            let mut m = *n;
            m.vel = n.vel + (target - n.vel) * mix;
            m
        })
        .collect()
}

/// Content hash of a note list (preview validity).
pub fn fingerprint(notes: &[Note]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut mix = |x: u64| {
        h ^= x;
        h = h.wrapping_mul(0x100_0000_01b3);
    };
    mix(notes.len() as u64);
    for n in notes {
        mix(n.start.to_bits());
        mix(n.len.to_bits());
        mix(n.pitch as u64 | (n.mute as u64) << 8 | (n.id as u64) << 16);
        mix(n.vel.to_bits() as u64 | (n.chance.to_bits() as u64) << 32);
        mix(n.rel.to_bits() as u64 | (n.dev.to_bits() as u64) << 32);
    }
    h
}

/// A computed tool result waiting to be applied.
#[derive(Clone, Debug)]
pub struct Preview {
    pub clip: usize,
    pub tool: usize,
    pub seed: u32,
    pub fp: u64,
    pub notes: Vec<Note>,
    pub added: usize,
    pub removed: usize,
    pub changed: usize,
    pub span: (f64, f64),
}

/// Tool settings of the song and the pending preview.
#[derive(Clone, Debug)]
pub struct MtState {
    pub vals: Vec<Vec<f32>>,
    pub curves: Vec<Vec<f32>>,
    pub steps: Vec<(i32, i32)>,
    pub preview: Option<Preview>,
    seed_ctr: u32,
}

impl Default for MtState {
    fn default() -> Self {
        Self::new()
    }
}

impl MtState {
    pub fn new() -> Self {
        Self {
            vals: (0..NUM_TOOLS).map(|t| params(t).iter().map(|p| p.def).collect()).collect(),
            curves: vec![Vec::new(); NUM_TOOLS],
            steps: vec![(1, -1), (5, -1), (6, -1), (4, -1)],
            preview: None,
            seed_ctr: 0x2F6B_1D35,
        }
    }

    pub fn set(&mut self, tool: usize, param: usize, v: f32) -> bool {
        let Some(d) = params(tool).get(param) else { return false };
        if !v.is_finite() {
            return false;
        }
        let mut x = v.clamp(d.min, d.max);
        if d.int {
            x = x.round();
        }
        self.vals[tool][param] = x;
        true
    }

    pub fn get(&self, tool: usize, param: usize) -> Option<f32> {
        self.vals.get(tool)?.get(param).copied()
    }

    pub fn set_curve(&mut self, tool: usize, vals: &[f32]) -> usize {
        let Some(c) = self.curves.get_mut(tool) else { return 0 };
        *c = vals.iter().take(MAX_CURVE).map(|v| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.5 }).collect();
        c.len()
    }

    /// Custom STACKS steps from (degree, chord type) pairs.
    pub fn set_steps(&mut self, recs: &[f32]) -> usize {
        self.steps = recs
            .chunks_exact(2)
            .take(MAX_STEPS)
            .map(|r| {
                let d = if r[0].is_finite() { r[0].round().clamp(0.0, 7.0) as i32 } else { 0 };
                let t = if r[1].is_finite() { r[1].round().clamp(-1.0, 16.0) as i32 } else { -1 };
                (d, t)
            })
            .collect();
        self.steps.len()
    }

    fn next_seed(&mut self) -> u32 {
        self.seed_ctr = self.seed_ctr.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
        (self.seed_ctr >> 1) | 1
    }

    /// Restores everything but the preview to the defaults.
    pub fn reset(&mut self) {
        let ctr = self.seed_ctr;
        *self = Self::new();
        self.seed_ctr = ctr;
    }
}

/// Notes a run acts on and the time span it fills.
pub fn target_of(c: &MidiClip, ids: &[u32], t0: f64, t1: f64) -> (Vec<bool>, (f64, f64)) {
    if !ids.is_empty() {
        let set: HashSet<u32> = ids.iter().copied().collect();
        let t: Vec<bool> = c.notes.iter().map(|n| set.contains(&n.id)).collect();
        let (mut a, mut b) = (f64::INFINITY, f64::NEG_INFINITY);
        for (n, &s) in c.notes.iter().zip(&t) {
            if s {
                a = a.min(n.start);
                b = b.max(n.start + n.len);
            }
        }
        return (t, if a < b { (a, b) } else { (0.0, 0.0) });
    }
    if t0.is_finite() && t1.is_finite() && t1 > t0 {
        return (c.notes.iter().map(|n| n.start >= t0 - EPS && n.start < t1 - EPS).collect(), (t0.max(0.0), t1));
    }
    let span = if c.looped || c.loop_len > 0.0 { c.loop_bounds() } else { (c.start_mark, c.length.max(c.start_mark)) };
    (vec![true; c.notes.len()], span)
}

impl Session {
    /// Computes a tool run into the preview; returns the note count of the result or -1.
    pub fn mtool_preview(&mut self, clip: usize, tool: usize, ids: &[u32], t0: f64, t1: f64, seed: u32) -> i32 {
        if tool >= NUM_TOOLS {
            return -1;
        }
        let key = self.clip_key(clip);
        if matches!(self.midi_clips.get(clip), Some(Some(c)) if c.notes.iter().any(|n| n.id == 0)) {
            self.mclip(clip);
        }
        let Some(Some(c)) = self.midi_clips.get(clip) else { return -1 };
        let notes = c.notes.clone();
        let (target, span) = target_of(c, ids, t0, t1);
        let fp = fingerprint(&notes);
        let st = &mut self.e4.tools;
        let seed = if seed != 0 { seed } else { st.next_seed() };
        let out = {
            let ctx = Ctx { v: &st.vals[tool], curve: &st.curves[tool], steps: &st.steps, key, span, seed };
            compute(tool, &ctx, &notes, &target)
        };
        let orig: HashMap<u32, Note> = notes.iter().map(|n| (n.id, *n)).collect();
        let added = out.iter().filter(|n| n.id == 0).count();
        let changed = out.iter().filter(|n| n.id != 0 && orig.get(&n.id).is_some_and(|o| o != *n)).count();
        let kept = out.len() - added;
        let removed = notes.len().saturating_sub(kept);
        let n = out.len();
        st.preview = Some(Preview { clip, tool, seed, fp, notes: out, added, removed, changed, span });
        n as i32
    }

    /// True while the preview's clip still holds the notes the preview was computed from.
    pub fn mtool_valid(&self) -> bool {
        let Some(p) = &self.e4.tools.preview else { return false };
        matches!(self.midi_clips.get(p.clip), Some(Some(c)) if fingerprint(&c.notes) == p.fp)
    }

    /// Writes the preview into its clip (one undo step); returns the ids of the new and changed
    /// notes, or None when there is no valid preview.
    pub fn mtool_apply(&mut self) -> Option<Vec<u32>> {
        if !self.mtool_valid() {
            self.e4.tools.preview = None;
            return None;
        }
        let p = self.e4.tools.preview.take()?;
        self.checkpoint(0, 0);
        let c = self.mclip(p.clip)?;
        let orig: HashMap<u32, Note> = c.notes.iter().map(|n| (n.id, *n)).collect();
        c.notes = p.notes;
        for n in c.notes.iter_mut() {
            if n.id != 0 && !orig.contains_key(&n.id) {
                n.id = 0;
            }
        }
        let fresh: Vec<bool> = c.notes.iter().map(|n| n.id == 0 || orig.get(&n.id).is_some_and(|o| o != n)).collect();
        c.assign_ids();
        let sel: Vec<u32> = c.notes.iter().zip(&fresh).filter(|(_, &f)| f).map(|(n, _)| n.id).collect();
        c.sort_notes();
        Some(sel)
    }

    /// Preview and apply in one step.
    pub fn mtool_run(&mut self, clip: usize, tool: usize, ids: &[u32], t0: f64, t1: f64, seed: u32) -> Option<Vec<u32>> {
        if self.mtool_preview(clip, tool, ids, t0, t1, seed) < 0 {
            return None;
        }
        self.mtool_apply()
    }

    /// Preview read-back: 0 notes, 1 clip, 2 tool, 3 seed, 4 added, 5 removed, 6 changed,
    /// 7 valid, 8 span start, 9 span end; -1 without a preview.
    pub fn mtool_state(&self, field: u32) -> f64 {
        let Some(p) = &self.e4.tools.preview else {
            return if field == 7 { 0.0 } else { -1.0 };
        };
        match field {
            0 => p.notes.len() as f64,
            1 => p.clip as f64,
            2 => p.tool as f64,
            3 => p.seed as f64,
            4 => p.added as f64,
            5 => p.removed as f64,
            6 => p.changed as f64,
            7 => self.mtool_valid() as u8 as f64,
            8 => p.span.0,
            9 => p.span.1,
            _ => -1.0,
        }
    }
}

//! Factory arp library: complete arp settings, many with a step lane (on / tie / rest, velocity, gate,
//! transpose, ratchet). Built by small constructors so every preset is a readable one-liner.

use crate::arp::{self, ArpLane, ArpParams, ArpStep, LANE_MAX, STEP_ON, STEP_REST, STEP_TIE};
use crate::BassSynthEngine;

pub const ARP_CATEGORIES: [&str; 8] = ["Classic", "Gated", "Ratchet", "Octave", "Psy", "House", "Hypnotic", "Ambient"];

#[derive(Clone, Copy, Debug)]
pub struct FactoryArp {
    pub name: &'static str,
    pub category: &'static str,
    pub params: ArpParams,
}

const R1: u8 = 0;
const R2: u8 = 1;
const R4: u8 = 2;
const R8: u8 = 3;
const R16: u8 = 4;
const R32: u8 = 5;

use crate::arp::{
    SHAPE_CHORD as CH, SHAPE_CONVERGE as CONV, SHAPE_CON_DIVERGE as CONDIV, SHAPE_DIVERGE as DIV, SHAPE_DOWN as DN, SHAPE_DOWN_PLUS_UP as DPU,
    SHAPE_DOWN_UP as DU, SHAPE_PINKY_UD as PUD, SHAPE_PINKY_UP as PU, SHAPE_RANDOM as RND, SHAPE_RND_DRIFT as DRIFT, SHAPE_RND_NODUP as NODUP,
    SHAPE_RND_ONCE as ONCE, SHAPE_THUMB_UD as TUD, SHAPE_THUMB_UP as TU, SHAPE_UP as UP, SHAPE_UP_DOWN as UD, SHAPE_UP_PLUS_DOWN as UPD,
    SHAPE_AS_PLAYED as PLAYED,
};

/// Lane text: one token per step. `x` plays, `-` ties, `.` rests. After `x`: `>` loud, `<` soft,
/// `_` short gate, `=` full gate, `2`..`4` ratchet, `+n` / `-n` semitones.
pub fn parse_lane(text: &str) -> ArpLane {
    let mut lane = ArpLane { on: true, ..ArpLane::default() };
    let mut n = 0;
    for tok in text.split_whitespace() {
        if n == LANE_MAX {
            break;
        }
        let b = tok.as_bytes();
        let kind = match b[0] {
            b'-' => STEP_TIE,
            b'.' => STEP_REST,
            _ => STEP_ON,
        };
        let (mut vel, mut gate, mut trans, mut rat) = (11u8, 0u8, 0i32, 1u8);
        let mut i = 1;
        while i < b.len() {
            match b[i] {
                b'>' => vel = 15,
                b'<' => vel = 6,
                b'_' => gate = 2,
                b'=' => gate = 8,
                c @ b'2'..=b'4' => rat = c - b'0',
                c @ (b'+' | b'-') => {
                    let mut v = 0;
                    while i + 1 < b.len() && b[i + 1].is_ascii_digit() {
                        i += 1;
                        v = v * 10 + (b[i] - b'0') as i32;
                    }
                    trans = if c == b'-' { -v } else { v };
                }
                _ => {}
            }
            i += 1;
        }
        lane.steps[n] = ArpStep::new(kind, vel, gate, trans as i8, rat);
        n += 1;
    }
    lane.len = n.max(1) as u8;
    lane
}

struct P(ArpParams);

impl P {
    fn new(shape: u8, rate: u8, gate: f32) -> Self {
        P(ArpParams { enabled: true, shape, rate_idx: rate, gate, launch_quant: 1, ..ArpParams::default() })
    }
    fn trip(mut self) -> Self {
        self.0.trip = true;
        self
    }
    fn dot(mut self) -> Self {
        self.0.dot = true;
        self
    }
    fn swing(mut self, s: f32) -> Self {
        self.0.swing = s;
        self
    }
    fn oct(mut self, shift: i8, range: u8, shape: u8) -> Self {
        self.0.shift = shift;
        self.0.range = range;
        self.0.range_shape = shape;
        self
    }
    fn lane(mut self, text: &str) -> Self {
        self.0.lane = parse_lane(text);
        self
    }
    fn vel(mut self, decay: f32, target: f32) -> Self {
        self.0.vel_on = true;
        self.0.vel_decay = decay;
        self.0.vel_target = target;
        self
    }
    fn chance(mut self, c: f32) -> Self {
        self.0.chance = c;
        self
    }
    fn offset(mut self, o: i8) -> Self {
        self.0.offset = o;
        self
    }
    fn retrig(mut self, idx: u8) -> Self {
        self.0.retrig_rate_on = true;
        self.0.retrig_rate_idx = idx;
        self
    }
    fn latch(mut self) -> Self {
        self.0.latch = true;
        self
    }
}

fn f(name: &'static str, category: &'static str, p: P) -> FactoryArp {
    FactoryArp { name, category, params: p.0 }
}

pub const ARP_COUNT: usize = 101;

pub fn factory_arp(i: usize) -> Option<FactoryArp> {
    let [c, g, r, o, y, h, t, a] = ARP_CATEGORIES;
    Some(match i {
        0 => f("Rise", c, P::new(UP, R16, 0.8)),
        1 => f("Fall", c, P::new(DN, R16, 0.8)),
        2 => f("Swing Pendulum", c, P::new(UD, R16, 0.7).swing(0.12)),
        3 => f("Back Pendulum", c, P::new(DU, R16, 0.7)),
        4 => f("Mirror Eighths", c, P::new(UPD, R8, 0.6)),
        5 => f("Mirror Down", c, P::new(DPU, R16, 0.6)),
        6 => f("Inward", c, P::new(CONV, R16, 0.75)),
        7 => f("Outward", c, P::new(DIV, R16, 0.75)),
        8 => f("In And Out", c, P::new(CONDIV, R16, 0.7)),
        9 => f("Thumb Line", c, P::new(TU, R16, 0.65)),
        10 => f("Thumb Swing", c, P::new(TUD, R16, 0.65).swing(0.1)),
        11 => f("Top Note Pedal", c, P::new(PU, R16, 0.65)),
        12 => f("Pinky Wave", c, P::new(PUD, R8, 0.7)),
        13 => f("Two Octave Rise", c, P::new(UP, R16, 0.75).oct(12, 1, UP)),
        14 => f("Three Octave Pendulum", c, P::new(UD, R16, 0.7).oct(12, 2, UD)),
        15 => f("Played Order", c, P::new(PLAYED, R8, 0.8)),

        16 => f("Half Gate", g, P::new(UP, R16, 0.5).lane("x x x x")),
        17 => f("Skip One", g, P::new(UP, R16, 0.6).lane("x x . x x . x x . x . x x . x .")),
        18 => f("Three Three Two", g, P::new(UP, R16, 0.6).lane("x> . . x . . x .")),
        19 => f("Long Short", g, P::new(UD, R16, 1.0).lane("x= x_ x_ x= x_ x_ x= x_")),
        20 => f("Stutter Gate", g, P::new(UP, R16, 0.4).lane("x . x x . x . . x . x x . x x .")),
        21 => f("Morse", g, P::new(DN, R16, 0.5).lane("x_ x_ x= - x_ . x= - x_ x_ . x= - . x_ .")),
        22 => f("Tied Pairs", g, P::new(UP, R16, 0.9).lane("x - x - x x - x")),
        23 => f("Dotted Pulse", g, P::new(UP, R16, 0.7).lane("x> . . x . . x . . x . . x . x .")),
        24 => f("Gap Fill", g, P::new(CONV, R16, 0.5).lane("x x . . x x x . x . . x x x . .")),
        25 => f("Choppy Chords", g, P::new(CH, R16, 0.35).lane("x> . x . . x . x . x . . x . x<")),
        26 => f("Soft Loud", g, P::new(UP, R16, 0.6).lane("x> x< x< x> x< x< x> x<")),
        27 => f("Breath", g, P::new(UD, R8, 0.8).lane("x - - . x - . .")),
        28 => f("Clipped Eighths", g, P::new(UP, R8, 0.2).lane("x> x x x< x x")),
        29 => f("Shuffle Gate", g, P::new(TU, R16, 0.55).swing(0.22).lane("x . x x x . x x")),
        30 => f("Hold And Release", g, P::new(PU, R16, 0.8).lane("x - - x . x - x . . x - x . x .")),

        31 => f("Double Tap", r, P::new(UP, R8, 0.6).lane("x2 x x2 x")),
        32 => f("Triple End", r, P::new(UP, R16, 0.6).lane("x x x x x x x x x x x x x3 x x3 x4")),
        33 => f("Roll In", r, P::new(UP, R16, 0.5).lane("x x x x x x x x x x x x x2 x2 x3 x4")),
        34 => f("Ratchet Accent", r, P::new(UD, R16, 0.6).lane("x> x< x2 x< x> x< x3 x<")),
        35 => f("Snare Roll", r, P::new(CH, R16, 0.4).lane("x . x . x . x . x2 . x2 . x3 x3 x4 x4")),
        36 => f("Fours", r, P::new(DN, R8, 0.5).lane("x4 . x . x4 . x .")),
        37 => f("Bounce Ball", r, P::new(UP, R4, 0.5).lane("x x2 x3 x4")),
        38 => f("Glitch Step", r, P::new(RND, R16, 0.45).lane("x x3 . x x . x2 x . x x4 . x . x2 x")),
        39 => f("Trill Hits", r, P::new(PU, R16, 0.6).lane("x x x2 x x x x2 x")),
        40 => f("Ratchet Fall", r, P::new(DN, R16, 0.6).lane("x4> x3 x2 x . x x .")),
        41 => f("Triplet Burst", r, P::new(UP, R8, 0.6).lane("x x3 x x3")),
        42 => f("Rolling Octave", r, P::new(UP, R16, 0.5).lane("x x2+12 x x2+12 x x x3+12 x")),

        43 => f("Octave Hop", o, P::new(UP, R16, 0.6).lane("x x+12 x x+12")),
        44 => f("Fifth Hop", o, P::new(UP, R16, 0.6).lane("x x+7 x x+12")),
        45 => f("Sub Drop", o, P::new(UP, R16, 0.6).lane("x x x-12 x")),
        46 => f("Fourth Ladder", o, P::new(UP, R16, 0.6).lane("x x+5 x+12 x+5")),
        47 => f("Octave Pedal", o, P::new(UP, R16, 0.6).oct(12, 1, PU)),
        48 => f("Octave Bounce", o, P::new(UP, R16, 0.6).oct(12, 2, TU)),
        49 => f("Fifth Stack", o, P::new(UP, R16, 0.65).oct(7, 2, UP)),
        50 => f("Falling Fourths", o, P::new(DN, R16, 0.65).oct(-5, 2, UP)),
        51 => f("Octave Converge", o, P::new(CONV, R16, 0.6).oct(12, 2, CONV)),
        52 => f("Random Octaves", o, P::new(UP, R16, 0.6).oct(12, 2, RND)),
        53 => f("Climb Then Drop", o, P::new(UP, R16, 0.6).lane("x x x x x+12 x+12 x+12 x+12 x+24 x+24 x+12 x+12 x x x-12 x-12")),
        54 => f("Scale Step", o, P::new(UP, R16, 0.6).lane("x x+2 x+3 x+5 x+7 x+5 x+3 x+2")),
        55 => f("Two Floor", o, P::new(UD, R8, 0.7).oct(12, 1, UD).lane("x x x+12 x")),
        56 => f("Triplet Octaves", o, P::new(UP, R8, 0.6).trip().oct(12, 1, UP)),
        57 => f("Drop Accent", o, P::new(UP, R16, 0.5).lane("x>-12 x x x+12 x x x x")),

        58 => f("Gallop", y, P::new(UP, R16, 0.5).lane(". x> x x")),
        59 => f("Gallop Root", y, P::new(CH, R16, 0.45).lane(". x> x< x")),
        60 => f("Gallop Octave", y, P::new(UP, R16, 0.5).lane(". x> x x+12")),
        61 => f("Two And Rest", y, P::new(UP, R16, 0.45).lane(". x> x .")),
        62 => f("Psy Fifths", y, P::new(UP, R16, 0.5).lane(". x> x+7 x . x> x x+12")),
        63 => f("Galloping Climb", y, P::new(UP, R16, 0.5).oct(12, 1, UP).lane(". x> x x")),
        64 => f("Night Gallop", y, P::new(PLAYED, R16, 0.5).lane(". x> x x . x> x x . x> x x . x> x3 x4")),
        65 => f("Goa Run", y, P::new(UD, R16, 0.6).oct(12, 1, UP)),
        66 => f("Goa Spiral", y, P::new(CONDIV, R16, 0.55).oct(12, 2, UD)),
        67 => f("Rubber Roll", y, P::new(CH, R16, 0.35).lane(". x> x x . x> x x . x> x x . x> x x2")),
        68 => f("Phrygian Steps", y, P::new(UP, R16, 0.5).lane(". x> x x . x> x+1 x . x> x x . x> x+1 x-2")),
        69 => f("Fast Sixteenths", y, P::new(UP, R32, 0.5).lane(". . x x x x x x")),

        70 => f("Off Beat Pluck", h, P::new(UP, R16, 0.35).lane(". . x .")),
        71 => f("Off Beat Chord", h, P::new(CH, R16, 0.3).lane(". . x> .")),
        72 => f("Shuffled Pluck", h, P::new(UD, R16, 0.4).swing(0.18).lane("x . x x . x x .")),
        73 => f("Organ Stab", h, P::new(CH, R8, 0.3).swing(0.1).lane(". x . x . x x .")),
        74 => f("Deep Pulse", h, P::new(UP, R8, 0.5).swing(0.12)),
        75 => f("Late Chord", h, P::new(CH, R16, 0.3).lane(". . . x . . x . . . . x . x . .")),
        76 => f("Garage Skip", h, P::new(TU, R16, 0.45).swing(0.25).lane("x . . x . . x . x . . x . x . .")),
        77 => f("Sunset Pluck", h, P::new(UD, R16, 0.4).swing(0.1).vel(0.15, 0.55)),
        78 => f("Piano Push", h, P::new(CH, R8, 0.45).lane("x> . . x - . x .")),
        79 => f("Bounce Fifth", h, P::new(UP, R16, 0.4).lane(". . x . . . x+7 . . . x . . x+12 x .")),
        80 => f("Warm Up Down", h, P::new(UPD, R16, 0.5).swing(0.15)),
        81 => f("Lazy Eighths", h, P::new(PU, R8, 0.55).swing(0.2)),

        82 => f("Three Loop", t, P::new(UP, R16, 0.5).lane("x> x .")),
        83 => f("Five Loop", t, P::new(UP, R16, 0.5).lane("x> x . x x")),
        84 => f("Seven Loop", t, P::new(UD, R16, 0.5).lane("x> . x x . x x")),
        85 => f("Three Octaves Odd", t, P::new(UP, R16, 0.45).lane("x x+12 x")),
        86 => f("Five Against Four", t, P::new(CONV, R16, 0.4).lane("x> x x+12 . x")),
        87 => f("Seven Rumble", t, P::new(UP, R16, 0.45).lane("x x x-12 x x . x")),
        88 => f("Odd Repeat", t, P::new(UP, R16, 0.5).offset(1).lane("x> x x x x")),
        89 => f("Bar Restart", t, P::new(UD, R16, 0.5).retrig(0).lane("x x . x x . x")),
        90 => f("Nine Grid", t, P::new(UP, R16, 0.45).lane("x> x . x . x x . x")),
        91 => f("Six Tilt", t, P::new(DN, R16, 0.45).lane("x> x x+7 . x x")),

        92 => f("Slow Rise", a, P::new(UP, R4, 1.4).latch()),
        93 => f("Half Notes", a, P::new(UD, R2, 1.6).latch()),
        94 => f("Drift", a, P::new(DRIFT, R8, 1.2).chance(0.8).latch()),
        95 => f("Sparse Rain", a, P::new(NODUP, R8, 0.9).chance(0.55).vel(0.2, 0.4).latch()),
        96 => f("Glass Steps", a, P::new(UP, R8, 1.1).dot().oct(12, 1, UP).latch()),
        97 => f("Fading Echo", a, P::new(ONCE, R8, 0.9).vel(0.12, 0.25).latch()),
        98 => f("Wide Shimmer", a, P::new(UD, R16, 1.5).oct(12, 2, UD).latch()),
        99 => f("Whole Bar Chords", a, P::new(CH, R1, 1.0).latch()),
        100 => f("Long Bloom", a, P::new(PUD, R4, 1.8).vel(0.1, 0.5).latch()),
        _ => return None,
    })
}

/// Parameter ids and values that make up an arp preset (everything but the on switch and slot).
pub fn arp_pairs(p: &ArpParams) -> Vec<(u32, f32)> {
    let b = |x: bool| if x { 1.0 } else { 0.0 };
    let mut v = vec![
        (1504, p.gate),
        (1505, p.swing),
        (1506, b(p.latch)),
        (1900, p.shape as f32),
        (1901, b(p.rate_hz_mode)),
        (1902, p.rate_idx as f32),
        (1903, p.rate_hz),
        (1904, b(p.trip)),
        (1905, b(p.dot)),
        (1906, p.shift as f32),
        (1907, p.range as f32),
        (1908, p.range_shape as f32),
        (1909, b(p.thru)),
        (1910, p.offset as f32),
        (1911, p.repeats as f32),
        (1912, p.chance),
        (1913, b(p.chance_pre)),
        (1914, b(p.retrig_launch)),
        (1915, b(p.retrig_rate_on)),
        (1916, p.retrig_rate_idx as f32),
        (1917, b(p.retrig_note)),
        (1918, b(p.retrig_first)),
        (1919, b(p.vel_on)),
        (1920, b(p.vel_retrig)),
        (1921, p.vel_decay),
        (1922, p.vel_target),
        (1923, p.launch_quant as f32),
        (3500, b(p.lane.on)),
        (3501, p.lane.len as f32),
    ];
    for (k, s) in p.lane.steps.iter().enumerate() {
        v.push((3504 + k as u32, s.pack()));
    }
    v.extend([
        (5010, p.pat.length as f32),
        (5011, p.pat.mode as f32),
        (5012, p.pat.time as f32),
        (5013, p.pat.step_mode as f32),
        (5014, p.pat.wrap as f32),
        (5015, p.pat.pitch as f32),
        (5016, p.pat.range as f32),
        (5017, p.pat.accent),
    ]);
    for (k, n) in p.pat.notes.iter().enumerate() {
        v.push((5100 + k as u32, n.pack()));
    }
    for (k, a) in p.pat.auto.iter().enumerate() {
        v.push((5200 + k as u32, a.pack()));
    }
    for (k, &t) in p.pat.lane_target.iter().enumerate() {
        v.push((5026 + k as u32, t as f32));
    }
    for (k, s) in p.pat.lanes.iter().enumerate() {
        v.push((5300 + k as u32, s.pack()));
    }
    v
}

pub const RATE_NAMES: [&str; 7] = ["1/1", "1/2", "1/4", "1/8", "1/16", "1/32", "1/64"];
pub const SHAPE_NAMES: [&str; arp::SHAPE_COUNT as usize] = [
    "Up", "Down", "Up/Down", "Down/Up", "Up+Down", "Down+Up", "Thumb Up", "Thumb UD", "Pinky Up", "Pinky UD", "Converge", "Diverge",
    "Con+Diverge", "Chord", "Random", "Rnd.NoDup", "Rnd.Drift", "Rnd.Once", "As Played", "Pattern",
];

/// "name\ncategory\nshape rate gate[ steps]".
pub fn arp_info(i: usize) -> Option<String> {
    let a = factory_arp(i)?;
    let p = &a.params;
    let mut rate = RATE_NAMES[p.rate_idx as usize].to_string();
    if p.trip {
        rate.push('T');
    }
    if p.dot {
        rate.push('.');
    }
    let mut s = format!("{}\n{}\n{} {} gate {}%", a.name, a.category, SHAPE_NAMES[p.shape as usize], rate, (p.gate * 100.0).round());
    if p.lane.on {
        s.push_str(&format!(" · {} steps", p.lane.len));
    }
    if p.range > 0 {
        s.push_str(&format!(" · {} x {:+}", p.range + 1, p.shift));
    }
    Some(s)
}

impl BassSynthEngine {
    /// Load factory arp `i` into the arp and switch the arp on. Returns false for an unknown index.
    pub fn load_factory_arp(&mut self, i: usize) -> bool {
        let Some(a) = factory_arp(i) else { return false };
        for (id, v) in arp_pairs(&a.params) {
            self.set_param(id, v);
        }
        self.set_param(1500, 1.0);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lane_text_parses_all_step_fields() {
        let l = parse_lane("x>3+12 - . x<_-5 x=");
        assert_eq!(l.len, 5);
        assert_eq!(l.steps[0], ArpStep::new(STEP_ON, 15, 0, 12, 3));
        assert_eq!(l.steps[1].kind, STEP_TIE);
        assert_eq!(l.steps[2].kind, STEP_REST);
        assert_eq!(l.steps[3], ArpStep::new(STEP_ON, 6, 2, -5, 1));
        assert_eq!(l.steps[4].gate, 8);
    }

    #[test]
    fn library_has_101_presets_in_every_category() {
        assert!(factory_arp(ARP_COUNT).is_none());
        let mut names = std::collections::HashSet::new();
        for i in 0..ARP_COUNT {
            let a = factory_arp(i).unwrap();
            assert!(ARP_CATEGORIES.contains(&a.category));
            assert!(names.insert(a.name), "duplicate name {}", a.name);
            assert!(a.name.len() <= 24);
        }
        for c in ARP_CATEGORIES {
            assert!((0..ARP_COUNT).filter(|&i| factory_arp(i).unwrap().category == c).count() >= 9, "{c}");
        }
    }

    fn engine_with(i: usize) -> BassSynthEngine {
        let mut e = BassSynthEngine::new(48_000.0);
        e.init_patch();
        assert!(e.load_factory_arp(i));
        e
    }

    #[test]
    fn every_preset_loads_and_plays_a_held_chord() {
        for i in 0..ARP_COUNT {
            let a = factory_arp(i).unwrap();
            let e = engine_with(i);
            assert!(e.params.arp_params.enabled);
            for (id, v) in arp_pairs(&a.params) {
                assert_eq!(e.get_param(id), v, "{}: param {id}", a.name);
            }
            assert_eq!(e.params.arp_params.lane, a.params.lane);
            let p = e.params.arp_params;
            let mut arp = arp::Arp::default();
            for n in [48, 51, 55] {
                arp.key_down(n, 0.9, &p);
            }
            let (mut rng, mut out, mut ons) = (crate::math::Rng::new(3), arp::ArpOut::default(), 0);
            for _ in 0..48_000 * 8 {
                arp.tick(&p, 120.0, 48_000.0, None, &mut rng, &mut out);
                ons += out.n_on;
            }
            assert!(ons >= 4, "{}: {ons} notes in four bars", a.name);
        }
    }

    #[test]
    fn preset_timing_is_independent_of_the_block_size() {
        let render = |i: usize, block: usize| -> Vec<f32> {
            let mut e = engine_with(i);
            for n in [48, 51, 55] {
                e.note_on(n, 0.9);
            }
            let (mut l, mut r) = (vec![0.0; block], vec![0.0; block]);
            let mut out = Vec::new();
            while out.len() < 30_000 {
                e.process_block(&mut l, &mut r);
                out.extend_from_slice(&l);
            }
            out
        };
        for i in 0..ARP_COUNT {
            let a = render(i, 32);
            let b = render(i, 128);
            assert!(a.iter().any(|x| x.abs() > 1e-3), "{}: silent", factory_arp(i).unwrap().name);
            let first = a.iter().zip(&b).position(|(x, y)| x != y);
            assert_eq!(first, None, "{}: 32 vs 128 frame blocks", factory_arp(i).unwrap().name);
        }
    }

    #[test]
    fn lane_survives_a_patch_round_trip_and_old_patches_clear_it() {
        let e = engine_with(42);
        let text = e.export_patch();
        let mut f = BassSynthEngine::new(48_000.0);
        assert!(f.import_patch(&text));
        assert_eq!(f.params.arp_params.lane, factory_arp(42).unwrap().params.lane);
        let old: String = text.lines().filter(|l| !l.starts_with("35")).collect::<Vec<_>>().join("\n");
        assert!(f.import_patch(&old));
        assert_eq!(f.params.arp_params.lane, ArpLane::default());
    }
}

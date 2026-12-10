//! Factory LFO shape library, generated from small shape algorithms at first use.

use crate::modulation::{LfoGraph, LfoMode};
use std::sync::OnceLock;

pub type Pt = (f32, f32, f32);

pub const CAT_BASIC: &str = "Basic";
pub const CAT_SIDECHAIN: &str = "Sidechain";
pub const CAT_GATES: &str = "Gates";
pub const CAT_PLUCKS: &str = "Plucks";
pub const CAT_STAIRS: &str = "Stairs";
pub const CAT_ARPS: &str = "Pitch Arps";
pub const CAT_WOBBLE: &str = "Wobble";
pub const CAT_ORGANIC: &str = "Organic";
pub const CATEGORIES: [&str; 8] = [CAT_BASIC, CAT_SIDECHAIN, CAT_GATES, CAT_PLUCKS, CAT_STAIRS, CAT_ARPS, CAT_WOBBLE, CAT_ORGANIC];

// Indices into the LFO sync divisions.
const DIV_8BAR: u8 = 10;
const DIV_4BAR: u8 = 0;
const DIV_2BAR: u8 = 1;
const DIV_BAR: u8 = 2;
const DIV_HALF: u8 = 3;
const DIV_QUARTER: u8 = 4;
const DIV_EIGHTH: u8 = 5;

/// Pitch arps span -12..+12 semitones over y 0..1.
pub const ARP_SEMITONES: f32 = 24.0;
const SINE_BEND: f32 = 0.43;

#[derive(Clone, Debug, PartialEq)]
pub struct FactoryLfoShape {
    pub name: String,
    pub category: &'static str,
    pub grid_x: u8,
    pub grid_y: u8,
    pub sync_div: u8,
    pub trip_dot: u8,
    /// End value equals start value, so the cycle loops without a jump.
    pub seamless: bool,
    /// Sidechain shapes: lowest level is 1 - duck_depth, highest is 1.
    pub duck_depth: f32,
    /// Pitch arps: semitone set of the scale every step is quantised to.
    pub scale: Option<&'static [i32]>,
    pub points: Vec<Pt>,
}

impl FactoryLfoShape {
    fn new(name: impl Into<String>, category: &'static str, grid: (u8, u8), sync_div: u8, points: Vec<Pt>) -> Self {
        let seamless = match (points.first(), points.last()) {
            (Some(a), Some(b)) => (a.1 - b.1).abs() < 1e-6,
            _ => false,
        };
        Self {
            name: name.into(),
            category,
            grid_x: grid.0,
            grid_y: grid.1,
            sync_div,
            trip_dot: 0,
            seamless,
            duck_depth: 0.0,
            scale: None,
            points,
        }
    }

    pub fn graph(&self) -> LfoGraph {
        let mut g = LfoGraph::from_points(&self.points);
        g.set_grid(self.grid_x as f32, self.grid_y as f32);
        g
    }
}

pub fn factory_lfo_shapes() -> &'static [FactoryLfoShape] {
    static LIB: OnceLock<Vec<FactoryLfoShape>> = OnceLock::new();
    LIB.get_or_init(build_factory)
}

pub fn build_factory() -> Vec<FactoryLfoShape> {
    let mut out = Vec::with_capacity(128);
    basic(&mut out);
    sidechain(&mut out);
    gates(&mut out);
    plucks(&mut out);
    stairs(&mut out);
    arps(&mut out);
    wobble(&mut out);
    organic(&mut out);
    out
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        (z >> 40) as f32 / (1u64 << 24) as f32
    }
}

fn quant(v: f32, levels: f32) -> f32 {
    (v * levels).round() / levels
}

/// Flat steps of equal width; equal neighbours merge, changes are vertical edges.
fn steps(levels: &[f32]) -> Vec<Pt> {
    let n = levels.len();
    let mut pts = vec![(0.0, levels[0], 0.0)];
    for i in 0..n {
        if i == n - 1 {
            pts.push((1.0, levels[i], 0.0));
        } else if levels[i + 1] != levels[i] {
            let b = (i + 1) as f32 / n as f32;
            pts.push((b, levels[i], 0.0));
            pts.push((b, levels[i + 1], 0.0));
        }
    }
    pts
}

/// Cosine-like hump from `lo` up to `hi` and back over [a, a + w].
fn hump(pts: &mut Vec<Pt>, a: f32, w: f32, lo: f32, hi: f32, peak_at: f32) {
    let mid = 0.5 * (lo + hi);
    let p = peak_at.clamp(0.1, 0.9);
    pts.push((a, lo, -SINE_BEND));
    pts.push((a + w * p * 0.5, mid, SINE_BEND));
    pts.push((a + w * p, hi, -SINE_BEND));
    pts.push((a + w * (p + (1.0 - p) * 0.5), mid, SINE_BEND));
}

/// Humps of the given relative widths filling one cycle.
fn humps(widths: &[f32], heights: &[f32], peak_at: f32) -> Vec<Pt> {
    let total: f32 = widths.iter().sum();
    let mut pts = Vec::new();
    let mut x = 0.0;
    for (i, w) in widths.iter().enumerate() {
        let w = w / total;
        hump(&mut pts, x, w, 0.0, heights[i % heights.len()], peak_at);
        x += w;
    }
    pts.push((1.0, 0.0, 0.0));
    pts
}

/// Smooth curve through `nodes` evenly spaced values, closing back on the first.
fn smooth_loop(nodes: &[f32]) -> Vec<Pt> {
    let n = nodes.len();
    let mut pts = Vec::with_capacity(2 * n + 1);
    for i in 0..n {
        let (a, b) = (nodes[i], nodes[(i + 1) % n]);
        let x = i as f32 / n as f32;
        pts.push((x, a, -SINE_BEND));
        pts.push((x + 0.5 / n as f32, 0.5 * (a + b), SINE_BEND));
    }
    pts.push((1.0, nodes[0], 0.0));
    pts
}

#[derive(Clone, Copy)]
struct Gate {
    len: f32,
    edge: f32,
    swing: f32,
    curve: f32,
    tail: f32,
    floor: f32,
    alt_len: f32,
}

const HARD: Gate = Gate { len: 0.5, edge: 0.0, swing: 0.0, curve: 0.0, tail: 1.0, floor: 0.0, alt_len: 0.0 };

/// One cell per entry of `pattern` (0 = closed, otherwise the open level).
fn gate(pattern: &[f32], g: Gate) -> Vec<Pt> {
    let n = pattern.len();
    let w = 1.0 / n as f32;
    let mut pts: Vec<Pt> = Vec::new();
    for (i, &h) in pattern.iter().enumerate() {
        if h <= 0.0 {
            continue;
        }
        let shift = if i % 2 == 1 { g.swing * w } else { 0.0 };
        let s = i as f32 * w + shift;
        let len = if i % 2 == 1 && g.alt_len > 0.0 { g.alt_len } else { g.len };
        let lenw = (len * w).min(w - shift - 1e-3 * w);
        let e = s + lenw;
        let r = g.edge * w;
        if pts.is_empty() && s > 0.0 {
            pts.push((0.0, g.floor, 0.0));
        }
        if s > 0.0 || r > 0.0 {
            pts.push((s, g.floor, 0.0));
        }
        if r > 0.0 {
            pts.push((s + r, h, g.curve));
            pts.push((e - r, g.floor + (h - g.floor) * g.tail, 0.0));
        } else {
            pts.push((s, h, g.curve));
            pts.push((e, g.floor + (h - g.floor) * g.tail, 0.0));
        }
        pts.push((e, g.floor, 0.0));
    }
    if pts.is_empty() {
        pts.push((0.0, g.floor, 0.0));
    }
    if pts.last().map(|p| p.0 < 1.0).unwrap_or(true) {
        pts.push((1.0, g.floor, 0.0));
    }
    pts
}

/// Evenly distributes `hits` onsets over `n` cells, rotated by `rot`.
fn euclid(hits: usize, n: usize, rot: usize) -> Vec<f32> {
    (0..n)
        .map(|i| {
            let k = (i + rot) % n;
            if (k * hits) % n < hits { 1.0 } else { 0.0 }
        })
        .collect()
}

fn bits(mask: u16) -> Vec<f32> {
    (0..16).map(|i| if mask & (0x8000 >> i) != 0 { 1.0 } else { 0.0 }).collect()
}

fn basic(out: &mut Vec<FactoryLfoShape>) {
    let b = |name: &str, pts: Vec<Pt>| FactoryLfoShape::new(name, CAT_BASIC, (8, 8), DIV_BAR, pts);
    let pulse = |w: f32| vec![(0.0, 1.0, 0.0), (w, 1.0, 0.0), (w, 0.0, 0.0), (1.0, 0.0, 0.0)];
    let mut sine = Vec::new();
    hump(&mut sine, 0.0, 1.0, 0.0, 1.0, 0.5);
    sine.push((1.0, 0.0, 0.0));
    out.push(b("Triangle", vec![(0.0, 0.0, 0.0), (0.5, 1.0, 0.0), (1.0, 0.0, 0.0)]));
    out.push(b("Sine", sine));
    out.push(b(
        "Sine Centered",
        vec![(0.0, 0.5, SINE_BEND), (0.25, 1.0, -SINE_BEND), (0.5, 0.5, SINE_BEND), (0.75, 0.0, -SINE_BEND), (1.0, 0.5, 0.0)],
    ));
    out.push(b("Saw Up", vec![(0.0, 0.0, 0.0), (1.0, 1.0, 0.0)]));
    out.push(b("Saw Down", vec![(0.0, 1.0, 0.0), (1.0, 0.0, 0.0)]));
    out.push(b("Square", pulse(0.5)));
    out.push(b("Pulse 25", pulse(0.25)));
    out.push(b("Pulse 12", pulse(0.125)));
    out.push(b("Pulse 75", pulse(0.75)));
    out.push(b("Exp Fall", vec![(0.0, 1.0, 0.7), (1.0, 0.0, 0.0)]));
    out.push(b("Exp Rise", vec![(0.0, 0.0, -0.7), (1.0, 1.0, 0.0)]));
    out.push(b("Log Rise", vec![(0.0, 0.0, 0.7), (1.0, 1.0, 0.0)]));
    out.push(b("S-Curve Rise", vec![(0.0, 0.0, -0.6), (0.5, 0.5, 0.6), (1.0, 1.0, 0.0)]));
    out.push(b(
        "S-Curve Plateau",
        vec![(0.0, 0.0, -0.6), (0.2, 0.5, 0.6), (0.4, 1.0, 0.0), (0.6, 1.0, -0.6), (0.8, 0.5, 0.6), (1.0, 0.0, 0.0)],
    ));
}

fn sidechain(out: &mut Vec<FactoryLfoShape>) {
    let duck = |name: &str, div: u8, depth: f32, hold: f32, end: f32, curve: f32| {
        let lo = 1.0 - depth;
        let mut pts = vec![(0.0, lo, if hold > 0.0 { 0.0 } else { curve })];
        if hold > 0.0 {
            pts.push((hold, lo, curve));
        }
        pts.push((end, 1.0, 0.0));
        if end < 1.0 {
            pts.push((1.0, 1.0, 0.0));
        }
        let mut s = FactoryLfoShape::new(name, CAT_SIDECHAIN, (16, 4), div, pts);
        s.duck_depth = depth;
        s
    };
    out.push(duck("Duck Full Quarter", DIV_QUARTER, 1.0, 0.03, 0.6, 0.5));
    out.push(duck("Duck Full Smooth", DIV_QUARTER, 1.0, 0.0, 0.75, -0.5));
    out.push(duck("Duck Three Quarter", DIV_QUARTER, 0.75, 0.05, 0.5, 0.3));
    out.push(duck("Duck Half Gentle", DIV_QUARTER, 0.5, 0.0, 0.45, 0.6));
    out.push(duck("Duck Linear", DIV_QUARTER, 0.9, 0.0625, 0.5, 0.0));
    out.push(duck("Duck Long Tail", DIV_QUARTER, 0.85, 0.0, 0.95, 0.7));
    out.push(duck("Duck Eighth Tight", DIV_EIGHTH, 1.0, 0.04, 0.5, 0.45));
    out.push(duck("Duck Eighth Soft", DIV_EIGHTH, 0.6, 0.0, 0.7, -0.4));
    out.push(duck("Duck Eighth Pump", DIV_EIGHTH, 0.8, 0.1, 0.65, -0.15));

    let mut s = FactoryLfoShape::new(
        "Duck S Release",
        CAT_SIDECHAIN,
        (16, 4),
        DIV_QUARTER,
        vec![(0.0, 0.0, 0.0), (0.05, 0.0, -0.55), (0.375, 0.5, 0.55), (0.7, 1.0, 0.0), (1.0, 1.0, 0.0)],
    );
    s.duck_depth = 1.0;
    out.push(s);
    let mut s = FactoryLfoShape::new(
        "Duck Pre Fade",
        CAT_SIDECHAIN,
        (16, 4),
        DIV_QUARTER,
        vec![(0.0, 0.1, 0.4), (0.45, 1.0, 0.0), (0.85, 1.0, -0.5), (1.0, 0.1, 0.0)],
    );
    s.duck_depth = 0.9;
    out.push(s);
}

fn gates(out: &mut Vec<FactoryLfoShape>) {
    let g = |name: &str, pattern: Vec<f32>, p: Gate| {
        FactoryLfoShape::new(name, CAT_GATES, (pattern.len() as u8, 8), DIV_BAR, gate(&pattern, p))
    };
    let soft = Gate { edge: 0.08, ..HARD };
    out.push(g("Gate Sixteenths", vec![1.0; 16], HARD));
    out.push(g("Gate Euclid 5", euclid(5, 16, 0), Gate { len: 0.8, ..HARD }));
    out.push(g("Gate Euclid 7", euclid(7, 16, 0), Gate { len: 0.7, ..HARD }));
    out.push(g("Gate Euclid 9 Soft", euclid(9, 16, 0), Gate { len: 0.75, ..soft }));
    out.push(g("Gate Euclid 11", euclid(11, 16, 2), Gate { len: 0.6, ..HARD }));
    out.push(g("Gate Three Eight", euclid(3, 8, 0), Gate { len: 0.6, ..HARD }));
    out.push(g("Gate Five Eight Soft", euclid(5, 8, 1), Gate { len: 0.7, edge: 0.1, ..HARD }));
    out.push(g("Gate Offbeats", (0..16).map(|i| if i % 4 == 2 { 1.0 } else { 0.0 }).collect(), Gate { len: 0.85, ..HARD }));
    out.push(g("Gate Swing Sixteenths", vec![1.0; 16], Gate { len: 0.5, swing: 0.33, ..HARD }));
    out.push(g("Gate Swing Euclid 7", euclid(7, 16, 3), Gate { len: 0.6, swing: 0.25, ..HARD }));
    let accents: Vec<f32> = (0..16).map(|i| [1.0, 0.4, 0.65, 0.4][i % 4]).collect();
    out.push(g("Gate Accents", accents, Gate { len: 0.6, ..HARD }));
    out.push(g("Gate Decaying", bits(0b1011_1011_1011_1010), Gate { len: 0.9, curve: 0.5, tail: 0.25, ..HARD }));
    out.push(g("Gate Broken", bits(0b1011_0110_1101_0101), Gate { len: 0.75, ..HARD }));
    out.push(g("Gate Push Pull", bits(0b1100_1010_0110_1001), Gate { len: 0.65, ..soft }));
    out.push(g("Gate Long Short", vec![1.0; 16], Gate { len: 0.9, alt_len: 0.3, ..HARD }));
    out.push(g("Gate Stutter Tail", bits(0b1000_1000_1000_1111), Gate { len: 0.4, ..HARD }));
    out.push(g("Gate Soft Floor", bits(0b1011_0110_1011_0111), Gate { len: 0.7, floor: 0.2, ..soft }));
}

fn plucks(out: &mut Vec<FactoryLfoShape>) {
    let p = |name: &str, div: u8, pts: Vec<Pt>| FactoryLfoShape::new(name, CAT_PLUCKS, (8, 8), div, pts);
    let hits = |times: &[f32], heights: &[f32], curve: f32| {
        let mut pts = Vec::new();
        for (i, &t) in times.iter().enumerate() {
            let end = times.get(i + 1).copied().unwrap_or(1.0);
            pts.push((t, heights[i], curve));
            pts.push((end, 0.0, 0.0));
        }
        pts
    };
    out.push(p("Pluck Snap", DIV_QUARTER, vec![(0.0, 1.0, 0.85), (0.3, 0.0, 0.0), (1.0, 0.0, 0.0)]));
    out.push(p("Pluck Medium", DIV_QUARTER, vec![(0.0, 1.0, 0.6), (0.6, 0.0, 0.0), (1.0, 0.0, 0.0)]));
    out.push(p("Pluck Long", DIV_HALF, vec![(0.0, 1.0, 0.4), (1.0, 0.0, 0.0)]));
    out.push(p("Pluck Linear", DIV_QUARTER, vec![(0.0, 1.0, 0.0), (0.8, 0.0, 0.0), (1.0, 0.0, 0.0)]));
    out.push(p("Pluck Soft Attack", DIV_HALF, vec![(0.0, 0.0, -0.3), (0.05, 1.0, 0.7), (0.7, 0.0, 0.0), (1.0, 0.0, 0.0)]));
    out.push(p("Pluck Hold", DIV_HALF, vec![(0.0, 1.0, 0.0), (0.25, 1.0, 0.6), (0.9, 0.0, 0.0), (1.0, 0.0, 0.0)]));
    out.push(p("Pluck Double", DIV_HALF, hits(&[0.0, 0.5], &[1.0, 0.7], 0.75)));
    out.push(p("Pluck Flam", DIV_HALF, hits(&[0.0, 0.06], &[0.55, 1.0], 0.7)));
    let mut times = Vec::new();
    let mut t = 0.0;
    let mut w = 0.36;
    while times.len() < 6 {
        times.push(t);
        t += w;
        w *= 0.62;
    }
    let heights: Vec<f32> = (0..6).map(|i| 0.62_f32.powi(i)).collect();
    out.push(p("Pluck Bounce", DIV_BAR, hits(&times, &heights, 0.6)));
    out.push(p("Pluck Even Echo", DIV_BAR, hits(&[0.0, 0.25, 0.5, 0.75], &[1.0, 0.7, 0.45, 0.25], 0.8)));
    out.push(p("Pluck Reverse", DIV_HALF, vec![(0.0, 0.0, -0.7), (0.95, 1.0, 0.0), (0.95, 0.0, 0.0), (1.0, 0.0, 0.0)]));
}

fn stairs(out: &mut Vec<FactoryLfoShape>) {
    let s = |name: &str, div: u8, gy: u8, levels: Vec<f32>| {
        FactoryLfoShape::new(name, CAT_STAIRS, (levels.len() as u8, gy), div, steps(&levels))
    };
    let ramp = |n: usize| (0..n).map(|i| i as f32 / (n - 1) as f32).collect::<Vec<f32>>();
    out.push(s("Stairs Up 8", DIV_BAR, 7, ramp(8)));
    out.push(s("Stairs Down 8", DIV_BAR, 7, ramp(8).into_iter().rev().collect()));
    out.push(s("Stairs Up 16", DIV_2BAR, 15, ramp(16)));
    let pyramid: Vec<f32> = (0..12).map(|i| [0, 1, 2, 3, 4, 5, 6, 5, 4, 3, 2, 1][i] as f32 / 6.0).collect();
    out.push(s("Stairs Pyramid 12", DIV_BAR, 6, pyramid));
    let sh = |seed: u64, n: usize, levels: f32| {
        let mut r = Rng(seed);
        (0..n).map(|_| quant(r.next(), levels)).collect::<Vec<f32>>()
    };
    out.push(s("Hold Random 8", DIV_BAR, 8, sh(0x51, 8, 8.0)));
    out.push(s("Hold Random 16", DIV_BAR, 8, sh(0x2f3, 16, 8.0)));
    out.push(s("Hold Random 16 B", DIV_2BAR, 16, sh(0x9a1c, 16, 16.0)));
    out.push(s("Hold Four Levels", DIV_BAR, 3, sh(0x77, 16, 3.0)));
    let mut r = Rng(0x0c7a);
    let oct: Vec<f32> = (0..8).map(|_| [0.0, 0.5, 1.0][(r.next() * 3.0) as usize % 3]).collect();
    out.push(s("Hold Octaves", DIV_BAR, 2, oct));
    let mut r = Rng(0x3e1);
    let mut v = 4_i32;
    let walk: Vec<f32> = (0..16)
        .map(|_| {
            v = (v + if r.next() < 0.5 { -1 } else { 1 }).clamp(0, 8);
            v as f32 / 8.0
        })
        .collect();
    out.push(s("Random Walk 16", DIV_2BAR, 8, walk));
}

const SCALES: [(&str, &[i32]); 7] = [
    ("Minor", &[0, 2, 3, 5, 7, 8, 10]),
    ("Harmonic Minor", &[0, 2, 3, 5, 7, 8, 11]),
    ("Phrygian", &[0, 1, 3, 5, 7, 8, 10]),
    ("Phrygian Dominant", &[0, 1, 4, 5, 7, 8, 10]),
    ("Dorian", &[0, 2, 3, 5, 7, 9, 10]),
    ("Major Pentatonic", &[0, 2, 4, 7, 9]),
    ("Minor Pentatonic", &[0, 3, 5, 7, 10]),
];

const PATTERNS: [&str; 7] = ["Up", "Down", "Up Down", "Pendulum", "Thirds", "Octaves", "Pedal"];

/// Scale-degree offset from the root for step `i` of pattern `p` in a scale of `m` notes.
fn arp_degree(p: usize, i: usize, m: usize) -> i32 {
    let (i_, m_) = (i as i32, m as i32);
    match p {
        0 => i_ % (m_ + 1),
        1 => -(i_ % (m_ + 1)),
        2 => {
            let k = i_ % (2 * m_);
            if k <= m_ { k } else { 2 * m_ - k }
        }
        3 => {
            if i == 0 {
                0
            } else {
                let a = ((i_ + 1) / 2 - 1) % m_ + 1;
                if i % 2 == 1 { a } else { -a }
            }
        }
        4 => (i_ / 2) % (m_ - 1) + 2 * (i_ % 2),
        5 => {
            let d = ((i_ / 2) * 2) % m_;
            if i % 2 == 0 { d - m_ } else { d }
        }
        _ => {
            if i % 2 == 0 { -m_ } else { (i_ / 2) % m_ }
        }
    }
}

/// Semitone of scale-degree offset `deg` (clamped to one octave either side of the root).
fn arp_semitone(scale: &[i32], deg: i32) -> i32 {
    let m = scale.len() as i32;
    let d = deg.clamp(-m, m);
    let oct = d.div_euclid(m);
    12 * oct + scale[d.rem_euclid(m) as usize]
}

pub fn arp_level(semitone: i32) -> f32 {
    (semitone as f32 + 12.0) / ARP_SEMITONES
}

fn arps(out: &mut Vec<FactoryLfoShape>) {
    for k in 0..24 {
        let (si, q) = (k % 7, k / 7);
        let p = (si + 2 * q) % 7;
        let (sname, scale) = SCALES[si];
        let levels: Vec<f32> = (0..16).map(|i| arp_level(arp_semitone(scale, arp_degree(p, i, scale.len())))).collect();
        let mut s = FactoryLfoShape::new(format!("Arp {} {}", sname, PATTERNS[p]), CAT_ARPS, (16, 24), DIV_BAR, steps(&levels));
        s.scale = Some(scale);
        s.seamless = false;
        out.push(s);
    }
}

fn wobble(out: &mut Vec<FactoryLfoShape>) {
    let w = |name: &str, div: u8, gx: u8, pts: Vec<Pt>| FactoryLfoShape::new(name, CAT_WOBBLE, (gx, 8), div, pts);
    out.push(w("Wobble Two", DIV_BAR, 8, humps(&[1.0; 2], &[1.0], 0.5)));
    out.push(w("Wobble Four", DIV_BAR, 16, humps(&[1.0; 4], &[1.0], 0.5)));
    out.push(w("Wobble Eight", DIV_BAR, 16, humps(&[1.0; 8], &[1.0], 0.5)));
    let mut trip = w("Wobble Triplet", DIV_BAR, 12, humps(&[1.0; 6], &[1.0, 0.8, 0.9], 0.5));
    trip.trip_dot = 0;
    out.push(trip);
    let accel: Vec<f32> = (0..7).map(|i| 0.75_f32.powi(i)).collect();
    out.push(w("Wobble Accelerate", DIV_BAR, 16, humps(&accel, &[1.0], 0.5)));
    let decel: Vec<f32> = accel.iter().rev().copied().collect();
    out.push(w("Wobble Decelerate", DIV_BAR, 16, humps(&decel, &[1.0], 0.5)));
    out.push(w("Wobble Shift 2 4 8", DIV_2BAR, 16, humps(&[4.0, 4.0, 2.0, 2.0, 2.0, 2.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0], &[1.0], 0.5)));
    out.push(w("Wobble Shuffle", DIV_BAR, 12, humps(&[2.0, 1.0, 2.0, 1.0, 2.0, 1.0, 2.0, 1.0], &[1.0, 0.7], 0.5)));
    let fade: Vec<f32> = (0..6).map(|i| 1.0 - 0.14 * i as f32).collect();
    out.push(w("Wobble Fade", DIV_BAR, 12, humps(&[1.0; 6], &fade, 0.5)));
    out.push(w("Wobble Growl", DIV_BAR, 16, humps(&[1.0; 4], &[1.0, 0.85], 0.2)));
    out.push(w("Wobble Triplet Eighths", DIV_2BAR, 12, humps(&[1.0; 12], &[1.0, 0.6, 0.8], 0.4)));
}

fn organic(out: &mut Vec<FactoryLfoShape>) {
    let o = |name: &str, div: u8, seed: u64, n: usize, center: f32, span: f32| {
        let mut r = Rng(seed);
        let nodes: Vec<f32> = (0..n).map(|_| quant(center + span * (r.next() - 0.5), 64.0)).collect();
        FactoryLfoShape::new(name, CAT_ORGANIC, (n as u8, 8), div, smooth_loop(&nodes))
    };
    out.push(o("Drift Slow", DIV_8BAR, 0x1d, 4, 0.5, 0.8));
    out.push(o("Drift Wide", DIV_4BAR, 0x2a7, 6, 0.5, 1.0));
    out.push(o("Drift Subtle", DIV_4BAR, 0x3b1, 8, 0.5, 0.35));
    out.push(o("Drift Low", DIV_4BAR, 0x4c5, 6, 0.3, 0.5));
    out.push(o("Drift High", DIV_4BAR, 0x5d9, 6, 0.72, 0.5));
    out.push(o("Wander 12", DIV_2BAR, 0x6e3, 12, 0.5, 0.9));
    out.push(o("Flutter 16", DIV_BAR, 0x7f7, 16, 0.5, 0.6));
    out.push(o("Breath", DIV_8BAR, 0x8a1, 5, 0.45, 0.9));
}

impl crate::BassSynthEngine {
    /// Loads factory shape `index` into LFO `lfo`; with `apply_rate` also sets its suggested synced rate.
    pub fn load_factory_lfo_shape(&mut self, lfo: usize, index: usize, apply_rate: bool) -> bool {
        let (Some(shape), Some(p)) = (factory_lfo_shapes().get(index), self.params.lfo_params.get_mut(lfo)) else { return false };
        p.graph = shape.graph();
        p.graph_on = true;
        if p.mode == LfoMode::Custom {
            p.mode = LfoMode::Normal;
        }
        if apply_rate {
            p.bpm_sync = true;
            p.sync_div = shape.sync_div;
            p.trip_dot = shape.trip_dot;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modulation::{LFO_MAX_POINTS, LFO_SYNC_DIVS};

    fn render(s: &FactoryLfoShape) -> Vec<f32> {
        let g = s.graph();
        (0..256).map(|i| g.eval(i as f32 / 256.0)).collect()
    }

    #[test]
    fn library_has_enough_shapes_in_every_category() {
        let lib = factory_lfo_shapes();
        assert!(lib.len() >= 100, "{}", lib.len());
        let want = [(CAT_BASIC, 12), (CAT_SIDECHAIN, 10), (CAT_GATES, 16), (CAT_PLUCKS, 10), (CAT_STAIRS, 10), (CAT_ARPS, 24), (CAT_WOBBLE, 10), (CAT_ORGANIC, 8)];
        for (cat, min) in want {
            let n = lib.iter().filter(|s| s.category == cat).count();
            assert!(n >= min, "{cat}: {n}");
        }
        assert!(lib.iter().all(|s| CATEGORIES.contains(&s.category)));
    }

    #[test]
    fn points_are_within_limits_and_ordered() {
        for s in factory_lfo_shapes() {
            let p = &s.points;
            assert!((2..=LFO_MAX_POINTS).contains(&p.len()), "{}: {} points", s.name, p.len());
            assert_eq!(p[0].0, 0.0, "{}", s.name);
            assert_eq!(p[p.len() - 1].0, 1.0, "{}", s.name);
            for (i, &(x, y, c)) in p.iter().enumerate() {
                assert!((0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y), "{} point {i}", s.name);
                assert!((-1.0..=1.0).contains(&c), "{} curve {i}", s.name);
                if i > 0 {
                    assert!(x >= p[i - 1].0, "{} x order at {i}", s.name);
                }
                if i > 1 {
                    assert!(x > p[i - 2].0, "{} three points share x at {i}", s.name);
                }
            }
            assert!(s.grid_x >= 1 && s.grid_x <= LfoGraph::GRID_MAX && s.grid_y >= 1 && s.grid_y <= LfoGraph::GRID_MAX, "{}", s.name);
            assert!(s.sync_div < LFO_SYNC_DIVS && s.trip_dot <= 2, "{}", s.name);
            assert!(!s.name.is_empty() && s.name.len() <= 32, "{}", s.name);
        }
    }

    #[test]
    fn graphs_keep_the_points_exactly() {
        for s in factory_lfo_shapes() {
            let g = s.graph();
            assert_eq!(g.len(), s.points.len(), "{}", s.name);
            for (i, &(x, y, c)) in s.points.iter().enumerate() {
                assert_eq!((g.x[i], g.y[i], g.curve[i]), (x, y, c), "{} point {i}", s.name);
            }
            assert_eq!(LfoGraph::from_text(&g.to_text()), Some(g), "{} patch text", s.name);
        }
    }

    #[test]
    fn looping_categories_have_no_seam() {
        for s in factory_lfo_shapes() {
            let g = s.graph();
            if s.seamless {
                assert!((g.eval(0.0) - g.eval(1.0)).abs() < 1e-6, "{}", s.name);
            }
            if matches!(s.category, CAT_WOBBLE | CAT_ORGANIC) || ["Triangle", "Sine", "Sine Centered", "S-Curve Plateau"].contains(&s.name.as_str()) {
                assert!(s.seamless, "{}", s.name);
                assert!((g.eval(1e-3) - g.eval(1.0 - 1e-3)).abs() < 0.02, "{}", s.name);
            }
        }
    }

    #[test]
    fn arp_steps_sit_exactly_on_scale_semitones() {
        let arps: Vec<_> = factory_lfo_shapes().iter().filter(|s| s.category == CAT_ARPS).collect();
        assert!(arps.len() >= 24);
        for s in arps {
            let scale = s.scale.expect("arp scale");
            assert_eq!((s.grid_x, s.grid_y), (16, 24), "{}", s.name);
            for &(_, y, c) in &s.points {
                assert_eq!(c, 0.0, "{}", s.name);
                let st = y * ARP_SEMITONES - 12.0;
                let r = st.round();
                assert!((st - r).abs() < 1e-5, "{}: {st}", s.name);
                assert!((-12.0..=12.0).contains(&r), "{}", s.name);
                assert!(scale.contains(&(r as i32).rem_euclid(12)), "{}: {r} outside scale", s.name);
            }
            let g = s.graph();
            for i in 0..16 {
                let v = g.eval((i as f32 + 0.5) / 16.0) * ARP_SEMITONES - 12.0;
                assert!((v - v.round()).abs() < 1e-5, "{} step {i}: {v}", s.name);
            }
        }
    }

    #[test]
    fn arp_patterns_start_on_the_root_or_its_octave() {
        for s in factory_lfo_shapes().iter().filter(|s| s.category == CAT_ARPS) {
            let st = (s.points[0].1 * ARP_SEMITONES - 12.0).round() as i32;
            assert_eq!(st.rem_euclid(12), 0, "{}", s.name);
        }
    }

    #[test]
    fn generation_is_deterministic() {
        assert_eq!(build_factory(), build_factory());
        assert_eq!(build_factory().as_slice(), factory_lfo_shapes());
    }

    #[test]
    fn no_two_shapes_render_alike() {
        let lib = factory_lfo_shapes();
        let renders: Vec<Vec<f32>> = lib.iter().map(render).collect();
        for i in 0..lib.len() {
            for j in i + 1..lib.len() {
                let d: f32 = renders[i].iter().zip(&renders[j]).map(|(a, b)| (a - b).abs()).sum::<f32>() / 256.0;
                assert!(d > 0.002, "{} vs {}: {d}", lib[i].name, lib[j].name);
            }
            for j in 0..i {
                assert_ne!(lib[i].name, lib[j].name);
            }
        }
    }

    #[test]
    fn sidechain_shapes_reach_their_stated_depth() {
        for s in factory_lfo_shapes().iter().filter(|s| s.category == CAT_SIDECHAIN) {
            assert!(s.duck_depth >= 0.25 && s.duck_depth <= 1.0, "{}", s.name);
            assert!([DIV_QUARTER, DIV_EIGHTH].contains(&s.sync_div), "{}", s.name);
            let r = render(s);
            let lo = r.iter().cloned().fold(f32::MAX, f32::min);
            let hi = r.iter().cloned().fold(f32::MIN, f32::max);
            assert!((lo - (1.0 - s.duck_depth)).abs() < 1e-5, "{}: low {lo}", s.name);
            assert!((hi - 1.0).abs() < 1e-5, "{}: high {hi}", s.name);
            assert!(r[0] < 1.0 - 0.9 * s.duck_depth, "{} ducks on the beat", s.name);
        }
    }

    #[test]
    fn gates_open_and_close() {
        for s in factory_lfo_shapes().iter().filter(|s| s.category == CAT_GATES) {
            let r = render(s);
            let lo = r.iter().cloned().fold(f32::MAX, f32::min);
            let hi = r.iter().cloned().fold(f32::MIN, f32::max);
            assert!(hi > 0.95 && lo < 0.25, "{}: {lo}..{hi}", s.name);
        }
    }

    #[test]
    fn loading_sets_points_grid_and_optional_rate() {
        let mut eng = crate::BassSynthEngine::new(48_000.0);
        let lib = factory_lfo_shapes();
        let idx = lib.iter().position(|s| s.name == "Duck Eighth Tight").unwrap();
        eng.params.lfo_params[2].sync_div = 0;
        eng.params.lfo_params[2].mode = LfoMode::Custom;
        assert!(eng.load_factory_lfo_shape(2, idx, false));
        assert_eq!(eng.params.lfo_params[2].graph, lib[idx].graph());
        assert!(eng.params.lfo_params[2].graph_on);
        assert_eq!(eng.params.lfo_params[2].mode, LfoMode::Normal);
        assert_eq!(eng.params.lfo_params[2].sync_div, 0);
        assert!(eng.load_factory_lfo_shape(2, idx, true));
        assert_eq!(eng.params.lfo_params[2].sync_div, DIV_EIGHTH);
        assert!(eng.params.lfo_params[2].bpm_sync);
        assert!(!eng.load_factory_lfo_shape(2, lib.len(), true));
        assert!(!eng.load_factory_lfo_shape(99, 0, true));
        let patch = eng.export_patch();
        let mut other = crate::BassSynthEngine::new(48_000.0);
        assert!(other.import_patch(&patch));
        assert_eq!(other.params.lfo_params[2].graph, lib[idx].graph());
    }
}
